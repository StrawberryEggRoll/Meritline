pub const KEYS:[u32;46]=[0x001ABBC6,0x03BFF049,0x053DE168,0x0BC80642,0x10C0033A,0x117A36C3,0x11C25A2E,0x22160851,0x2C8E10B9,0x3B40CE78,0x3C687A77,0x41C0387A,0x45DD8379,0x48B4077D,0x49F450F8,0x4FAF39EF,0x54853F96,0x5A6546C7,0x68126DB2,0x787E343E,0x803C5B31,0x8385C9BC,0x860B8449,0x8803478E,0x8887ADAB,0x8B6BFA01,0x8C4E3FDB,0x8DD8D599,0x93B091DA,0x93D02962,0x98C3547B,0xA38F20C4,0xA591B0C6,0xB4EDDE05,0xB832F9A3,0xBC3F3895,0xBD1D2485,0xC07F5D37,0xC4C6934F,0xC51CEFEA,0xCD3F6D74,0xD95D2C18,0xE98B03CC,0xEEEF2841,0xFB7201DB,0xFC40FF6E];
use std::collections::BTreeMap;
pub const NORMAL:u32=0xC43DF7B1;
pub const FOCUS:u32=0x508E4020;
#[derive(Debug, PartialEq)]
pub enum Source { StockIndex(usize), Rgba(&'static [u8;16384]) }
pub type Dictionary=BTreeMap<u32,Source>;
pub fn build(keys:&[u32], normal:&'static [u8;16384], focus:&'static [u8;16384])->Option<Dictionary>{
    if keys.len()!=46 || keys.windows(2).any(|w|w[0]>=w[1]) || normal==focus {return None}
    let mut map=Dictionary::new();
    for (i,&key) in keys.iter().enumerate(){map.insert(key,Source::StockIndex(i));}
    for (key,data) in [(NORMAL,normal),(FOCUS,focus)] {
        if !data.chunks_exact(4).any(|p|p[3]>0) || map.insert(key,Source::Rgba(data)).is_some(){return None}
    }
    Some(map)
}
#[cfg(test)]
mod tests {
    use super::*;

    const N:&[u8;16384]=include_bytes!("trophy_normal.rgba");
    const F:&[u8;16384]=include_bytes!("trophy_focus.rgba");
    #[test] fn lookup(){
        let d=build(&KEYS,N,F).unwrap();
        assert_eq!(d.len(),48);
        for (i,k) in KEYS.iter().enumerate(){assert_eq!(d[k],Source::StockIndex(i));}
        assert_eq!(d[&NORMAL],Source::Rgba(N));
        assert_eq!(d[&FOCUS],Source::Rgba(F));
    }
    #[test] fn reject(){
        for k in [NORMAL,FOCUS,KEYS[1]]{
            let mut a=KEYS;a[0]=k;a.sort();assert!(build(&a,N,F).is_none());
        }
        assert!(build(&KEYS[..45],N,F).is_none());
        assert!(build(&KEYS,N,N).is_none());
    }
}
