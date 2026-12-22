// R35: register a completely independent TXD with the native manager.
// No detours on resource resolution, no changes to existing bank entries.
use super::*;

pub(super) const BANK:usize=0x425E6C0A5883A8F6; // FNV-1a of meritline_pause06_private_trophies_r28g
const ALLOC:usize=0x4F97130;
const CTOR:usize=0x1D5A370;
const INSERT:usize=0x5C061F0;
const ADD_REF:usize=0x14A67C0;
const REGISTER:usize=0x1D5A3E0;
const DICTIONARY_VT:usize=0x6623780;
const MANAGER:usize=0xAB42E88;
const SLOT:usize=0x3B530;
const MASK:u32=0x3FFFFF;
const REGISTER_SIG:[u8;248]=[0x41,0x57,0x41,0x56,0x56,0x57,0x55,0x53,0x48,0x83,0xec,0x28,0x48,0x89,0xcf,0x48,0x8b,0x09,0x4c,0x89,0xc3,0x48,0x89,0xd6,0x31,0xd2,0x4d,0x89,0xce,0x48,0x89,0xd8,0x44,0x8b,0x91,0x98,0x00,0x00,0x00,0x4c,0x8b,0x81,0x90,0x00,0x00,0x00,0x49,0xf7,0xf2,0x41,0x8b,0x14,0x90,0x83,0xfa,0xff,0x74,0x2e,0x48,0x8b,0x81,0x80,0x00,0x00,0x00,0x41,0x89,0xd0,0x49,0xc1,0xe0,0x04,0x4a,0x8d,0x14,0x00,0x4a,0x39,0x1c,0x00,0x74,0x0a,0x8b,0x52,0x0c,0x83,0xfa,0xff,0x75,0xe7,0xeb,0x0c,0x8b,0x42,0x08,0xf7,0xd0,0xa9,0xff,0xff,0x3f,0x00,0x75,0x1b,0x48,0x8b,0x01,0xff,0x90,0x08,0x01,0x00,0x00,0x48,0x8b,0x0f,0x89,0xc5,0x48,0x8b,0x01,0xff,0x90,0x00,0x01,0x00,0x00,0x39,0xc5,0x75,0x13,0xc7,0x06,0xff,0xff,0x3f,0x00,0x48,0x83,0xc4,0x28,0x5b,0x5d,0x5f,0x5e,0x41,0x5e,0x41,0x5f,0xc3,0x4c,0x8b,0x3f,0x48,0x89,0xf2,0x45,0x31,0xc0,0x49,0x89,0xd9,0x49,0x8b,0x07,0x4c,0x89,0xf9,0xff,0x90,0xe0,0x00,0x00,0x00,0x8b,0x1e,0x4c,0x89,0xf9,0x89,0xda,0xe8,0x96,0x10,0x2e,0xfe,0x4c,0x89,0x30,0x4c,0x8d,0x74,0x24,0x24,0x41,0x89,0xd8,0x41,0x8b,0x4f,0x08,0x4c,0x89,0xf2,0xe8,0xff,0x48,0x04,0x03,0x41,0x8b,0x0e,0xe8,0x47,0x7b,0xd3,0x03,0x48,0x8b,0x07,0x8b,0x16,0x41,0xb8,0x02,0x00,0x00,0x00,0x8b,0x48,0x08,0x48,0x83,0xc4,0x28,0x5b,0x5d,0x5f,0x5e,0x41,0x5e,0x41,0x5f,0xe9,0xc8,0x33,0x53,0x03];
const CALLER_SIG:[u8;22]=[0x49,0x8b,0x0e,0x4c,0x8d,0x74,0x24,0x24,0x49,0x89,0xd8,0x4d,0x89,0xf9,0x4c,0x89,0xf2,0xe8,0x1b,0xba,0x60,0xff];
const PROPERTY_SIG:[u8;36]=[0x48,0x8b,0x81,0x88,0x01,0x00,0x00,0x48,0x89,0xce,0x4c,0x8b,0xac,0x24,0x90,0x00,0x00,0x00,0x4c,0x89,0xcf,0x4c,0x89,0xc3,0x48,0x89,0x02,0x8b,0x81,0x90,0x01,0x00,0x00,0x41,0x89,0x00];

