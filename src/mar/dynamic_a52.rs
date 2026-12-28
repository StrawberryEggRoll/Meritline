// A52.1: bounded read-only discovery. No native resource calls or hooks.
fn mar52_rel32(ip:usize,b:[u8;5])->Option<usize>{
    if b[0]!=0xe9{return None;}
    ip.checked_add(5)?.checked_add_signed(i32::from_le_bytes(b[1..5].try_into().ok()?) as isize)
}
fn mar602_call_rel32(ip:usize,b:[u8;5])->Option<usize>{
    if b[0]!=0xe8{return None;}
    ip.checked_add(5)?.checked_add_signed(i32::from_le_bytes(b[1..5].try_into().ok()?) as isize)
}
pub(super) unsafe fn mar52_chain(start:usize)->Option<Vec<usize>>{
    let mut chain=vec![start];
    for _ in 0..8 {
        let p=*chain.last()?;
        if !executable(p){return None;}
        let b=read::<6>(p)?;
        let next=if b[0]==0xe9 {mar52_rel32(p,b[..5].try_into().ok()?)?}
        else if b[..2]==[0xff,0x25] {
            let slot=p.checked_add(6)?.checked_add_signed(i32::from_le_bytes(b[2..6].try_into().ok()?) as isize)?;
            u64::from_le_bytes(read::<8>(slot)?) as usize
        } else {return Some(chain);};
        if chain.contains(&next){return None;} chain.push(next);
    } None
}
unsafe fn mar52_extent(host:&Image,p:usize)->Option<Vec<u8>>{
    let mut image=0u64;
    let e=mar_r49b_lookup(p as u64,&mut image,core::ptr::null_mut());
    if e.is_null()||image!=host.base as u64{return None;}
    let r=read::<12>(e as usize)?;
    let a=u32::from_le_bytes(r[..4].try_into().ok()?) as usize;
    let b=u32::from_le_bytes(r[4..8].try_into().ok()?) as usize;
    let n=b.checked_sub(a)?;
    if host.base.checked_add(a)!=Some(p)||n==0||n>16384||!clancy_owned(host,p,n){return None;}
    // One bounded read instead of a syscall for each byte of the function.
    let mut bytes=vec![0u8;n];
    #[cfg(windows)]
    {
        let mut got=0usize;
        let ok=ReadProcessMemory(GetCurrentProcess(),p as *const c_void,bytes.as_mut_ptr().cast(),n,&mut got);
        (ok!=0 && got==n).then_some(bytes)
    }
    #[cfg(not(windows))]
    {
        crate::linux_runtime::platform_read(p,&mut bytes).then_some(bytes)
    }
}
// Follow direct calls from the stock deleting destructor, not a release RVA.
unsafe fn mar52_release(guest:&Image,host:&Image,root:usize)->Vec<Vec<usize>>{
    let mut pending=vec![(root,0usize)];let mut seen=Vec::new();let mut found=Vec::new();
    while let Some((p,depth))=pending.pop(){
        if depth>3||seen.len()>=48||seen.contains(&p){continue;}seen.push(p);
        let Some(chain)=mar52_chain(p) else{continue;};
        let Some(&end)=chain.last() else{continue;};
        if clancy_owned(host,end,1){if chain.len()>1&&!found.contains(&chain){found.push(chain);}continue;}
        if !clancy_owned(guest,end,1){continue;}
        let Some(bytes)=mar52_extent(guest,end) else{continue;};
        let mut d=Decoder::with_ip(64,&bytes,end as u64,DecoderOptions::NONE);
        while d.can_decode(){let i=d.decode();if i.is_invalid(){break;}
            if i.flow_control()==FlowControl::Call {pending.push((i.near_branch_target() as usize,depth+1));}
        }
    } found
}
unsafe fn mar52_probe(base:usize){
    static DONE:AtomicBool=AtomicBool::new(false);
    if DONE.load(O){return;}
    let Some(stock)=stock_snapshot(base) else{return;};
    let Some((owner,slots))=mar50_candidate(base) else{return;};
    let Some(&create)=slots.last() else{return;};
    let imgs=images();
    let Some(host)=imgs.iter().find(|m|clancy_owned(m,create,1)) else{return;};
    let Some(guest)=imgs.iter().find(|m|m.base==base) else{return;};
    if DONE.swap(true,O){return;}
    let creation=mar52_chain(slots[9]);
    let extent=mar52_extent(host,create).map(|b|b.len());
    let mut valid=0;
    for (&o,&g) in stock.objects.iter().zip(&stock.guests){
        if o.checked_add(0x50).is_some_and(|v|ptr(v,8)==Some(o)&&ptr(v,0x18)==Some(g))&&guest_view_valid(stock.view_base,g){valid+=1;}
    }
    let root=stock.objects.first().and_then(|&o|ptr(o,0)).and_then(|v|ptr(v,0));
    let candidates=root.map(|r|mar52_release(guest,host,r)).unwrap_or_default();
    for c in &candidates {let end=*c.last().unwrap();log(&format!("PAUSE06 MAR3 A52 release_candidate chain={c:x?} host_rva={:#x} unwind_extent={:?} role=unverified",end-host.base,mar52_extent(host,end).map(|b|b.len())));}
    log(&format!("PAUSE06 MAR3 A52 owner={owner} creation_chain={creation:x?} creation_extent={extent:?} stock_links={valid}/{} release_candidates={} stable={} lifetime=unobserved abi=unverified dynamic_authorization=denied",stock.objects.len(),candidates.len(),stock_snapshot(base).as_ref()==Some(&stock)));
}
#[cfg(test)]
#[test]
fn mar52_relative_jump(){assert_eq!(mar52_rel32(0x1000,[0xe9,0xfb,0xff,0xff,0xff]),Some(0x1000));assert_eq!(mar52_rel32(0x1000,[0x90,0,0,0,0]),None);}

// A52 P2a: passive temporal evidence, not a call interceptor.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Mar52Sample { object:usize, view:usize, guest:usize, resource:usize, refs:u16, tag:[u8;4] }
#[derive(Default)]
struct Mar52History { last:Option<Vec<Mar52Sample>>, samples:u64, gaps:u64, changes:u64, last_tick:Option<std::time::Instant> }
static MAR52_HISTORY:OnceLock<Mutex<Mar52History>>=OnceLock::new();
fn mar52_sample(base:usize)->Option<Vec<Mar52Sample>> {
    let stock=stock_snapshot(base)?;
    let mut rows=Vec::with_capacity(stock.objects.len());
    for (&object,&guest) in stock.objects.iter().zip(&stock.guests) {
        let view=ptr(object,0x28)?;
        if object.checked_add(0x50)!=Some(view)||ptr(view,8)!=Some(object)||ptr(view,0x18)!=Some(guest){return None;}
        let tag=read::<4>(guest)?;
        if tag!=*b"vVIE" {return None;}
        rows.push(Mar52Sample{object,view,guest,resource:ptr(object,0x20)?,refs:half(object,0x46)?,tag});
    }
    if stock_snapshot(base).as_ref()!=Some(&stock){return None;}
    // Recheck all sampled fields before accepting a snapshot.
    for r in &rows {
        if ptr(r.object,0x28)!=Some(r.view)||ptr(r.view,8)!=Some(r.object)||ptr(r.view,0x18)!=Some(r.guest)||ptr(r.object,0x20)!=Some(r.resource)||half(r.object,0x46)!=Some(r.refs)||read::<4>(r.guest)!=Some(r.tag){return None;}
    }
    Some(rows)
}
fn mar52_temporal(base:usize){
    let Ok(mut h)=MAR52_HISTORY.get_or_init(||Mutex::new(Mar52History::default())).try_lock() else{return;};
    let now=std::time::Instant::now();
    if h.last_tick.is_some_and(|t|now.duration_since(t)<std::time::Duration::from_millis(500)){return;}
    h.last_tick=Some(now);
    let Some(rows)=mar52_sample(base) else {
        h.gaps+=1; h.last=None;
        if h.gaps==1||h.gaps%20==0 {log(&format!("PAUSE06 MAR3 A52P2 gap={} reason=stock_unavailable_or_changed lifetime=unobserved",h.gaps));}
        return;
    };
    h.samples+=1;
    let mut changed=0;
    if let Some(prev)=&h.last {
        for (i,(a,b)) in prev.iter().zip(&rows).enumerate(){
            if a!=b {changed+=1;log(&format!("PAUSE06 MAR3 A52P2 transition row={} object_changed={} view_changed={} guest_changed={} resource_changed={} refs_before={} refs_after={} classification=sample_difference_only",i,a.object!=b.object,a.view!=b.view,a.guest!=b.guest,a.resource!=b.resource,a.refs,b.refs));}
        }
    }
    h.changes+=changed;
    log(&format!("PAUSE06 MAR3 A52P2 sample={} links={} changed={} total_changes={} gaps={} baseline={} lifetime=unobserved abi=unverified dynamic_authorization=denied",h.samples,rows.len(),changed,h.changes,h.gaps,h.last.is_none()));
    h.last=Some(rows);
}

