//! Experimental native pause entry for the verified layout.
//! Four signature-checked pointer slots and one text lookup detour.
//! R35 leaves both native callbacks intact. Only verified host confirm input can request the Hub.
//! Adds one independently owned row and routes only its validated launch to Meritline.
use super::{images, executable, read_slot, patch_if, log, Image};
#[cfg(windows)]
use crate::win::{GetCurrentProcess, ReadProcessMemory};
use std::ffi::{c_void,c_char};
use std::sync::atomic::{AtomicBool,AtomicUsize, AtomicU32, Ordering};
use std::time::{Duration, Instant};
use std::sync::{Mutex,OnceLock,mpsc::{sync_channel,SyncSender}};

const SIZE: usize = 0xB06D000;
const LANDING: u32 = 0xEC2120BE;
const SETTINGS: u32 = 0x72417E17;
const SLOTS: [usize; 4] = [0x062F6DA8, 0x062F6DB0, 0x0658E8D0, 0x0658E8E8];
const TARGETS: [usize; 4] = [0x057E5680, 0x057E5970, 0x040320F0, 0x04032150];
const SIGNATURES: [[u8;16];4] = [
    [0x41,0x56,0x56,0x57,0x53,0x48,0x83,0xEC,0x38,0x48,0x89,0xCF,0x8B,0x89,0x48,0x01],
    [0x56,0x57,0x48,0x83,0xEC,0x38,0x48,0x8B,0x01,0x48,0x8D,0x7C,0x24,0x28,0x48,0x89],
    [0x56,0x57,0x48,0x83,0xEC,0x38,0x48,0x89,0xCE,0x8B,0x49,0x20,0xE8,0x8F,0x00,0x00],
    [0x8B,0x49,0x20,0xE9,0xB8,0x00,0x00,0x00,0xCC,0xCC,0xCC,0xCC,0xCC,0xCC,0xCC,0xCC],
];
// R31 audit: the sibling tail jumps to a manager request with the app ID.
// The manager's exact effect and return contract still need in-game testing.
const STATE_LEAF:usize=0x00864100;
const STATE_LEAF_SIGNATURE:[u8;4]=[0x89,0x51,0x18,0xC3];
const ACTION_BODY:usize=0x04032210;
const ACTION_REQUEST:usize=0x022FDA60;
const ACTION_BODY_SIGNATURE:[u8;33]=[
    0x56,0x48,0x83,0xEC,0x20,0x89,0xCE,0xE8,0xD4,0x0C,0x49,0xFC,0x48,0x89,0xC1,0x89,
    0xF2,0x45,0x31,0xC0,0x45,0x31,0xC9,0x48,0x83,0xC4,0x20,0x5E,0xE9,0x2F,0xB8,0x2C,0xFE
];
const TEXT: [u8;12] = [0x56,0x57,0x53,0x48,0x83,0xEC,0x40,0x45,0x31,0xC9,0x31,0xF6];
static ORIGINAL: [AtomicUsize;4] = [AtomicUsize::new(0),AtomicUsize::new(0),AtomicUsize::new(0),AtomicUsize::new(0)];
static ACTION_CALLS:AtomicUsize=AtomicUsize::new(0);
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
static READY: AtomicUsize = AtomicUsize::new(0);
static ENTER: AtomicUsize = AtomicUsize::new(0);
static EXIT: AtomicUsize = AtomicUsize::new(0);
static SETUP: AtomicUsize = AtomicUsize::new(0);
static LAUNCH: AtomicUsize = AtomicUsize::new(0);
static SETTINGS_LAUNCH: AtomicUsize = AtomicUsize::new(0);
// Latest observed page entry, independent of transient ACTIVE/READY.
static PAT13_PAGE: AtomicU32 = AtomicU32::new(0);
static PAT24_REFRESH: AtomicUsize = AtomicUsize::new(0);
static LAST_APP: AtomicU32 = AtomicU32::new(0);
static READ_FAIL: AtomicUsize = AtomicUsize::new(0);
const O: Ordering = Ordering::SeqCst;

#[cfg(windows)]
#[link(name="kernel32")]
extern "system" {
    fn GetModuleHandleExW(flags: u32, name_or_address: *const u16, module: *mut *mut c_void) -> i32;
    fn GetCurrentThreadId() -> u32;
    fn WriteProcessMemory(process:*mut c_void,address:*mut c_void,buffer:*const c_void,size:usize,written:*mut usize)->i32;
}
#[cfg(windows)]
fn current_thread_id() -> u32 { unsafe { GetCurrentThreadId() } }
#[cfg(not(windows))]
fn current_thread_id() -> u32 { super::platform_tid() }
#[cfg(windows)]
fn pin_module(addr: usize) -> bool {
    let mut module = std::ptr::null_mut();
    unsafe { GetModuleHandleExW(5, addr as *const u16, &mut module) != 0 }
}
#[cfg(not(windows))]
fn pin_module(_addr: usize) -> bool { true }
#[cfg(not(windows))]
fn claim_row(row: usize) -> bool { super::platform_claim_row(row) }
#[cfg(windows)]
fn claim_row(_row: usize) -> bool { true }
#[cfg(not(windows))]
fn row_owner(row: usize) -> u32 { super::platform_row_owner(row) }
#[cfg(windows)]
fn row_owner(_row: usize) -> u32 { 0 }
// R28A: embedded original artwork; no GPU calls or dictionary mutation.
#[used]
static TROPHY_NORMAL: [u8;16384] = *include_bytes!("trophy_normal.rgba");
#[used]
static TROPHY_FOCUS: [u8;16384] = *include_bytes!("trophy_focus.rgba");
mod private_icons { include!("dictionary.rs"); }
mod native_trophy { include!("native_trophy_r35.rs"); }
mod native_bank { include!("native_bank_r35.rs"); }
mod route_policy { include!("route_policy_r35.rs"); }
static ICON_INDEX_R28B:std::sync::OnceLock<private_icons::Dictionary>=std::sync::OnceLock::new();
fn index_r28b(base:usize)->Option<()> {
    let location=native_bank::locate(base)?;
    let keys=native_trophy::catalog(location.root)?;
    if native_bank::locate(base)?!=location{return None;}
    if TROPHY_NORMAL==TROPHY_FOCUS || [&TROPHY_NORMAL,&TROPHY_FOCUS].iter().any(|t|!t.chunks_exact(4).any(|px|px[3]!=0)){return None;}
    let d=ICON_INDEX_R28B.get_or_init(||{
        let mut d=private_icons::Dictionary::new();
        for (i,&k) in keys.iter().enumerate(){d.insert(k,private_icons::Source::StockIndex(i));}
        d.insert(private_icons::NORMAL,private_icons::Source::Rgba(&TROPHY_NORMAL));
        d.insert(private_icons::FOCUS,private_icons::Source::Rgba(&TROPHY_FOCUS));
        log(&format!("PAUSE06 MAR3 A771 STOCK slot={} keys={} pairs={} private_index={}",location.index(),keys.len(),MENU_PAIRS.get().map_or(6,Vec::len),d.len()));
        d
    });
    if d.len()!=keys.len()+2 || !keys.iter().enumerate().all(|(i,k)|d.get(k)==Some(&private_icons::Source::StockIndex(i))){return None;}
    Some(())
}
fn trophy_asset_check() {
    let normal = TROPHY_NORMAL.chunks_exact(4).filter(|p| p[3] != 0).count();
    let focus = TROPHY_FOCUS.chunks_exact(4).filter(|p| p[3] != 0).count();
    log(&format!("PAUSE06 R35 EMBEDDED TROPHY normal={} focus={} bytes=16384 each; native factory pending", normal, focus));
}
fn read<const N:usize>(address:usize)->Option<[u8;N]> {
    if address < 0x10000 || address.checked_add(N).is_none() {return None;}
    let mut data=[0u8;N];
    #[cfg(windows)]
    {
        let mut got=0usize;
        let ok=unsafe{ReadProcessMemory(GetCurrentProcess(),address as *const c_void,data.as_mut_ptr().cast(),N,&mut got)};
        return (ok!=0&&got==N).then_some(data);
    }
    #[cfg(not(windows))]
    {
        return super::platform_read(address, &mut data).then_some(data);
    }
}
fn field32(ptr:*mut c_void, offset:usize)->Option<u32>{
    if ptr.is_null(){return None;}
    read::<4>((ptr as usize).checked_add(offset)?).map(u32::from_le_bytes)
}
// All title-code callbacks and function pointers use `extern "win64"` rather than
// `extern "system"`: identical on x86_64 Windows, required on x86_64 Linux where
// `extern "system"` selects the System V ABI instead of Microsoft x64.
type Native = unsafe extern "win64" fn(*mut c_void,usize,usize,usize)->usize;
unsafe fn forward(index:usize,p:*mut c_void,a:usize,b:usize,c:usize)->usize {
    // All original addresses are published before the first slot is changed.
    let f:Native=std::mem::transmute(ORIGINAL[index].load(O));
    f(p,a,b,c)
}
unsafe extern "win64" fn enter(p:*mut c_void,a:usize,b:usize,c:usize)->usize {
    let result=forward(0,p,a,b,c);
    match field32(p,0x188) {
        Some(LANDING)=>{
            pat13_page_enter(LANDING);
            let addr=p as usize;
            if ACTIVE.swap(addr,O)!=addr {event(format!("PAT1 t_ms={} landing_enter_after_forward host={addr:x}",clock_ms()));clear_route_state();READY.store(0,O);TRIES.store(0,O);ENTER.fetch_add(1,O);if let Ok(mut scene)=SCENE.try_lock(){*scene=None;}}
            match addr.checked_add(0x181).and_then(read::<1>) {
                Some([v]) if v!=0=>{
                    if READY.swap(addr,O)!=addr {SETUP.fetch_add(1,O);event(format!("PAT1 t_ms={} landing_ready host={addr:x}",clock_ms()));}

                    if ENABLED.load(O){inspect_page(addr);}
                },
                None=>{READ_FAIL.fetch_add(1,O);},
                _=>{}
            }
        },
        None=>{READ_FAIL.fetch_add(1,O);},
        Some(page)=>{pat13_page_enter(page);}
    }
    result
}
unsafe extern "win64" fn exit(p:*mut c_void,a:usize,b:usize,c:usize)->usize {
    let addr=p as usize;
    if addr!=0 && field32(p,0x188)==Some(LANDING) {
        if ACTIVE.compare_exchange(addr,0,O,O).is_ok(){READY.store(0,O);EXIT.fetch_add(1,O);event(format!("PAT1 t_ms={} landing_exit_before_forward host={addr:x}",clock_ms()));capture_exit(addr);}
    }
    forward(1,p,a,b,c)
}
unsafe extern "win64" fn launch(p:*mut c_void,a:usize,b:usize,c:usize)->usize {
    if let Some(app)=field32(p,0x20){
        LAST_APP.store(app,O);LAUNCH.fetch_add(1,O);
        if app==SETTINGS{SETTINGS_LAUNCH.fetch_add(1,O);}
        report_launch(app);
        if app==SETTINGS {
            // R33 opened the Hub on leaving Settings. Never consume this callback.
            if LAUNCH.load(O)<=128 {event("PAUSE06 R35 STATE UPDATE forwarded".into());}
            observe_launch();
        }
    } else {READ_FAIL.fetch_add(1,O);}
    forward(2,p,a,b,c)
}
unsafe extern "win64" fn action(p:*mut c_void,a:usize,b:usize,c:usize)->usize{
    let n=ACTION_CALLS.fetch_add(1,O);
    if let Some(app)=field32(p,0x20){
        if n<128 {
            event(format!("PAUSE06 R35 ACTION REQUEST app={app:08x} call={} object={:p} state={:?}",n+1,p,field32(p,0x18)));
        }
        if n<128 {event(format!("PAUSE06 R35 ACTION FORWARD app={app:08x}"));}
    }else{
        READ_FAIL.fetch_add(1,O);
    }
    forward(3,p,a,b,c)
}
unsafe fn matches_layout(m:&Image)->bool {
    if m.size!=SIZE || m.base.checked_add(m.size).is_none(){return false;}
    if !helpers_ok(m.base) || !mutation_helpers_ok(m.base){return false;}
    if !executable(m.base+STATE_LEAF) || read::<4>(m.base+STATE_LEAF)!=Some(STATE_LEAF_SIGNATURE){return false;}
    if !executable(m.base+ACTION_BODY) || !executable(m.base+ACTION_REQUEST)
        || read::<33>(m.base+ACTION_BODY)!=Some(ACTION_BODY_SIGNATURE){return false;}
    (0..SLOTS.len()).all(|i|read_slot(m.base+SLOTS[i])==Some(m.base+TARGETS[i]) && executable(m.base+TARGETS[i]) && read::<16>(m.base+TARGETS[i])==Some(SIGNATURES[i]))
}
// R47: report the exact failed gate without calling or patching unverified code.
unsafe fn report_layout_failure(m:&Image){
    if m.size!=SIZE || m.base.checked_add(m.size).is_none(){return;}
    log(&format!("PAUSE06 R47 AUDIT image={} size={:#x} text={} helpers={} mutation={} state={} action={}",m.name,m.size,
        read::<12>(m.base+0x0375D280)==Some(TEXT)&&executable(m.base+0x0375D280),helpers_ok(m.base),mutation_helpers_ok(m.base),
        executable(m.base+STATE_LEAF)&&read::<4>(m.base+STATE_LEAF)==Some(STATE_LEAF_SIGNATURE),
        executable(m.base+ACTION_BODY)&&executable(m.base+ACTION_REQUEST)&&read::<33>(m.base+ACTION_BODY)==Some(ACTION_BODY_SIGNATURE)));
    for i in 0..SLOTS.len(){
        let target=m.base+TARGETS[i];
        let live=read_slot(m.base+SLOTS[i]);
        log(&format!("PAUSE06 R47 SLOT index={} slot_rva={:#x} expected_rva={:#x} live_rva={:?} executable={} signature={} bytes={:02x?}",i,SLOTS[i],TARGETS[i],live.and_then(|v|v.checked_sub(m.base)),executable(target),read::<16>(target)==Some(SIGNATURES[i]),read::<16>(target)));
    }
    report_vtables(m.base);
    for (rva,expected) in LOOKUPS.iter().chain(MUTATION.iter()){
        let actual=read::<16>(m.base+*rva);
        if actual!=Some(*expected)||!executable(m.base+*rva){log(&format!("PAUSE06 R47 HELPER rva={:#x} actual={:02x?} expected={:02x?}",rva,actual,expected));}
    }
}
fn sample()->[usize;8]{[ENTER.load(O),SETUP.load(O),EXIT.load(O),LAUNCH.load(O),SETTINGS_LAUNCH.load(O),usize::from(ACTIVE.load(O)!=0),usize::from(READY.load(O)!=0),READ_FAIL.load(O)]}
pub(super) unsafe fn run(){
    trophy_asset_check();
    log("PAUSE06 NATIVE ENTRY R10 R2: waiting for verified layout; experimental native entry");
    let t=Instant::now();
    let mut reported=false;
    let image=loop {
        let mut hits=images().into_iter().filter(|m|matches_layout(m));
        if let Some(m)=hits.next(){
            if hits.next().is_some(){log("PAUSE06 SKIP ambiguous layout");return;}
            break m;
        }
        if !reported && t.elapsed()>Duration::from_secs(2){
            reported=true;
            for m in images(){report_layout_failure(&m);}
        }
        if t.elapsed()>Duration::from_secs(120){
            #[cfg(windows)]
            {
                let summary=images().into_iter().filter(|m|m.name.starts_with("larp")||m.size==SIZE)
                    .map(|m|format!("{}:{:#x}",m.name,m.size)).collect::<Vec<_>>().join(", ");
                log(&format!("PAUSE183 verified layout expected_size={SIZE:#x}; candidate_images=[{summary}]; native insertion remains disabled"));
            }
            log("PAUSE06 SKIP exact layout not found (possibly unsupported or already hooked)");return;
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    if !matches_layout(&image){log("PAUSE06 SKIP layout changed");return;}
    report_vtables(image.base);
    let (tx,rx)=sync_channel::<String>(128);
    if EVENTS.set(tx).is_err() || CLOCK.set(Instant::now()).is_err(){log("PAUSE06 SKIP already initialized");return;}
    BASE.store(image.base,O);
    let hooks=[enter as *const () as usize,exit as *const () as usize,launch as *const () as usize,action as *const () as usize];
    // The callbacks must never outlive this module.
    if !pin_module(hooks[0]){log("PAUSE06 SKIP DLL pin failed");return;}
    log("PAUSE06 R47F deferred cooperative resolver; guest entry untouched");
    for i in 0..SLOTS.len() {ORIGINAL[i].store(image.base+TARGETS[i],O);}
    for i in 0..SLOTS.len() {
        if !patch_if(image.base+SLOTS[i],image.base+TARGETS[i],hooks[i]){
            let mut restored=true;
            for j in (0..i).rev(){restored &= patch_if(image.base+SLOTS[j],hooks[j],image.base+TARGETS[j]);}
            // R47D: no text hook installed
            log(&format!("PAUSE06 FAIL slot={i} rollback={restored}; restart game"));return;
        }
    }
    ENABLED.store(true,O);
    log(&format!("PAUSE06 R47F PASS installed=4/4 text_hook=deferred image={} base={:#x}; native entry enabled",image.name,image.base));
    let mut last=[0usize;8];
    let mut last_focus=String::new();
    let mut pat_last=String::new();
    let mut diagnostic_at=Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(25));
        poll_route_focus();
        pat_poll(&mut pat_last);

        if diagnostic_at.elapsed()>=Duration::from_millis(150){
            diagnostic_at=Instant::now();
            poll_focus(&mut last_focus);
            poll_native_icon();
        }
        while let Ok(line)=rx.try_recv(){log(&line);}
        let s=sample();
        if s!=last {
            log(&format!("PAUSE06 lifecycle enter={} setup={} exit={} launches={} settings={} active={} ready={} read_fail={} last_app={:#010x} focus_snapshots={} dropped={}",s[0],s[1],s[2],s[3],s[4],s[5],s[6],s[7],LAST_APP.load(O),SNAPSHOTS.load(O),DROPPED.load(O)));
            last=s;
        }
    }
}

