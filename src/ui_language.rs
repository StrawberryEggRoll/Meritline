//! Read the LARP F10 language setting, independently of the game save.
use crate::locale::{self, Locale};
use std::io::Read;
fn parse_ini(s:&str)->Option<String> {
    s.lines().filter_map(|line| {
        let line=line.trim_start_matches('\u{feff}').split(';').next()?.split('#').next()?.trim();
        let (key,value)=line.split_once('=')?;
        if !key.trim().eq_ignore_ascii_case("language") {return None;}
        let value=value.trim().trim_matches('"');
        if value.is_empty(){None}else{Some(value.to_owned())}
    }).last()
}
#[cfg(windows)]
fn system_ui()->Locale {
    // Windows UI language, only when the user explicitly chooses LARP's auto mode.
    let id=unsafe { crate::win::GetUserDefaultUILanguage() };
    match id & 0x03ff {
        0x04=>if matches!(id,0x0404|0x0c04|0x1404){Locale::ZhTw}else{Locale::ZhCn},
        0x07=>Locale::De,0x0a=>Locale::Es,0x0c=>Locale::Fr,0x15=>Locale::Pl,
        0x16=>Locale::Pt,0x1f=>Locale::Tr,_=>Locale::En,
    }
}
#[cfg(not(windows))]
fn system_ui()->Locale {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            let tag = val.split('.').next().unwrap_or(&val).replace('_', "-");
            let l = locale::from_tag(&tag);
            if l != Locale::Unknown {
                return l;
            }
        }
    }
    Locale::En
}
fn resolved(s:&str)->Locale {
    if s.eq_ignore_ascii_case("auto"){return system_ui();}
    let l=locale::from_tag(s);
    if l==Locale::Unknown {Locale::En}else{l}
}
pub fn read()->Locale {
    // The persisted, explicit F10 choice takes precedence, so live changes are reflected.
    if let Some(root)=crate::profile_language::data_root(){
        if let Ok(f)=std::fs::File::open(root.join("7952987A").join("settings.ini")){
            let mut b=Vec::new();
            if f.take(256*1024+1).read_to_end(&mut b).is_ok() && b.len()<=256*1024 {
                if let Ok(s)=std::str::from_utf8(&b){if let Some(v)=parse_ini(s){return resolved(&v);}}
            }
        }
    }
    let mut args=std::env::args_os().skip(1);
    while let Some(arg)=args.next(){
        let a=arg.to_string_lossy();
        if let Some(v)=a.strip_prefix("--lang="){return resolved(v);}
        if a=="--lang" {if let Some(v)=args.next(){return resolved(&v.to_string_lossy());}}
    }
    if let Ok(v)=std::env::var("LARP_LANGUAGE"){return resolved(&v);}
    // LARP's launcher labels default as English. No game-language fallback.
    Locale::En
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn exact_key(){
        assert_eq!(parse_ini("\u{feff}[picture]\n; language = pl\nother_language=es\n language = pt-BR ; note\n"),Some("pt-BR".into()));
        assert_eq!(parse_ini("; supported language=pt-br\n"),None);
        assert_eq!(parse_ini("language=de\nlanguage=fr"),Some("fr".into()));
    }
}