// P2b passive precursor: distinguish null fields from readable candidates.
#[derive(Default)]
struct Mar52bHistory {
    last: Option<Vec<Mar52Sample>>,
    tick: Option<std::time::Instant>,
    samples: u64,
}
static MAR52B: OnceLock<Mutex<Mar52bHistory>> = OnceLock::new();
fn mar52b_observe(base: usize) {
    static START: AtomicBool = AtomicBool::new(false);
    if !START.swap(true,O) {
        log("PAUSE06 MAR3 A52P2B build=20261219-a54-stock-generations mode=read_only call_observer=not_installed authorization=unchanged");
    }
    let Ok(mut h)=MAR52B.get_or_init(||Mutex::new(Mar52bHistory::default())).try_lock() else{return;};
    let now=std::time::Instant::now();
    if h.tick.is_some_and(|t|now.duration_since(t)<std::time::Duration::from_millis(500)){return;}
    h.tick=Some(now);
    let Some(rows)=mar52_sample(base) else {
        if let Ok(mut last)=MAR521_LAST.get_or_init(||Mutex::new(None)).try_lock(){*last=None;}
        mar54_reset();
        if h.last.take().is_some(){log("PAUSE06 MAR3 A52P2B gap baseline_reset=true lifetime=unobserved");}
        return;
    };
    let mut null=0; let mut readable=0; let mut other=0;
    let mut replaced=0; let mut guest_only=0; let mut resource_changed=0;
    for (i,r) in rows.iter().enumerate(){
        match mar51_classify(r.resource) {
            "null"=>null+=1, "readable_candidate"=>readable+=1, _=>other+=1,
        }
        if let Some(p)=h.last.as_ref().and_then(|v|v.get(i)){
            if p.object!=r.object || p.view!=r.view {replaced+=1;}
            else if p.guest!=r.guest {guest_only+=1;}
            if p.resource!=r.resource {resource_changed+=1;}
        }
    }
    mar54_observe(base,&rows, h.samples+1);
    h.samples+=1;
    log(&format!("PAUSE06 MAR3 A52P2B sample={} links={} null={} readable_candidate={} other={} object_or_view_changed={} guest_only={} resource_changed={} baseline={} call_observer=not_installed lifetime=unobserved abi=unverified dynamic_authorization=denied",h.samples,rows.len(),null,readable,other,replaced,guest_only,resource_changed,h.last.is_none()));
    h.last=Some(rows);
}

// Bounded candidate inventory; never invoke or retain a native resource.
fn mar52_live2_links(rows: &[Mar52Sample], sample: u64) {
    for (kind, offset) in [("object",0x20usize),("object",0x30),("view",0x20),("guest",0x08),("guest",0x10),("guest",0x18)] {
        let mut null=0; let mut readable=0; let mut other=0; let mut unavailable=0; let mut unstable=0;
        let mut unique=std::collections::BTreeSet::new();
        for r in rows {
            let base=match kind {"object"=>r.object,"view"=>r.view,_=>r.guest};
            let Some(v)=ptr(base,offset) else {unavailable+=1;continue;};
            let class=mar51_classify(v);
            if ptr(r.object,0x28)!=Some(r.view)||ptr(r.view,0x18)!=Some(r.guest)||ptr(base,offset)!=Some(v){unstable+=1;continue;}
            match class {"null"=>null+=1,"readable_candidate"=>{readable+=1;unique.insert(v);},_=>other+=1}
        }
        log(&format!("PAUSE06 MAR3 A52LIVE2 sample={sample} source={kind} offset={offset:#x} null={null} readable={readable} distinct={} other={other} unavailable={unavailable} unstable={unstable} role=unverified",unique.len()));
    }
}

// Read-only bounded layout inventory. A readable field is not ownership proof.
#[derive(Clone, PartialEq, Eq)]
struct Mar521Row { object:usize, view:usize, guest:usize, candidate:usize, words:[usize;8] }
static MAR521_LAST: OnceLock<Mutex<Option<Vec<Mar521Row>>>> = OnceLock::new();
fn mar521_layout(rows:&[Mar52Sample], sample:u64) {
    let Ok(mut last)=MAR521_LAST.get_or_init(||Mutex::new(None)).try_lock() else{return;};
    let mut current=Vec::new();
    for r in rows {
        let Some(candidate)=ptr(r.object,0x30) else{break;};
        if mar51_classify(candidate)!="readable_candidate" {break;}
        let Some(bytes)=read::<64>(candidate) else{break;};
        let mut words=[0usize;8];
        for (i,w) in words.iter_mut().enumerate(){*w=u64::from_le_bytes(bytes[i*8..i*8+8].try_into().unwrap()) as usize;}
        if ptr(r.object,0x30)!=Some(candidate)||ptr(r.object,0x28)!=Some(r.view)||ptr(r.view,8)!=Some(r.object)||ptr(r.view,0x18)!=Some(r.guest)||read::<64>(candidate)!=Some(bytes){break;}
        current.push(Mar521Row{object:r.object,view:r.view,guest:r.guest,candidate,words});
    }
    if current.len()!=rows.len() || current.is_empty() {
        log(&format!("PAUSE06 MAR3 A52LIVE21 sample={sample} accepted={} baseline_reset=true role=unverified",current.len()));
        *last=None; return;
    }
    for i in 0..8 {
        let mut null=0;let mut readable=0;let mut other=0;let mut object=0;let mut view=0;let mut guest=0;let mut self_link=0;
        let mut unique=std::collections::BTreeSet::new();
        for r in &current {
            let v=r.words[i];
            match mar51_classify(v){"null"=>null+=1,"readable_candidate"=>{readable+=1;unique.insert(v);},_=>other+=1}
            if v==r.object{object+=1;} if v==r.view{view+=1;} if v==r.guest{guest+=1;} if v==r.candidate{self_link+=1;}
        }
        log(&format!("PAUSE06 MAR3 A52LIVE21 sample={sample} offset={:#x} null={null} readable={readable} distinct={} other={other} object_links={object} view_links={view} guest_links={guest} self_links={self_link} role=unverified",i*8,unique.len()));
    }
    let mut candidate_changed=0;let mut words_changed=0;let mut same_candidate_words_changed=0;
    if let Some(prev)=last.as_ref(){for (a,b) in prev.iter().zip(&current){if a.candidate!=b.candidate{candidate_changed+=1;} if a.words!=b.words{words_changed+=1;if a.candidate==b.candidate{same_candidate_words_changed+=1;}}}}
    log(&format!("PAUSE06 MAR3 A52LIVE21 sample={sample} accepted={} candidate_changed={candidate_changed} words_changed={words_changed} same_candidate_words_changed={same_candidate_words_changed} baseline={} lifetime=unobserved abi=unverified dynamic_authorization=denied",current.len(),last.is_none()));
    *last=Some(current);
}