// Read-only exploration of the verified landing page. Every game pointer read is checked.
const LOOKUPS: [(usize,[u8;16]);4]=[
    (0x19DA0,[0x89,0x0A,0xC3,0xCC,0xCC,0xCC,0xCC,0xCC,0xCC,0xCC,0xCC,0xCC,0xCC,0xCC,0xCC,0xCC]),
    (0x169DA90,[0x56,0x48,0x83,0xEC,0x30,0x48,0x8D,0x54,0x24,0x2C,0x48,0x8D,0x74,0x24,0x28,0x89]),
    (0x593240,[0x56,0x57,0x48,0x83,0xEC,0x28,0x48,0x8D,0x7C,0x24,0x24,0x48,0x89,0xCE,0x48,0x89]),
    (0x1A3F210,[0x56,0x57,0x48,0x83,0xEC,0x28,0x49,0xC7,0x00,0x00,0x00,0x00,0x00,0x48,0x85,0xD2]),
];
const LIST:usize=0x631AD00;
const BUTTON:usize=0x6310470;
const TEXT_WIDGET:usize=0x61A2C90;
const GROUP:usize=0x61B9F10;
const FOCUSABLE:usize=0x61B9AE0;
const PANEL_ID:u32=0x2482E34C;
const SETTINGS_LABEL:u32=0x2226FB22;
const MAX_TRIES:usize=24;
static BASE:AtomicUsize=AtomicUsize::new(0);
static TRIES:AtomicUsize=AtomicUsize::new(0);
static SCENE:Mutex<Option<Scene>>=Mutex::new(None);
static EVENTS:OnceLock<SyncSender<String>>=OnceLock::new();
static DROPPED:AtomicUsize=AtomicUsize::new(0);
static CLOCK:OnceLock<Instant>=OnceLock::new();
static LAST_EXIT_MS:AtomicUsize=AtomicUsize::new(0);
static LAST_PICK:AtomicUsize=AtomicUsize::new(0); // 0 unknown, 1 Settings, 2 another button
static LAST_EXIT_SEQ:AtomicUsize=AtomicUsize::new(0);
static SNAPSHOTS:AtomicUsize=AtomicUsize::new(0);

#[derive(Clone)]
struct FocusRef { owner:usize, owner_kind:usize, set:usize, index:usize, behaviour:usize }
#[derive(Clone)]
struct ButtonInfo { index:usize,label:u32,keys:Vec<(u32,u32)>,node:usize,text:usize,focus:Vec<FocusRef> }
#[derive(Clone)]
struct Scene { host:usize,panel:usize,group:usize,buttons:Vec<ButtonInfo>,created:usize,ui_thread:u32,seq:usize }
static LIVE_LAUNCHES:AtomicUsize=AtomicUsize::new(0);
static SCENE_SEQ:AtomicUsize=AtomicUsize::new(0);
const OBSERVE_MS:usize=90_000;
fn event(line:String){
    if EVENTS.get().map_or(true,|q|q.try_send(line).is_err()){DROPPED.fetch_add(1,O);}
}
fn clock_ms()->usize{CLOCK.get().map_or(0,|t|t.elapsed().as_millis().min((usize::MAX-1) as u128) as usize+1)}
fn ptr(p:usize,offset:usize)->Option<usize>{read::<8>(p.checked_add(offset)?).map(|x|u64::from_le_bytes(x) as usize)}
fn word(p:usize,offset:usize)->Option<u32>{read::<4>(p.checked_add(offset)?).map(u32::from_le_bytes)}
fn half(p:usize,offset:usize)->Option<u16>{read::<2>(p.checked_add(offset)?).map(u16::from_le_bytes)}
fn image_addr(base:usize,p:usize)->bool{p>=base && p-base<SIZE}
unsafe fn class(base:usize,p:usize)->Option<usize>{
    let vt=ptr(p,0)?;
    if !image_addr(base,vt){return None;}
    let entry=ptr(vt,0)?;
    if !executable(entry){return None;}
    Some(vt-base)
}
const CLASSES:[(&str,usize);5]=[("list",LIST),("button",BUTTON),("text",TEXT_WIDGET),("group",GROUP),("focusable",FOCUSABLE)];
/// First of a class's four leading virtual functions that isn't code, as (index, address).
/// Another mod may have replaced one with its own function, so it can be outside the game image.
unsafe fn vtable_fault(base:usize,class:usize)->Option<(usize,Option<usize>)>{
    (0..4).map(|i|(i,ptr(base+class,i*8))).find(|(_,v)|!v.is_some_and(|v|executable(v)))
}
/// Names every virtual function above that another module replaced, or that isn't code.
unsafe fn report_vtables(base:usize){
    for (name,class) in CLASSES{
        for i in 0..4{
            let entry=ptr(base+class,i*8);
            let ok=entry.is_some_and(|v|executable(v));
            if ok&&entry.is_some_and(|v|image_addr(base,v)){continue;}
            let owner=entry.and_then(|v|images().into_iter().find(|m|v>=m.base&&v-m.base<m.size)).map_or("unknown".to_string(),|m|m.name);
            log(&format!("PAUSE06 VTABLE class={name} index={i} address={:#x} module={owner} {}",entry.unwrap_or(0),if ok{"accepted"}else{"blocked"}));
        }
    }
}
unsafe fn helpers_ok(base:usize)->bool{
    LOOKUPS.iter().all(|(rva,bytes)| executable(base+*rva) && read::<16>(base+*rva)==Some(*bytes))
    && CLASSES.iter().all(|(_,class)|vtable_fault(base,*class).is_none())
}
unsafe fn kids(base:usize,node:usize)->Option<Vec<usize>>{
    class(base,node)?;
    type Convert=unsafe extern "win64" fn(*mut c_void)->*mut c_void;
    let convert:Convert=std::mem::transmute(base+LOOKUPS[2].0);
    let c=convert(node as *mut c_void) as usize;
    if c==0{return Some(Vec::new());}
    class(base,c)?;
    let n=word(c,0x16C)? as usize;
    if n>256{return None;}
    if n==0{return Some(Vec::new());}
    let array=ptr(c,0x170)?;
    let mut out=Vec::with_capacity(n);
    for i in 0..n{
        let child=ptr(array,i*8)?;
        if child==0{return None;}
        out.push(child);
    }
    Some(out)
}
// Bounded iterative tree traversal; reject a malformed or incomplete tree rather than guessing.
unsafe fn walk(base:usize,root:usize,limit:usize,depth_limit:usize)->Option<Vec<(usize,usize)>>{
    let mut todo=vec![(root,0usize)];
    let mut seen=Vec::new();
    while let Some((node,depth))=todo.pop(){
        if seen.iter().any(|&(p,_)|p==node){continue;}
        if seen.len()>=limit || depth>depth_limit{return None;}
        let kind=class(base,node)?;
        let children=kids(base,node)?;
        if todo.len()+children.len()>limit{return None;}
        seen.push((node,kind));
        todo.extend(children.into_iter().rev().map(|p|(p,depth+1)));
    }
    Some(seen)
}
// Stop at the exact sidebar identity instead of exploring unrelated menu branches.
unsafe fn locate_panel(base:usize,root:usize)->Option<usize>{
    use std::collections::VecDeque;
    let mut todo=VecDeque::new();
    todo.push_back((root,0usize));
    let mut seen=Vec::new();
    while let Some((node,depth))=todo.pop_front(){
        if seen.contains(&node){continue;}
        if seen.len()>=768{return None;}
        seen.push(node);
        if class(base,node)==Some(LIST) && word(node,0x134)==Some(PANEL_ID){return Some(node);}
        if depth>=16{continue;}
        if let Some(children)=kids(base,node){
            if todo.len()+children.len()>768{return None;}
            todo.extend(children.into_iter().map(|p|(p,depth+1)));
        }
    }
    None
}
unsafe fn scan(base:usize,host:usize)->Result<Scene,&'static str>{
    if !helpers_ok(base){return Err("native helper signature changed");}
    type Resolve=unsafe extern "win64" fn(u32,*mut u32);
    type Lookup=unsafe extern "win64" fn(u32)->*mut c_void;
    let resolve:Resolve=std::mem::transmute(base+LOOKUPS[0].0);
    let lookup:Lookup=std::mem::transmute(base+LOOKUPS[1].0);
    let mut key=0;
    resolve(LANDING,&mut key);
    if key==0{return Err("page key not resolved");}
    let view=lookup(key) as usize;
    if view==0{return Err("live view unavailable");}
    let panel=locate_panel(base,view).ok_or("sidebar panel unavailable")?;
    let children=kids(base,panel).ok_or("sidebar children unreadable")?;
    let mut buttons=Vec::new();
    for (index,node) in children.into_iter().enumerate(){
        if class(base,node)!=Some(BUTTON){continue;}
        // Skip rows owned by PengVIn (1) or another mod (3) so their cloned Settings
        // rows never make stock Settings lookup ambiguous. Keep title (0) and ours (2).
        let owner = row_owner(node);
        if owner == 1 || owner == 3 { continue; }
        let sub=walk(base,node,128,8).ok_or("button tree incomplete")?;
        let labels:Vec<u32>=sub.iter().filter_map(|&(p,c)|{
            if c==TEXT_WIDGET{word(p,0x198)}else{None}
        }).collect();
        // The Settings row is identified by its exact text key, not a fixed list index.
        let label=if labels.contains(&ACH_LABEL){ACH_LABEL}else if labels.contains(&SETTINGS_LABEL){SETTINGS_LABEL}else{labels.first().copied().unwrap_or(0)};
        let text=sub.iter().filter(|&&(p,c)|c==TEXT_WIDGET&&word(p,0x198)==Some(label)).map(|&(p,_)|p).next().unwrap_or(0);
        let mut focus=Vec::new();
        for &(owner,kind) in &sub {
            focus.extend(own_focus(base,owner,kind));
        }
        let mut keys=Vec::new();
        for &(p,_) in &sub {
            let a=word(p,0x80).ok_or("widget key unreadable")?;
            let b=word(p,0x84).ok_or("widget key unreadable")?;
            if a!=0&&!keys.contains(&(a,b)){keys.push((a,b));}
        }
        buttons.push(ButtonInfo{index,label,keys,node,text,focus});
    }
    if buttons.iter().filter(|b|b.label==SETTINGS_LABEL).count()!=1{return Err("Settings row missing or ambiguous");}
    let set=ptr(panel,0x78).ok_or("sidebar behaviour set missing")?;
    let values=ptr(set,0).ok_or("sidebar behaviour array missing")?;
    let n=half(set,8).ok_or("sidebar behaviour count missing")? as usize;
    if n==0||n>64{return Err("sidebar behaviour count out of bounds");}
    let mut groups=Vec::new();
    for i in 0..n{
        let p=ptr(values,i*8).ok_or("sidebar behaviour unreadable")?;
        if p!=0 && class(base,p)==Some(GROUP){groups.push(p);}
    }
    if groups.len()!=1{return Err("focus group missing or ambiguous");}
    Ok(Scene{host,panel,group:groups[0],buttons,created:clock_ms(),ui_thread:current_thread_id(),seq:SCENE_SEQ.fetch_add(1,O)+1})
}
unsafe fn inspect_page(host:usize){
    let base=BASE.load(O);
    if base==0{return;}
    let Ok(mut current)=SCENE.try_lock() else{return;};
    // PAT24: a landing host can survive a focus transition while its widgets
    // are rebuilt. Refresh only on the existing native UI callback.
    if let Some(old)=current.as_ref().filter(|s|s.host==host){
        let rows_live=group_still_owned(base,old) && old.buttons.iter().all(|b|row_is_live(base,old,b));
        let focus_live=rows_live && old.buttons.iter().all(|b|!b.focus.is_empty() && b.focus.iter().all(|f|sample_flag(base,f).is_some()));
        if focus_live{return;}
        let now=clock_ms();
        let last=PAT24_REFRESH.load(O);
        if now.saturating_sub(last)<100{return;}
        PAT24_REFRESH.store(now,O);
        // Read-only recovery: never insert a second clone into a stale tree.
        if let Ok(updated)=scan(base,host){
            if updated.buttons.iter().filter(|b|b.label==ACH_LABEL).count()==1
                && updated.buttons.iter().filter(|b|b.label==SETTINGS_LABEL).count()==1
                && group_still_owned(base,&updated)
                && updated.buttons.iter().all(|b|row_is_live(base,&updated,b)) {
                event(format!("PAT24 FOCUS tree refreshed scene={}",updated.seq));
                *current=Some(updated);
                clear_route_state();
            }
        }
        return;
    }
    let attempt=TRIES.fetch_add(1,O);
    if attempt>=MAX_TRIES{return;}
    match scan(base,host){
        Ok(mut scene)=>{
            if !scene.buttons.iter().any(|b|b.label==ACH_LABEL) && !CLONE_DISABLED.load(O) {
                if current_thread_id()!=scene.ui_thread{return;}
                match add_entry(base,&scene) {
                    Ok(())=>match scan(base,host) {
                        Ok(updated)=>scene=updated,
                        Err(reason)=>{event(format!("PAUSE06 ENTRY inserted but rescan failed: {reason}; route will fail open"));CLONE_DISABLED.store(true,O);}
                    },
                    Err(reason)=>{event(format!("PAUSE06 ENTRY SKIP: {reason}"));CLONE_DISABLED.store(true,O);}
                }
            }
            if scene.buttons.iter().any(|b|b.label==ACH_LABEL){report_native_icons(base,&scene);}
            let rows=scene.buttons.iter().map(|b|format!("{}:{:08x}/{}keys/{}focus",b.index,b.label,b.keys.len(),b.focus.len())).collect::<Vec<_>>().join(" ");
            let settings=scene.buttons.iter().find(|b|b.label==SETTINGS_LABEL).map(|b|b.index).unwrap_or(usize::MAX);
            event(format!("PAUSE06 WIDGET PASS enter={} settings_index={} buttons={} focus_group=true rows(index:label/keys/focus)=[{}]",ENTER.load(O),settings,scene.buttons.len(),rows));
            event(format!("PAT1 t_ms={} tree_published scene={} rows={}",clock_ms(),scene.seq,scene.buttons.len()));
            *current=Some(scene);
        },
        Err(reason)=>{if attempt==0||attempt==MAX_TRIES-1{event(format!("PAUSE06 WIDGET waiting attempt={} reason={}",attempt+1,reason));}}
    }
}
unsafe fn pick(base:usize,scene:&Scene)->Option<(usize,(u32,u32),usize)>{
    if class(base,scene.group)!=Some(GROUP) || read::<16>(base+LOOKUPS[3].0)!=Some(LOOKUPS[3].1){return None;}
    let p=ptr(scene.group,0x78)?;
    let n=ptr(scene.group,0x80)?;
    if n==0||n>32{return None;}
    // Copy the path before invoking the verified, non-mutating key helper.
    let mut path=[0u32;32];
    for (i,x) in path.iter_mut().take(n).enumerate(){*x=word(p,4*i)?;}
    type Key=unsafe extern "win64" fn(*const u32,usize,*mut u32);
    let key_fn:Key=std::mem::transmute(base+LOOKUPS[3].0);
    let mut k=[0u32;2];
    key_fn(path.as_ptr(),n,k.as_mut_ptr());
    let key=(k[0],k[1]);
    if key.0==0{return None;}
    let mut matches=scene.buttons.iter().filter(|b|b.keys.contains(&key));
    let b=matches.next()?;
    if matches.next().is_some(){return None;}
    Some((if b.label==SETTINGS_LABEL{1}else{2},key,b.index))
}
unsafe fn capture_exit(host:usize){
    let seq=EXIT.load(O);
    LAST_EXIT_SEQ.store(seq,O);
    LAST_PICK.store(0,O);
    LAST_EXIT_MS.store(clock_ms(),O);
    let result=SCENE.try_lock().ok().and_then(|g|g.as_ref().cloned()).filter(|s|s.host==host);
    if let Some(scene)=result{
        let observation=snapshot(BASE.load(O),&scene);
        event(format!("PAUSE06 EXIT OBS scene={} {}",scene.seq,observation));
        let picked=if scene.ui_thread==current_thread_id(){pick(BASE.load(O),&scene)}else{None};
        if let Some((kind,key,index))=picked{
            LAST_PICK.store(kind,O);
            SNAPSHOTS.fetch_add(1,O);
            event(format!("PAUSE06 FOCUS exit={} pick={} row={} key={:08x}/{:08x}",seq,if kind==1{"SETTINGS"}else{"OTHER"},index,key.0,key.1));
            return;
        }
    }
    event(format!("PAUSE06 FOCUS exit={} pick=UNKNOWN",seq));
}
fn report_launch(app:u32){
    if LAUNCH.load(O)>64{return;}
    let last=LAST_EXIT_MS.load(O);
    let elapsed=if last==0{usize::MAX}else{clock_ms().saturating_sub(last)};
    let kind=match LAST_PICK.load(O){1=>"SETTINGS",2=>"OTHER",_=>"UNKNOWN"};
    event(format!("PAUSE06 LAUNCH app={:#010x} exit={} last_pick={} elapsed_ms={} fresh={}",app,LAST_EXIT_SEQ.load(O),kind,elapsed,elapsed<=2000));
}

