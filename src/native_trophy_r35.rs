// Native texture allocation pilot for the R28D-audited Vodka image.
// Only two newly allocated textures. No dictionary, stock texture or render hook writes.
use super::*;

const FACTORY: usize = 0x5204E60;
const FACTORY_BODY: usize = 0x34BEB0;
const CREATE_RESOURCE: usize = 0x193DE10;
const VIEW_WRITE: usize = 0x501F530;
const STOCK_VT: usize = 0x61ECDB0;
const VIEW_VT: usize = 0x61ECDA0;
const STOCK_ICONS: [u32; 12] = [
    0x22160851,0x49F450F8,0x4FAF39EF,0x54853F96,0x803C5B31,0x93D02962,
    0xB832F9A3,0xBC3F3895,0xC07F5D37,0xEEEF2841,0xFB7201DB,0xFC40FF6E,
];
// Keep source buffers pinned/aligned and native allocations alive for this process.
// The native factory owns the returned texture; its destruction ABI is not used.
#[repr(C, align(64))]
struct Pixels([u8; 16384]);
static NORMAL: Pixels = Pixels(*include_bytes!("trophy_normal.rgba"));
static FOCUS: Pixels = Pixels(*include_bytes!("trophy_focus.rgba"));
#[repr(C, align(16))]
struct Desc([u8; 16]);
#[repr(C, align(16))]
struct Placement([u64; 6]);
#[repr(C, align(16))]
struct Clear([u8; 16]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NativeTexture {
    object: usize,
    view: usize,
    guest: usize,
    resource: usize,
}

#[derive(PartialEq, Eq)]
struct Stock {
    root: usize,
    key_ptr: usize,
    val_ptr: usize,
    objects: Vec<usize>,
    guests: Vec<usize>,
    view_base: usize,
}
static ATTEMPTED: AtomicBool = AtomicBool::new(false);
static LAST_SKIP: Mutex<Option<&'static str>> = Mutex::new(None);
static OWN: OnceLock<[(u32, NativeTexture); 2]> = OnceLock::new();

// R48G phase 1: observational capability state, never authorizes native calls.
static MAR_STATE: Mutex<Option<(&'static str, &'static str)>> = Mutex::new(None);
static MAR_FIRST_PROBE: OnceLock<std::time::Instant> = OnceLock::new();
fn mar_report(state: &'static str, reason: &'static str) {
    let start = MAR_FIRST_PROBE.get_or_init(std::time::Instant::now);
    if let Ok(mut last) = MAR_STATE.try_lock() {
        if *last != Some((state, reason)) {
            *last = Some((state, reason));
            log(&format!("PAUSE06 MAR R48G capability=native_trophy state={state} reason={reason} probe_elapsed_ms={}", start.elapsed().as_millis()));
        }
    }
}

fn skip(reason: &'static str) {
    if let Ok(mut last) = LAST_SKIP.try_lock() {
        if *last != Some(reason) {
            log(&format!("PAUSE06 R35 NATIVE SKIP {reason}"));
            *last = Some(reason);
        }
    }
}
fn fail(reason: &str) {
    mar_report("blocked", "native allocation or validation failed; restart required");
    log(&format!("PAUSE06 R35 NATIVE FAILED {reason}; no binding attempted; restart before retry"));
}

fn guest_view_valid(view_base: usize, p: usize) -> bool {
    p >= view_base && view_base >= 0x10000 && (p-view_base)%32 == 0 &&
        read::<32>(p).is_some_and(|r| {
            #[cfg(windows)]
            { &r[..4] == b"vVIE" }
            // Linux / PengVIn: `b"vVIE"` is a Windows translator-specific magic tag;
            // PengVIn's guest view pool stores a non-zero descriptor record at offset 0.
            #[cfg(not(windows))]
            { r != [0u8; 32] }
        })
}
fn stock_snapshot(base: usize) -> Option<Stock> {
    // Exact R28D pool, dictionary counts, ordered keys, object and view classes.
    let manager = base+0xAB42E88;
    if word(manager,0x40)? != 8 || word(manager,0x44)? != 9000 { return None; }
    let slots = ptr(manager,0x38)?;
    let bitmap = ptr(manager,0x60)?;
    if read::<1>(bitmap.checked_add(86/8)?)?[0] & (1u8 << (86%8)) == 0 { return None; }
    let root = ptr(slots,86*8)?;
    for off in [0x28,0x2a,0x38,0x3a] {
        if half(root,off)? != 46 { return None; }
    }
    let key_ptr = ptr(root,0x20)?;
    let val_ptr = ptr(root,0x30)?;
    let view_base = ptr(base,0xA943AA8)?;
    let mut objects=Vec::with_capacity(46);
    let mut guests=Vec::with_capacity(46);
    for (i,key) in private_icons::KEYS.iter().enumerate() {
        if word(key_ptr,i*4)? != *key { return None; }
        let object=ptr(val_ptr,i*8)?;
        if objects.contains(&object) || ptr(object,0)? != base+STOCK_VT ||
           ptr(object,0x50)? != base+VIEW_VT { return None; }
        let guest=ptr(object,0x68)?;
        if STOCK_ICONS.contains(key) &&
            (half(object,0x38)? != 64 || half(object,0x3a)? != 64 ||
             read::<1>(object+0x3f)? != [0x4d] || !guest_view_valid(view_base,guest)) {
            return None;
        }
        objects.push(object);
        guests.push(guest);
    }
    if ptr(slots,86*8)? != root || ptr(root,0x20)? != key_ptr ||
       ptr(root,0x30)? != val_ptr { return None; }
    Some(Stock{root,key_ptr,val_ptr,objects,guests,view_base})
}

include!("mar/diagnostics.rs");
include!("mar/validation.rs");
include!("mar/graphics.rs");
include!("mar/capabilities.rs");

// R28D caller 0x2258D49 and 0x1B78B6F: 10 arguments.
// Placement is a native 37-byte initial-data record, zero-padded to 48.
// Passing existing=0 causes a new native allocation, not a stock modification.
type CreateTexture=unsafe extern "win64" fn(
    u64, *const Desc, u32, u32, *const Placement, u32, u8, *const Clear, usize, usize
)->usize;

unsafe fn create(base: usize, pixels: &'static Pixels, name: &str, stock: &Stock)
    -> Result<NativeTexture, &'static str> {
    // 2D 64x64, one array layer, RGBA8_UNORM (0x1c), linear layout, one mip.
    let desc=Desc([64,0,64,0,1,0,1,0x1c,0,0,1,0,0,0,0,0]);
    let placement=Placement([pixels.0.as_ptr() as u64,16384,0,0,0,0]);
    let clear=Clear([0;16]);
    let create:CreateTexture=std::mem::transmute(base+FACTORY);
    log(&format!("PAUSE06 R35 NATIVE CREATE {name} 64x64 RGBA8 initial_bytes=16384"));
    let object=create(0,&desc,0,2,&placement,8,0,&clear,0,0);
    if object==0 { return Err("factory returned null"); }
    log(&format!("PAUSE06 R35 NATIVE RETURN {name} object={object:#x}"));
    // No function is called on the result until it has been validated.
    if stock.objects.contains(&object) || ptr(object,0)!=Some(base+STOCK_VT) ||
        half(object,0x38)!=Some(64) || half(object,0x3a)!=Some(64) ||
        read::<1>(object+0x3f)!=Some([0x1c]) || read::<1>(object+0x42)!=Some([1]) {
        return Err("new texture class/description mismatch");
    }
    let view=ptr(object,0x28).ok_or("view pointer")?;
    if ptr(view,0)!=Some(base+VIEW_VT) || ptr(view,8)!=Some(object) {
        return Err("new texture/view relationship");
    }
    let guest=ptr(view,0x18).ok_or("guest view pointer")?;
    if !guest_view_valid(stock.view_base,guest) || stock.guests.contains(&guest) {
        return Err("new guest descriptor not independent");
    }
    // The native resource address can be absent for certain guest backing
    // paths. Record it for diagnostics, rather than requiring host COM layout.
    let resource=ptr(object,0x20).unwrap_or(0);
    let index=(guest-stock.view_base)/32;
    log(&format!("PAUSE06 R35 NATIVE VIEW {name} object={object:#x} view={view:#x} guest={guest:#x} index={index} resource={resource:#x} tag=vVIE"));
    Ok(NativeTexture{object,view,guest,resource})
}

pub(super) unsafe fn ensure(base: usize, ui_thread: u32) {
    if ATTEMPTED.load(O) { return; }
    if super::current_thread_id() != ui_thread { mar_report("pending", "UI callback thread"); skip("UI callback thread"); return; }
    if super::index_r28b(base).is_none() { mar_report("pending", "private index"); skip("private index"); return; }
    if !images().iter().any(|m|m.name=="clancy.exe") { bridge_audit(base); }
    match guards(base) {
        Ok(()) => log("PAUSE06 MAR R48D graphics=verified; native factory eligible"),
        Err(reason) => { mar_report(if matches!(reason, "MAR guest device" | "MAR guest vtable" | "MAR guest slot" | "MAR graphics owner missing") { "pending" } else { "blocked" }, reason); log(&format!("PAUSE06 MAR R48D graphics=blocked reason={reason}")); skip(reason); return; }
    }
    let Some(stock)=stock_snapshot(base) else { mar_report("pending", "stock dictionary or descriptors"); skip("stock dictionary or descriptors"); return; };
    if ATTEMPTED.swap(true,O) { return; }
    mar_report("pending", "verified factory; allocation in progress");
    log("PAUSE06 R35 NATIVE BEGIN factory signature pass; stock 46/46; guest stock 12/12");
    let normal=match create(base,&NORMAL,"normal",&stock) {
        Ok(value)=>value, Err(reason)=>{fail(reason);return;}
    };
    if stock_snapshot(base).as_ref()!=Some(&stock) { fail("stock changed after normal");return; }
    let focus=match create(base,&FOCUS,"focus",&stock) {
        Ok(value)=>value, Err(reason)=>{fail(reason);return;}
    };
    if normal.object==focus.object || normal.view==focus.view || normal.guest==focus.guest ||
        (normal.resource!=0 && normal.resource==focus.resource) {
        fail("normal/focus alias");return;
    }
    if stock_snapshot(base).as_ref()!=Some(&stock) { fail("stock changed after focus");return; }
    if OWN.set([(private_icons::NORMAL,normal),(private_icons::FOCUS,focus)]).is_err() {
        fail("private native index already set");return;
    }
    mar_report("available", "two validated native textures; bank registration separate");
    log("PAUSE06 R35 NATIVE READY textures=2 guest_views=2 stock=46/46 unchanged; private native keys=2; native bank registration pending");
}


// Provide only validated handles to the isolated binding module.
pub(super) fn native_objects(base:usize)->Option<[usize;2]>{
    let entries=OWN.get()?;
    let view_base=ptr(base,0xA943AA8)?;
    for (_,v) in entries{
        if ptr(v.object,0)!=Some(base+STOCK_VT)||ptr(v.object,0x28)!=Some(v.view)||
            ptr(v.view,0x18)!=Some(v.guest)||!guest_view_valid(view_base,v.guest){return None;}
    }
    Some([entries[0].1.object,entries[1].1.object])
}
pub(super) fn stock_valid(base:usize,root:usize)->bool{
    stock_snapshot(base).is_some_and(|s|s.root==root)
}

// R45N: read-only descriptor audit. No GPU calls or cache writes.
pub(super) fn audit(base:usize, scene:usize, focused:Option<bool>){
    let Some(entries)=OWN.get() else{return;};
    let pool=ptr(base,0xA943AA8);
    for (key,v) in entries {
        let guest=ptr(v.view,0x18);
        let bytes=guest.and_then(|g|read::<32>(g));
        let valid=pool.zip(guest).is_some_and(|(b,g)|guest_view_valid(b,g));
        let index=pool.zip(guest).and_then(|(b,g)|g.checked_sub(b)).map(|d|d/32);
        let linked=ptr(v.object,0x28)==Some(v.view)&&ptr(v.view,8)==Some(v.object);
        log(&format!("PAUSE06 R45N DESCRIPTOR scene={scene} focused={focused:?} key={key:08x} linked={linked} valid={valid} original_guest={:#x} guest={guest:?} index={index:?} resource={:?} refs={:?} bytes={bytes:02x?}",v.guest,ptr(v.object,0x20),half(v.object,0x46)));
    }
    if let Some(stock)=stock_snapshot(base){
        for (i,key) in private_icons::KEYS.iter().enumerate(){
            if ![0x54853f96,0xfb7201db,0xeeef2841,0xb832f9a3].contains(key){continue;}
            let g=stock.guests[i];
            log(&format!("PAUSE06 R45N STOCK scene={scene} key={key:08x} guest={g:#x} bytes={:02x?}",read::<32>(g)));
        }
    }
}