// A54: sample generations only. No claim of allocation identity or call observation.
#[derive(Default)]
struct Mar54History { previous: Vec<(usize,usize,usize,u64)>, next:u64 }
static MAR54: OnceLock<Mutex<Mar54History>> = OnceLock::new();
fn mar54_reset(){
    if let Ok(mut h)=MAR54.get_or_init(||Mutex::new(Mar54History::default())).try_lock(){h.previous.clear();}
}
fn mar54_observe(base:usize, rows:&[Mar52Sample], sample:u64){
    let Ok(mut h)=MAR54.get_or_init(||Mutex::new(Mar54History::default())).try_lock() else{return;};
    let mut current=Vec::with_capacity(rows.len());
    let mut guests=std::collections::BTreeSet::new();
    let mut views=std::collections::BTreeSet::new();
    for r in rows {
        if !guests.insert(r.guest)||!views.insert(r.view)||ptr(r.object,0x28)!=Some(r.view)||ptr(r.view,8)!=Some(r.object)||ptr(r.view,0x18)!=Some(r.guest)||read::<4>(r.guest)!=Some(*b"vVIE") {
            h.previous.clear();log("PAUSE06 MAR3 A54 gap unstable_or_shared=true authorization=denied");return;
        }
    }
    let baseline=h.previous.is_empty();
    let mut unchanged=0;let mut new=0;let mut moved=0;
    for r in rows {
        let prior=h.previous.iter().find(|p|p.0==r.object&&p.1==r.view&&p.2==r.guest).map(|p|p.3);
        let generation=if let Some(g)=prior{unchanged+=1;g}else{
            new+=1;if h.previous.iter().any(|p|p.2==r.guest){moved+=1;}
            h.next=h.next.saturating_add(1);h.next
        };
        current.push((r.object,r.view,r.guest,generation));
    }
    let disappeared=h.previous.iter().filter(|p|!current.iter().any(|c|c.3==p.3)).count();
    log(&format!("PAUSE06 MAR3 A54 sample={sample} stock={} baseline={baseline} unchanged={unchanged} new_observed={new} disappeared={disappeared} guest_reassociated={moved} generation_total={} mode=sample_only call_observer=not_installed allocation_release=unverified dynamic_authorization=denied",rows.len(),h.next));
    h.previous=current;
    // Run once on a validated stock sample, not on every frame.
    unsafe { mar55_probe(base,rows); mar56_probe(base,rows); }
}

// A55: bounded direct-call graph, no native invocation. Guest factory seed is legacy.
unsafe fn mar55_probe(base:usize, rows:&[Mar52Sample]) {
    static DONE:AtomicBool=AtomicBool::new(false);
    if DONE.load(O)||rows.is_empty(){return;}
    let Some(stock)=stock_snapshot(base) else{return;};
    let Some((owner,slots))=mar50_candidate(base) else{return;};
    let Some(&target)=slots.last() else{return;};
    let imgs=images();
    let Some(guest)=imgs.iter().find(|m|m.base==base) else{return;};
    let Some(host)=imgs.iter().find(|m|clancy_owned(m,target,1)) else{return;};
    let Some(seed)=base.checked_add(FACTORY) else{return;};
    let Some(chain)=mar52_chain(seed) else{return;};
    let Some(&root)=chain.last() else{return;};
    if !clancy_owned(guest,root,1){return;}
    if DONE.swap(true,O){return;}
    let mut pending=std::collections::VecDeque::new();
    pending.push_back((root,vec![root]));
    let mut seen=std::collections::BTreeSet::new();
    let mut found=None;let mut unresolved=0usize;let mut truncated=false;
    while let Some((p,path))=pending.pop_front(){
        if seen.len()>=128{truncated=true;break;}
        if !seen.insert(p){continue;}
        let Some(bytes)=mar52_extent(guest,p) else{unresolved+=1;continue;};
        let mut d=Decoder::with_ip(64,&bytes,p as u64,DecoderOptions::NONE);
        while d.can_decode(){
            let i=d.decode();if i.is_invalid(){unresolved+=1;break;}
            if i.flow_control()!=FlowControl::Call{continue;}
            let dest=i.near_branch_target() as usize;
            let Some(c)=mar52_chain(dest) else{unresolved+=1;continue;};
            let Some(&end)=c.last() else{continue;};
            let mut next=path.clone();next.push(end);
            if end==target{found=Some(next);break;}
            if clancy_owned(guest,end,1)&&!seen.contains(&end){
                if path.len()<6&&pending.len()<256{pending.push_back((end,next));}else{truncated=true;}
            }
        }
        if found.is_some(){break;}
    }
    let stable=stock_snapshot(base).as_ref()==Some(&stock)&&mar50_candidate(base)==Some((owner.clone(),slots));
    let bridge_extent=mar52_extent(host,target).map(|b|b.len());
    let mut matching=0;
    for (i,r) in rows.iter().enumerate(){
        if stock.objects.get(i)==Some(&r.object)&&stock.guests.get(i)==Some(&r.guest)&&ptr(r.view,8)==Some(r.object)&&ptr(r.view,0x18)==Some(r.guest){matching+=1;}
    }
    log(&format!("PAUSE06 MAR3 A55 owner={owner} factory_seed=legacy_guest root={root:#x} bridge={target:#x} bridge_extent={bridge_extent:?} stock_links={matching} stable={stable} direct_path={found:x?} visited={} unresolved={unresolved} truncated={truncated} abi=unverified dynamic_authorization=denied",seen.len()));
}