// Passive measurements can outlive the early exit callback. They never call native
// functions on the worker thread and never use a captured address for a write.
fn own_focus(base:usize,owner:usize,kind:usize)->Vec<FocusRef>{
    let mut out=Vec::new();
    let Some(set)=ptr(owner,0x78) else{return out;};
    if set==0{return out;}
    let (Some(arr),Some(n))=(ptr(set,0),half(set,8)) else{return out;};
    if arr==0 || n>64{return out;}
    for i in 0..usize::from(n){
        if let Some(b)=ptr(arr,8*i){
            if b!=0 && ptr(b,0)==Some(base+FOCUSABLE){
                out.push(FocusRef{owner,owner_kind:kind,set,index:i,behaviour:b});
            }
        }
    }
    out
}

fn row_is_live(base:usize,scene:&Scene,b:&ButtonInfo)->bool{
    let Some(count)=word(scene.panel,0x16C) else{return false;};
    if count>256 || b.index>=count as usize{return false;}
    let Some(arr)=ptr(scene.panel,0x170) else{return false;};
    ptr(arr,b.index*8)==Some(b.node)
        && ptr(b.node,0)==Some(base+BUTTON)
        && b.text!=0 && ptr(b.text,0)==Some(base+TEXT_WIDGET)
        && word(b.text,0x198)==Some(b.label)
}
fn sample_flag(base:usize,f:&FocusRef)->Option<[u8;2]>{
    if ptr(f.owner,0)!=Some(base+f.owner_kind) || ptr(f.owner,0x78)!=Some(f.set){return None;}
    let count=half(f.set,8)? as usize;
    if count>64||f.index>=count{return None;}
    let array=ptr(f.set,0)?;
    if ptr(array,f.index*8)!=Some(f.behaviour) || ptr(f.behaviour,0)!=Some(base+FOCUSABLE){return None;}
    let bytes=read::<2>(f.behaviour.checked_add(0x40)?)?;
    // Check the exact behaviour identity again to avoid accepting a torn sample.
    if ptr(f.behaviour,0)!=Some(base+FOCUSABLE) || ptr(array,f.index*8)!=Some(f.behaviour){return None;}
    Some(bytes)
}
fn group_path(base:usize,scene:&Scene)->String{
    if ptr(scene.group,0)!=Some(base+GROUP){return "group=unavailable".into();}
    let Some(raw)=ptr(scene.group,0x80) else{return "path_count=unreadable".into();};
    let Some(p)=ptr(scene.group,0x78) else{return "path_ptr=unreadable".into();};
    if raw==0||raw>32{return format!("path_count={:#x}",raw);}
    let mut ids=Vec::new();
    for i in 0..raw{
        let Some(id)=word(p,4*i) else{return "path=unreadable".into();};
        ids.push(format!("{id:08x}"));
    }
    if ptr(scene.group,0x78)!=Some(p) || ptr(scene.group,0x80)!=Some(raw){return "path=changed".into();}
    format!("path_count={} path=[{}]",raw,ids.join(" "))
}
fn snapshot(base:usize,scene:&Scene)->String{
    if ptr(scene.panel,0)!=Some(base+LIST)||word(scene.panel,0x134)!=Some(PANEL_ID){
        return "panel=unavailable".into();
    }
    let mut focused=Vec::new();
    let mut rows=Vec::new();
    let mut live=0usize;
    for b in &scene.buttons{
        if !row_is_live(base,scene,b){rows.push(format!("{}:gone",b.index));continue;}
        live+=1;
        let mut flags=Vec::new();
        let mut set=false;
        for f in &b.focus{
            match sample_flag(base,f){
                Some([a,h])=>{set|=a!=0;flags.push(format!("{a:02x}/{h:02x}"));},
                None=>flags.push("??/??".into()),
            }
        }
        if set{focused.push(b.index);}
        rows.push(format!("{}:{}",b.index,flags.join(",")));
    }
    let pick=if live!=scene.buttons.len()||focused.len()!=1{"UNKNOWN".into()}else{format!("{}",focused[0])};
    format!("live_rows={}/{} focused_row={} flags=[{}] {}",live,scene.buttons.len(),pick,rows.join(" "),group_path(base,scene))
}
fn current_scene()->Option<Scene>{
    SCENE.try_lock().ok().and_then(|g|g.as_ref().cloned())
}
fn poll_focus(last:&mut String){
    let Some(scene)=current_scene() else{return;};
    if clock_ms().saturating_sub(scene.created)>OBSERVE_MS{return;}
    let state=snapshot(BASE.load(O),&scene);
    let fingerprint=format!("{} {}",scene.seq,state);
    if fingerprint!=*last{
        log(&format!("PAUSE06 POLL scene={} age_ms={} {}",scene.seq,clock_ms().saturating_sub(scene.created),state));
        *last=fingerprint;
    }
}
unsafe fn observe_launch(){
    if LIVE_LAUNCHES.fetch_add(1,O)>=40{return;}
    let base=BASE.load(O);
    let Some(scene)=current_scene() else{
        event("PAUSE06 LAUNCH OBS scene=none".into());
        return;
    };
    let observed=snapshot(base,&scene);
    // First compare a passive capture of the same tree. Never invoke a native lookup
    // from a different thread; refresh only on the previously observed UI callback thread.
    let same_thread=scene.ui_thread==current_thread_id();
    event(format!("PAUSE06 LAUNCH OBS scene={} age_ms={} same_thread={} {}",scene.seq,clock_ms().saturating_sub(scene.created),same_thread,observed));
    if !same_thread{return;}
    event(format!("PAUSE06 LAUNCH PATH {}",path_match_diag(base,&scene)));
    // Re-resolve the view once for each launch burst at most; this may reveal a rebuilt page.
    let attempt=LIVE_LAUNCHES.load(O);
    if attempt!=1 && attempt%4!=0{return;}
    match scan(base,scene.host){
        Ok(fresh)=>{
            let obs=snapshot(base,&fresh);
            event(format!("PAUSE06 LAUNCH FRESH scene={} {} {}",fresh.seq,obs,path_match_diag(base,&fresh)));
        },
        Err(reason)=>event(format!("PAUSE06 LAUNCH FRESH unavailable: {reason}")),
    }
}

unsafe fn path_match_diag(base:usize,scene:&Scene)->String{
    if ptr(scene.group,0)!=Some(base+GROUP) || read::<16>(base+LOOKUPS[3].0)!=Some(LOOKUPS[3].1){
        return "path_key=unavailable".into();
    }
    let (Some(p),Some(n))=(ptr(scene.group,0x78),ptr(scene.group,0x80)) else{return "path_key=unreadable".into();};
    if n==0||n>32{return format!("path_key=invalid_count({n:#x})");}
    let mut values=[0u32;32];
    for (i,v) in values.iter_mut().take(n).enumerate(){
        let Some(id)=word(p,i*4) else{return "path_key=unreadable_ids".into();};
        *v=id;
    }
    if ptr(scene.group,0x78)!=Some(p)||ptr(scene.group,0x80)!=Some(n){return "path_key=changed".into();}
    type Key=unsafe extern "win64" fn(*const u32,usize,*mut u32);
    let calculate:Key=std::mem::transmute(base+LOOKUPS[3].0);
    let mut k=[0u32;2];
    calculate(values.as_ptr(),n,k.as_mut_ptr());
    let rows:Vec<usize>=scene.buttons.iter().filter(|b|b.keys.contains(&(k[0],k[1]))).map(|b|b.index).collect();
    format!("path_key={:08x}/{:08x} matched_rows={:?}",k[0],k[1],rows)
}

// Only this experimental key is overridden; all other texts call the original lookup.
const ACH_LABEL:u32=0x4D524C41;
// Stable, NUL-terminated UTF-8 matching Meritline's title translations.
// Never return a pointer to a temporary String or CString to native UI.
fn achievement_title(locale:crate::locale::Locale)->&'static str{
    use crate::locale::Locale::*;
    match locale{
        Pt|PtPt=>"Conquistas\0",
        Ru=>"Достижения\0",
        Es=>"Logros\0",
        Fr=>"Succès\0",
        De=>"Erfolge\0",
        It=>"Obiettivi\0",
        Pl=>"Osiągnięcia\0",
        Ko=>"도전 과제\0",
        ZhCn|ZhTw=>"成就\0",
        Ja=>"実績\0",
        Tr=>"Başarımlar\0",
        En|Unknown=>"Achievements\0",
    }
}
// The cloned row inherits the native Settings text context. Query the
// stock label through the original lookup (not the detour), so a local
// game-language change is respected even before the profile poll runs.
// If the native label is unavailable or ambiguous, use the existing saved
// title locale, never the Windows or frontend language.
fn locale_from_settings(s:&str,profile:crate::locale::Locale)->Option<crate::locale::Locale>{
    use crate::locale::Locale::*;
    match s.trim(){
        "Settings"=>Some(En),
        "Configurações"=>Some(Pt),
        "Definições"=>Some(PtPt),
        "Настройки"=>Some(Ru),
        "Ajustes"|"Configuración"|"Configuraciones"=>Some(Es),
        "Paramètres"=>Some(Fr),
        "Einstellungen"=>Some(De),
        "Impostazioni"=>Some(It),
        "Ustawienia"=>Some(Pl),
        "설정"=>Some(Ko),
        "设置"|"设定"=>Some(ZhCn),
        "設定"=>match profile{Ja|ZhTw=>Some(profile),_=>None},
        "オプション"=>Some(Ja),
        "Ayarlar"=>Some(Tr),
        _=>None,
    }
}
fn probe_native_label(address:usize,profile:crate::locale::Locale)->Option<crate::locale::Locale>{
    // Bounded, guarded read. An unknown representation is never guessed.
    let bytes=read::<64>(address)?;
    let end=bytes.iter().position(|b|*b==0)?;
    let value=std::str::from_utf8(&bytes[..end]).ok()?;
    locale_from_settings(value,profile)
}
static LAST_LABEL_LOCALE:AtomicUsize=AtomicUsize::new(usize::MAX);

