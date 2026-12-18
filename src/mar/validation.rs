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
