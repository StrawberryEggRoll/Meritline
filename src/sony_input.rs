//! Experimental native PS5 digital input. Reads a shared HID handle; never sends
//! reports, registers Raw Input, installs drivers or changes the controller mode.
//! One Sony controller occupies its own slot, separate from the four XInput slots.
#[path="pad_reports.rs"]
mod pad_reports;
pub(crate) use pad_reports::{neutralize_report,cross_down,clear_cross};
use std::{ffi::c_void, mem::size_of, ptr::null_mut, sync::Mutex, thread, time::{Duration, Instant}};
type Handle = *mut c_void;
const BAD_HANDLE: Handle = usize::MAX as Handle;
const ERROR_UINT: u32 = u32::MAX;
const DEVICE_INFO:u32=0x2000000b;
const DEVICE_NAME:u32=0x20000007;
#[repr(C)]
#[derive(Clone, Copy)]
struct RawDevice { handle:Handle, kind:u32 }
#[repr(C)]
struct RawInfo { size:u32, kind:u32, data:[u32;6] }
#[link(name="user32")]
extern "system" {
    fn GetRawInputDeviceList(list:*mut RawDevice,count:*mut u32,size:u32)->u32;
    fn GetRawInputDeviceInfoW(device:Handle,command:u32,data:*mut c_void,size:*mut u32)->u32;
}
#[link(name="kernel32")]
extern "system" {
    fn CreateFileW(path:*const u16,access:u32,share:u32,security:Handle,creation:u32,flags:u32,template:Handle)->Handle;
    fn ReadFile(handle:Handle,buffer:*mut c_void,size:u32,read:*mut u32,overlapped:Handle)->i32;
    fn CloseHandle(handle:Handle)->i32;
}
#[link(name="hid")]
extern "system" {
    fn HidD_GetPreparsedData(handle:Handle,data:*mut Handle)->u8;
    fn HidD_FreePreparsedData(data:Handle)->u8;
    fn HidP_GetCaps(data:Handle,caps:*mut u16)->i32;
}
static SAMPLE:Mutex<Option<(Instant,u16)>>=Mutex::new(None);
fn publish(sample:Option<u16>) { if let Ok(mut s)=SAMPLE.lock(){*s=sample.map(|b|(Instant::now(),b));} }
static STICK:Mutex<Option<(Instant,(u8,u8))>>=Mutex::new(None);
/// Left stick in -1..1, up and right positive.
pub fn stick()->Option<(f32,f32)>{
    let axis=|v:u8|((v as f32-128.)/127.).clamp(-1.,1.);
    STICK.lock().ok().and_then(|s|s.as_ref().filter(|(at,_)|at.elapsed()<Duration::from_millis(350)).map(|(_,(x,y))|(axis(*x),-axis(*y))))
}
pub fn latest()->Option<u16>{SAMPLE.lock().ok().and_then(|s|s.as_ref().filter(|(at,_)|at.elapsed()<Duration::from_millis(350)).map(|(_,b)|*b))}