static ORIGINAL_TEXT:AtomicUsize=AtomicUsize::new(0);
static ENABLED:AtomicBool=AtomicBool::new(false);
static CLONE_DISABLED:AtomicBool=AtomicBool::new(false);
static CLONE_ATTEMPTS:AtomicUsize=AtomicUsize::new(0);
static HUB_REQUEST:AtomicBool=AtomicBool::new(false);
static LAST_REQUEST_MS:AtomicUsize=AtomicUsize::new(0);
const CLONE_REGISTRY:usize=0x69735F0;
const MUTATION:[(usize,[u8;16]);6]=[
    (0x19D49E0,[0x56,0x57,0x48,0x83,0xEC,0x28,0x49,0x8B,0x00,0x4C,0x89,0xC6,0x4C,0x89,0x4C,0x24]),
    (0x195C2C0,[0x56,0x48,0x83,0xEC,0x50,0x48,0x8D,0x54,0x24,0x30,0x48,0x8D,0x44,0x24,0x2F,0x4C]),
    (0x66BD60,[0x41,0x57,0x41,0x56,0x56,0x57,0x55,0x53,0x48,0x83,0xEC,0x28,0x8B,0xA9,0x34,0x01]),
    (0x1998580,[0x41,0x57,0x41,0x56,0x56,0x57,0x55,0x53,0x48,0x83,0xEC,0x48,0x44,0x89,0xC3,0x44]),
    (0xB851E0,[0x56,0x48,0x83,0xEC,0x20,0x48,0x89,0xCE,0xE8,0x43,0x00,0x00,0x00,0x48,0x89,0xF1]),
    (0x230B020,[0x56,0x57,0x55,0x53,0x48,0x83,0xEC,0x28,0x40,0x8A,0x69,0x40,0x89,0xD3,0x40,0x38]),
];

#[cfg(windows)]
#[link(name="meritline_pause_minhook",kind="static")]
extern "system" {
    fn MH_Initialize()->i32;
    fn MH_CreateHook(target:*mut c_void,detour:*mut c_void,original:*mut *mut c_void)->i32;
    fn MH_EnableHook(target:*mut c_void)->i32;
    fn MH_DisableHook(target:*mut c_void)->i32;
    fn MH_RemoveHook(target:*mut c_void)->i32;
}
unsafe extern "win64" fn text_lookup(ctx:*mut c_void,hash:u32,flag:u32)->*const c_char{
    let f:unsafe extern "win64" fn(*mut c_void,u32,u32)->*const c_char=
        std::mem::transmute(ORIGINAL_TEXT.load(O));
    if hash==ACH_LABEL{
        let profile=crate::locale::active();
        let native=if ctx.is_null(){None}else{
            probe_native_label(f(ctx,SETTINGS_LABEL,flag) as usize,profile)
        };
        if let Some(l) = native {
            crate::locale::observe_native(l);
        }
        let locale=native.unwrap_or(profile);
        let source=if native.is_some(){"native_menu"}else{"title_profile"};
        let stamp=(locale as usize)*2+(native.is_some() as usize);
        if LAST_LABEL_LOCALE.swap(stamp,O)!=stamp{
            event(format!("PAUSE06 R35 LABEL locale={locale:?} source={source}"));
        }
        return achievement_title(locale).as_ptr().cast();
    }
    let result=f(ctx,hash,flag);
    // Observe the port-owned PC settings key without substituting its result.
    if hash==0x53860577 && R47B_PC_LOOKUPS.fetch_add(1,O)<12 {
        event(format!("PAUSE06 R47B PC TEXT flag={flag} null={} bytes={:02x?}",result.is_null(),read::<32>(result as usize)));
    }
    result
}
static R47B_PC_LOOKUPS:AtomicUsize=AtomicUsize::new(0);
// R47F: hook the existing relay, not the guest resolver or host function.
static R47F_RELAY:AtomicUsize=AtomicUsize::new(0);
static R47F_LOCK:Mutex<()>=Mutex::new(());
unsafe extern "system" fn r47f_lookup(ctx:*mut c_void,hash:u32,flag:u32)->*const c_char{
    if hash==ACH_LABEL{return achievement_title(crate::locale::active()).as_ptr().cast();}
    let f:unsafe extern "system" fn(*mut c_void,u32,u32)->*const c_char=std::mem::transmute(ORIGINAL_TEXT.load(O));
    f(ctx,hash,flag)
}
#[cfg(windows)]
unsafe fn r47f_install(base:usize)->bool{
    let Ok(_guard)=R47F_LOCK.lock() else{return false;};
    let site=base+0x375D280;
    let Some(b)=read::<5>(site) else{return false;};
    if b[0]!=0xE9{return false;}
    let relay=(site+5).wrapping_add(i32::from_le_bytes([b[1],b[2],b[3],b[4]]) as isize as usize);
    let installed=R47F_RELAY.load(O);
    if installed!=0{return installed==relay && executable(relay) && read::<1>(relay)==Some([0xE9]);}
    let Some(bytes)=read::<35>(relay) else{return false;};
    if !executable(relay)||bytes[..6]!=[0xff,0x25,0,0,0,0]||bytes[14..21]!=TEXT[..7]||bytes[21..27]!=[0xff,0x25,0,0,0,0]{return false;}
    let host=u64::from_le_bytes(bytes[6..14].try_into().unwrap()) as usize;
    let resume=u64::from_le_bytes(bytes[27..35].try_into().unwrap()) as usize;
    if resume!=site+7||!executable(host)||!images().iter().any(|m|m.name.eq_ignore_ascii_case("larp.exe")&&host>=m.base&&host-m.base<m.size){return false;}
    let status=MH_Initialize();
    if status!=0&&status!=1{return false;}
    let target=relay as *mut c_void;
    let mut original=std::ptr::null_mut();
    let status=MH_CreateHook(target,r47f_lookup as *const () as *mut c_void,&mut original);
    if status!=0||original.is_null(){event(format!("PAUSE06 R47F CREATE FAIL status={status}"));return false;}
    ORIGINAL_TEXT.store(original as usize,O);
    if read::<35>(relay)!=Some(bytes)||read::<5>(site)!=Some(b){let _=MH_RemoveHook(target);return false;}
    let status=MH_EnableHook(target);
    if status!=0{let _=MH_RemoveHook(target);event(format!("PAUSE06 R47F ENABLE FAIL status={status}"));return false;}
    R47F_RELAY.store(relay,O);
    event(format!("PAUSE06 R47F COOPERATIVE PASS relay={relay:#x} host={host:#x} resume={resume:#x}"));
    read::<5>(site)==Some(b)&&read::<1>(relay)==Some([0xE9])
}

include!("mar/resolver.rs");

unsafe fn install_text_hook(base:usize)->bool{
    #[cfg(windows)]
    {
        // Recheck the exact candidate bytes while creating the trampoline.
        let site=base+0x375D280;
        let Some(before)=read::<12>(site) else{return false;};
        if !executable(site) || (before!=TEXT && (before[0]!=0xe9 || before[5..]!=TEXT[5..])){return false;}
        let target=site as *mut c_void;
        let status=MH_Initialize(); if status!=0 && status!=1{return false;}
        let mut original=std::ptr::null_mut();
        if MH_CreateHook(target,text_lookup as *const () as *mut c_void,&mut original)!=0 || original.is_null(){return false;}
        if read::<12>(site)!=Some(before){let _=MH_RemoveHook(target);return false;}
        ORIGINAL_TEXT.store(original as usize,O);
        if MH_EnableHook(target)!=0{let _=MH_RemoveHook(target);return false;}
        return true;
    }
    #[cfg(not(windows))]
    {
        let orig = super::platform_install_text_hook(base+0x375D280, text_lookup as *const () as usize);
        if orig == 0 { return false; }
        ORIGINAL_TEXT.store(orig, O);
        return true;
    }
}
unsafe fn remove_text_hook(base:usize){
    #[cfg(windows)]
    {
        let target=(base+0x375D280) as *mut c_void;
        // Leave the trampoline allocated until process exit; an in-flight callback
        // may still need it after the entry detour is disabled.
        let _=MH_DisableHook(target);
    }
    #[cfg(not(windows))]
    {
        let _ = base;
        super::platform_remove_text_hook();
    }
}
unsafe fn mutation_helpers_ok(base:usize)->bool{
    MUTATION.iter().all(|(rva,bytes)| executable(base+*rva)&&read::<16>(base+*rva)==Some(*bytes))
        && ptr(base+BUTTON,16)==Some(base+0x67EE90)&&executable(base+0x67EE90)
}

#[derive(Clone,Copy)]
enum AliasPolicy{Reject,Clear,ClearArray(usize)}
struct OwnedSlot{address:usize,owner:usize,offset:usize,value:usize,policy:AliasPolicy}
struct ObjectTree{
    nodes:Vec<(usize,usize)>,
    identities:std::collections::HashSet<usize>,
    slots:Vec<OwnedSlot>,
    keys:Vec<(usize,usize)>,
    description:Vec<usize>,
}
fn add_owned(tree:&mut ObjectTree,p:usize,offset:usize,policy:AliasPolicy)->Result<(),String>{
    let address=p.checked_add(offset).ok_or("overflow")?;
    let value=ptr(address,0).ok_or_else(||format!("owned field +{offset:#x} unreadable"))?;
    tree.slots.push(OwnedSlot{address,owner:p,offset,value,policy});
    Ok(())
}
unsafe fn object_inventory(base:usize,root:usize)->Result<ObjectTree,String>{
    use AliasPolicy::*;
    let nodes=walk(base,root,128,8).ok_or("incomplete widget tree")?;
    let mut tree=ObjectTree{nodes:nodes.clone(),identities:std::collections::HashSet::new(),
        slots:Vec::new(),keys:Vec::new(),description:Vec::new()};
    for &(node,kind) in &nodes{
        if !tree.identities.insert(node){return Err("duplicate widget".into());}
        tree.description.push(kind);
        for off in [0x78,0x90,0xB8,0xE8,0xF0,0xF8,0x100,0x140]{
            add_owned(&mut tree,node,off,Reject)?;
        }
        tree.keys.push((node+0x80,ptr(node,0x80).ok_or("widget key unreadable")?));
        match kind{
            BUTTON|0x619DBA0=>{},
            TEXT_WIDGET=>{
                for off in [0x168,0x1B8]{add_owned(&mut tree,node,off,Reject)?;}
                for off in [0x190,0x1B0]{add_owned(&mut tree,node,off,Clear)?;}
            },
            0x63100A0=>{
                add_owned(&mut tree,node,0x1C8,ClearArray(0x1C0))?;
                add_owned(&mut tree,node,0x1D8,ClearArray(0x1D0))?;
            },
            0x61A0F90=>{for off in [0x168,0x170,0x178]{add_owned(&mut tree,node,off,Clear)?;}},
            0x61A7660=>{for off in [0x168,0x170]{add_owned(&mut tree,node,off,Clear)?;}},
            _=>{return Err(format!("unaudited widget class {kind:#x}"));}
        }
        // The native down-cast is called only on the verified UI thread.
        type Container=unsafe extern "win64" fn(*mut c_void)->*mut c_void;
        let convert:Container=std::mem::transmute(base+LOOKUPS[2].0);
        let c=convert(node as *mut c_void) as usize;
        if c!=0{
            if class(base,c).is_none(){return Err("container class unreadable".into());}
            for off in [0x160,0x170,0x1B0]{add_owned(&mut tree,c,off,Reject)?;}
        }
        let set=ptr(node,0x78).ok_or("behaviour set unreadable")?;
        if set==0{continue;}
        if !tree.identities.insert(set){return Err("shared behaviour set inside subtree".into());}
        add_owned(&mut tree,set,0,Reject)?;
        let array=ptr(set,0).ok_or("behaviour array unreadable")?;
        let count=half(set,8).ok_or("behaviour count unreadable")? as usize;
        if count>64{return Err("behaviour count exceeds bound".into());}
        if count==0{continue;}
        if array==0||!tree.identities.insert(array){return Err("shared/missing behaviour array".into());}
        for i in 0..count{
            let b=ptr(array,i*8).ok_or("behaviour pointer unreadable")?;
            if b==0{continue;}
            if !tree.identities.insert(b){return Err("shared behaviour object inside subtree".into());}
            let k=class(base,b).ok_or("behaviour class unreadable")?;
            tree.description.push(k);
            match k{
                FOCUSABLE=>{},
                0x61B39C0=>{
                    if !verified_reset_only_behaviour(base,k){
                        return Err("0x61b39c0 destructor signature changed".into());
                    }
                },
                0x61B6690=>{
                    if !verified_reset_only_behaviour(base,k){
                        return Err("0x61b6690 destructor signature changed".into());
                    }
                },
                k if verified_reset_only_behaviour(base,k)=>{},

                0x61BED90=>{
                    add_owned(&mut tree,b,0x80,Clear)?;
                    for off in [0x60,0x68,0x70]{add_owned(&mut tree,b,off,Reject)?;}
                },
                0x61BD1E0=>{
                    for off in [0x80,0x1C0]{add_owned(&mut tree,b,off,Clear)?;}
                    add_owned(&mut tree,b,0xB8,Reject)?;
                },
                0x61B0380=>add_owned(&mut tree,b,0x50,Clear)?,
                0x61A9EF0=>add_owned(&mut tree,b,0x70,Reject)?,
                0x61B3B00=>add_owned(&mut tree,b,0x150,Clear)?,
                _=>return Err(format!("unaudited behaviour class {k:#x}")),
            }
        }
    }
    Ok(tree)
}
fn replace_word(address:usize,old:usize,new:usize)->bool{
    if ptr(address,0)!=Some(old){return false;}
    let bytes=(new as u64).to_le_bytes();
    #[cfg(windows)]
    {
        let mut written=0usize;
        let ok=unsafe{WriteProcessMemory(GetCurrentProcess(),address as *mut c_void,bytes.as_ptr().cast(),8,&mut written)};
        return ok!=0&&written==8&&ptr(address,0)==Some(new);
    }
    #[cfg(not(windows))]
    {
        return super::platform_write(address, &bytes) && ptr(address,0)==Some(new);
    }
}
fn replace_u32(address:usize,old:u32,new:u32)->bool{
    if word(address,0)!=Some(old){return false;}
    let bytes=new.to_le_bytes();
    #[cfg(windows)]
    {
        let mut written=0usize;
        let ok=unsafe{WriteProcessMemory(GetCurrentProcess(),address as *mut c_void,bytes.as_ptr().cast(),4,&mut written)};
        return ok!=0&&written==4&&word(address,0)==Some(new);
    }
    #[cfg(not(windows))]
    {
        return super::platform_write(address, &bytes) && word(address,0)==Some(new);
    }
}
fn validate_and_separate(base:usize,stock:&ObjectTree,copy:&ObjectTree)->Result<usize,String>{
    use AliasPolicy::*;
    if stock.description!=copy.description || stock.nodes.len()!=copy.nodes.len(){
        return Err("clone topology differs from stock".into());
    }
    if !stock.identities.is_disjoint(&copy.identities){
        return Err("clone shares a widget or behaviour object with stock".into());
    }
    let mut owned=stock.identities.clone();
    owned.extend(stock.slots.iter().filter_map(|f|(f.value!=0).then_some(f.value)));
    let mut edits:Vec<(usize,usize)>=Vec::new();
    for f in &copy.slots{
        if f.value==0||!owned.contains(&f.value){continue;}
        match f.policy{
            Reject=>{
                let clone_class=ptr(f.owner,0).filter(|p|image_addr(base,*p)).map(|p|p-base);
                let source=stock.slots.iter().find(|g|g.value==f.value)
                    .map(|g|format!("stock_offset={:#x} stock_owner_class={:?}",g.offset,
                        ptr(g.owner,0).filter(|p|image_addr(base,*p)).map(|p|format!("{:#x}",p-base))))
                    .unwrap_or_else(||"shared stock object".into());
                return Err(format!("shared protected allocation clone_offset={:#x} clone_owner_class={:?} {}",
                    f.offset,clone_class.map(|p|format!("{p:#x}")),source));
            },
            Clear=>edits.push((f.address,f.value)),
            ClearArray(countoff)=>{
                let object=f.address.checked_sub(countoff+8).ok_or("bad array field")?;
                let count_addr=object.checked_add(countoff).ok_or("bad count field")?;
                let count=ptr(count_addr,0).ok_or("array count unreadable")?;
                edits.push((count_addr,count));
                edits.push((f.address,f.value));
            }
        }
    }
    let stock_keys:std::collections::HashSet<usize>=stock.keys.iter().map(|k|k.1).filter(|v|*v!=0).collect();
    for &(addr,key) in &copy.keys{
        if key!=0&&stock_keys.contains(&key){edits.push((addr,key));}
    }
    edits.sort_unstable_by_key(|e|e.0);
    edits.dedup_by_key(|e|e.0);
    for &(addr,old) in &edits{
        if ptr(addr,0)!=Some(old){return Err("clone changed before sanitation".into());}
    }
    for &(addr,old) in &edits{
        if !replace_word(addr,old,0){return Err("clone sanitation write failed".into());}
    }
    Ok(edits.len())
}
// R10: native sprite-property proof. R9 showed six different icon hashes
// at +0x190 for NODE 04, all in the same dictionary. The detached clone
// inherits Settings' hash. Only the registered scalar property is modified;
// its runtime cache at +0x180 is deliberately not written.
const ICON_CLASS:usize=0x619DBA0;

