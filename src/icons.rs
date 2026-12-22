//! Achievement icons: built into the library (the repo's icons/N.png), each one replaceable by a
//! file N.png in the data folder's icons. Decoded with WIC on Windows, or PengVIn's
//! `Overlay::image_load_memory` on Linux.
use crate::data::LIST;
#[cfg(windows)]
use std::ffi::c_void;

pub struct Icon {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[u8; 4]>, // b, g, r, a (straight)
}

#[cfg(windows)]
mod wic {
use super::*;
#[repr(C)]
pub(super) struct Guid(u32, u16, u16, [u8; 8]);
pub(super) const CLSID_WIC_FACTORY: Guid = Guid(0xcacaf262, 0x9370, 0x4615, [0xa1, 0x3b, 0x9f, 0x55, 0x39, 0xda, 0x4c, 0x0a]);
pub(super) const IID_WIC_FACTORY: Guid = Guid(0xec5ec8a9, 0xc395, 0x4314, [0x9c, 0x77, 0x54, 0xd7, 0xa9, 0x35, 0xff, 0x70]);
const FMT_32BPP_BGRA: Guid = Guid(0x6fddc324, 0x4e03, 0x4bfe, [0xb1, 0x85, 0x3d, 0x77, 0x76, 0x8d, 0xc9, 0x0f]);

#[link(name = "ole32")]
extern "system" {
    pub(super) fn CoInitializeEx(r: *mut c_void, flags: u32) -> i32;
    pub(super) fn CoCreateInstance(clsid: *const Guid, outer: *mut c_void, ctx: u32, iid: *const Guid, out: *mut *mut c_void) -> i32;
}

/// Method `i` of a COM object's vtable.
unsafe fn m<F: Copy>(obj: *mut c_void, i: usize) -> F {
    let vt = *(obj as *const *const usize);
    std::mem::transmute_copy(&*vt.add(i))
}
pub(super) unsafe fn release(obj: *mut c_void) {
    if !obj.is_null() {
        m::<unsafe extern "system" fn(*mut c_void) -> u32>(obj, 2)(obj);
    }
}

pub(super) unsafe fn decode_file(factory: *mut c_void, path: &std::path::Path) -> Option<Icon> {
    let wpath = crate::win::wide(&path.to_string_lossy());
    let mut dec = std::ptr::null_mut();
    let create: unsafe extern "system" fn(*mut c_void, *const u16, *const Guid, u32, u32, *mut *mut c_void) -> i32 = m(factory, 3);
    if create(factory, wpath.as_ptr(), std::ptr::null(), 0x8000_0000, 0, &mut dec) < 0 {
        return None;
    }
    decode(factory, dec)
}

pub(super) unsafe fn decode_bytes(factory: *mut c_void, bytes: &'static [u8]) -> Option<Icon> {
    let mut stream = std::ptr::null_mut();
    let new_stream: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 = m(factory, 14);
    if new_stream(factory, &mut stream) < 0 {
        return None;
    }
    let init: unsafe extern "system" fn(*mut c_void, *const u8, u32) -> i32 = m(stream, 16);
    let mut dec = std::ptr::null_mut();
    let from_stream: unsafe extern "system" fn(*mut c_void, *mut c_void, *const Guid, u32, *mut *mut c_void) -> i32 = m(factory, 4);
    let out = if init(stream, bytes.as_ptr(), bytes.len() as u32) >= 0
        && from_stream(factory, stream, std::ptr::null(), 0, &mut dec) >= 0
    {
        decode(factory, dec)
    } else {
        None
    };
    release(stream);
    out
}

/// Reads frame 0 of a decoder (and releases the decoder).
unsafe fn decode(factory: *mut c_void, dec: *mut c_void) -> Option<Icon> {
    let mut frame = std::ptr::null_mut();
    let get_frame: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 = m(dec, 13);
    let mut conv = std::ptr::null_mut();
    let mut out = None;
    if get_frame(dec, 0, &mut frame) >= 0 {
        let new_conv: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 = m(factory, 10);
        if new_conv(factory, &mut conv) >= 0 {
            let init: unsafe extern "system" fn(*mut c_void, *mut c_void, *const Guid, u32, *mut c_void, f64, u32) -> i32 = m(conv, 8);
            let (mut w, mut h) = (0u32, 0u32);
            let size: unsafe extern "system" fn(*mut c_void, *mut u32, *mut u32) -> i32 = m(conv, 3);
            if init(conv, frame, &FMT_32BPP_BGRA, 0, std::ptr::null_mut(), 0.0, 0) >= 0
                && size(conv, &mut w, &mut h) >= 0
                && w > 0 && h > 0 && w <= 4096 && h <= 4096
            {
                let mut px = vec![[0u8; 4]; (w * h) as usize];
                let copy: unsafe extern "system" fn(*mut c_void, *const c_void, u32, u32, *mut u8) -> i32 = m(conv, 7);
                if copy(conv, std::ptr::null(), w * 4, w * h * 4, px.as_mut_ptr() as *mut u8) >= 0 {
                    out = Some(Icon { w: w as usize, h: h as usize, px });
                }
            }
        }
    }
    release(conv);
    release(frame);
    release(dec);
    out
}
}

