//! PCM16 console audio embedded at build time; no files read at runtime.
fn source(variant:&str)->Option<&'static [u8]>{
    Some(match variant{
        "xbox-normal"=>include_bytes!("isolated_assets/xbox-normal.wav"),
        "xbox-rare"=>include_bytes!("isolated_assets/xbox-rare.wav"),
        "xbox-mythic"=>include_bytes!("isolated_assets/xbox-mythic.wav"),
        "ps4-bronze"|"ps4-silver"|"ps4-gold"|"ps4-platinum"=>include_bytes!("isolated_assets/ps4.wav"),
        "ps5-bronze"|"ps5-silver"|"ps5-gold"=>include_bytes!("isolated_assets/ps5.wav"),
        "ps5-platinum"=>include_bytes!("isolated_assets/ps5-platinum.wav"),_=>return None})
}
fn u16_at(b:&[u8],i:usize)->Option<u16>{Some(u16::from_le_bytes(b.get(i..i+2)?.try_into().ok()?))}
fn u32_at(b:&[u8],i:usize)->Option<u32>{Some(u32::from_le_bytes(b.get(i..i+4)?.try_into().ok()?))}
fn scale_pcm(b:&[u8],volume:usize)->Option<Vec<u16>>{
    if b.len()<44||b.len()>16*1024*1024||b.get(..4)?!=b"RIFF"||b.get(8..12)?!=b"WAVE"{return None;}
    let limit=(u32_at(b,4)? as usize).checked_add(8)?;if limit>b.len(){return None;}
    let mut i=12;let mut fmt=false;let mut align=0usize;let mut range=None;
    while i+8<=limit{let n=u32_at(b,i+4)? as usize;let start=i+8;let end=start.checked_add(n)?;if end>limit{return None;}
        match &b[i..i+4]{b"fmt "=>{if n<16||u16_at(b,start)?!=1||u16_at(b,start+14)?!=16{return None;}let channels=u16_at(b,start+2)? as usize;let rate=u32_at(b,start+4)?;align=u16_at(b,start+12)? as usize;if !(1..=2).contains(&channels)||align!=channels*2||!(8000..=96000).contains(&rate){return None;}fmt=true;},b"data"=>{if range.is_some(){return None;}range=Some(start..end);},_=>{}}
        i=end.checked_add(n%2)?;
    }
    let r=range?;if !fmt||r.is_empty()||r.len()%align!=0{return None;}
    let mut out=b[..limit].to_vec();let v=volume.min(4) as i32;
    for c in out[r].chunks_exact_mut(2){let n=i16::from_le_bytes([c[0],c[1]]) as i32;let q=(n*v/4) as i16;c.copy_from_slice(&q.to_le_bytes());}
    if out.len()%2!=0{out.push(0);}Some(out.chunks_exact(2).map(|c|u16::from_le_bytes([c[0],c[1]])).collect())
}
pub fn audio(variant:&str,volume:usize)->Option<Vec<u16>>{scale_pcm(source(variant)?,volume)}
#[cfg(test)] mod tests {use super::*;
 #[test]fn invalid_is_fallback(){assert!(scale_pcm(b"",4).is_none());assert!(source("bad").is_none());}
 #[test]fn scales_pcm(){let b=b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x44\xac\0\0\x88\x58\x01\0\x02\0\x10\0data\x02\0\0\0\x00\x40";assert_eq!(scale_pcm(b,4).unwrap()[22],0x4000);assert_eq!(scale_pcm(b,2).unwrap()[22],0x2000);assert_eq!(scale_pcm(b,0).unwrap()[22],0);}
}