const ICON_BANK:usize=0xF12C8D5E71C5119B;
const ICON_SETTINGS:u32=0xEEEF2841;
const ICON_MAP:u32=0x54853F96;
const ICON_MAP_FOCUS:u32=0xFB7201DB;
const ICON_BY_LABEL:[(u32,u32);6]=[
    (0x8860E613,ICON_MAP),(0xA08ABCF1,0x49F450F8),
    (0x487E79D9,0xFC40FF6E),(0x0D50921B,0xBC3F3895),
    (0x343AA933,0x22160851),(SETTINGS_LABEL,ICON_SETTINGS),
];

fn icon_property_layout_ok(base:usize)->bool{
    // R8: exact getter and descriptor. R9: inherited registered property
    // at +0x190, member name hash 0x5AAE9029, parent size 0x1A8.
    if ptr(base+ICON_CLASS,16)!=Some(base+0x593200)
        ||read::<8>(base+0x593200)!=Some([0x48,0x8B,0x05,0x21,0xE0,0x2B,0x06,0xC3])
        ||word(base+0x685129F,0x10)!=Some(0x190)
        ||word(base+0x685129F,0x18)!=Some(0x5AAE9029){return false;}
    let Some(desc)=ptr(base+0x6851228,0) else{return false;};
    if ptr(desc,0)!=Some(base+0x659E650)
        ||word(desc,0x68)!=Some(0xD7D3C441)
        ||word(desc,0x70)!=Some(0x1C0){return false;}
    let Some(parent)=ptr(desc,8) else{return false;};
    ptr(parent,0)==Some(base+0x659E650)
        &&word(parent,0x68)==Some(0xEDDE4511)
        &&word(parent,0x70)==Some(0x1A8)
}

// Learn the two sprite roles from rows whose original keys are still known.
// No writes or ownership changes during discovery.
#[derive(Clone,Debug,PartialEq,Eq)]
struct MenuPair {label:u32,normal:u32,focus:u32}
#[derive(Clone,Debug,PartialEq,Eq)]
struct SpriteSample {node:usize,id:u32,key:u32,active:u32}
static MENU_PAIRS:OnceLock<Vec<MenuPair>>=OnceLock::new();
fn settings_asset(focus:bool)->u32{
    MENU_PAIRS.get().and_then(|rows|rows.iter().find(|r|r.label==SETTINGS_LABEL))
        .map(|r|if focus{r.focus}else{r.normal})
        .unwrap_or(if focus{ICON_SETTINGS_FOCUS}else{ICON_SETTINGS})
}
fn choose_pairs(rows:&[(u32,Vec<SpriteSample>)])->Option<Vec<MenuPair>>{
    let mut votes=0;
    let mut role=None;
    for (label,sprites) in rows{
        let Some((_,nk))=ICON_BY_LABEL.iter().find(|(l,_)|l==label) else{continue;};
        let (_,fk)=ICON_FOCUS_BY_LABEL.iter().find(|(l,_)|l==label)?;
        if let (Some(n),Some(f))=(sprites.iter().find(|s|s.key==*nk),sprites.iter().find(|s|s.key==*fk)){
            let ids=(n.id,f.id);
            if ids.0==0||ids.1==0||ids.0==ids.1||role.is_some_and(|old|old!=ids){return None;}
            role=Some(ids);votes+=1;
        }
    }
    if votes<3{return None;}
    let (normal,focus)=role?;
    let mut used=Vec::new();
    let mut keys=Vec::new();
    let mut result=Vec::new();
    for (label,sprites) in rows{
        if !ICON_BY_LABEL.iter().any(|(l,_)|l==label){continue;}
        if result.iter().any(|r:&MenuPair|r.label==*label){return None;}
        let mut selected=[0;2];
        for (i,id) in [normal,focus].into_iter().enumerate(){
            let mut it=sprites.iter().filter(|s|s.id==id);
            let s=it.next()?;
            if it.next().is_some() || sprites.iter().filter(|x|x.key==s.key).count()!=1 ||
                s.node==0 || used.contains(&s.node)||keys.contains(&s.key)||
                matches!(s.key,0|u32::MAX|private_icons::NORMAL|private_icons::FOCUS)||
                (s.active!=0&&s.active!=s.key){return None;}
            let expected=if i==0{&ICON_BY_LABEL}else{&ICON_FOCUS_BY_LABEL};
            if expected.iter().any(|&(l,k)|l!=*label&&s.key==k)||
                (if i==0{&ICON_FOCUS_BY_LABEL}else{&ICON_BY_LABEL}).iter().any(|&(_,k)|s.key==k){return None;}
            used.push(s.node);keys.push(s.key);selected[i]=s.key;
        }
        result.push(MenuPair{label:*label,normal:selected[0],focus:selected[1]});
    }
    result.sort_by_key(|r|r.label);
    result.iter().any(|r|r.label==SETTINGS_LABEL).then_some(result)
}
unsafe fn sample_pairs(base:usize,scene:&Scene)->Option<Vec<MenuPair>>{
    if scene.buttons.len()>64 || current_thread_id()!=scene.ui_thread || !icon_property_layout_ok(base){return None;}
    let mut rows=Vec::new();
    for row in &scene.buttons{
        if !ICON_BY_LABEL.iter().any(|&(l,_)|row.label==l){continue;}
        if !row_is_live(base,scene,row){return None;}
        let mut sprites=Vec::new();
        for (p,k) in walk(base,row.node,64,8)? {
            if k==ICON_CLASS && ptr(p,0x188)==Some(ICON_BANK){
                sprites.push(SpriteSample{node:p,id:word(p,0x134)?,key:word(p,0x190)?,active:word(p,0x180)?});
            }
        }
        rows.push((row.label,sprites));
    }
    choose_pairs(&rows)
}
unsafe fn menu_contract(base:usize,scene:&Scene)->bool{
    if let Some(pairs)=sample_pairs(base,scene){
        if sample_pairs(base,scene).as_ref()!=Some(&pairs){return false;}
        if let Some(saved)=MENU_PAIRS.get(){return saved==&pairs;}
        let count=pairs.len();
        if MENU_PAIRS.set(pairs).is_err(){return false;}
        event(format!("PAUSE06 MAR3 A771 MENU pairs={count} repeated=true"));
        return true;
    }
    MENU_PAIRS.get().is_none()
}

fn icon_from_tree(nodes:&[(usize,usize)])->Option<usize>{
    // A detached row inherits Settings. After a successful assignment it
    // carries our own key. Never choose between ambiguous siblings.
    let mut matches=nodes.iter().filter(|&&(p,k)|k==ICON_CLASS && ((ptr(p,0x188)==Some(native_bank::BANK)&&word(p,0x190)==Some(private_icons::NORMAL)) || matches!(
        (ptr(p,0x188),word(p,0x190)),
        (Some(ICON_BANK),Some(v)) if v==settings_asset(false)
    )));
    let &(node,_)=matches.next()?;
    matches.next().is_none().then_some(node)
}
unsafe fn verified_stock_icons(base:usize,scene:&Scene,clone_id:u32)->bool{
    let min_rows=if cfg!(windows){MENU_PAIRS.get().map_or(6,Vec::len)}else{2};
    if scene.buttons.len()<min_rows || scene.buttons.len()>64{
        event(format!("PAUSE06 R10 R2 ICON STOCK rows={} outside supported bounds",scene.buttons.len()));
        return false;
    }
    let mut seen=Vec::with_capacity(6);
    let anchors=MENU_PAIRS.get().map(|rs|rs.iter().map(|r|(r.label,r.normal)).collect::<Vec<_>>()).unwrap_or_else(||ICON_BY_LABEL.to_vec());
    for (label,expected) in anchors{
        let mut found=scene.buttons.iter().filter(|b|b.label==label);
        let Some(row)=found.next() else{
            if cfg!(not(windows)) && label!=SETTINGS_LABEL{
                event(format!("PAUSE06 R10 R2 ICON STOCK label={label:08x} absent (host-owned); skipped"));
                continue;
            }
            event(format!("PAUSE06 R10 R2 ICON STOCK missing label={label:08x}"));return false;
        };
        if found.next().is_some()||!row_is_live(base,scene,row){return false;}
        let Some(tree)=walk(base,row.node,64,8) else{return false;};
        let Some(icon)=sprite_by_asset(&tree,ICON_BANK,expected) else{return false;};
        if seen.contains(&icon){return false;}
        seen.push(icon);
        if cfg!(windows) && label==SETTINGS_LABEL && word(icon,0x134)!=Some(clone_id){return false;}
        let bank=ptr(icon,0x188);
        let property=word(icon,0x190);
        let active=word(icon,0x180);
        // R10's first UI callback precedes the native render update. A zero
        // active key is valid at that point; the registered property must
        // still match all six R9 records, and their dictionary must match.
        let ok=bank==Some(ICON_BANK)&&property==Some(expected)
            &&(active==Some(0)||active==Some(expected));
        event(format!("PAUSE06 R10 R2 ICON STOCK label={label:08x} expected={expected:08x} property={property:?} active={active:?} bank={bank:?} ok={ok}"));
        if !ok{return false;}
    }
    true
}
unsafe fn prepare_native_icon(base:usize,scene:&Scene,nodes:&[(usize,usize)],stock:&ObjectTree,after_init:bool)->Result<bool,String>{
    let stage=if after_init{"DETACHED_AFTER_INIT"}else{"PRE_INIT"};
    if !icon_property_layout_ok(base){
        event(format!("PAUSE06 R10 R2 ICON SKIP stage={stage} property descriptor mismatch"));
        return Ok(false);
    }
    let Some(p)=icon_from_tree(nodes) else{
        event(format!("PAUSE06 R10 R2 ICON SKIP stage={stage} detached icon missing or ambiguous"));
        return Ok(false);
    };
    if !word(p,0x134).is_some_and(|id|id!=0 && verified_stock_icons(base,scene,id)){
        event(format!("PAUSE06 R10 R2 ICON SKIP stage={stage} stock asset validation"));
        return Ok(false);
    }
    let property=word(p,0x190);
    let bank=ptr(p,0x188);
    let active=word(p,0x180);
    if stock.identities.contains(&p)||class(base,p)!=Some(ICON_CLASS)
        ||bank!=Some(ICON_BANK)||property!=Some(settings_asset(false))
        ||(after_init&&active!=Some(0)){
        event(format!("PAUSE06 R10 R2 ICON SKIP stage={stage} detached property={property:?} active={active:?} bank={bank:?}"));
        return Ok(false);
    }
    #[cfg(windows)]
    {
        // P2 isolation: retain the stock Settings sprite; no MAR allocation.
        event(format!("GDI P1 MAR disabled stage={stage}"));
        return Ok(false);

    }
    #[cfg(not(windows))]
    {
        native_trophy::ensure(base,scene.ui_thread);
        // Bind the independently registered bank only on the detached clone.
        // The bank and texture key are paired properties, not active cache fields.
        if native_bank::ensure(base,scene.ui_thread){
            if !replace_word(p+0x188,ICON_BANK,native_bank::BANK){
                return Err("R35 detached bank property write failed".into());
            }
            if !replace_u32(p+0x190,settings_asset(false),private_icons::NORMAL){
                let _=replace_word(p+0x188,native_bank::BANK,ICON_BANK);
                return Err("R35 detached texture property write failed; clone not inserted".into());
            }
            if ptr(p,0x188)!=Some(native_bank::BANK)||word(p,0x190)!=Some(private_icons::NORMAL){
                return Err("R35 paired icon property verification failed".into());
            }
            event(format!("PAUSE06 R35 WIDGET BOUND stage={stage} icon={p:#x} bank={:016x} key={:08x}",
                native_bank::BANK,private_icons::NORMAL));
            event(format!("PAUSE06 R10 R2 ICON PROPERTY stage={stage} detached={p:#x}; independent registered bank"));
            return Ok(true);
        }
        // Prefer changing the registered property before init. The fallback only
        // runs after the existing ownership checks, while detached and unresolved.
        // No active cache or stock icon is ever written.
        if !replace_u32(p+0x190,settings_asset(false),ICON_MAP){
            return Err("R10 R2 could not write detached icon property".into());
        }
        event(format!("PAUSE06 R10 R2 ICON PROPERTY stage={stage} old={ICON_SETTINGS:08x} new={ICON_MAP:08x} detached={p:#x}; native Map proof"));
        fallback_focus_sprite(nodes);
        Ok(true)
    }
}
// Stock-icon fallback: give the selected-state sprite the same stand-in as the
// normal one so the row never shows the Settings gear. Detached clone only.
fn fallback_focus_sprite(nodes:&[(usize,usize)]){
    if cfg!(windows){return;}
    if let Some(f)=sprite_by_asset(nodes,ICON_BANK,ICON_SETTINGS_FOCUS){
        let ok=replace_u32(f+0x190,ICON_SETTINGS_FOCUS,ICON_MAP_FOCUS);
        event(format!("PAUSE06 R10 R2 ICON FOCUS FALLBACK node={f:#x} new={ICON_MAP_FOCUS:08x} ok={ok}"));
    }
}
// The native selected row uses a second sprite candidate. Confirm that path
// with the six known stock focus keys before modifying any detached widget.
const ICON_SETTINGS_FOCUS:u32=0xB832F9A3;
const ICON_FOCUS_BY_LABEL:[(u32,u32);6]=[
    (0x8860E613,0xFB7201DB),(0xA08ABCF1,0x93D02962),
    (0x487E79D9,0x803C5B31),(0x0D50921B,0xC07F5D37),
    (0x343AA933,0x4FAF39EF),(SETTINGS_LABEL,ICON_SETTINGS_FOCUS),
];

