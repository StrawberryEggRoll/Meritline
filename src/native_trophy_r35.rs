use crate::runtime::protection;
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
    keys:Vec<u32>,tables:(usize,usize),
    location:native_bank::StockLocation,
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
// A770. The twelve menu assets identify the bank. Other entries may vary.
pub(super) fn catalog(root:usize)->Option<Vec<u32>> {
    let counts=|| Some([half(root,0x28)?,half(root,0x2a)?,half(root,0x38)?,half(root,0x3a)?]);
    let dims=counts()?;
    let n=dims[0] as usize;
    // The count/capacity ordering is unconfirmed. Only accept equal fields.
    if !(STOCK_ICONS.len()..=256).contains(&n) || dims.iter().any(|&v|v!=dims[0]){return None;}
    let p=ptr(root,0x20)?;
    if p<0x10000 || p%4!=0 {return None;}
    let mut keys=Vec::with_capacity(n);
    for i in 0..n {
        let k=word(p,i*4)?;
        if k==0 || k==u32::MAX || k==private_icons::NORMAL || k==private_icons::FOCUS ||
            keys.last().is_some_and(|v|*v>=k){return None;}
        keys.push(k);
    }
    if let Some(rows)=MENU_PAIRS.get(){
        if !rows.iter().all(|r|keys.binary_search(&r.normal).is_ok()&&keys.binary_search(&r.focus).is_ok()){return None;}
    }else if !STOCK_ICONS.iter().all(|k|keys.binary_search(k).is_ok()){return None;}
    if !keys.iter().enumerate().all(|(i,&k)|word(p,i*4)==Some(k)) ||
        counts()?!=dims || ptr(root,0x20)?!=p {return None;}
    Some(keys)
}
fn pool_for(base:usize,manager:usize,guests:&[usize])->Option<usize>{
    let fixed=base.checked_add(0xA943AA8)?;
    let shifted=manager.checked_sub(0xAB42E88-0xA943AA8)?;
    let mut found=None;
    for field in [fixed,shifted] {
        if field<base || field.checked_sub(base)?.checked_add(8)?>SIZE || field%8!=0 {continue;}
        let Some(p)=ptr(field,0) else{continue;};
        if guests.is_empty() || !guests.iter().all(|&g|guest_view_valid(p,g)) || ptr(field,0)!=Some(p){continue;}
        if found.is_some_and(|old|old!=p){return None;}
        found=Some(p);
        if fixed==shifted{break;}
    }
    found
}
fn pool_from_bank(base:usize,manager:usize,root:usize)->Option<usize>{
    let keys=catalog(root)?;
    let vp=ptr(root,0x30)?;
    let guests=(0..keys.len()).map(|i|ptr(ptr(vp,i*8)?,0x68)).collect::<Option<Vec<_>>>()?;
    pool_for(base,manager,&guests)
}
fn stock_snapshot(base:usize)->Option<Stock>{
    let location=native_bank::locate(base)?;
    let root=location.root;
    let keys=catalog(root)?;
    let key_ptr = ptr(root,0x20)?;
    let val_ptr = ptr(root,0x30)?;
    let first=ptr(val_ptr,0)?;
    let tables=(ptr(first,0)?,ptr(first,0x50)?);
    if tables!=(base+STOCK_VT,base+VIEW_VT){
        let (a,b,_,_)=unsafe{mar750_discover(base)}?;
        if tables!=(a,b){return None;}
    }
    let mut objects=Vec::with_capacity(keys.len());
    let mut guests=Vec::with_capacity(keys.len());
    for (i,key) in keys.iter().enumerate() {
        if word(key_ptr,i*4)? != *key { return None; }
        let object=ptr(val_ptr,i*8)?;
        if objects.contains(&object) || ptr(object,0)? != tables.0 ||
           ptr(object,0x50)? != tables.1 { return None; }
        let view=object.checked_add(0x50)?;
        if ptr(object,0x28)?!=view || ptr(view,8)?!=object{return None;}
        let guest=ptr(object,0x68)?;
        if (STOCK_ICONS.contains(key)||MENU_PAIRS.get().is_some_and(|rs|rs.iter().any(|r|r.normal==*key||r.focus==*key))) &&
            (half(object,0x38)? != 64 || half(object,0x3a)? != 64 ||
             read::<1>(object+0x3f)? != [0x4d]) {
            return None;
        }
        objects.push(object);
        guests.push(guest);
    }
    if native_bank::locate(base)? != location || ptr(root,0x20)? != key_ptr ||
       ptr(root,0x30)? != val_ptr { return None; }
    let view_base=pool_for(base,location.manager,&guests)?;
    if catalog(root)?!=keys || !objects.iter().enumerate().all(|(i,&o)|ptr(val_ptr,i*8)==Some(o)&&ptr(o,0x68)==Some(guests[i])) {return None;}
    Some(Stock{keys,tables,location,root,key_ptr,val_ptr,objects,guests,view_base})
}

include!("mar/diagnostics.rs");
include!("mar/validation.rs");
include!("mar/graphics.rs");
include!("mar/capabilities.rs");
include!("mar/preauthorization_a50.rs");
include!("mar/factory_a51.rs");
include!("mar/dynamic_a52.rs");

// R28D caller 0x2258D49 and 0x1B78B6F: 10 arguments.
// Placement is a native 37-byte initial-data record, zero-padded to 48.
// Passing existing=0 causes a new native allocation, not a stock modification.
type CreateTexture=unsafe extern "win64" fn(
    u64, *const Desc, u32, u32, *const Placement, u32, u8, *const Clear, usize, usize
)->usize;