// A56: reverse direct-call references to the already discovered bridge chain.
// No FACTORY seed, no native invocation. Existing bridge/stock seeds remain.
unsafe fn mar56_probe(base:usize,rows:&[Mar52Sample]) {
    static DONE:AtomicBool=AtomicBool::new(false);
    if DONE.load(O)||rows.is_empty(){return;}
    let Some((owner,slots))=mar50_candidate(base) else{return;};
    if slots.len()!=12{return;}
    let Some(guest)=images().into_iter().find(|m|m.base==base) else{return;};
    if guest.size==0||guest.size>512*1024*1024{return;}
    if DONE.swap(true,O){return;}
    let targets=[slots[9],slots[10],slots[11]];
    let size=guest.size;
    let start=std::time::Instant::now();
    let mut candidates=std::collections::BTreeSet::new();
    let mut refs=0usize;let mut pages=0usize;let mut unreadable=0usize;let mut truncated=false;
    // Scan page-aligned chunks with four-byte overlap, only executable pages.
    for off in (0..size).step_by(4096) {
        if start.elapsed()>std::time::Duration::from_secs(8)||refs>=512{truncated=true;break;}
        let Some(p)=base.checked_add(off) else{truncated=true;break;};
        if !executable(p){continue;}
        pages+=1;
        let Some(bytes)=read::<4096>(p) else{unreadable+=1;continue;};
        let tail=if size-off>4096 {read::<4>(p+4096)}else{None};
        for j in 0..4096.min(size-off) {
            if bytes[j]!=0xe8||j+5>size-off{continue;}
            let mut rel=[0u8;4];let mut valid=true;
            for k in 0..4 {let n=j+1+k; if n<4096{rel[k]=bytes[n];}else if let Some(t)=tail{rel[k]=t[n-4096];}else{valid=false;break;}}
            if !valid{continue;}
            let ip=p+j;
            let Some(dest)=ip.checked_add(5).and_then(|v|v.checked_add_signed(i32::from_le_bytes(rel) as isize)) else{continue;};
            if !targets.contains(&dest){continue;}
            refs+=1;
            let mut image=0u64;
            let e=mar_r49b_lookup(ip as u64,&mut image,core::ptr::null_mut());
            if e.is_null()||image!=base as u64{continue;}
            let Some(entry)=read::<12>(e as usize) else{continue;};
            let rva=u32::from_le_bytes(entry[..4].try_into().unwrap()) as usize;
            let Some(root)=base.checked_add(rva) else{continue;};
            let Some(body)=mar52_extent(&guest,root) else{continue;};
            let mut d=Decoder::with_ip(64,&body,root as u64,DecoderOptions::NONE);
            while d.can_decode(){
                let i=d.decode();if i.is_invalid()||i.ip()>ip as u64{break;}
                if i.ip()!=ip as u64{continue;}
                if i.flow_control()==FlowControl::Call&&i.near_branch_target()==dest as u64&&mar52_chain(dest).and_then(|c|c.last().copied())==Some(targets[2]) {
                    let before=ip.checked_sub(4).and_then(|a|read::<4>(a))==Some([0x48,0x8b,0x4e,0x28]);
                    let after=read::<2>(ip+5)==Some([0x84,0xc0]);
                    candidates.insert((root,ip,before,after));
                }break;
            }
        }
    }
    let bridge_stable=mar50_candidate(base)==Some((owner.clone(),slots));
    let stock_stable=mar52_sample(base).as_deref()==Some(rows);

    for (root,call,view_arg,al_test) in &candidates {
        log(&format!("PAUSE06 MAR3 A56 candidate={root:#x} call={call:#x} view_arg_pattern={view_arg} al_test_pattern={al_test} role=unverified"));
    }
    let mut strong=0usize;
    let mut selected=None;
    for &(root,call,view_arg,al_test) in &candidates {
        if !view_arg || !al_test {continue;}
        let Some(body)=mar52_extent(&guest,root) else{continue;};
        let Some(off)=call.checked_sub(root) else{continue;};
        // Observed A52 caller contract: R8 stack descriptor, RDX object,
        // view initialization, RCX view, AL test, failure branch and object return.
        let pre:[u8;28]=[0x4c,0x8d,0x44,0x24,0x44,0x48,0x89,0xf2,0x88,0x48,0x10,0xc7,0x40,0x12,0xff,0xff,0xff,0xff,0x66,0xc7,0x40,0x16,0xff,0xff,0x48,0x8b,0x4e,0x28];
        let args=off.checked_sub(pre.len()).and_then(|a|body.get(a..off))==Some(pre.as_slice());
        let post=off.checked_add(5).and_then(|a|body.get(a..a+20));
        let result=post.map_or(false,|b|b[..10]==[0x84,0xc0,0x75,0x0d,0xcc,0xeb,0x0a,0x48,0x89,0xf1] && b[10]==0xe8 && b[15..20]==[0x31,0xf6,0x48,0x89,0xf0]);
        let mut boundaries=std::collections::BTreeSet::new();
        let mut decoder=Decoder::with_ip(64,&body,root as u64,DecoderOptions::NONE);
        while decoder.can_decode(){let i=decoder.decode();if i.is_invalid(){break;} boundaries.insert(i.ip() as usize);if i.ip() as usize>=call+22{break;}}
        let aligned=off>=28 && [call-28,call-23,call-20,call-17,call-10,call-4,call,call+5,call+7,call+9,call+10,call+12,call+15,call+20,call+22].iter().all(|a|boundaries.contains(a));
        let matched=args&&result&&aligned;
        if matched{strong+=1;selected=Some(root);}
        log(&format!("PAUSE06 MAR3 A57 candidate={root:#x} call={call:#x} args_contract={args} return_contract={result} instruction_boundaries={aligned} semantic_match={matched} role=unverified"));
    }
    let stable=bridge_stable&&stock_stable&&!truncated&&unreadable==0;
    if strong==1 && stable { if let Some(root)=selected { mar58_contract(base,&guest,root,rows); } }
    log(&format!("PAUSE06 MAR3 A57 semantic_matches={strong} unique={} stable={stable} abi=unverified dynamic_authorization=denied",strong==1&&stable));
    log(&format!("PAUSE06 MAR3 A56 owner={owner} factory_seed=reverse_bridge_xref candidates={} raw_refs={refs} executable_pages={pages} unreadable_pages={unreadable} truncated={truncated} bridge_stable={bridge_stable} stock_stable={stock_stable} elapsed_ms={} abi=unverified dynamic_authorization=denied",candidates.len(),start.elapsed().as_millis()));
}

unsafe fn mar731_scan_budget(base:usize,rows:Option<&[Mar52Sample]>,expected_root:Option<usize>,expected_entry:Option<usize>,hints:Option<[usize;3]>,budget_secs:u64)->Option<([usize;3],usize)> {
    let (owner,slots)=mar50_candidate(base)?;
    if slots.len()!=12{return None;}
    let targets=[slots[9],slots[10],slots[11]];
    let guest=images().into_iter().find(|m|m.base==base)?;
    if guest.size==0||guest.size>512*1024*1024{return None;}
    let size=guest.size;
    let start=std::time::Instant::now();
    let mut candidates=std::collections::BTreeSet::new();
    let mut refs=0usize;let mut pages=0usize;let mut unreadable=0usize;let mut truncated=false;
    // Scan page-aligned chunks with four-byte overlap, only executable pages.
    for off in (0..size).step_by(4096).filter(|off|hints.map_or(true,|h|*off==h[0])) {
        if start.elapsed()>std::time::Duration::from_secs(budget_secs)||refs>=512{truncated=true;break;}
        let Some(p)=base.checked_add(off) else{truncated=true;break;};
        if !executable(p){continue;}
        pages+=1;
        let Some(bytes)=read::<4096>(p) else{unreadable+=1;continue;};
        let tail=if size-off>4096 {read::<4>(p+4096)}else{None};
        for j in 0..4096.min(size-off) {
            if bytes[j]!=0xe8||j+5>size-off{continue;}
            let mut rel=[0u8;4];let mut valid=true;
            for k in 0..4 {let n=j+1+k; if n<4096{rel[k]=bytes[n];}else if let Some(t)=tail{rel[k]=t[n-4096];}else{valid=false;break;}}
            if !valid{continue;}
            let ip=p+j;
            let Some(dest)=ip.checked_add(5).and_then(|v|v.checked_add_signed(i32::from_le_bytes(rel) as isize)) else{continue;};
            if !targets.contains(&dest){continue;}
            refs+=1;
            let mut image=0u64;
            let e=mar_r49b_lookup(ip as u64,&mut image,core::ptr::null_mut());
            if e.is_null()||image!=base as u64{continue;}
            let Some(entry)=read::<12>(e as usize) else{continue;};
            let rva=u32::from_le_bytes(entry[..4].try_into().unwrap()) as usize;
            let Some(root)=base.checked_add(rva) else{continue;};
            let Some(body)=mar52_extent(&guest,root) else{continue;};
            let mut d=Decoder::with_ip(64,&body,root as u64,DecoderOptions::NONE);
            while d.can_decode(){
                let i=d.decode();if i.is_invalid()||i.ip()>ip as u64{break;}
                if i.ip()!=ip as u64{continue;}
                if i.flow_control()==FlowControl::Call&&i.near_branch_target()==dest as u64&&mar52_chain(dest).and_then(|c|c.last().copied())==Some(targets[2]) {
                    let before=ip.checked_sub(4).and_then(|a|read::<4>(a))==Some([0x48,0x8b,0x4e,0x28]);
                    let after=read::<2>(ip+5)==Some([0x84,0xc0]);
                    candidates.insert((root,ip,before,after));
                }break;
            }
        }
    }
    let bridge_stable=mar50_candidate(base)==Some((owner.clone(),slots));
    let stock_stable=rows.map_or(true,|r|mar52_sample(base).as_deref()==Some(r));
    for (root,call,view_arg,al_test) in &candidates {
        log(&format!("PAUSE06 MAR3 A65 candidate={root:#x} call={call:#x} view_arg_pattern={view_arg} al_test_pattern={al_test} role=unverified"));
    }
    let mut strong=0usize;
    let mut selected=None; let mut selected_call=None;
    for &(root,call,view_arg,al_test) in &candidates {
        if !view_arg || !al_test {continue;}
        let Some(body)=mar52_extent(&guest,root) else{continue;};
        let Some(off)=call.checked_sub(root) else{continue;};
        // Observed A52 caller contract: R8 stack descriptor, RDX object,
        // view initialization, RCX view, AL test, failure branch and object return.
        let pre:[u8;28]=[0x4c,0x8d,0x44,0x24,0x44,0x48,0x89,0xf2,0x88,0x48,0x10,0xc7,0x40,0x12,0xff,0xff,0xff,0xff,0x66,0xc7,0x40,0x16,0xff,0xff,0x48,0x8b,0x4e,0x28];
        let args=off.checked_sub(pre.len()).and_then(|a|body.get(a..off))==Some(pre.as_slice());
        let post=off.checked_add(5).and_then(|a|body.get(a..a+20));
        let result=post.map_or(false,|b|b[..10]==[0x84,0xc0,0x75,0x0d,0xcc,0xeb,0x0a,0x48,0x89,0xf1] && b[10]==0xe8 && b[15..20]==[0x31,0xf6,0x48,0x89,0xf0]);
        let mut boundaries=std::collections::BTreeSet::new();
        let mut decoder=Decoder::with_ip(64,&body,root as u64,DecoderOptions::NONE);
        while decoder.can_decode(){let i=decoder.decode();if i.is_invalid(){break;} boundaries.insert(i.ip() as usize);if i.ip() as usize>=call+22{break;}}
        let aligned=off>=28 && [call-28,call-23,call-20,call-17,call-10,call-4,call,call+5,call+7,call+9,call+10,call+12,call+15,call+20,call+22].iter().all(|a|boundaries.contains(a));
        let matched=args&&result&&aligned;
        if matched{strong+=1;selected=Some(root);selected_call=Some(call);}
        log(&format!("PAUSE06 MAR3 A65 candidate={root:#x} call={call:#x} args_contract={args} return_contract={result} instruction_boundaries={aligned} semantic_match={matched} role=unverified"));
    }
    let stable=bridge_stable&&stock_stable&&!truncated&&unreadable==0;
    let independent=strong==1 && stable;
    let matches_a64=independent && expected_root.is_some() && selected==expected_root;
    if budget_secs!=8 {log(&format!("PAUSE06 MAR3 A7651 FACTORY complete={} truncated={truncated} unreadable={unreadable} semantic_matches={strong} bridge_stable={bridge_stable} elapsed_ms={}",!truncated&&unreadable==0,start.elapsed().as_millis()));}
    let callers=if independent && (expected_root.is_none() || matches_a64) {selected.and_then(|root|mar66_shadow(base,&guest,rows,root,expected_entry,hints,budget_secs))} else {None};
    log(&format!("PAUSE06 MAR3 A65 discovered_root={selected:?} expected_root={expected_root:x?} matches_a64={matches_a64} authorization=unchanged"));
    log(&format!("PAUSE06 MAR3 A65 semantic_matches={strong} unique_in_scan={} stable={stable} abi=unverified dynamic_authorization=denied",strong==1&&stable));
    log(&format!("PAUSE06 MAR3 A65 owner={owner} factory_seed=reverse_bridge_xref candidates={} raw_refs={refs} executable_pages={pages} unreadable_pages={unreadable} truncated={truncated} bridge_stable={bridge_stable} stock_stable={stock_stable} elapsed_ms={} abi=unverified dynamic_authorization=denied",candidates.len(),start.elapsed().as_millis()));
    let (c,discovered_entry)=callers?;
    let page=selected_call?.checked_sub(base)? & !4095usize;
    let result=[page,c[0],c[1]];
    if hints.is_some_and(|h|h!=result){return None;}
    Some((result,discovered_entry))
}

