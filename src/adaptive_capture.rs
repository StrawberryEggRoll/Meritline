//! Pilot02: local achievement capture discovery. No executable-code detours.
//! Keep the legacy verified pair; other images require exact resolved exports.
use super::*;
use super::input_lock::Pe;

const MIN_TITLE_SIZE: usize = 64 * 1024 * 1024;
const VERIFIED_TITLE_SIZE: usize = 184995840;
const BYTES_NAME: &str = "HCHttpCallRequestSetRequestBodyBytes";
const STRING_NAME: &str = "HCHttpCallRequestSetRequestBodyString";

#[derive(Debug, PartialEq, Eq)]
struct Pair { slot:usize, other:usize, bytes:usize, string:usize }
struct Candidate { image:String, library:String, pair:Pair, route:&'static str }

fn http_import(dll:&str)->bool {
    matches!(dll, "libhttpclient.gdk.dll" | "libhttpclient.dll")
}
fn named_slots(slots:&[(String,String,usize)])->Result<Option<(usize,usize)>, &'static str> {
    let b:Vec<_>=slots.iter().filter(|(d,n,_)|http_import(d)&&n==BYTES_NAME).collect();
    let s:Vec<_>=slots.iter().filter(|(d,n,_)|http_import(d)&&n==STRING_NAME).collect();
    if b.is_empty() || s.is_empty() {return Ok(None);}
    if b.len()!=1 || s.len()!=1 || b[0].0!=s[0].0 || b[0].2==s[0].2 {return Err("ambiguous named import pair");}
    Ok(Some((b[0].2,s[0].2)))
}
fn contains(m:&Image,p:usize)->bool {p>=m.base && p-m.base<m.size}
unsafe fn checked_pair(m:&Image,slot:usize,other:usize,strict:bool)->Option<Pair>{
    if slot==other || !contains(m,slot) || !contains(m,slot.checked_add(7)?) || !contains(m,other) || !contains(m,other.checked_add(7)?) {return None;}
    for p in [slot,other] {
        let flags=protection(p,8)? & 0xff;
        if strict && !matches!(flags,0x02|0x04|0x08) {return None;}
    }
    let bytes=read_slot(slot)?;let string=read_slot(other)?;
    if bytes==string || !executable(bytes) || !executable(string) {return None;}
    Some(Pair{slot,other,bytes,string})
}
unsafe fn exported(m:&Image)->(usize,usize){
    (GetProcAddress(m.base as HANDLE,b"HCHttpCallRequestSetRequestBodyBytes\0".as_ptr()) as usize,
     GetProcAddress(m.base as HANDLE,b"HCHttpCallRequestSetRequestBodyString\0".as_ptr()) as usize)
}
unsafe fn exact_owner<'a>(mods:&'a [Image],title:&Image,p:&Pair)->Option<&'a Image>{
    let mut owners=mods.iter().filter(|m|m.base!=title.base&&contains(m,p.bytes)&&contains(m,p.string));
    let m=owners.next()?;if owners.next().is_some(){return None;}
    if exported(m)!=(p.bytes,p.string){return None;}
    Some(m)
}
unsafe fn known(mods:&[Image],title:&Image)->Option<Candidate>{
    // Original known-build verification; preserve support for export tables that
    // the loader does not expose. Unknown images never use this relaxed route.
    if title.name==KNOWN_IMAGES[1]&&title.size!=VERIFIED_TITLE_SIZE{return None;}
    let pair=checked_pair(title,title.base.checked_add(SLOT_SET_BODY_BYTES)?,title.base.checked_add(SLOT_SET_BODY_STRING)?,false)?;
    let a=pair.bytes.checked_sub(RVA_SET_BODY_BYTES)?;let b=pair.string.checked_sub(RVA_SET_BODY_STRING)?;
    if a!=b{return None;}
    let m=mods.iter().find(|m|m.base==a&&m.base!=title.base&&m.size>RVA_SET_BODY_STRING)?;
    if protection(m.base,2).is_none()||(m.base as *const u16).read()!=0x5a4d{return None;}
    let (ea,eb)=exported(m);
    if (ea!=0&&ea!=pair.bytes)||(eb!=0&&eb!=pair.string){return None;}
    Some(Candidate{image:title.name.clone(),library:m.name.clone(),pair,route:"legacy_verified"})
}
fn read_at<const N:usize>(m:&Image,rva:usize)->Option<[u8;N]>{
    if rva.checked_add(N)?>m.size{return None;}
    let mut b=[0u8;N];let mut n=0;
    let ok=unsafe{ReadProcessMemory(GetCurrentProcess(),m.base.checked_add(rva)? as *const c_void,b.as_mut_ptr().cast(),N,&mut n)};
    (ok!=0&&n==N).then_some(b)
}
fn verified_header(m:&Image)->bool{
    let Some(d)=read_at::<64>(m,0) else{return false;};
    if &d[..2]!=b"MZ"{return false;}
    let pe=u32::from_le_bytes(d[60..64].try_into().unwrap()) as usize;
    if !(64..=0x10000).contains(&pe){return false;}
    let Some(h)=read_at::<84>(m,pe) else{return false;};
    &h[..4]==b"PE\0\0"&&u16::from_le_bytes(h[4..6].try_into().unwrap())==0x8664
        &&u16::from_le_bytes(h[20..22].try_into().unwrap())>=112
        &&u16::from_le_bytes(h[24..26].try_into().unwrap())==0x20b
        &&u32::from_le_bytes(h[80..84].try_into().unwrap()) as usize==m.size
}
unsafe fn adaptive(mods:&[Image],titles:&[&Image])->Result<Option<Candidate>, &'static str>{
    let mut found:Vec<Candidate>=Vec::new();
    for &title in titles {
        if title.size<MIN_TITLE_SIZE || !verified_header(title){continue;}
        let mut candidates=Vec::new();
        if let Some(pe)=Pe::open(title.base,title.size){
            if let Some(imports)=pe.import_slots_for(http_import){
                if let Some((a,b))=named_slots(&imports)?{candidates.push((a,b,"named_imports"));}
            }
        }
        // Renamed image with the measured layout: also allow the two verified
        // slot RVAs, but only with a matching PE size and BOTH exact exports.
        if title.size==VERIFIED_TITLE_SIZE {
            if let (Some(a),Some(b))=(title.base.checked_add(SLOT_SET_BODY_BYTES),title.base.checked_add(SLOT_SET_BODY_STRING)){
                if !candidates.iter().any(|&(x,y,_)|x==a&&y==b){candidates.push((a,b,"verified_layout_exports"));}
            }
        }
        for (a,b,route) in candidates{
            let Some(pair)=checked_pair(title,a,b,true) else{continue;};
            let Some(m)=exact_owner(mods,title,&pair) else{continue;};
            found.push(Candidate{image:title.name.clone(),library:m.name.clone(),pair,route});
        }
    }
    if found.len()>1{return Err("multiple verified capture pairs");}
    Ok(found.pop())
}
unsafe fn install(c:Candidate){
    let p=c.pair;
    ORIG_BYTES.store(p.bytes,Ordering::Release);ORIG_STRING.store(p.string,Ordering::Release);
    let ha=set_body_bytes as *const () as usize;let hb=set_body_string as *const () as usize;
    if !patch_if(p.slot,p.bytes,ha){log("CAPTURE02 first slot changed or patch failed; hooks off");return;}
    if !patch_if(p.other,p.string,hb){let ok=patch_if(p.slot,ha,p.bytes);log(&format!("CAPTURE02 second patch failed; rollback={ok}"));return;}
    log(&format!("CAPTURE02 PASS route={} image={} lib={}",c.route,c.image,c.library));
    log(&format!("hooks in place (image {})",c.image));
}
pub(super) unsafe fn run(){
    let started=Instant::now();let mut last_scan=started;let mut first=true;let mut last_diag=String::new();
    let mut last_known=String::new();
    log("CAPTURE02 adaptive discovery started; exact export verification for unknown images");
    loop {
        let mods=images();
        let known_titles:Vec<_>=mods.iter().filter(|m|supported_name(&m.name)).collect();
        if known_titles.len()==1 {
            let title=known_titles[0];
            if last_known!=title.name {log(&format!("supported image candidate: {} base={:#x} size={}",title.name,title.base,title.size));last_known=title.name.clone();}
            if let Some(c)=known(&mods,title){install(c);return;}
        }
        if first||last_scan.elapsed()>=Duration::from_secs(2){
            first=false;last_scan=Instant::now();
            let titles:Vec<_>=if known_titles.len()==1 {known_titles.clone()}else{mods.iter().filter(|m|m.size>=MIN_TITLE_SIZE).collect()};
            let result=if known_titles.len()>1 {Err("multiple known images")}else if known_titles.len()==1&&known_titles[0].name==KNOWN_IMAGES[1]&&known_titles[0].size!=VERIFIED_TITLE_SIZE{Err("known image size mismatch")}else{adaptive(&mods,&titles)};
            match result {
                Ok(Some(c))=>{install(c);return;},
                other=>{
                    let summary=titles.iter().map(|m|format!("{}:{:#x}",m.name,m.size)).collect::<Vec<_>>().join(", ");
                    let status=match other {Err(e)=>e,_=>"no verified pair"};
                    let diag=format!("CAPTURE02 pending: {status}; large images=[{summary}]");
                    if diag!=last_diag{log(&diag);last_diag=diag;}
                }
            }
        }
        if started.elapsed()>Duration::from_secs(120){
            if mods.iter().any(|m|m.name.eq_ignore_ascii_case("darner.exe")){
                // Diagnostics only: never authorize a new capture route here.
                let mut headers=0usize;let mut imports=0usize;let mut named=0usize;
                for m in mods.iter().filter(|m|m.size>=MIN_TITLE_SIZE){
                    if verified_header(m){headers+=1;}
                    if let Some(pe)=Pe::open(m.base,m.size){
                        if let Some(slots)=pe.import_slots_for(http_import){
                            imports+=1;
                            if matches!(named_slots(&slots),Ok(Some(_))){named+=1;}
                        }
                    }
                }
                let owners=mods.iter().filter(|m|{
                    // Query only named HTTP client modules, not arbitrary images.
                    if !http_import(&m.name.to_ascii_lowercase()){return false;}
                    let (a,b)=exported(m);
                    a!=0&&b!=0&&a!=b&&contains(m,a)&&contains(m,b)&&executable(a)&&executable(b)
                }).count();
                log(&format!("TEST04B Darner capture diagnostic: verified_headers={headers} valid_import_tables={imports} named_pairs={named} verified_named_http_owners={owners}"));
            }
            log("CAPTURE02 unavailable: no unique verified capture pair; hooks off");return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(d:&str,n:&str,p:usize)->(String,String,usize){(d.into(),n.into(),p)}
    #[test] fn exact_import_names_and_unique_slots(){
        let d="libhttpclient.gdk.dll";
        let mut v=vec![entry(d,BYTES_NAME,8),entry(d,STRING_NAME,16)];
        assert_eq!(named_slots(&v),Ok(Some((8,16))));
        v.push(entry(d,BYTES_NAME,24));assert!(named_slots(&v).is_err());
    }
    #[test] fn rejects_partial_and_cross_library(){
        assert_eq!(named_slots(&[entry("libhttpclient.gdk.dll",BYTES_NAME,8)]),Ok(None));
        assert!(named_slots(&[entry("libhttpclient.gdk.dll",BYTES_NAME,8),entry("libhttpclient.dll",STRING_NAME,16)]).is_err());
        assert!(named_slots(&[entry("libhttpclient.dll",BYTES_NAME,8),entry("libhttpclient.dll",STRING_NAME,8)]).is_err());
    }
}
