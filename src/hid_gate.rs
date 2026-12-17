//! Host IAT only. Never cancels IO, changes its return value, intercepts the
//! overlay's own reads, writes to the hardware, or modifies a pending buffer.
use super::{active,log,confirm_sample,NATIVE_WINDOW};
static CROSS:AtomicUsize=AtomicUsize::new(0);
static SAMPLES:AtomicUsize=AtomicUsize::new(0);
use std::{collections::HashMap,ffi::c_void,sync::{Mutex,OnceLock},sync::atomic::{AtomicUsize,Ordering}};
type H=*mut c_void;
pub(super) static READ:AtomicUsize=AtomicUsize::new(0);
pub(super) static RESULT:AtomicUsize=AtomicUsize::new(0);
pub(super) static RESULT_EX:AtomicUsize=AtomicUsize::new(0);
static VERIFIED:AtomicUsize=AtomicUsize::new(0);
pub(super) fn mark(name:&str){let bit=match name{"ReadFile"=>1,"GetOverlappedResult"=>2,"GetOverlappedResultEx"=>4,_=>0};if bit!=0{VERIFIED.fetch_or(bit,Ordering::Release);}}
pub(super) fn verified(bit:usize)->bool{VERIFIED.load(Ordering::Acquire)&bit!=0}
static COUNT:AtomicUsize=AtomicUsize::new(0);
#[repr(C)]struct Attributes{size:u32,vid:u16,pid:u16,version:u16}
#[link(name="hid")]extern "system"{fn HidD_GetAttributes(h:H,a:*mut Attributes)->u8;}
#[link(name="kernel32")]extern "system"{fn GetLastError()->u32;fn SetLastError(e:u32);}
#[derive(Clone,Copy)]struct Pending{buf:usize,len:usize,pid:u32}
static PENDING:OnceLock<Mutex<HashMap<(usize,usize),Pending>>>=OnceLock::new();
fn pending()->&'static Mutex<HashMap<(usize,usize),Pending>>{PENDING.get_or_init(||Mutex::new(HashMap::new()))}
fn known_pid(h:H,n:u32)->Option<u32>{
    if !matches!(n,10|64|78){return None;}
    let mut a=Attributes{size:std::mem::size_of::<Attributes>() as u32,vid:0,pid:0,version:0};
    let ok=unsafe{HidD_GetAttributes(h,&mut a)};
    (ok!=0&&a.vid==0x054c&&matches!(a.pid,0x05c4|0x09cc|0x0ba0|0x0ce6|0x0df2)).then_some(a.pid as u32)
}
unsafe fn neutral(p:Pending,got:u32){
    if got>0&&(got as usize)<=p.len&&p.buf!=0 {
        let r=std::slice::from_raw_parts_mut(p.buf as *mut u8,got as usize);
        if let Some(down)=crate::sony_input::cross_down(p.pid,r){
            if SAMPLES.fetch_add(1,Ordering::Relaxed)==0 {log("PAUSE06 R45M Sony host report recognized");}
            if confirm_sample(&CROSS,down,2,"R45M-sony-cross"){
                crate::sony_input::clear_cross(p.pid,r);
            }
        }
        if active()&&crate::sony_input::neutralize_report(p.pid,r){COUNT.fetch_add(1,Ordering::Relaxed);}
    }
}
fn take(h:H,ov:H)->Option<Pending>{pending().lock().ok()?.remove(&(h as usize,ov as usize))}
pub(super) fn report(){let n=COUNT.swap(0,Ordering::Relaxed);log(&format!("FIX13 input lock: Sony HID reports neutralized={n}"));}
pub(super) unsafe extern "system" fn read(h:H,buf:*mut c_void,n:u32,got:*mut u32,ov:H)->i32{
    let f:unsafe extern "system" fn(H,*mut c_void,u32,*mut u32,H)->i32=std::mem::transmute(READ.load(Ordering::Acquire));
    // Identify only candidate reads; restore the caller's last-error before real IO.
    let saved=GetLastError();
    let p=if !buf.is_null()&&(active()||NATIVE_WINDOW.load(Ordering::Acquire)!=0||CROSS.load(Ordering::Acquire)!=0)&&(ov.is_null()||verified(2)||verified(4)){known_pid(h,n).map(|pid|Pending{buf:buf as usize,len:n as usize,pid})}else{None};
    if !ov.is_null(){if let Ok(mut m)=pending().lock(){let key=(h as usize,ov as usize);m.remove(&key);if let Some(p)=p{if m.len()<128{m.insert(key,p);}}}}
    SetLastError(saved);
    let ret=f(h,buf,n,got,ov);let err=GetLastError();
    if ov.is_null(){if ret!=0&&!got.is_null(){if let Some(p)=p{neutral(p,*got);}}}
    else if ret==0&&err!=997{let _=take(h,ov);}
    // For overlapped reads the completion call owns the buffer, even on immediate success.
    SetLastError(err);ret
}
unsafe fn complete(h:H,ov:H,got:*mut u32,ret:i32,err:u32){
    if ret!=0{if let Some(p)=take(h,ov){if !got.is_null(){neutral(p,*got);}}}
    else if !matches!(err,996|997|258|192){let _=take(h,ov);}
}
pub(super) unsafe extern "system" fn result(h:H,ov:H,got:*mut u32,wait:i32)->i32{
    let f:unsafe extern "system" fn(H,H,*mut u32,i32)->i32=std::mem::transmute(RESULT.load(Ordering::Acquire));
    let ret=f(h,ov,got,wait);let err=GetLastError();complete(h,ov,got,ret,err);SetLastError(err);ret
}
pub(super) unsafe extern "system" fn result_ex(h:H,ov:H,got:*mut u32,ms:u32,alert:i32)->i32{
    let f:unsafe extern "system" fn(H,H,*mut u32,u32,i32)->i32=std::mem::transmute(RESULT_EX.load(Ordering::Acquire));
    let ret=f(h,ov,got,ms,alert);let err=GetLastError();complete(h,ov,got,ret,err);SetLastError(err);ret
}