unsafe fn create(base: usize, factory: usize, pixels: &'static Pixels, name: &str, stock: &Stock)
    -> Result<NativeTexture, &'static str> {
    // 2D 64x64, one array layer, RGBA8_UNORM (0x1c), linear layout, one mip.
    let desc=Desc([64,0,64,0,1,0,1,0x1c,0,0,1,0,0,0,0,0]);
    let placement=Placement([pixels.0.as_ptr() as u64,16384,0,0,0,0]);
    let clear=Clear([0;16]);
    let create:CreateTexture=std::mem::transmute(factory);
    log(&format!("PAUSE06 R35 NATIVE CREATE {name} 64x64 RGBA8 initial_bytes=16384"));
    log(&format!("PAUSE06 MAR3 A46 approved_factory name={name} desc={:02x?} initial_bytes=16384 map=2 bind=8",desc.0));
    // A764: correlate prepared arguments with optional external entry observation.
    let desc_addr=&desc as *const Desc as usize;
    let placement_addr=&placement as *const Placement as usize;
    let clear_addr=&clear as *const Clear as usize;
    let pixel_addr=pixels.0.as_ptr() as usize;
    let local_ok=desc_addr%16==0 && placement_addr%16==0 && clear_addr%16==0
        && pixel_addr%64==0 && placement.0==[pixel_addr as u64,16384,0,0,0,0]
        && clear.0==[0;16] && desc.0==[64,0,64,0,1,0,1,0x1c,0,0,1,0,0,0,0,0];
    log(&format!("PAUSE06 MAR3 A764 PREPARED name={name} factory={factory:#x} desc={desc_addr:#x} placement={placement_addr:#x} clear={clear_addr:#x} pixels={pixel_addr:#x} local_ok={local_ok} live_registers=unverified stack_alignment=unverified authorization=unchanged"));
    let object=create(0,&desc,0,2,&placement,8,0,&clear,0,0);
    log(&format!("PAUSE06 MAR3 A764 RETURN name={name} object={object:#x} nonnull={} authorization=unchanged abi=unverified",object!=0));
    log(&format!("PAUSE06 MAR3 A46 approved_return name={name} nonnull={}",object!=0));
    if object==0 { return Err("factory returned null"); }
    log(&format!("PAUSE06 R35 NATIVE RETURN {name} object={object:#x}"));
    // No function is called on the result until it has been validated.
    if stock.objects.contains(&object) || ptr(object,0)!=Some(stock.tables.0) ||
        half(object,0x38)!=Some(64) || half(object,0x3a)!=Some(64) ||
        read::<1>(object+0x3f)!=Some([0x1c]) || read::<1>(object+0x42)!=Some([1]) {
        return Err("new texture class/description mismatch");
    }
    let view=ptr(object,0x28).ok_or("view pointer")?;
    if ptr(view,0)!=Some(stock.tables.1) || ptr(view,8)!=Some(object) {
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
    log(&format!("PAUSE06 MAR3 A47 validated_return name={name} width={:?} height={:?} format={:?} refs={:?} guest_independent=true resource_present={} lifetime=unverified authorization=profile_or_explicit_pilot",half(object,0x38),half(object,0x3a),read::<1>(object+0x3f),half(object,0x46),resource!=0));
    log(&format!("PAUSE06 MAR3 A50 returned name={name} object_resource={:?} view_resource={:?} guest_bytes={:02x?} object_fields={:02x?} view_fields={:02x?} release=unobserved",ptr(object,0x20),ptr(view,0x20),read::<32>(guest),read::<32>(object+0x20),read::<32>(view)));
    mar51_return(base,name,object,view,guest);
    Ok(NativeTexture{object,view,guest,resource})
}

// A75.0: independent VTable observation; fixed manager/layout remain seeds.
// No writes, calls through discovered pointers, or changes to authorization.
unsafe fn mar750_discover(base: usize) -> Option<(usize,usize,usize,usize)> {
    let location=native_bank::locate(base)?;
    let root=location.root;
    let ids=catalog(root)?;
    let keys=ptr(root,0x20)?;
    let vals=ptr(root,0x30)?;
    let view_base=pool_from_bank(base,location.manager,root)?;
    let imgs=images();
    let image=imgs.iter().find(|m|m.base==base)?;
    let mut rows=Vec::with_capacity(ids.len());
    let mut pair=None;
    for (i,key) in ids.iter().enumerate() {
        if word(keys,i*4)?!=*key{return None;}
        let o=ptr(vals,i*8)?;
        let v=ptr(o,0x28)?;
        let g=ptr(v,0x18)?;
        if o.checked_add(0x50)!=Some(v)||ptr(v,8)!=Some(o)||!guest_view_valid(view_base,g)||rows.iter().any(|r:&(usize,usize,usize)|r.0==o){return None;}
        let a=ptr(o,0)?; let b=ptr(v,0)?;
        if a==b{return None;}
        if pair.is_some_and(|p|p!=(a,b)){return None;}
        pair=Some((a,b)); rows.push((o,v,g));
    }
    let (a,b)=pair?;
    let mut methods=Vec::new();
    for table in [a,b] {
        if table%8!=0 || table.checked_sub(base)?.checked_add(8)?>image.size || protection(table,8)? & 0xff != 0x02 {return None;}
        let method=ptr(table,0)?;
        if !clancy_owned(image,method,1){return None;}
        methods.push(method);
    }
    if native_bank::locate(base)?!=location||ptr(root,0x20)?!=keys||ptr(root,0x30)?!=vals||pool_from_bank(base,location.manager,root)?!=view_base{return None;}
    for (i,(o,v,g)) in rows.into_iter().enumerate(){
        if word(keys,i*4)?!=ids[i]||ptr(vals,i*8)?!=o||ptr(o,0)?!=a||ptr(o,0x28)?!=v||ptr(v,0)?!=b||ptr(v,8)?!=o||ptr(v,0x18)?!=g||!guest_view_valid(view_base,g){return None;}
    }
    if ptr(a,0)?!=methods[0]||ptr(b,0)?!=methods[1]{return None;}
    Some((a,b,methods[0],methods[1]))
}
unsafe fn mar750_observe(base:usize){
    static DONE:AtomicBool=AtomicBool::new(false);
    if DONE.swap(true,O){return;}
    let start=std::time::Instant::now();
    match mar750_discover(base){
        Some((a,b,m1,m2))=>log(&format!("PAUSE06 MAR3 A750 VTABLE candidate object={a:#x} view={b:#x} object_method={m1:#x} view_method={m2:#x} consensus=validated stable=true object_matches_known={} view_matches_known={} elapsed_ms={} authorization=unchanged manager_seed=registry layout_seed=fixed",a==base+STOCK_VT,b==base+VIEW_VT,start.elapsed().as_millis())),
        None=>log(&format!("PAUSE06 MAR3 A750 VTABLE rejected reason=stock_layout_or_table_validation elapsed_ms={} authorization=unchanged",start.elapsed().as_millis())),
    }
}


// A751: bounded read-only relationship search. Never used for authorization.
unsafe fn mar751_discover(base:usize)->Option<(Vec<(usize,usize,usize,usize)>,usize,bool)> {
    let location=native_bank::locate(base)?;
    let root=location.root;
    let ids=catalog(root)?;
    let keys=ptr(root,0x20)?; let vals=ptr(root,0x30)?;
    let pool=pool_from_bank(base,location.manager,root)?;
    let imgs=images(); let image=imgs.iter().find(|m|m.base==base)?;
    let mut objects=Vec::new();
    for (i,key) in ids.iter().enumerate(){
        if word(keys,i*4)?!=*key{return None;}
        let o=ptr(vals,i*8)?;
        if objects.contains(&o){return None;} objects.push(o);
    }
    let first=*objects.first()?;
    let mut candidates=Vec::new();
    // Search aligned fields within bounded prefixes, not known field offsets.
    for ov in (8usize..=0x38).step_by(8){
        let Some(v)=ptr(first,ov) else{continue;};
        let Some(delta)=v.checked_sub(first) else{continue;};
        if !(0x40..=0x100).contains(&delta)||delta%8!=0{continue;}
        let Some(vt)=ptr(v,0) else{continue;};
        if vt.checked_sub(base).and_then(|d|d.checked_add(8)).map_or(true,|d|d>image.size)||protection(vt,8).map(|p|p&0xff)!=Some(0x02){continue;}
        let Some(method)=ptr(vt,0) else{continue;};
        if !clancy_owned(image,method,1){continue;}
        for vo in (8usize..=0x20).step_by(8){
            if ptr(v,vo)!=Some(first){continue;}
            for vg in (8usize..=0x20).step_by(8){
                if vg==vo{continue;}
                if !ptr(v,vg).is_some_and(|g|guest_view_valid(pool,g)){continue;}
                let mut rows=Vec::new();
                for &o in &objects{
                    let Some(w)=ptr(o,ov) else{break;};
                    let Some(g)=ptr(w,vg) else{break;};
                    if o.checked_add(delta)!=Some(w)||ptr(w,0)!=Some(vt)||ptr(w,vo)!=Some(o)||!guest_view_valid(pool,g){break;}
                    rows.push((o,w,g));
                }
                if rows.len()!=ids.len(){continue;}
                if rows.iter().all(|&(o,w,g)|ptr(o,ov)==Some(w)&&ptr(w,vo)==Some(o)&&ptr(w,vg)==Some(g)&&ptr(w,0)==Some(vt)&&guest_view_valid(pool,g))&&ptr(vt,0)==Some(method){candidates.push((ov,vo,vg,delta));}
            }
        }
    }
    let stable=native_bank::locate(base)==Some(location)&&ptr(root,0x20)==Some(keys)&&ptr(root,0x30)==Some(vals)&&pool_from_bank(base,location.manager,root)==Some(pool)&&objects.iter().enumerate().all(|(i,&o)|ptr(vals,i*8)==Some(o)&&word(keys,i*4)==Some(ids[i]));
    Some((candidates,objects.len(),stable))
}
unsafe fn mar751_observe(base:usize){
    static DONE:AtomicBool=AtomicBool::new(false);
    if DONE.swap(true,O){return;}
    let start=std::time::Instant::now();
    match mar751_discover(base){
        Some((c,n,true)) if c.len()==1=>{
            let (ov,vo,vg,d)=c[0];
            log(&format!("PAUSE06 MAR3 A751 LAYOUT candidate object_view={ov:#x} view_object={vo:#x} view_guest={vg:#x} view_delta={d:#x} consensus={n} unique_in_bounds=true stable=true matches_known={} resource=unresolved elapsed_ms={} authorization=unchanged manager_seed=registry guest_pool_seed=fixed",(ov,vo,vg,d)==(0x28,8,0x18,0x50),start.elapsed().as_millis()));
        },
        Some((c,n,stable))=>log(&format!("PAUSE06 MAR3 A751 LAYOUT rejected candidates={:?} samples={n} stable={stable} authorization=unchanged",c)),
        None=>log("PAUSE06 MAR3 A751 LAYOUT rejected reason=stock_seed authorization=unchanged"),
    }
}


// A752: bounded PE writable-section scan; observational only.
pub(super) unsafe fn mar752_root(manager:usize)->Option<(usize,usize,usize,usize)> {
    let n=native_bank::capacity(manager)?;
    let slots=ptr(manager,0x38)?; let bitmap=ptr(manager,0x60)?;
    // A752 discovers the stock slot, but retains the audited manager field layout.
    let mut found=None;
    let mut bits=0u8;
    for i in 0usize..n {
        if i%8==0 {bits=read::<1>(bitmap.checked_add(i/8)?)?[0];}
        // The outer scan is bounded; only plausible manager headers reach this loop.
        if bits & (1u8<<(i%8))==0 {continue;}
        let Some(root)=ptr(slots,i*8) else{continue;};
        if root<0x10000 {continue;}
        let Some(ids)=catalog(root) else{continue;};
        let (Some(keys),Some(vals))=(ptr(root,0x20),ptr(root,0x30)) else{continue;};
        if !ids.iter().enumerate().all(|(j,&k)|word(keys,j*4)==Some(k)){continue;}
        let mut objects=Vec::new();
        for j in 0..ids.len() {let Some(o)=ptr(vals,j*8) else{break;}; if o<0x10000||objects.contains(&o)||ptr(o,0).map_or(true,|v|v<0x10000){break;} objects.push(o);}
        if objects.len()!=ids.len(){continue;}
        if found.is_some(){return None;} found=Some((i,root,keys,vals));
    }
    found
}
unsafe fn mar752_discover(base:usize)->Option<(Vec<(usize,usize,usize,usize,usize)>,usize,usize,bool)> {
    let (headers,scanned,unreadable,complete)=mar769_headers(base)?;
    let mut candidates=Vec::new();
    for m in headers {
        if let Some((slot,root,keys,vals))=mar752_root(m){candidates.push((m,slot,root,keys,vals));}
    }
    Some((candidates,scanned,unreadable,complete))
}
pub(super) unsafe fn mar769_headers(base:usize)->Option<(Vec<usize>,usize,usize,bool)>{
    let imgs=images(); let image=imgs.iter().find(|m|m.base==base)?;
    if read::<2>(base)?!=*b"MZ"{return None;}
    let pe=base.checked_add(word(base,0x3c)? as usize)?;
    if pe.checked_sub(base)?.checked_add(24)?>image.size||read::<4>(pe)?!=*b"PE\0\0"{return None;}
    let count=half(pe,6)? as usize; let opt=half(pe,20)? as usize;
    if count==0||count>96{return None;}
    let table=pe.checked_add(24)?.checked_add(opt)?;
    if table.checked_sub(base)?.checked_add(count*40)?>image.size{return None;}
    let mut candidates=Vec::new(); let mut scanned=0usize; let mut unreadable=0usize; let mut complete=true; let mut headers=0usize;
    let start=std::time::Instant::now();
    'sections: for i in 0..count {
        let h=table+i*40; let flags=word(h,36)?;
        if flags&0x80000000==0||flags&0x20000000!=0{continue;}
        let rva=word(h,12)? as usize; let len=word(h,8)? as usize;
        if rva.checked_add(len)?>image.size{return None;}
        let section=base.checked_add(rva)?;
        // 4 KiB reads for aligned eight-byte header signatures.
        for off in (0..len).step_by(4096) {
            if start.elapsed().as_millis()>8000||scanned>=128*1024*1024 {complete=false;break 'sections;}
            let n=(len-off).min(4096); let p=section+off;
            let Some(bytes)=read::<4096>(p) else{unreadable+=1;continue;};
            scanned+=n;
            for j in (0..n.saturating_sub(7)).step_by(8) {
                if bytes[j..j+8]!=*b"TxdStore"{continue;}
                let Some(m)=(p+j).checked_sub(0x18) else{continue;};
                if m<section || m.checked_add(0x9c)?>section+len {continue;}
                headers+=1; if headers>64 || start.elapsed().as_millis()>8000 {complete=false;break 'sections;}
                if native_bank::capacity(m).is_some(){candidates.push(m);}
                if candidates.len()>8{complete=false;break 'sections;}
            }
        }
    }
    Some((candidates,scanned,unreadable,complete))
}

// A753: discover bank array fields from the independently located stock root.
// Count-like fields are observations, not semantic count/capacity assignments.
unsafe fn mar753_bank(root:usize)->Option<(Vec<usize>,Vec<usize>,Vec<usize>,Vec<usize>)>{
    let ids=catalog(root)?;
    let mut keys=Vec::new(); let mut vals=Vec::new(); let mut counts=Vec::new(); let mut objects=Vec::new();
    for off in (0usize..0x40).step_by(8){
        let Some(p)=ptr(root,off) else{continue;};
        if p<0x10000 {continue;}
        if ids.iter().enumerate().all(|(i,&k)|word(p,i*4)==Some(k)){keys.push(off);}
        let mut rows=Vec::new(); let mut vt=None;
        for i in 0..ids.len() {
            let Some(o)=ptr(p,i*8) else{break;};
            if o<0x10000||rows.contains(&o){break;}
            let Some(v)=ptr(o,0) else{break;};
            if v<0x10000||vt.is_some_and(|x|x!=v){break;}
            vt=Some(v);
            // Cross-reference an embedded view with a backlink, without fixed offsets.
            let linked=(8usize..0x50).step_by(8).any(|f|ptr(o,f).is_some_and(|w|w>o&&w-o<=0x100&& (8usize..0x30).step_by(8).any(|b|ptr(w,b)==Some(o))));
            if !linked{break;} rows.push(o);
        }
        if rows.len()==ids.len() {vals.push(off);objects=rows;}
    }
    for off in (0usize..0x40).step_by(2){if half(root,off)==Some(ids.len() as u16){counts.push(off);}}
    Some((keys,vals,counts,objects))
}
unsafe fn mar753_observe(root:usize,manager:usize,slot:usize){
    let start=std::time::Instant::now();
    let Some(a)=mar753_bank(root) else{return;};
    let stable=mar753_bank(root).as_ref()==Some(&a)&&ptr(manager,0x38).and_then(|p|ptr(p,slot*8))==Some(root);
    let (k,v,c,o)=a;
    if stable&&k.len()==1&&v.len()==1&&k[0]!=v[0]&&catalog(root).is_some_and(|ids|ids.len()==o.len()) {
        log(&format!("PAUSE06 MAR3 A753 BANK candidate root={root:#x} slot={slot} keys_offset={:#x} values_offset={:#x} count_like_offsets={c:x?} consensus=validated unique_in_bounds=true stable=true arrays_match_known={} count_capacity_semantics=unresolved elapsed_ms={} authorization=unchanged manager_layout_seed=fixed bank_seed=stock_signature",k[0],v[0],k[0]==0x20&&v[0]==0x30,start.elapsed().as_millis()));
    }else{log(&format!("PAUSE06 MAR3 A753 BANK rejected keys={k:x?} values={v:x?} count_like={c:x?} stable={stable} authorization=unchanged"));}
}


// A754: unified observational snapshot, rooted in the independently scanned manager.
#[derive(Debug,PartialEq,Eq)]
struct Mar754Snapshot {
    ids:Vec<u32>,
    manager:usize, slot:usize, root:usize, keys:usize, values:usize,
    key_offset:usize, value_offset:usize, counts:Vec<usize>,
    layout:(usize,usize,usize,usize), tables:(usize,usize,usize,usize),
    pool:usize, rows:Vec<(usize,usize,usize)>,
}
unsafe fn mar754_snapshot(base:usize,m:usize,slot:usize,root:usize)->Option<Mar754Snapshot>{
    let (sl,r,kp,vp)=mar752_root(m)?;
    if (sl,r)!=(slot,root){return None;}
    let ids=catalog(root)?;
    let (k,v,counts,objects)=mar753_bank(root)?;
    if k.len()!=1||v.len()!=1||k[0]==v[0]||objects.len()!=ids.len(){return None;}
    if ptr(root,k[0])!=Some(kp)||ptr(root,v[0])!=Some(vp){return None;}
    let pool=pool_from_bank(base,m,root)?;
    let imgs=images(); let image=imgs.iter().find(|i|i.base==base)?;
    let table_method=|t:usize|->Option<usize>{
        if t%8!=0||t.checked_sub(base)?.checked_add(8)?>image.size||protection(t,8)?&0xff!=2{return None;}
        let f=ptr(t,0)?; if !clancy_owned(image,f,1){return None;} Some(f)
    };
    let first=objects[0]; let a=ptr(first,0)?; let am=table_method(a)?;
    let mut result=None;
    for ov in (8usize..=0x38).step_by(8){
        let Some(w)=ptr(first,ov) else{continue;};
        let Some(d)=w.checked_sub(first) else{continue;};
        if !(0x40..=0x100).contains(&d)||d%8!=0{continue;}
        let Some(b)=ptr(w,0) else{continue;}; if a==b{continue;}
        let Some(bm)=table_method(b) else{continue;};
        for vo in (8usize..=0x20).step_by(8){
            if ptr(w,vo)!=Some(first){continue;}
            for vg in (8usize..=0x20).step_by(8){
                if vg==vo{continue;}
                let mut rows=Vec::new();
                for (i,&o) in objects.iter().enumerate(){
                    let Some(view)=ptr(o,ov) else{break;}; let Some(g)=ptr(view,vg) else{break;};
                    if word(kp,i*4)!=Some(ids[i])||ptr(vp,i*8)!=Some(o)||ptr(o,0)!=Some(a)||ptr(view,0)!=Some(b)||o.checked_add(d)!=Some(view)||ptr(view,vo)!=Some(o)||!guest_view_valid(pool,g){break;}
                    rows.push((o,view,g));
                }
                if rows.len()!=ids.len(){continue;}
                if result.is_some(){return None;}
                result=Some(Mar754Snapshot{ids:ids.clone(),manager:m,slot,root,keys:kp,values:vp,key_offset:k[0],value_offset:v[0],counts:counts.clone(),layout:(ov,vo,vg,d),tables:(a,b,am,bm),pool,rows});
            }
        }
    }
    result
}
// A755: consume the discovered contract, without legacy manager/table RVAs.
// This is a read-only shadow consumer; the discovery seeds remain unchanged.
unsafe fn mar755_rows(base:usize,a:&Mar754Snapshot)->Option<Vec<(usize,usize,usize)>>{
    let (ov,vo,vg,d)=a.layout;
    let (ot,vt,om,vm)=a.tables;
    let imgs=images(); let image=imgs.iter().find(|i|i.base==base)?;
    if ot==vt || a.key_offset==a.value_offset || a.slot>=native_bank::capacity(a.manager)?{return None;}
    for (t,f) in [(ot,om),(vt,vm)] {
        if t%8!=0 || t.checked_sub(base)?.checked_add(8)?>image.size || protection(t,8)?&0xff!=2 || ptr(t,0)!=Some(f) || !clancy_owned(image,f,1){return None;}
    }
    let slots=ptr(a.manager,0x38)?; let bitmap=ptr(a.manager,0x60)?;
    if read::<1>(bitmap.checked_add(a.slot/8)?)?[0] & (1u8<<(a.slot%8))==0{return None;}
    let root=ptr(slots,a.slot*8)?;
    if root!=a.root{return None;}
    let keys=ptr(root,a.key_offset)?; let values=ptr(root,a.value_offset)?;
    if keys!=a.keys||values!=a.values{return None;}
    let ids=catalog(root)?; if ids!=a.ids{return None;}
    let mut rows=Vec::with_capacity(ids.len());
    for (i,&key) in ids.iter().enumerate(){
        if word(keys,i*4)?!=key{return None;}
        let o=ptr(values,i*8)?; let v=ptr(o,ov)?; let g=ptr(v,vg)?;
        if ptr(o,0)!=Some(ot)||ptr(v,0)!=Some(vt)||o.checked_add(d)!=Some(v)||ptr(v,vo)!=Some(o)||!guest_view_valid(a.pool,g)||rows.iter().any(|r:&(usize,usize,usize)|r.0==o){return None;}
        rows.push((o,v,g));
    }
    if ptr(a.manager,0x38)!=Some(slots)||ptr(a.manager,0x60)!=Some(bitmap)||ptr(slots,a.slot*8)!=Some(root)||ptr(root,a.key_offset)!=Some(keys)||ptr(root,a.value_offset)!=Some(values){return None;}
    Some(rows)
}
unsafe fn mar755_observe(base:usize,a:&Mar754Snapshot){
    let start=std::time::Instant::now();
    let first=mar755_rows(base,a); let second=mar755_rows(base,a);
    if first.as_ref()!=Some(&a.rows)||second.as_ref()!=first.as_ref(){
        log("PAUSE06 MAR3 A755 SHADOW rejected reason=contract_changed_or_invalid authorization=unchanged");return;
    }
    log(&format!("PAUSE06 MAR3 A755 SHADOW candidate manager={:#x} slot={} root={:#x} rows=validated repeat_equal=true snapshot_equal=true manager_rva_used=false table_rvas_used=false discovered_offsets_used=true elapsed_ms={} authorization=unchanged discovery_seeds=fixed manager_layout_seed=fixed guest_pool_seed=fixed abi=unverified",a.manager,a.slot,a.root,start.elapsed().as_millis()));
}

unsafe fn mar754_observe(base:usize,m:usize,slot:usize,root:usize){
    let start=std::time::Instant::now();
    let Some(a)=mar754_snapshot(base,m,slot,root) else{log("PAUSE06 MAR3 A754 RESOLVER rejected reason=missing_or_ambiguous_contract authorization=unchanged");return;};
    if mar754_snapshot(base,m,slot,root).as_ref()!=Some(&a){log("PAUSE06 MAR3 A754 RESOLVER rejected reason=snapshot_changed authorization=unchanged");return;}
    log(&format!("PAUSE06 MAR3 A754 RESOLVER candidate manager={m:#x} slot={slot} root={root:#x} keys_offset={:#x} values_offset={:#x} layout={:x?} tables={:x?} consensus=validated unique_in_bounds=true repeat_equal=true cross_links=true elapsed_ms={} authorization=unchanged manager_layout_seed=fixed guest_pool_seed=fixed bank_seed=stock_signature abi=unverified",a.key_offset,a.value_offset,a.layout,a.tables,start.elapsed().as_millis()));
    mar755_observe(base,&a);
}

unsafe fn mar752_observe(base:usize){
    static DONE:AtomicBool=AtomicBool::new(false);
    if DONE.swap(true,O){return;}
    let _=std::thread::Builder::new().name("mar752-observer".into()).spawn(move || unsafe {
    let start=std::time::Instant::now();
    match mar752_discover(base){
        Some((c,bytes,unreadable,complete))=>{
            let stable=c.len()==1 && mar752_root(c[0].0)==Some((c[0].1,c[0].2,c[0].3,c[0].4));
            if stable && complete && unreadable==0 {
                let (m,slot,root,_,_)=c[0];
                mar753_observe(root,m,slot);
                mar754_observe(base,m,slot,root);
                log(&format!("PAUSE06 MAR3 A752 MANAGER candidate manager={m:#x} rva={:#x} slot={slot} root={root:#x} keys=validated unique_in_scan=true stable=true matches_known={} slot_matches_known={} scanned_bytes={bytes} elapsed_ms={} authorization=unchanged manager_layout_seed=fixed",m-base,m==base+0xAB42E88,slot==86,start.elapsed().as_millis()));
            }else{log(&format!("PAUSE06 MAR3 A752 MANAGER rejected candidates={:?} stable={stable} complete={complete} unreadable_pages={unreadable} scanned_bytes={bytes} elapsed_ms={} authorization=unchanged",c,start.elapsed().as_millis()));}
        },
        None=>log("PAUSE06 MAR3 A752 MANAGER rejected reason=pe_layout authorization=unchanged"),
    }
    });
}

// A760: read-only audit of the already selected factory, never an authorization gate.
// A761: exact static argument-setup witnesses; not a live register capture.
unsafe fn mar761_witness(call:usize,start:usize,code:&[u8],kind:usize)->Option<()> {
    const W0:&[u8]=&[0x41,0xb9,0x2,0x0,0x0,0x0,0x48,0x89,0xc6,0x49,0x89,0x10,0x49,0x89,0x48,0x8,0x48,0x89,0xc2,0x48,0x8d,0x4c,0x24,0x50,0xc4,0xc1,0x78,0x11,0x40,0x10,0x49,0xc7,0x40,0x1d,0x0,0x0,0x0,0x0,0xc5,0xf8,0x29,0x1,0xc5,0xf8,0x11,0x44,0x24,0x40,0x4c,0x89,0x44,0x24,0x20,0x48,0x89,0x4c,0x24,0x38,0x48,0x83,0xc2,0x8,0x31,0xc9,0x45,0x31,0xc0,0xc6,0x44,0x24,0x30,0x0,0xc7,0x44,0x24,0x28,0x8,0x0,0x0,0x0];
    const W1:&[u8]=&[0x31,0xc9,0x48,0x89,0xf2,0x45,0x31,0xc0,0x41,0xb9,0x2,0x0,0x0,0x0,0xc4,0xc1,0x78,0x29,0x37,0xc5,0xf8,0x11,0x74,0x24,0x40,0x4c,0x89,0x7c,0x24,0x38,0x40,0x88,0x7c,0x24,0x30,0x4c,0x89,0x74,0x24,0x20,0xc7,0x44,0x24,0x28,0x8,0x0,0x0,0x0];
    let expected=match kind {0=>W0,1=>W1,_=>return None};
    let end=call.checked_sub(start)?;
    let begin=end.checked_sub(expected.len())?;
    if code.get(begin..end)?!=expected{return None;}
    let mut d=Decoder::with_ip(64,code,start as u64,DecoderOptions::NONE);
    let mut boundary=false;
    while d.can_decode(){let i=d.decode();if i.is_invalid(){return None;}
        if i.ip()==(start+begin) as u64{boundary=true;}
        if i.ip()==call as u64{break;}
        if i.ip()>call as u64{return None;}
        if boundary && i.flow_control()!=FlowControl::Next{return None;}
    }
    if !boundary{return None;}
    // W0/W1 write the six outgoing stack slots at +20,+28,+30,+38,+40,+48.
    // The final vector store covers +40..+4f. W1 depends on earlier RDI/XMM6 values.
    // Neither witness proves pointer contents, stack alignment or actual runtime values.
    Some(())
}

unsafe fn mar760_contract_checked(base:usize,entry:usize,strict:bool)->Option<()> {
    let guest=images().into_iter().find(|m|m.base==base)?;
    let chain=mar52_chain(entry)?;
    let root=*chain.last()?;
    if !chain.iter().all(|&p|clancy_owned(&guest,p,1)&&executable(p)){return None;}
    let body=mar52_extent(&guest,root)?;
    let mut callers=Vec::new();
    for rva in [0x2258D49usize,0x1B78B6F] {
        let call=base.checked_add(rva)?;
        let bytes=read::<5>(call)?;
        let target=mar602_call_rel32(call,bytes)?;
        if mar52_chain(target)?.last().copied()!=Some(root){return None;}
        let mut image=0u64;
        let e=mar_r49b_lookup(call as u64,&mut image,core::ptr::null_mut());
        if e.is_null()||image!=base as u64{return None;}
        let rec=read::<12>(e as usize)?;
        let start=base.checked_add(u32::from_le_bytes(rec[..4].try_into().ok()?) as usize)?;
        let code=mar52_extent(&guest,start)?;
        let mut d=Decoder::with_ip(64,&code,start as u64,DecoderOptions::NONE);
        let mut boundary=false;
        while d.can_decode(){let i=d.decode();if i.is_invalid()||i.ip()>call as u64{break;}
            if i.ip()==call as u64 {boundary=i.flow_control()==FlowControl::Call && i.near_branch_target() as usize==target;break;}}
        if !boundary{return None;}
        callers.push((call,bytes,start,code));
    }
    let layout=core::mem::size_of::<Desc>()==16 && core::mem::align_of::<Desc>()==16
        && core::mem::size_of::<Placement>()==48 && core::mem::align_of::<Placement>()==16
        && core::mem::size_of::<Clear>()==16 && core::mem::align_of::<Clear>()==16
        && core::mem::size_of::<Pixels>()==16384 && core::mem::align_of::<Pixels>()==64;
    let stable=mar52_chain(entry)==Some(chain) && mar52_extent(&guest,root).as_ref()==Some(&body)
        && callers.iter().all(|(call,bytes,start,code)|read::<5>(*call)==Some(*bytes)&&mar52_extent(&guest,*start).as_ref()==Some(code));
    log(&format!("PAUSE06 MAR3 A760 CONTRACT entry={entry:#x} root={root:#x} callers=2/2 instruction_boundaries=true local_layout={layout} stable={stable} caller_seed=fixed arguments=unverified stack=unverified lifetime=unverified native_calls=0 authorization=unchanged abi=unverified"));
    let witnesses=callers.iter().enumerate().filter(|(kind,(call,_,start,code))|mar761_witness(*call,*start,code,*kind).is_some()).count();
    log(&format!("PAUSE06 MAR3 A761 ARGUMENTS witnesses={witnesses}/2 stable={stable} register_setup=static stack_slots=static caller_seed=fixed live_registers=unverified stack_alignment=unverified descriptor_contents=unverified native_calls=0 authorization=unchanged abi=unverified"));
    if layout&&stable&&(!strict||witnesses==2){Some(())}else{None}
}

// A76.2: observe the already-authorized returned pair on the UI thread.
// No extra factory calls, no writes, no authorization changes.
unsafe fn mar762_pair(base:usize,stock:&Stock,normal:NativeTexture,focus:NativeTexture)->Option<()> {
    let manager=stock.location.manager;
    let (slot,root,_,_)=mar752_root(manager)?;
    if root!=stock.root || slot!=stock.location.index() || native_bank::locate(base)?!=stock.location{return None;}
    let a=mar754_snapshot(base,manager,slot,root)?;
    if a.ids!=stock.keys || a.pool!=stock.view_base || mar755_rows(base,&a).as_ref()!=Some(&a.rows){return None;}
    let (ov,vo,vg,delta)=a.layout;
    let (ot,vt,_,_)=a.tables;
    let sample=|t:NativeTexture|->Option<(usize,usize,usize,u16)> {
        if t.object.checked_add(delta)!=Some(t.view) || ptr(t.object,ov)!=Some(t.view)
            || ptr(t.view,vo)!=Some(t.object) || ptr(t.view,vg)!=Some(t.guest)
            || ptr(t.object,0)!=Some(ot) || ptr(t.view,0)!=Some(vt)
            || !guest_view_valid(a.pool,t.guest) || a.rows.iter().any(|r|r.0==t.object||r.1==t.view||r.2==t.guest)
            || half(t.object,0x38)!=Some(64)||half(t.object,0x3a)!=Some(64)
            || read::<1>(t.object.checked_add(0x3f)?)!=Some([0x1c])
            || read::<1>(t.object.checked_add(0x42)?)!=Some([1]) {return None;}
        let refs=half(t.object,0x46)?;
        if refs==0{return None;}
        Some((t.object,t.view,t.guest,refs))
    };
    let n=sample(normal)?; let f=sample(focus)?;
    if n.0==f.0||n.1==f.1||n.2==f.2{return None;}
    if sample(normal)!=Some(n)||sample(focus)!=Some(f)||mar755_rows(base,&a).as_ref()!=Some(&a.rows)
        ||stock_snapshot(base).as_ref()!=Some(stock){return None;}
    log(&format!("PAUSE06 MAR3 A762 RETURN objects=2/2 dynamic_tables=true dynamic_links=true descriptors=2/2 distinct=true repeat_equal=true stock=validated normal_refs={} focus_refs={} manager_seed=registry descriptor_offsets=fixed native_calls=0 lifetime=unverified authorization=unchanged abi=unverified",n.3,f.3));
    Some(())
}

// A763: bounded, read-only lifecycle observations on existing widget audit events.
struct Mar763Life {
    base:usize, contract:Mar754Snapshot, stock:Stock,
    started:std::time::Instant, scenes:Vec<usize>, samples:usize,
    normal_seen:bool, focus_seen:bool, transitions:usize, last_focus:Option<bool>,
    min_refs:[u16;2], max_refs:[u16;2], failures:usize, pending:usize, generations:usize, last_scene:Option<usize>,
}
static MAR763_LIFE:Mutex<Option<Mar763Life>>=Mutex::new(None);
unsafe fn mar763_begin(base:usize,stock:&Stock){
    let manager=stock.location.manager;
    let Some((slot,root,_,_))=mar752_root(manager) else{return;};
    let Some(a)=mar754_snapshot(base,manager,slot,root) else{return;};
    if root!=stock.root||mar755_rows(base,&a).as_ref()!=Some(&a.rows){return;}
    let Some(saved)=stock_snapshot(base) else{return;};
    if &saved!=stock{return;}
    if let Ok(mut state)=MAR763_LIFE.try_lock(){
        *state=Some(Mar763Life{base,contract:a,stock:saved,started:std::time::Instant::now(),scenes:Vec::new(),samples:0,normal_seen:false,focus_seen:false,transitions:0,last_focus:None,min_refs:[u16::MAX;2],max_refs:[0;2],failures:0,pending:0,generations:1,last_scene:None});
        log("PAUSE06 MAR3 A7631 BASELINE objects=2/2 stock=validated observation=read_only release=unobserved authorization=unchanged");
    }
}
fn mar763_observe(base:usize,scene:usize,focused:Option<bool>){
    let Some(entries)=OWN.get() else{return;};
    let Ok(mut state)=MAR763_LIFE.try_lock() else{return;};
    let Some(s)=state.as_mut() else{return;};
    if s.base!=base||s.samples>=128{return;}
    s.samples+=1;
    // Revalidate each generation independently; never adopt a new custom object.
    let first_stock=stock_snapshot(base);
    let Some(current)=first_stock else {
        s.pending+=1;
        log(&format!("PAUSE06 MAR3 A7631 PENDING scene={scene} sample={} reason=stock_unavailable pending={}",s.samples,s.pending));return;
    };
    let changed=current!=s.stock;
    let candidate=unsafe { mar754_snapshot(base,s.contract.manager,s.contract.slot,current.root) };
    let Some(candidate)=candidate else {
        s.pending+=1;
        log(&format!("PAUSE06 MAR3 A7631 PENDING scene={scene} sample={} reason=resolver_unavailable pending={}",s.samples,s.pending));return;
    };
    let a=&candidate;
    let (ov,vo,vg,delta)=a.layout; let (ot,vt,_,_)=a.tables;
    let sample=||->Result<[u16;2], &'static str>{
        let mut refs=[0u16;2];
        for (i,(_,t)) in entries.iter().enumerate(){
            if t.object.checked_add(delta)!=Some(t.view)||ptr(t.object,ov)!=Some(t.view)
                ||ptr(t.view,vo)!=Some(t.object)||ptr(t.view,vg)!=Some(t.guest){return Err("custom_links");}
            if ptr(t.object,0)!=Some(ot)||ptr(t.view,0)!=Some(vt){return Err("custom_tables");}
            if !guest_view_valid(a.pool,t.guest){return Err("custom_guest");}
            if a.rows.iter().any(|r|r.0==t.object||r.1==t.view||r.2==t.guest){return Err("stock_alias");}
            if half(t.object,0x38)!=Some(64)||half(t.object,0x3a)!=Some(64)
                ||read::<1>(t.object+0x3f)!=Some([0x1c])||read::<1>(t.object+0x42)!=Some([1]){return Err("custom_descriptor");}
            refs[i]=half(t.object,0x46).ok_or("refs_unreadable")?;
            if refs[i]==0{return Err("refs_zero");}
        }
        Ok(refs)
    };
    let first=sample();
    let stock_ok=unsafe{mar755_rows(base,a)}.as_ref()==Some(&a.rows)&&stock_snapshot(base).as_ref()==Some(&current);
    let second=sample();
    if !stock_ok||first!=second {
        s.pending+=1;
        log(&format!("PAUSE06 MAR3 A7631 PENDING scene={scene} sample={} reason=unstable_read stock_stable={stock_ok} first={first:?} second={second:?} pending={}",s.samples,s.pending));return;
    }
    let refs=match first {Ok(r)=>r,Err(reason)=>{
        s.failures+=1;
        log(&format!("PAUSE06 MAR3 A7631 REJECT scene={scene} sample={} reason={reason} failures={}",s.samples,s.failures));return;
    }};
    if candidate.layout!=s.contract.layout||candidate.tables!=s.contract.tables||candidate.pool!=s.contract.pool {
        s.failures+=1;log("PAUSE06 MAR3 A7631 REJECT reason=contract_changed");return;
    }
    if changed {
        let objects_changed=current.objects.iter().zip(&s.stock.objects).filter(|(x,y)|x!=y).count();
        let guests_changed=current.guests.iter().zip(&s.stock.guests).filter(|(x,y)|x!=y).count();
        s.generations+=1;
        log(&format!("PAUSE06 MAR3 A7631 GENERATION scene={scene} generation={} root_changed={} keys_changed={} values_changed={} objects_changed={objects_changed} guests_changed={guests_changed} scene_changed={} stock=validated cause=unverified",s.generations,current.root!=s.stock.root,current.key_ptr!=s.stock.key_ptr,current.val_ptr!=s.stock.val_ptr,s.last_scene!=Some(scene)));
    }
    s.stock=current;s.contract=candidate;s.last_scene=Some(scene);
    if !s.scenes.contains(&scene){s.scenes.push(scene);s.last_focus=None;}
    if let Some(f)=focused{
        if f{s.focus_seen=true;}else{s.normal_seen=true;}
        if s.last_focus.is_some_and(|old|old!=f){s.transitions+=1;}
        s.last_focus=Some(f);
    }
    for i in 0..2{s.min_refs[i]=s.min_refs[i].min(refs[i]);s.max_refs[i]=s.max_refs[i].max(refs[i]);}
    let coverage=s.scenes.len()>=3&&s.normal_seen&&s.focus_seen&&s.transitions>=3&&s.failures==0;
    log(&format!("PAUSE06 MAR3 A7631 SAMPLE scene={scene} focused={focused:?} samples={} scenes={} same_objects=true same_views=true same_guests=true refs={refs:?} min_refs={:?} max_refs={:?} focus_transitions={} normal_seen={} focus_seen={} stock=validated failures={} coverage={} elapsed_ms={} generations={} pending={} release=unobserved authorization=unchanged abi=unverified",s.samples,s.scenes.len(),s.min_refs,s.max_refs,s.transitions,s.normal_seen,s.focus_seen,s.failures,coverage,s.started.elapsed().as_millis(),s.generations,s.pending));
}

// A765: independent, read-only shadow decision. Never consumed by allocation.
// Full scans run off the UI thread after the existing authorized pair is ready.
struct Mar7652Evidence {
    base:usize, size:usize, ui_thread:u32, authorized:usize, entry:usize,
    hints:[usize;3], chain:Vec<usize>, body:Vec<u8>, stock:Stock,
    snapshot:Mar754Snapshot, bridge:(String,Vec<usize>), created:std::time::Instant,
}
static MAR76523_PENDING: AtomicBool=AtomicBool::new(false);
static MAR7652_EVIDENCE: Mutex<Option<Mar7652Evidence>>=Mutex::new(None);
unsafe fn mar765_shadow(base:usize,authorized:usize,ui_thread:u32)->Result<Mar7652Evidence, &'static str> {
    log("PAUSE06 MAR3 A7651 stage=stock_initial");
    let bridge=mar50_candidate(base).ok_or("bridge_initial")?;
    log("PAUSE06 MAR3 A7651 stage=factory_and_callers budget_secs_each=30");
    let (hints,entry)=mar731_scan_budget(base,None,None,None,None,30).ok_or("factory_callers_full")?;
    let chain=mar52_chain(entry).ok_or("chain")?;
    let root=*chain.last().ok_or("chain_empty")?;
    let image=images().into_iter().find(|m|m.base==base).ok_or("image")?;
    if !chain.iter().all(|&p|clancy_owned(&image,p,1)&&executable(p)){return Err("code_ownership");}
    let body=mar52_extent(&image,root).ok_or("extent")?;
    log("PAUSE06 MAR3 A7651 stage=manager");
    let (c,scanned,unreadable,complete)=mar752_discover(base).ok_or("manager_scan")?;
    log(&format!("PAUSE06 MAR3 A7651 MANAGER complete={complete} unreadable={unreadable} candidates={} scanned_bytes={scanned}",c.len()));
    if !complete||unreadable!=0||c.len()!=1{return Err("manager_discovery");}
    let (m,slot,r,_,_)=c[0];
    log("PAUSE06 MAR3 A7651 stage=stock_validation");
    let stock=stock_snapshot(base).ok_or("stock_unavailable_after_scan")?;
    let a=mar754_snapshot(base,m,slot,r).ok_or("manager_snapshot")?;
    if a.root!=stock.root{return Err("stock_root_changed");}
    if a.pool!=stock.view_base{return Err("stock_pool_changed");}
    if a.ids!=stock.keys || a.rows.len()!=stock.objects.len(){return Err("stock_count");}
    if !a.rows.iter().enumerate().all(|(i,row)|stock.objects.get(i)==Some(&row.0)&&stock.guests.get(i)==Some(&row.2)){return Err("stock_rows");}
    // Revalidate discovered code pages, not fixed factory/caller RVAs.
    log("PAUSE06 MAR3 A7651 stage=code_revalidation");
    let (again,entry2)=mar731_scan_budget(base,None,None,None,Some(hints),30).ok_or("code_rescan")?;
    if again!=hints||entry2!=entry||mar52_chain(entry).as_ref()!=Some(&chain)||mar52_extent(&image,root).as_ref()!=Some(&body){return Err("code_changed");}
    if mar50_candidate(base).as_ref()!=Some(&bridge){return Err("bridge_changed");}
    if mar754_snapshot(base,m,slot,r).as_ref()!=Some(&a){return Err("manager_generation_changed");}
    if mar755_rows(base,&a).as_ref()!=Some(&a.rows){return Err("rows_changed");}
    if stock_snapshot(base).as_ref()!=Some(&stock){return Err("stock_changed");}
    log("PAUSE06 MAR3 A7651 stage=local_layout");
    let layout=core::mem::size_of::<Desc>()==16&&core::mem::align_of::<Desc>()==16
        &&core::mem::size_of::<Placement>()==48&&core::mem::align_of::<Placement>()==16
        &&core::mem::size_of::<Clear>()==16&&core::mem::align_of::<Clear>()==16
        &&core::mem::size_of::<Pixels>()==16384&&core::mem::align_of::<Pixels>()==64;
    if !layout{return Err("local_layout");}
    Ok(Mar7652Evidence{base,size:image.size,ui_thread,authorized,entry,hints,chain,body,stock,snapshot:a,bridge,created:std::time::Instant::now()})
}
static MAR76524_RETRY: AtomicBool=AtomicBool::new(false);
static MAR76524_CONTEXT: std::sync::OnceLock<(usize,usize,u32)>=std::sync::OnceLock::new();
static MAR76523_EXPECTED: std::sync::atomic::AtomicU32=std::sync::atomic::AtomicU32::new(0);
static MAR76523_REFRESH: std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
static MAR76523_SEEN: Mutex<Vec<(usize,u32)>>=Mutex::new(Vec::new());
fn mar76523_trace(callback:&str,bit:usize){
    let expected=MAR76523_EXPECTED.load(O);
    if expected==0{return;}
    let tid=unsafe{GetCurrentThreadId()};
    if let Ok(mut seen)=MAR76523_SEEN.try_lock(){
        if seen.len()<128 && !seen.contains(&(bit,tid)){
            seen.push((bit,tid));
            log(&format!("PAUSE06 MAR3 A76525 TRACE pid={} callback={callback} expected={expected} actual={tid} same_thread={} pending={}",std::process::id(),tid==expected,MAR76523_PENDING.load(O)));
        }
    }
}
fn mar765_queue(base:usize,authorized:usize,ui_thread:u32){
    if !mar61_guard_path().is_some_and(|p|p.with_file_name("MAR765-SHADOW.enabled").is_file()){return;}
    static STARTED:AtomicBool=AtomicBool::new(false);
    if STARTED.swap(true,O){return;}
    let _=MAR76524_CONTEXT.set((base,authorized,ui_thread));
    MAR76523_EXPECTED.store(ui_thread,O);
    log(&format!("PAUSE06 MAR3 A76525 SESSION pid={} expected_tid={ui_thread}",std::process::id()));
    mar76523_spawn(base,authorized,ui_thread);
}
fn mar76523_spawn(base:usize,authorized:usize,ui_thread:u32){
    if std::thread::Builder::new().name("mar765-shadow".into()).spawn(move || unsafe {
        let start=std::time::Instant::now();
        log("PAUSE06 MAR3 A7651 SHADOW started full_scan=true read_only=true authorization=unchanged");
        match mar765_shadow(base,authorized,ui_thread){
            Ok(e)=>{
                let entry=e.entry; let agrees=entry==authorized;
                log(&format!("PAUSE06 MAR3 A7651 SHADOW decision={} entry={entry:#x} authorized={authorized:#x} agrees_a64={agrees} full_scan=true code_revalidated=true stock=validated manager_unique=true local_layout=true elapsed_ms={} native_calls=0 authorization=unchanged abi=unverified seeds=fixed_patterns",if agrees{"agree"}else{"disagree"},start.elapsed().as_millis()));
                if let Ok(mut slot)=MAR7652_EVIDENCE.lock(){let tid=e.ui_thread; *slot=Some(e); MAR76523_PENDING.store(true,O); log(&format!("PAUSE06 MAR3 A76525 EVIDENCE queued pid={} expected_tid={tid} ttl_secs=60 session=process_local native_calls=0 authorization=unchanged",std::process::id()));}
            },
            Err(reason)=>{log(&format!("PAUSE06 MAR3 A76525 SHADOW decision=reject reason={reason} elapsed_ms={} native_calls=0 authorization=unchanged",start.elapsed().as_millis())); MAR76524_RETRY.store(true,O);},
        }
    }).is_err(){log("PAUSE06 MAR3 A7651 SHADOW decision=reject reason=worker_spawn authorization=unchanged");}
}

// Consume once, only on the thread that performed the original allocation.
// This is post-allocation observation, never a production authorization.
pub(super) fn mar76521_dispatch(base:usize,callback:&str,bit:usize){
    if base==0{return;}
    static SEEN:std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
    if SEEN.fetch_or(bit,O)&bit==0 && mar61_guard_path().is_some_and(|p|p.with_file_name("MAR765-SHADOW.enabled").is_file()){
        log(&format!("PAUSE06 MAR3 A76525 DISPATCH callback={callback} active=true tid={}",unsafe{GetCurrentThreadId()}));
    }
    mar76521_poll(base,callback,bit);
}
pub(super) fn mar76522_recurring(base:usize,callback:&str,bit:usize){
    if base!=0 {mar76521_poll(base,callback,bit);}
}
fn mar7652_poll(base:usize){mar76521_poll(base,"legacy",4);}
fn mar76521_poll(base:usize,callback:&str,bit:usize){
    mar76523_trace(callback,bit);
    let tid=unsafe{GetCurrentThreadId()};
    if !MAR76523_PENDING.load(O){
        if let Some(&(b,authorized,expected))=MAR76524_CONTEXT.get(){
            if base==b && tid==expected && MAR76524_RETRY.load(O) && MAR76523_REFRESH.load(O)<2
                && mar61_guard_path().is_some_and(|p|!p.exists()&&p.with_file_name("MAR765-SHADOW.enabled").is_file())
                && stock_snapshot(base).is_some() && MAR76524_RETRY.swap(false,O){
                let attempt=MAR76523_REFRESH.fetch_add(1,O)+1;
                log(&format!("PAUSE06 MAR3 A76525 REFRESH attempt={attempt} callback={callback} same_thread=true full_scan=true"));
                mar76523_spawn(b,authorized,expected);
            }
        }
        return;
    }
    let e={
        let Ok(mut slot)=MAR7652_EVIDENCE.try_lock() else{return;};
        let Some(pending)=slot.as_ref() else{MAR76523_PENDING.store(false,O);return;};
        if pending.created.elapsed()>std::time::Duration::from_secs(60){
            log(&format!("PAUSE06 MAR3 A76525 PREFLIGHT decision=reject reason=expired callback={callback} expected={} actual={tid} age_ms={} native_calls=0 authorization=unchanged",pending.ui_thread,pending.created.elapsed().as_millis()));
            *slot=None; MAR76523_PENDING.store(false,O); drop(slot);
            MAR76524_RETRY.store(true,O);
            log("PAUSE06 MAR3 A76525 REFRESH deferred_until_original_thread=true");
            return;
        }
        if pending.ui_thread!=tid{
            static MISMATCH:std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
            if MISMATCH.fetch_or(bit,O)&bit==0{
                log(&format!("PAUSE06 MAR3 A76525 DISPATCH callback={callback} same_thread=false expected={} actual={tid}",pending.ui_thread));
            }
            return;
        }
        if base!=pending.base || stock_snapshot(base).is_none(){return;}
        let Some(e)=slot.take() else{return;}; MAR76523_PENDING.store(false,O); e
    };
    let start=std::time::Instant::now();
    log(&format!("PAUSE06 MAR3 A76525 DISPATCH callback={callback} same_thread=true tid={tid} age_ms={}",e.created.elapsed().as_millis()));
    log("PAUSE06 MAR3 A76525 EVIDENCE consumed=true native_calls=0 authorization=unchanged");
    let result=unsafe{mar7652_validate(base,&e,false)};
    match result {
        Ok(())=>log(&format!("PAUSE06 MAR3 A76525 PREFLIGHT decision={} same_thread=true session=process_local code_revalidated=true stock=validated manager_revalidated=true pending=false entry={:#x} authorized={:#x} elapsed_ms={} native_calls=0 authorization=unchanged abi=unverified",if e.entry==e.authorized{"agree"}else{"disagree"},e.entry,e.authorized,start.elapsed().as_millis())),
        Err(reason)=>{log(&format!("PAUSE06 MAR3 A76525 PREFLIGHT decision=reject reason={reason} elapsed_ms={} native_calls=0 authorization=unchanged",start.elapsed().as_millis())); MAR76524_RETRY.store(true,O);},
    }
}
unsafe fn mar7652_validate(base:usize,e:&Mar7652Evidence,preallocation:bool)->Result<(), &'static str>{
    if GetCurrentThreadId()!=e.ui_thread{return Err("wrong_thread");}
    if base!=e.base||e.created.elapsed()>std::time::Duration::from_secs(60){return Err("session_or_expired");}
    if !mar61_guard_path().is_some_and(|p|!p.exists()){return Err("allocation_pending_or_path");}
    let image=images().into_iter().find(|m|m.base==base&&m.size==e.size).ok_or("image_identity")?;
    let (hints,entry)=mar731_scan_budget(base,None,None,None,Some(e.hints),8).ok_or("code_scan")?;
    if hints!=e.hints||entry!=e.entry||mar52_chain(entry).as_ref()!=Some(&e.chain){return Err("factory_changed");}
    if !e.chain.iter().all(|&p|clancy_owned(&image,p,1)&&executable(p)){return Err("code_ownership");}
    let root=*e.chain.last().ok_or("empty_chain")?;
    if mar52_extent(&image,root).as_ref()!=Some(&e.body){return Err("body_changed");}
    if mar50_candidate(base).as_ref()!=Some(&e.bridge){return Err("bridge_changed");}
    log("PAUSE06 MAR3 A76525 STRUCTURAL valid=true");
    let old=&e.snapshot;
    let stock=stock_snapshot(base).ok_or("stock_unavailable")?;
    let (slot,root,_,_)=mar752_root(old.manager).ok_or("manager_root_unavailable")?;
    let a=mar754_snapshot(base,old.manager,slot,root).ok_or("manager_snapshot_current")?;
    if a.layout!=old.layout || a.tables!=old.tables || a.key_offset!=old.key_offset || a.value_offset!=old.value_offset || a.counts!=old.counts{return Err("structural_layout_changed");}
    log(&format!("PAUSE06 MAR3 A76525 GENERATION rebuilt=true root_changed={} pool_changed={} keys_changed={} values_changed={} objects_changed={} guests_changed={} slot_changed={}",a.root!=old.root,a.pool!=old.pool,a.keys!=old.keys,a.values!=old.values,stock.objects.iter().zip(e.stock.objects.iter()).filter(|(x,y)|x!=y).count(),stock.guests.iter().zip(e.stock.guests.iter()).filter(|(x,y)|x!=y).count(),a.slot!=old.slot));
    if a.root!=stock.root{return Err("current_root_mismatch");}
    if a.pool!=stock.view_base{return Err("current_pool_mismatch");}
    if a.keys!=stock.key_ptr||a.values!=stock.val_ptr{return Err("current_arrays_mismatch");}
    if a.ids!=stock.keys || a.rows.len()!=stock.objects.len()||!a.rows.iter().enumerate().all(|(i,row)|stock.objects.get(i)==Some(&row.0)&&stock.guests.get(i)==Some(&row.2)){return Err("current_rows_mismatch");}
    if mar755_rows(base,&a).as_ref()!=Some(&a.rows){return Err("current_rows_changed");}
    if preallocation {
        if OWN.get().is_some(){return Err("pair_already_exists");}
    } else {
        let entries=OWN.get().ok_or("pair_missing")?;
        if mar762_pair(base,&stock,entries[0].1,entries[1].1).is_none(){return Err("pair_changed");}
    }
    if mar754_snapshot(base,a.manager,a.slot,a.root).as_ref()!=Some(&a)||stock_snapshot(base).as_ref()!=Some(&stock){return Err("current_generation_changed");}
    if mar50_candidate(base).as_ref()!=Some(&e.bridge)||mar52_chain(entry).as_ref()!=Some(&e.chain)||mar52_extent(&image,*e.chain.last().ok_or("empty_chain")?).as_ref()!=Some(&e.body){return Err("final_code_changed");}
    if e.created.elapsed()>std::time::Duration::from_secs(60)||!mar61_guard_path().is_some_and(|p|!p.exists()){return Err("final_expired_or_pending");}
    log("PAUSE06 MAR3 A76525 STOCK consensus=validated stable=true");
    Ok(())
}

