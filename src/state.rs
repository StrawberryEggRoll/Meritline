//! Meritline progress persistence and event decoding. The on-disk text format is
//! kept compatible with prior releases so existing player progress is retained.
use std::{fmt::Write, path::PathBuf};

pub const COUNT: usize = crate::data::LIST.len();

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entry { pub pct: u8, pub unlocked_at: u64 }

#[derive(Clone)]
pub struct Progress { pub items: [Entry; COUNT] }
impl Default for Progress {
    fn default() -> Self { Self { items: [Entry::default(); COUNT] } }
}
fn index(id: u64) -> Option<usize> {
    if id >= 1 && id <= COUNT as u64 { Some((id - 1) as usize) } else { None }
}
impl Progress {
    pub fn new() -> Self { Self::default() }
    pub fn apply(&mut self, id:u32, pct:u32, now:u64) -> bool {
        let Some(pos) = index(u64::from(id)) else { return false; };
        if pct > 100 { return false; }
        let previous = self.items[pos];
        let first_unlock = pct == 100 && previous.unlocked_at == 0;
        self.items[pos] = Entry {
            pct: previous.pct.max(pct as u8),
            unlocked_at: if first_unlock { now.max(1) } else { previous.unlocked_at },
        };
        first_unlock
    }
    pub fn unlocked(&self) -> (usize,u32) {
        self.items.iter().enumerate().filter(|(_,e)|e.unlocked_at!=0)
            .fold((0,0), |(n,score),(i,_)|(n+1,score+crate::data::LIST[i].1))
    }
    pub fn to_text(&self) -> String {
        let mut output = String::from("# id percent unlocked_unix\n");
        for (id, entry) in (1..=COUNT).zip(&self.items) {
            if *entry != Entry::default() {
                let _ = writeln!(output,"{id} {} {}",entry.pct,entry.unlocked_at);
            }
        }
        output
    }
    pub fn from_text(text:&str) -> Self {
        let mut result = Self::default();
        for row in text.lines() {
            let mut columns = row.split_ascii_whitespace();
            let (Some(id),Some(pct),Some(at),None)=(columns.next(),columns.next(),columns.next(),columns.next()) else { continue; };
            let (Ok(id),Ok(pct),Ok(at))=(id.parse::<u64>(),pct.parse::<u64>(),at.parse::<u64>()) else { continue; };
            if let Some(i)=index(id) {
                let e=&mut result.items[i];
                e.pct=e.pct.max(pct.min(100) as u8);
                if at!=0 {e.unlocked_at=if e.unlocked_at==0 {at} else {e.unlocked_at.min(at)};}
            }
        }
        result
    }
}
static DATA_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
pub fn set_data_dir(path: PathBuf) {
    let _ = DATA_DIR.set(path);
}
pub fn dir() -> PathBuf {
    if let Some(p) = std::env::var_os("VICTORY_ACH_DIR") {
        return PathBuf::from(p);
    }
    if let Some(p) = DATA_DIR.get() {
        return p.clone();
    }
    #[cfg(windows)]
    {
        let mut folder = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(||PathBuf::from("."));
        folder.extend(["victory","Achievements"]);
        folder
    }
    #[cfg(not(windows))]
    {
        let mut folder = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .unwrap_or_else(|| PathBuf::from("."));
        folder.extend(["Meritline", "Achievements"]);
        folder
    }
}
pub fn file() -> PathBuf { let mut path=dir();path.push("progress.txt");path }