/// Which id (0-based) a file name stands for, if any.
pub fn id_of(file_name: &str) -> Option<usize> {
    let stem = file_name.split('.').next().unwrap_or("");
    let n = stem.parse::<usize>().ok()?;
    (1..=LIST.len()).contains(&n).then(|| n - 1)
}

#[cfg(windows)]
pub fn load_all(dir: &std::path::Path) -> Vec<Option<Icon>> {
    use wic::*;
    let mut icons: Vec<Option<Icon>> = (0..LIST.len()).map(|_| None).collect();
    unsafe {
        CoInitializeEx(std::ptr::null_mut(), 0x2);
        let mut factory = std::ptr::null_mut();
        if CoCreateInstance(&CLSID_WIC_FACTORY, std::ptr::null_mut(), 1, &IID_WIC_FACTORY, &mut factory) < 0 {
            return icons;
        }
        // own files first, then the built-in ones for the rest
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if let Some(id) = id_of(&e.file_name().to_string_lossy()) {
                if icons[id].is_none() {
                    icons[id] = decode_file(factory, &e.path());
                }
            }
        }
        for (id, bytes) in crate::embedded::ICONS.iter().enumerate() {
            if icons[id].is_none() {
                icons[id] = decode_bytes(factory, bytes);
            }
        }
        release(factory);
    }
    icons
}

#[cfg(not(windows))]
pub fn load_raw_all(dir: &std::path::Path) -> Vec<std::borrow::Cow<'static, [u8]>> {
    let mut out: Vec<Option<Vec<u8>>> = (0..LIST.len()).map(|_| None).collect();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if let Some(id) = id_of(&e.file_name().to_string_lossy()) {
            if out[id].is_none() {
                if let Ok(bytes) = std::fs::read(e.path()) {
                    if !bytes.is_empty() && bytes.len() <= 16 * 1024 * 1024 {
                        out[id] = Some(bytes);
                    }
                }
            }
        }
    }
    out.into_iter()
        .enumerate()
        .map(|(id, custom)| match custom {
            Some(bytes) => std::borrow::Cow::Owned(bytes),
            None => std::borrow::Cow::Borrowed(crate::embedded::ICONS[id]),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn file_names_map_to_ids() {
        use super::id_of;
        assert_eq!(id_of("50.png"), Some(49));
        assert_eq!(id_of("1.webp"), Some(0));
        assert_eq!(id_of("54.jpg"), Some(53));
        assert_eq!(id_of("0.png"), None);
        assert_eq!(id_of("55.png"), None);
        assert_eq!(id_of("notes.txt"), None);
    }

    #[cfg(windows)]
    #[test]
    fn every_built_in_icon_decodes() {
        let icons = super::load_all(std::path::Path::new("no such folder"));
        for (i, icon) in icons.iter().enumerate() {
            let icon = icon.as_ref().unwrap_or_else(|| panic!("icon {} did not decode", i + 1));
            assert_eq!((icon.w, icon.h), (128, 128));
        }
    }
}

/// Decode one locally exported notification frame on the UI thread.
#[cfg(windows)]
pub fn load_preview_frame(path:&std::path::Path)->Option<Icon>{
    use wic::*;
    unsafe {
        let mut factory=std::ptr::null_mut();
        if CoCreateInstance(&CLSID_WIC_FACTORY,std::ptr::null_mut(),1,&IID_WIC_FACTORY,&mut factory)<0{return None;}
        let image=decode_file(factory,path);release(factory);image
    }
}