// A766: one shared read-only scan. No UI thread, scene pointers or authority
// are captured by the worker. Only hints may cross the thread boundary.
static MAR766_STARTED: AtomicBool=AtomicBool::new(false);
static MAR766_CODE: OnceLock<(usize,[usize;3],usize)>=OnceLock::new();
pub(super) fn mar766_start(base:usize){
    if std::env::var("MERITLINE_MAR61_DISABLE").as_deref()==Ok("1")
        || std::env::var("MERITLINE_MAR73_DISABLE").as_deref()==Ok("1")
        || std::env::var("MERITLINE_MAR72_DISABLE").as_deref()==Ok("1")
        || !mar61_guard_path().is_some_and(|p|!p.exists())
        || MAR766_STARTED.swap(true,O){return;}
    if std::thread::Builder::new().name("mar766-early".into()).spawn(move || unsafe {
        let start=std::time::Instant::now();
        log("PAUSE06 MAR3 A766 EARLY started read_only=true native_calls=0");
        for _ in 0..240 {
            if let Some((owner,slots))=mar50_candidate(base){
                if slots.len()!=12 {break;}
                let Some(guest)=images().into_iter().find(|m|m.base==base) else{break;};
                let cache={
                    mar61_guard_path().and_then(|p|{
                        let key=mar71_fingerprint(base,&guest,slots[11],&owner)?;
                        Some((p.with_file_name(format!("MAR766-{key:016x}.cache")),key))
                    })
                };
                let cached=cache.as_ref().and_then(|(p,k)|mar71_load(p,*k,base,guest.size));
                let warm=cached.and_then(|h|mar731_scan_budget(base,None,None,None,Some(h),30));
                let result=warm.or_else(||mar731_scan_budget(base,None,None,None,None,30));
                if let Some((hints,entry))=result {
                    if mar50_candidate(base)!=Some((owner.clone(),slots.clone())) ||
                        mar731_scan_budget(base,None,None,Some(entry),Some(hints),30)!=Some((hints,entry)){break;}
                    let _=MAR766_CODE.set((base,hints,entry));
                    log(&format!("PAUSE06 MAR3 A766 EARLY ready owner={owner} cache_hit={} elapsed_ms={} native_calls=0",warm.is_some(),start.elapsed().as_millis()));
                    if warm.is_none() && base.checked_add(FACTORY)==Some(entry){
                        if let Some((path,key))=cache {
                            if mar71_fingerprint(base,&guest,slots[11],&owner)==Some(key) &&
                                mar61_guard_path().is_some_and(|p|!p.exists()){
                                mar71_save(&path,key,base,hints);
                            }
                        }
                    }
                    return;
                }
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        log("PAUSE06 MAR3 A766 EARLY unavailable authorization=unchanged");
        MAR766_STARTED.store(false,O);
    }).is_err(){MAR766_STARTED.store(false,O);log("PAUSE06 MAR3 A766 EARLY spawn_failed");}
}

pub(super) unsafe fn ensure(base: usize, ui_thread: u32) {
    mar7652_poll(base);
    if ATTEMPTED.load(O) { return; }
    if super::current_thread_id() != ui_thread { mar_report("pending", "UI callback thread"); skip("UI callback thread"); return; }
    if super::index_r28b(base).is_none() { mar_report("pending", "private index"); skip("private index"); return; }
    // Expensive observation is opt-in; authorization checks remain active.
    if std::env::var("MERITLINE_MAR_DIAGNOSTICS").ok().as_deref()==Some("1") {
    mar52b_observe(base);
    if ATTEMPTED.load(O) { return; }
    if !images().iter().any(|m|m.name=="clancy.exe") { bridge_audit(base); }
    // A46: read-only observation of existing game-owned objects, independent of authorization.
    static A46_STOCK: AtomicBool = AtomicBool::new(false);
    if !A46_STOCK.load(O) {
        if let Some(stock)=stock_snapshot(base) {
            if !A46_STOCK.swap(true,O) {
                log(&format!("PAUSE06 MAR3 A46 stock count={} observation=read_only authorization=unchanged",stock.objects.len()));
                for (i,key) in stock.keys.iter().enumerate() {
                    let object=stock.objects[i];
                    let guest=stock.guests[i];
                    log(&format!("PAUSE06 MAR3 A46 stock key={key:08x} width={:?} height={:?} format={:?} guest_valid={} guest_bytes={:02x?} resource_present={} refs={:?}",half(object,0x38),half(object,0x3a),read::<1>(object+0x3f),guest_view_valid(stock.view_base,guest),read::<32>(guest),ptr(object,0x20).is_some(),half(object,0x46)));
                }
            }
        }
    }
    // A47: compare live stock properties against the common observed contract.
    static A47_STOCK: AtomicBool = AtomicBool::new(false);
    if !A47_STOCK.load(O) {
        if let Some(stock)=stock_snapshot(base) {
            if !A47_STOCK.swap(true,O) {
                let mut matches=0usize;
                let mut refs_one=0usize;
                for (i,key) in stock.keys.iter().enumerate() {
                    let object=stock.objects[i];
                    let guest=stock.guests[i];
                    let (w,h,fmt)=if *key==0x8803478e {(260u16,256u16,98u8)} else {(64u16,64u16,77u8)};
                    let shape=half(object,0x38)==Some(w) && half(object,0x3a)==Some(h) && read::<1>(object+0x3f)==Some([fmt]);
                    let valid=guest_view_valid(stock.view_base,guest);
                    let resource=ptr(object,0x20).is_some();
                    let refs=half(object,0x46)==Some(1);
                    if refs {refs_one+=1;}
                    if shape && valid && resource {matches+=1;} else {
                        log(&format!("PAUSE06 MAR3 A47 mismatch key={key:08x} shape={shape} guest={valid} resource={resource}"));
                    }
                }
                let stable=stock_snapshot(base).as_ref()==Some(&stock);
                log(&format!("PAUSE06 MAR3 A47 stock_contract matched={matches} refs_one={refs_one} snapshot_stable={stable} factory_contract=unverified authorization=unchanged"));
            }
        }
    }
    mar50_probe(base);
    mar51_stock(base);
    mar52_probe(base);
    mar52_temporal(base);
    }
    if std::env::var("MERITLINE_MAR_DIAGNOSTICS").as_deref()==Ok("1"){
        mar750_observe(base);
        mar751_observe(base);
        mar752_observe(base);
    }
    let mut automatic=false;
    let mut route="legacy_profile";
    let probe_start=std::time::Instant::now();
    let factory=match guards(base) {
        Ok(()) => { log("PAUSE06 MAR R48D graphics=verified; native factory eligible"); base+FACTORY },
        Err(reason) => { if let Some((factory,selected_route))=if reason=="MAR no verified graphics profile" {mar61_factory(base)} else {None} {automatic=true;route=selected_route;factory}else{ mar_report(if matches!(reason, "MAR guest device" | "MAR guest vtable" | "MAR guest slot" | "MAR graphics owner missing") { "pending" } else { "blocked" }, reason); log(&format!("PAUSE06 MAR R48D graphics=blocked reason={reason}")); skip(reason); return; }}
    };
    let Some(stock)=stock_snapshot(base) else { mar_report("pending", "stock dictionary or descriptors"); skip("stock dictionary or descriptors"); return; };
    let early=MAR766_CODE.get().filter(|(b,_,_)|*b==base);
    log(&format!("PAUSE06 MAR3 A771 LANDING count={} relocated_tables={} early_ready={} entry_agrees={} route={route} waiting=false",stock.keys.len(),stock.tables!=(base+STOCK_VT,base+VIEW_VT),early.is_some(),early.is_some_and(|(_,_,p)|*p==factory)));
    let adaptive=MENU_PAIRS.get().is_some_and(|rs|rs.len()!=6||rs.iter().any(|r|!STOCK_ICONS.contains(&r.normal)||!STOCK_ICONS.contains(&r.focus))) || stock.keys!=private_icons::KEYS || stock.tables!=(base+STOCK_VT,base+VIEW_VT) || ptr(base,0xA943AA8)!=Some(stock.view_base);
    if adaptive {
        let loc=stock.location;
        let Some(a)=mar754_snapshot(base,loc.manager,loc.index(),stock.root) else{skip("A770 layout");return;};
        if a.ids!=stock.keys || a.pool!=stock.view_base || a.layout!=(0x28,8,0x18,0x50) ||
            (a.tables.0,a.tables.1)!=stock.tables || mar755_rows(base,&a).as_ref()!=Some(&a.rows) ||
            !a.rows.iter().enumerate().all(|(i,r)|stock.objects.get(i)==Some(&r.0)&&stock.guests.get(i)==Some(&r.2)){
            skip("A770 inconsistent snapshot");return;
        }
    }
    if ATTEMPTED.swap(true,O) { return; }
    if mar760_contract_checked(base,factory,matches!(route,"a766_exact_family"|"a767_data_relocated")).is_none(){
        log("PAUSE06 MAR3 A760 CONTRACT rejected");
        if adaptive || matches!(route,"a766_exact_family"|"a767_data_relocated"){return;}
    }
    if stock_snapshot(base).as_ref()!=Some(&stock)||GetCurrentThreadId()!=ui_thread{fail("final stock or thread changed");return;}
    if automatic && !mar61_begin() { fail("A61 crash guard or disabled"); return; }
    log(&format!("PAUSE06 MAR3 A73 route={} authorization_ms={}",route,probe_start.elapsed().as_millis()));
    mar_report("pending", "factory candidate; allocation in progress");
    log("PAUSE06 R35 NATIVE BEGIN factory signature pass; stock validated; guest menu pairs verified");
    let normal=match create(base,factory,&NORMAL,"normal",&stock) {
        Ok(value)=>value, Err(reason)=>{fail(reason);return;}
    };
    if stock_snapshot(base).as_ref()!=Some(&stock) { fail("stock changed after normal");return; }
    let focus=match create(base,factory,&FOCUS,"focus",&stock) {
        Ok(value)=>value, Err(reason)=>{fail(reason);return;}
    };
    if normal.object==focus.object || normal.view==focus.view || normal.guest==focus.guest ||
        (normal.resource!=0 && normal.resource==focus.resource) {
        fail("normal/focus alias");return;
    }
    if stock_snapshot(base).as_ref()!=Some(&stock) { fail("stock changed after focus");return; }
    let a762_ok=mar762_pair(base,&stock,normal,focus).is_some();
    if !a762_ok{log("PAUSE06 MAR3 A762 RETURN rejected reason=dynamic_pair_or_snapshot authorization=unchanged abi=unverified");}
    if !a762_ok && (adaptive || matches!(route,"a766_exact_family"|"a767_data_relocated")) {fail("A766 pair validation");return;}
    if OWN.set([(private_icons::NORMAL,normal),(private_icons::FOCUS,focus)]).is_err() {
        fail("private native index already set");return;
    }
    if a762_ok { mar763_begin(base,&stock); }
    log("PAUSE06 MAR3 A47 pair_contract distinct_objects=true distinct_views=true distinct_guests=true stock_unchanged=true lifetime=process_retained release=unobserved authorization=profile_or_explicit_pilot");
    if automatic { mar61_finish(); log("PAUSE06 MAR3 A64 allocation validated; bank registration separate"); }
    mar_report("available", "two validated native textures; bank registration separate");
    log("PAUSE06 R35 NATIVE READY textures=2 guest_views=2 stock=validated unchanged; private native keys=2; native bank registration pending");
    if automatic && a762_ok && std::env::var("MERITLINE_MAR_DIAGNOSTICS").as_deref()==Ok("1"){mar765_queue(base,factory,ui_thread);}
}


// Provide only validated handles to the isolated binding module.
pub(super) fn native_objects(base:usize)->Option<[usize;2]>{
    let entries=OWN.get()?;
    let stock=stock_snapshot(base)?; let view_base=stock.view_base;
    for (_,v) in entries{
        if ptr(v.object,0)!=Some(stock.tables.0)||ptr(v.view,0)!=Some(stock.tables.1)||ptr(v.object,0x28)!=Some(v.view)||
            ptr(v.view,0x18)!=Some(v.guest)||!guest_view_valid(view_base,v.guest){return None;}
    }
    Some([entries[0].1.object,entries[1].1.object])
}
pub(super) fn stock_valid(base:usize,root:usize)->bool{
    stock_snapshot(base).is_some_and(|s|s.root==root)
}

// R45N: read-only descriptor audit. No GPU calls or cache writes.
pub(super) fn audit(base:usize, scene:usize, focused:Option<bool>){
    mar7652_poll(base);
    mar763_observe(base,scene,focused);
    let Some(entries)=OWN.get() else{return;};
    let pool=stock_snapshot(base).map(|s|s.view_base);
    for (key,v) in entries {
        let guest=ptr(v.view,0x18);
        let bytes=guest.and_then(|g|read::<32>(g));
        let valid=pool.zip(guest).is_some_and(|(b,g)|guest_view_valid(b,g));
        let index=pool.zip(guest).and_then(|(b,g)|g.checked_sub(b)).map(|d|d/32);
        let linked=ptr(v.object,0x28)==Some(v.view)&&ptr(v.view,8)==Some(v.object);
        log(&format!("PAUSE06 R45N DESCRIPTOR scene={scene} focused={focused:?} key={key:08x} linked={linked} valid={valid} original_guest={:#x} guest={guest:?} index={index:?} resource={:?} refs={:?} bytes={bytes:02x?}",v.guest,ptr(v.object,0x20),half(v.object,0x46)));
    }
    if let Some(stock)=stock_snapshot(base){
        for (i,key) in stock.keys.iter().enumerate(){
            if ![0x54853f96,0xfb7201db,0xeeef2841,0xb832f9a3].contains(key){continue;}
            let g=stock.guests[i];
            log(&format!("PAUSE06 R45N STOCK scene={scene} key={key:08x} guest={g:#x} bytes={:02x?}",read::<32>(g)));
        }
    }
}
