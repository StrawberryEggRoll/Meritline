//! Sony input report layout shared by the private reader and the LARP-only gate.
//! DS4: USB/basic BT 0x01, full BT 0x11. DS5: USB 0x01, full BT 0x31.
#[derive(Clone,Copy)]
struct Layout { sticks:usize, triggers:usize, buttons:usize, touch:usize, full_bt:bool, ds4:bool }
fn layout(pid:u32,r:&[u8])->Option<Layout>{
    let id=*r.first()?;
    let ds4=matches!(pid,0x05c4|0x09cc|0x0ba0);
    let ds5=matches!(pid,0x0ce6|0x0df2);
    let (sticks,triggers,buttons,touch,full_bt)=match (ds4,ds5,id,r.len()){
        (true,_,1,10|64|78)=>(1,8,5,if r.len()==64{33}else{0},false),
        (true,_,0x11,78)=>(3,10,7,35,true),
        (_,true,1,64)=>(1,5,8,33,false),
        (_,true,1,10|78)=>(1,8,5,0,false),
        (_,true,0x31,78)=>(2,6,9,34,true),
        _=>return None,
    };
    if r.len()<buttons+3||r.len()<triggers+2||r.len()<sticks+4{return None;}
    Some(Layout{sticks,triggers,buttons,touch,full_bt,ds4})
}
/// Left stick as x, y bytes: 0 is left or up, 128 is centred.
pub(crate) fn left_stick(pid:u32,r:&[u8])->Option<(u8,u8)>{let at=layout(pid,r)?.sticks;Some((r[at],r[at+1]))}
pub(crate) fn button_offset(pid:u32,r:&[u8])->Option<usize>{Some(layout(pid,r)?.buttons)}
fn crc(r:&[u8])->u32 {let mut c=!0u32;for b in std::iter::once(&0xa1u8).chain(r){c^=*b as u32;for _ in 0..8{c=(c>>1)^(0xedb88320 & (c&1).wrapping_neg());}} !c}
// R45M: consume Cross only, preserving all other report fields.
pub(crate) fn cross_down(pid:u32,r:&[u8])->Option<bool>{
    Some(r[layout(pid,r)?.buttons]&0x20!=0)
}
pub(crate) fn clear_cross(pid:u32,r:&mut[u8])->bool{
    let Some(l)=layout(pid,r) else{return false;};
    r[l.buttons]&=!0x20;
    if l.full_bt {let c=crc(&r[..74]);r[74..78].copy_from_slice(&c.to_le_bytes());}
    true
}
pub(crate) fn neutralize_report(pid:u32,r:&mut[u8])->bool{
    let Some(l)=layout(pid,r) else{return false;};
    r[l.sticks..l.sticks+4].fill(128);
    r[l.triggers..l.triggers+2].fill(0);
    r[l.buttons]=8;r[l.buttons+1]=0;
    // Preserve sequence/reserved bits, clear PS/touch/mute bits.
    r[l.buttons+2]&=if l.ds4{0xfc}else{0xf8};
    if l.touch!=0 {
        if l.ds4 {r[l.touch]=0;}
        else if r.len()>=l.touch+8 {r[l.touch]|=0x80;r[l.touch+4]|=0x80;}
    }
    if l.full_bt {let c=crc(&r[..74]);r[74..78].copy_from_slice(&c.to_le_bytes());}
    true
}
#[cfg(test)] mod tests{
 use super::*;
 #[test]fn all_known_report_layouts(){
   for (pid,id,len,s,t,b) in [(0x05c4,1,64,1,8,5),(0x09cc,0x11,78,3,10,7),(0x09cc,1,10,1,8,5),(0x0ce6,1,64,1,5,8),(0x0df2,0x31,78,2,6,9),(0x0ce6,1,78,1,8,5)]{
      let mut r=vec![0xff;len];r[0]=id;assert_eq!(button_offset(pid,&r),Some(b));assert!(neutralize_report(pid,&mut r));assert_eq!(&r[s..s+4],&[128;4]);assert_eq!(&r[t..t+2],&[0;2]);assert_eq!(&r[b..b+2],&[8,0]);assert_eq!(r[b+2]&3,0);assert_eq!(r[0],id);
   }
 }
 #[test]fn unknown_untouched(){let mut r=[0xff;64];let before=r;assert!(!neutralize_report(0x05c4,&mut r));assert_eq!(r,before);}
 #[test]fn bluetooth_crc(){let mut r=[0xff;78];r[0]=0x31;assert!(neutralize_report(0x0ce6,&mut r));assert_eq!(&r[74..],&crc(&r[..74]).to_le_bytes());}
}

#[cfg(test)]
#[test]fn r45m_cross_only(){
    for (pid,id,len,b) in [(0x0ce6,1,64,8),(0x0df2,0x31,78,9),(0x05c4,1,64,5),(0x09cc,0x11,78,7)]{
        let mut r=vec![0xff;len];r[0]=id;let before=r.clone();
        assert_eq!(cross_down(pid,&r),Some(true));assert!(clear_cross(pid,&mut r));
        assert_eq!(cross_down(pid,&r),Some(false));
        for i in 0..len {if i!=b && !(id!=1 && i>=74){assert_eq!(r[i],before[i]);}}
        if id!=1 {assert_eq!(&r[74..],&crc(&r[..74]).to_le_bytes());}
    }
    assert_eq!(cross_down(0,&[1;64]),None);
}
