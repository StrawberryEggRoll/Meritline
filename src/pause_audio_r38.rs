// Original, short navigation tick, independent of the notification PlaySound channel.
// Trigger only after an actual pause-tab change. Never block the render/input loop.
use std::sync::{Arc,atomic::{AtomicBool,Ordering},mpsc::{sync_channel,SyncSender}};
use std::time::{Duration,Instant};
const WAV:&[u8]=include_bytes!("pause-tab-click.wav");
struct Request{volume:usize,at:Instant}
fn samples(volume:usize)->Vec<i16>{
    let level=volume.min(4) as i32;
    WAV[44..].chunks_exact(2).map(|b|((i16::from_le_bytes([b[0],b[1]]) as i32*level)/4) as i16).collect()
}
fn report(line:&str){
    #[cfg(not(test))] crate::runtime::log(line);
    #[cfg(test)] eprintln!("{line}");
}
pub(crate) struct NavSound{
    active:Arc<AtomicBool>,tx:Option<SyncSender<Request>>,failed:bool,
}
impl NavSound{
    pub(crate) fn new()->Self{Self{active:Arc::new(AtomicBool::new(false)),tx:None,failed:false}}
    pub(crate) fn set_active(&self,on:bool){self.active.store(on,Ordering::Release);}
    pub(crate) fn tick(&mut self,volume:usize)->bool{
        if self.failed||volume==0||!self.active.load(Ordering::Acquire){return false;}
        if self.tx.is_none(){
            let(tx,rx)=sync_channel::<Request>(1);let active=Arc::clone(&self.active);
            let started=std::thread::Builder::new().name("Meritline pause audio".into()).spawn(move||{
                while let Ok(req)=rx.recv(){
                    if !active.load(Ordering::Acquire)||req.at.elapsed()>Duration::from_millis(150){continue;}
                    let pcm=samples(req.volume);
                    #[cfg(windows)] let result=win::play(pcm,&active);
                    #[cfg(not(windows))] let result:Result<bool,u32>={let _=pcm;Ok(false)};
                    match result{
                        Ok(true)=>report("PAUSE06 R38 TAB AUDIO PLAY"),
                        Ok(false)=>{},
                        Err(code)=>{report(&format!("PAUSE06 R38 TAB AUDIO FAILED code={code}"));break;}
                    }
                }
            });
            if started.is_err(){self.failed=true;report("PAUSE06 R38 TAB AUDIO worker unavailable");return false;}
            self.tx=Some(tx);
        }
        if let Some(tx)=&self.tx{tx.try_send(Request{volume,at:Instant::now()}).is_ok()}else{false}
    }
}
impl Drop for NavSound{fn drop(&mut self){self.set_active(false);}}

#[cfg(windows)]
mod win{
    use super::*;
    use std::ffi::c_void;
    use std::ptr::{null_mut};
    type Handle=*mut c_void;
    const STILL_PLAYING:u32=33;
    #[repr(C)]
    struct WaveFormat{tag:u16,channels:u16,rate:u32,bytes_per_sec:u32,block_align:u16,bits:u16,extra:u16}
    #[repr(C)]
    struct WaveHdr{data:*mut i8,len:u32,recorded:u32,user:usize,flags:u32,loops:u32,next:*mut WaveHdr,reserved:usize}
    #[link(name="winmm")]
    extern "system"{
        fn waveOutOpen(out:*mut Handle,device:u32,fmt:*const WaveFormat,callback:usize,instance:usize,flags:u32)->u32;
        fn waveOutPrepareHeader(out:Handle,header:*mut WaveHdr,size:u32)->u32;
        fn waveOutWrite(out:Handle,header:*mut WaveHdr,size:u32)->u32;
        fn waveOutUnprepareHeader(out:Handle,header:*mut WaveHdr,size:u32)->u32;
        fn waveOutReset(out:Handle)->u32;
        fn waveOutClose(out:Handle)->u32;
    }
    pub(super) fn play(pcm:Vec<i16>,active:&AtomicBool)->Result<bool,u32>{
        let format=WaveFormat{tag:1,channels:1,rate:44100,bytes_per_sec:88200,block_align:2,bits:16,extra:0};
        let mut handle:Handle=null_mut();
        let mut pcm=pcm.into_boxed_slice();
        let mut header=Box::new(WaveHdr{data:pcm.as_mut_ptr().cast(),len:(pcm.len()*2) as u32,recorded:0,user:0,flags:0,loops:0,next:null_mut(),reserved:0});
        let size=std::mem::size_of::<WaveHdr>() as u32;
        let h=(&mut *header) as *mut WaveHdr;
        unsafe {
            let code=waveOutOpen(&mut handle,u32::MAX,&format,0,0,0);
            if code!=0{return Err(code);}
            let code=waveOutPrepareHeader(handle,h,size);
            if code!=0{let _=waveOutClose(handle);return Err(code);}
            let play=active.load(Ordering::Acquire);
            let write=if play{waveOutWrite(handle,h,size)}else{0};
            // Let the driver own the prepared memory until it explicitly releases it.
            // Do not read driver-written flags concurrently.
            let deadline=Instant::now()+Duration::from_millis(250);
            let mut cancelled=!play;
            if play&&write==0{std::thread::sleep(Duration::from_millis(5));}
            let mut unprepare=waveOutUnprepareHeader(handle,h,size);
            while unprepare==STILL_PLAYING&&Instant::now()<deadline&&active.load(Ordering::Acquire){
                std::thread::sleep(Duration::from_millis(5));
                unprepare=waveOutUnprepareHeader(handle,h,size);
            }
            if unprepare!=0{
                cancelled=true;
                let _=waveOutReset(handle);
                for _ in 0..20{
                    unprepare=waveOutUnprepareHeader(handle,h,size);
                    if unprepare==0{break;}
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            if unprepare!=0{
                // Driver did not release the buffer. Retain rather than free
                // driver-owned memory; the worker stops after this error.
                std::mem::forget(header);std::mem::forget(pcm);
                return Err(unprepare);
            }
            let close=waveOutClose(handle);
            if write!=0{return Err(write);}
            if close!=0{return Err(close);}
            Ok(play&&!cancelled)
        }
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn embedded_pcm(){
        assert_eq!(&WAV[0..4],b"RIFF");assert_eq!(&WAV[8..12],b"WAVE");
        assert_eq!(&WAV[36..40],b"data");assert_eq!(u32::from_le_bytes(WAV[24..28].try_into().unwrap()),44100);
        assert_eq!(u32::from_le_bytes(WAV[40..44].try_into().unwrap()) as usize,WAV.len()-44);
        let full=samples(4);assert!(full.len()>2000&&full.len()<3000);assert!(full.iter().all(|v|v.abs()<6000));
        assert!(full.iter().any(|v|*v!=0));assert!(samples(0).iter().all(|v|*v==0));
        assert_eq!(samples(2),full.iter().map(|x|x/2).collect::<Vec<_>>());
    }
}
