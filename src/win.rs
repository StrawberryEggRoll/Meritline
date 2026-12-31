//! The few Win32 calls the mod needs (no dependencies).
#![allow(non_snake_case, clippy::upper_case_acronyms)]
use std::ffi::c_void;

pub type HANDLE = *mut c_void;
#[repr(C)]
pub struct MODULEINFO { pub base: HANDLE, pub size: u32, pub entry: HANDLE }

#[repr(C)]
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RECT { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct POINT { pub x: i32, pub y: i32 }
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct SIZE { pub cx: i32, pub cy: i32 }
#[repr(C)]
pub struct BLENDFUNCTION { pub op: u8, pub flags: u8, pub alpha: u8, pub format: u8 }
#[repr(C)]
pub struct BITMAPINFOHEADER {
    pub size: u32, pub width: i32, pub height: i32, pub planes: u16, pub bit_count: u16,
    pub compression: u32, pub size_image: u32, pub xppm: i32, pub yppm: i32, pub clr_used: u32, pub clr_important: u32,
}
#[repr(C)]
pub struct WNDCLASSW {
    pub style: u32, pub wndproc: unsafe extern "system" fn(HANDLE, u32, usize, isize) -> isize,
    pub cls_extra: i32, pub wnd_extra: i32, pub instance: HANDLE, pub icon: HANDLE, pub cursor: HANDLE,
    pub background: HANDLE, pub menu_name: *const u16, pub class_name: *const u16,
}
#[repr(C)]
pub struct MSG { pub hwnd: HANDLE, pub message: u32, pub wparam: usize, pub lparam: isize, pub time: u32, pub pt: POINT, pub private: u32 }
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct XINPUT_STATE { pub packet: u32, pub buttons: u16, pub lt: u8, pub rt: u8, pub lx: i16, pub ly: i16, pub rx: i16, pub ry: i16 }

// Win64 INPUT ABI: union is 32 bytes (MOUSEINPUT); keyboard payload is 24 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KEYBDINPUT { pub vk: u16, pub scan: u16, pub flags: u32, pub time: u32, pub extra: usize }
#[repr(C)]
pub union INPUTDATA { pub key: KEYBDINPUT, pub alignment_and_size: [u64; 4] }
#[repr(C)]
pub struct INPUT { pub kind: u32, pub data: INPUTDATA }

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassW(c: *const WNDCLASSW) -> u16;
    pub fn DefWindowProcW(h: HANDLE, m: u32, w: usize, l: isize) -> isize;
    pub fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32,
        parent: HANDLE, menu: HANDLE, inst: HANDLE, param: *mut c_void) -> HANDLE;
    pub fn ShowWindow(h: HANDLE, cmd: i32) -> i32;
    /// Windows 10 1607 and later. Returns the previous context, or null if it was refused.
    pub fn SetThreadDpiAwarenessContext(context: HANDLE) -> HANDLE;
    pub fn SetWindowPos(h: HANDLE, after: HANDLE, x: i32, y: i32, w: i32, cy: i32, flags: u32) -> i32;
    pub fn UpdateLayeredWindow(h: HANDLE, dst: HANDLE, pos: *const POINT, size: *const SIZE, src: HANDLE,
        src_pos: *const POINT, key: u32, blend: *const BLENDFUNCTION, flags: u32) -> i32;
    pub fn PeekMessageW(m: *mut MSG, h: HANDLE, min: u32, max: u32, remove: u32) -> i32;
    pub fn TranslateMessage(m: *const MSG) -> i32;
    pub fn DispatchMessageW(m: *const MSG) -> isize;
    pub fn GetAsyncKeyState(vk: i32) -> i16;
    pub fn SendInput(count: u32, inputs: *const INPUT, size: i32) -> u32;
    pub fn EnumWindows(cb: unsafe extern "system" fn(HANDLE, isize) -> i32, l: isize) -> i32;
    pub fn GetWindowThreadProcessId(h: HANDLE, pid: *mut u32) -> u32;
    pub fn IsWindowVisible(h: HANDLE) -> i32;
    pub fn IsIconic(h: HANDLE) -> i32;
    pub fn GetClientRect(h: HANDLE, r: *mut RECT) -> i32;
    pub fn ClientToScreen(h: HANDLE, p: *mut POINT) -> i32;
    pub fn GetForegroundWindow() -> HANDLE;
    pub fn GetWindowLongPtrW(h: HANDLE, i: i32) -> isize;
    pub fn GetDC(h: HANDLE) -> HANDLE;
    pub fn ReleaseDC(h: HANDLE, dc: HANDLE) -> i32;
    pub fn DrawTextW(dc: HANDLE, s: *const u16, n: i32, r: *mut RECT, fmt: u32) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(dc: HANDLE) -> HANDLE;
    pub fn CreateDIBSection(dc: HANDLE, bi: *const BITMAPINFOHEADER, usage: u32, bits: *mut *mut c_void, sec: HANDLE, off: u32) -> HANDLE;
    pub fn SelectObject(dc: HANDLE, o: HANDLE) -> HANDLE;
    pub fn DeleteObject(o: HANDLE) -> i32;
    pub fn DeleteDC(dc: HANDLE) -> i32;
    pub fn CreateFontW(h: i32, w: i32, esc: i32, orient: i32, weight: i32, italic: u32, underline: u32, strike: u32,
        charset: u32, outp: u32, clipp: u32, quality: u32, pitch: u32, face: *const u16) -> HANDLE;
    pub fn SetTextColor(dc: HANDLE, c: u32) -> u32;
    pub fn GetTextFaceW(dc: HANDLE, c: i32, name: *mut u16) -> i32;
    pub fn GetFontData(dc: HANDLE, table: u32, offset: u32, buf: *mut c_void, size: u32) -> u32;
    pub fn SetBkMode(dc: HANDLE, m: i32) -> i32;
    pub fn GdiFlush() -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    pub fn GetUserDefaultUILanguage() -> u16;
    pub fn GetCurrentProcess() -> HANDLE;
    pub fn ReadProcessMemory(process: HANDLE, address: *const c_void, out: *mut c_void, size: usize, read: *mut usize) -> i32;
    pub fn GetCurrentProcessId() -> u32;
    pub fn GetModuleHandleW(n: *const u16) -> HANDLE;
    pub fn LoadLibraryW(n: *const u16) -> HANDLE;
    pub fn GetProcAddress(m: HANDLE, n: *const u8) -> *mut c_void;
    pub fn K32EnumProcessModules(p: HANDLE, m: *mut HANDLE, cb: u32, needed: *mut u32) -> i32;
    pub fn K32GetModuleInformation(p: HANDLE, m: HANDLE, info: *mut MODULEINFO, cb: u32) -> i32;
    pub fn K32GetModuleBaseNameW(p: HANDLE, m: HANDLE, name: *mut u16, size: u32) -> u32;
    pub fn VirtualProtect(a: *mut c_void, size: usize, new: u32, old: *mut u32) -> i32;
    pub fn VirtualQuery(a: *const c_void, info: *mut [usize; 6], len: usize) -> usize;
}
#[link(name = "winmm")]
extern "system" {
    pub fn PlaySoundW(s: *const u16, m: HANDLE, flags: u32) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    pub fn ShellExecuteW(w: HANDLE, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> HANDLE;
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