fn sprite_by_asset(nodes:&[(usize,usize)],bank:usize,key:u32)->Option<usize>{
    let mut found=nodes.iter().filter(|&&(p,k)|k==ICON_CLASS&&
        ptr(p,0x188)==Some(bank)&&word(p,0x190)==Some(key));
    let &(p,_)=found.next()?;
    if found.next().is_some(){return None;}
    Some(p)
}
fn sprite_inventory(stage:&str,nodes:&[(usize,usize)]){
    for &(p,k) in nodes{
        if k!=ICON_CLASS{continue;}
        let id=word(p,0x134).map(|v|format!("{v:08x}")).unwrap_or_else(||"?".into());
        let bank=ptr(p,0x188).map(|v|format!("{v:016x}")).unwrap_or_else(||"?".into());
        let prop=word(p,0x190).map(|v|format!("{v:08x}")).unwrap_or_else(||"?".into());
        let active=word(p,0x180).map(|v|format!("{v:08x}")).unwrap_or_else(||"?".into());
        event(format!("PAUSE06 R35 SPRITE {stage} node={id} ptr={p:#x} bank={bank} property={prop} active={active}"));
    }
}
unsafe fn prepare_native_focus(base:usize,scene:&Scene,nodes:&[(usize,usize)],stock:&ObjectTree,after_init:bool)->Result<bool,String>{
    let stage=if after_init{"DETACHED_AFTER_INIT"}else{"PRE_INIT"};
    let Some(normal)=icon_from_tree(nodes)else{return Ok(false);};
    if ptr(normal,0x188)!=Some(native_bank::BANK)||word(normal,0x190)!=Some(private_icons::NORMAL)||
        !native_bank::live(base){
        event(format!("PAUSE06 R35 FOCUS SKIP stage={stage} custom normal bank unavailable"));
        return Ok(false);
    }
    let min_rows=if cfg!(windows){MENU_PAIRS.get().map_or(6,Vec::len)}else{2};
    if !icon_property_layout_ok(base)||current_thread_id()!=scene.ui_thread||scene.buttons.len()<min_rows||scene.buttons.len()>64{
        event(format!("PAUSE06 R35 FOCUS SKIP stage={stage} property or scene guard"));
        return Ok(false);
    }
    // Each known row must prove its selected key is on an independent
    // sprite of the same class as the normal key. No code hooks or cache edits.
    let mut stock_focus_id=None;
    let mut stock_focus_widgets=Vec::with_capacity(6);
    let anchors=MENU_PAIRS.get().map(|rs|rs.iter().map(|r|(r.label,r.focus)).collect::<Vec<_>>()).unwrap_or_else(||ICON_FOCUS_BY_LABEL.to_vec());
    for (label,key) in anchors{
        let mut found=scene.buttons.iter().filter(|b|b.label==label);
        let Some(row)=found.next()else{
            if cfg!(not(windows)) && label!=SETTINGS_LABEL{continue;}
            return Ok(false);
        };
        if found.next().is_some()||!row_is_live(base,scene,row){return Ok(false);}
        let Some(tree)=walk(base,row.node,64,8)else{return Ok(false);};
        let Some(p)=sprite_by_asset(&tree,ICON_BANK,key)else{
            sprite_inventory("STOCK_FOCUS_CANDIDATES",&tree);
            event(format!("PAUSE06 R35 FOCUS SKIP stage={stage} stock label={label:08x} key={key:08x} missing or ambiguous"));
            return Ok(false);
        };
        let id=word(p,0x134);
        let active=word(p,0x180);
        let normal_key=MENU_PAIRS.get().and_then(|rs|rs.iter().find(|r|r.label==label)).map(|r|r.normal).or_else(||ICON_BY_LABEL.iter().find(|(l,_)|*l==label).map(|(_,k)|*k));
        let pass=id.is_some()&&normal_key.and_then(|k|sprite_by_asset(&tree,ICON_BANK,k)).is_some_and(|n|p!=n)&&
            (active==Some(0)||active==Some(key));
        event(format!("PAUSE06 R35 FOCUS STOCK label={label:08x} key={key:08x} node={id:?} active={active:?} ok={pass}"));
        if !pass{return Ok(false);}
        stock_focus_widgets.push(p);
        if label==SETTINGS_LABEL{stock_focus_id=id;}
    }
    let Some(p)=sprite_by_asset(nodes,ICON_BANK,settings_asset(true))else{
        sprite_inventory("DETACHED_FOCUS_CANDIDATES",nodes);
        event(format!("PAUSE06 R35 FOCUS SKIP stage={stage} detached selected sprite missing or ambiguous"));
        return Ok(false);
    };
    let active=word(p,0x180);
    if p==normal||stock.identities.contains(&p)||stock_focus_widgets.contains(&p)||class(base,p)!=Some(ICON_CLASS)||
        stock_focus_id.is_none()||word(p,0x134)!=stock_focus_id||
        (after_init&&active!=Some(0))||
        (!after_init&&active!=Some(0)&&active!=Some(settings_asset(true))){
        event(format!("PAUSE06 R35 FOCUS SKIP stage={stage} detached selected sprite ownership/state"));
        return Ok(false);
    }
    if !replace_word(p+0x188,ICON_BANK,native_bank::BANK){
        return Err("R35 detached focus bank write failed; clone not inserted".into());
    }
    if !replace_u32(p+0x190,settings_asset(true),private_icons::FOCUS){
        let _=replace_word(p+0x188,native_bank::BANK,ICON_BANK);
        return Err("R35 detached focus key write failed; clone not inserted".into());
    }
    if ptr(p,0x188)!=Some(native_bank::BANK)||word(p,0x190)!=Some(private_icons::FOCUS){
        return Err("R35 detached focus property verification failed".into());
    }
    event(format!("PAUSE06 R35 FOCUS BOUND stage={stage} icon={p:#x} bank={:016x} key={:08x}",
        native_bank::BANK,private_icons::FOCUS));
    Ok(true)
}

fn log_native_icon(stage:&str,nodes:&[(usize,usize)]){
    if let Some(p)=icon_from_tree(nodes){
        event(format!("PAUSE06 R10 R2 ICON {stage} property={:?} active={:?} bank={:?}",
            word(p,0x190).map(|v|format!("{v:08x}")),
            word(p,0x180).map(|v|format!("{v:08x}")),
            ptr(p,0x188).map(|v|format!("{v:016x}"))));
    }else{
        event(format!("PAUSE06 R10 R2 ICON {stage} widget unavailable"));
    }
}
struct IconLiveRow{row:ButtonInfo,icon:usize,node_id:u32,path:usize,last:Option<(u32,u32,usize,Option<bool>)>}
struct IconLiveScene{scene:Scene,rows:Vec<IconLiveRow>}
static ICON_LIVE:Mutex<Option<IconLiveScene>>=Mutex::new(None);
unsafe fn report_native_icons(base:usize,scene:&Scene){
    let mut rows=Vec::new();
    for b in &scene.buttons{
        if !matches!(b.label,ACH_LABEL|SETTINGS_LABEL|0x8860E613)||!row_is_live(base,scene,b){continue;}
        if let Some(tree)=walk(base,b.node,64,8){
            let name=match b.label{ACH_LABEL=>"ACHIEVEMENTS",SETTINGS_LABEL=>"SETTINGS",_=>"MAP"};
            log_native_icon(name,&tree);
            sprite_inventory(name,&tree);
            for &(icon,k) in &tree{
                if k!=ICON_CLASS{continue;}
                if let (Some(path),Some(node_id))=(ptr(icon,0x80),word(icon,0x134)){
                    rows.push(IconLiveRow{row:b.clone(),icon,node_id,path,last:None});
                }
            }
        }
    }
    if let Ok(mut slot)=ICON_LIVE.try_lock(){
        *slot=Some(IconLiveScene{scene:scene.clone(),rows});
    }
}
fn poll_native_icon(){
    let base=BASE.load(O);
    if base==0{return;}
    let Ok(mut slot)=ICON_LIVE.try_lock()else{return;};
    let Some(capture)=slot.as_mut()else{return;};
    if clock_ms().saturating_sub(capture.scene.created)>60_000{return;}
    for r in &mut capture.rows{
        if !row_is_live(base,&capture.scene,&r.row)
            ||ptr(r.icon,0)!=Some(base+ICON_CLASS)
            ||word(r.icon,0x134)!=Some(r.node_id)
            ||ptr(r.icon,0x80)!=Some(r.path){continue;}
        let (Some(property),Some(active))=(word(r.icon,0x190),word(r.icon,0x180))else{continue;};
        if ptr(r.icon,0x80)!=Some(r.path)||!row_is_live(base,&capture.scene,&r.row){continue;}
        let Some(bank)=ptr(r.icon,0x188)else{continue;};
        let focused=exact_selected_id(base,&capture.scene).zip(word(r.row.node,0x134)).map(|(a,b)|a==b);
        if r.last==Some((property,active,bank,focused)){continue;}
        r.last=Some((property,active,bank,focused));
        if r.row.label==ACH_LABEL{
            let registered=bank==native_bank::BANK&&native_bank::live(base);
            let bound=registered&&matches!(active,private_icons::NORMAL|private_icons::FOCUS);
            if matches!(property,private_icons::NORMAL|private_icons::FOCUS) {
                native_trophy::audit(base,capture.scene.seq as usize,focused);
            }
            log(&format!("PAUSE06 R35 WIDGET LIVE scene={} node={:08x} bank={bank:016x} property={property:08x} active={active:08x} focused={focused:?} registered={registered} custom_active={bound}",capture.scene.seq,r.node_id));
        }
        let name=match r.row.label{ACH_LABEL=>"ACHIEVEMENTS",SETTINGS_LABEL=>"SETTINGS",_=>"MAP"};
        log(&format!("PAUSE06 R35 ICON LIVE {name} scene={} node={:08x} bank={bank:016x} property={property:08x} active={active:08x} focused={focused:?}",capture.scene.seq,r.node_id));
    }
}

