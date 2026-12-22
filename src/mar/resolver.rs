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
        if read::<12>(site)==Some(TEXT) && executable(site){
            if !install_text_hook(base){return false;}
            let Some(bytes)=read::<5>(site) else{return false;};
            if bytes[0]!=0xe9{return false;}
            let _=R48A_DIRECT_BYTES.set(bytes);
            R48A_DIRECT.store(site,O);
            event("PAUSE06 R48A DIRECT PASS; verified original resolver".to_string());
            return true;
        }
        r47f_install(base)
    }
}
static R48A_DIRECT_BYTES:std::sync::OnceLock<[u8;5]>=std::sync::OnceLock::new();