// A58: inspect the original ten-argument callers before allowing allocation.
// Legacy caller seeds are diagnostic only. No invocation or authorization.
unsafe fn mar58_contract(base:usize,guest:&Image,root:usize,rows:&[Mar52Sample]) {
    let entry=base.checked_add(FACTORY);
    let entry_matches=entry.and_then(|p|mar52_chain(p)).and_then(|c|c.last().copied())==Some(root);
    let mut matched=0usize;
    for rva in [0x2258D49usize,0x1B78B6F] {
        let Some(call)=base.checked_add(rva) else{continue;};
        let mut image=0u64;
        let e=mar_r49b_lookup(call as u64,&mut image,core::ptr::null_mut());
        if e.is_null()||image!=base as u64 {log(&format!("PAUSE06 MAR3 A58 caller_rva={rva:#x} unwind=false"));continue;}
        let Some(rec)=read::<12>(e as usize) else{continue;};
        let Some(start)=base.checked_add(u32::from_le_bytes(rec[..4].try_into().unwrap()) as usize) else{continue;};
        let Some(body)=mar52_extent(guest,start) else{continue;};
        let mut decoder=Decoder::with_ip(64,&body,start as u64,DecoderOptions::NONE);
        let mut window=std::collections::VecDeque::new();
        let mut verified=false;
        while decoder.can_decode(){
            let i=decoder.decode();if i.is_invalid()||i.ip()>call as u64{break;}
            let ip=i.ip() as usize;
            if ip==call {
                let target=i.near_branch_target() as usize;
                verified=i.flow_control()==FlowControl::Call && mar52_chain(target).and_then(|c|c.last().copied())==Some(root);
                log(&format!("PAUSE06 MAR3 A58 caller_rva={rva:#x} call={call:#x} target={target:#x} factory_match={verified}"));
                for (addr,bytes,mnemonic) in &window {log(&format!("PAUSE06 MAR3 A58 caller_rva={rva:#x} instruction={addr:#x} mnemonic={mnemonic} bytes={bytes:02x?}"));}
                break;
            }
            let off=ip-start;
            if let Some(bytes)=body.get(off..off+i.len()) {
                if window.len()==48{window.pop_front();}
                window.push_back((ip,bytes.to_vec(),format!("{:?}",i.mnemonic())));
            }
        }
        if verified{matched+=1;}
        else{log(&format!("PAUSE06 MAR3 A58 caller_rva={rva:#x} verified=false"));}
    }
    let stable=mar52_sample(base).as_deref()==Some(rows);
    log(&format!("PAUSE06 MAR3 A58 factory={root:#x} entry_matches={entry_matches} callers_matched={matched}/2 stock_stable={stable} caller_seed=legacy_guest arguments=unverified allocation_release=unverified native_calls=0 dynamic_authorization=denied"));
}


// A766. Family identification uses ordered, length-delimited code, never a path
// or a persisted decision. A match still requires the A64 and A760 checks.
mod mar766 {
    #[derive(Clone,Copy,Debug,PartialEq,Eq)]
    pub enum Family { V, L }
    impl Family {
        pub fn widths(self) -> [usize;10] {
            match self {
                Self::V => [681,743,182,223,128,128,6811,369,4337,1806],
                Self::L => [647,650,139,191,94,94,510,295,4750,1693],
            }
        }
        pub fn candidate(length:usize)->Option<Self>{
            [Self::V,Self::L].into_iter().find(|f| f.widths()[9]==length)
        }
        fn expected(self)->[u8;32] {
            match self {
                Self::V => [52, 32, 2, 92, 19, 114, 45, 169, 88, 156, 161, 143, 117, 234, 139, 126, 90, 142, 134, 89, 169, 5, 188, 109, 118, 130, 251, 81, 21, 195, 145, 4],
                Self::L => [197, 210, 118, 124, 209, 13, 46, 69, 190, 31, 183, 103, 53, 94, 81, 19, 202, 45, 82, 109, 102, 187, 75, 60, 61, 209, 129, 229, 132, 155, 136, 215],
            }
        }
        pub fn matches(self,parts:&[Vec<u8>])->bool{
            if parts.len()!=10 {return false;}
            let mut data=Vec::with_capacity(16384);
            for (part,n) in parts.iter().zip(self.widths()){
                if part.len()!=n{return false;}
                data.extend_from_slice(&(n as u32).to_le_bytes());
                data.extend_from_slice(part);
            }
            digest(&data)==Some(self.expected())
        }
    }