unsafe fn add_entry(base:usize,scene:&Scene)->Result<(),String>{
    if CLONE_DISABLED.load(O){
        return Err("native insertion disabled after previous failure".into());
    }
    let attempt=CLONE_ATTEMPTS.fetch_add(1,O)+1;
    event(format!("PAUSE06 R45H ENTRY ATTEMPT number={attempt} scene={}",scene.seq));
    if !mutation_helpers_ok(base)||!helpers_ok(base){return Err("native helper layout changed".into());}
    let stock=scene.buttons.iter().find(|b|b.label==SETTINGS_LABEL).ok_or("no Settings row")?;
    if !row_is_live(base,scene,stock){return Err("Settings row not live".into());}
    if !r48a_install(base){return Err("R48A verified resolver unavailable; native menu preserved".into());}
    if word(stock.node,0x134)!=Some(0xFAD756AB){return Err("Settings path id differs from observed build".into());}

    // The sidebar contains UI children, not just the selectable sidebar buttons.
    // Snapshot the actual native child vector before creating any detached widget.
    let before=kids(base,scene.panel).ok_or("raw sidebar children unreadable")?;
    if before.is_empty()||before.len()>64{return Err(format!("raw sidebar child count out of bounds: {}",before.len()));}
    if word(scene.panel,0x16C)!=Some(before.len() as u32){return Err("raw sidebar count inconsistent".into());}
    if before.get(stock.index)!=Some(&stock.node)
        ||scene.buttons.iter().any(|b|before.get(b.index)!=Some(&b.node)||!row_is_live(base,scene,b)){
        return Err("raw sidebar snapshot does not match visible rows".into());
    }
    let classes:Vec<String>=before.iter().enumerate().map(|(i,&p)|
        format!("{}:{:x}",i,class(base,p).unwrap_or(0))).collect();
    event(format!("PAUSE06 SIDEBAR BEFORE raw_children={} visible_buttons={} settings_index={} classes=[{}]",
        before.len(),scene.buttons.len(),stock.index,classes.join(" ")));

    report_stock_classes(base,stock.node);
    let stock_tree=object_inventory(base,stock.node)?;
    event(format!("PAUSE06 CLONE stock inventory={:x?} nodes={} fields={}",stock_tree.description,stock_tree.nodes.len(),stock_tree.slots.len()));
    let registry=ptr(base+CLONE_REGISTRY,0).ok_or("clone registry unreadable")?;
    if registry==0||ptr(registry,0).is_none(){return Err("clone registry not ready".into());}

    type Descriptor=unsafe extern "win64" fn(*mut c_void)->*mut c_void;
    type Clone=unsafe extern "win64" fn(*mut c_void,*mut c_void,*mut *mut c_void,*mut c_void)->u8;
    type Init=unsafe extern "win64" fn(*mut c_void);
    let descriptor:Descriptor=std::mem::transmute(base+0x67EE90);
    let clone_fn:Clone=std::mem::transmute(base+MUTATION[0].0);
    let init:Init=std::mem::transmute(base+MUTATION[1].0);
    let desc=descriptor(stock.node as *mut c_void);
    if desc.is_null(){return Err("native clone descriptor missing".into());}
    let mut clone=std::ptr::null_mut();
    let ok=clone_fn(stock.node as *mut c_void,desc,&mut clone,registry as *mut c_void);
    let c=clone as usize;
    if ok==0||c==0||stock_tree.identities.contains(&c){return Err("native clone failed or returned stock".into());}

    // A failed detached clone is quarantined (not destroyed) because its ownership
    // cannot be trusted. Only one failed attempt is permitted per process.
    event(format!("PAUSE06 CLONE detached object={c:#x}"));
    if class(base,c)!=Some(BUTTON){return Err("clone class differs".into());}
    let preinit=walk(base,c,128,8).ok_or("detached clone tree unreadable")?;
    if preinit.iter().any(|&(p,_)|stock_tree.identities.contains(&p)){
        return Err("detached clone shares a stock widget before init".into());
    }
    let allow_icons=if cfg!(windows){menu_contract(base,scene)}else{true};
    let mut icon_changed=allow_icons && prepare_native_icon(base,scene,&preinit,&stock_tree,false)?;
    let mut focus_changed=allow_icons && prepare_native_focus(base,scene,&preinit,&stock_tree,false)?;
    init(clone);
    let clone_tree=object_inventory(base,c)?;
    if icon_changed{log_native_icon("AFTER_INIT",&clone_tree.nodes);}
    let separated=validate_and_separate(base,&stock_tree,&clone_tree)?;
    let rebuilt=object_inventory(base,c)?;
    let mut stock_owned=stock_tree.identities.clone();
    stock_owned.extend(stock_tree.slots.iter().filter_map(|f|(f.value!=0).then_some(f.value)));
    if !stock_tree.identities.is_disjoint(&rebuilt.identities)
        || rebuilt.slots.iter().any(|f|f.value!=0&&stock_owned.contains(&f.value)){
        return Err("post-sanitation clone still has stock-owned aliases".into());
    }
    event(format!("PAUSE06 CLONE OWNERSHIP PASS nodes={} separated_fields={}",clone_tree.nodes.len(),separated));
    // Init can rebuild either sprite. Re-read the detached tree instead of
    // trusting a successful pre-init write after ownership separation.
    let normal_live=icon_from_tree(&rebuilt.nodes).is_some_and(|p|
        ptr(p,0x188)==Some(native_bank::BANK) && word(p,0x190)==Some(private_icons::NORMAL));
    let focus_live=sprite_by_asset(&rebuilt.nodes,native_bank::BANK,private_icons::FOCUS).is_some();
    if allow_icons && !normal_live {
        icon_changed=prepare_native_icon(base,scene,&rebuilt.nodes,&stock_tree,true)?;
    }
    // Recheck after the existing native initialization. A second write is
    // permitted only if the independent selected sprite is still unresolved.
    if allow_icons && !focus_live{
        focus_changed=prepare_native_focus(base,scene,&rebuilt.nodes,&stock_tree,true)?;
    }
    if focus_changed && sprite_by_asset(&rebuilt.nodes,native_bank::BANK,private_icons::FOCUS).is_none(){
        event("PAUSE06 R35 FOCUS SKIP initialization replaced selected property".into());
    }
    fallback_focus_sprite(&rebuilt.nodes);
    let normal_ok=icon_from_tree(&rebuilt.nodes).is_some_and(|p|ptr(p,0x188)==Some(native_bank::BANK)
        &&word(p,0x190)==Some(private_icons::NORMAL));
    let focus_ok=sprite_by_asset(&rebuilt.nodes,native_bank::BANK,private_icons::FOCUS).is_some();
    event(format!("PAUSE06 MAR3 A767 ICON normal={normal_ok} focus={focus_ok} bank_live={} scene={}",native_bank::live(base),scene.seq));
    sprite_inventory("DETACHED_FINAL",&rebuilt.nodes);
    let texts:Vec<usize>=clone_tree.nodes.iter().filter_map(|&(p,k)|(k==TEXT_WIDGET&&word(p,0x198)==Some(SETTINGS_LABEL)).then_some(p)).collect();
    if texts.len()!=1{return Err("clone label widget ambiguous".into());}
    let text=texts[0];
    if ptr(text,0x190)!=Some(0){return Err("clone has private literal text buffer; not overwritten".into());}
    event(format!("PAUSE06 MAR3 A772 ICON normal={normal_ok} focus={focus_ok} label=plain scene={}",scene.seq));
    if !replace_u32(text+0x198,SETTINGS_LABEL,ACH_LABEL){return Err("clone label write failed".into());}

    type Assign=unsafe extern "win64" fn(*mut c_void,*mut c_void,u32);
    type Insert=unsafe extern "win64" fn(*mut c_void,*mut c_void,i32)->u8;
    type Refresh=unsafe extern "win64" fn(*mut c_void)->u8;
    type SetFocus=unsafe extern "win64" fn(*mut c_void,u8)->u8;
    let assign:Assign=std::mem::transmute(base+MUTATION[2].0);
    let insert:Insert=std::mem::transmute(base+MUTATION[3].0);
    let refresh:Refresh=std::mem::transmute(base+MUTATION[4].0);
    let set_focus:SetFocus=std::mem::transmute(base+MUTATION[5].0);
    if class(base,scene.panel)!=Some(LIST)||word(scene.panel,0x134)!=Some(PANEL_ID){
        return Err("sidebar identity changed before insertion".into());
    }
    let after=kids(base,scene.panel).ok_or("sidebar no longer readable before insertion")?;
    let count=word(scene.panel,0x16C).ok_or("sidebar count missing")?;
    let unchanged=before==after&&count as usize==after.len();
    event(format!("PAUSE06 SIDEBAR CHECK before={} after={} raw_count={} visible_buttons={} unchanged={}",
        before.len(),after.len(),count,scene.buttons.len(),unchanged));
    if !unchanged||after.contains(&c)||scene.buttons.iter().any(|b|!row_is_live(base,scene,b)){
        return Err(format!("sidebar changed before insertion: before={} after={} raw_count={} clone_already_child={}",
            before.len(),after.len(),count,after.contains(&c)));
    }
    let slot=stock.index;
    event(format!("PAUSE06 R47 MENU settings_slot={} raw_children={} visible_buttons={}",slot,after.len(),scene.buttons.len()));
    if slot>after.len(){return Err("insertion slot exceeds actual child count".into());}
    // Pass the raw native child count to the game's unique-ID helper, and put
    // the new button immediately before the stock Settings child.
    assign(scene.panel as *mut c_void,clone,count);
    let new_id=word(c,0x134).ok_or("clone id unreadable")?;
    if new_id==0||scene.buttons.iter().any(|b|word(b.node,0x134)==Some(new_id)){
        return Err("generated clone id is not unique".into());
    }
    if insert(scene.panel as *mut c_void,clone,slot as i32)==0{return Err("native child insertion returned failure".into());}
    let _ = claim_row(c);
    let actual=word(scene.panel,0x16C);
    let mut expected=before.clone();
    expected.insert(slot,c);
    let post=kids(base,scene.panel);
    let exact=post.as_ref()==Some(&expected)&&actual==Some(count+1);
    event(format!("PAUSE06 SIDEBAR POST raw_count={:?} expected={} slot={} topology_match={}",
        actual,count+1,slot,exact));
    if !exact{return Err("insert returned success but exact child topology differs; no additional mutation".into());}
    let _=refresh(text as *mut c_void);
    for &(p,k) in &clone_tree.nodes{
        for f in own_focus(base,p,k){
            if sample_flag(base,&f).map_or(false,|v|v[0]!=0){let _=set_focus(f.behaviour as *mut c_void,0);}
        }
    }
    if icon_changed{log_native_icon("AFTER_INSERT",&clone_tree.nodes);}
    event(format!("PAUSE06 ENTRY INSERTED label=Achievements slot={} old_count={} new_count={} id={:#010x}",slot,count,count+1,new_id));
    Ok(())
}
const OBSERVED_PREFIX:[u32;10]=[0x770F1A11,0x2CAE0838,0x0EFA3D24,0x8C61D597,0xBB74F894,0xDE87BB8C,0x63166C4B,0xB0E30C26,0x06323067,PANEL_ID];
fn exact_selected_id(base:usize,scene:&Scene)->Option<u32>{
    if ptr(scene.group,0)!=Some(base+GROUP){return None;}
    let address=ptr(scene.group,0x78)?;
    if ptr(scene.group,0x80)!=Some(11){return None;}
    for (i,v) in OBSERVED_PREFIX.iter().enumerate(){if word(address,i*4)!=Some(*v){return None;}}
    let selected=word(address,40)?;
    if ptr(scene.group,0x78)!=Some(address)||ptr(scene.group,0x80)!=Some(11){return None;}
    Some(selected)
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct RouteIdentity{scene:usize,panel:usize,group:usize,row:usize,id:u32}
#[derive(Clone,Copy,Debug)]
struct RouteStamp{who:RouteIdentity,at:usize}
#[derive(Default)]
struct RouteState{focus:Option<RouteStamp>,focus_since:usize}
static ROUTE_STATE:Mutex<RouteState>=Mutex::new(RouteState{focus:None,focus_since:0});
static CONFIRM_KIND:AtomicUsize=AtomicUsize::new(0);

fn clear_route_state(){
    if let Ok(mut state)=ROUTE_STATE.try_lock(){*state=RouteState::default();}
}
fn group_still_owned(base:usize,scene:&Scene)->bool{
    if ptr(scene.panel,0)!=Some(base+LIST)||word(scene.panel,0x134)!=Some(PANEL_ID)||
        ptr(scene.group,0)!=Some(base+GROUP){return false;}
    let Some(set)=ptr(scene.panel,0x78)else{return false;};
    let Some(array)=ptr(set,0)else{return false;};
    let Some(n)=half(set,8)else{return false;};
    if n==0||n>64{return false;}
    let mut unique=0;
    for i in 0..n as usize{
        let Some(p)=ptr(array,i*8)else{return false;};
        if p==scene.group{unique+=1;}
    }
    unique==1&&ptr(scene.panel,0x78)==Some(set)&&ptr(set,0)==Some(array)
}
fn selected_clone(base:usize,scene:&Scene)->Option<RouteIdentity>{
    if scene.buttons.len()<2||scene.buttons.len()>64||!group_still_owned(base,scene){return None;}
    let mut targets=scene.buttons.iter().filter(|b|b.label==ACH_LABEL);
    let entry=targets.next()?;
    if targets.next().is_some(){return None;}
    let mut settings=scene.buttons.iter().filter(|b|b.label==SETTINGS_LABEL);
    let stock=settings.next()?;
    if settings.next().is_some()||!row_is_live(base,scene,entry)||!row_is_live(base,scene,stock){return None;}
    if entry.index.checked_add(1)!=Some(stock.index){return None;}
    let id=word(entry.node,0x134)?;
    if id==0||exact_selected_id(base,scene)!=Some(id){return None;}
    for row in &scene.buttons{
        if !row_is_live(base,scene,row){return None;}
        if row.node!=entry.node&&word(row.node,0x134)?==id{return None;}
    }
    if exact_selected_id(base,scene)!=Some(id)||!group_still_owned(base,scene){return None;}
    Some(RouteIdentity{scene:scene.seq,panel:scene.panel,group:scene.group,row:entry.index,id})
}
fn route_focus_state(base:usize,scene:&Scene)->route_policy::FocusState{
    use route_policy::FocusState;
    let mut selected=None;
    for row in &scene.buttons{
        if !row_is_live(base,scene,row)||row.focus.is_empty(){return FocusState::Uncertain;}
        let mut active=false;
        for f in &row.focus{
            let Some([a,_])=sample_flag(base,f)else{return FocusState::Uncertain;};
            active|=a!=0;
        }
        if active{
            if selected.is_some(){return FocusState::Uncertain;}
            selected=Some(row.index);
        }
    }
    selected.map_or(FocusState::Clear,FocusState::Row)
}
// This is a read-only poll. The earlier ACTIVE flag tracks a short native
// lifecycle, not whether the pause widgets are still resident.
// The landing callback is transient. Use the verified resident sidebar and
// its current focus path, not ACTIVE/READY. Expire the publication in C++.
// Sidebar residency is independent of the transient selected-row path.
pub(super) fn trophy_sidebar_present()->bool {
    let Some(scene)=current_scene() else{return false;};
    let base=BASE.load(O);
    if !group_still_owned(base,&scene){return false;}
    let mut entries=scene.buttons.iter().filter(|b|b.label==ACH_LABEL);
    let Some(entry)=entries.next() else{return false;};
    let mut settings=scene.buttons.iter().filter(|b|b.label==SETTINGS_LABEL);
    let Some(stock)=settings.next() else{return false;};
    entries.next().is_none() && settings.next().is_none()
        && entry.index.checked_add(1)==Some(stock.index)
        && row_is_live(base,&scene,entry) && row_is_live(base,&scene,stock)
        && group_still_owned(base,&scene)
}
pub(super) fn native_scene_state()->Option<i32>{
    trophy_selection(current_scene()?)
}

// None means no verified selection. One lock collision may skip a tick.
// Selection may be cleared by Alt+Tab while the native sidebar remains alive.
// This witness is read-only and never authorizes routing or input.
pub(super) fn pat4_sidebar_live(seq:usize)->Result<bool,()> {
    if seq==0{return Ok(false);}
    let scene=match SCENE.try_lock(){
        Ok(g)=>g.as_ref().cloned(),
        Err(std::sync::TryLockError::WouldBlock)=>return Err(()),
        Err(_)=>return Ok(false),
    };
    let Some(scene)=scene else{return Ok(false)};
    let base=BASE.load(O);
    Ok(scene.seq==seq && pat13_landing_live(&scene) && group_still_owned(base,&scene)
        && scene.buttons.iter().any(|b|b.label==ACH_LABEL && row_is_live(base,&scene,b))
        && scene.buttons.iter().any(|b|b.label==SETTINGS_LABEL && row_is_live(base,&scene,b)))
}

pub(super) fn pat2_selection()->Result<Option<(usize,bool,usize)>,()> {
    let scene=match SCENE.try_lock(){
        Ok(g)=>g.as_ref().cloned(),
        Err(std::sync::TryLockError::WouldBlock)=>return Err(()),
        Err(_)=>return Ok(None),
    };
    let Some(scene)=scene else{return Ok(None)};
    let seq=scene.seq;
    // Visual-only fallback when the selection path is temporarily cleared.
    // The live page and both adjacent rows remain mandatory; pixel sampling
    // determines the actual highlight, never this fallback.
    if let Some(state)=trophy_selection(scene.clone()){return Ok(Some((seq,state==2,scene.buttons.len())));}
    let base=BASE.load(O);
    if !pat13_landing_live(&scene)||!group_still_owned(base,&scene){return Ok(None);}
    let mut entries=scene.buttons.iter().filter(|b|b.label==ACH_LABEL);
    let mut settings=scene.buttons.iter().filter(|b|b.label==SETTINGS_LABEL);
    let (Some(entry),Some(stock))=(entries.next(),settings.next())else{return Ok(None);};
    if entries.next().is_some()||settings.next().is_some()||entry.index.checked_add(1)!=Some(stock.index)||!row_is_live(base,&scene,entry)||!row_is_live(base,&scene,stock){return Ok(None);}
    Ok(Some((seq,false,scene.buttons.len())))
}

fn pat13_page_enter(page:u32) {
    let previous=PAT13_PAGE.swap(page,O);
    if previous!=page {event(format!("PAT13 PAGE previous={previous:08x} current={page:08x} landing={}",page==LANDING));}
}
fn pat13_landing_live(scene:&Scene)->bool {
    PAT13_PAGE.load(O)==LANDING && word(scene.host,0x188)==Some(LANDING)
}

fn trophy_selection(scene:Scene)->Option<i32>{
    if !pat13_landing_live(&scene){return None;}
    let base=BASE.load(O);
    if !group_still_owned(base,&scene){return None;}
    let mut entries=scene.buttons.iter().filter(|b|b.label==ACH_LABEL);
    let entry=entries.next()?;
    if entries.next().is_some() || !row_is_live(base,&scene,entry){return None;}
    let mut settings=scene.buttons.iter().filter(|b|b.label==SETTINGS_LABEL);
    let stock=settings.next()?;
    if settings.next().is_some() || entry.index.checked_add(1)!=Some(stock.index) || !row_is_live(base,&scene,stock){return None;}
    let selected=exact_selected_id(base,&scene)?;
    let mut rows=scene.buttons.iter().filter(|b|word(b.node,0x134)==Some(selected));
    let row=rows.next()?;
    if rows.next().is_some() || !row_is_live(base,&scene,row){return None;}
    if !group_still_owned(base,&scene) || exact_selected_id(base,&scene)!=Some(selected){return None;}
    Some(if row.node==entry.node{2}else{1})
}

pub(super) fn poll_route_focus(){
    let Some(scene)=current_scene()else{return;};
    let base=BASE.load(O);
    let selected=selected_clone(base,&scene);
    let focus=selected.map(|_|route_focus_state(base,&scene));
    let now=clock_ms();
    let Ok(mut state)=ROUTE_STATE.try_lock()else{return;};
    match (selected,focus){
        (Some(who),Some(route_policy::FocusState::Row(row))) if row==who.row=>{
            let new=state.focus.map_or(true,|old|old.who!=who||!route_policy::fresh(now,old.at,route_policy::FOCUS_MS));
            state.focus=Some(RouteStamp{who,at:now});
            if new{
                state.focus_since=now;
                event(format!("PAUSE06 R35 FOCUS WITNESS scene={} row={} id={:08x}",who.scene,who.row,who.id));
            }
        },
        // No confirmation is accepted after focus is cleared or becomes uncertain.
        (Some(_),Some(route_policy::FocusState::Clear))=>{*state=RouteState::default();},
        _=>{*state=RouteState::default();}
    }
}
// Suppress duplicate input reports from different verified host paths
// during the short handoff to the overlay. Only the original accepted
// press can enqueue the request.
pub(super) fn confirm_repeat(kind:usize)->bool{
    kind!=0 && CONFIRM_KIND.load(O)==kind &&
        route_policy::fresh(clock_ms(),LAST_REQUEST_MS.load(O),route_policy::BURST_MS)
}
pub(super) fn confirm_native_input(kind:usize,source:&str,foreground:bool)->bool{
    if !ENABLED.load(O)||kind==0{return false;}
    if confirm_repeat(kind){return true;}
    let base=BASE.load(O);
    let Some(scene)=current_scene()else{return false;};
    let Some(who)=selected_clone(base,&scene)else{return false;};
    // The exact landing page and exclusive *current* focus are required.
    // Do not use an old cleared-focus observation to route a physical press.
    if word(scene.host,0x188)!=Some(LANDING){
        event(format!("PAUSE06 R35 INPUT CHECK source={source} landing=false; forward"));
        return false;
    }
    let focus=route_focus_state(base,&scene);
    if exact_selected_id(base,&scene)!=Some(who.id)||!group_still_owned(base,&scene){return false;}
    let now=clock_ms();
    let Ok(mut state)=ROUTE_STATE.try_lock()else{return false;};
    let recent=state.focus.is_some_and(|s|s.who==who&&route_policy::fresh(now,s.at,route_policy::FOCUS_MS));
    let lease=route_policy::fresh(now,state.focus_since,route_policy::FOCUS_LEASE_MS);
    let valid=route_policy::allow(who.row,true,focus,recent,lease,foreground);
    event(format!("PAUSE06 R35 INPUT CHECK source={source} scene={} row={} id={:08x} focus={focus:?} witness={recent} lease={lease} foreground={foreground} accept={valid}",who.scene,who.row,who.id));
    if !valid{return false;}
    // Background input may be delivered to the game. Prevent the selected
    // clone from entering Settings, but do not steal foreground or queue a
    // delayed overlay. A fresh press is required on returning to the game.
    if !foreground{
        state.focus_since=now;
        event(format!("PAUSE06 R35 INPUT BACKGROUND BLOCKED source={source}; no hub queued"));
        return true;
    }
    // Serialize the request under the route-state mutex. A duplicate
    // arriving in another host hook never opens the Hub twice.
    if confirm_repeat(kind){return true;}
    if HUB_REQUEST.load(O){return false;}
    CONFIRM_KIND.store(kind,O);
    LAST_REQUEST_MS.store(now,O);
    HUB_REQUEST.store(true,O);
    event(format!("PAUSE06 R35 ROUTE HUB source={source} scene={} row={} id={:08x}; physical confirm captured",who.scene,who.row,who.id));
    true
}
pub(super) fn discard_hub_request(){
    if HUB_REQUEST.swap(false,O){
        event("PAUSE06 R35 INPUT REQUEST CANCELLED: game lost focus".into());
    }
}
pub(super) fn take_hub_request()->bool{
    if !HUB_REQUEST.swap(false,O){return false;}
    if clock_ms().saturating_sub(LAST_REQUEST_MS.load(O))>1500{
        event("PAUSE06 R35 HUB REQUEST expired; stale open discarded".into());
        return false;
    }
    true
}

// Vodka PAUSE06 live audit: this deleting wrapper calls a tail thunk, whose
// entire leaf body only stores six image vtable addresses into its own object.
// The outer wrapper deallocates its own 0x48-byte object; no owned child
// allocations are released by the leaf. Accept an identical audited chain,
// not arbitrary unknown classes or an unverified adjacent vtable.
const RESET_DTOR:usize=0x2334030;
const RESET_DIRECT_DTOR:usize=0x233E060;
const RESET_THUNK:usize=0x232D3E0;
const RESET_LEAF:usize=0x1B6D2C0;
const RESET_DTOR_SIGNATURE:[u8;43]=[
    0x56,0x57,0x48,0x83,0xEC,0x28,0x89,0xD7,0x48,0x89,0xCE,0xE8,0xA0,0x93,0xFF,0xFF,
    0x85,0xFF,0x74,0x0D,0xBA,0x48,0x00,0x00,0x00,0x48,0x89,0xF1,0xE8,0xDF,0x80,0xA6,
    0x02,0x48,0x89,0xF0,0x48,0x83,0xC4,0x28,0x5F,0x5E,0xC3
];
// The R2 live inventory confirmed that 0x61B6690 uses the same leaf
// directly, then conditionally frees only its own 0x90-byte allocation.
const RESET_DIRECT_SIGNATURE:[u8;43]=[
    0x56,0x57,0x48,0x83,0xEC,0x28,0x89,0xD7,0x48,0x89,0xCE,0xE8,0x50,0xF2,0x82,0xFF,
    0x85,0xFF,0x74,0x0D,0xBA,0x90,0x00,0x00,0x00,0x48,0x89,0xF1,0xE8,0xAF,0xE0,0xA5,
    0x02,0x48,0x89,0xF0,0x48,0x83,0xC4,0x28,0x5F,0x5E,0xC3
];
const RESET_THUNK_SIGNATURE:[u8;5]=[0xE9,0xDB,0xFE,0x83,0xFF];
const RESET_LEAF_SIGNATURE:[u8;66]=[
    0x48,0x8D,0x05,0xD9,0xC9,0x63,0x04,0x48,0x8D,0x15,0x6A,0xCA,0x63,0x04,0x4C,0x8D,
    0x05,0x73,0xCA,0x63,0x04,0x48,0x89,0x01,0x48,0x89,0x51,0x08,0x48,0x8D,0x15,0x75,
    0xCA,0x63,0x04,0x4C,0x89,0x41,0x10,0x4C,0x8D,0x05,0x7A,0xCA,0x63,0x04,0x48,0x89,
    0x51,0x18,0x48,0x8D,0x15,0x7F,0xCA,0x63,0x04,0x4C,0x89,0x41,0x20,0x48,0x89,0x51,
    0x28,0xC3
];
unsafe fn verified_reset_only_behaviour(base:usize,kind:usize)->bool{
    if kind>=SIZE||!executable(base+RESET_LEAF)
        ||read::<66>(base+RESET_LEAF)!=Some(RESET_LEAF_SIGNATURE){return false;}
    let Some(dtor)=ptr(base+kind,0) else{return false;};
    if dtor==base+RESET_DTOR{
        executable(dtor)&&executable(base+RESET_THUNK)
            &&read::<43>(dtor)==Some(RESET_DTOR_SIGNATURE)
            &&read::<5>(base+RESET_THUNK)==Some(RESET_THUNK_SIGNATURE)
    }else if dtor==base+RESET_DIRECT_DTOR{
        executable(dtor)&&read::<43>(dtor)==Some(RESET_DIRECT_SIGNATURE)
    }else{false}
}
fn hex_bytes(bytes:&[u8])->String{
    bytes.iter().map(|b|format!("{b:02X}")).collect::<Vec<_>>().join("-")
}
fn relative_target(address:usize,bytes:&[u8],offset:usize)->Option<usize>{
    let rel=i32::from_le_bytes(bytes.get(offset+1..offset+5)?.try_into().ok()?);
    let end=address.checked_add(offset+5)?;
    if rel>=0{end.checked_add(rel as usize)}else{end.checked_sub(rel.unsigned_abs() as usize)}
}
unsafe fn report_dtor(base:usize,kind:usize,category:&str){
    let Some(mut address)=ptr(base+kind,0) else{return;};
    if !image_addr(base,address)||!executable(address){return;}
    for step in 0..4{
        let Some(bytes)=read::<96>(address) else{return;};
        event(format!("PAUSE06 CLASS AUDIT {} vt={kind:#x} step={} fn_rva={:#x} bytes={}",category,step,address-base,hex_bytes(&bytes)));
        let next=if bytes[0]==0xE9{
            relative_target(address,&bytes,0)
        }else if step==0 && bytes.starts_with(&[0x56,0x57,0x48,0x83,0xEC,0x28,0x89,0xD7,0x48,0x89,0xCE,0xE8]){
            relative_target(address,&bytes,11)
        }else{None};
        let Some(n)=next else{break;};
        if n==address||!image_addr(base,n)||!executable(n){break;}
        address=n;
    }
}
unsafe fn report_stock_classes(base:usize,root:usize){
    use std::collections::BTreeSet;
    let Some(nodes)=walk(base,root,128,8) else{return;};
    let mut widgets=BTreeSet::new();
    let mut behaviours=BTreeSet::new();
    for &(p,k) in &nodes{
        widgets.insert(k);
        let Some(set)=ptr(p,0x78) else{continue;};
        if set==0{continue;}
        let (Some(arr),Some(count))=(ptr(set,0),half(set,8)) else{continue;};
        if arr==0||count>64{continue;}
        for i in 0..usize::from(count){
            if let Some(kind)=ptr(arr,i*8).and_then(|b|class(base,b)){behaviours.insert(kind);}
        }
    }
    event(format!("PAUSE06 CLASS INVENTORY widgets={:x?} behaviours={:x?}",widgets,behaviours));
    for &k in &widgets{
        if !matches!(k,BUTTON|TEXT_WIDGET|0x619DBA0|0x63100A0|0x61A0F90|0x61A7660){
            report_dtor(base,k,"widget");
        }
    }
    for &k in &behaviours{
        if verified_reset_only_behaviour(base,k){
            let dtor=ptr(base+k,0).unwrap_or(base).saturating_sub(base);
            event(format!("PAUSE06 CLASS VERIFIED reset-only vt={k:#x} dtor={dtor:#x} leaf={RESET_LEAF:#x}"));
        }else if !matches!(k,FOCUSABLE|0x61BED90|0x61BD1E0|0x61B0380|0x61A9EF0|0x61B3B00){
            report_dtor(base,k,"behaviour");
        }
    }
}

// PAT1: observational only. No new hooks, native calls or memory writes.
fn pat_poll(last: &mut String) {
    let scene = match SCENE.try_lock() {
        Ok(g) => g.as_ref().cloned(),
        Err(_) => return, // contention is not a disappearance
    };
    let state = if let Some(scene) = scene {
        let base = BASE.load(O);
        if !group_still_owned(base, &scene) {
            format!("scene={} tree_unverified", scene.seq)
        } else {
            let live = scene.buttons.iter().filter(|r| row_is_live(base,&scene,r)).count();
            let selected = exact_selected_id(base,&scene);
            let mut matches = scene.buttons.iter().filter(|r| row_is_live(base,&scene,r) && selected.is_some() && word(r.node,0x134)==selected);
            let row = matches.next().map(|r| (r.index,r.label));
            let row = if matches.next().is_some() {None} else {row};
            let stable = exact_selected_id(base,&scene)==selected && group_still_owned(base,&scene);
            if !stable {return;}
            format!("scene={} live_rows={}/{} selected_id={selected:?} row_index_label={row:?} {}",scene.seq,live,scene.buttons.len(),snapshot(base,&scene))
        }
    } else { "no_published_tree".to_string() };
    if *last != state {
        log(&format!("PAT1 t_ms={} native_sample {}",clock_ms(),state));
        *last=state;
    }
}

pub(super) fn pat_visual(message: &str) { event(format!("PAT1 t_ms={} visual {}",clock_ms(),message)); }

#[cfg(all(test,windows))]
mod vtable_tests{
    use super::*;
    use crate::win::{wide,GetModuleHandleW,GetProcAddress};
    #[link(name="kernel32")]
    extern "system" { fn VirtualAlloc(at:*mut c_void,size:usize,kind:u32,protect:u32)->*mut c_void; }
    unsafe fn put(at:usize,value:usize){(at as *mut usize).write_unaligned(value);}

    #[test]fn a_menu_class_hooked_by_another_mod_is_accepted(){unsafe{
        // A stand-in image: writable data, with one page of code.
        let base=VirtualAlloc(std::ptr::null_mut(),SIZE,0x3000,0x04) as usize;
        assert_ne!(base,0);
        let code=base+0x1000;
        for at in LOOKUPS.iter().map(|(rva,_)|base+*rva).chain([code]){
            assert!(!VirtualAlloc(at as *mut c_void,16,0x1000,0x40).is_null());
        }
        for (rva,bytes) in LOOKUPS{std::ptr::copy_nonoverlapping(bytes.as_ptr(),(base+rva) as *mut u8,16);}
        for (_,class) in CLASSES{for i in 0..4{put(base+class+i*8,code);}}
        assert!(helpers_ok(base));

        let object=base+0x5000;
        put(object,base+LIST);
        assert_eq!(class(base,object),Some(LIST));

        // Another module's function in the table, as after a virtual function hook.
        let k=GetModuleHandleW(wide("kernel32.dll").as_ptr());
        let other=GetProcAddress(k,b"GetCurrentProcessId\0".as_ptr()) as usize;
        assert!(!image_addr(base,other));
        for i in 0..4{
            put(base+LIST+i*8,other);
            assert!(helpers_ok(base),"index {i}");
            assert_eq!(class(base,object),Some(LIST));
            put(base+LIST+i*8,code);
        }

        // Anything that isn't code still blocks the entry.
        for bad in [0,object]{
            put(base+GROUP+8,bad);
            assert_eq!(vtable_fault(base,GROUP),Some((1,Some(bad))));
            assert!(!helpers_ok(base));
            put(base+GROUP+8,code);
        }
        // The class itself must still be the game's.
        put(object,other);
        assert_eq!(class(base,object),None);
    }}
}
