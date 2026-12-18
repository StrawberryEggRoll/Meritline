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
    let device=ptr(base,0x8759D00).ok_or("MAR guest device")?;
    let vt=ptr(device,0).ok_or("MAR guest vtable")?;
    let f=ptr(vt,0x18).ok_or("MAR guest slot")?;
    let host=images().into_iter().find(|m|clancy_owned(m,f,24)).ok_or("MAR graphics owner missing")?;
    log(&format!("PAUSE06 MAR R48F owner={}",host.name));
    let a=clancy_profile(base,&host);
    if a.is_ok(){log("PAUSE06 MAR R48F profile=family1 PASS");return Ok(());}
    let b=larp_profile(base,&host);
    if b.is_ok(){log("PAUSE06 MAR R48F profile=family2 PASS");return Ok(());}
    let c=vodka_adaptive_profile(base,&host);
    if c.is_ok(){log("PAUSE06 MAR R48F profile=family3 PASS");return Ok(());}
    log(&format!("PAUSE06 MAR R48F blocked family1={a:?} family2={b:?} family3={c:?}"));
    Err("MAR no verified graphics profile")
}
