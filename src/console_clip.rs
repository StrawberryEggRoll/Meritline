//! Console variant mapping and synthesized AUDIO ONLY. All console visuals are WebView2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind { XboxNormal, XboxRare, XboxMythic, Ps4(u8), Ps5(u8) }
impl Kind {
    fn parse(name:&str)->Option<Self>{Some(match name {
        "xbox-normal"=>Self::XboxNormal,"xbox-rare"=>Self::XboxRare,"xbox-mythic"=>Self::XboxMythic,
        "ps4-bronze"=>Self::Ps4(0),"ps4-silver"=>Self::Ps4(1),"ps4-gold"=>Self::Ps4(2),"ps4-platinum"=>Self::Ps4(3),
        "ps5-bronze"=>Self::Ps5(0),"ps5-silver"=>Self::Ps5(1),"ps5-gold"=>Self::Ps5(2),"ps5-platinum"=>Self::Ps5(3),_=>return None})}
}
/// Local convention only: no network rarity or official PlayStation grade is inferred.
pub fn unlock_variant(style:usize,score:u32)->Option<&'static str>{let g=if score>=40{2}else if score>=20{1}else{0};match style{
    2=>Some(if score>=40{"xbox-rare"}else{"xbox-normal"}),3=>Some(["ps4-bronze","ps4-silver","ps4-gold"][g]),4=>Some(["ps5-bronze","ps5-silver","ps5-gold"][g]),_=>None}}

pub fn audio_for_variant(name:&str,volume:usize)->Option<Vec<u16>>{Some(chime(Kind::parse(name)?,volume))}
fn chime(kind:Kind,volume:usize)->Vec<u16>{
    let notes:&[(f32,f32)]=match kind{Kind::XboxNormal=>&[(0.0,880.0),(0.12,1174.7)],Kind::XboxRare=>&[(0.0,659.25),(0.10,987.77),(0.22,1318.51)],Kind::XboxMythic=>&[(0.0,523.25),(0.10,783.99),(0.20,1046.5),(0.33,1567.98)],Kind::Ps4(_)=>&[(0.0,1046.5),(0.16,1318.51)],Kind::Ps5(_)=>&[(0.0,784.0),(0.12,1174.7),(0.24,1568.0)]};
    let rate=44100u32;let n=rate as usize*12/10;let mut b=Vec::with_capacity(44+n*2);
    b.extend_from_slice(b"RIFF");b.extend_from_slice(&(36+n as u32*2).to_le_bytes());b.extend_from_slice(b"WAVEfmt ");b.extend_from_slice(&16u32.to_le_bytes());b.extend_from_slice(&1u16.to_le_bytes());b.extend_from_slice(&1u16.to_le_bytes());b.extend_from_slice(&rate.to_le_bytes());b.extend_from_slice(&(rate*2).to_le_bytes());b.extend_from_slice(&2u16.to_le_bytes());b.extend_from_slice(&16u16.to_le_bytes());b.extend_from_slice(b"data");b.extend_from_slice(&(n as u32*2).to_le_bytes());
    for i in 0..n{let t=i as f32/rate as f32;let mut sample=0.0;for &(start,f) in notes{let u=t-start;if u>=0.0{let env=(u/0.009).min(1.0)*(-u/0.18).exp();let phase=std::f32::consts::TAU*f*u;sample+=env*(phase.sin()+0.18*(2.0*phase).sin());}}let v=(sample*0.16*(volume.min(4) as f32/4.0)).clamp(-1.0,1.0);b.extend_from_slice(&((v*32767.0) as i16).to_le_bytes());}
    b.chunks_exact(2).map(|c|u16::from_le_bytes([c[0],c[1]])).collect()
}
#[cfg(test)] mod tests{use super::*;
    #[test]fn local_mapping(){assert_eq!(unlock_variant(1,50),None);assert_eq!(unlock_variant(2,40),Some("xbox-rare"));assert_eq!(unlock_variant(4,20),Some("ps5-silver"));assert_eq!(unlock_variant(3,5),Some("ps4-bronze"));}
    #[test]fn audio_header_and_muting(){let a=audio_for_variant("xbox-rare",0).unwrap();assert_eq!(&a[..2],&[0x4952,0x4646]);assert!(a[22..].iter().all(|&v|v==0));assert!(audio_for_variant("unknown",4).is_none());}
}
