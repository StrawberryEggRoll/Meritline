// MAR3 A3: read-only instruction and control-flow evidence. Never authorizes calls.
use iced_x86::{Decoder, DecoderOptions, FlowControl, Mnemonic};

#[derive(Debug, Default)]
struct Mar3Evidence {
    instructions: usize, returns: usize, direct_calls: usize, indirect_calls: usize,
    indirect_branches: usize, external_edges: usize, invalid: usize,
    rip_refs: usize, rip_outside: usize, extent: usize,
    fingerprint: u64,
}
fn mar3_decode(bytes: &[u8], ip: u64, module: u64, size: u64) -> Mar3Evidence {
    let mut out = Mar3Evidence::default();
    let mut owners = vec![usize::MAX; bytes.len()];
    let mut pending = vec![ip];
    let mut tokens = Vec::new();
    let inside = |p: u64| p.checked_sub(ip).filter(|&n| n < bytes.len() as u64).map(|n| n as usize);
    while let Some(p) = pending.pop() {
        let Some(off) = inside(p) else { out.external_edges += 1; continue; };
        if owners[off] == off { continue; }
        if owners[off] != usize::MAX { out.invalid += 1; continue; }
        let mut decoder = Decoder::with_ip(64, &bytes[off..], p, DecoderOptions::NONE);
        let ins = decoder.decode();
        if ins.is_invalid() || ins.len() == 0 { out.invalid += 1; continue; }
        let end = off + ins.len();
        if end > bytes.len() || owners[off..end].iter().any(|&x| x != usize::MAX) { out.invalid += 1; continue; }
        owners[off..end].fill(off);
        out.instructions += 1;
        // Normalize addresses and immediate values, retain instruction and operand kinds.
        let mut token = format!("{:?}:{:?}", ins.mnemonic(), ins.flow_control());
        for i in 0..ins.op_count() {
            token.push_str(&format!(":{:?}", ins.op_kind(i)));
            if ins.op_kind(i) == iced_x86::OpKind::Register {
                token.push_str(&format!(":{:?}", ins.op_register(i)));
            }
        }
        tokens.push((off, token));
        out.extent = out.extent.max(end);
        if ins.is_ip_rel_memory_operand() {
            out.rip_refs += 1;
            let target = ins.ip_rel_memory_address();
            let width = ins.memory_size().size().max(1) as u64;
            if !target.checked_sub(module).and_then(|n| n.checked_add(width)).is_some_and(|n| n <= size) { out.rip_outside += 1; }
        }
        match ins.flow_control() {
            FlowControl::Next => pending.push(ins.next_ip()),
            FlowControl::ConditionalBranch => { pending.push(ins.next_ip()); pending.push(ins.near_branch_target()); }
            FlowControl::UnconditionalBranch => pending.push(ins.near_branch_target()),
            FlowControl::Call => { out.direct_calls += 1; pending.push(ins.next_ip()); }
            FlowControl::IndirectCall => { out.indirect_calls += 1; pending.push(ins.next_ip()); }
            FlowControl::IndirectBranch => out.indirect_branches += 1,
            FlowControl::Return => { if ins.mnemonic() == Mnemonic::Ret { out.returns += 1; } else { out.invalid += 1; } }
            FlowControl::Exception | FlowControl::Interrupt => {},
            _ => out.invalid += 1,
        }
    }
    tokens.sort_unstable_by_key(|t| t.0);
    let mut hash = 0xcbf29ce484222325u64;
    for (_, token) in tokens {
        for b in token.bytes().chain(core::iter::once(0)) {
            hash = (hash ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
    }
    out.fingerprint = hash;
    out
}

// Conservative stack evidence: unknown instructions or indirect jumps never authorize a call.
#[derive(Debug, Default)]
struct Mar42Stack {
    returns: usize, balanced: usize, calls: usize, aligned_calls: usize,
    unknown: usize, conflicts: usize, invalid: usize,
    indirect_sites: Vec<(u64,i64)>,
}
fn mar42_stack(bytes: &[u8], ip: u64) -> Mar42Stack {
    mar422_stack(bytes, ip, &std::collections::BTreeMap::new())
}
fn mar422_stack(bytes: &[u8], ip: u64, tables: &std::collections::BTreeMap<u64, Vec<u64>>) -> Mar42Stack {
    use iced_x86::{Register, OpKind, InstructionInfoFactory, OpAccess};
    use std::collections::BTreeMap;
    let mut out = Mar42Stack::default();
    let mut seen = BTreeMap::new();
    let mut owners = vec![usize::MAX; bytes.len()];
    let mut pending = vec![(ip, 0i64)];
    let mut factory = InstructionInfoFactory::new();
    while let Some((p, delta)) = pending.pop() {
        let Some(off) = p.checked_sub(ip).filter(|&x| x < bytes.len() as u64) else { out.unknown += 1; continue; };
        if let Some(old) = seen.get(&p) {
            if *old != delta { out.conflicts += 1; }
            continue;
        }
        seen.insert(p, delta);
        let mut decoder = Decoder::with_ip(64, &bytes[off as usize..], p, DecoderOptions::NONE);
        let ins = decoder.decode();
        if ins.is_invalid() || ins.len() == 0 { out.invalid += 1; continue; }
        let start = off as usize;
        let end = start + ins.len();
        if end > bytes.len() || owners[start..end].iter().any(|&x| x != usize::MAX) { out.invalid += 1; continue; }
        owners[start..end].fill(start);
        let flow = ins.flow_control();
        let mut next = delta;
        match flow {
            FlowControl::Call | FlowControl::IndirectCall => {
                out.calls += 1;
                // Entry RSP is 8 mod 16; caller must align and reserve shadow space.
                if (8 + delta).rem_euclid(16) == 0 && delta <= -32 { out.aligned_calls += 1; }
            }
            FlowControl::Return => {
                out.returns += 1;
                if delta == 0 && ins.mnemonic() == Mnemonic::Ret && ins.op_count() == 0 { out.balanced += 1; }
                continue;
            }
            FlowControl::IndirectBranch => {
                out.indirect_sites.push((p, delta));
                if let Some(targets) = tables.get(&p) {
                    for &target in targets { pending.push((target, delta)); }
                } else { out.unknown += 1; }
                continue;
            }
            _ => {
                let rsp_write = factory.info(&ins).used_registers().iter().any(|r| {
                    matches!(r.register(), Register::RSP | Register::ESP | Register::SP | Register::SPL) &&
                    matches!(r.access(), OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite)
                });
                if rsp_write {
                    match ins.mnemonic() {
                        Mnemonic::Push | Mnemonic::Pop if !(ins.op0_kind() == OpKind::Register && ins.op0_register() == Register::RSP) => {
                            let n = ins.stack_pointer_increment();
                            if n == 0 { out.unknown += 1; continue; }
                            next += i64::from(n);
                        }
                        Mnemonic::Add | Mnemonic::Sub if ins.op0_kind() == OpKind::Register && ins.op0_register() == Register::RSP => {
                            let n = match ins.op1_kind() {
                                OpKind::Immediate8to64 => ins.immediate8to64(),
                                OpKind::Immediate32to64 => ins.immediate32to64(),
                                _ => { out.unknown += 1; continue; }
                            };
                            next += if ins.mnemonic() == Mnemonic::Add { n } else { -n };
                        }
                        _ => { out.unknown += 1; continue; }
                    }
                }
            }
        }
        match flow {
            FlowControl::Next | FlowControl::Call | FlowControl::IndirectCall => pending.push((ins.next_ip(), next)),
            FlowControl::ConditionalBranch => { pending.push((ins.next_ip(), next)); pending.push((ins.near_branch_target(), next)); }
            FlowControl::UnconditionalBranch => pending.push((ins.near_branch_target(), next)),
            FlowControl::Exception | FlowControl::Interrupt => {},
            _ => out.unknown += 1,
        }
    }
    out
}


// A421: recognize bounded relative jump-table candidates, never authorize them.
// The nearby guard is evidence only, not a dominance proof.
fn mar421_tables(bytes: &[u8], ip: u64) -> Vec<(u64,u64,usize)> {
    use iced_x86::{Register, OpKind};
    let mut d=Decoder::with_ip(64,bytes,ip,DecoderOptions::NONE);
    let mut ins=Vec::new();
    while d.can_decode() { ins.push(d.decode()); }
    let mut result=Vec::new();
    for (i,w) in ins.windows(4).enumerate() {
        let (a,b,c,j)=(&w[0],&w[1],&w[2],&w[3]);
        if a.mnemonic()!=Mnemonic::Lea || !a.is_ip_rel_memory_operand() || a.op0_kind()!=OpKind::Register ||
           b.mnemonic()!=Mnemonic::Movsxd || b.op1_kind()!=OpKind::Memory || b.memory_index_scale()!=4 || b.memory_displacement64()!=0 ||
           c.mnemonic()!=Mnemonic::Add || c.op1_kind()!=OpKind::Register || j.flow_control()!=FlowControl::IndirectBranch || j.op0_kind()!=OpKind::Register {continue;}
        let base=a.op0_register(); let dst=b.op0_register(); let index=b.memory_index();
        if index==Register::None || base==dst || b.memory_base()!=base || c.op0_register()!=dst || c.op1_register()!=base || j.op0_register()!=dst {continue;}
        let mut bound=None;
        for pair in ins[i.saturating_sub(8)..i].windows(2) {
            if pair[0].mnemonic()==Mnemonic::Cmp && pair[0].op0_kind()==OpKind::Register && pair[0].op0_register()==index && pair[1].mnemonic()==Mnemonic::Ja {
                let n=match pair[0].op1_kind() {OpKind::Immediate8to64=>pair[0].immediate8to64(),OpKind::Immediate32to64=>pair[0].immediate32to64(),_=>continue};
                if (0..64).contains(&n) {bound=Some(n as usize+1);}
            }
        }
        if let Some(n)=bound {result.push((j.ip(),a.ip_rel_memory_address(),n));}
    }
    result
}
unsafe fn mar421_report(host:&Image,role:&str,f:usize,bytes:&[u8],stack:&Mar42Stack) {
    for &(p,delta) in &stack.indirect_sites {
        log(&format!("PAUSE06 MAR3 A421 role={role} reachable_indirect offset={:#x} stack_delta={delta} authorization=unchanged",p-f as u64));
    }
    for (site,table,count) in mar421_tables(bytes,f as u64) {
        let reachable=stack.indirect_sites.iter().any(|&(p,_)|p==site);
        let mut valid=0;
        for i in 0..count {
            let Some(addr)=table.checked_add((i*4) as u64) else {break;};
            if !addr.checked_sub(host.base as u64).and_then(|x|x.checked_add(4)).is_some_and(|x|x<=host.size as u64) {break;}
            let Some(raw)=read::<4>(addr as usize) else {break;};
            let target=table.checked_add_signed(i32::from_le_bytes(raw) as i64);
            let inside=target.is_some_and(|p|p.checked_sub(f as u64).is_some_and(|x|x<bytes.len() as u64) && executable(p as usize));
            if inside {valid+=1;}
            log(&format!("PAUSE06 MAR3 A421 role={role} site={:#x} entry={i} target_offset={:?} inside_executable={inside}",site-f as u64,target.and_then(|p|p.checked_sub(f as u64))));
        }
        log(&format!("PAUSE06 MAR3 A421 role={role} site={:#x} reachable={reachable} entries={count} valid={valid} guard=candidate authorization=unchanged",site-f as u64));
    }
}


// A423: strict local guard proof over the candidate CFG; not an ABI authorization.
fn mar423_guard(bytes: &[u8], ip: u64, site: u64, count: usize,
    tables: &std::collections::BTreeMap<u64, Vec<u64>>) -> bool {
    use iced_x86::OpKind;
    let mut d = Decoder::with_ip(64, bytes, ip, DecoderOptions::NONE);
    let mut ins = Vec::new();
    while d.can_decode() { ins.push(d.decode()); }
    let Some(k) = ins.iter().position(|i| i.ip() == site) else { return false; };
    if k < 5 { return false; }
    let w = &ins[k-5..=k];
    let (cmp, ja, lea, load, add, jump) = (&w[0],&w[1],&w[2],&w[3],&w[4],&w[5]);
    if w.iter().any(|i| i.is_invalid()) || cmp.mnemonic()!=Mnemonic::Cmp || ja.mnemonic()!=Mnemonic::Ja ||
        lea.mnemonic()!=Mnemonic::Lea || load.mnemonic()!=Mnemonic::Movsxd || add.mnemonic()!=Mnemonic::Add ||
        jump.flow_control()!=FlowControl::IndirectBranch || cmp.op0_kind()!=OpKind::Register ||
        cmp.op0_register()!=load.memory_index() || lea.op0_register()==load.memory_index() { return false; }
    let bound = match cmp.op1_kind() { OpKind::Immediate8to64=>cmp.immediate8to64(), OpKind::Immediate32to64=>cmp.immediate32to64(), _=>return false };
    if bound < 0 || bound as usize + 1 != count { return false; }
    let interior = |p:u64| p>=ja.ip() && p<=jump.ip();
    if interior(ip) || interior(ja.near_branch_target()) { return false; }
    // Reject every explicit incoming edge that could bypass CMP or JA.
    for i in &ins {
        if matches!(i.flow_control(), FlowControl::ConditionalBranch | FlowControl::UnconditionalBranch | FlowControl::Call) && interior(i.near_branch_target()) { return false; }
    }
    if tables.values().flatten().any(|&p| interior(p)) { return false; }
    true
}

fn mar423_register_evidence(bytes: &[u8], ip: u64, tables: &std::collections::BTreeMap<u64, Vec<u64>>) -> (Vec<String>, Vec<String>, usize) {
    use iced_x86::{InstructionInfoFactory, OpAccess, Register};
    use std::collections::BTreeSet;
    let mut writes=BTreeSet::new(); let mut args=BTreeSet::new(); let mut returns=0;
    let mut seen=BTreeSet::new(); let mut pending=vec![ip]; let mut factory=InstructionInfoFactory::new();
    while let Some(p)=pending.pop() {
        let Some(off)=p.checked_sub(ip).filter(|&x| x<bytes.len() as u64) else {continue;};
        if !seen.insert(p) {continue;}
        let i=Decoder::with_ip(64,&bytes[off as usize..],p,DecoderOptions::NONE).decode();
        if i.is_invalid() {continue;}
        for r in factory.info(&i).used_registers() {
            let reg=r.register().full_register();
            let name=format!("{:?}",reg);
            let write=matches!(r.access(),OpAccess::Write|OpAccess::CondWrite|OpAccess::ReadWrite|OpAccess::ReadCondWrite);
            let read=matches!(r.access(),OpAccess::Read|OpAccess::CondRead|OpAccess::ReadWrite|OpAccess::ReadCondWrite);
            let vector=name.strip_prefix("ZMM").and_then(|n|n.parse::<u8>().ok());
            if write && (matches!(reg,Register::RBX|Register::RBP|Register::RSI|Register::RDI|Register::R12|Register::R13|Register::R14|Register::R15) || vector.is_some_and(|n|(6..=15).contains(&n))) {writes.insert(name.clone());}
            if read && (matches!(reg,Register::RCX|Register::RDX|Register::R8|Register::R9) || vector.is_some_and(|n|n<4)) {args.insert(name);}
        }
        match i.flow_control() {
            FlowControl::Next|FlowControl::Call|FlowControl::IndirectCall=>pending.push(i.next_ip()),
            FlowControl::ConditionalBranch=>{pending.push(i.next_ip());pending.push(i.near_branch_target());},
            FlowControl::UnconditionalBranch=>pending.push(i.near_branch_target()),
            FlowControl::IndirectBranch=>{if let Some(t)=tables.get(&p){pending.extend(t.iter().copied());}},
            FlowControl::Return=>returns+=1,
            _=>{},
        }
    }
    (writes.into_iter().collect(),args.into_iter().collect(),returns)
}

// A424: path-sensitive bounds evidence over the speculative CFG.
fn mar424_guard(bytes: &[u8], ip: u64, site: u64, count: usize,
    tables: &std::collections::BTreeMap<u64, Vec<u64>>) -> (bool, usize, usize) {
    use iced_x86::{OpKind, InstructionInfoFactory, OpAccess, Register};
    use std::collections::BTreeSet;
    let mut d=Decoder::with_ip(64,bytes,ip,DecoderOptions::NONE);
    let mut linear=Vec::new(); while d.can_decode(){linear.push(d.decode());}
    let Some(k)=linear.iter().position(|i|i.ip()==site) else{return (false,0,1);};
    if k<2{return (false,0,1);}
    let index=linear[k-2].memory_index();
    if index==Register::None{return (false,0,1);}
    let mut factory=InstructionInfoFactory::new();
    // State: known upper bound, and immediately preceding matching CMP.
    let mut pending=vec![(ip,false,false)]; let mut seen=BTreeSet::new();
    let mut good=0; let mut bad=0; let mut incomplete=false;
    while let Some((p,mut bounded,cmp))=pending.pop(){
        if !seen.insert((p,bounded,cmp)){continue;}
        let Some(off)=p.checked_sub(ip).filter(|&n|n<bytes.len() as u64) else{incomplete=true;continue;};
        let i=Decoder::with_ip(64,&bytes[off as usize..],p,DecoderOptions::NONE).decode();
        if i.is_invalid(){incomplete=true;continue;}
        if p==site {if bounded{good+=1;}else{bad+=1;}}
        let writes=factory.info(&i).used_registers().iter().any(|r|r.register().full_register()==index.full_register() && matches!(r.access(),OpAccess::Write|OpAccess::CondWrite|OpAccess::ReadWrite|OpAccess::ReadCondWrite));
        if writes || matches!(i.flow_control(),FlowControl::Call|FlowControl::IndirectCall){bounded=false;}
        let next_cmp=i.mnemonic()==Mnemonic::Cmp && i.op0_kind()==OpKind::Register && i.op0_register()==index && match i.op1_kind(){OpKind::Immediate8to64=>i.immediate8to64()==count as i64-1,OpKind::Immediate32to64=>i.immediate32to64()==count as i64-1,_=>false};
        match i.flow_control(){
            FlowControl::Next|FlowControl::Call|FlowControl::IndirectCall=>pending.push((i.next_ip(),bounded,next_cmp)),
            FlowControl::ConditionalBranch=>{pending.push((i.next_ip(),bounded || (cmp && i.mnemonic()==Mnemonic::Ja),false));pending.push((i.near_branch_target(),bounded,false));},
            FlowControl::UnconditionalBranch=>pending.push((i.near_branch_target(),bounded,false)),
            FlowControl::IndirectBranch=>if let Some(t)=tables.get(&p){for &q in t{pending.push((q,bounded,false));}}else{incomplete=true;},
            FlowControl::Return|FlowControl::Exception|FlowControl::Interrupt=>{},
            _=>incomplete=true,
        }
    }
    (good>0 && bad==0 && !incomplete,good,bad)
}

// A427: identify the index at the memory read, before MOVSXD can overwrite it.
fn mar427_index_load(bytes:&[u8], ip:u64, site:u64)->Option<(u64,iced_x86::Register,iced_x86::Register)> {
    use iced_x86::{Register,OpKind};
    let mut d=Decoder::with_ip(64,bytes,ip,DecoderOptions::NONE);
    let mut ins=Vec::new(); while d.can_decode(){ins.push(d.decode());}
    let k=ins.iter().position(|i|i.ip()==site)?;
    if k<3{return None;}
    let (a,b,c,j)=(&ins[k-3],&ins[k-2],&ins[k-1],&ins[k]);
    if [a,b,c,j].iter().any(|i|i.is_invalid()) || a.mnemonic()!=Mnemonic::Lea || !a.is_ip_rel_memory_operand() || a.op0_kind()!=OpKind::Register ||
        b.mnemonic()!=Mnemonic::Movsxd || b.op0_kind()!=OpKind::Register || b.op1_kind()!=OpKind::Memory || b.memory_index_scale()!=4 || b.memory_displacement64()!=0 ||
        c.mnemonic()!=Mnemonic::Add || c.op0_kind()!=OpKind::Register || c.op1_kind()!=OpKind::Register || j.flow_control()!=FlowControl::IndirectBranch || j.op0_kind()!=OpKind::Register {return None;}
    let base=a.op0_register();let dst=b.op0_register();let index=b.memory_index();
    if index==Register::None || base==dst || base==index || b.memory_base()!=base || c.op0_register()!=dst || c.op1_register()!=base || j.op0_register()!=dst {return None;}
    Some((b.ip(),index,dst))
}

// A425: conservative unsigned interval evidence; speculative CFG, never authorization.
fn mar425_ranges(bytes:&[u8], ip:u64, site:u64, count:usize,
    tables:&std::collections::BTreeMap<u64,Vec<u64>>) -> (bool,usize,usize,bool,Vec<String>) {
    use iced_x86::{Register,OpKind,InstructionInfoFactory,OpAccess};
    use std::collections::{BTreeMap,BTreeSet};
    type Ranges=BTreeMap<u32,(u64,u64)>;
    fn key(r:Register)->u32 {r.full_register() as u32}
    fn imm(i:&iced_x86::Instruction)->Option<u64>{Some(match i.op1_kind(){
        OpKind::Immediate8=>i.immediate8() as u64,OpKind::Immediate16=>i.immediate16() as u64,
        OpKind::Immediate32=>i.immediate32() as u64,OpKind::Immediate64=>i.immediate64(),
        OpKind::Immediate8to32=>i.immediate8to32() as u32 as u64,
        OpKind::Immediate8to64=>i.immediate8to64() as u64,OpKind::Immediate32to64=>i.immediate32to64() as u64,_=>return None})}
    let Some((sample,index,_))=mar427_index_load(bytes,ip,site) else{return(false,0,1,true,vec![])};
    let mut factory=InstructionInfoFactory::new();
    let mut pending=vec![(ip,Ranges::new(),None::<(u32,u64)>)];
    let mut seen=BTreeSet::new();let(mut good,mut bad,mut incomplete)=(0,0,false);let mut evidence=BTreeSet::new();
    while let Some((p,mut ranges,cmp))=pending.pop(){
        if seen.len()>=20000 {incomplete=true;break;}
        if !seen.insert((p,ranges.clone(),cmp)){continue;}
        let Some(off)=p.checked_sub(ip).filter(|&n|n<bytes.len() as u64) else{incomplete=true;continue};
        let i=Decoder::with_ip(64,&bytes[off as usize..],p,DecoderOptions::NONE).decode();
        if i.is_invalid(){incomplete=true;continue;}
        if p==sample {match ranges.get(&key(index)){Some(&(lo,hi))=>{evidence.insert(format!("{index:?}=[{lo},{hi}]"));if hi<count as u64{good+=1}else{bad+=1}},None=>{bad+=1;evidence.insert(format!("{index:?}=unknown"));}}}
        let old=ranges.clone();
        for r in factory.info(&i).used_registers(){if matches!(r.access(),OpAccess::Write|OpAccess::CondWrite|OpAccess::ReadWrite|OpAccess::ReadCondWrite){ranges.remove(&key(r.register()));}}
        if i.op0_kind()==OpKind::Register {
            let dst=i.op0_register();let dk=key(dst);let wide=dst==dst.full_register();let d32=dst==dst.full_register32();
            if wide||d32 {
                let max=if d32{u32::MAX as u64}else{u64::MAX};
                let rhs=if i.op1_kind()==OpKind::Register{old.get(&key(i.op1_register())).copied()}else{imm(&i).map(|v|(v,v))};
                let v=match i.mnemonic(){
                    Mnemonic::Mov=>rhs.filter(|&(_,h)|h<=max),
                    Mnemonic::Movzx if i.op1_kind()==OpKind::Register=>{
                        let src=i.op1_register(); let bits=src.size()*8;
                        if bits==8||bits==16 {let cap=(1u64<<bits)-1;Some(old.get(&key(src)).copied().filter(|&(_,h)|h<=cap).unwrap_or((0,cap)))}else{None}
                    },
                    Mnemonic::Xor if i.op1_kind()==OpKind::Register && dst==i.op1_register()=>Some((0,0)),
                    Mnemonic::And=>imm(&i).filter(|&n|n<=max).map(|n|(0,n)),
                    Mnemonic::Add|Mnemonic::Sub=>old.get(&dk).copied().zip(imm(&i)).and_then(|((l,h),n)|{let (a,b)=if i.mnemonic()==Mnemonic::Add{(l.checked_add(n)?,h.checked_add(n)?)}else{(l.checked_sub(n)?,h.checked_sub(n)?)};if b<=max{Some((a,b))}else{None}}),
                    _=>None};
                if let Some(v)=v{ranges.insert(dk,v);}
            }
        }
        if matches!(i.flow_control(),FlowControl::Call|FlowControl::IndirectCall){ranges.clear();}
        let next_cmp=if i.mnemonic()==Mnemonic::Cmp && i.op0_kind()==OpKind::Register && i.op0_register()==i.op0_register().full_register(){imm(&i).map(|n|(key(i.op0_register()),n))}else{None};
        match i.flow_control(){
            FlowControl::Next|FlowControl::Call|FlowControl::IndirectCall=>pending.push((i.next_ip(),ranges,next_cmp)),
            FlowControl::ConditionalBranch=>{
                let mut fall=ranges.clone();let mut taken=ranges;
                if let Some((r,n))=cmp {let bound=match i.mnemonic(){Mnemonic::Ja=>Some((&mut fall,n)),Mnemonic::Jbe=>Some((&mut taken,n)),Mnemonic::Jae=>n.checked_sub(1).map(|v|(&mut fall,v)),Mnemonic::Jb=>n.checked_sub(1).map(|v|(&mut taken,v)),_=>None};if let Some((m,h))=bound{let prior=m.get(&r).copied().unwrap_or((0,u64::MAX));if prior.0<=h{m.insert(r,(prior.0,prior.1.min(h)));}else{m.remove(&r);}}}
                pending.push((i.next_ip(),fall,None));pending.push((i.near_branch_target(),taken,None));},
            FlowControl::UnconditionalBranch=>pending.push((i.near_branch_target(),ranges,None)),
            FlowControl::IndirectBranch=>if let Some(t)=tables.get(&p){for &q in t{pending.push((q,ranges.clone(),None));}}else{incomplete=true},
            FlowControl::Return|FlowControl::Exception|FlowControl::Interrupt=>{},_=>incomplete=true,
        }
    }
    (good>0&&bad==0&&!incomplete,good,bad,incomplete,evidence.into_iter().collect())
}


// A426: bounded last-writer evidence on the speculative CFG. No authorization.
fn mar426_provenance(bytes:&[u8], ip:u64, site:u64,
    tables:&std::collections::BTreeMap<u64,Vec<u64>>) -> (Vec<String>,bool) {
    use iced_x86::{InstructionInfoFactory,OpAccess};
    use std::collections::BTreeSet;
    let Some((sample,index,_))=mar427_index_load(bytes,ip,site) else{return(vec![],true)};
    let index=index.full_register();
    let mut pending=vec![(ip,None::<u64>)];
    let mut seen=BTreeSet::new(); let mut writers=BTreeSet::new();
    let mut incomplete=false; let mut factory=InstructionInfoFactory::new();
    while let Some((p,mut last))=pending.pop(){
        if seen.len()>=20000{incomplete=true;break;}
        if !seen.insert((p,last)){continue;}
        let Some(off)=p.checked_sub(ip).filter(|&n|n<bytes.len() as u64) else{incomplete=true;continue};
        let i=Decoder::with_ip(64,&bytes[off as usize..],p,DecoderOptions::NONE).decode();
        if i.is_invalid(){incomplete=true;continue;}
        if p==sample{writers.insert(last);}
        if factory.info(&i).used_registers().iter().any(|r|r.register().full_register()==index && matches!(r.access(),OpAccess::Write|OpAccess::CondWrite|OpAccess::ReadWrite|OpAccess::ReadCondWrite)) || matches!(i.flow_control(),FlowControl::Call|FlowControl::IndirectCall){last=Some(p);}
        match i.flow_control(){
            FlowControl::Next|FlowControl::Call|FlowControl::IndirectCall=>pending.push((i.next_ip(),last)),
            FlowControl::ConditionalBranch=>{pending.push((i.next_ip(),last));pending.push((i.near_branch_target(),last));},
            FlowControl::UnconditionalBranch=>pending.push((i.near_branch_target(),last)),
            FlowControl::IndirectBranch=>if let Some(t)=tables.get(&p){for &q in t{pending.push((q,last));}}else{incomplete=true},
            FlowControl::Return|FlowControl::Exception|FlowControl::Interrupt=>{},_=>incomplete=true,
        }
    }
    let mut out=Vec::new();
    for w in writers{if let Some(p)=w{let off=(p-ip) as usize;let i=Decoder::with_ip(64,&bytes[off..],p,DecoderOptions::NONE).decode();
        let mut ops=Vec::new();for n in 0..i.op_count(){ops.push(if i.op_kind(n)==iced_x86::OpKind::Register{format!("{:?}:{:?}",i.op_kind(n),i.op_register(n))}else{format!("{:?}",i.op_kind(n))});}
        out.push(format!("{index:?} writer=+{off:#x} mnemonic={:?} operands={ops:?} base={:?} index={:?} displacement={:#x} bytes={:02x?}",i.mnemonic(),i.memory_base(),i.memory_index(),i.memory_displacement64(),&bytes[off..off+i.len()]));
    }else{out.push(format!("{index:?} writer=entry"));}}
    (out,incomplete)
}

// Normalize vector aliases to the ABI-preserved low 128-bit lane; evidence only.
fn mar424_alias(name: &str)->String {
    for prefix in ["ZMM","YMM","XMM"] {if let Some(n)=name.strip_prefix(prefix){return format!("XMM{n}");}}
    name.to_string()
}

// Speculative CFG expansion: table bounds are candidates, not proven guards.

// A428: conservative symbolic preservation of entry GPR values through push/pop.
// Vector writes, other memory saves and calls remain explicitly inconclusive.
#[derive(Debug,Default)]
struct Mar428Evidence { returns:usize, restored:usize, unresolved:usize, incomplete:bool, reasons:std::collections::BTreeSet<String> }
fn mar428_preservation(bytes:&[u8],ip:u64,tables:&std::collections::BTreeMap<u64,Vec<u64>>)->Mar428Evidence {
    use iced_x86::{Register,OpKind,OpAccess,InstructionInfoFactory};
    use std::collections::{BTreeMap,BTreeSet};
    let regs=[Register::RBX,Register::RBP,Register::RDI,Register::RSI,Register::R12,Register::R13,Register::R14,Register::R15];
    let mut out=Mar428Evidence::default();
    // A bit means the register still contains its entry value.
    let mut pending=vec![(ip,0i64,255u16,BTreeMap::<i64,u16>::new(),false,None::<i64>)];
    let mut seen=BTreeSet::new();
    let mut factory=InstructionInfoFactory::new();
    while let Some((p,mut delta,mut mask,mut saved,mut uncertain,mut frame))=pending.pop(){
        if seen.len()>=20000 {out.incomplete=true;out.reasons.insert("state_limit".into());break;}
        if !seen.insert((p,delta,mask,saved.clone(),uncertain,frame)){continue;}
        let Some(off)=p.checked_sub(ip).filter(|&x|x<bytes.len() as u64) else {out.unresolved+=1;out.reasons.insert(format!("outside_extent ip={p:#x}"));continue;};
        let i=Decoder::with_ip(64,&bytes[off as usize..],p,DecoderOptions::NONE).decode();
        if i.is_invalid(){out.unresolved+=1;out.reasons.insert(format!("+{off:#x} invalid_instruction"));continue;}
        let flow=i.flow_control();
        let detail=|reason:&str| format!("+{off:#x} {reason} {:?} base={:?} index={:?} displacement={:#x}",i.mnemonic(),i.memory_base(),i.memory_index(),i.memory_displacement64());
        if flow==FlowControl::Return {out.returns+=1;if mask==255 && delta==0 && !uncertain && i.mnemonic()==Mnemonic::Ret && i.op_count()==0 {out.restored+=1;out.reasons.insert(format!("+{off:#x} restored_return mask={mask:#x} delta={delta}"));}else{out.unresolved+=1;out.reasons.insert(format!("+{off:#x} return mask={mask:#x} delta={delta} uncertain={uncertain}"));}continue;}
        let info=factory.info(&i);
        let mut writes=0u16;
        let mut rsp=false;
        for r in info.used_registers(){
            if !matches!(r.access(),OpAccess::Write|OpAccess::CondWrite|OpAccess::ReadWrite|OpAccess::ReadCondWrite){continue;}
            let reg=r.register().full_register();
            if let Some(n)=regs.iter().position(|&x|x==reg){writes|=1u16<<n;}
            if reg==Register::RSP{rsp=true;}
            let name=mar424_alias(&format!("{reg:?}"));
            if i.mnemonic()!=Mnemonic::Vzeroupper && name.strip_prefix("XMM").and_then(|x|x.parse::<u32>().ok()).is_some_and(|x|(6..=15).contains(&x)){uncertain=true;out.reasons.insert(detail(&format!("vector_write {name}")));}
        }
        if writes!=0 {out.reasons.insert(detail(&format!("nonvolatile_write mask={writes:#x}")));}
        let before=mask;
        let old_frame=frame;
        if writes & 2 != 0 {frame=None;}
        let stack_address=|base:Register,index:Register,disp:u64| -> Option<i64> {
            if index!=Register::None{return None;}
            let base=match base {Register::RSP=>Some(delta),Register::RBP=>old_frame,_=>None}?;
            base.checked_add(disp as i64)
        };
        let addr=stack_address(i.memory_base(),i.memory_index(),i.memory_displacement64());
        if i.op0_kind()==OpKind::Register && i.op0_register()==Register::RBP {
            if i.mnemonic()==Mnemonic::Lea {frame=addr;}
            if i.mnemonic()==Mnemonic::Mov && i.op1_kind()==OpKind::Register && i.op1_register()==Register::RSP {frame=Some(delta);}
        }
        mask &= !writes;
        let operand=if i.op0_kind()==OpKind::Register {regs.iter().position(|&x|x==i.op0_register()).map(|n|1u16<<n)}else{None};
        match flow {
            FlowControl::Call|FlowControl::IndirectCall=>{uncertain=true;saved.clear();out.reasons.insert(detail("call_effect_unverified"));},
            _=>match i.mnemonic(){
                Mnemonic::Push if i.stack_pointer_increment()==-8=>{delta-=8;saved.insert(delta,operand.filter(|b|before & *b!=0).unwrap_or(0));},
                Mnemonic::Pop if i.stack_pointer_increment()==8 && i.op0_kind()==OpKind::Register && i.op0_register()!=Register::RSP=>{if let Some(bit)=operand{if saved.get(&delta)==Some(&bit){mask|=bit;}}saved.remove(&delta);delta+=8;},
                Mnemonic::Add|Mnemonic::Sub if i.op0_kind()==OpKind::Register && i.op0_register()==Register::RSP=>{
                    let n=match i.op1_kind(){OpKind::Immediate8to64=>i.immediate8to64(),OpKind::Immediate32to64=>i.immediate32to64(),_=>{out.unresolved+=1;continue;}};
                    delta+=if i.mnemonic()==Mnemonic::Add{n}else{-n};saved.retain(|&k,_|k>=delta);
                },
                _=>{
                    if rsp{out.unresolved+=1;out.reasons.insert(detail("unsupported_rsp_write"));continue;}
                    // Restore only exact, full-width GPR loads from a known slot.
                    if i.mnemonic()==Mnemonic::Mov && i.op1_kind()==OpKind::Memory && i.memory_size().size()==8 {
                        if let (Some(bit),Some(a))=(operand,addr){if saved.get(&a)==Some(&bit){mask|=bit;}}
                    }
                    for m in info.used_memory().iter().filter(|m|matches!(m.access(),OpAccess::Write|OpAccess::CondWrite|OpAccess::ReadWrite|OpAccess::ReadCondWrite)) {
                        let width=m.memory_size().size() as i64;
                        if let Some(a)=stack_address(m.base(),m.index(),m.displacement()).filter(|_|width>0) {
                            if let Some(end)=a.checked_add(width) {
                                saved.retain(|&k,_|k.checked_add(8).is_some_and(|e|e<=a || k>=end));
                                if a>=delta && end<=0 && width==8 && i.mnemonic()==Mnemonic::Mov && i.op0_kind()==OpKind::Memory && i.op1_kind()==OpKind::Register && m.access()==OpAccess::Write {
                                    if let Some(n)=regs.iter().position(|&r|r==i.op1_register()) {let bit=1u16<<n;if before & bit!=0 {saved.insert(a,bit);}}
                                }
                                if a<delta || end>0 {uncertain=true;out.reasons.insert(detail("stack_write_outside_frame"));}
                                out.reasons.insert(detail("stack_write_modeled"));
                            }else{saved.clear();uncertain=true;}
                        }else{saved.clear();uncertain=true;out.reasons.insert(detail("memory_write_unmodeled")); let region=if i.is_ip_rel_memory_operand(){"global_candidate"}else if matches!(m.base(),Register::RCX|Register::RDX|Register::R8|Register::R9){"argument_register_unproven"}else{"unknown_pointer"};out.reasons.insert(detail(region));}
                    }
                },
            }
        }
        let targets=match flow{
            FlowControl::Next|FlowControl::Call|FlowControl::IndirectCall=>vec![i.next_ip()],
            FlowControl::ConditionalBranch=>vec![i.next_ip(),i.near_branch_target()],
            FlowControl::UnconditionalBranch=>vec![i.near_branch_target()],
            FlowControl::Exception if i.mnemonic()==Mnemonic::Ud2=>{out.reasons.insert(detail("terminal_ud2"));continue;},
            FlowControl::IndirectBranch=>{uncertain=true;out.reasons.insert(detail("speculative_indirect_edges"));match tables.get(&p){Some(t)=>t.clone(),None=>{out.unresolved+=1;continue;}}},
            _=>{out.unresolved+=1;out.reasons.insert(detail("unsupported_flow"));continue;}
        };
        for t in targets{pending.push((t,delta,mask,saved.clone(),uncertain,frame));}
    }
    out
}

// A4211: bounded straight-line leaf summaries; no calls are executed.
fn mar4211_leaf(bytes:&[u8], ip:u64)->bool {
    use iced_x86::{Register,OpAccess};
    let mut d=Decoder::with_ip(64,bytes,ip,DecoderOptions::NONE);
    let mut factory=iced_x86::InstructionInfoFactory::new();
    for _ in 0..64 {
        if !d.can_decode(){return false;}
        let i=d.decode();
        if i.is_invalid(){return false;}
        if i.mnemonic()==Mnemonic::Ret && i.op_count()==0{return true;}
        if i.flow_control()!=FlowControl::Next{return false;}
        // Explicit allowlist avoids hidden effects of unusual instructions.
        if !matches!(i.mnemonic(),Mnemonic::Mov|Mnemonic::Movzx|Mnemonic::Movsxd|Mnemonic::Lea|Mnemonic::Xor|Mnemonic::And|Mnemonic::Or|Mnemonic::Add|Mnemonic::Sub|Mnemonic::Cmp|Mnemonic::Test|Mnemonic::Nop){return false;}
        let info=factory.info(&i);
        let write=|a|matches!(a,OpAccess::Write|OpAccess::CondWrite|OpAccess::ReadWrite|OpAccess::ReadCondWrite);
        if info.used_memory().iter().any(|m|write(m.access())){return false;}
        for r in info.used_registers().iter().filter(|r|write(r.access())) {
            if !matches!(r.register().full_register(),Register::RAX|Register::RCX|Register::RDX|Register::R8|Register::R9|Register::R10|Register::R11){return false;}
        }
    }
    false
}
unsafe fn mar4211_calls(host:&Image,role:&str,f:usize,bytes:&[u8]) {
    use std::collections::BTreeMap;
    let mut cache=BTreeMap::<u64,bool>::new();
    let mut direct=0;let mut indirect=0;let mut candidates=0;
    let mut d=Decoder::with_ip(64,bytes,f as u64,DecoderOptions::NONE);
    while d.can_decode(){
        let i=d.decode();
        if i.flow_control()==FlowControl::IndirectCall{indirect+=1;continue;}
        if i.flow_control()!=FlowControl::Call{continue;}
        direct+=1;
        let target=i.near_branch_target();
        let ok=if let Some(&v)=cache.get(&target){v}else if cache.len()>=128{false}else{
            let mut raw=Vec::new();
            for n in 0..256u64 {
                let Some(a)=target.checked_add(n) else{break;};
                if !a.checked_sub(host.base as u64).is_some_and(|x|x<host.size as u64) || !executable(a as usize){break;}
                let Some(b)=read::<1>(a as usize) else{break;};raw.push(b[0]);
            }
            let v=mar4211_leaf(&raw,target);cache.insert(target,v);v
        };
        if ok{candidates+=1;}
        log(&format!("PAUSE06 MAR3 A4211 call host={} role={role} site={:#x} target={target:#x} leaf_candidate={ok} authorization=unchanged",host.name,i.ip()-f as u64));
    }
    log(&format!("PAUSE06 MAR3 A4211 calls host={} role={role} direct={direct} indirect={indirect} leaf_candidates={candidates} cached={} scan=linear diagnostic_only=true authorization=unchanged",host.name,cache.len()));
}


// A45: bounded, path-sensitive argument origin candidates; never authorizes calls.
#[derive(Debug,Default)]
struct Mar45Evidence {
    calls: std::collections::BTreeSet<(u64,String)>,
    stores: std::collections::BTreeSet<(u64,String,u64,usize)>,
    returns: std::collections::BTreeSet<String>,
    unresolved: usize, incomplete: bool,
}
fn mar45_resource(bytes:&[u8],ip:u64,tables:&std::collections::BTreeMap<u64,Vec<u64>>)->Mar45Evidence {
    use iced_x86::{Register,OpKind,OpAccess,InstructionInfoFactory};
    use std::collections::{BTreeMap,BTreeSet};
    let args=[Register::RCX,Register::RDX,Register::R8,Register::R9];
    let mut initial=BTreeMap::new();
    for (n,r) in args.iter().enumerate(){initial.insert(*r as u32,format!("arg{}",n+1));}
    let mut pending=vec![(ip,initial)];
    let mut seen=BTreeSet::new();
    let mut out=Mar45Evidence::default();
    let mut factory=InstructionInfoFactory::new();
    while let Some((p,mut origins))=pending.pop(){
        if seen.len()>=20000 {out.incomplete=true;break;}
        if !seen.insert((p,origins.clone())){continue;}
        let Some(off)=p.checked_sub(ip).filter(|&x|x<bytes.len() as u64) else {out.unresolved+=1;continue;};
        let i=Decoder::with_ip(64,&bytes[off as usize..],p,DecoderOptions::NONE).decode();
        if i.is_invalid(){out.unresolved+=1;continue;}
        let origin=|r:Register| origins.get(&(r.full_register() as u32)).cloned().unwrap_or_else(||"unknown".into());
        let flow=i.flow_control();
        if flow==FlowControl::Return {out.returns.insert(origin(Register::RAX));continue;}
        let info=factory.info(&i);
        for m in info.used_memory(){
            if matches!(m.access(),OpAccess::Write|OpAccess::CondWrite|OpAccess::ReadWrite|OpAccess::ReadCondWrite) && m.index()==Register::None {
                let src=origin(m.base());
                if src.starts_with("arg") || src.starts_with("call_return") {out.stores.insert((off,src,m.displacement(),m.memory_size().size()));}
            }
        }
        let call=matches!(flow,FlowControl::Call|FlowControl::IndirectCall);
        if call {
            let a:Vec<_>=args.iter().map(|r|origin(*r)).collect();
            out.calls.insert((off,format!("kind={flow:?} args={a:?}")));
        }
        let copy=if i.mnemonic()==Mnemonic::Mov && i.op0_kind()==OpKind::Register && i.op1_kind()==OpKind::Register && i.op0_register()==i.op0_register().full_register() && i.op1_register()==i.op1_register().full_register(){Some((i.op0_register() as u32,origin(i.op1_register())))}else{None};
        for r in info.used_registers(){if matches!(r.access(),OpAccess::Write|OpAccess::CondWrite|OpAccess::ReadWrite|OpAccess::ReadCondWrite){origins.remove(&(r.register().full_register() as u32));}}
        if let Some((r,o))=copy {if o!="unknown"{origins.insert(r,o);}}
        if call {
            // No callee preservation assumed, including nonvolatile registers.
            origins.clear();origins.insert(Register::RAX as u32,format!("call_return@{off:#x}"));
        }
        let targets=match flow {
            FlowControl::Next|FlowControl::Call|FlowControl::IndirectCall=>vec![i.next_ip()],
            FlowControl::ConditionalBranch=>vec![i.next_ip(),i.near_branch_target()],
            FlowControl::UnconditionalBranch=>vec![i.near_branch_target()],
            FlowControl::IndirectBranch=>match tables.get(&p){Some(t)=>t.clone(),None=>{out.unresolved+=1;continue;}},
            FlowControl::Exception if i.mnemonic()==Mnemonic::Ud2=>continue,
            _=>{out.unresolved+=1;continue;}
        };
        for t in targets {pending.push((t,origins.clone()));}
    }
    out
}
fn mar45_report(host:&Image,role:&str,f:usize,bytes:&[u8],tables:&std::collections::BTreeMap<u64,Vec<u64>>) {
    let e=mar45_resource(bytes,f as u64,tables);
    log(&format!("PAUSE06 MAR3 A45 host={} role={role} candidate_tables={} call_states={} origin_stores={} return_origins={:?} unresolved={} incomplete={} coverage=speculative lifetime=unverified authorization=unchanged",host.name,tables.len(),e.calls.len(),e.stores.len(),e.returns,e.unresolved,e.incomplete));
    for (off,src,disp,width) in e.stores.iter().take(100){log(&format!("PAUSE06 MAR3 A45 store host={} role={role} offset={off:#x} origin={src} displacement={disp:#x} width={width} provenance=candidate",host.name));}
    if matches!(role,"bridge"|"guest:0x230"|"placed:0x428") {for (off,detail) in e.calls.iter().take(160){log(&format!("PAUSE06 MAR3 A45 call host={} role={role} offset={off:#x} {detail} contract=unverified",host.name));}}
}

unsafe fn mar422_report(host: &Image, role: &str, f: usize, bytes: &[u8]) {
    use std::collections::{BTreeMap, BTreeSet};
    let mut boundaries = BTreeSet::new();
    let mut d = Decoder::with_ip(64, bytes, f as u64, DecoderOptions::NONE);
    while d.can_decode() { let i = d.decode(); if !i.is_invalid() { boundaries.insert(i.ip()); } }
    let mut tables = BTreeMap::new();
    let mut rejected = 0usize;
    for (site, table, count) in mar421_tables(bytes, f as u64) {
        let mut targets = Vec::new();
        for i in 0..count {
            let Some(addr) = table.checked_add((i*4) as u64) else { break; };
            if !addr.checked_sub(host.base as u64).and_then(|x| x.checked_add(4)).is_some_and(|x| x <= host.size as u64) { break; }
            let Some(raw) = read::<4>(addr as usize) else { break; };
            let Some(target) = table.checked_add_signed(i32::from_le_bytes(raw) as i64) else { break; };
            if !boundaries.contains(&target) || !executable(target as usize) { break; }
            targets.push(target);
        }
        if targets.len() == count && !targets.is_empty() { targets.sort_unstable(); targets.dedup(); tables.insert(site, targets); }
        else { rejected += 1; }
    }
    mar45_report(host,role,f,bytes,&tables);
    let stack = mar422_stack(bytes, f as u64, &tables);
    mar4211_calls(host,role,f,bytes);
    let preservation=mar428_preservation(bytes,f as u64,&tables);
    let candidate=preservation.returns>0 && preservation.returns==preservation.restored && preservation.unresolved==0 && !preservation.incomplete;
    log(&format!("PAUSE06 MAR3 A4211 host={} role={role} preservation_candidate={candidate} returns={} restored={} unresolved={} incomplete={} argument_contract=unverified abi=unverified authorization=unchanged",host.name,preservation.returns,preservation.restored,preservation.unresolved,preservation.incomplete));
    log(&format!("PAUSE06 MAR3 A4211 reasons host={} role={role} reasons={} authorization=unchanged",host.name,preservation.reasons.len()));
    for reason in preservation.reasons.iter().filter(|r|r.contains("return mask=") || r.contains("restored_return")).chain(preservation.reasons.iter().filter(|r|!r.contains("return mask=") && !r.contains("restored_return")).take(100)) { log(&format!("PAUSE06 MAR3 A4211 detail host={} role={role} {reason}",host.name)); }
    let mut proven = 0usize;
    for (site, _, count) in mar421_tables(bytes, f as u64) {
        let local = tables.contains_key(&site) && mar423_guard(bytes, f as u64, site, count, &tables);
        if local { proven += 1; }
        log(&format!("PAUSE06 MAR3 A423 role={role} site={:#x} entries={count} local_guard={local} authorization=unchanged", site-f as u64));
    }
    let (writes,args,returns)=mar423_register_evidence(bytes,f as u64,&tables);
    for (site, _, count) in mar421_tables(bytes,f as u64) {
        if let Some((load,index,target))=mar427_index_load(bytes,f as u64,site) {
            log(&format!("PAUSE06 MAR3 A427 host={} role={role} site={:#x} load={:#x} index={index:?} target={target:?} alias={} sample=before_load authorization=unchanged",host.name,site-f as u64,load-f as u64,index==target));
        }
        let (writers,provenance_incomplete)=mar426_provenance(bytes,f as u64,site,&tables);
        log(&format!("PAUSE06 MAR3 A427 provenance host={} role={role} site={:#x} writers={writers:?} incomplete={provenance_incomplete} authorization=unchanged",host.name,site-f as u64));
        let (range_candidate,good,bad,incomplete,evidence)=mar425_ranges(bytes,f as u64,site,count,&tables);
        log(&format!("PAUSE06 MAR3 A427 range host={} role={role} site={:#x} entries={count} range_candidate={range_candidate} bounded={good} unbounded={bad} incomplete={incomplete} intervals={evidence:?} authorization=unchanged",host.name,site-f as u64));
        let (candidate,bounded,unbounded)=mar424_guard(bytes,f as u64,site,count,&tables);
        log(&format!("PAUSE06 MAR3 A424 role={role} site={:#x} entries={count} cfg_guard_candidate={candidate} bounded_states={bounded} unbounded_states={unbounded} authorization=unchanged",site-f as u64));
    }
    let aliases:Vec<_>=writes.iter().map(|s|mar424_alias(s)).collect();
    let arg_aliases:Vec<_>=args.iter().map(|s|mar424_alias(s)).collect();
    log(&format!("PAUSE06 MAR3 A424 host={} role={role} nonvolatile_low_lane_writes={aliases:?} argument_alias_reads={arg_aliases:?} preservation=unverified provenance=unverified abi=unverified authorization=unchanged",host.name));
    log(&format!("PAUSE06 MAR3 A423 host={} role={role} tables={} local_guards={proven} nonvolatile_writes={writes:?} argument_register_reads={args:?} return_sites={returns} preservation=unverified argument_contract=unverified abi=unverified authorization=unchanged",host.name,tables.len()));
    let reached = stack.indirect_sites.iter().filter(|(p,_)| tables.contains_key(p)).count();
    for &(p, delta) in &stack.indirect_sites {
        log(&format!("PAUSE06 MAR3 A422 role={role} site={:#x} delta={delta} candidate_edges={} guard=unproven authorization=unchanged", p-f as u64, tables.get(&p).map_or(0, |v| v.len())));
    }
    let candidate = stack.returns > 0 && stack.returns == stack.balanced && stack.calls == stack.aligned_calls && stack.unknown == 0 && stack.conflicts == 0 && stack.invalid == 0;
    log(&format!("PAUSE06 MAR3 A422 host={} role={role} tables={} reached={reached} rejected={rejected} speculative_stack_candidate={candidate} stack={stack:?} guard=unproven abi=unverified authorization=unchanged", host.name, tables.len()));
}

// A43: observed working LARP baseline; comparison only, never authorization.
fn mar43_compare(role: &str, e: &Mar3Evidence, stack: &Mar42Stack) -> Option<String> {
    let (fp, ins, ret, direct, indirect, branches, rip, extent) = match role {
        "guest:0x18" => (0x527e015033be9d5du64, 164, 1, 5, 1, 0, 15, 647),
        "guest:0x80" => (0x8d9158ed60287414u64, 158, 1, 11, 0, 0, 10, 650),
        "guest:0x88" => (0x49d19556ff528419u64, 36, 1, 2, 0, 0, 1, 139),
        "guest:0x90" => (0x51885070e502d1f4u64, 49, 1, 2, 0, 0, 1, 191),
        "guest:0xa0" => (0x07f5b0b761621376u64, 24, 1, 0, 0, 0, 0, 94),
        "guest:0xa8" => (0x782e5839d85d43deu64, 24, 1, 0, 0, 0, 0, 94),
        "guest:0x230" => (0x53b2f6b56393e5abu64, 123, 1, 7, 0, 0, 1, 510),
        "guest:0x238" => (0x48c823fc977f6791u64, 72, 1, 2, 0, 0, 1, 295),
        "placed:0x428" => (0x79300b41baa484c2u64, 740, 1, 34, 1, 1, 42, 4213),
        "bridge" => (0x6f4c62f775fb3fafu64, 296, 1, 7, 9, 1, 28, 1693),
        _ => return None,
    };
    let structural = e.invalid == 0 && e.external_edges == 0 && e.rip_outside == 0 && e.returns > 0;
    let stack_ok = stack.returns > 0 && stack.returns == stack.balanced && stack.calls == stack.aligned_calls && stack.unknown == 0 && stack.conflicts == 0 && stack.invalid == 0;
    Some(format!("baseline=larp_family2 fingerprint_equal={} structural={structural} stack_candidate={stack_ok} instructions={}/{} returns={}/{} direct={}/{} indirect={}/{} branches={}/{} rip={}/{} extent={}/{} equivalence=unverified authorization=unchanged", e.fingerprint==fp,e.instructions,ins,e.returns,ret,e.direct_calls,direct,e.indirect_calls,indirect,e.indirect_branches,branches,e.rip_refs,rip,e.extent,extent))
}

// A44: reachable instruction evidence, not a proof of pointer provenance or ABI.
#[derive(Debug, Default)]
struct Mar44Contract {
    fields: std::collections::BTreeSet<(u64,usize)>,
    tags: std::collections::BTreeSet<u32>,
    argument_reads: std::collections::BTreeSet<String>,
    argument_writes: std::collections::BTreeSet<String>,
    call_sites: std::collections::BTreeSet<(u64,String)>,
    indirect_sites: std::collections::BTreeSet<u64>,
    unresolved: usize,
}
fn mar44_contract(bytes:&[u8],ip:u64)->Mar44Contract {
    use iced_x86::{Register,OpKind,OpAccess,InstructionInfoFactory};
    let mut out=Mar44Contract::default();
    let mut pending=vec![ip];
    let mut seen=std::collections::BTreeSet::new();
    let mut factory=InstructionInfoFactory::new();
    while let Some(p)=pending.pop(){
        if !seen.insert(p){continue;}
        let Some(off)=p.checked_sub(ip).filter(|&x|x<bytes.len() as u64) else {out.unresolved+=1;continue;};
        let i=Decoder::with_ip(64,&bytes[off as usize..],p,DecoderOptions::NONE).decode();
        if i.is_invalid(){out.unresolved+=1;continue;}
        let info=factory.info(&i);
        for r in info.used_registers(){
            let reg=r.register().full_register();
            if !matches!(reg,Register::RCX|Register::RDX|Register::R8|Register::R9){continue;}
            if matches!(r.access(),OpAccess::Read|OpAccess::CondRead|OpAccess::ReadWrite|OpAccess::ReadCondWrite){out.argument_reads.insert(format!("{reg:?}"));}
            if matches!(r.access(),OpAccess::Write|OpAccess::CondWrite|OpAccess::ReadWrite|OpAccess::ReadCondWrite){out.argument_writes.insert(format!("{reg:?}"));}
        }
        for m in info.used_memory(){
            if m.base()==Register::R9 && m.index()==Register::None && matches!(m.access(),OpAccess::Write|OpAccess::CondWrite|OpAccess::ReadWrite|OpAccess::ReadCondWrite){
                out.fields.insert((m.displacement(),m.memory_size().size()));
            }
        }
        if i.mnemonic()==Mnemonic::Mov && i.op0_kind()==OpKind::Memory && i.memory_base()==Register::R9 && i.memory_index()==Register::None && i.memory_displacement64()==0 && i.op1_kind()==OpKind::Immediate32 {out.tags.insert(i.immediate32());}
        match i.flow_control(){
            FlowControl::Next=>pending.push(i.next_ip()),
            FlowControl::Call|FlowControl::IndirectCall=>{out.call_sites.insert((off,format!("{:?}",i.flow_control())));pending.push(i.next_ip());},
            FlowControl::ConditionalBranch=>{pending.push(i.next_ip());pending.push(i.near_branch_target());},
            FlowControl::UnconditionalBranch=>pending.push(i.near_branch_target()),
            FlowControl::Return=>{},
            FlowControl::Exception if i.mnemonic()==Mnemonic::Ud2=>{},
            FlowControl::IndirectBranch=>{out.indirect_sites.insert(off);out.unresolved+=1;},
            _=>out.unresolved+=1,
        }
    }
    out
}
fn mar44_report(host:&Image,role:&str,f:usize,bytes:&[u8]){
    let e=mar44_contract(bytes,f as u64);
    let expected:std::collections::BTreeSet<(u64,usize)>=[(0,4),(4,4),(8,8),(16,16),(32,8)].into_iter().collect();
    let tag=match role {"guest:0xa0"=>Some(0x56545276u32),"guest:0xa8"=>Some(0x56534476u32),_=>None};
    if let Some(tag)=tag {
        log(&format!("PAUSE06 MAR3 A44 host={} role={role} descriptor_fields_match={} tag_match={} fields={:?} tags={:?} unresolved={} provenance=unverified path_coverage=partial authorization=unchanged",host.name,e.fields==expected,e.tags.len()==1&&e.tags.contains(&tag),e.fields,e.tags,e.unresolved));
    }
    log(&format!("PAUSE06 MAR3 A44 host={} role={role} argument_reads={:?} argument_writes={:?} calls={} indirect_sites={:?} unresolved={} forwarding=unverified authorization=unchanged",host.name,e.argument_reads,e.argument_writes,e.call_sites.len(),e.indirect_sites,e.unresolved));
    if matches!(role,"bridge"|"guest:0x230") {
        for (off,kind) in &e.call_sites {log(&format!("PAUSE06 MAR3 A44 call host={} role={role} offset={off:#x} kind={kind} contract=unverified",host.name));}
    }
}

unsafe fn mar3_a3_report(host: &Image, role: &str, f: usize, bytes: &[u8], unwind: bool) {
    let e = mar3_decode(bytes, f as u64, host.base as u64, host.size as u64);
    let stack = mar42_stack(bytes, f as u64);
    if let Some(comparison) = mar43_compare(role, &e, &stack) {
        log(&format!("PAUSE06 MAR3 A43 host={} role={role} {comparison}",host.name));
    }
    mar44_report(host,role,f,bytes);
    mar421_report(host,role,f,bytes,&stack);
    mar422_report(host,role,f,bytes);
    let stack_candidate = stack.returns > 0 && stack.returns == stack.balanced && stack.calls == stack.aligned_calls && stack.unknown == 0 && stack.conflicts == 0 && stack.invalid == 0;
    log(&format!("PAUSE06 MAR3 A42 host={} role={role} stack_candidate={stack_candidate} stack={stack:?} abi=unverified authorization=unchanged", host.name));
    let leaf_candidate = !unwind && e.returns > 0 && e.direct_calls == 0 && e.indirect_calls == 0 && e.indirect_branches == 0 && e.external_edges == 0 && e.invalid == 0;
    let structural = e.instructions > 0 && e.returns > 0 && e.invalid == 0 && e.external_edges == 0 && e.rip_outside == 0 && (unwind || leaf_candidate);
    log(&format!("PAUSE06 MAR3 A4 host={} role={role} rva={:#x} fingerprint={:016x} instructions={} returns={} calls={}/{} indirect_branches={} rip_refs={} extent={} structural={structural} abi=unverified authorization=unchanged", host.name, f-host.base, e.fingerprint, e.instructions, e.returns, e.direct_calls, e.indirect_calls, e.indirect_branches, e.rip_refs, e.extent));
    log(&format!("PAUSE06 MAR3 A3 role={role} unwind={unwind} leaf_candidate={leaf_candidate} evidence={e:?} diagnostic_only=true"));
}
#[cfg(test)]
mod mar3_a3_tests {
    use super::*;
    #[test] fn a45_origin_copy() {
        let e=mar45_resource(&[0x4c,0x89,0xc8,0x48,0x89,0x10,0xc3],0x1000,&std::collections::BTreeMap::new());
        assert!(e.stores.contains(&(3,"arg4".into(),0,8)));
        assert!(e.returns.contains("arg4"));
    }
    #[test] fn a45_origin_clobber() {
        let e=mar45_resource(&[0x45,0x31,0xc9,0x49,0x89,0x11,0xc3],0x1000,&std::collections::BTreeMap::new());
        assert!(e.stores.is_empty());
    }
    #[test] fn a45_table_candidate() {
        let mut t=std::collections::BTreeMap::new();t.insert(0x1000,vec![0x1002]);
        let e=mar45_resource(&[0xff,0xe0,0xc3],0x1000,&t);
        assert_eq!(e.unresolved,0);assert!(e.returns.contains("unknown"));
    }
    #[test] fn a44_descriptor_field() {
        let e=mar44_contract(&[0x41,0xc7,0x01,0x76,0x52,0x54,0x56,0xc3],0x1000);
        assert!(e.fields.contains(&(0,4)));
        assert!(e.tags.contains(&0x56545276));
        assert_eq!(e.unresolved,0);
    }
    #[test] fn a44_unreachable_store() {
        let e=mar44_contract(&[0xeb,0x07,0x41,0xc7,0x01,0x76,0x52,0x54,0x56,0xc3],0x1000);
        assert!(e.fields.is_empty());
    }
    #[test] fn a4211_leaf_contract() {
        assert!(mar4211_leaf(&[0x31,0xc0,0xc3],0x1000));
        assert!(!mar4211_leaf(&[0x31,0xdb,0xc3],0x1000));
        assert!(!mar4211_leaf(&[0x48,0x89,0x01,0xc3],0x1000));
        assert!(!mar4211_leaf(&[0xe8,0,0,0,0,0xc3],0x1000));
    }
    #[test] fn a4210_vzeroupper() {
        let e=mar428_preservation(&[0xc5,0xf8,0x77,0xc3],0,&std::collections::BTreeMap::new());
        assert_eq!(e.restored,1);
    }
    #[test] fn a4210_stack_mov() {
        let e=mar428_preservation(&[0x48,0x83,0xec,0x28,0x48,0x89,0x5c,0x24,0x20,0x31,0xdb,0x48,0x8b,0x5c,0x24,0x20,0x48,0x83,0xc4,0x28,0xc3],0,&std::collections::BTreeMap::new());
        assert_eq!(e.restored,1);
    }
    #[test] fn a4210_overlap() {
        let e=mar428_preservation(&[0x48,0x83,0xec,0x28,0x48,0x89,0x5c,0x24,0x20,0x31,0xdb,0xc6,0x44,0x24,0x24,0x00,0x48,0x8b,0x5c,0x24,0x20,0x48,0x83,0xc4,0x28,0xc3],0,&std::collections::BTreeMap::new());
        assert_eq!(e.restored,0);
    }
    #[test] fn a429_memory_diagnostic() {
        let e=mar428_preservation(&[0x48,0x89,0x19,0xc3],0,&std::collections::BTreeMap::new());
        assert!(e.reasons.iter().any(|r|r.contains("memory_write_unmodeled")));
        assert_eq!(e.restored,0);
    }
    #[test] fn a428_push_pop() {
        let e=mar428_preservation(&[0x53,0x31,0xdb,0x5b,0xc3],0,&std::collections::BTreeMap::new());
        assert_eq!(e.restored,1);
    }
    #[test] fn a428_clobber() {
        let e=mar428_preservation(&[0x31,0xdb,0xc3],0,&std::collections::BTreeMap::new());
        assert_eq!(e.restored,0);
    }
    #[test] fn a427_index_overwritten_by_load() {
        let b=[0x49,0x83,0xf8,0x03,0x77,0x11,0x4c,0x8d,0x0d,0,0,0,0,0x4f,0x63,0x04,0x81,0x4d,0x01,0xc8,0x41,0xff,0xe0,0xc3];
        use iced_x86::Register;
        assert_eq!(mar427_index_load(&b,0x1000,0x1014),Some((0x100d,Register::R8,Register::R8)));
        let mut t=std::collections::BTreeMap::new();t.insert(0x1014,vec![0x1017]);
        let (ok,_,bad,incomplete,e)=mar425_ranges(&b,0x1000,0x1014,4,&t);
        assert!(ok && bad==0 && !incomplete);assert!(e.contains(&"R8=[0,3]".to_string()));
        let mut bad=b;bad[17]=0x90;assert!(mar427_index_load(&bad,0x1000,0x1014).is_none());
    }
    #[test] fn a424_aliases() { assert_eq!(mar424_alias("ZMM6"),"XMM6"); assert_eq!(mar424_alias("RBX"),"RBX"); }
    #[test] fn a424_guard_path() {
        let b=[0x48,0x83,0xf9,0x0c,0x77,0x10,0x48,0x8d,0x15,0,0,0,0,0x4c,0x63,0x04,0x8a,0x49,0x01,0xd0,0x41,0xff,0xe0,0xc3];
        let mut t=std::collections::BTreeMap::new(); t.insert(0x1014,vec![0x1017]);
        // JA targets the last byte of JMP in this fixture; no proof is allowed.
        assert!(!mar424_guard(&b,0x1000,0x1014,13,&t).0);
    }
    #[test] fn guard_rejects_bypass() {
        let b=[0x48,0x83,0xf9,0x0c,0x77,0x11,0x48,0x8d,0x15,0,0,0,0,0x4c,0x63,0x04,0x8a,0x49,0x01,0xd0,0x41,0xff,0xe0,0xc3];
        let mut t=std::collections::BTreeMap::new();
        assert!(mar423_guard(&b,0x1000,0x1014,13,&t));
        t.insert(0x1014,vec![0x1006]);
        assert!(!mar423_guard(&b,0x1000,0x1014,13,&t));
        assert!(!mar423_guard(&b,0x1000,0x1014,12,&t));
    }
    #[test] fn register_evidence_is_not_preservation() {
        let (w,a,r)=mar423_register_evidence(&[0x48,0x89,0xcb,0xc3],0x1000,&std::collections::BTreeMap::new());
        assert!(w.contains(&"RBX".to_string())); assert!(a.contains(&"RCX".to_string())); assert_eq!(r,1);
    }
    #[test] fn speculative_indirect_edges() {
        let b = [0xff,0xe0,0xc3];
        let mut t = std::collections::BTreeMap::new();
        t.insert(0x1000, vec![0x1002]);
        let e = mar422_stack(&b, 0x1000, &t);
        assert_eq!((e.returns,e.balanced,e.unknown),(1,1,0));
        assert_eq!(mar42_stack(&b,0x1000).unknown,1);
    }
    #[test] fn speculative_overlap_rejected() {
        let b = [0xff,0xe0,0xc3];
        let mut t = std::collections::BTreeMap::new();
        t.insert(0x1000, vec![0x1001]);
        assert!(mar422_stack(&b,0x1000,&t).invalid > 0);
    }
    #[test] fn relative_table_candidate() {
        let b=[0x48,0x83,0xf9,0x0c,0x77,0x11,0x48,0x8d,0x15,0,0,0,0,0x4c,0x63,0x04,0x8a,0x49,0x01,0xd0,0x41,0xff,0xe0,0xc3];
        assert_eq!(mar421_tables(&b,0x1000),vec![(0x1014,0x100d,13)]);
        let mut bad=b; bad[4]=0x74; assert!(mar421_tables(&bad,0x1000).is_empty());
    }
    #[test] fn stack_balanced_call() {
        let e = mar42_stack(&[0x48,0x83,0xec,0x28,0xe8,0,0,0,0,0x48,0x83,0xc4,0x28,0xc3], 0x1000);
        assert_eq!((e.returns,e.balanced,e.calls,e.aligned_calls,e.unknown),(1,1,1,1,0));
    }
    #[test] fn stack_unbalanced() {
        let e = mar42_stack(&[0x50,0xc3], 0x1000);
        assert_eq!((e.returns,e.balanced),(1,0));
    }
    #[test] fn stack_unknown_write() {
        let e = mar42_stack(&[0x48,0x89,0xc4,0xc3], 0x1000);
        assert_eq!(e.unknown,1);
    }
    #[test] fn fingerprint_ignores_immediate_values() {
        let a=mar3_decode(&[0xb8,1,0,0,0,0xc3],0x1000,0x1000,0x100);
        let b=mar3_decode(&[0xb8,2,0,0,0,0xc3],0x2000,0x2000,0x100);
        let c=mar3_decode(&[0xb9,2,0,0,0,0xc3],0x2000,0x2000,0x100);
        assert_eq!(a.fingerprint,b.fingerprint);
        assert_ne!(a.fingerprint,c.fingerprint);
    }
    #[test] fn avx_leaf() {
        let e=mar3_decode(&[0xc5,0xf8,0x57,0xc0,0xc3,0xcc],0x1000,0x1000,0x100);
        assert_eq!((e.instructions,e.returns,e.extent,e.invalid),(2,1,5,0));
    }
    #[test] fn branch_into_instruction() {
        let e=mar3_decode(&[0x74,0x01,0x31,0xc0,0xc3],0x1000,0x1000,0x100);
        assert!(e.invalid>0);
    }
    #[test] fn truncated() { assert!(mar3_decode(&[0xc5],0,0,1).invalid>0); }
    #[test] fn external_branch() { assert_eq!(mar3_decode(&[0xeb,0x7f],0,0,2).external_edges,1); }
}