type Alloc=unsafe extern "win64" fn(usize)->usize;
type Ctor=unsafe extern "win64" fn(usize)->usize;
type Insert=unsafe extern "win64" fn(usize,u32,usize)->u8;
type AddRef=unsafe extern "win64" fn(usize);
// Exact Win64 caller at 0x274E9AF: RCX points to a manager pointer,
// RDX is a handle output, R8 carries the 64-bit name, R9 owns the TXD.
type Register=unsafe extern "win64" fn(*mut usize,*mut u32,u64,usize);

struct Registered{root:usize,handle:u32,entries:[(u32,usize);2]}
static READY_BANK:OnceLock<Registered>=OnceLock::new();
static TRIED:AtomicBool=AtomicBool::new(false);
static LAST_SKIP:Mutex<Option<&'static str>>=Mutex::new(None);

fn skip(reason:&'static str){
    if let Ok(mut last)=LAST_SKIP.try_lock(){
        if *last!=Some(reason){log(&format!("PAUSE06 R35 BANK SKIP {reason}"));*last=Some(reason);}
    }
}
unsafe fn signatures(base:usize)->bool{
    let sigs=[
        (CTOR,[0x56,0x48,0x83,0xEC,0x20,0x48,0x89,0xCE,0xE8,0xB3,0xBF,0x04,0x03,0x48,0x8D,0x05]),
        (INSERT,[0x56,0x57,0x53,0x48,0x83,0xEC,0x30,0x48,0x89,0xCF,0x89,0x54,0x24,0x24,0x4C,0x89]),
        (0x5C06260,[0x56,0x57,0x55,0x53,0x48,0x83,0xEC,0x28,0x0F,0xB7,0x41,0x08,0x66,0x3B,0x41,0x0A]),
        (0x5C06350,[0x56,0x57,0x55,0x53,0x48,0x83,0xEC,0x48,0xC5,0xF9,0x7F,0x7C,0x24,0x30,0xC5,0xF9]),
        (SLOT,[0x81,0xE2,0xFF,0xFF,0x3F,0,0x41,0xB8,0xFF,0xFF,0xFF,0xFF,0x48,0x8B,0x41,0x60])
    ];
    sigs.iter().all(|(rva,sig)|executable(base+*rva)&&read::<16>(base+*rva)==Some(*sig)) &&
        read::<248>(base+REGISTER)==Some(REGISTER_SIG) &&
        read::<22>(base+0x274E9AF)==Some(CALLER_SIG) &&
        read::<36>(base+0x76C8DF)==Some(PROPERTY_SIG) &&
        [REGISTER,ALLOC,ADD_REF,0x4D9EDB0,0x5A92000,0x528D8A0].iter().all(|r|executable(base+*r)) &&
        read::<5>(base+0x1DF8566)==Some([0xE8,0xC5,0xEB,0x19,0x03]) &&
        read::<6>(base+ADD_REF)==Some([0x66,0xF0,0xFF,0x41,0x46,0xC3])
}

