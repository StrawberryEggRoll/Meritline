include!("semantic.rs");
// R45V: automatic exact Clancy 1.9.7 profile; unknown profiles fail closed.
fn clancy_bridge_matches(actual: &[u8;128], expected: &[u8;128]) -> bool {
    // Only RIP-relative data displacements may change; preserve branch and ABI bytes.
    actual.iter().zip(expected.iter()).enumerate().all(|(i,(a,b))|
        (36..40).contains(&i) || (75..79).contains(&i) || (82..86).contains(&i) || a==b)
}
unsafe fn clancy_owned(host: &Image, p: usize, len: usize) -> bool {
    p.checked_sub(host.base).and_then(|r|r.checked_add(len)).is_some_and(|end|end<=host.size)
        && executable(p) && p.checked_add(len-1).is_some_and(|end|executable(end))
}
unsafe fn clancy_signature(host: &Image, p: usize, signature: &[u8]) -> bool {
    clancy_owned(host,p,signature.len()) && signature.iter().enumerate().all(|(i,b)|read::<1>(p+i)==Some([*b]))
}

// R48E: only the three audited RIP-relative operands may differ.
fn mar_bridge_relocatable(actual: &[u8;128], expected: &[u8;128]) -> bool {
    clancy_bridge_matches(actual,expected)
}
// Read-only structural witness. Never used as authorization to call native code.
fn mar_bridge_shape(bytes: &[u8;128]) -> bool {
    bytes[8..11] == [0x48,0x81,0xec] &&
    bytes[34..36] == [0x8b,0x05] &&
    bytes[72..75] == [0x48,0x8b,0x05] &&
    bytes[79..82] == [0x48,0x8b,0x15] &&
    bytes[86..93] == [0x48,0x03,0x90,0xc8,0x05,0,0] &&
    bytes[100..102] == [0xff,0xd2] &&
    bytes[109..113] == [0x48,0x89,0x43,0x18]
}
unsafe fn mar_semantic_audit(host: &Image, dest: usize, bytes: &[u8;128]) {
    mar3_audit(host,dest,bytes);
    mar3_a2_capture(host, "bridge", dest);
    let shape=mar_bridge_shape(bytes);
    let refs=shape && [(36usize,40usize,4usize),(75,79,8),(82,86,8)].iter().all(|&(off,next,width)| {
        let rel=i32::from_le_bytes(bytes[off..off+4].try_into().unwrap());
        dest.checked_add(next).and_then(|p|p.checked_add_signed(rel as isize)).is_some_and(|p| {
            p.checked_sub(host.base).and_then(|r|r.checked_add(width)).is_some_and(|end|end<=host.size) &&
            if width==4 {read::<4>(p).is_some()} else {read::<8>(p).is_some()}
        })
    });
    log(&format!("PAUSE06 MAR R48E SEMANTIC host={} shape={} references={} diagnostic_only=true",host.name,shape,refs));
}
// MAR3 Alpha 1: ordered structural evidence, not native-call authorization.
fn mar3_bridge_refs(b: &[u8]) -> Option<[(usize,usize,usize);3]> {
    fn unique(b:&[u8], needle:&[u8])->Option<usize>{
        let mut hits=b.windows(needle.len()).enumerate().filter(|(_,w)| *w==needle);
        let first=hits.next()?.0;
        if hits.next().is_some(){None}else{Some(first)}
    }
    let c=unique(b,&[0x48,0x8b,0x05])?;
    let a=unique(&b[..c],&[0x8b,0x05])?;
    let d=unique(b,&[0x48,0x8b,0x15])?;
    let e=unique(b,&[0x48,0x03,0x90,0xc8,0x05,0,0])?;
    let f=unique(b,&[0xff,0xd2])?;
    let g=unique(b,&[0x48,0x89,0x43,0x18])?;
    if !(a+6<=c && c+7==d && d+7==e && e+7<=f && f+2<=g){return None;}
    Some([(a+2,a+6,4),(c+3,c+7,8),(d+3,d+7,8)])
}
unsafe fn mar3_audit(host:&Image,dest:usize,b:&[u8]) {
    let Some(refs)=mar3_bridge_refs(b) else {log("PAUSE06 MAR3 A1 bridge candidate=false diagnostic_only=true");return;};
    let mut valid=true;
    for (off,next,width) in refs {
        let rel=i32::from_le_bytes(b[off..off+4].try_into().unwrap());
        let target=dest.checked_add(next).and_then(|p|p.checked_add_signed(rel as isize));
        let ok=target.is_some_and(|p|p.checked_sub(host.base).and_then(|r|r.checked_add(width)).is_some_and(|end|end<=host.size) && if width==4 {read::<4>(p).is_some()} else {read::<8>(p).is_some()});
        valid &= ok;
        log(&format!("PAUSE06 MAR3 A1 reference offset={off} width={width} target={target:?} valid={ok}"));
    }
    log(&format!("PAUSE06 MAR3 A1 bridge candidate=true references={valid} diagnostic_only=true"));
}
#[cfg(test)]
mod mar_r48e_tests {
    use super::*;
    #[test]
    fn only_rip_operands_may_change() {
        let expected=[0u8;128];
        for i in 0..128 {
            let mut actual=expected; actual[i]=1;
            assert_eq!(mar_bridge_relocatable(&actual,&expected), (36..40).contains(&i)||(75..79).contains(&i)||(82..86).contains(&i));
        }
    }
}

