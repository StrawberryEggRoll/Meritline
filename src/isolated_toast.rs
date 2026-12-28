//! FIX9: no browser loader, COM, DComp or WebView2 linked into the game DLL.
//! Only a lazy, separate executable with piped control messages. The UI thread never waits on it.
use std::io::{BufRead, BufReader, Write};
use std::os::windows::{process::CommandExt, fs::OpenOptionsExt};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};
use crate::win::RECT;
#[cfg(not(feature="community-build"))]
static HOST: &[u8] = include_bytes!("isolated_assets/MeritlineToastHost.exe");
#[cfg(feature="community-build")]
static HOST: &[u8] = &[];
// HUB20: IPC geometry uses millionths of the game client, never virtualized desktop pixels.
const UNIT:i64=1_000_000;
type Pos = (i32,i32,i32,i32,u8);
fn fraction(v:i32,span:i32)->Option<i32>{
    if span<=0||v<0||v>span{return None;}
    Some(((i64::from(v)*UNIT+i64::from(span)/2)/i64::from(span)) as i32)
}
fn corner_code(c:crate::settings::Corner)->u8{use crate::settings::Corner::*;match c{TopLeft=>0,TopCenter=>1,TopRight=>2,BottomLeft=>3,BottomCenter=>4,BottomRight=>5}}
fn corner_name(c:crate::settings::Corner)->&'static str{["top-left","top-center","top-right","bottom-left","bottom-center","bottom-right"][corner_code(c) as usize]}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Event { Started, Done, Failed, Cancelled }
fn json(s:&str)->String {
    let mut out=String::from("\"");
    for c in s.chars(){match c{'"'=>out.push_str("\\\""),'\\'=>out.push_str("\\\\"),c if c<'\u{20}'||c=='\u{2028}'||c=='\u{2029}'=>out.push_str(&format!("\\u{:04x}",c as u32)),c=>out.push(c)}}out.push('"');out
}
// One browser session per game; no browser code runs inside LARP.
use std::sync::{Arc, atomic::{AtomicBool, AtomicU64, Ordering}};
enum Request { Play(u64, String, Pos, Sender<Event>), Place(u64, Pos), Stop(u64), Shutdown }
pub struct Service { tx:Sender<Request>, ready:Arc<AtomicBool>, alive:Arc<AtomicBool>, next:AtomicU64 }
impl Service {
    pub fn warm(game:usize)->Option<Self>{
        if HOST.is_empty(){return None;}
        let (tx,rx)=mpsc::channel();let ready=Arc::new(AtomicBool::new(false));let flag=ready.clone();let alive=Arc::new(AtomicBool::new(true));let running=alive.clone();
        std::thread::Builder::new().name("meritline-warm-host".into()).spawn(move||{run_host(game,rx,flag);running.store(false,Ordering::Release);}).ok()?;
        Some(Self{tx,ready,alive,next:AtomicU64::new(1)})
    }
    pub fn ready(&self)->bool{self.ready.load(Ordering::Acquire)}
    pub fn alive(&self)->bool{self.alive.load(Ordering::Acquire)}
}
impl Drop for Service {fn drop(&mut self){let _=self.tx.send(Request::Shutdown);}}
// Bounded, per-user slots: a crashed game cannot leave an unbounded number
// of new directories. The game and helper independently hold exclusive locks.
fn reserve_slot()->std::io::Result<(PathBuf,std::fs::File)>{
    let root=std::env::var_os("LOCALAPPDATA").filter(|s|!s.is_empty())
        .map(PathBuf::from).ok_or_else(||std::io::Error::other("LOCALAPPDATA unavailable"))?
        .join("Meritline").join("ToastHost");
    std::fs::create_dir_all(&root)?;
    for i in 0..8{
        let dir=root.join(format!("slot-{i}"));
        std::fs::create_dir_all(&dir)?;
        let lock=|name:&str|std::fs::OpenOptions::new().read(true).write(true).create(true)
            .truncate(false).share_mode(0).open(dir.join(name));
        let Ok(lease)=lock("game.lock") else{continue;};
        // The host may still be winding down after the parent process died.
        let Ok(host)=lock("host.lock") else{continue;};
        drop(host);
        return Ok((dir,lease));
    }
    Err(std::io::Error::other("all eight ToastHost slots are busy"))
}
fn run_host(game:usize, requests:Receiver<Request>, ready:Arc<AtomicBool>) {
    let result=(|| -> std::io::Result<()> {
        let (dir,_lease)=reserve_slot()?;
        let exe=dir.join("MeritlineToastHost.exe");
        // Reuse exact bytes. Replace only in a reserved, inactive slot, never
        // execute a partial extraction or use an arbitrary cached executable.
        if std::fs::read(&exe).ok().as_deref()!=Some(HOST){
            let staged=dir.join("MeritlineToastHost.new");
            let mut file=std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(&staged)?;
            file.write_all(HOST)?;file.sync_all()?;drop(file);
            std::fs::rename(&staged,&exe)?;
        }
        super::log("TOAST183 reusable host slot reserved");
        let mut child=Command::new(&exe).arg(std::process::id().to_string()).arg(game.to_string()).arg(dir.join("profile"))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x08000000).spawn()?;
        let mut input=child.stdin.take().expect("piped stdin");let output=child.stdout.take().expect("piped stdout");
        let (lines,line_rx)=mpsc::channel();
        let reader=std::thread::Builder::new().name("meritline-host-events".into()).spawn(move||{for line in BufReader::new(output).lines(){let Ok(line)=line else{break};if lines.send(line).is_err(){break;}}});
        if let Err(e)=reader{let _=child.kill();let _=child.wait();return Err(e);}
        let boot=Instant::now();let mut active:Option<(u64,Sender<Event>)>=None;
        let result=(|| -> std::io::Result<()> {loop {
            if child.try_wait()?.is_some(){break;}
            if !ready.load(Ordering::Acquire)&&boot.elapsed()>Duration::from_secs(25){break;}
            while let Ok(line)=line_rx.try_recv(){
                if line=="READY"{ready.store(true,Ordering::Release);super::log(&format!("FIX12 warm renderer ready in {}ms",boot.elapsed().as_millis()));continue;}
                if line.starts_with("HUB20_GEOMETRY "){super::log(&line);continue;}
                let Some((kind,id))=line.split_once(' ') else{super::log(&format!("FIX12 host: {line}"));continue;};
                let Ok(id)=id.parse::<u64>() else{continue;};
                if let Some((current,tx))=active.as_ref(){if *current==id{
                    let ev=match kind{"START"=>Event::Started,"DONE"=>Event::Done,"CANCEL"=>Event::Cancelled,"FAIL"=>Event::Failed,_=>continue};
                    let _=tx.send(ev);if ev!=Event::Started{active=None;}
                }}
            }
            match requests.recv_timeout(Duration::from_millis(8)){
                Ok(Request::Play(id,script,p,tx))=>{if let Some((_,old))=active.take(){let _=old.send(Event::Cancelled);}active=Some((id,tx));writeln!(input,"PLAY {id} {} {} {} {} {} {script}",p.0,p.1,p.2,p.3,p.4)?;input.flush()?;},
                Ok(Request::Place(id,p))=>{if active.as_ref().map(|a|a.0)==Some(id){writeln!(input,"PLACE {id} {} {} {} {} {}",p.0,p.1,p.2,p.3,p.4)?;input.flush()?;}},
                Ok(Request::Stop(id))=>{if active.as_ref().map(|a|a.0)==Some(id){writeln!(input,"STOP {id}")?;input.flush()?;active=None;}},
                Ok(Request::Shutdown)|Err(mpsc::RecvTimeoutError::Disconnected)=>break,
                Err(mpsc::RecvTimeoutError::Timeout)=>{}
            }
        }Ok(())})();
        ready.store(false,Ordering::Release);if let Some((_,tx))=active.take(){let _=tx.send(Event::Failed);}
        let _=writeln!(input,"QUIT");let _=input.flush();drop(input);
        let until=Instant::now()+Duration::from_secs(2);
        loop{
            if matches!(child.try_wait(),Ok(Some(_))){break;}
            if Instant::now()>=until{let _=child.kill();let _=child.wait();break;}
            std::thread::sleep(Duration::from_millis(50));
        }
        result
    })();
    ready.store(false,Ordering::Release);if let Err(e)=result{super::log(&format!("FIX12 host error: {e}"));}
}
pub struct Clip {pub style:usize,pub width:i32,pub height:i32,tx:Sender<Request>,rx:Receiver<Event>,id:u64,last:Pos,deadline:Instant,queued:Instant,pub started:bool}
impl Clip {
    fn position(style:usize,width:i32,height:i32,area:RECT,corner:crate::settings::Corner,client:RECT)->Option<Pos>{
        let cw=client.right-client.left;let ch=client.bottom-client.top;
        let rw=area.right-area.left;let rh=area.bottom-area.top;
        if cw<=0||ch<=0||rw<=0||rh<=0||width<=0||height<=0||area.left<client.left||area.top<client.top||area.right>client.right||area.bottom>client.bottom{return None;}
        let s=(cw as f32/1920.0).min(ch as f32/1080.0).min(rw as f32/width as f32).min(rh as f32/height as f32);
        if s<=0.0||!s.is_finite(){return None;}
        let w=((width as f32*s).round() as i32).clamp(1,rw);let h=((height as f32*s).round() as i32).clamp(1,rh);
        // Preserve original canvas size, animation and Xbox internal 24px anchor.
        let margin=(if style==2{0}else{(16.0*s).round() as i32}).min(rw-w).min(rh-h).max(0);
        let (x,y)=super::toast_origin(area,w,h,margin,corner);
        let left=fraction(x-client.left,cw)?;let top=fraction(y-client.top,ch)?;
        let right=fraction(x+w-client.left,cw)?;let bottom=fraction(y+h-client.top,ch)?;
        Some((left,top,right-left,bottom-top,corner_code(corner)))
    }
    pub fn launch(service:&Service,variant:&str,id:usize,preview:bool,hold:f32,area:RECT,corner:crate::settings::Corner,client:RECT)->Option<Self>{
        let (style,grade)=variant.split_once('-')?;
        let (style_id,width,height)=match style{"xbox"=>(2,672,294),"ps4"=>(3,554,100),"ps5"=>(4,680,136),_=>return None};
        let (title,score,description)=if preview{(crate::settings::new_text("Test notification","Testar notificação").to_owned(),if grade=="rare"{50}else{10},crate::settings::new_text("Notification preview","Prévia da notificação").to_owned())}else{if id>=crate::data::LIST.len(){return None;}let(t,s,d)=crate::locale::entry(id);(t,s,d.to_string())};
        let lang=if crate::locale::active()==crate::locale::Locale::Fr{"fr"}else{crate::settings::new_text("en","pt-BR")};
        let request_id=service.next.fetch_add(1,Ordering::Relaxed);
        let script=format!("window.meritlineHostPlay({{style:{},variant:{},grade:{},title:{},description:{},score:{},duration:{},language:{},corner:{},requestId:{}}})",json(style),json(grade),json(grade),json(&title),json(&description),score,hold.clamp(3.0,15.0),json(lang),json(corner_name(corner)),json(&request_id.to_string()));
        let pos=Self::position(style_id,width,height,area,corner,client)?;
        if !service.ready(){return None;}
        let (events,rx)=mpsc::channel();service.tx.send(Request::Play(request_id,script,pos,events)).ok()?;
        Some(Self{style:style_id,width,height,tx:service.tx.clone(),rx,id:request_id,last:pos,deadline:Instant::now()+Duration::from_millis(1500),queued:Instant::now(),started:false})
    }
    pub fn tick(&mut self,area:RECT,corner:crate::settings::Corner,client:RECT)->Option<Event>{
        match self.rx.try_recv(){
            Ok(Event::Started)=>{self.started=true;super::log(&format!("FIX12 toast start latency={}ms",self.queued.elapsed().as_millis()));self.deadline=Instant::now()+Duration::from_secs(25);return Some(Event::Started)},
            Ok(ev)=>return Some(ev),Err(TryRecvError::Disconnected)=>return Some(Event::Failed),Err(TryRecvError::Empty)=>{}
        }
        if Instant::now()>=self.deadline{return Some(Event::Failed);}
        let Some(p)=Self::position(self.style,self.width,self.height,area,corner,client) else{return Some(Event::Cancelled)};
        if p!=self.last{if self.tx.send(Request::Place(self.id,p)).is_err(){return Some(Event::Failed);}self.last=p;}
        None
    }
}
impl Drop for Clip{fn drop(&mut self){let _=self.tx.send(Request::Stop(self.id));}}
#[cfg(test)]
mod responsive_tests{
    use super::*;
    use crate::settings::Corner::*;
    fn physical(p:Pos,w:i32,h:i32)->(i32,i32,i32,i32){
        let cv=|v:i32,n:i32|((i64::from(v)*i64::from(n)+UNIT/2)/UNIT) as i32;
        let x=cv(p.0,w);let y=cv(p.1,h);(x,y,cv(p.0+p.2,w)-x,cv(p.1+p.3,h)-y)
    }
    #[test]fn same_anchor_at_4k_dpi_scales(){
        for (style,w,h) in [(2,672,294),(3,554,100),(4,680,136)]{
            for corner in [TopLeft,TopCenter,TopRight,BottomLeft,BottomCenter,BottomRight]{
                let mut baseline=None;
                for (cw,ch) in [(3840,2160),(3072,1728),(2560,1440),(1920,1080)]{
                    let r=RECT{left:-1200,top:50,right:-1200+cw,bottom:50+ch};
                    let p=Clip::position(style,w,h,r,corner,r).unwrap();let b=physical(p,3840,2160);
                    if let Some(a)=baseline{let a:(i32,i32,i32,i32)=a;for d in [a.0-b.0,a.1-b.1,a.2-b.2,a.3-b.3]{assert!(d.abs()<=3);}}else{baseline=Some(b);}
                    assert!(b.0>=0&&b.1>=0&&b.0+b.2<=3840&&b.1+b.3<=2160);
                }
            }
        }
    }
    #[test]fn sidebar_and_window_origin(){
        let r=RECT{left:-1920,top:100,right:0,bottom:1180};
        let area=RECT{left:r.left+344,..r};
        let p=Clip::position(4,680,136,area,TopLeft,r).unwrap();
        assert_eq!(physical(p,1920,1080),(360,16,680,136));
        let p=Clip::position(2,672,294,area,BottomCenter,r).unwrap();
        assert_eq!(physical(p,1920,1080),(796,786,672,294));
    }
}
