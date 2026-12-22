//! One language for all player-facing text, resolved from the saved game profile.
use std::sync::atomic::{AtomicU8, Ordering};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Locale { Unknown=0, Pt=1, En=2, Ru=3, Es=4, Fr=5, De=6, It=7, Pl=8, Ko=9, ZhCn=10, ZhTw=11, Ja=12, PtPt=13, Tr=14 }
const ALL: [Locale; 15] = [Locale::Unknown,Locale::Pt,Locale::En,Locale::Ru,Locale::Es,Locale::Fr,Locale::De,Locale::It,Locale::Pl,Locale::Ko,Locale::ZhCn,Locale::ZhTw,Locale::Ja,Locale::PtPt,Locale::Tr];
static GAME: AtomicU8=AtomicU8::new(0);
fn get(a:&AtomicU8)->Locale { ALL.get(a.load(Ordering::Relaxed) as usize).copied().unwrap_or(Locale::Unknown) }
pub fn active() -> Locale {
    let native = get(&NATIVE);
    if native != Locale::Unknown {
        return native;
    }
    match get(&GAME) {
        Locale::Unknown => Locale::En,
        l => l,
    }
}
static NATIVE: AtomicU8 = AtomicU8::new(0);

pub fn observe_native(l: Locale) {
    if l != Locale::Unknown {
        NATIVE.store(l as u8, Ordering::Release);
    }
}

pub fn set(l: Locale) {
    if l != Locale::Unknown {
        GAME.store(l as u8, Ordering::Release);
    }
}
pub fn ui()->Locale { active() }

