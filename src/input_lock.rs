//! Experimental host-only input gate. Discover PE imports by name and verify
//! their resolved exports. Never hook SDL globally or patch executable code.
//! Unknown or ambiguous paths fail open. The overlay keeps its own input APIs.
use super::{images, log, patch_if, read_slot};
#[path="hid_gate.rs"]
mod hid_gate;
use crate::win::*;
use std::ffi::{c_void,CStr};
use std::sync::atomic::{AtomicBool,AtomicUsize,Ordering};
use std::sync::{Mutex,OnceLock};
use std::time::{Duration,Instant};

static HOST:AtomicUsize=AtomicUsize::new(0);
static DATA_START:AtomicUsize=AtomicUsize::new(0);
static DATA_END:AtomicUsize=AtomicUsize::new(0);
static GATE_READY:AtomicBool=AtomicBool::new(false);
static COUNT_KEY:AtomicUsize=AtomicUsize::new(0);
static COUNT_RAW:AtomicUsize=AtomicUsize::new(0);
static COUNT_RAW_HID:AtomicUsize=AtomicUsize::new(0);
static COUNT_PAD:AtomicUsize=AtomicUsize::new(0);
static COUNT_DISPATCH:AtomicUsize=AtomicUsize::new(0);
static COUNT_SDL_BUTTON:AtomicUsize=AtomicUsize::new(0);
static COUNT_SDL_AXIS:AtomicUsize=AtomicUsize::new(0);
fn report_counts(){
    hid_gate::report();
    let [key,raw,pad,msg,button,axis]=[&COUNT_KEY,&COUNT_RAW,&COUNT_PAD,&COUNT_DISPATCH,&COUNT_SDL_BUTTON,&COUNT_SDL_AXIS].map(|v|v.swap(0,Ordering::Relaxed));
    let hid=COUNT_RAW_HID.swap(0,Ordering::Relaxed);
    log(&format!("input lock: blocked calls key={key} raw={raw} xinput={pad} messages={msg} sdl_button={button} sdl_axis={axis}; unfiltered_raw_hid={hid}"));
}
static GAME:AtomicUsize=AtomicUsize::new(0);
// R35: host-only physical confirm interception. The overlay reads its
// own unmodified input, and the other host controls remain untouched.
static NATIVE_WINDOW:AtomicUsize=AtomicUsize::new(0);
static NATIVE_ARMED:AtomicBool=AtomicBool::new(false);
static NATIVE_OVERLAY:AtomicBool=AtomicBool::new(false);
static CONFIRM_EDGES:AtomicUsize=AtomicUsize::new(0);
static CONFIRM_PADS:[AtomicUsize;4]=[AtomicUsize::new(0),AtomicUsize::new(0),AtomicUsize::new(0),AtomicUsize::new(0)];
static CONFIRM_SDL:AtomicUsize=AtomicUsize::new(0);
static MOUSE_EVENT:AtomicUsize=AtomicUsize::new(0);
static MOUSE_RAW:AtomicUsize=AtomicUsize::new(0);
static MOUSE_DISPATCH:AtomicUsize=AtomicUsize::new(0);
// One shared mouse transaction across polling and queued host events.
static MOUSE_HANDOFF:Mutex<Option<Instant>>=Mutex::new(None);
fn mouse_handoff_start(){
    if let Ok(mut t)=MOUSE_HANDOFF.lock(){*t=Some(Instant::now());}
}
fn mouse_handoff_active()->bool{
    if !native_foreground(){if let Ok(mut t)=MOUSE_HANDOFF.lock(){*t=None;}return false;}
    if pat22_guard() || PAT21_PRESS.load(Ordering::Acquire)||PAT21_PENDING.load(Ordering::Acquire){return true;}
    let Ok(mut t)=MOUSE_HANDOFF.lock() else{return false;};
    if let Some(last)=*t{
        if unsafe{GetAsyncKeyState(1)}<0 {*t=Some(Instant::now());return true;}
        if last.elapsed()<Duration::from_millis(350){return true;}
        *t=None;
    }
    false
}
pub(super) fn suppress_entry_mouse()->bool{mouse_handoff_active()}
static CONFIRM_MOUSE:AtomicUsize=AtomicUsize::new(0);
static CONFIRM_ENTER:AtomicUsize=AtomicUsize::new(0);
static SDL_MOUSE:AtomicUsize=AtomicUsize::new(0);
static SDL_EVENT:AtomicUsize=AtomicUsize::new(0);
static DESKTOP_SCAN:AtomicBool=AtomicBool::new(false);
static CONFIRM_SDL_OWNER:AtomicUsize=AtomicUsize::new(0);
// PAT21: dedicated message pump, foreground-only hook and atomic callback.
static PAT21_INIT:OnceLock<()>=OnceLock::new();
static PAT21_ELIGIBLE:AtomicBool=AtomicBool::new(false);
static PAT21_PRESS:AtomicBool=AtomicBool::new(false);
static PAT21_PENDING:AtomicBool=AtomicBool::new(false);
// PAT22: mouse-only transition ownership; no waiting or logging in callback.
static PAT22_UNTIL:AtomicUsize=AtomicUsize::new(0);
static PAT22_OWNED:AtomicBool=AtomicBool::new(false);
static PAT22_OVERLAY:AtomicBool=AtomicBool::new(false);
fn pat22_guard()->bool {
    let until=PAT22_UNTIL.load(Ordering::Acquire);
    until!=0 && (unsafe{pat21_clock()} as usize)<until
}
fn pat22_extend(ms:usize){
    PAT22_UNTIL.fetch_max((unsafe{pat21_clock()} as usize).saturating_add(ms),Ordering::AcqRel);
}
// PAT23: physical screen point must belong to the game client.
static PAT23_EXTERNAL:AtomicBool=AtomicBool::new(false);
fn pat23_inside(point:POINT)->bool {
    let w=NATIVE_WINDOW.load(Ordering::Acquire) as HANDLE;
    if w.is_null(){return false;}
    unsafe {
        let mut r=RECT{left:0,top:0,right:0,bottom:0};
        let mut local=POINT{x:point.x,y:point.y};
        if GetClientRect(w,&mut r)==0 || pat23_screen_to_client(w,&mut local)==0{return false;}
        if local.x<r.left || local.x>=r.right || local.y<r.top || local.y>=r.bottom{return false;}
        let hit=pat23_window_from_point(point);
        !hit.is_null() && (hit==w || pat23_is_child(w,hit)!=0)
    }
}
fn pat23_cursor_inside()->bool {
    let mut p=POINT{x:0,y:0};
    (unsafe{pat23_get_cursor(&mut p)!=0}) && pat23_inside(p)
}
static PAT21_STAMP:AtomicUsize=AtomicUsize::new(0);
static PAT24_FG:AtomicBool=AtomicBool::new(false);
#[link(name="user32")]
extern "system" {
    #[link_name="GetCursorPos"] fn pat23_get_cursor(p:*mut POINT)->i32;
    #[link_name="ScreenToClient"] fn pat23_screen_to_client(w:HANDLE,p:*mut POINT)->i32;
    #[link_name="WindowFromPoint"] fn pat23_window_from_point(p:POINT)->HANDLE;
    #[link_name="IsChild"] fn pat23_is_child(parent:HANDLE,child:HANDLE)->i32;
    fn SetWindowsHookExW(id:i32, callback:unsafe extern "system" fn(i32,usize,isize)->isize, module:HANDLE, thread:u32)->HANDLE;
    fn CallNextHookEx(hook:HANDLE,code:i32,wparam:usize,lparam:isize)->isize;
    fn UnhookWindowsHookEx(hook:HANDLE)->i32;
    #[link_name="PeekMessageW"]
    fn pat21_peek(msg:*mut c_void,window:HANDLE,min:u32,max:u32,remove:u32)->i32;
}
#[link(name="kernel32")]
extern "system" { #[link_name="GetTickCount64"] fn pat21_clock()->u64; }
fn pat21_live()->bool {
    native_foreground() && NATIVE_ARMED.load(Ordering::Acquire)
        && PAT21_ELIGIBLE.load(Ordering::Acquire)
        && (unsafe{pat21_clock()} as usize).wrapping_sub(PAT21_STAMP.load(Ordering::Acquire))<100
}
unsafe extern "system" fn pat21_mouse(code:i32,wparam:usize,lparam:isize)->isize{
    if code==0 && lparam!=0 && native_foreground() && (wparam==0x201 || wparam==0x202) {
        let flags=std::ptr::read_unaligned((lparam as *const u8).add(12).cast::<u32>());
        if flags&1==0 {
            if wparam==0x202 {
                if PAT23_EXTERNAL.swap(false,Ordering::AcqRel){return CallNextHookEx(std::ptr::null_mut(),code,wparam,lparam);}
                // Match a captured down even if the pointer moved outside before release.
                if PAT21_PRESS.swap(false,Ordering::AcqRel){return 1;}
            }
            if wparam==0x201 {
                let point=std::ptr::read_unaligned(lparam as *const POINT);
                let outside=!pat23_inside(point);
                PAT23_EXTERNAL.store(outside,Ordering::Release);
                if outside{return CallNextHookEx(std::ptr::null_mut(),code,wparam,lparam);}
            }
            if wparam==0x201 && (pat22_guard() || PAT21_PRESS.load(Ordering::Acquire)) {
                PAT21_PRESS.store(true,Ordering::Release);
                return 1;
            }
            if wparam==0x201 && pat21_live(){
                if !PAT21_PRESS.swap(true,Ordering::AcqRel){
                    pat22_extend(500);
                    PAT21_PENDING.store(true,Ordering::Release);
                }
                return 1;
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(),code,wparam,lparam)
}
fn pat21_install(){
    PAT21_INIT.get_or_init(||{
        let _=std::thread::Builder::new().name("meritline-mouse".into()).spawn(||{
            let mut hook:HANDLE=std::ptr::null_mut();
            let mut retry=Instant::now();
            loop {
                let fg=native_foreground();
                let want=fg && (pat21_live() || pat22_guard() || PAT21_PRESS.load(Ordering::Acquire) || PAT21_PENDING.load(Ordering::Acquire) || (PAT22_OWNED.load(Ordering::Acquire) && PAT22_OVERLAY.load(Ordering::Acquire)));
                if !want && !hook.is_null(){
                    if unsafe{UnhookWindowsHookEx(hook)}!=0 {hook=std::ptr::null_mut();log("PAT24 MOUSE hook removed");}
                }
                if !fg {retry=Instant::now();PAT23_EXTERNAL.store(false,Ordering::Release);PAT21_PRESS.store(false,Ordering::Release);PAT21_PENDING.store(false,Ordering::Release);PAT22_UNTIL.store(0,Ordering::Release);PAT22_OWNED.store(false,Ordering::Release);PAT22_OVERLAY.store(false,Ordering::Release);}
                if want && hook.is_null() && Instant::now()>=retry {
                    hook=unsafe{SetWindowsHookExW(14,pat21_mouse,GetModuleHandleW(std::ptr::null()),0)};
                    retry=Instant::now()+Duration::from_millis(250);
                    if !hook.is_null(){log("PAT24 MOUSE hook installed");}
                }
                // Win64 MSG fits in this aligned buffer. PeekMessage pumps sent hook messages.
                let mut msg=[0usize;8];
                for _ in 0..32 {if unsafe{pat21_peek(msg.as_mut_ptr().cast(),std::ptr::null_mut(),0,0,1)}==0{break;}}
                std::thread::sleep(Duration::from_millis(if hook.is_null(){12}else{1}));
            }
        });
    });
}
pub(super) fn native_context(window:HANDLE,armed:bool,overlay:bool){

    if window as usize!=NATIVE_WINDOW.load(Ordering::Acquire){if let Ok(mut t)=MOUSE_HANDOFF.lock(){*t=None;}}
    NATIVE_WINDOW.store(window as usize,Ordering::Release);
    let _=mouse_handoff_active();
    NATIVE_ARMED.store(armed&&installed(),Ordering::Release);
    NATIVE_OVERLAY.store(overlay&&installed(),Ordering::Release);
    let fg=native_foreground();
    let previous=PAT24_FG.swap(fg,Ordering::AcqRel);
    if fg && !previous {
        // Rebuild the live focus witness before publishing mouse eligibility.
        super::pause_lifecycle::poll_route_focus();
        log("PAT24 FOCUS input resumed");
    } else if !fg && previous {
        PAT21_ELIGIBLE.store(false,Ordering::Release);
        log("PAT24 FOCUS input suspended");
    }
    let was_overlay=PAT22_OVERLAY.swap(overlay,Ordering::AcqRel);
    if was_overlay && !overlay && PAT22_OWNED.swap(false,Ordering::AcqRel) && native_foreground(){
        pat22_extend(300);
        log("PAT24 MOUSE close guard 300ms");
    }
    if PAT21_PENDING.swap(false,Ordering::AcqRel) && native_foreground() && armed && !overlay {
        let accepted=super::pause_lifecycle::confirm_native_input(4,"PAT24-low-level-mouse",true);
        if accepted {PAT22_OWNED.store(true,Ordering::Release);pat22_extend(500);mouse_handoff_start();log("PAT24 MOUSE open guard 500ms");}
        log(if accepted{"PAT24 MOUSE press routed"}else{"PAT24 MOUSE press rejected by live validation"});
    }
    let eligible=installed() && armed && !overlay && native_foreground()
        && super::pause_lifecycle::native_scene_state()==Some(2);
    PAT21_STAMP.store(unsafe{pat21_clock()} as usize,Ordering::Release);
    PAT21_ELIGIBLE.store(eligible,Ordering::Release);
    if eligible {pat21_install();}

}
// These are verified host controller paths, not global input hooks.
// Retained native Hub sessions also keep the background game neutral,
// while other apps and our overlay still receive their own input.
fn controller_gate()->bool{
    active() || (NATIVE_OVERLAY.load(Ordering::Acquire)&&NATIVE_WINDOW.load(Ordering::Acquire)!=0)
}
fn native_foreground()->bool{
    let w=NATIVE_WINDOW.load(Ordering::Acquire);
    w!=0 && unsafe{GetForegroundWindow()} as usize==w
}
// 0=up, 1=forwarded down, 2=captured down. A held press cannot
// become a new activation just because the focus changes.
fn confirm_sample(state:&AtomicUsize,down:bool,kind:usize,source:&str)->bool{
    if !down{state.store(0,Ordering::Release);return false;}
    let known=NATIVE_WINDOW.load(Ordering::Acquire)!=0;
    let old=state.load(Ordering::Acquire);
    // A button already captured in the game stays captured until release,
    // even if foreground changes before the controller reports that release.
    if old!=0{return old==2&&known;}
    if state.compare_exchange(0,1,Ordering::AcqRel,Ordering::Acquire).is_err(){
        return state.load(Ordering::Acquire)==2&&known;
    }
    if !known{return false;}
    let fg=native_foreground();
    // Host polling/event fallback must not route an external physical click.
    // Suppress only the host copy; the low-level hook forwards the OS event.
    if kind==4 && fg && NATIVE_ARMED.load(Ordering::Acquire) && (PAT23_EXTERNAL.load(Ordering::Acquire) || !pat23_cursor_inside()) {
        state.store(2,Ordering::Release);
        return true;
    }
    if NATIVE_ARMED.load(Ordering::Acquire) && CONFIRM_EDGES.fetch_add(1,Ordering::Relaxed)<128{
        log(&format!("PAUSE06 R35 INPUT EDGE source={source} foreground={fg}"));
    }
    let accepted=super::pause_lifecycle::confirm_repeat(kind) ||
        (!controller_gate() && NATIVE_ARMED.load(Ordering::Acquire) &&
            super::pause_lifecycle::confirm_native_input(kind,source,fg));
    if accepted{
        state.store(2,Ordering::Release);
        if kind==4 {mouse_handoff_start();}
        log(&format!("PAUSE06 R35 INPUT CONSUMED source={source}"));
    }
    accepted
}
static ESCAPE:AtomicBool=AtomicBool::new(false);
static ORIG_KEY:AtomicUsize=AtomicUsize::new(0);
static ORIG_RAW:AtomicUsize=AtomicUsize::new(0);
static ORIG_PAD:AtomicUsize=AtomicUsize::new(0);
static ORIG_DISPATCH:AtomicUsize=AtomicUsize::new(0);
static ORIG_PROC:AtomicUsize=AtomicUsize::new(0);
static SDL_BUTTON:AtomicUsize=AtomicUsize::new(0);
static SDL_AXIS:AtomicUsize=AtomicUsize::new(0);
static SDL_BUTTON_HOOKED:AtomicBool=AtomicBool::new(false);
static SDL_AXIS_HOOKED:AtomicBool=AtomicBool::new(false);
static SDL_REPORTED:AtomicBool=AtomicBool::new(false);
static SDL_TABLE_HOOKED:AtomicBool=AtomicBool::new(false);

fn active()->bool {
    let h=GAME.load(Ordering::Acquire);
    h!=0 && unsafe{GetForegroundWindow()} as usize==h
}
pub fn installed()->bool {GATE_READY.load(Ordering::Acquire)}
pub fn set(game:HANDLE){
    let h=if installed(){game as usize}else{0};
    let before=GAME.swap(h,Ordering::AcqRel);
    if before!=h {if before!=0 {report_counts();} log(if h==0{"input lock: released"}else{"input lock: active (verified host paths only)"});}
}
pub struct EscapeBypass;
impl Drop for EscapeBypass {fn drop(&mut self){ESCAPE.store(false,Ordering::Release);}}
pub fn escape_bypass()->EscapeBypass {ESCAPE.store(true,Ordering::Release);EscapeBypass}
fn escape_allowed(vk:u32)->bool {vk==0x1b && ESCAPE.load(Ordering::Acquire)}

// Desktop paths share the controller's edge latch and verified route.
fn desktop_confirm(mouse:bool,down:bool,source:&str)->bool{
    let (state,kind)=if mouse{(&CONFIRM_MOUSE,4)}else{(&CONFIRM_ENTER,3)};
    if mouse && mouse_handoff_active(){if !down{state.store(0,Ordering::Release);}return true;}
    if !native_foreground(){if !down{state.store(0,Ordering::Release);}return false;}
    confirm_sample(state,down,kind,source)
}
// Event streams retain their own down/up ownership; polling must not
// clear an event latch before the corresponding release is delivered.
fn mouse_event_confirm(state:&AtomicUsize,down:bool,source:&str)->bool{
    if mouse_handoff_active() || controller_gate(){
        state.store(if down{2}else{0},Ordering::Release);
        log(&format!("PAT17 MOUSE suppressed {source} down={down}"));
        return true;
    }
    if !down {return state.swap(0,Ordering::AcqRel)==2 || super::pause_lifecycle::confirm_repeat(4);}
    if !native_foreground(){return false;}
    if state.load(Ordering::Acquire)==2{return true;}
    let accepted=confirm_sample(state,true,4,source);
    if accepted {log(&format!("PAT17 MOUSE captured {source}"));}
    accepted
}
unsafe extern "C" fn sdl_mouse(x:*mut f32,y:*mut f32)->u32{
    let f:unsafe extern "C" fn(*mut f32,*mut f32)->u32=std::mem::transmute(SDL_MOUSE.load(Ordering::Acquire));
    let flags=f(x,y);
    if desktop_confirm(true,flags&1!=0,"R45L-sdl-mouse") || active(){flags&!1}else{flags}
}
// SDL3 gamepad events are independent of the polling API. Deliver neutral
// values and releases to the host while our Hub owns controller input.
// Timestamp, instance ID and unrelated events are preserved.
fn neutral_gamepad_event(event:&mut [u8])->bool{
    if event.len()<28{return false;}
    let ty=u32::from_ne_bytes(event[..4].try_into().unwrap());
    match ty {
        0x650=>{event[24..26].fill(0);true}, // SDL_EVENT_GAMEPAD_AXIS_MOTION
        0x651=>{ // SDL_EVENT_GAMEPAD_BUTTON_DOWN -> BUTTON_UP
            event[..4].copy_from_slice(&0x652u32.to_ne_bytes());
            event[21]=0;true
        },
        _=>false,
    }
}
unsafe extern "C" fn sdl_event(event:*mut c_void)->bool{
    let f:unsafe extern "C" fn(*mut c_void)->bool=std::mem::transmute(SDL_EVENT.load(Ordering::Acquire));
    // SDL3 event ABI: type at 0, mouse button at 24, keyboard scancode at 24.
    // Preserve every unrelated event and bound the number of consumed events.
    for _ in 0..32{
        if !f(event){return false;}
        if event.is_null(){return true;}
        let p=event.cast::<u8>();
        let ty=std::ptr::read_unaligned(p.cast::<u32>());
        if controller_gate()&&matches!(ty,0x650|0x651){
            // SDL_Event provides at least the 28-byte gamepad event ABI.
            if neutral_gamepad_event(std::slice::from_raw_parts_mut(p,28)){
                static REPORTED:AtomicBool=AtomicBool::new(false);
                if !REPORTED.swap(true,Ordering::Relaxed){log("TEST04B SDL3 event gate active");}
                COUNT_PAD.fetch_add(1,Ordering::Relaxed);
                return true;
            }
        }
        let mouse=matches!(ty,0x401|0x402)&&*p.add(24)==1;
        let enter=matches!(ty,0x300|0x301)&&matches!(std::ptr::read_unaligned(p.add(24).cast::<u32>()),40|88);
        if !mouse&&!enter{return true;}
        let down=matches!(ty,0x401|0x300);
        if !(if mouse {mouse_event_confirm(&MOUSE_EVENT,down,"PAT17-sdl-event") || active()} else {desktop_confirm(false,down,"R45L-sdl-event-enter")}){return true;}
    }
    false
}
pub(super) fn hub_back_key(vk:i32)->bool {
    let addr=ORIG_KEY.load(Ordering::Acquire);
    if addr==0 {
        return unsafe {GetAsyncKeyState(vk)}<0;
    }
    let f:unsafe extern "system" fn(i32)->i16=
        unsafe {std::mem::transmute(addr)};
    (unsafe {f(vk)}) < 0
}

unsafe extern "system" fn key(vk:i32)->i16 {
    let f:unsafe extern "system" fn(i32)->i16=std::mem::transmute(ORIG_KEY.load(Ordering::Acquire));
    if active()&&!escape_allowed(vk as u32){COUNT_KEY.fetch_add(1,Ordering::Relaxed);return 0;}
    let value=f(vk);
    if matches!(vk,1|13)&&desktop_confirm(vk==1,value<0 || (vk==1 && value&1!=0),if vk==1{"R45L-win-mouse"}else{"R45L-win-enter"}){0}else{value}
}
unsafe extern "system" fn pad(index:u32,out:*mut XINPUT_STATE)->u32 {
    let f:unsafe extern "system" fn(u32,*mut XINPUT_STATE)->u32=std::mem::transmute(ORIG_PAD.load(Ordering::Acquire));
    let r=f(index,out);
    if r==0&&!out.is_null(){
        if let Some(state)=CONFIRM_PADS.get(index as usize){
            if confirm_sample(state,(*out).buttons&0x1000!=0,2,"xinput-A"){
                (*out).buttons&=!0x1000;
                (*out).packet^=0x40000000;
                COUNT_PAD.fetch_add(1,Ordering::Relaxed);
            }
        }
        if controller_gate(){
            COUNT_PAD.fetch_add(1,Ordering::Relaxed);
            let packet=(*out).packet ^ 0x80000000;
            *out=XINPUT_STATE{packet,..XINPUT_STATE::default()};
        }
    }else if let Some(state)=CONFIRM_PADS.get(index as usize){
        state.store(0,Ordering::Release);
    }
    r
}
// RAWINPUTHEADER is 24 bytes on Win64. Preserve headers and release events.
// Convert key/button presses into releases so held state is not latched by the host.
fn filter_raw(data:&mut [u8],allow_escape:bool){
    if data.len()<24{return;}
    let ty=u32::from_le_bytes(data[0..4].try_into().unwrap());
    let size=u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;
    if size>data.len(){return;}
    match ty {
        0 if size>=48=>{
            let flags=u16::from_le_bytes(data[28..30].try_into().unwrap());
            let releases=(flags&0x02aa)|((flags&0x0155)<<1);
            data[24..26].copy_from_slice(&0u16.to_le_bytes()); // relative, no absolute movement
            data[28..30].copy_from_slice(&releases.to_le_bytes());
            data[30..44].fill(0); // wheel, raw buttons, X/Y deltas
        }
        1 if size>=40=>{
            let vk=u16::from_le_bytes(data[30..32].try_into().unwrap());
            if allow_escape&&vk==0x1b{return;}
            let flags=u16::from_le_bytes(data[26..28].try_into().unwrap())|1;
            data[26..28].copy_from_slice(&flags.to_le_bytes());
            let msg=u32::from_le_bytes(data[32..36].try_into().unwrap());
            let up=if msg==0x104||msg==0x105{0x105u32}else{0x101u32};
            data[32..36].copy_from_slice(&up.to_le_bytes());
        }
        _=>{}
    }
}
unsafe extern "system" fn raw(h:HANDLE,cmd:u32,data:*mut c_void,size:*mut u32,header:u32)->u32 {
    let f:unsafe extern "system" fn(HANDLE,u32,*mut c_void,*mut u32,u32)->u32=std::mem::transmute(ORIG_RAW.load(Ordering::Acquire));
    let r=f(h,cmd,data,size,header);
    if cmd==0x10000003&&header==24&&!data.is_null()&&r>=24&&r<=1024*1024 {
        let packet=std::slice::from_raw_parts_mut(data.cast::<u8>(),r as usize);
        if packet.len()>=48 && u32::from_le_bytes(packet[0..4].try_into().unwrap())==0 && u32::from_le_bytes(packet[4..8].try_into().unwrap())>=48 {
            let mut flags=u16::from_le_bytes(packet[28..30].try_into().unwrap());
            if flags&1!=0 && mouse_event_confirm(&MOUSE_RAW,true,"PAT17-raw") {flags&=!1;}
            if flags&2!=0 && mouse_event_confirm(&MOUSE_RAW,false,"PAT17-raw") {flags&=!2;}
            packet[28..30].copy_from_slice(&flags.to_le_bytes());
        }
        if !active(){return r;}
        match u32::from_le_bytes(packet[0..4].try_into().unwrap()) {0|1=>{COUNT_RAW.fetch_add(1,Ordering::Relaxed);},2=>{COUNT_RAW_HID.fetch_add(1,Ordering::Relaxed);},_=>{}}
        filter_raw(packet,ESCAPE.load(Ordering::Acquire));
    }
    r
}
unsafe extern "system" fn dispatch(m:*const MSG)->isize {
    let f:unsafe extern "system" fn(*const MSG)->isize=std::mem::transmute(ORIG_DISPATCH.load(Ordering::Acquire));
    if !m.is_null() && (*m).hwnd as usize==NATIVE_WINDOW.load(Ordering::Acquire) {
        let msg=(*m).message;
        if matches!(msg,0x201|0x202|0x203) && mouse_event_confirm(&MOUSE_DISPATCH,msg!=0x202,"PAT17-dispatch") {return 0;}
    }
    if !m.is_null()&&active()&&(*m).hwnd as usize==GAME.load(Ordering::Acquire){
        let msg=(*m).message;
        // Only input directed to the game window. Preserve release, close, focus,
        // system commands and raw-input cleanup (handled by the raw-data filter).
        if matches!(msg,0x100|0x102|0x104|0x106|0x109) && !escape_allowed((*m).wparam as u32){COUNT_DISPATCH.fetch_add(1,Ordering::Relaxed);return 0;}
        if matches!(msg,0x200|0x201|0x203|0x204|0x206|0x207|0x209|0x20a|0x20b|0x20d|0x20e){COUNT_DISPATCH.fetch_add(1,Ordering::Relaxed);return 0;}
    }
    f(m)
}
unsafe extern "C" fn sdl_button(p:HANDLE,b:i32)->bool {
    let f:unsafe extern "C" fn(HANDLE,i32)->bool=std::mem::transmute(SDL_BUTTON.load(Ordering::Acquire));
    if b==0 {
        // SDL standard gamepad SOUTH (A / Cross). Track the active device
        // so a second idle device cannot reset the first device's hold.
        let down=f(p,b);
        let dev=p as usize;
        if dev!=0 && down{
            let _=CONFIRM_SDL_OWNER.compare_exchange(0,dev,Ordering::AcqRel,Ordering::Acquire);
        }
        if dev!=0 && CONFIRM_SDL_OWNER.load(Ordering::Acquire)==dev{
            let blocked=confirm_sample(&CONFIRM_SDL,down,2,"sdl-south");
            if !down{let _=CONFIRM_SDL_OWNER.compare_exchange(dev,0,Ordering::AcqRel,Ordering::Acquire);}
            if blocked||controller_gate(){COUNT_SDL_BUTTON.fetch_add(1,Ordering::Relaxed);return false;}
        }
        return down&&!controller_gate();
    }
    if controller_gate(){COUNT_SDL_BUTTON.fetch_add(1,Ordering::Relaxed);false}else{f(p,b)}
}
unsafe extern "C" fn sdl_axis(p:HANDLE,b:i32)->i16 {
    let f:unsafe extern "C" fn(HANDLE,i32)->i16=std::mem::transmute(SDL_AXIS.load(Ordering::Acquire));
    if controller_gate(){COUNT_SDL_AXIS.fetch_add(1,Ordering::Relaxed);0}else{f(p,b)}
}
unsafe extern "system" fn proc_lookup(m:HANDLE,n:*const u8)->*mut c_void {
    let f:unsafe extern "system" fn(HANDLE,*const u8)->*mut c_void=std::mem::transmute(ORIG_PROC.load(Ordering::Acquire));
    let ptr=f(m,n);
    if ptr.is_null()||n as usize<=0xffff{return ptr;}
    let name=CStr::from_ptr(n.cast()).to_bytes();
    if name!=b"SDL_GetGamepadButton"&&name!=b"SDL_GetGamepadAxis"&&name!=b"SDL_GetMouseState"&&name!=b"SDL_PollEvent" {return ptr;}
    let sdl=GetModuleHandleW(wide("SDL3.dll").as_ptr());
    if sdl.is_null()||m!=sdl{return ptr;}
    match name{
        b"SDL_GetMouseState"=>{SDL_MOUSE.store(ptr as usize,Ordering::Release);log("PAUSE06 R45L SDL mouse lookup verified");sdl_mouse as *const () as *mut c_void}
        b"SDL_PollEvent"=>{SDL_EVENT.store(ptr as usize,Ordering::Release);log("PAUSE06 R45L SDL event lookup verified");sdl_event as *const () as *mut c_void}
        b"SDL_GetGamepadButton"=>{SDL_BUTTON.store(ptr as usize,Ordering::Release);SDL_BUTTON_HOOKED.store(true,Ordering::Release);GATE_READY.store(true,Ordering::Release);sdl_button as *const () as *mut c_void}
        b"SDL_GetGamepadAxis"=>{SDL_AXIS.store(ptr as usize,Ordering::Release);SDL_AXIS_HOOKED.store(true,Ordering::Release);GATE_READY.store(true,Ordering::Release);sdl_axis as *const () as *mut c_void}
        _=>ptr
    }
}

// All reads are bounded by SizeOfImage and performed through ReadProcessMemory.
// Parse PE32+ headers, import names and section layout rather than hardcoded RVAs.
pub(super) struct Pe {base:usize,size:usize,imports:usize,import_size:usize,data:Option<(usize,usize)>}
impl Pe {
    fn bytes<const N:usize>(&self,rva:usize)->Option<[u8;N]>{
        if rva.checked_add(N)? > self.size{return None;}
        let mut b=[0;N];let mut n=0;
        let ok=unsafe{ReadProcessMemory(GetCurrentProcess(),self.base.checked_add(rva)? as *const c_void,b.as_mut_ptr().cast(),N,&mut n)};
        (ok!=0&&n==N).then_some(b)
    }
    fn u16(&self,r:usize)->Option<u16>{Some(u16::from_le_bytes(self.bytes(r)?))}
    fn u32(&self,r:usize)->Option<u32>{Some(u32::from_le_bytes(self.bytes(r)?))}
    fn u64(&self,r:usize)->Option<u64>{Some(u64::from_le_bytes(self.bytes(r)?))}
    fn name(&self,r:usize)->Option<String>{
        if r>=self.size{return None;}
        if let Some(buf)=self.bytes::<256>(r) {
            if let Some(end)=buf.iter().position(|&c|c==0){return std::str::from_utf8(&buf[..end]).ok().filter(|s|s.is_ascii()).map(str::to_owned);}
            return None;
        }
        let mut b=Vec::new();
        for i in 0..256 {let c=self.bytes::<1>(r.checked_add(i)?)?[0];if c==0{return String::from_utf8(b).ok();} if !c.is_ascii(){return None;} b.push(c);}
        None
    }
    pub(super) fn open(base:usize,size:usize)->Option<Self>{
        let mut p=Self{base,size,imports:0,import_size:0,data:None};
        if p.u16(0)?!=0x5a4d{return None;}
        let pe=p.u32(0x3c)? as usize;
        if pe>0x10000||p.u32(pe)?!=0x4550||p.u16(pe+4)?!=0x8664{return None;}
        let sections=p.u16(pe+6)? as usize;let opt_size=p.u16(pe+20)? as usize;let opt=pe+24;
        if sections==0||sections>96||opt_size<128||p.u16(opt)?!=0x20b||p.u32(opt+56)? as usize!=size||p.u32(opt+108)?<2{return None;}
        p.imports=p.u32(opt+120)? as usize;p.import_size=p.u32(opt+124)? as usize;
        if p.imports==0||p.import_size<20||p.imports.checked_add(p.import_size)? > size{return None;}
        for i in 0..sections {
            let r=opt+opt_size+i*40;
            let name=p.bytes::<8>(r)?;
            if &name==b".data\0\0\0" {
                let len=p.u32(r+8)? as usize;let start=p.u32(r+12)? as usize;let flags=p.u32(r+36)?;
                if len>0&&len<=128*1024*1024&&start.checked_add(len)?<=size&&flags&0x80000000!=0&&flags&0x20000000==0{
                    p.data=Some((base.checked_add(start)?,base.checked_add(start+len)?));
                }
            }
        }
        Some(p)
    }
    // Narrow Darner fallback: validate PE32+ section metadata without
    // trusting a missing/malformed import directory. Never use this for IAT
    // imports or capture. Require exactly one bounded writable .data section.
    fn data_only(base:usize,size:usize)->Option<(usize,usize)>{
        let p=Self{base,size,imports:0,import_size:0,data:None};
        if p.u16(0)?!=0x5a4d{return None;}
        let pe=p.u32(0x3c)? as usize;
        if !(64..=0x10000).contains(&pe)||p.u32(pe)?!=0x4550||p.u16(pe+4)?!=0x8664{return None;}
        let sections=p.u16(pe+6)? as usize;let opt_size=p.u16(pe+20)? as usize;let opt=pe+24;
        if sections==0||sections>96||opt_size<112||p.u16(opt)?!=0x20b||p.u32(opt+56)? as usize!=size{return None;}
        let header_end=opt.checked_add(opt_size)?.checked_add(sections.checked_mul(40)?)?;
        let headers=p.u32(opt+60)? as usize;
        if header_end>headers||headers>size{return None;}
        let mut data=None;
        for i in 0..sections{
            let r=opt+opt_size+i*40;
            if &p.bytes::<8>(r)?!=b".data\0\0\0"{continue;}
            if data.is_some(){return None;}
            let len=p.u32(r+8)? as usize;let start=p.u32(r+12)? as usize;let flags=p.u32(r+36)?;
            if len==0||len>128*1024*1024||start<headers||start%8!=0||
                start.checked_add(len)?>size||flags&0x80000000==0||flags&0x20000000!=0{return None;}
            data=Some((base.checked_add(start)?,base.checked_add(start+len)?));
        }
        data
    }
    fn import_slots(&self)->Option<Vec<(String,String,usize)>>{
        self.import_slots_for(|dll|matches!(dll,"user32.dll"|"kernel32.dll"|"xinput1_4.dll"|"sdl3.dll"))
    }
    pub(super) fn import_slots_for(&self,accept:impl Fn(&str)->bool)->Option<Vec<(String,String,usize)>>{
        let mut out=Vec::new();
        for i in 0..(self.import_size/20).min(512){
            let r=self.imports+i*20;let lookup=self.u32(r)? as usize;let name=self.u32(r+12)? as usize;let iat=self.u32(r+16)? as usize;
            if lookup==0&&name==0&&iat==0{return Some(out);}
            if lookup==0||iat==0||name==0{continue;}
            let dll=self.name(name)?.to_ascii_lowercase();
            if !accept(&dll){continue;}
            let mut ended=false;
            for j in 0..8192 {
                let offset=j*8;let item=self.u64(lookup.checked_add(offset)?)?;
                if item==0{ended=true;break;}
                if item>>63!=0{continue;}
                let name_rva=usize::try_from(item).ok()?.checked_add(2)?;
                let symbol=self.name(name_rva)?;
                let slot=iat.checked_add(offset)?;
                if slot.checked_add(8)? > self.size||slot%8!=0{return None;}
                out.push((dll.clone(),symbol,self.base.checked_add(slot)?));
            }
            if !ended{return None;}
        }
        None
    }
}
fn input_specs()->[(&'static str,&'static str,usize,&'static AtomicUsize);12]{
    [
        ("kernel32.dll","ReadFile",hid_gate::read as *const () as usize,&hid_gate::READ),
        ("kernel32.dll","GetOverlappedResult",hid_gate::result as *const () as usize,&hid_gate::RESULT),
        ("kernel32.dll","GetOverlappedResultEx",hid_gate::result_ex as *const () as usize,&hid_gate::RESULT_EX),
        ("user32.dll","GetAsyncKeyState",key as *const () as usize,&ORIG_KEY),
        ("user32.dll","GetRawInputData",raw as *const () as usize,&ORIG_RAW),
        ("xinput1_4.dll","XInputGetState",pad as *const () as usize,&ORIG_PAD),
        ("user32.dll","DispatchMessageW",dispatch as *const () as usize,&ORIG_DISPATCH),
        ("kernel32.dll","GetProcAddress",proc_lookup as *const () as usize,&ORIG_PROC),
        ("sdl3.dll","SDL_GetMouseState",sdl_mouse as *const () as usize,&SDL_MOUSE),
        ("sdl3.dll","SDL_PollEvent",sdl_event as *const () as usize,&SDL_EVENT),
        ("sdl3.dll","SDL_GetGamepadButton",sdl_button as *const () as usize,&SDL_BUTTON),
        ("sdl3.dll","SDL_GetGamepadAxis",sdl_axis as *const () as usize,&SDL_AXIS),
    ]
}

// PAD183: LARP can move its input implementation out of the launcher into a
// separate runtime DLL. Only inspect the named runtime of the LARP host, with
// two executable export witnesses. No guest offsets, global API detours, or
// arbitrary third-party modules are authorized by this path.
const LARP_HOSTS:&[&str]=&["larp.exe","larp-znver5.exe"];
const LARP_RUNTIMES:&[&str]=&["larp_runtime.dll","larp_runtime_znver5.dll"];
#[link(name="kernel32")]
extern "system" {
    fn GetModuleHandleExW(flags:u32,address:*const u16,module:*mut HANDLE)->i32;
    fn FreeLibrary(module:HANDLE)->i32;
}
struct RuntimeRef(HANDLE);
impl Drop for RuntimeRef {
    fn drop(&mut self){unsafe{let _=FreeLibrary(self.0);}}
}
unsafe fn reference_image(base:usize,flags:u32)->Option<HANDLE>{
    let mut module=std::ptr::null_mut();
    if GetModuleHandleExW(flags|4,base as *const u16,&mut module)==0{return None;}
    if module as usize!=base {
        if flags&1==0 {let _=FreeLibrary(module);}
        return None;
    }
    Some(module)
}
unsafe fn runtime_export_witness(base:usize,size:usize)->bool{
    [b"nvi_runtime_init_v1\0".as_slice(),b"nvi_register_ped_hook_v1\0".as_slice()].iter().all(|name|{
        let addr=GetProcAddress(base as HANDLE,name.as_ptr()) as usize;
        addr>=base && addr-base<size && super::executable(addr)
    })
}
// Keep the ORIGINAL pointers shared with the executable only when the exact
// export agrees. Do not replace another mod's IAT hook.
unsafe fn runtime_imports(pe:&Pe,slots:&[(String,String,usize)],name:&str)->usize{
    let mut count=0;
    let spec=input_specs();
    // Completion first: never add an asynchronous HID ReadFile path alone.
    let order=[1usize,2,0,3,4,5,6,8,9,10,11];
    let required=slots.iter().filter(|(dll,name,_)|dll=="kernel32.dll"&&matches!(name.as_str(),"GetOverlappedResult"|"GetOverlappedResultEx")).count();
    let mut completed=0usize;
    for i in order {
        let (dll,symbol,hook,store)=spec[i];
        if i==0 && (required==0||completed!=required) {log("PAD183 runtime ReadFile skipped: completion paths not fully verified");continue;}
        let module=GetModuleHandleW(wide(dll).as_ptr());
        if module.is_null(){continue;}
        let mut c=symbol.as_bytes().to_vec();c.push(0);
        let expected=GetProcAddress(module,c.as_ptr()) as usize;
        if expected==0 || !super::executable(expected){continue;}
        let previous=store.load(Ordering::Acquire);
        if previous!=0 && previous!=expected {
            log(&format!("PAD183 runtime={} skip {symbol}: original differs",name));continue;
        }
        for (_,_,slot) in slots.iter().filter(|(d,n,_)|d==dll&&n==symbol) {
            let Some(current)=read_slot(*slot) else{continue;};
            if current!=expected {
                log(&format!("PAD183 runtime={} skip {symbol}: import is not the resolved export",name));continue;
            }
            // Ensure the candidate is still within the pinned, parsed image.
            if slot.checked_sub(pe.base).and_then(|rva|rva.checked_add(8)).map_or(true,|end|end>pe.size){continue;}
            if store.compare_exchange(0,expected,Ordering::AcqRel,Ordering::Acquire).is_err()
                && store.load(Ordering::Acquire)!=expected {continue;}
            if patch_if(*slot,expected,hook){
                hid_gate::mark(symbol);
                if i==1||i==2{completed+=1;}
                if symbol!="GetOverlappedResult"&&symbol!="GetOverlappedResultEx"{GATE_READY.store(true,Ordering::Release);}
                if i==10{SDL_BUTTON_HOOKED.store(true,Ordering::Release);}
                if i==11{SDL_AXIS_HOOKED.store(true,Ordering::Release);}
                count+=1;
                log(&format!("PAD183 runtime={} verified {dll}!{symbol}",name));
            }
        }
    }
    count
}
fn poll_runtime_imports(){
    if cfg!(feature="diagnostic-no-input-lock") || active(){return;}

    static POLL:OnceLock<Mutex<(Option<Instant>,bool,Instant,Vec<usize>)>>=OnceLock::new();

    let Ok(mut state)=POLL.get_or_init(||Mutex::new(
        (None,false,Instant::now(),Vec::new())
    )).lock() else{return;};

    if state.1 || state.0.is_some_and(
        |last|last.elapsed()<Duration::from_secs(3)
    ){return;}

    state.0=Some(Instant::now());

    if state.2.elapsed()>Duration::from_secs(120){
        log("TEST04A runtime scan complete");
        state.1=true;
        return;
    }

    unsafe{
        let main=GetModuleHandleW(std::ptr::null()) as usize;
        let mods=images();

        let Some(host)=mods.iter().find(
            |m|m.base==main
        ) else{return;};

        if !LARP_HOSTS.contains(&host.name.as_str()){
            state.1=true;
            return;
        }

        for m in mods.iter().filter(
            |m|LARP_RUNTIMES.contains(&m.name.as_str())
        ){
            if state.3.contains(&m.base){continue;}

            let Some(module)=reference_image(m.base,0)
                else{continue;};

            let _reference=RuntimeRef(module);

            if !runtime_export_witness(m.base,m.size){
                continue;
            }

            let Some(pe)=Pe::open(m.base,m.size)
                else{continue;};

            let Some(slots)=pe.import_slots()
                else{continue;};

            let own=key as *const () as usize;
            let mut own_handle=std::ptr::null_mut();

            if GetModuleHandleExW(
                5,own as *const u16,&mut own_handle
            )==0 || reference_image(m.base,1).is_none(){
                log("TEST04A runtime DLL pin failed");
                continue;
            }

            log(&format!(
                "TEST04A runtime={} size={:#x} named imports={}",
                m.name,m.size,slots.len()
            ));

            let count=runtime_imports(&pe,&slots,&m.name);

            state.3.push(m.base);

            log(&format!(
                "TEST04A runtime={} hooks={count} gate_installed={}",
                m.name,installed()
            ));
        }
    }
}

fn darner_data_fallback(base:usize,size:usize,name:&str,reason:&str){
    if !name.eq_ignore_ascii_case("darner.exe"){return;}
    if let Some((start,end))=Pe::data_only(base,size){
        DATA_START.store(start,Ordering::Release);
        DATA_END.store(end,Ordering::Release);
        HOST.store(base,Ordering::Release);
        log(&format!("TEST04B Darner {reason}; verified .data bounds; SDL pair pending, no IAT hooks"));
    }else{
        log(&format!("TEST04B Darner {reason}; section verification failed; no extra hooks"));
    }
}
pub unsafe fn install(){
    let main=GetModuleHandleW(std::ptr::null()) as usize;
    let Some(host)=images().into_iter().find(|i|i.base==main) else{log("input lock: main image unavailable; no changes");return;};
    log(&format!("input lock: host name={} image_size=0x{:x}",host.name,host.size));
    if !host.name.ends_with(".exe"){
        log("input lock: invalid host executable; no changes");
        return;
    }
    log(&format!("input lock: ADAPTIVE PILOT01 host={}; verifying input paths",host.name));
    let Some(pe)=Pe::open(main,host.size) else{
        log("input lock: invalid PE64 import layout; no IAT changes");
        darner_data_fallback(main,host.size,&host.name,"PE import layout rejected");return;
    };
    let Some(slots)=pe.import_slots() else{
        log("input lock: invalid import table; no IAT changes");
        darner_data_fallback(main,host.size,&host.name,"import table rejected");return;
    };
    log(&format!("PAD183 main image={} named imports={}",host.name,slots.len()));
    let spec=input_specs();
    let mut count=0;
    for (dll,name,hook,store) in spec {
        let module=GetModuleHandleW(wide(dll).as_ptr());
        if module.is_null(){continue;}
        let mut c=name.as_bytes().to_vec();c.push(0);
        let expected=GetProcAddress(module,c.as_ptr()) as usize;
        if expected==0||!super::executable(expected){continue;}
        for (_,_,slot) in slots.iter().filter(|(d,n,_)|d.as_str()==dll&&n.as_str()==name) {
            if read_slot(*slot)!=Some(expected){log(&format!("input lock: skipped {name}; resolved export mismatch"));continue;}
            store.store(expected,Ordering::Release);
            if patch_if(*slot,expected,hook){
                hid_gate::mark(name);
                count+=1;
                if name!="GetProcAddress"{GATE_READY.store(true,Ordering::Release);}
                if name=="SDL_GetGamepadButton"{SDL_BUTTON_HOOKED.store(true,Ordering::Release);}
                if name=="SDL_GetGamepadAxis"{SDL_AXIS_HOOKED.store(true,Ordering::Release);}
                log(&format!("input lock: verified import {dll}!{name} rva={:#x}",*slot-main));
            }else{log(&format!("input lock: could not patch {name}; left untouched"));}
        }
    }
    if let Some((start,end))=pe.data{DATA_START.store(start,Ordering::Release);DATA_END.store(end,Ordering::Release);}
    HOST.store(main,Ordering::Release);
    log(&format!("FIX13 input lock: native Sony IO hooks ReadFile={} GetOverlappedResult={} GetOverlappedResultEx={}",hid_gate::verified(1),hid_gate::verified(2),hid_gate::verified(4)));
    log(&format!("input lock: adaptive PE import scan complete; {count} hooks; SDL cached table pending"));
}

// Scan only the non-executable writable .data section described by the host PE.
// Require a unique nearby pair of exact SDL export pointers; fail open otherwise.
unsafe fn find_sdl_pair(base:usize,button:usize,axis:usize)->Option<(usize,usize)>{
    let mut buttons=Vec::new();let mut axes=Vec::new();
    let start=DATA_START.load(Ordering::Acquire);let end=DATA_END.load(Ordering::Acquire);
    if start<base||end<=start||start%8!=0||button==axis||button==0||axis==0{return None;}
    let mut pos=start;
    while pos<end {
        let mut mbi=[0usize;6];
        if VirtualQuery(pos as *const c_void,&mut mbi,48)==0{return None;}
        let next=mbi[0].checked_add(mbi[3])?.min(end);
        if next<=pos{return None;}
        let state=mbi[4] as u32;let protect=(mbi[4]>>32) as u32;
        if mbi[1]==base&&state==0x1000&&protect&0x101==0&&matches!(protect&0xff,0x04|0x08){
            let mut at=pos;
            while at<next {
                let len=(next-at).min(1024*1024);
                let mut buf=vec![0u8;len];let mut n=0usize;
                if ReadProcessMemory(GetCurrentProcess(),at as *const c_void,buf.as_mut_ptr().cast(),len,&mut n)!=0&&n==len {
                    for (i,chunk) in buf.chunks_exact(8).enumerate(){
                        let v=usize::from_le_bytes(chunk.try_into().unwrap());
                        if v==button{buttons.push(at+i*8);}
                        if v==axis{axes.push(at+i*8);}
                        if buttons.len()>8||axes.len()>8{return None;}
                    }
                } else {return None;}
                at+=len;
            }
        }
        pos=next;
    }
    if buttons.len()!=1||axes.len()!=1{return None;}
    let pair=(buttons[0],axes[0]);
    (pair.0!=pair.1&&pair.0%8==0&&pair.1%8==0&&pair.0.abs_diff(pair.1)<=128).then_some(pair)
}
unsafe fn desktop_cached(base:usize){
    if DESKTOP_SCAN.swap(true,Ordering::AcqRel){return;}
    let sdl=GetModuleHandleW(wide("SDL3.dll").as_ptr());
    if sdl.is_null(){return;}
    for (name,hook,store) in [(b"SDL_GetMouseState\0".as_slice(),sdl_mouse as *const () as usize,&SDL_MOUSE),(b"SDL_PollEvent\0".as_slice(),sdl_event as *const () as usize,&SDL_EVENT)]{
        if store.load(Ordering::Acquire)!=0{continue;}
        let target=GetProcAddress(sdl,name.as_ptr()) as usize;
        if target==0||!super::executable(target){continue;}
        let mut found=Vec::new();
        let mut pos=DATA_START.load(Ordering::Acquire);let end=DATA_END.load(Ordering::Acquire);
        if pos<base||end<=pos{continue;}
        while pos<end{
            let mut mbi=[0usize;6];
            if VirtualQuery(pos as *const c_void,&mut mbi,48)==0{found.clear();break;}
            let next=mbi[0].saturating_add(mbi[3]).min(end);
            if next<=pos{found.clear();break;}
            let protect=(mbi[4]>>32) as u32;
            if mbi[1]==base&&mbi[4] as u32==0x1000&&protect&0x101==0&&matches!(protect&0xff,4|8){
                let mut at=pos;
                while at<next{
                    let len=(next-at).min(1024*1024);let mut buf=vec![0u8;len];let mut n=0;
                    if ReadProcessMemory(GetCurrentProcess(),at as *const c_void,buf.as_mut_ptr().cast(),len,&mut n)==0||n!=len{found.clear();found.push(0);found.push(0);break;}
                    for (i,c) in buf.chunks_exact(8).enumerate(){if usize::from_le_bytes(c.try_into().unwrap())==target{found.push(at+i*8);}}
                    if found.len()>1{break;}at+=len;
                }
            }
            if found.len()>1{break;}pos=next;
        }
        let label=String::from_utf8_lossy(&name[..name.len()-1]);
        if found.len()==1&&read_slot(found[0])==Some(target){
            store.store(target,Ordering::Release);
            if patch_if(found[0],target,hook){log(&format!("PAUSE06 R45L SDL cached {label} verified"));continue;}
        }
        log(&format!("PAUSE06 R45L SDL cached {label} unavailable matches={}",found.len()));
    }
}
pub fn poll_sdl(){
    if cfg!(feature="diagnostic-no-input-lock"){return;}
    poll_runtime_imports();
    static POLL:OnceLock<Mutex<(Instant,u8)>>=OnceLock::new();
    let base=HOST.load(Ordering::Acquire);
    if base==0{return;}
    if SDL_BUTTON_HOOKED.load(Ordering::Acquire)&&SDL_AXIS_HOOKED.load(Ordering::Acquire){
        if !SDL_REPORTED.swap(true,Ordering::AcqRel){log("input lock: SDL3 button/axis hooks available");}
    }
    if SDL_TABLE_HOOKED.load(Ordering::Acquire){if !active(){unsafe{desktop_cached(base);}}return;}
    if active(){return;}
    let Ok(mut state)=POLL.get_or_init(||Mutex::new((Instant::now(),0))).lock() else{return;};
    if state.1!=0&&state.0.elapsed()<Duration::from_secs(if state.1<12{3}else{15}){return;}
    state.0=Instant::now();state.1=state.1.saturating_add(1);
    unsafe {
        let sdl=GetModuleHandleW(wide("SDL3.dll").as_ptr());
        if !sdl.is_null(){
            let b=GetProcAddress(sdl,b"SDL_GetGamepadButton\0".as_ptr()) as usize;
            let a=GetProcAddress(sdl,b"SDL_GetGamepadAxis\0".as_ptr()) as usize;
            if b!=0&&a!=0&&super::executable(b)&&super::executable(a) {
                if let Some((bs,aslot))=find_sdl_pair(base,b,a){
                    SDL_BUTTON.store(b,Ordering::Release);SDL_AXIS.store(a,Ordering::Release);
                    let bh=sdl_button as *const () as usize;let ah=sdl_axis as *const () as usize;
                    if patch_if(bs,b,bh){
                        if patch_if(aslot,a,ah){SDL_BUTTON_HOOKED.store(true,Ordering::Release);SDL_AXIS_HOOKED.store(true,Ordering::Release);SDL_TABLE_HOOKED.store(true,Ordering::Release);GATE_READY.store(true,Ordering::Release);log(&format!("input lock: SDL3 button/axis table verified and gated; button_rva={:#x} axis_rva={:#x}",bs-base,aslot-base));return;}
                        let _=patch_if(bs,bh,b);
                    }
                }
            }
        }
    }
    if state.1==1||state.1==12 {log(&format!("input lock: SDL3 table not verified (attempt {}); controller lock may be incomplete on SDL paths",state.1));}
}

#[cfg(test)] mod tests {
    use super::*;
    fn fixture()->Vec<u8>{
        let mut b=vec![0u8;0x2000];
        fn put(b:&mut[u8],r:usize,v:&[u8]){b[r..r+v.len()].copy_from_slice(v);}
        put(&mut b,0,b"MZ");put(&mut b,0x3c,&0x80u32.to_le_bytes());put(&mut b,0x80,b"PE\0\0");
        put(&mut b,0x84,&0x8664u16.to_le_bytes());put(&mut b,0x86,&1u16.to_le_bytes());put(&mut b,0x94,&240u16.to_le_bytes());
        let opt=0x98;put(&mut b,opt,&0x20bu16.to_le_bytes());put(&mut b,opt+56,&0x2000u32.to_le_bytes());put(&mut b,opt+108,&16u32.to_le_bytes());
        put(&mut b,opt+120,&0x400u32.to_le_bytes());put(&mut b,opt+124,&40u32.to_le_bytes());
        let sec=opt+240;put(&mut b,sec,b".data\0\0\0");put(&mut b,sec+8,&0x800u32.to_le_bytes());put(&mut b,sec+12,&0x1000u32.to_le_bytes());put(&mut b,sec+36,&0xc0000040u32.to_le_bytes());
        put(&mut b,0x400,&0x500u32.to_le_bytes());put(&mut b,0x40c,&0x600u32.to_le_bytes());put(&mut b,0x410,&0x700u32.to_le_bytes());
        put(&mut b,0x500,&0x800u64.to_le_bytes());put(&mut b,0x600,b"USER32.dll\0");put(&mut b,0x802,b"GetAsyncKeyState\0");b
    }
    #[test] fn data_only_requires_verified_section_not_import_directory(){
        let mut b=fixture();
        b[0x98+60..0x98+64].copy_from_slice(&0x400u32.to_le_bytes());
        b[0x98+120..0x98+128].fill(0);
        let base=b.as_ptr() as usize;
        assert!(Pe::open(base,b.len()).is_none());
        assert_eq!(Pe::data_only(base,b.len()),Some((base+0x1000,base+0x1800)));
        let sec=0x98+240;
        b[sec+36..sec+40].copy_from_slice(&0xe0000040u32.to_le_bytes());
        assert!(Pe::data_only(base,b.len()).is_none());
    }
    #[test] fn gamepad_events_neutralized_without_touching_other_events(){
        let mut axis=[0xabu8;32];axis[..4].copy_from_slice(&0x650u32.to_ne_bytes());
        let mut expected=axis;expected[24..26].fill(0);
        assert!(neutral_gamepad_event(&mut axis));assert_eq!(axis,expected);
        let mut down=[0xabu8;32];down[..4].copy_from_slice(&0x651u32.to_ne_bytes());down[21]=1;
        let mut expected=down;expected[..4].copy_from_slice(&0x652u32.to_ne_bytes());expected[21]=0;
        assert!(neutral_gamepad_event(&mut down));assert_eq!(down,expected);
        assert!(!neutral_gamepad_event(&mut down));assert_eq!(down,expected);
        let mut other=[0xabu8;32];let copy=other;
        assert!(!neutral_gamepad_event(&mut other));assert_eq!(other,copy);
        assert!(!neutral_gamepad_event(&mut other[..8]));
    }
    #[test] fn split_runtime_scope_is_exact(){
        assert!(LARP_HOSTS.contains(&"larp.exe"));
        assert!(LARP_HOSTS.contains(&"larp-znver5.exe"));
        assert!(!LARP_HOSTS.contains(&"vodka.exe"));
        assert!(LARP_RUNTIMES.contains(&"larp_runtime.dll"));
        assert!(LARP_RUNTIMES.contains(&"larp_runtime_znver5.dll"));
        assert!(!LARP_RUNTIMES.contains(&"larp_runtime-other.dll"));
        assert!(!LARP_RUNTIMES.contains(&"SDL3.dll"));
    }
    #[test] fn pe_discovers_named_import(){let b=fixture();let base=b.as_ptr() as usize;let p=Pe::open(base,b.len()).unwrap();assert_eq!(p.data,Some((base+0x1000,base+0x1800)));assert_eq!(p.import_slots().unwrap(),vec![("user32.dll".into(),"GetAsyncKeyState".into(),base+0x700)]);}
    #[test] fn pe_rejects_out_of_bounds_imports(){let mut b=fixture();b[0x98+120..0x98+124].copy_from_slice(&0x1fffu32.to_le_bytes());assert!(Pe::open(b.as_ptr() as usize,b.len()).is_none());}
    #[test] fn raw_key_make_becomes_release(){let mut r=[0u8;40];r[0]=1;r[4]=40;r[30]=0x57;r[32]=0x00;r[33]=1;filter_raw(&mut r,false);assert_eq!(r[26],1);assert_eq!(r[32],1);}
    #[test] fn raw_escape_bypass(){let mut r=[0u8;40];r[0]=1;r[4]=40;r[30]=0x1b;let before=r;filter_raw(&mut r,true);assert_eq!(r,before);}
    #[test] fn raw_mouse_neutral_and_release(){let mut r=[0u8;48];r[4]=48;r[28]=1;r[30]=32;r[36]=20;r[40]=10;filter_raw(&mut r,false);assert_eq!(r[28],2);assert!(r[30..44].iter().all(|v|*v==0));}
    #[test] fn malformed_packet_untouched(){let mut r=[0u8;24];r[4]=48;let before=r;filter_raw(&mut r,false);assert_eq!(r,before);}
}