// Input-report offsets are protocol facts documented at https://nondebug.github.io/dualsense/.
// Basic Bluetooth report 1 may be padded by Windows to the collection's maximum size.
// For this pilot it is deliberately ignored; only USB and extended BT are accepted.
fn decode(pid:u32,report:&[u8])->Option<u16>{
    let offset=pad_reports::button_offset(pid,report)?;
    let face=report[offset]; let shoulders=report[offset+1]; let special=report[offset+2];
    let mut mask=match face&15 {0=>1,1=>9,2=>8,3=>10,4=>2,5=>6,6=>4,7=>5,_=>0};
    for (input,output) in [(0x10,0x4000),(0x20,0x1000),(0x40,0x2000),(0x80,0x8000)] {
        if face&input!=0{mask|=output;}
    }
    for (input,output) in [(1,0x100),(2,0x200),(0x10,0x20),(0x20,0x10),(0x40,0x40),(0x80,0x80)] {
        if shoulders&input!=0{mask|=output;}
    }
    if special&1!=0{mask|=0x400;}
    Some(mask)
}
struct Device(Handle);
impl Drop for Device { fn drop(&mut self){unsafe{CloseHandle(self.0);}} }
fn discover()->Vec<(Vec<u16>,u32)>{
    let mut out=Vec::new();
    unsafe{
        let entry=size_of::<RawDevice>() as u32; let mut count=0;
        if GetRawInputDeviceList(null_mut(),&mut count,entry)==ERROR_UINT||count==0||count>4096{return out;}
        let mut list=vec![RawDevice{handle:null_mut(),kind:0};count as usize];
        let n=GetRawInputDeviceList(list.as_mut_ptr(),&mut count,entry);
        if n==ERROR_UINT||n as usize>list.len(){return out;}
        for item in list.into_iter().take(n as usize).filter(|d|d.kind==2){
            let mut info=RawInfo{size:size_of::<RawInfo>() as u32,kind:0,data:[0;6]}; let mut bytes=info.size;
            if GetRawInputDeviceInfoW(item.handle,DEVICE_INFO,(&mut info as *mut RawInfo).cast(),&mut bytes)==ERROR_UINT{continue;}
            if info.kind!=2||info.data[0]!=0x054c||!matches!(info.data[1],0x0ce6|0x0df2|0x05c4|0x09cc|0x0ba0)||info.data[3]&0xffff!=1||!matches!(info.data[3]>>16,4|5){continue;}
            let mut len=0;
            if GetRawInputDeviceInfoW(item.handle,DEVICE_NAME,null_mut(),&mut len)==ERROR_UINT||len==0||len>32768{continue;}
            let mut path=vec![0u16;len as usize+1]; let mut capacity=path.len() as u32;
            if GetRawInputDeviceInfoW(item.handle,DEVICE_NAME,path.as_mut_ptr().cast(),&mut capacity)!=ERROR_UINT{out.push((path,info.data[1]));}
        }
    }
    out.sort_by_key(|(_,pid)|if *pid==0x0df2{0}else{1});out
}
fn connect(path:&[u16])->Option<(Device,usize)>{unsafe{
    let handle=CreateFileW(path.as_ptr(),0x80000000,3,null_mut(),3,0,null_mut());
    if handle==BAD_HANDLE||handle.is_null(){return None;}
    let dev=Device(handle);let mut prep=null_mut();
    if HidD_GetPreparsedData(handle,&mut prep)==0||prep.is_null(){return None;}
    let mut caps=[0u16;32];let status=HidP_GetCaps(prep,caps.as_mut_ptr());HidD_FreePreparsedData(prep);
    let len=caps[2] as usize;
    if status!=0x00110000||!matches!(len,10|64|78){return None;}
    Some((dev,len))
}}
fn worker(){
    let mut missing_logged=false;
    loop{
        let devices=discover();
        if devices.is_empty() {if !missing_logged {crate::runtime::log("FIX13 native PS: no visible Sony HID; DS4Windows/HidHide may expose only a virtual controller");missing_logged=true;}}else{missing_logged=false;}
        for (path,pid) in devices {
            let Some((dev,len))=connect(&path) else{continue;};
            crate::runtime::log(&format!("native PS: opened {:04x}; report length={len}",pid));
            let mut report=vec![0u8;len];let mut announced=false;let mut unknown=false;
            loop{
                let mut count=0;
                if unsafe{ReadFile(dev.0,report.as_mut_ptr().cast(),len as u32,&mut count,null_mut())}==0||count==0||count as usize>len{break;}
                if let Some(mask)=decode(pid,&report[..count as usize]){
                    if !announced{crate::runtime::log("native PS: recognized input report; PS button enabled");announced=true;}
                    if let Ok(mut s)=STICK.lock(){*s=pad_reports::left_stick(pid,&report[..count as usize]).map(|v|(Instant::now(),v));}
                    publish(Some(mask));
                }else{
                    publish(None);
                    if !unknown{crate::runtime::log(&format!("native PS: unsupported report id=0x{:02x}, length={count}",report[0]));unknown=true;}
                }
            }
            publish(None);crate::runtime::log("native PS: connection closed");
        }
        thread::sleep(Duration::from_secs(2));
    }
}
pub fn start(){if thread::Builder::new().name("meritline-sony-hid".into()).spawn(worker).is_err(){crate::runtime::log("native PS: worker unavailable");}}
#[cfg(test)]
mod tests{
    #[test]fn ds4_guide_usb_and_bluetooth(){
        let mut usb=[0;64];usb[0]=1;usb[5]=8;usb[7]=1;
        assert_eq!(super::decode(0x05c4,&usb),Some(0x400));
        let mut bt=[0;78];bt[0]=0x11;bt[7]=8;bt[9]=1;
        assert_eq!(super::decode(0x09cc,&bt),Some(0x400));
    }
    use super::*;
    #[test]fn left_stick_bytes(){
        let mut usb=[0;64];usb[0]=1;usb[1]=10;usb[2]=250;assert_eq!(pad_reports::left_stick(0x0ce6,&usb),Some((10,250)));
        let mut bt=[0;78];bt[0]=0x11;bt[3]=128;bt[4]=0;assert_eq!(pad_reports::left_stick(0x09cc,&bt),Some((128,0)));
    }
    #[test]fn usb_ps_and_navigation(){let mut r=[0;64];r[0]=1;r[8]=8;assert_eq!(decode(0x0ce6,&r),Some(0));r[8]=0x21;r[9]=3;r[10]=1;assert_eq!(decode(0x0ce6,&r),Some(0x1709));}
    #[test]fn extended_bt(){let mut r=[0;78];r[0]=0x31;r[9]=0x48;assert_eq!(decode(0x0ce6,&r),Some(0x2000));r[0]=1;assert_eq!(decode(0x0ce6,&r),Some(1));assert_eq!(decode(0x0ce6,&r[..3]),None);}
}