#[cfg(test)]
#[test]
fn mar3_observed_bridge_candidate() {
    let b=[0x55,0x41,0x57,0x41,0x56,0x56,0x57,0x53,0x48,0x81,0xec,0x98,0x1,0x0,0x0,0x48,0x8d,0xac,0x24,0x80,0x0,0x0,0x0,0x48,0xc7,0x85,0x10,0x1,0x0,0x0,0xfe,0xff,0xff,0xff,0x8b,0x5,0x78,0xf8,0x9f,0x1,0x85,0xc0,0xf,0x85,0xc3,0x6,0x0,0x0,0x4c,0x89,0xc7,0x48,0x89,0xd6,0x48,0x89,0xcb,0x48,0x89,0x95,0x88,0x0,0x0,0x0,0x48,0xc7,0x85,0x8,0x1,0x0,0x0,0x0,0x0,0x0,0x0,0x48,0x8b,0x5,0x3e,0xf8,0x9f,0x1,0x48,0x8b,0x15,0x3f,0xf8,0x9f,0x1,0x48,0x3,0x90,0xc8,0x5,0x0,0x0,0x48,0x8d,0x8d,0x8,0x1,0x0,0x0,0xff,0xd2,0x48,0x8b,0x85,0x8,0x1,0x0,0x0,0x48,0x89,0x43,0x18,0xc5,0xf8,0x57,0xc0,0xc5,0xfc,0x11,0x85,0xd4,0x0,0x0,0x0];
    assert!(mar3_bridge_refs(&b).is_some());
    assert!(mar3_bridge_refs(&b[..80]).is_none());
}

// Alpha 2 evidence capture: exact unwind extent, no native graphics calls.
static MAR3_A2_SEEN: std::sync::Mutex<Vec<(usize,usize)>> = std::sync::Mutex::new(Vec::new());
unsafe fn mar3_a2_capture(host: &Image, role: &str, f: usize) {
    if std::env::var("MERITLINE_MAR_DIAGNOSTICS").ok().as_deref()!=Some("1") {return;}
    if !clancy_owned(host,f,1) { return; }
    {
        let Ok(mut seen)=MAR3_A2_SEEN.try_lock() else {return;};
        if seen.contains(&(host.base,f)) || seen.len()>=32 {return;}
        seen.push((host.base,f));
    }
    let mut image=0u64;
    let entry=mar_r49b_lookup(f as u64,&mut image,core::ptr::null_mut());
    if entry.is_null() || image!=host.base as u64 {
        log(&format!("PAUSE06 MAR3 A2 role={role} rva={:#x} extent=unknown diagnostic_only=true",f-host.base));
        let bytes: Vec<u8> = (0..128).map_while(|i| {
            let p=f.checked_add(i)?;
            if !clancy_owned(host,p,1) {return None;}
            read::<1>(p).map(|b|b[0])
        }).collect();
        if !bytes.is_empty() {mar3_a3_report(host,role,f,&bytes,false);}
        return;
    }
    let Some(rec)=read::<12>(entry as usize) else {return;};
    let start=u32::from_le_bytes(rec[0..4].try_into().unwrap()) as usize;
    let end=u32::from_le_bytes(rec[4..8].try_into().unwrap()) as usize;
    let Some(len)=end.checked_sub(start) else {return;};
    if host.base.checked_add(start)!=Some(f) || len==0 || len>16384 || !clancy_owned(host,f,len) {
        log(&format!("PAUSE06 MAR3 A2 role={role} extent=rejected diagnostic_only=true"));return;
    }
    let bytes:Option<Vec<u8>>=(0..len).map(|i|read::<1>(f+i).map(|b|b[0])).collect();
    let Some(bytes)=bytes else {return;};
    log(&format!("PAUSE06 MAR3 A2 role={role} host={} rva={start:#x} length={len} unwind=verified_extent diagnostic_only=true",host.name));
    mar3_a3_report(host,role,f,&bytes,true);
    for (i,chunk) in bytes.chunks(64).enumerate() {
        let hex=chunk.iter().map(|b|format!("{b:02x}")).collect::<Vec<_>>().join("");
        log(&format!("PAUSE06 MAR3 A2 role={role} rva={start:#x} offset={:#x} bytes={hex}",i*64));
    }
}