    #[cfg(windows)]
    fn digest(data:&[u8])->Option<[u8;32]>{
        type Handle=*mut std::ffi::c_void;
        #[link(name="bcrypt")]
        extern "system" {
            fn BCryptOpenAlgorithmProvider(out:*mut Handle,name:*const u16,provider:*const u16,flags:u32)->i32;
            fn BCryptHash(h:Handle,key:*const u8,ks:u32,data:*const u8,len:u32,out:*mut u8,n:u32)->i32;
            fn BCryptCloseAlgorithmProvider(h:Handle,flags:u32)->i32;
        }
        let n=u32::try_from(data.len()).ok()?;
        let mut out=[0u8;32];
        let mut h=std::ptr::null_mut();
        let name:Vec<u16>="SHA256\0".encode_utf16().collect();
        unsafe {
            if BCryptOpenAlgorithmProvider(&mut h,name.as_ptr(),std::ptr::null(),0)!=0{return None;}
            let ok=BCryptHash(h,std::ptr::null(),0,data.as_ptr(),n,out.as_mut_ptr(),32)==0;
            BCryptCloseAlgorithmProvider(h,0);
            ok.then_some(out)
        }
    }
    #[cfg(all(test,not(windows)))]
    fn digest(data:&[u8])->Option<[u8;32]>{
        #[link(name="crypto")]
        extern "C" {fn SHA256(data:*const u8,n:usize,out:*mut u8)->*mut u8;}
        let mut out=[0u8;32];
        unsafe {(!SHA256(data.as_ptr(),data.len(),out.as_mut_ptr()).is_null()).then_some(out)}
    }
    #[cfg(all(not(test),not(windows)))]
    fn digest(_data:&[u8])->Option<[u8;32]>{ None }
    #[cfg(test)]
    #[test]
    fn provider_and_boundaries(){
        assert_eq!(digest(b"abc"),Some([186, 120, 22, 191, 143, 1, 207, 234, 65, 65, 64, 222, 93, 174, 34, 35, 176, 3, 97, 163, 150, 23, 122, 156, 180, 16, 255, 97, 242, 0, 21, 173]));
        assert_eq!(Family::candidate(1685),None);
        for family in [Family::V,Family::L] {
            assert_eq!(Family::candidate(family.widths()[9]),Some(family));
            let mut fake:Vec<_>=family.widths().into_iter().map(|n|vec![0u8;n]).collect();
            assert!(!family.matches(&fake));
            fake.pop();
            assert!(!family.matches(&fake));
        }
    }
}
// A767: compare an offline copy only. Permit a common page relocation of
// non-executable host data, never a change to instructions or call targets.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Mar767Match { family:mar766::Family, data_delta:i32 }

fn mar767_compare(
    family:mar766::Family, mut parts:Vec<Vec<u8>>, starts:[usize;10],
    classify:impl Fn(usize,usize)->Option<bool>,
)->Option<Mar767Match>{
    if family.matches(&parts){return Some(Mar767Match{family,data_delta:0});}
    if parts.len()!=10 || parts.iter().zip(family.widths()).any(|(b,n)|b.len()!=n){return None;}
    let original=match family {mar766::Family::V=>27261048,mar766::Family::L=>30038512};
    let delta=i32::from_le_bytes(parts[9].get(36..40)?.try_into().ok()?).checked_sub(original)?;
    if delta==0 || delta%4096!=0 {return None;}
    let mut refs=0;
    for (idx,bytes) in parts.iter_mut().enumerate(){
        // The two V leaf windows end mid-instruction. Require them byte-for-byte.
        if family==mar766::Family::V && matches!(idx,4|5){continue;}
        let source=bytes.clone();
        let mut d=Decoder::with_ip(64,&source,starts[idx] as u64,DecoderOptions::NONE);
        while d.can_decode(){
            let start=d.position();
            let i=d.decode();
            if i.is_invalid(){return None;}
            if !i.is_ip_rel_memory_operand(){continue;}
            let width=i.memory_size().size().max(1);
            if !classify(i.ip_rel_memory_address() as usize,width)?{continue;}
            let offsets=d.get_constant_offsets(&i);
            if offsets.displacement_size()!=4 || i.memory_base()!=iced_x86::Register::RIP{return None;}
            let p=start.checked_add(offsets.displacement_offset())?;
            let operand=bytes.get_mut(p..p+4)?;
            let old=i32::from_le_bytes((&*operand).try_into().ok()?);
            operand.copy_from_slice(&old.checked_sub(delta)?.to_le_bytes());
            refs+=1;
        }
    }
    if refs<3 || !family.matches(&parts){return None;}
    Some(Mar767Match{family,data_delta:delta})
}

unsafe fn mar766_profile(base:usize,host:&Image,slots:&[usize],bridge:&[u8])->Option<Mar767Match>{
    if slots.len()!=12 || host.base==base || !host.name.ends_with(".exe") {return None;}
    let family=mar766::Family::candidate(bridge.len())?;
    let mut parts=Vec::with_capacity(10);
    for (i,&p) in slots[..9].iter().enumerate(){
        if !clancy_owned(host,p,family.widths()[i]) || slots[..i].contains(&p){return None;}
        // Two leaf methods have no unwind record in V. Verify captured windows.
        parts.push(if family==mar766::Family::V && matches!(i,4|5){
            read::<128>(p)?.to_vec()
        }else{mar52_extent(host,p)?});
    }
    parts.push(bridge.to_vec());
    let mut starts=[0usize;10];
    starts[..9].copy_from_slice(&slots[..9]);
    starts[9]=slots[11];
    let matched=mar767_compare(family,parts,starts,|addr,len|{
        if addr.checked_sub(host.base)?.checked_add(len)?>host.size{return None;}
        match protection(addr,len)? & 0xff {
            0x02|0x04|0x08=>Some(true),
            0x20|0x40|0x80=>Some(false),
            _=>None,
        }
    })?;
    let (owner,again)=mar50_candidate(base)?;
    (owner==host.name && again==slots && mar52_extent(host,slots[11])?.as_slice()==bridge).then_some(matched)
}
// V uses a longer stack store before the second reference. Only accept
// this layout in conjunction with the full Family::V fingerprint.
fn mar766_shape(prefix:&[u8;128],len:usize)->bool {
    if len!=1806{return mar_bridge_shape(prefix);}
    prefix.starts_with(&[0x55,0x41,0x57,0x41,0x56,0x56,0x57,0x53,0x48,0x81,0xec,0x98,1,0,0]) &&
        mar3_bridge_refs(prefix)==Some([(36,40,4),(78,82,8),(85,89,8)]) &&
        prefix[103..105]==[0xff,0xd2] && prefix[112..116]==[0x48,0x89,0x43,0x18]
}

