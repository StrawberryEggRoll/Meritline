// R48A: select the verified resolver shape on the pause UI thread.
static R48A_DIRECT:AtomicUsize=AtomicUsize::new(0);
unsafe fn r48a_install(base:usize)->bool{
    #[cfg(not(windows))]
    {
        if ORIGINAL_TEXT.load(O) != 0 { return true; }
        return install_text_hook(base);
    }
    #[cfg(windows)]
    {
        let site=base+0x375D280;
        let direct=R48A_DIRECT.load(O);
        if direct!=0{return direct==site && executable(site) && read::<5>(site)==Some(R48A_DIRECT_BYTES.get().copied().unwrap_or([0;5]));}
        if R47F_RELAY.load(O)!=0{return r47f_install(base);}
        let plugin=r48a_hook_owner(site).filter(|name|name.ends_with(".dll")||name.ends_with(".asi"));
        if (read::<12>(site)==Some(TEXT) && executable(site)) || plugin.is_some(){
            if !install_text_hook(base){return false;}
            let Some(bytes)=read::<5>(site) else{return false;};
            if bytes[0]!=0xe9{return false;}
            let _=R48A_DIRECT_BYTES.set(bytes);
            R48A_DIRECT.store(site,O);
            event(match plugin {
                Some(name)=>format!("PAUSE06 R48A CHAIN PASS; resolver shared with {name}"),
                None=>"PAUSE06 R48A DIRECT PASS; verified original resolver".to_string(),
            });
            return true;
        }
        r47f_install(base)
    }
}
static R48A_DIRECT_BYTES:std::sync::OnceLock<[u8;5]>=std::sync::OnceLock::new();
/// The module whose hook is already on the resolver, when it replaced only the first five bytes.
/// MinHook turns that jump into our original, so a lookup goes through Meritline, then the other
/// mod, then the game. The host's own hook (an .exe) is not shared here: see r47f_install.
#[cfg(windows)]
unsafe fn r48a_hook_owner(site:usize)->Option<String>{
    let bytes=read::<12>(site)?;
    if bytes[0]!=0xe9 || bytes[5..]!=TEXT[5..]{return None;}
    let handler=*native_trophy::mar52_chain(site)?.get(1..)?.last()?;
    images().into_iter().find(|m|handler>=m.base&&handler-m.base<m.size).map(|m|m.name)
}

#[cfg(all(test,windows))]
mod r48a_tests{
    use super::*;
    use crate::win::{wide,GetModuleHandleW,GetProcAddress};
    use std::ffi::CStr;
    #[link(name="kernel32")]
    extern "system" { fn VirtualAlloc(at:*mut c_void,size:usize,kind:u32,protect:u32)->*mut c_void; }
    type Lookup=unsafe extern "win64" fn(*mut c_void,u32,u32)->*const c_char;
    static NEXT:AtomicUsize=AtomicUsize::new(0);
    unsafe extern "win64" fn other_mod(ctx:*mut c_void,hash:u32,flag:u32)->*const c_char{
        if hash==7{return c"other mod".as_ptr();}
        std::mem::transmute::<usize,Lookup>(NEXT.load(O))(ctx,hash,flag)
    }
    unsafe fn put(at:usize,bytes:&[u8]){std::ptr::copy_nonoverlapping(bytes.as_ptr(),at as *mut u8,bytes.len());}
    unsafe fn put_jump(at:usize,to:usize){put(at,&[0xff,0x25,0,0,0,0]);put(at+6,&(to as u64).to_le_bytes());}
    /// A stand-in for the game's resolver: its real first bytes, then "return a fixed text".
    unsafe fn game_resolver(site:usize){
        put(site,&TEXT);
        put(site+12,&[0x48,0x8d,0x05,8,0,0,0, 0x48,0x83,0xc4,0x40, 0x5b,0x5f,0x5e,0xc3]);
        put(site+27,b"game\0");
    }
    /// Hooks it the way vise-mod-settings does: E9 to a nearby FF 25, then the handler.
    unsafe fn hook_like_a_plugin(site:usize,handler:usize){
        put(site+0x200,&TEXT[..7]);put_jump(site+0x207,site+7);NEXT.store(site+0x200,O);
        put_jump(site+0x100,handler);
        put(site,&[0xe9]);put(site+1,&(0x100i32-5).to_le_bytes());
    }
    unsafe fn look_up(site:usize,hash:u32)->&'static str{
        CStr::from_ptr(std::mem::transmute::<usize,Lookup>(site)(std::ptr::null_mut(),hash,0)).to_str().unwrap()
    }
    unsafe fn is_title(s:&str)->bool{!matches!(s,"game"|"other mod")&&!s.is_empty()}

    // One test: the hook state is shared by the whole process.
    #[test]fn resolver_is_shared_with_a_plugin_but_not_with_the_host(){unsafe{
        let page=VirtualAlloc(std::ptr::null_mut(),0x4000,0x3000,0x40) as usize;
        assert_ne!(page,0);
        let (hooked,clean,dll)=(page,page+0x1000,page+0x2000);
        let base=|site:usize|site-0x375D280;

        game_resolver(hooked);
        assert_eq!(r48a_hook_owner(hooked),None,"not hooked");
        hook_like_a_plugin(hooked,other_mod as *const () as usize);
        assert_eq!((look_up(hooked,7),look_up(hooked,1)),("other mod","game"));

        // The handler is in this test's .exe, as the host's own hook would be.
        let before=read::<12>(hooked);
        assert!(r48a_hook_owner(hooked).unwrap().ends_with(".exe"));
        assert!(!r48a_install(base(hooked)));
        assert_eq!(read::<12>(hooked),before,"a refused hook changes nothing");

        // The same hook in a .dll or .asi is one to share.
        game_resolver(dll);
        let k=GetModuleHandleW(wide("kernel32.dll").as_ptr());
        hook_like_a_plugin(dll,GetProcAddress(k,b"GetCurrentProcessId\0".as_ptr()) as usize);
        assert!(r48a_hook_owner(dll).unwrap().ends_with(".dll"));
        put(dll+7,&[0x90]);
        assert_eq!(r48a_hook_owner(dll),None,"more than the jump was changed");

        // All three answer once Meritline is on top.
        NEXT.store(hooked+0x200,O);
        assert!(install_text_hook(base(hooked)));
        assert!(is_title(look_up(hooked,ACH_LABEL)));
        assert_eq!((look_up(hooked,7),look_up(hooked,1)),("other mod","game"));
        // Taking it off gives the other mod its hook back.
        remove_text_hook(base(hooked));
        assert_eq!(read::<12>(hooked),before);
        assert_eq!((look_up(hooked,7),look_up(hooked,ACH_LABEL)),("other mod","game"));

        // Without another mod it still works as before, and notices when its hook is gone.
        game_resolver(clean);
        assert!(r48a_install(base(clean)));
        assert!(is_title(look_up(clean,ACH_LABEL)));
        assert_eq!(look_up(clean,1),"game");
        assert!(r48a_install(base(clean)),"already installed");
        remove_text_hook(base(clean));
        assert!(!r48a_install(base(clean)));
    }}
}
