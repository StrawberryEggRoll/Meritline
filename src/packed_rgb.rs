//! Lossless LZ4 blocks; decoded once, never per frame. No external dependencies.
use std::sync::OnceLock;
fn length(input:&[u8], pos:&mut usize, base:usize)->Option<usize>{
    let mut n=base;
    if base==15 { loop { let b=*input.get(*pos)?; *pos+=1; n=n.checked_add(b as usize)?; if b!=255 {break;} } }
    Some(n)
}
fn decode(input:&[u8], size:usize)->Option<Vec<u8>>{
    let mut out=Vec::with_capacity(size); let mut pos=0;
    while pos<input.len(){
        let token=input[pos]; pos+=1;
        let n=length(input,&mut pos,(token>>4) as usize)?;
        let end=pos.checked_add(n)?;
        if n>size-out.len(){return None;}
        out.extend_from_slice(input.get(pos..end)?); pos=end;
        if pos==input.len(){break;}
        let off=u16::from_le_bytes([*input.get(pos)?,*input.get(pos+1)?]) as usize; pos+=2;
        if off==0 || off>out.len(){return None;}
        let n=length(input,&mut pos,(token&15) as usize)?.checked_add(4)?;
        if n>size-out.len(){return None;}
        for _ in 0..n {let b=out[out.len()-off];out.push(b);}
    }
    if out.len()==size {Some(out)} else {None}
}
static BG:OnceLock<Vec<u8>>=OnceLock::new();
static QR:OnceLock<Vec<u8>>=OnceLock::new();
pub(super) fn background()->&'static [u8]{BG.get_or_init(||{
    let mut b=decode(include_bytes!("pause-hub-background.lz4"),1920*1080*3).expect("verified embedded background");
    for row in b.chunks_exact_mut(1920*3){for i in 3..row.len(){row[i]=row[i].wrapping_add(row[i-3]);}}
    b
}).as_slice()}
pub(super) fn qr()->&'static [u8]{QR.get_or_init(||decode(include_bytes!("community-qr.lz4"),410*410*3).expect("verified embedded QR")).as_slice()}
#[cfg(test)] mod tests{
    use super::*;
    fn hash(b:&[u8])->u64{b.iter().fold(0xcbf29ce484222325u64,|h,&v|(h^v as u64).wrapping_mul(0x100000001b3))}
    #[test] fn exact_pixels(){assert_eq!(hash(background()),0x2e4369ffe8c9ab18);assert_eq!(hash(qr()),0x469266a1a0dd3371);}
    #[test] fn rejects_invalid(){assert!(decode(&[0,0,0],4).is_none());assert!(decode(&[0x20,1],2).is_none());}
}