unsafe fn mar61_factory(base:usize)->Option<(usize,&'static str)> {
    macro_rules! check { ($e:expr,$label:expr) => {{ let result=$e; if result.is_none(){log(&format!("PAUSE06 MAR3 A61 blocked {}",$label));} result }}; }
    log("PAUSE06 MAR3 A64 automatic candidate entered");
    log("PAUSE06 MAR3 A62 structural preflight entered");

    if std::env::var("MERITLINE_MAR61_DISABLE").ok().as_deref()==Some("1") {return None;}
    let marker=mar61_guard_path()?;
    if marker.exists(){log("PAUSE06 MAR3 A61 blocked previous incomplete allocation");return None;}
    let (owner,slots)=check!(mar50_candidate(base), "check_3")?;
    if slots.len()!=12{log("PAUSE06 MAR3 A61 blocked check_4");return None;}
    let host=check!(images().into_iter().find(|m|m.name==owner && clancy_owned(m,slots[11],128)), "check_5")?;
    let guest=check!(images().into_iter().find(|m|m.base==base), "check_6")?;
    let bridge=slots[11];
    let body=check!(mar52_extent(&host,bridge), "check_8")?;
    let legacy = owner=="vodka.exe" && body.len()==1806 && body.starts_with(&[0x55,0x41,0x57,0x41,0x56,0x56,0x57,0x53,0x48,0x81,0xec,0x98,0x01,0,0]);
    if !legacy {
        let prefix=check!(read::<128>(bridge), "A62 bridge prefix")?;
        let shape=mar766_shape(&prefix,body.len());
        let refs=mar3_bridge_refs(&prefix).is_some_and(|refs| refs.iter().all(|&(off,next,width)| {
            let rel=i32::from_le_bytes(prefix[off..off+4].try_into().unwrap());
            bridge.checked_add(next).and_then(|p|p.checked_add_signed(rel as isize)).is_some_and(|p|p.checked_sub(host.base).and_then(|r|r.checked_add(width)).is_some_and(|end|end<=host.size) && if width==4 {read::<4>(p).is_some()} else {read::<8>(p).is_some()})
        }));
        log(&format!("PAUSE06 MAR3 A62 owner={owner} extent={} shape={shape} references={refs}",body.len()));
        if !shape || !refs {return None;}
    }
    // Named profiles still require the complete fixed guest contract.

    let approved_profile=legacy || (owner=="clancy.exe" && body.len()==1685);
    // Preserve the original named paths. A new executable must match the
    // entire captured family, plus the live guest and call contracts below.
    let portable=if !approved_profile {
        let profile=mar766_profile(base,&host,&slots,&body);
        log(&format!("PAUSE06 MAR3 A767 FAMILY host={owner} candidate={profile:?}"));
        Some(profile?)
    }else{None};
    let entry=check!(base.checked_add(FACTORY), "check_10")?;
    let root=*check!(mar52_chain(entry), "check_11")?.last()?;
    let factory=check!(mar52_extent(&guest,root), "check_12")?;
    if !factory.starts_with(&[0x41,0x57,0x41,0x56,0x41,0x55,0x41,0x54,0x56,0x57,0x55,0x53,0x48,0x83,0xec,0x68]){log("PAUSE06 MAR3 A61 blocked check_13");return None;}
    let witness=[0x4c,0x8d,0x44,0x24,0x44,0x48,0x89,0xf2,0x88,0x48,0x10,0xc7,0x40,0x12,0xff,0xff,0xff,0xff,0x66,0xc7,0x40,0x16,0xff,0xff,0x48,0x8b,0x4e,0x28];
    let mut decoder=Decoder::with_ip(64,&factory,root as u64,DecoderOptions::NONE);
    let mut hits=0;
    while decoder.can_decode(){let i=decoder.decode();if i.is_invalid(){log("PAUSE06 MAR3 A61 blocked check_17");return None;} if i.flow_control()!=FlowControl::Call{continue;} let off=i.ip() as usize-root; if off<witness.len()||factory.get(off-witness.len()..off)!=Some(&witness[..]){continue;} if mar52_chain(i.near_branch_target() as usize).and_then(|v|v.last().copied())==Some(bridge){hits+=1;}}
    if hits!=1{log("PAUSE06 MAR3 A61 blocked check_18");return None;}
    if read::<38>(base.checked_add(0x2258d23)?)!=Some([0xc5,0xf8,0x11,0x44,0x24,0x40,0x4c,0x89,0x44,0x24,0x20,0x48,0x89,0x4c,0x24,0x38,0x48,0x83,0xc2,0x8,0x31,0xc9,0x45,0x31,0xc0,0xc6,0x44,0x24,0x30,0x0,0xc7,0x44,0x24,0x28,0x8,0x0,0x0,0x0]){log("PAUSE06 MAR3 A61 blocked check_19");return None;}
    let call=base.checked_add(0x2258d49)?;
    if mar602_call_rel32(call,read::<5>(call)?)!=Some(entry){log("PAUSE06 MAR3 A61 blocked check_21");return None;}
    if read::<48>(base.checked_add(0x1b78b3f)?)!=Some([0x31,0xc9,0x48,0x89,0xf2,0x45,0x31,0xc0,0x41,0xb9,0x2,0x0,0x0,0x0,0xc4,0xc1,0x78,0x29,0x37,0xc5,0xf8,0x11,0x74,0x24,0x40,0x4c,0x89,0x7c,0x24,0x38,0x40,0x88,0x7c,0x24,0x30,0x4c,0x89,0x74,0x24,0x20,0xc7,0x44,0x24,0x28,0x8,0x0,0x0,0x0]){log("PAUSE06 MAR3 A61 blocked check_22");return None;}
    let call=base.checked_add(0x1b78b6f)?;
    if mar602_call_rel32(call,read::<5>(call)?)!=Some(entry){log("PAUSE06 MAR3 A61 blocked check_24");return None;}
    let stock=check!(stock_snapshot(base), "check_25")?;
    let rows=check!(mar52_sample(base), "check_26")?;
    if rows.len()!=stock.keys.len() || stock_snapshot(base).as_ref()!=Some(&stock) || mar50_candidate(base)!=Some((owner.clone(),slots.clone())) || check!(mar52_chain(entry), "check_27")?.last().copied()!=Some(root){log("PAUSE06 MAR3 A61 blocked check_27");return None;}
    log(&format!("PAUSE06 MAR3 A61 candidate=true factory={entry:#x} root={root:#x} bridge={bridge:#x} abi=unverified"));
    if let Some(family)=portable {
        mar760_contract_checked(base,entry,true)?;
        if mar766_profile(base,&host,&slots,&body)!=Some(family) ||
            stock_snapshot(base).as_ref()!=Some(&stock) || marker.exists(){return None;}
        log(&format!("PAUSE06 MAR3 A767 FAMILY verified={family:?} owner={owner} witnesses=2/2 stock=validated"));
        return Some((entry,if family.data_delta==0 {"a766_exact_family"}else{"a767_data_relocated"}));
    }
    if !legacy {
        if owner != "clancy.exe" || body.len()!=1685 {
            log(&format!("PAUSE06 MAR3 A64 owner={owner} authorization=preflight_only"));
            return None;
        }
    }
    log(&format!("PAUSE06 MAR3 A64 owner={owner} authorization=validated_candidate abi=unverified"));
    // Reuse only rechecked hints. A cold worker cannot delay this callback.
    let verified=MAR766_CODE.get().is_some_and(|&(b,hints,p)|{
        b==base && p==entry &&
        mar731_scan_budget(base,Some(&rows),Some(root),Some(entry),Some(hints),1)==Some((hints,entry))
    });
    if stock_snapshot(base).as_ref()!=Some(&stock) || mar52_sample(base).as_deref()!=Some(rows.as_slice()) ||
        mar50_candidate(base)!=Some((owner,slots)) || mar52_chain(entry)?.last().copied()!=Some(root){return None;}
    Some((entry,if verified {"a766_revalidated_a64"}else{"a64_validated_candidate"}))
}
fn mar61_guard_path()->Option<std::path::PathBuf>{
    Some(std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("victory").join("Achievements").join("MAR61-allocation.pending"))
}
fn mar61_begin()->bool {
    let Some(path)=mar61_guard_path() else{return false;};
    let Ok(file)=std::fs::OpenOptions::new().write(true).create_new(true).open(path) else{return false;};
    file.sync_all().is_ok()
}
fn mar61_finish(){
    if let Some(path)=mar61_guard_path(){
        if std::fs::remove_file(path).is_err(){log("PAUSE06 MAR3 A61 crash guard cleanup failed");}
    }
}


