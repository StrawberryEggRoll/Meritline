// Meritline pause-only updater; no network or disk work on the render thread.
use std::sync::{Mutex,atomic::{AtomicU64,Ordering}};
pub const VERSION:&str=env!("CARGO_PKG_VERSION");
#[derive(Clone,Debug,PartialEq,Eq)]
pub enum State{Idle,Checking,Current,Available(String,String,u64),Downloading,Restart(String),Error}
static STATE:Mutex<State>=Mutex::new(State::Idle);
static REV:AtomicU64=AtomicU64::new(0);
pub fn revision()->u64{REV.load(Ordering::Acquire)}
pub fn state()->State{STATE.lock().map(|v|v.clone()).unwrap_or(State::Error)}
fn set(value:State){if let Ok(mut v)=STATE.lock(){*v=value;REV.fetch_add(1,Ordering::Release);}}
pub fn version(s:&str)->Option<[u32;3]>{
    let mut result=[0;3];let mut parts=s.split('.');
    for n in &mut result{
        let p=parts.next()?;
        if p.is_empty()||p.len()>9||!p.bytes().all(|c|c.is_ascii_digit())||(p.len()>1&&p.starts_with('0')){return None;}
        *n=p.parse().ok()?;
    }
    if parts.next().is_some(){None}else{Some(result)}
}
fn parse(s:&str,current:&str)->State{
    if s.trim()=="CURRENT"{return State::Current;}
    let fields:Vec<_>=s.trim().split('|').collect();
    if fields.len()!=4||fields[0]!="AVAILABLE"{return State::Error;}
    let (Some(v),Some(c))=(version(fields[1]),version(current))else{return State::Error;};
    if v<=c||fields[2].len()!=64||!fields[2].bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return State::Error;}
    let Ok(size)=fields[3].parse::<u64>()else{return State::Error;};
    if !(512..=64*1024*1024).contains(&size){return State::Error;}
    State::Available(fields[1].into(),fields[2].into(),size)
}
#[cfg(windows)]
mod worker{
    use super::*;
    use std::{path::PathBuf,process::{Command,Stdio},os::windows::{process::CommandExt,ffi::OsStringExt},ffi::{c_void,OsString},time::{Duration,SystemTime,UNIX_EPOCH}};
    #[link(name="kernel32")]
    extern "system"{
        fn GetModuleHandleExW(flags:u32,address:*const u16,module:*mut *mut c_void)->i32;
        fn GetModuleFileNameW(module:*mut c_void,filename:*mut u16,size:u32)->u32;
        fn GetSystemDirectoryW(buffer:*mut u16,size:u32)->u32;
    }
    fn module_path()->Option<PathBuf>{
        let mut module=std::ptr::null_mut();
        let mut buf=vec![0u16;32768];
        unsafe{
            if GetModuleHandleExW(6,module_path as *const () as *const u16,&mut module)==0{return None;}
            let n=GetModuleFileNameW(module,buf.as_mut_ptr(),buf.len() as u32) as usize;
            if n==0||n>=buf.len(){return None;}
            Some(PathBuf::from(OsString::from_wide(&buf[..n])))
        }
    }
    fn encoded_script()->String{
        // UTF-16LE transport for PowerShell's documented EncodedCommand option;
        // the exact readable source is packaged, never downloaded.
        let bytes:Vec<u8>=include_str!("update_worker_r45.ps1").encode_utf16().flat_map(u16::to_le_bytes).collect();
        let alphabet=b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out=String::new();
        for c in bytes.chunks(3){
            let a=c[0] as usize;let b=*c.get(1).unwrap_or(&0) as usize;let d=*c.get(2).unwrap_or(&0) as usize;
            out.push(alphabet[a>>2] as char);out.push(alphabet[((a&3)<<4)|(b>>4)] as char);
            out.push(if c.len()>1{alphabet[((b&15)<<2)|(d>>6)] as char}else{'='});
            out.push(if c.len()>2{alphabet[d&63] as char}else{'='});
        }out
    }
    fn command(mode:&str)->Option<Command>{
        let mut buf=[0u16;32768];let n=unsafe{GetSystemDirectoryW(buf.as_mut_ptr(),buf.len() as u32)} as usize;
        if n==0||n>=buf.len(){return None;}
        let dir=PathBuf::from(OsString::from_wide(&buf[..n]));
        let exe=dir.join("WindowsPowerShell").join("v1.0").join("powershell.exe");
        let mut cmd=Command::new(exe);
        cmd.args(["-NoLogo","-NoProfile","-NonInteractive","-EncodedCommand",&encoded_script()])
            .creation_flags(0x08000000).stdin(Stdio::null())
            .env("MERITLINE_R45_MODE",mode).env("MERITLINE_R45_CURRENT",VERSION);
        Some(cmd)
    }
    pub fn check()->State{
        let Some(mut cmd)=command("check")else{return State::Error;};
        match cmd.output(){
            Ok(out)=>{
                #[cfg(not(test))]
                crate::runtime::log(&format!("PAUSE06 R45 UPDATE CHECK exit={:?} stderr={}",out.status.code(),String::from_utf8_lossy(&out.stderr).chars().take(600).collect::<String>()));
                if out.status.success(){parse(&String::from_utf8_lossy(&out.stdout),VERSION)}else{State::Error}
            },Err(e)=>{
                #[cfg(not(test))]
                crate::runtime::log(&format!("PAUSE06 R45 UPDATE SPAWN FAILED {e}"));
                State::Error
            }
        }
    }
    pub fn install(v:String,d:String,size:u64)->State{
        let Some(target)=module_path()else{return State::Error;};
        if !target.file_name().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("Achievements.dll")){return State::Error;}
        let stamp=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let dir=std::env::temp_dir().join(format!("Meritline-R45-{}-{stamp}",std::process::id()));
        if std::fs::create_dir(&dir).is_err(){return State::Error;}
        let Some(mut cmd)=command("install")else{let _=std::fs::remove_dir(&dir);return State::Error;};
        cmd.env("MERITLINE_R45_DLL",&target).env("MERITLINE_R45_STAGE",&dir)
            .env("MERITLINE_R45_PID",std::process::id().to_string())
            .env("MERITLINE_R45_EXPECTED",format!("{v}|{d}|{size}"))
            .stdout(Stdio::null()).stderr(Stdio::null());
        let Ok(mut child)=cmd.spawn()else{let _=std::fs::remove_dir(&dir);return State::Error;};
        loop{
            match child.try_wait(){
                Ok(Some(_))=>{let _=std::fs::remove_file(dir.join("ready"));let _=std::fs::remove_dir(&dir);return State::Error;}
                Err(_)=>return State::Error,
                Ok(None)=>{}
            }
            if std::fs::read_to_string(dir.join("ready")).ok().as_deref()==Some(v.as_str()){
                // The independent process owns the verified file and waits on
                // the original host handle. It remains alive after game exit.
                set(State::Restart(v.clone()));
                #[cfg(not(test))]
                crate::runtime::log("PAUSE06 R45 UPDATE READY; exit game to install");
                let _=child.wait();
                let _=std::fs::remove_file(dir.join("ready"));let _=std::fs::remove_dir(&dir);
                return State::Error; // unexpected helper exit while game still running
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}
// Automatic check once per game session, without ever initiating a download.
pub fn auto_check(){
    use std::sync::atomic::AtomicBool;
    static STARTED:AtomicBool=AtomicBool::new(false);
    if STARTED.swap(true,Ordering::AcqRel){return;}
    if matches!(state(),State::Idle){let _=activate(None);}
}
pub fn activate(seen:Option<u64>)->bool{
    let prior=state();
    match prior{
        State::Checking|State::Downloading|State::Restart(_)=>false,
        State::Available(v,d,size)=>{
            if seen!=Some(revision()){return true;} // draw the offer before accepting it
            set(State::Downloading);
            #[cfg(windows)] if std::thread::Builder::new().name("meritline-update".into()).spawn(move||set(worker::install(v,d,size))).is_err(){set(State::Error);}
            #[cfg(not(windows))] {let _=(v,d,size);set(State::Error);}
            true
        }
        _=>{
            set(State::Checking);
            #[cfg(windows)] if std::thread::Builder::new().name("meritline-update-check".into()).spawn(||set(worker::check())).is_err(){set(State::Error);}
            #[cfg(not(windows))] set(State::Error);
            true
        }
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn strict_versions(){assert_eq!(version("1.10.0"),Some([1,10,0]));for x in ["v1.2.3","1.2","01.2.3","1.2.3-beta","1.2.3.4","-1.2.3","1.2.9999999999"]{assert_eq!(version(x),None);}}
    #[test]fn check_protocol(){let hash="a".repeat(64);assert_eq!(parse("CURRENT","1.5.0"),State::Current);assert_eq!(parse(&format!("AVAILABLE|1.10.0|{hash}|4096"),"1.5.0"),State::Available("1.10.0".into(),hash.clone(),4096));for x in [format!("AVAILABLE|1.4.9|{hash}|4096"),format!("AVAILABLE|1.5.0|{hash}|4096"),format!("AVAILABLE|1.6.0|{hash}|1"),"AVAILABLE|1.6.0|bad|4096".into()]{assert_eq!(parse(&x,"1.5.0"),State::Error);}}
}
