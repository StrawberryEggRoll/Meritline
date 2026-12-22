// A51: observational pointer and object relationship checks. No new native calls.
fn mar51_classify(value:usize)-> &'static str {
    if value==0 {return "null";}
    if value<0x10000 || value>0x0000_7fff_ffff_ffff {return "not_user_pointer";}
    if read::<8>(value).is_none(){return "unreadable";}
    "readable_candidate"
}
fn mar51_field(owner:&str,kind:&str,address:usize,off:usize){
    let value=ptr(address,off);
    let class=value.map(mar51_classify).unwrap_or("field_unreadable");
    log(&format!("PAUSE06 MAR3 A51 owner={owner} kind={kind} offset={off:#x} raw={value:?} class={class} ownership=unverified"));
}
unsafe fn mar51_stock(base:usize){
    static DONE:AtomicBool=AtomicBool::new(false);
    if DONE.load(O){return;}
    let Some(stock)=stock_snapshot(base) else{return;};
    let Some((owner,_))=mar50_candidate(base) else{return;};
    if DONE.swap(true,O){return;}
    let mut readable=0;let mut linked=0;let mut guests=0;
    for (i,&object) in stock.objects.iter().enumerate(){
        if ptr(object,0x20).map(mar51_classify)==Some("readable_candidate"){readable+=1;}
        if let Some(view)=object.checked_add(0x50){
            if ptr(view,8)==Some(object){linked+=1;}
            if ptr(view,0x18)==Some(stock.guests[i]){guests+=1;}
            if i==0 || stock.keys[i]==0x8803478e {
                for off in [0x20,0x28,0x30]{mar51_field(&owner,"stock_object",object,off);}
                for off in [0,8,0x10,0x18,0x20]{mar51_field(&owner,"stock_view",view,off);}
            }
        }
    }
    log(&format!("PAUSE06 MAR3 A51 owner={owner} stock={} readable_resource_candidates={readable} inline_view_backlinks={linked} inline_guest_matches={guests} stable={} factory_observation=not_installed abi=unverified release=unobserved authorization=unchanged",stock.objects.len(),stock_snapshot(base).as_ref()==Some(&stock)));
}
unsafe fn mar51_return(base:usize,name:&str,object:usize,view:usize,guest:usize){
    let owner=mar50_candidate(base).map(|c|c.0).unwrap_or_else(||"unknown".to_string());
    for off in [0x20,0x28,0x30]{mar51_field(&owner,name,object,off);}
    for off in [0,8,0x10,0x18,0x20]{mar51_field(&owner,&format!("{name}_view"),view,off);}
    log(&format!("PAUSE06 MAR3 A51 owner={owner} returned={name} view_link={} backlink={} guest_link={} guest_tag={} resource_ownership=unverified release=unobserved authorization=existing_profile",ptr(object,0x28)==Some(view),ptr(view,8)==Some(object),ptr(view,0x18)==Some(guest),read::<4>(guest)==Some(*b"vVIE")));
}