fn registry(manager:usize,bank:usize)->Option<Option<u32>>{
    let n=word(manager,0x98)?;
    if !(1..=0x400000).contains(&n){return None;}
    let heads=ptr(manager,0x90)?;
    let entries=ptr(manager,0x80)?;
    let mut i=word(heads,(bank%n as usize)*4)?;
    let mut visited=Vec::<u32>::with_capacity(64);
    for _ in 0..64{
        if i==u32::MAX{return Some(None);}
        if i>=0x400000||visited.contains(&i){return None;}
        visited.push(i);
        let off=i as usize*16;
        if ptr(entries,off)?==bank{
            return Some(Some(word(entries,off+8)?));
        }
        i=word(entries,off+12)?;
    }
    None
}
fn pool(manager:usize)->Option<(usize,usize)>{
    if read::<8>(manager+0x18)?!=*b"TxdStore"||word(manager,0x40)?!=8||word(manager,0x44)?!=9000{return None;}
    Some((ptr(manager,0x38)?,ptr(manager,0x60)?))
}
fn root_at(manager:usize,handle:u32)->Option<usize>{
    let i=(handle&MASK) as usize;
    if i>=9000||handle==u32::MAX{return None;}
    let (slots,bitmap)=pool(manager)?;
    if read::<1>(bitmap.checked_add(i/8)?)?[0]&(1u8<<(i%8))==0{return None;}
    ptr(slots,i*8).filter(|p|*p!=0)
}
#[derive(PartialEq,Eq)]
struct Stock{root:usize,kp:usize,vp:usize,keys:[u8;184],objects:[u8;368]}
fn stock(base:usize)->Option<Stock>{
    let mgr=base+MANAGER;
    let handle=registry(mgr,ICON_BANK)??;
    if handle&MASK!=86{return None;}
    let root=root_at(mgr,handle)?;
    if !native_trophy::stock_valid(base,root){return None;}
    let kp=ptr(root,0x20)?;
    let vp=ptr(root,0x30)?;
    Some(Stock{root,kp,vp,keys:read::<184>(kp)?,objects:read::<368>(vp)?})
}
fn valid_dict(base:usize,root:usize,entries:&[(u32,usize);2])->bool{
    if ptr(root,0)!=Some(base+DICTIONARY_VT)||ptr(root,0x10)!=Some(0)||
        half(root,0x28)!=Some(2)||half(root,0x38)!=Some(2){return false;}
    let Some(kn)=half(root,0x2a)else{return false;};
    let Some(vn)=half(root,0x3a)else{return false;};
    if !(2..=64).contains(&kn)||!(2..=64).contains(&vn){return false;}
    let Some(keys)=ptr(root,0x20)else{return false;};
    let Some(vals)=ptr(root,0x30)else{return false;};
    entries.iter().enumerate().all(|(i,(key,object))|word(keys,i*4)==Some(*key)&&ptr(vals,i*8)==Some(*object))
}
unsafe fn make_dictionary(base:usize,objects:[usize;2],stock_root:usize)->Result<(usize,[(u32,usize);2]),&'static str>{
    let alloc:Alloc=std::mem::transmute(base+ALLOC);
    let ctor:Ctor=std::mem::transmute(base+CTOR);
    let insert:Insert=std::mem::transmute(base+INSERT);
    let add_ref:AddRef=std::mem::transmute(base+ADD_REF);
    log("PAUSE06 R35 PRIVATE TXD BEGIN native allocation and construction");
    let mem=alloc(0x40);
    if mem==0||mem==stock_root{return Err("allocator did not return private memory");}
    let root=ctor(mem);
    if root!=mem||ptr(root,0)!=Some(base+DICTIONARY_VT)||word(root,0x18)!=Some(1)||
        ptr(root,0x10)!=Some(0)||half(root,0x28)!=Some(0)||half(root,0x38)!=Some(0)||
        half(root,0x2a)!=Some(1)||half(root,0x3a)!=Some(1){return Err("private constructor validation");}
    log(&format!("PAUSE06 R35 PRIVATE TXD ALLOC object={root:#x}"));
    let mut entries=[(private_icons::NORMAL,objects[0]),(private_icons::FOCUS,objects[1])];
    entries.sort_unstable_by_key(|r|r.0);
    for (i,(key,obj)) in entries.iter().copied().enumerate(){
        let refs=half(obj,0x46).ok_or("private texture refcount unreadable")?;
        if refs>=0xFFF0{return Err("private texture refcount range");}
        if insert(root,key,obj)==0{return Err("private insertion returned false");}
        add_ref(obj);
        if half(root,0x28)!=Some((i+1) as u16)||half(root,0x38)!=Some((i+1) as u16)||
            half(obj,0x46)!=Some(refs+1){return Err("private insertion postcondition");}
    }
    if !valid_dict(base,root,&entries){return Err("private key/value verification");}
    log("PAUSE06 R35 PRIVATE TXD READY keys=2");
    Ok((root,entries))
}
fn verified(base:usize,r:&Registered)->bool{
    let mgr=base+MANAGER;
    registry(mgr,BANK).flatten().is_some_and(|h|h&MASK==r.handle&MASK)&&
        root_at(mgr,r.handle)==Some(r.root)&&
        valid_dict(base,r.root,&r.entries)
}
pub(super) fn live(base:usize)->bool{
    READY_BANK.get().is_some_and(|r|verified(base,r))
}
unsafe fn register_private(base:usize,objects:[usize;2],before:&Stock)->Result<Registered,&'static str>{
    let mgr=base+MANAGER;
    let (root,entries)=make_dictionary(base,objects,before.root)?;
    if stock(base).as_ref()!=Some(before){return Err("stock changed before registration");}
    if registry(mgr,BANK)!=Some(None){return Err("private bank collision before registration");}
    let (_,bitmap)=pool(mgr).ok_or("pool changed")?;
    let bits=read::<1125>(bitmap).ok_or("pool bitmap unreadable")?;
    if !bits.iter().any(|b|*b!=255){return Err("pool exhausted");}
    let register:Register=std::mem::transmute(base+REGISTER);
    // Pass the address of the manager pointer, as observed in the native
    // caller. The native routine allocates and registers its own new slot.
    let mut manager=mgr;
    let mut handle=MASK;
    log(&format!("PAUSE06 R35 BANK REGISTER bank={BANK:016x} root={root:#x}"));
    register(&mut manager,&mut handle,BANK as u64,root);
    log(&format!("PAUSE06 R35 BANK RETURN handle={handle:08x}"));
    let i=(handle&MASK) as usize;
    if manager!=mgr||i>=9000||i==86||bits[i/8]&(1u8<<(i%8))!=0{
        return Err("registration did not allocate a fresh slot");
    }
    let r=Registered{root,handle,entries};
    if !verified(base,&r){return Err("registration lookup or slot postcondition");}
    if stock(base).as_ref()!=Some(before){return Err("stock changed after registration");}
    Ok(r)
}
pub(super) unsafe fn ensure(base:usize,ui_thread:u32)->bool{
    if READY_BANK.get().is_some(){return live(base);}
    if TRIED.load(O){return false;}
    if super::current_thread_id()!=ui_thread{skip("UI callback thread");return false;}
    if !signatures(base){skip("native register/constructor/property signatures");return false;}
    let mgr=base+MANAGER;
    let Some(before)=stock(base)else{skip("stock bank snapshot");return false;};
    if registry(mgr,BANK)!=Some(None){skip("private bank already exists or registry unreadable");return false;}
    let Some(vt)=ptr(mgr,0)else{skip("manager vtable");return false;};
    if !image_addr(base,vt)||![0xE0,0x100,0x108].iter().all(|o|ptr(vt,*o).is_some_and(|p|image_addr(base,p)&&executable(p))){
        skip("manager virtual registration methods");return false;
    }
    let Some(objects)=native_trophy::native_objects(base)else{skip("native textures unavailable");return false;};
    if TRIED.swap(true,O){return false;}
    match register_private(base,objects,&before){
        Ok(r)=>{
            let handle=r.handle;
            let root=r.root;
            if READY_BANK.set(r).is_err(){return false;}
            log(&format!("PAUSE06 R35 BANK READY bank={BANK:016x} handle={handle:08x} slot={} root={root:#x} keys=2 stock=46/46 unchanged",handle&MASK));
            true
        },
        Err(e)=>{log(&format!("PAUSE06 R35 BANK FAILED {e}; no custom widget binding; restart before retry"));false}
    }
}
