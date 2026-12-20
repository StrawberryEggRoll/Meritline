// R45Q: inspect the bridge without invoking unknown host code.
static BRIDGE_AUDITED: AtomicBool = AtomicBool::new(false);
fn bridge_owner(p:usize)->String {
    unsafe { images() }.into_iter().find(|m|p>=m.base && p-m.base<m.size)
        .map(|m|format!("{}+{:#x}",m.name,p-m.base)).unwrap_or_else(||"unmapped-module".into())
}
fn bridge_audit(base:usize) {
    if BRIDGE_AUDITED.swap(true,O){return;}
    let site=base+VIEW_WRITE;
    let bytes=read::<32>(site);
    log(&format!("PAUSE06 R45Q BRIDGE site={site:#x} owner={} bytes={bytes:02x?}",bridge_owner(site)));
    if let Some(b)=bytes {
        if b[0]==0xe9 || b[0]==0xe8 {
            let rel=i32::from_le_bytes([b[1],b[2],b[3],b[4]]);
            if let Some(target)=(site+5).checked_add_signed(rel as isize){
                log(&format!("PAUSE06 R45Q TARGET address={target:#x} owner={} executable={} bytes={:02x?}",bridge_owner(target),unsafe { executable(target) },read::<32>(target)));
            }
        }
    }
    for (name,rva,offsets) in [("guest",0x8759D00usize,&[0x18usize,0x80,0x88,0x90,0xA0,0xA8,0x230,0x238][..]),("placed",0x75DF048usize,&[0x428usize][..])] {
        let device=ptr(base,rva);
        let vt=device.and_then(|p|ptr(p,0));
        log(&format!("PAUSE06 R45Q DEVICE {name} device={device:?} vt={vt:?}"));
        for &off in offsets {
            if let Some(f)=vt.and_then(|p|ptr(p,off)) {
                log(&format!("PAUSE06 R45Q SLOT {name} offset={off:#x} address={f:#x} owner={} executable={} bytes={:02x?}",bridge_owner(f),unsafe { executable(f) },read::<24>(f)));
            }
        }
    }
    log(&format!("PAUSE06 R45Q STOCK valid={}",stock_snapshot(base).is_some()));
}
