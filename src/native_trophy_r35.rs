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

fn skip(reason: &'static str) {
    if let Ok(mut last) = LAST_SKIP.try_lock() {
        if *last != Some(reason) {
            log(&format!("PAUSE06 R35 NATIVE SKIP {reason}"));
            *last = Some(reason);
        }
    }
}
fn fail(reason: &str) {
    log(&format!("PAUSE06 R35 NATIVE FAILED {reason}; no binding attempted; restart before retry"));
}

fn guest_view_valid(view_base: usize, p: usize) -> bool {
    p >= view_base && view_base >= 0x10000 && (p-view_base)%32 == 0 &&
        read::<32>(p).is_some_and(|r| &r[..4] == b"vVIE")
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

unsafe fn guards(base: usize) -> Result<(), &'static str> {
    // Exact prefixes of functions from the supplied R28D trace.
    if !executable(base+FACTORY) ||
        read::<5>(base+FACTORY) != Some([0xE9,0x4B,0x70,0x14,0xFB]) ||
        !executable(base+FACTORY_BODY) ||
        read::<16>(base+FACTORY_BODY) != Some([0x41,0x57,0x41,0x56,0x41,0x55,0x41,0x54,0x56,0x57,0x55,0x53,0x48,0x83,0xEC,0x68]) ||
        !executable(base+CREATE_RESOURCE) ||
        read::<16>(base+CREATE_RESOURCE) != Some([0x41,0x57,0x41,0x56,0x41,0x54,0x56,0x57,0x55,0x53,0x48,0x81,0xEC,0xE0,0,0]) {
        return Err("factory signatures");
    }
    // Validate the observed caller supplying initial data, map=2, bind=8.
    if read::<13>(base+0x2258D41) != Some([0xC7,0x44,0x24,0x28,0x08,0,0,0,0xE8,0x12,0xC1,0xFA,0x02]) {
        return Err("initial-data call signature");
    }
    // Vodka's guest view writer is patched to its HLE bridge. Require that
    // exact patch and an executable destination; never use the original body.
    if !executable(base+VIEW_WRITE) ||
        read::<6>(base+VIEW_WRITE) != Some([0xE9,0x7B,0x0C,0xFA,0xFA,0xCC]) ||
        !executable(base-0x3FE50) { return Err("guest view bridge"); }
    let host=images().into_iter().find(|m|m.name=="vodka.exe").ok_or("Vodka host required")?;
    let device=ptr(base,0x8759D00).ok_or("guest device pointer")?;
    let vt=ptr(device,0).ok_or("guest device class")?;
    for offset in [0x18,0x80,0x88,0x90,0xA0,0xA8,0x230,0x238] {
        let f=ptr(vt,offset).ok_or("guest device slot")?;
        if f<host.base || f-host.base>=host.size || !executable(f) { return Err("guest device slot ownership"); }
    }
    let placed=ptr(base,0x75DF048).ok_or("placed resource device")?;
    let placed_vt=ptr(placed,0).ok_or("placed resource device class")?;
    let f=ptr(placed_vt,0x428).ok_or("placed resource slot")?;
    if !executable(f) { return Err("placed resource device unavailable"); }
    Ok(())
}

// R28D caller 0x2258D49 and 0x1B78B6F: 10 arguments.
// Placement is a native 37-byte initial-data record, zero-padded to 48.
// Passing existing=0 causes a new native allocation, not a stock modification.
type CreateTexture=unsafe extern "system" fn(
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
    if GetCurrentThreadId() != ui_thread { skip("UI callback thread"); return; }
    if super::index_r28b(base).is_none() { skip("private index"); return; }
    if let Err(reason)=guards(base) { skip(reason); return; }
    let Some(stock)=stock_snapshot(base) else { skip("stock dictionary or descriptors"); return; };
    if ATTEMPTED.swap(true,O) { return; }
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
