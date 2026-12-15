//! Pilot02: pick a stable local store once per process; never merge or move saves.
use std::path::{Path,PathBuf};
use std::sync::OnceLock;
static STORE:OnceLock<PathBuf>=OnceLock::new();
fn safe_stem(stem:&str)->bool {
    !stem.is_empty()&&stem.len()<=64&&stem.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_')
}
fn choose(root:&Path,stem:&str,dedicated_data:bool,legacy_progress:bool)->PathBuf{
    let legacy=root.join("victory").join("Achievements");
    if !safe_stem(stem)||matches!(stem,"larp"|"vodka"|"victory"){return legacy;}
    let dedicated=root.join(stem).join("Achievements");
    if dedicated_data{return dedicated;}
    // Existing shared progress takes precedence when a dedicated store has never
    // been used. For a fresh Darner installation choose its observed directory.
    if stem=="darner"&&!legacy_progress{return dedicated;}
    legacy
}
fn resolve()->PathBuf{
    if let Some(p)=std::env::var_os("VICTORY_ACH_DIR"){if !p.is_empty(){return PathBuf::from(p);}}
    let root=std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(||PathBuf::from("."));
    let exe=std::env::current_exe().ok();
    let stem=exe.as_ref().and_then(|p|p.file_stem()).and_then(|v|v.to_str()).unwrap_or("").to_ascii_lowercase();
    let dedicated_data=if safe_stem(&stem){let p=root.join(&stem).join("Achievements");p.join("progress.txt").is_file()||p.join("achievements.log").is_file()}else{false};
    let legacy_progress=root.join("victory").join("Achievements").join("progress.txt").is_file();
    choose(&root,&stem,dedicated_data,legacy_progress)
}
pub(super) fn dir()->PathBuf{STORE.get_or_init(resolve).clone()}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn known_shared_ports_keep_legacy(){let r=Path::new("root");for s in ["larp","vodka","victory"]{assert_eq!(choose(r,s,true,true),r.join("victory/Achievements"));}}
    #[test]fn darner_existing_or_fresh(){let r=Path::new("root");assert_eq!(choose(r,"darner",true,true),r.join("darner/Achievements"));assert_eq!(choose(r,"darner",false,false),r.join("darner/Achievements"));assert_eq!(choose(r,"darner",false,true),r.join("victory/Achievements"));}
    #[test]fn unknown_requires_existing_store_and_safe_name(){let r=Path::new("root");assert_eq!(choose(r,"new-port",true,false),r.join("new-port/Achievements"));assert_eq!(choose(r,"new-port",false,false),r.join("victory/Achievements"));assert_eq!(choose(r,"../bad",true,false),r.join("victory/Achievements"));}
}