// A66: independent caller search; observed byte contracts, no callable output.
unsafe fn mar66_shadow(base:usize,guest:&Image,rows:Option<&[Mar52Sample]>,root:usize,expected_entry:Option<usize>,hints:Option<[usize;3]>,budget_secs:u64)->Option<([usize;2],usize)> {
    let start=std::time::Instant::now();
    let patterns:[&[u8];2]=[&[0xc5,0xf8,0x11,0x44,0x24,0x40,0x4c,0x89,0x44,0x24,0x20,0x48,0x89,0x4c,0x24,0x38,0x48,0x83,0xc2,0x8,0x31,0xc9,0x45,0x31,0xc0,0xc6,0x44,0x24,0x30,0x0,0xc7,0x44,0x24,0x28,0x8,0x0,0x0,0x0],&[0x31,0xc9,0x48,0x89,0xf2,0x45,0x31,0xc0,0x41,0xb9,0x2,0x0,0x0,0x0,0xc4,0xc1,0x78,0x29,0x37,0xc5,0xf8,0x11,0x74,0x24,0x40,0x4c,0x89,0x7c,0x24,0x38,0x40,0x88,0x7c,0x24,0x30,0x4c,0x89,0x74,0x24,0x20,0xc7,0x44,0x24,0x28,0x8,0x0,0x0,0x0]];
    let mut hits=std::collections::BTreeSet::new();
    let mut pages=0usize; let mut unreadable=0usize; let mut truncated=false;
    for off in (0..guest.size).step_by(4096).filter(|off|hints.map_or(true,|h|*off==h[1]||*off==h[2])) {
        if start.elapsed()>std::time::Duration::from_secs(budget_secs)||hits.len()>=64 {truncated=true;break;}
        let Some(p)=base.checked_add(off) else{truncated=true;break;};
        if !executable(p){continue;}
        pages+=1;
        let Some(bytes)=read::<4096>(p) else{unreadable+=1;continue;};
        for j in 0..4096.min(guest.size-off) {
            if bytes[j]!=0xe8 || guest.size-off-j<5 {continue;}
            let call=p+j;
            if j>=8 && bytes[j-8..j]!=[0xc7,0x44,0x24,0x28,8,0,0,0] {continue;}
            let Some(raw)=read::<5>(call) else{continue;};
            let Some(target)=mar602_call_rel32(call,raw) else{continue;};
            for (kind,pattern) in patterns.iter().enumerate(){
                let Some(begin)=call.checked_sub(pattern.len()) else{continue;};
                if begin<base {continue;}
                let matches=if kind==0 {read::<38>(begin).as_ref().map(|v|v.as_slice())==Some(*pattern)} else {read::<48>(begin).as_ref().map(|v|v.as_slice())==Some(*pattern)};
                if !matches || mar52_chain(target).and_then(|v|v.last().copied())!=Some(root){continue;}
                let mut image=0u64;
                let e=mar_r49b_lookup(call as u64,&mut image,core::ptr::null_mut());
                if e.is_null()||image!=base as u64{continue;}
                let Some(rec)=read::<12>(e as usize) else{continue;};
                let Some(f)=base.checked_add(u32::from_le_bytes(rec[..4].try_into().unwrap()) as usize) else{continue;};
                let Some(body)=mar52_extent(guest,f) else{continue;};
                let mut d=Decoder::with_ip(64,&body,f as u64,DecoderOptions::NONE);
                let mut aligned=false;
                while d.can_decode(){let i=d.decode();if i.is_invalid()||i.ip()>call as u64{break;} if i.ip()==begin as u64{aligned=true;} if i.ip()==call as u64{if aligned&&i.flow_control()==FlowControl::Call&&i.near_branch_target()==target as u64{hits.insert((kind,call,target));}break;}}
            }
        }
    }
    let stable=rows.map_or(true,|r|mar52_sample(base).as_deref()==Some(r))&&!truncated&&unreadable==0;
    for &(kind,call,target) in &hits {log(&format!("PAUSE06 MAR3 A66 caller_kind={kind} call={call:#x} entry={target:#x} root={root:#x} contract=true"));}
    let entries:std::collections::BTreeSet<_>=hits.iter().map(|h|h.2).collect();
    let both=hits.iter().any(|h|h.0==0)&&hits.iter().any(|h|h.0==1);
    let independent=stable&&both&&hits.len()==2&&entries.len()==1;
    let matches_a64=independent&&expected_entry.is_some_and(|e|entries.contains(&e));
    log(&format!("PAUSE06 MAR3 A66 callers={} both_contracts={both} entries={} matches_a64={matches_a64} stable={stable} pages={pages} unreadable={unreadable} truncated={truncated} elapsed_ms={} authorization=unchanged abi=unverified",hits.len(),entries.len(),start.elapsed().as_millis()));
    if budget_secs!=8 {log(&format!("PAUSE06 MAR3 A7651 CALLERS complete={} truncated={truncated} unreadable={unreadable} hits={} entries={} elapsed_ms={}",!truncated&&unreadable==0,hits.len(),entries.len(),start.elapsed().as_millis()));}
    if !independent || (expected_entry.is_some() && !matches_a64){return None;}
    Some(([hits.iter().find(|h|h.0==0)?.1.checked_sub(base)? & !4095usize,hits.iter().find(|h|h.0==1)?.1.checked_sub(base)? & !4095usize],*entries.iter().next()?))
}
// A71: separate pilot cache; hints are not proof of global uniqueness.
// Fingerprint samples the mapped image and host metadata, not every executable byte.
unsafe fn mar71_fingerprint(base:usize,guest:&Image,bridge:usize,owner:&str)->Option<u64>{
    use std::hash::{Hash,Hasher};
    let mut h=std::collections::hash_map::DefaultHasher::new();
    "A733".hash(&mut h);
    owner.hash(&mut h); guest.size.hash(&mut h);
    if guest.base!=base{return None;}
    let exe=std::env::current_exe().ok()?;
    let meta=std::fs::metadata(exe).ok()?;
    meta.len().hash(&mut h); meta.modified().ok()?.hash(&mut h);
    let host=images().into_iter().find(|m|m.name==owner&&clancy_owned(m,bridge,128))?;
    host.size.hash(&mut h); bridge.checked_sub(host.base)?.hash(&mut h);
    mar52_extent(&host,bridge)?.hash(&mut h);
    // Mapped image samples can contain session-dependent patches. Cache is only
    // a hint; candidate page digest and semantic validation remain mandatory.
    let key=h.finish();
    log(&format!("PAUSE06 MAR3 A733 fingerprint={key:016x} owner={owner} authorization=unchanged"));
    Some(key)
}
unsafe fn mar71_pages(base:usize,hints:[usize;3])->Option<u64>{
    use std::hash::{Hash,Hasher};
    let mut h=std::collections::hash_map::DefaultHasher::new();
    for off in hints {let p=base.checked_add(off)?; if !executable(p){return None;} off.hash(&mut h);read::<4096>(p)?.hash(&mut h);}
    Some(h.finish())
}
unsafe fn mar71_load(path:&std::path::Path,key:u64,base:usize,size:usize)->Option<[usize;3]>{
    macro_rules! reject { ($reason:expr) => {{log(&format!("PAUSE06 MAR3 A733 cache rejected reason={}",$reason));return None;}}; }
    let Ok(meta)=std::fs::metadata(path) else{reject!("missing_or_metadata");};
    if meta.len()>256{reject!("size");}
    let Ok(data)=std::fs::read_to_string(path) else{reject!("read");};
    let mut parts=data.split_whitespace();
    if parts.next()!=Some("A733"){reject!("schema");}
    let Some(saved)=parts.next().and_then(|v|u64::from_str_radix(v,16).ok()) else{reject!("key_format");};
    if saved!=key{log(&format!("PAUSE06 MAR3 A733 key saved={saved:016x} current={key:016x}"));reject!("fingerprint");}
    let Some(digest)=parts.next().and_then(|v|u64::from_str_radix(v,16).ok()) else{reject!("digest_format");};
    let mut out=[0usize;3];
    for p in &mut out {let Some(v)=parts.next().and_then(|v|v.parse::<usize>().ok()) else{reject!("rva_format");}; *p=v;if *p>=size||*p%4096!=0||p.checked_add(4096).map_or(true,|end|end>size){reject!("rva_bounds");}}
    if parts.next().is_some(){reject!("trailing_data");}
    let Some(actual)=mar71_pages(base,out) else{reject!("page_unreadable");};
    if actual!=digest{log(&format!("PAUSE06 MAR3 A733 digest saved={digest:016x} current={actual:016x}"));reject!("page_digest");}
    log("PAUSE06 MAR3 A733 cache hints accepted; semantic validation pending");
    Some(out)
}
unsafe fn mar71_save(path:&std::path::Path,key:u64,base:usize,hints:[usize;3]){
    let Some(digest)=mar71_pages(base,hints) else{return;};
    let tmp=path.with_extension(format!("{}.tmp",std::process::id()));
    let data=format!("A733 {key:016x} {digest:016x} {} {} {}",hints[0],hints[1],hints[2]);
    if std::fs::write(&tmp,data).is_ok(){
        let _=std::fs::remove_file(path);
        if std::fs::rename(&tmp,path).is_ok(){log("PAUSE06 MAR3 A71 cache=saved");}
        else {let _=std::fs::remove_file(&tmp);}
    }
}
