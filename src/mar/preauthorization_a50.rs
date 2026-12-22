// A50: read-only candidate discovery; never promotes an unknown ABI.
unsafe fn mar50_candidate(base:usize) -> Option<(String,Vec<usize>)> {
    let device=ptr(base,0x8759D00)?;
    let vt=ptr(device,0)?;
    let first=ptr(vt,0x18)?;
    let host=images().into_iter().find(|m|clancy_owned(m,first,24))?;
    let mut slots=Vec::new();
    for off in [0x18,0x80,0x88,0x90,0xa0,0xa8,0x230,0x238] {
        let f=ptr(vt,off)?;
        if !clancy_owned(&host,f,24)||slots.contains(&f){return None;}
        slots.push(f);
    }
    let placed=ptr(base,0x75DF048)?;
    let f=ptr(ptr(placed,0)?,0x428)?;
    if !clancy_owned(&host,f,24)||slots.contains(&f){return None;}
    slots.push(f);
    let site=base.checked_add(VIEW_WRITE)?;
    let patch=read::<6>(site)?;
    if !executable(site)||patch[0]!=0xe9||patch[5]!=0xcc{return None;}
    let relay=site.checked_add(5)?.checked_add_signed(i32::from_le_bytes(patch[1..5].try_into().ok()?) as isize)?;
    if !executable(relay)||read::<6>(relay)!=Some([0xff,0x25,0,0,0,0]){return None;}
    let dest=u64::from_le_bytes(read::<8>(relay.checked_add(6)?)?) as usize;
    if !clancy_owned(&host,dest,128)||slots.contains(&dest){return None;}
    slots.extend([site,relay,dest]);
    Some((host.name.to_string(),slots))
}
unsafe fn mar50_probe(base:usize){
    static DONE:AtomicBool=AtomicBool::new(false);
    if DONE.load(O){return;}
    let Some(stock)=stock_snapshot(base) else{return;};
    let mut matched=0;
    for (i,key) in stock.keys.iter().enumerate(){
        let object=stock.objects[i];
        let (w,h,fmt)=if *key==0x8803478e {(260,256,98)} else {(64,64,77)};
        if half(object,0x38)==Some(w)&&half(object,0x3a)==Some(h)&&read::<1>(object+0x3f)==Some([fmt])&&half(object,0x46)==Some(1)&&ptr(object,0x20).is_some()&&guest_view_valid(stock.view_base,stock.guests[i]){matched+=1;}
    }
    let candidate=mar50_candidate(base);
    let stable=candidate.is_some()&&mar50_candidate(base)==candidate&&stock_snapshot(base).as_ref()==Some(&stock);
    if DONE.swap(true,O){return;}
    let owner=candidate.as_ref().map(|c|c.0.as_str()).unwrap_or("unknown");
    log(&format!("PAUSE06 MAR3 A50 owner={owner} stock={matched} candidate={} snapshot_stable={stable} abi=unverified lifetime=unverified dynamic_authorization=denied",candidate.is_some()));
    if let Some((_,slots))=&candidate {for (role,address) in ["0x18","0x80","0x88","0x90","0xa0","0xa8","0x230","0x238","0x428","site","relay","bridge"].iter().zip(slots){log(&format!("PAUSE06 MAR3 A50 owner={owner} role={role} address={address:#x}"));}}
}