// Small bounded structural decoder. It recognizes the event schema, rather than
// searching through arbitrary text. Values are borrowed; nested data is skipped.
struct Cursor<'a> { text:&'a str, pos:usize }
impl<'a> Cursor<'a> {
    fn new(text:&'a str)->Self {Self{text,pos:0}}
    fn peek(&mut self)->Option<u8>{
        while self.text.as_bytes().get(self.pos).is_some_and(|&c|matches!(c,b' '|b'\t'|b'\r'|b'\n')) {self.pos+=1;}
        self.text.as_bytes().get(self.pos).copied()
    }
    fn take(&mut self,byte:u8)->bool {if self.peek()==Some(byte){self.pos+=1;true}else{false}}
    fn string(&mut self)->Option<&'a str>{
        if !self.take(b'"'){return None;}
        let start=self.pos;
        while let Some(&c)=self.text.as_bytes().get(self.pos){
            self.pos+=1;
            match c {
                b'"'=>return self.text.get(start..self.pos-1),
                b'\\'=>{
                    let escape=*self.text.as_bytes().get(self.pos)?;self.pos+=1;
                    if escape==b'u' {for _ in 0..4{if !self.text.as_bytes().get(self.pos)?.is_ascii_hexdigit(){return None;}self.pos+=1;}}
                    else if !matches!(escape,b'"'|b'\\'|b'/'|b'b'|b'f'|b'n'|b'r'|b't'){return None;}
                }
                0..=31=>return None,
                _=>{}
            }
        }
        None
    }
    fn value(&mut self,depth:usize)->Option<&'a str>{
        if depth>24{return None;}
        let first=self.peek()?;let start=self.pos;
        match first {
            b'"'=>{self.string()?;}
            b'{'=>{
                self.pos+=1;
                if !self.take(b'}'){loop{self.string()?;if !self.take(b':'){return None;}self.value(depth+1)?;if self.take(b'}'){break;}if !self.take(b','){return None;}}}
            }
            b'['=>{
                self.pos+=1;
                if !self.take(b']'){loop{self.value(depth+1)?;if self.take(b']'){break;}if !self.take(b','){return None;}}}
            }
            _=>{
                while self.text.as_bytes().get(self.pos).is_some_and(|&c|!matches!(c,b' '|b'\r'|b'\n'|b'\t'|b','|b']'|b'}')){self.pos+=1;}
                let token=self.text.get(start..self.pos)?;
                if !matches!(token,"true"|"false"|"null") && (!token.as_bytes().first().is_some_and(|c|c.is_ascii_digit()||*c==b'-')||token.parse::<f64>().is_err()){return None;}
            }
        }
        self.text.get(start..self.pos)
    }
}
fn object(text:&str)->Option<Vec<(&str,&str)>>{
    let mut c=Cursor::new(text);let mut entries=Vec::new();
    if !c.take(b'{'){return None;}
    if !c.take(b'}'){loop{
        let key=c.string()?;if !c.take(b':'){return None;}let value=c.value(1)?;
        entries.push((key,value));if c.take(b'}'){break;}if !c.take(b','){return None;}
    }}
    if c.peek().is_some(){return None;}Some(entries)
}
fn field<'a>(entries:&[(&str,&'a str)],name:&str)->Option<&'a str>{
    let mut found=entries.iter().filter(|(key,_)|*key==name).map(|(_,value)|*value);
    let value=found.next()?;if found.next().is_some(){None}else{Some(value)}
}
fn integer(value:&str)->Option<u32>{
    let number=if value.starts_with('"'){value.strip_prefix('"')?.strip_suffix('"')?}else{value};
    if number.is_empty()||!number.bytes().all(|b|b.is_ascii_digit()){return None;}
    number.parse().ok()
}
pub fn parse_update(body:&str)->Vec<(u32,u32)>{
    if body.len()>65536{return Vec::new();}
    let Some(root)=object(body) else{return Vec::new();};
    if field(&root,"action")!=Some("\"progressUpdate\""){return Vec::new();}
    let Some(array)=field(&root,"achievements") else{return Vec::new();};
    let mut c=Cursor::new(array);let mut events=Vec::new();
    if !c.take(b'['){return events;}
    if c.take(b']'){return events;}
    loop {
        let Some(raw)=c.value(1) else{return Vec::new();};
        if let Some(entry)=object(raw){
            if let (Some(id),Some(pct))=(field(&entry,"id").and_then(integer),field(&entry,"percentComplete").and_then(integer)){
                if index(id.into()).is_some()&&pct<=100{events.push((id,pct));}
            }
        }
        if c.take(b']'){break;}if !c.take(b','){return Vec::new();}
    }
    if c.peek().is_some(){return Vec::new();}events
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn preserves_legacy_progress(){let original="# id percent unlocked_unix\n1 100 123\n34 74 0\n";let mut p=Progress::from_text(original);assert_eq!(p.to_text(),original);assert!(!p.apply(34,20,55));assert!(p.apply(34,100,456));assert!(!p.apply(34,100,500));assert_eq!(p.items[33].unlocked_at,456);assert_eq!(Progress::from_text(&p.to_text()).items,p.items);}
    #[test]fn valid_events(){assert_eq!(parse_update(r#"{"achievements":[{"percentComplete":74,"id":"34"},{"id":1,"percentComplete":"100"}],"action":"progressUpdate"}"#),vec![(34,74),(1,100)]);}
    #[test]fn invalid_or_unrelated_events(){for input in [r#"{"action":"progressUpdate","achievements":[{"id":1},{"percentComplete":100}]}"#,r#"{"nested":{"action":"progressUpdate"},"achievements":[{"id":1,"percentComplete":100}]}"#,r#"{"action":"progressUpdate","achievements":[{"id":1,"id":2,"percentComplete":100}]}"#,r#"{"action":"progressUpdate","achievements":[{"id":55,"percentComplete":100},{"id":1,"percentComplete":101}]}"#]{assert!(parse_update(input).is_empty());}}
}