const INTERFACE: &str = include_str!("interface_catalog.tsv");
fn column(l:Locale)->usize { match l {
    Locale::En|Locale::Unknown=>0, Locale::Pt=>1, Locale::PtPt=>2, Locale::Ru=>3,
    Locale::Es=>4, Locale::Fr=>5, Locale::De=>6, Locale::It=>7, Locale::Pl=>8,
    Locale::Ko=>9, Locale::ZhCn=>10, Locale::ZhTw=>11, Locale::Ja=>12, Locale::Tr=>13,
} }
pub fn interface_for(l:Locale,key:&'static str)->&'static str {
    INTERFACE.lines().skip(1).find_map(|line| {
        let mut fields=line.split('|');
        if fields.next()?!=key{return None;}
        if column(l)==0 {Some(key)} else {fields.nth(column(l)-1)}
    }).unwrap_or(key)
}
pub fn interface(key:&'static str)->&'static str { interface_for(active(),key) }
/// The shipped themes' names in the interface language; a custom theme keeps its own name.
pub fn theme_name(name:&str)->&str {
    match name { "Classic"=>interface("Classic"), "Dusk"=>interface("Dusk"), "Midnight"=>interface("Midnight"), _=>name }
}
// pt/en are confirmed in the title's saved profile. Remaining aliases are candidates,
// derived from language tags, not measured title profiles. Unknown hashes stay neutral.
pub const TAGS: &[(Locale,&[&str])] = &[
    (Locale::Pt,&["pt","pt-br","pt_br","ptbr"]),
    (Locale::PtPt,&["pt-pt","pt_pt","ptpt"]),
    (Locale::En,&["en","en-us","en-gb","en-au","en-ca","en-nz","en-ie"]),
    (Locale::Ru,&["ru","ru-ru"]),
    (Locale::Es,&["es","es-es","es-mx","es-us","es-ar","es-419","mx","esmx"]),
    (Locale::Fr,&["fr","fr-fr","fr-ca","fr-be","fr-ch"]),
    (Locale::De,&["de","de-de","de-at","de-ch"]),
    (Locale::It,&["it","it-it"]),
    (Locale::Pl,&["pl","pl-pl"]),
    (Locale::Ko,&["ko","ko-kr","kr"]),
    (Locale::ZhCn,&["zh-cn","zh_cn","zhcn","zh-hans","zh-sg","zhs"]),
    (Locale::ZhTw,&["zh-tw","zh_tw","zhtw","zh-hant","zh-hk","zht"]),
    (Locale::Ja,&["ja","ja-jp","jp"]),
    (Locale::Tr,&["tr","tr-tr"]),
];
pub fn from_tag(tag:&str)->Locale {
    let tag=tag.trim().to_ascii_lowercase();
    if tag=="default" { return Locale::En; }
    TAGS.iter().find(|(_,tags)| tags.contains(&tag.as_str())).map(|(l,_)|*l).unwrap_or(Locale::Unknown)
}
fn catalog(l:Locale)->Option<&'static str> { Some(match l {
    Locale::Pt=>include_str!("catalog_pt-BR.tsv"), Locale::PtPt=>include_str!("catalog_pt-PT.tsv"),
    Locale::En=>include_str!("catalog_en.tsv"), Locale::Es=>include_str!("catalog_es.tsv"),
    Locale::Fr=>include_str!("catalog_fr.tsv"), Locale::De=>include_str!("catalog_de.tsv"),
    Locale::It=>include_str!("catalog_it.tsv"), Locale::Pl=>include_str!("catalog_pl.tsv"),
    Locale::Ko=>include_str!("catalog_ko.tsv"), Locale::ZhCn=>include_str!("catalog_zh-CN.tsv"),
    Locale::ZhTw=>include_str!("catalog_zh-TW.tsv"), Locale::Ja=>include_str!("catalog_ja.tsv"),
    Locale::Tr=>include_str!("catalog_tr.tsv"), Locale::Ru|Locale::Unknown=>return None,
}) }
pub fn entry(id:usize)->(String,u32,String) {
    let (ru,score,desc)=crate::data::LIST[id];
    let l=active();
    if l==Locale::Ru { return (ru.into(),score,desc.into()); }
    if let Some(line)=catalog(l).and_then(|c| c.lines().nth(id)) {
        let mut f=line.splitn(3,'\t');
        if f.next().and_then(|x|x.parse::<usize>().ok())==Some(id+1) {
            if let (Some(n),Some(d))=(f.next(),f.next()){return(n.into(),score,d.into())}
        }
    }
    (format!("#{}",id+1),score,String::new())
}
#[derive(Clone,Copy)]
pub enum Word { Title, All, Unlocked }
pub fn text(w:Word)->&'static str {
    let a=match ui() {
        Locale::Pt=>["Conquistas","Todas as conquistas","Conquista desbloqueada"],
        Locale::PtPt=>["Conquistas","Todas as conquistas","Conquista desbloqueada"],
        Locale::Ru=>["Достижения","Все достижения","Достижение разблокировано"],
        Locale::Es=>["Logros","Todos los logros","Logro desbloqueado"],
        Locale::Fr=>["Succès","Tous les succès","Succès débloqué"],
        Locale::De=>["Erfolge","Alle Erfolge","Erfolg freigeschaltet"],
        Locale::It=>["Obiettivi","Tutti gli obiettivi","Obiettivo sbloccato"],
        Locale::Pl=>["Osiągnięcia","Wszystkie osiągnięcia","Odblokowano osiągnięcie"],
        Locale::Ko=>["도전 과제","모든 도전 과제","도전 과제 달성"],
        Locale::ZhCn=>["成就","所有成就","成就已解锁"],
        Locale::ZhTw=>["成就","所有成就","成就已解鎖"],
        Locale::Ja=>["実績","すべての実績","実績を解除しました"],
        Locale::Tr=>["Başarımlar","Tüm başarımlar","Başarım açıldı"],
        _=>["Achievements","All achievements","Achievement unlocked"],
    };
    a[match w {Word::Title=>0,Word::All=>1,Word::Unlocked=>2}]
}
#[cfg(test)]
mod catalog_tests {
    use super::*;
    #[test]
    fn complete_interface_catalog() {
        let mut seen=std::collections::HashSet::new();
        for line in INTERFACE.lines().skip(1) {
            let cols:Vec<_>=line.split('|').collect();
            assert_eq!(cols.len(),14); assert!(cols.iter().all(|x| !x.is_empty()));
            let key=cols[0]; assert!(seen.insert(key));
            for l in ALL { assert_eq!(interface_for(l,key),cols[column(l)]); }
        }
        assert_eq!(seen.len(),150);
        for (name,fr) in [("Classic","Classique"),("Dusk","Crépuscule"),("Midnight","Minuit")] { assert_eq!(interface_for(Locale::Fr,name),fr); }
        assert_eq!(theme_name("Mon thème"),"Mon thème");
        assert_eq!(interface_for(Locale::Pt,"Settings"),"Configurações");
        assert_eq!(interface_for(Locale::PtPt,"Settings"),"Definições");
        assert_eq!(interface_for(Locale::Ja,"Settings"),"設定");
    }
    #[test]
    fn complete_catalogs() {
        for l in ALL {
            if let Some(catalog)=catalog(l) {
                assert_eq!(catalog.lines().count(), crate::state::COUNT);
                for (i,line) in catalog.lines().enumerate() {
                    let fields: Vec<_> = line.splitn(3,'\t').collect();
                    assert_eq!(fields.len(),3);
                    assert_eq!(fields[0].parse::<usize>().unwrap(),i+1);
                    assert!(!fields[1].is_empty() && !fields[2].is_empty());
                }
            }
        }
    }
    #[test]
    fn language_tags() {
        for &(l,tags) in TAGS { for tag in tags { assert_eq!(from_tag(tag),l); } }
        assert_eq!(from_tag("default"),Locale::En);
        assert_eq!(from_tag("unknown"),Locale::Unknown);
    }
}
