//! In the game: hooks the title's libHttpClient import slots to read achievement updates,
//! keeps the progress file, and shows the toast and the list in topmost windows over the game.
mod cfg_remap {
    #[derive(Clone,Copy,Debug,PartialEq,Eq)]
    pub enum Candidate { Empty, Key(usize), ReadyKey(usize), ReadyPad(u16) }
    pub fn proposal(mut p:crate::settings::Preferences,row:usize,c:Candidate)->Option<crate::settings::Preferences>{
        match (row,c){(0,Candidate::ReadyPad(v))=>p.controller=v,(1,Candidate::ReadyKey(v))=>p.shortcut=v,(2,Candidate::ReadyPad(v))=>p.achievements_pad=v,(3,Candidate::ReadyKey(v))=>p.achievements_key=v,(4,Candidate::ReadyPad(v))=>p.settings_pad=v,(5,Candidate::ReadyKey(v))=>p.settings_key=v,_=>return None};
        p.shortcuts_valid().then_some(p)
    }
}
use crate::draw::{self, Canvas};
#[path="stick_nav.rs"]
mod stick_nav;
#[path="input_lock.rs"]
mod input_lock;
#[path="isolated_toast.rs"]
mod isolated_toast;
use crate::console_audio;
use crate::runtime_common::{
    self, RVA_SET_BODY_BYTES, RVA_SET_BODY_STRING, SLOT_SET_BODY_BYTES, SLOT_SET_BODY_STRING,
};
#[path="pause_audio_r38.rs"]
mod pause_audio_r38;
use crate::state::{self, Progress};
use crate::win::*;
use std::ffi::{c_char, c_void, CStr};
use std::io::Write;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static TX: OnceLock<Mutex<Sender<(u32, u32)>>> = OnceLock::new();
static LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);
fn capture_stats() -> [usize; 5] { runtime_common::capture_stats() }
static ORIG_BYTES: AtomicUsize = AtomicUsize::new(0);
static ORIG_STRING: AtomicUsize = AtomicUsize::new(0);

#[path = "mar/pause_observer.rs"]
mod r48h_pause_observer;
pub fn log(line: &str) {
    if let Ok(mut g) = LOG.lock() {
        if let Some(f) = g.as_mut() {
            let _ = writeln!(f, "[{}] {line}", now());
            for report in r48h_pause_observer::observe(line) {
                let _ = writeln!(f, "[{}] {report}", now());
            }
            let _ = f.flush();
        }
    }
}

fn now() -> u64 {
    runtime_common::now_secs()
}

fn on_body(b: &[u8]) {
    runtime_common::on_body(b, TX.get());
}

unsafe extern "system" fn set_body_bytes(call: *mut c_void, body: *const u8, size: u32) -> i32 {
    runtime_common::record_body_bytes_call();
    if !body.is_null() && size <= 64 * 1024 {
        on_body(std::slice::from_raw_parts(body, size as usize));
    }
    let f: unsafe extern "system" fn(*mut c_void, *const u8, u32) -> i32 = std::mem::transmute(ORIG_BYTES.load(Ordering::Acquire));
    f(call, body, size)
}

unsafe extern "system" fn set_body_string(call: *mut c_void, body: *const c_char) -> i32 {
    runtime_common::record_body_string_call();
    if !body.is_null() {
        on_body(CStr::from_ptr(body).to_bytes());
    }
    let f: unsafe extern "system" fn(*mut c_void, *const c_char) -> i32 = std::mem::transmute(ORIG_STRING.load(Ordering::Acquire));
    f(call, body)
}

// Known loader aliases for the supported game. Never select an image by size alone.
const KNOWN_IMAGES: &[&str] = &[
    "larp-image-e95020b2fa4a721d.dll",
    "larp-image-b99f876b74d4a77f.dll",
];
#[derive(Debug)]
struct Image { name: String, base: usize, size: usize }
unsafe fn images() -> Vec<Image> {
    let mut mods = vec![std::ptr::null_mut::<c_void>(); 1024];
    let mut needed = 0u32;
    if K32EnumProcessModules(GetCurrentProcess(), mods.as_mut_ptr(), (mods.len() * 8) as u32, &mut needed) == 0 { return Vec::new(); }
    let mut out = Vec::new();
    for &m in &mods[..(needed as usize / 8).min(mods.len())] {
        let mut name = [0u16; 260];
        let n = K32GetModuleBaseNameW(GetCurrentProcess(), m, name.as_mut_ptr(), 260) as usize;
        let mut info = MODULEINFO { base: std::ptr::null_mut(), size: 0, entry: std::ptr::null_mut() };
        if n == 0 || K32GetModuleInformation(GetCurrentProcess(), m, &mut info, std::mem::size_of::<MODULEINFO>() as u32) == 0 { continue; }
        out.push(Image { name: String::from_utf16_lossy(&name[..n.min(name.len())]).to_ascii_lowercase(), base: info.base as usize, size: info.size as usize });
    }
    out
}
fn supported_name(name: &str) -> bool { KNOWN_IMAGES.contains(&name) }
unsafe fn find_image() -> Option<Image> {
    let mut matches = images().into_iter().filter(|i| supported_name(&i.name));
    let found = matches.next()?;
    if matches.next().is_some() { return None; }
    Some(found)
}

// Require the entire range to be committed, readable and within one region.
unsafe fn protection(a: usize, len: usize) -> Option<u32> {
    let mut mbi = [0usize; 6];
    if a < 0x10000 || len == 0 || VirtualQuery(a as *const c_void, &mut mbi, 48) == 0 { return None; }
    let (state, protect) = (mbi[4] as u32, (mbi[4] >> 32) as u32);
    if state != 0x1000 || protect & 0x101 != 0 || !matches!(protect & 0xff, 0x02 | 0x04 | 0x08 | 0x20 | 0x40 | 0x80) { return None; }
    if a < mbi[0] || a.checked_add(len)? > mbi[0].checked_add(mbi[3])? { return None; }
    Some(protect)
}
unsafe fn read_slot(a: usize) -> Option<usize> {
    if a % std::mem::align_of::<AtomicUsize>() != 0 { return None; }
    protection(a, 8)?;
    Some((&*(a as *const AtomicUsize)).load(Ordering::Acquire))
}
unsafe fn executable(a: usize) -> bool { protection(a, 1).is_some_and(|p| matches!(p & 0xff, 0x20 | 0x40 | 0x80)) }
unsafe fn patch_if(slot: usize, expected: usize, hook: usize) -> bool {
    if read_slot(slot) != Some(expected) { return false; }
    let p = slot as *mut usize;
    let mut old = 0u32;
    if VirtualProtect(p.cast(), 8, 0x04, &mut old) == 0 { return false; }
    let success = (&*(p as *const AtomicUsize)).compare_exchange(expected, hook, Ordering::AcqRel, Ordering::Acquire).is_ok();
    let mut ignored = 0u32;
    if VirtualProtect(p.cast(), 8, old, &mut ignored) == 0 { log("warning: failed to restore slot protection"); }
    success
}
fn owner_label(mods: &[Image], ptr: usize) -> String {
    mods.iter().find(|m| ptr >= m.base && ptr - m.base < m.size).map(|m| format!("{}+{:#x}",m.name,ptr-m.base)).unwrap_or_else(|| format!("unmapped/other {ptr:#x}"))
}
#[path="adaptive_capture.rs"]
mod adaptive_capture;
#[path="pause_lifecycle.rs"]
mod pause_lifecycle;
#[path="gdi_trophy.rs"]
mod gdi_trophy;
unsafe fn install_hooks() { adaptive_capture::run(); }

#[cfg(test)]
mod image_tests {
    use super::*;
    #[test] fn exact_aliases_only() {
        assert!(supported_name("larp-image-b99f876b74d4a77f.dll"));
        assert!(supported_name("larp-image-e95020b2fa4a721d.dll"));
        assert!(!supported_name("larp-image-b99f876b74d4a77f-other.dll"));
        assert!(!supported_name("larp-image-2d3fbea0ca5034e7.dll"));
    }
}

// ---- windows over the game ----

static mut OURS: [usize; 3] = [0; 3];
static MOUSE_CLICK: AtomicUsize = AtomicUsize::new(0);
static PAUSE_FOCUS_TARGET: AtomicUsize = AtomicUsize::new(0);
#[link(name="user32")]
extern "system" {
    #[link_name="SetForegroundWindow"]
    fn r45g_foreground(window: HANDLE) -> i32;
}

unsafe extern "system" fn wndproc(h: HANDLE, m: u32, w: usize, l: isize) -> isize {
    if m == 0x21 { // WM_MOUSEACTIVATE
        let target=PAUSE_FOCUS_TARGET.load(Ordering::Acquire) as HANDLE;
        if h as usize == (*std::ptr::addr_of!(OURS))[1] && !target.is_null() && GetForegroundWindow()!=target {
            let ok=r45g_foreground(target);
            log(&format!("PAUSE06 R45G FOCUS CLICK result={ok} foreground_restored={}",GetForegroundWindow()==target));
            return 4; // MA_NOACTIVATEANDEAT: consume the recovery click
        }
        return 3;
    }
    if m == 0x0201 && h as usize == (*std::ptr::addr_of!(OURS))[1] {
        MOUSE_CLICK.store((l as u32 as usize)+1,Ordering::Relaxed); return 0;
    }
    DefWindowProcW(h, m, w, l)
}

unsafe extern "system" fn pick(h: HANDLE, best: isize) -> i32 {
    let best = &mut *(best as *mut (HANDLE, i64));
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    if pid != GetCurrentProcessId() || IsWindowVisible(h) == 0 || (*std::ptr::addr_of!(OURS)).contains(&(h as usize)) {
        return 1;
    }
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    let area = (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
    if area > best.1 {
        *best = (h, area);
    }
    1
}

fn game_window() -> HANDLE {
    let mut best: (HANDLE, i64) = (std::ptr::null_mut(), 0);
    unsafe { EnumWindows(pick, &mut best as *mut _ as isize) };
    best.0
}

/// Client rect of the game window in screen pixels.
fn client(h: HANDLE) -> Option<RECT> {
    unsafe {
        if h.is_null() || IsIconic(h) != 0 {
            return None;
        }
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let mut p = POINT::default();
        ClientToScreen(h, &mut p);
        (r.bottom > 100).then(|| RECT { left: p.x, top: p.y, right: p.x + r.right, bottom: p.y + r.bottom })
    }
}

#[link(name="user32")]
extern "system" {
    #[link_name="SetWindowLongPtrW"]
    fn r45d_set_owner(window: HANDLE, index: i32, value: isize) -> isize;
    #[link_name="GetWindowLongPtrW"]
    fn r45d_get_owner(window: HANDLE, index: i32) -> isize;
}

// Read the window Z-order for adaptive Hub recovery.
#[link(name="user32")]
extern "system" {
    #[link_name="GetWindow"]
    fn hub02_get_window(h: HANDLE, command: u32) -> HANDLE;
}

// HUB04: repair only a confirmed inverted Z-order, without changing presentation or input state.
fn hub04_order(win: HANDLE, game: HANDLE) -> Option<bool> {
    if win.is_null() || game.is_null() || win == game { return None; }
    unsafe {
        let mut cursor = hub02_get_window(win, 0);
        let (mut wi, mut gi) = (None, None);
        for i in 0..512 {
            if cursor.is_null() { break; }
            if cursor == win { wi = Some(i); }
            if cursor == game { gi = Some(i); }
            if wi.is_some() && gi.is_some() { break; }
            cursor = hub02_get_window(cursor, 2);
        }
        wi.zip(gi).map(|(w,g)| w < g)
    }
}

fn hub04_recover(win: HANDLE, game: HANDLE) {
    if !game_focused(game) { return; }
    unsafe {
        if win.is_null() || IsWindowVisible(win) == 0 || IsIconic(game) != 0
            || r45d_get_owner(win,-8) != game as isize { return; }
        if hub04_order(win,game) != Some(false) || !game_focused(game) { return; }
        // HWND_TOP; NOSIZE | NOMOVE | NOACTIVATE | NOOWNERZORDER.
        let ok = SetWindowPos(win,std::ptr::null_mut(),0,0,0,0,
            0x1 | 0x2 | 0x10 | 0x200) != 0;
        log(&format!("HUB04 recovery setpos={ok} above={:?}",hub04_order(win,game)));
    }
}

// Owned, non-topmost pause surface follows the game's Z order, not the desktop.
fn pause_owner(win: HANDLE, owner: HANDLE) -> bool {
    unsafe {
        if r45d_get_owner(win, -8) != owner as isize {
            ShowWindow(win, 0);
            r45d_set_owner(win, -8, owner as isize);
        }
        r45d_get_owner(win, -8) == owner as isize
            && SetWindowPos(win, -2isize as HANDLE, 0, 0, 0, 0, 0x1 | 0x2 | 0x10) != 0
    }
}
fn layer_mode(win: HANDLE, c: &Canvas, x: i32, y: i32, alpha: u8, owned: bool) -> bool {
    if win.is_null() { return false; }
    unsafe {
        let blend = BLENDFUNCTION { op: 0, flags: 0, alpha, format: 1 };
        let pos = POINT { x, y };
        let size = SIZE { cx: c.w, cy: c.h };
        let src = POINT::default();
        if UpdateLayeredWindow(win, std::ptr::null_mut(), &pos, &size, c.dc, &src, 0, &blend, 2) == 0 { return false; }
        SetWindowPos(win, if owned { std::ptr::null_mut() } else { -1isize as HANDLE }, 0, 0, 0, 0, 0x1 | 0x2 | 0x10 | 0x40 | if owned { 0x4 } else { 0 }) != 0
    }
}

fn layer(win: HANDLE, c: &Canvas, x: i32, y: i32, alpha: u8) -> bool {
    layer_mode(win,c,x,y,alpha,false)
}

fn new_window(class: &[u16], interactive: bool) -> HANDLE {
    // Toast passes clicks through; sidebar receives mouse clicks without activation.
    unsafe {
        CreateWindowExW(0x80000 | (if interactive {0} else {0x20}) | 0x8 | 0x80 | 0x0800_0000, class.as_ptr(), class.as_ptr(), 0x8000_0000,
            0, 0, 1, 1, std::ptr::null_mut(), std::ptr::null_mut(), GetModuleHandleW(std::ptr::null()), std::ptr::null_mut())
    }
}

/// An Xbox-like two-note chime (synthesised), as an in-memory WAV.
fn chime(volume: f32) -> Vec<u8> {
    let rate = 44100u32;
    let n = (rate as f32 * 1.1) as usize;
    let mut pcm = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / rate as f32;
        let note = |start: f32, f: f32| {
            if t < start { return 0.0; }
            let u = t - start;
            let env = (u / 0.006).min(1.0) * (-u / 0.28).exp();
            env * ((std::f32::consts::TAU * f * u).sin() + 0.3 * (std::f32::consts::TAU * 2.0 * f * u).sin())
        };
        let v = 0.22 * volume * (note(0.0, 987.8) + note(0.11, 1318.5));
        pcm.push((v.clamp(-1.0, 1.0) * 32000.0) as i16);
    }
    console_audio::encode_pcm16_wav(rate, &pcm)
}

// XInputGetStateEx (ordinal 100) uses the same XINPUT_STATE layout as
// XInputGetState and exposes the otherwise hidden Guide bit (0x0400).
// The extended entry point is undocumented; fall back to the public API.
const PAD_GUIDE: u16 = 0x0400;
static NATIVE_GUIDE_HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
type GetPadState = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;
struct Pad { get: Option<GetPadState>, guide_available: bool }

/// TEST04F: optional native Windows Guide reader.
/// Does not replace or modify the host's XInput implementation.
fn native_guide() -> bool {
    use std::sync::OnceLock;
    use std::sync::atomic::Ordering;

    static API: OnceLock<Option<GetPadState>> = OnceLock::new();


    let api = API.get_or_init(|| unsafe {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetSystemDirectoryW(
                buffer: *mut u16,
                size: u32
            ) -> u32;
        }

        let mut path = [0u16; 1024];

        let len = GetSystemDirectoryW(
            path.as_mut_ptr(),
            path.len() as u32
        ) as usize;

        if len == 0 || len >= path.len() {
            log("TEST04F: system directory unavailable");
            return None;
        }

        let mut full = path[..len].to_vec();
        full.extend("\\xinput1_4.dll".encode_utf16());
        full.push(0);

        let module = LoadLibraryW(full.as_ptr());

        if module.is_null() {
            log("TEST04F: native XInput unavailable");
            return None;
        }

        let proc = GetProcAddress(
            module,
            100usize as *const u8
        );

        if proc.is_null() {
            log("TEST04F: native Guide API unavailable");
            return None;
        }

        log("TEST04F: native XInput Guide reader initialized");

        Some(std::mem::transmute::<
            *mut c_void,
            GetPadState
        >(proc))
    });

    let Some(get) = api else {
        return false;
    };

    let mut pressed = false;

    for slot in 0..4 {
        let mut state = XINPUT_STATE::default();

        if unsafe { get(slot, &mut state) } == 0 {
            pressed |= state.buttons & PAD_GUIDE != 0;
        }
    }

    let previous = NATIVE_GUIDE_HELD.swap(pressed, Ordering::Relaxed);

    if pressed && !previous {
        log("TEST04F: native Guide DOWN");
    }

    if !pressed && previous {
        log("TEST04F: native Guide UP");
    }

    pressed
}

impl Pad {
    fn new() -> Pad {
        unsafe {
            let m = LoadLibraryW(wide("xinput1_4.dll").as_ptr());
            if m.is_null() {
                log("controller: XInput 1.4 unavailable; keyboard remains active");
                return Pad { get: None, guide_available: false };
            }
            // GetProcAddress accepts a low-word ordinal (high word zero).
            let extended = GetProcAddress(m, 100usize as *const u8);
            let guide_available = !extended.is_null();
            let f = if guide_available { extended } else { GetProcAddress(m, b"XInputGetState\0".as_ptr()) };
            log(if guide_available { "controller: XInputGetStateEx ordinal 100 available; Guide enabled" }
                else { "controller: Guide API unavailable; standard XInput / keyboard fallback" });
            Pad { get: (!f.is_null()).then(|| std::mem::transmute::<*mut c_void, GetPadState>(f)), guide_available }
        }
    }
    /// The state of each XInput slot that has a controller.
    fn slots(&self) -> [Option<XINPUT_STATE>;4] {
        let mut all = [None;4];
        let Some(get) = self.get else { return all; };
        for (i, slot) in all.iter_mut().enumerate() {
            let mut state = XINPUT_STATE::default();
            if unsafe { get(i as u32, &mut state) } == 0 { *slot = Some(state); }
        }
        all
    }
    /// Controllers that only the host's SDL3 can see, such as a Steam Controller.
    fn sdl(slots: &[Option<XINPUT_STATE>;4]) -> Option<crate::sdl_input::State> {
        crate::sdl_input::read(slots.map(|s| s.is_some()), crate::sony_input::latest().is_some())
    }
    /// Whether any controller other than a Sony HID one is there.
    fn connected(&self)->bool {let slots=self.slots();slots.iter().any(|s|s.is_some())||Self::sdl(&slots).is_some()}
    fn has_guide(&self)->bool {self.guide_available||Self::sdl(&self.slots()).is_some()||crate::sdl_input::steam_guide_available()}
    /// The left stick pushed the furthest among the controllers, in -1..1, up and right positive.
    fn left_stick(&self) -> (f32,f32) {
        let slots = self.slots();
        let xinput = slots.iter().flatten().map(|s| (s.lx as f32/32767.0, s.ly as f32/32767.0));
        crate::sony_input::stick().into_iter().chain(xinput).chain(Self::sdl(&slots).map(|s| s.stick))
            .fold((0.0,0.0), |best: (f32,f32), (x,y)| if x.abs().max(y.abs()) > best.0.abs().max(best.1.abs()) { (x,y) } else { best })
    }
    /// The four XInput slots, the Sony HID controller, then the SDL3 ones.
    fn buttons(&self) -> [u16;6] {
        let mut all = [0;6];
        let slots = self.slots();
        for (out, state) in all.iter_mut().zip(&slots) {
            *out = state.map_or(0, |s| if self.guide_available { s.buttons } else { s.buttons & !PAD_GUIDE });
        }
        all[4] = crate::sony_input::latest().unwrap_or(0);
        all[5] = Self::sdl(&slots).map_or(0, |s| s.buttons);
        // Keep the shared held-state edge (one toggle even if both readers see Guide).
        // SDL's optional Valve-only observation never changes navigation or other buttons.
        if native_guide() || crate::sdl_input::steam_guide() {
            all[5] |= PAD_GUIDE;
        }
        all
    }
    /// Whether each analog trigger is held, or None without a controller that has them.
    fn triggers(&self) -> Option<[bool;2]> {
        let slots = self.slots();
        slots.iter().flatten().map(|s| [s.lt >= 40, s.rt >= 40]).chain(Self::sdl(&slots).map(|s| s.triggers))
            .reduce(|a, b| [a[0] || b[0], a[1] || b[1]])
    }
}

fn game_focused(game: HANDLE) -> bool { !game.is_null() && unsafe { GetForegroundWindow() } == game }

const TOAST_IN: f32 = 0.18;
const TOAST_OUT: f32 = 0.22;

/// Top-left of a `w` x `h` toast in `area`, `margin` in from the edges of `corner`. The caller
/// checks that the toast fits in `area`.
fn toast_origin(area: RECT, w: i32, h: i32, margin: i32, corner: crate::settings::Corner) -> (i32, i32) {
    runtime_common::toast_origin(area.left, area.top, area.right, area.bottom, w, h, margin, corner)
}

/// The client area that a toast uses: without the open panel, if the toast still fits there.
fn toast_area(client: RECT, panel_w: i32, right_side: bool, _toast_w: i32) -> RECT {
    let mut area = client;
    if right_side { area.right -= panel_w } else { area.left += panel_w }
    area
}

#[cfg(test)]
mod placement_tests {
    use super::*;
    use crate::settings::Corner;
    #[test]
    fn toasts_go_to_the_corner_and_avoid_the_open_panel() {
        let r = RECT { left: 100, top: 50, right: 1700, bottom: 950 };
        assert_eq!(toast_origin(r, 420, 92, 24, Corner::TopRight), (1256, 74));
        assert_eq!(toast_origin(r, 420, 92, 24, Corner::TopLeft), (124, 74));
        assert_eq!(toast_origin(r, 420, 92, 24, Corner::BottomLeft), (124, 834));
        assert_eq!(toast_origin(r, 420, 92, 24, Corner::BottomRight), (1256, 834));
        // A margin larger than the room left keeps the toast inside the area.
        let small = RECT { left: 0, top: 0, right: 430, bottom: 100 };
        assert_eq!(toast_origin(small, 420, 92, 24, Corner::BottomRight), (0, 0));
        assert_eq!(toast_origin(small, 420, 92, 24, Corner::TopLeft), (10, 8));
        // The open panel's side is left out, unless the toast would not fit next to it.
        assert_eq!(toast_area(r, 344, false, 420), RECT { left: 444, ..r });
        assert_eq!(toast_area(r, 344, true, 420), RECT { right: 1356, ..r });
        assert_eq!(toast_area(r, 1300, false, 420), RECT {left:1400,..r});
        assert_eq!(toast_origin(toast_area(r,344,false,420),420,92,24,Corner::BottomCenter),(862,834));
        assert_eq!(toast_area(r, 0, true, 420), r);
    }
}

fn ui(rx: Receiver<(u32, u32)>) {
    log(concat!("MERITLINE ",env!("CARGO_PKG_VERSION")," ADAPTIVE CAPTURE: startup (no in-process WebView2)"));
    log("toast preview hotkey: Ctrl+Shift+Alt+T (visual/audio only; panel may be open)");
    // The game's process isn't DPI aware. With display scaling, the coordinates Windows gives it
    // are smaller than the screen's pixels, while the trophy's desktop copy uses real pixels, so
    // it read a different part of the menu. This thread and its windows use real pixels.
    let dpi = unsafe { crate::win::SetThreadDpiAwarenessContext(-4isize as HANDLE) }; // per monitor v2
    log(&format!("overlay coordinates: real pixels={}", !dpi.is_null()));
    let class = wide("VictoryAchievements");
    let wc = WNDCLASSW { style: 0, wndproc, cls_extra: 0, wnd_extra: 0, instance: unsafe { GetModuleHandleW(std::ptr::null()) },
        icon: std::ptr::null_mut(), cursor: std::ptr::null_mut(), background: std::ptr::null_mut(),
        menu_name: std::ptr::null(), class_name: class.as_ptr() };
    unsafe { RegisterClassW(&wc) };
    let toast_win = new_window(&class, false);
    let list_win = new_window(&class, true);
    let trophy_win = new_window(&class, false);
    unsafe { OURS = [toast_win as usize, list_win as usize, trophy_win as usize] };
    let mut trophy = gdi_trophy::Trophy::new(trophy_win);
    log(&format!("overlay windows: toast={} list={}", !toast_win.is_null(), !list_win.is_null()));

    let path = state::file();
    let (mut progress, first_run, mut unread) = runtime_common::load_progress(&path, log);
    let (n, score) = progress.unlocked();
    log(&format!("loaded {n} unlocked, {score} G{}", if first_run { " (first run: no prior local progress; origin of events not yet known)" } else { "" }));
    let mut save_pending = unread; // retry the read, then merge
    let mut save_retry = Instant::now();
    // Keep every asynchronous SND_MEMORY buffer alive for the entire UI thread.
    let sound_w: [Vec<u16>;5] = std::array::from_fn(|i| chime(i as f32/4.0).chunks(2).map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect());

    let icons = crate::icons::load_all(&state::dir().join("icons"));
    log(&format!("{} icons", icons.iter().filter(|i| i.is_some()).count()));
    let pad = Pad::new();
    crate::sony_input::start();
    if cfg!(feature="diagnostic-no-input-lock") {
        log("input lock: diagnostic build; no hooks installed");
    } else { unsafe { input_lock::install(); } }
    let mut game: HANDLE = std::ptr::null_mut();
    let mut last_find = Instant::now() - Duration::from_secs(10);
    let mut queue: std::collections::VecDeque<(usize,bool)> = Default::default();
    let mut web_clip: Option<isolated_toast::Clip> = None;
    // Freeze the variant once (including Random) while the isolated renderer warms up.
    let mut pending_console: Option<(usize,bool,String,Instant)> = None;
    let mut web_service: Option<isolated_toast::Service> = None;
    let mut web_disabled=cfg!(feature="community-build")||std::env::var("MERITLINE_NATIVE_ONLY").ok().as_deref()==Some("1");
    // A failed host must not permanently disable console visuals after one
    // transient error. Retry at most twice, with a cooldown, without replaying
    // failed achievements or switching to a different visual style.
    let mut web_failures=0u8;
    let mut web_retry=Instant::now();
    let boot_guard=Instant::now()+Duration::from_secs(12);
    let mut focus_since: Option<Instant>=None;
    let mut console_audio: Vec<u16> = Vec::new(); // kept alive until playback is stopped
    let mut toast: Option<(Canvas, Instant, f32, f32)> = None; // canvas, start, scale, seconds held
    let mut list_open = false;
    let mut hub_open = false;
    let mut native_pause_origin = false;
    let mut nav_sound=pause_audio_r38::NavSound::new();
    let mut native_suspended = false;
    let mut pause_owned = false;
    let mut hub04_last_check: Option<Instant> = None;
    let mut native_resume_wait = false;
    let mut last_panel: Option<draw::dashboard::PanelFrame> = None;
    let mut hub_motion: Option<draw::dashboard::Motion> = None;
    let mut hub = draw::dashboard::Hub::open(state::dir().join("pinned-achievements.txt"));
    // Separate presentation state for the pause-only page; the active Hub
    // keeps ownership of the shared pins, path and playtime reader.
    let mut pause_hub = draw::dashboard::Hub::open_pause(state::dir().join("pinned-achievements.txt"));
    // HUB15: load previous sessions and the persistent counter.
    if let Err(e)=hub.init_playtime(&state::dir()){log(&format!("playtime: unavailable ({e})"));}
    let mut was_open = false;
    let mut release_deadline: Option<Instant> = None;
    let mut prefs = crate::settings::Preferences::load();
    let mut prefs_saved = true;
    let mut settings_open = false;
    let mut settings_page = 0usize;
    let mut settings_row = 0usize;
    log(&format!("settings loaded: {prefs:?}"));
    if let Err(e) = crate::theme_store::prepare_folder(&state::dir()) { log(&format!("themes: preset preparation failed: {e}")); }
    let mut themes = crate::theme_store::Themes::open(&state::dir(), crate::settings::load_theme());
    let mut theme_folder_error = false;
    let mut last_theme_poll = Instant::now();
    let mut list_page = 0usize;
    let mut list_dirty = false;
    let mut update_revision=None;
    let mut last_list_rect: Option<(i32,i32,i32,i32)> = None;
    let mut toast_last_frame: Option<(i32,i32,u8)> = None;
    let mut prev_keys = [false; 18];
    let mut prev_settings_key=false;
    let mut hub_remap:Option<(Instant,usize,bool,cfg_remap::Candidate,crate::settings::PadCapture)>=None;
    let mut capture_settings=0usize;
    let mut prev_achievements_key=false;
    let mut prev_shortcut=false;
    // Wait for a clean release before recording a chord, then save on release.
    let mut capture:Option<(Instant,bool,Option<usize>)>=None;
    let mut capture_error=false;
    let mut pad_capture:Option<(Instant,crate::settings::PadCapture)>=None;
    let mut controller_hint=false;
    let mut device_poll=Instant::now()-Duration::from_secs(2);
    let mut sony_press=Instant::now()-Duration::from_secs(2);
    let mut last_home=Instant::now()-Duration::from_secs(2);
    let mut home_held=false;
    let mut prev_pad = [0u16;6];
    let mut stick_nav = stick_nav::StickNav::new();
    let mut last_locale = Instant::now() - Duration::from_secs(5);
    let mut lang01_last = crate::locale::active();
    let mut previous_locale_read: Option<Option<(crate::locale::Locale,u32)>> = None;
    log("title language: reading native SettingsProfileSettings; no Windows/LARP fallback");
    let mut last_stats = Instant::now();
    let mut previous_stats = None;

    loop {
        unsafe {
            let mut m: MSG = std::mem::zeroed();
            while PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, 1) != 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        if game.is_null() || last_find.elapsed() > Duration::from_secs(3) {
            game = game_window();
            last_find = Instant::now();
        }

        if last_locale.elapsed() >= Duration::from_secs(5) {
            last_locale=Instant::now();
            let reading = crate::profile_language::read_saved();
            if previous_locale_read != Some(reading) {
                previous_locale_read = Some(reading);
                match reading {
                    Some((l,h)) => log(&format!("native title language: {l:?} hash=0x{h:08x} (SettingsProfileSettings)")),
                    None => log("native title language: profile unavailable, ambiguous or unrecognized"),
                }
            }
            // A temporary read failure during a profile write does not erase the last known language.
            if let Some((l,_))=reading { if l != crate::locale::Locale::Unknown && l != crate::locale::active() { crate::locale::set(l); list_dirty = true; } }
        }
        let lang01_current = crate::locale::active();
        if lang01_current != lang01_last {
            log(&format!(
                "LANG01 effective language: {:?} -> {:?}",
                lang01_last, lang01_current
            ));
            lang01_last = lang01_current;
            list_dirty = true;
        }

        // Saved changes to the active theme file show while the game runs.
        if last_theme_poll.elapsed() >= Duration::from_secs(1) {
            last_theme_poll = Instant::now();
            if themes.refresh() { list_dirty = true; }
        }
        if last_stats.elapsed() >= Duration::from_secs(30) {
            last_stats = Instant::now();
            let stats = capture_stats();
            if previous_stats != Some(stats) {
                previous_stats = Some(stats);
                log(&runtime_common::format_capture_stats(stats));
            }
        }
        // updates from the game
        let (changed, newly_queued) = runtime_common::drain_progress_events(&rx, &mut progress, prefs.notifications, log);
        for item in newly_queued { queue.push_back(item); }
        if changed { save_pending = true; list_dirty = true; }
        if save_pending && Instant::now() >= save_retry {
            match runtime_common::save_progress_atomic(&path, &mut progress, &mut unread) {
                Ok(()) => { save_pending = false; list_dirty = true; log("progress saved"); }
                Err(e) => { log(&format!("progress save failed: {e}; retry in 5s")); save_retry = Instant::now() + Duration::from_secs(5); }
            }
        }

        let rect = client(game);
        let focused = !game.is_null() && unsafe { GetForegroundWindow() } == game;
        trophy.tick(game, rect, focused, list_open);
        // Keep the native-pause session open while another application owns
        // focus. Suspend its presentation and input processing.
        let native_hidden=list_open&&native_pause_origin&&(!focused||rect.is_none());
        if native_hidden && !native_suspended{
            native_suspended=true;native_resume_wait=true;
            hub.resume_inputs();list_dirty=true;
            log("PAUSE06 R35 FOCUS SUSPEND: retain native Hub state");
        }else if native_suspended&&focused&&rect.is_some()&&list_open&&native_pause_origin{
            native_suspended=false;native_resume_wait=true;
            hub.resume_inputs();list_dirty=true;last_panel=None;hub_motion=None;
            log("PAUSE06 R35 FOCUS RESUME: restore native Hub state");
        }
        if !focused||rect.is_none()||list_open{pause_lifecycle::discard_hub_request();}
        input_lock::native_context(game,!game.is_null()&&!list_open&&release_deadline.is_none(),list_open&&native_pause_origin);
        if focused && rect.is_some(){if focus_since.is_none(){focus_since=Some(Instant::now());}}else{focus_since=None;}
        if web_clip.is_none()&&web_service.as_ref().is_some_and(|s|!s.alive()) {
            web_service=None;
            web_failures+=1;web_disabled=web_failures>=3;
            web_retry=Instant::now()+Duration::from_secs(5);
            log(&format!("TEST04B ToastHost stopped; failures={web_failures}/3 disabled={web_disabled}"));
        }
        if !web_disabled && web_service.is_none() && Instant::now()>=boot_guard && Instant::now()>=web_retry && focus_since.map(|t|t.elapsed()>=Duration::from_secs(3)).unwrap_or(false) {
            web_service=isolated_toast::Service::warm(game as usize);
            if web_service.is_none(){
                web_failures+=1;web_disabled=web_failures>=3;
                web_retry=Instant::now()+Duration::from_secs(5);
                log(&format!("TEST04B ToastHost spawn failed; failures={web_failures}/3 disabled={web_disabled}"));
            }
        }
        let rect_key = rect.map(|r| (r.left,r.top,r.right,r.bottom));
        if rect_key != last_list_rect { list_dirty = true; last_list_rect = rect_key; }

        // Native UI input, independently edge-triggered for each controller/key chord.
        let key = |vk: i32| {
            if matches!(vk,0x1b|0x08) {
                input_lock::hub_back_key(vk)
            } else {
                (unsafe {GetAsyncKeyState(vk)} as u16 & 0x8000)!=0
            }
        };
        let ctrl=key(0x11); let shift=key(0x10); let alt=key(0x12); let win=key(0x5b)||key(0x5c);
        let keys = runtime_common::build_ui_keys(ctrl, shift, alt, win, key);
        let pressed = |i: usize| focused && keys[i] && !prev_keys[i];

        if list_open && keys[16] != prev_keys[16] {
            log(&format!(
                "TEST09C ESC {} focused={} hub={} native={} suspended={} resume_wait={} motion={} gate={} edge={}",
                if keys[16] {"DOWN"} else {"UP"},
                focused,
                hub_open,
                native_pause_origin,
                native_suspended,
                native_resume_wait,
                hub_motion.is_some(),
                input_lock::installed(),
                pressed(16)
            ));
        }
        let b = pad.buttons();
        let native_quiet=native_suspended||native_resume_wait;
        nav_sound.set_active(list_open&&native_pause_origin&&focused&&rect.is_some()&&!native_quiet&&prefs.sound&&prefs.nav_sound&&prefs.volume>0);
        if native_resume_wait&&focused&&rect.is_some()&&
            b.iter().all(|v|*v==0)&&keys.iter().all(|v|!*v)&&!key(0x72)&&!ctrl&&!shift&&!alt&&!win{
            native_resume_wait=false;
        }
        let sony=crate::sony_input::latest().is_some();
        let guide_available = sony || pad.has_guide();
        // Physical Sony wins if a mapped XInput controller reports the same press.
        let sony_edge=sony && b[4]&!prev_pad[4]!=0;
        let xbox_edge=[0,1,2,3,5].iter().any(|&i|b[i]&!prev_pad[i]!=0);
        let old_device=crate::settings::device();
        let mut device=old_device;
        if focused && sony_edge {device=2;sony_press=Instant::now();} else if focused && xbox_edge && (!sony||sony_press.elapsed()>Duration::from_millis(300)) {device=1;}
        if device_poll.elapsed()>=Duration::from_secs(1) {
            device_poll=Instant::now();
            let xbox=pad.connected();
            if sony && (device==0 || !xbox){device=2;}else if !sony{device=if xbox{1}else{0};}
        }
        if crate::settings::set_device(device){list_dirty=true;log(&format!("console device: {device}"));}
        let pause_ps=match prefs.interface_style { 2=>false, 3=>true, _=>draw::dashboard::pause_platform(device,prefs.prompt_mode,prefs.effective_interface()==3) };
        use crate::settings as cfg;
        let pad_down = |mask: u16| focused && cfg::controller_edge(mask,b,prev_pad);
        let stick=if focused&&list_open&&!native_quiet {let (x,y)=pad.left_stick();stick_nav.sample(x,y,Instant::now())} else {stick_nav.block();0};
        // A direction from the D-pad or the left stick.
        let nav_down = |mask: u16| pad_down(mask) || stick&mask!=0;
        // A physical Sony pad and its virtual XInput mirror may report
        // the same shoulder on different polls. Coalesce held state.
        let pause_tab_down=|mask:u16| mask!=0&&focused&&list_open&&hub_open&&b.iter().any(|v|*v&mask==mask)&&!prev_pad.iter().any(|v|*v&mask==mask);
        let pad_binding=cfg::effective_controller(prefs.controller,guide_available);
        // Physical and virtual DS4Windows Guide reports may arrive on different polls.
        let any_home=b.iter().any(|v|v&PAD_GUIDE!=0);
        let home_edge=focused && any_home && !home_held && last_home.elapsed()>=Duration::from_millis(350);
        home_held=any_home;
        let controller_pressed=if pad_binding==PAD_GUIDE{home_edge}else{pad_down(pad_binding)};
        if controller_pressed && pad_binding==PAD_GUIDE {last_home=Instant::now();log(if b[4]&PAD_GUIDE!=0{"FIX13 controller: PS/Guide edge (Sony HID)"}else if NATIVE_GUIDE_HELD.load(std::sync::atomic::Ordering::Relaxed){"controller: Guide edge (Windows native XInput)"}else if b[5]&PAD_GUIDE!=0{"controller: Guide edge (SDL3)"}else{"FIX13 controller: PS/Guide edge (XInput/virtual pad)"});}
        let mods=(if ctrl{cfg::CTRL}else{0})|(if shift{cfg::SHIFT}else{0})|(if alt{cfg::ALT}else{0});
        let shortcut_held=cfg::shortcut_held(prefs.shortcut,mods,win,key);
        let keyboard_pressed=focused&&shortcut_held&&!prev_shortcut;
        let settings_key_held=cfg::shortcut_held(prefs.settings_key,mods,win,key);
        let settings_pressed=focused&&list_open&&hub_open&&settings_key_held&&!prev_settings_key;
        let settings_pad=cfg::settings_pad_available(prefs.settings_pad,guide_available);
        let settings_pad_pressed=pause_tab_down(settings_pad);
        let achievements_held=cfg::shortcut_held(prefs.achievements_key,mods,win,key);
        let achievements_pressed=focused&&list_open&&hub_open&&achievements_held&&!prev_achievements_key;
        let achievements_pad_pressed=pause_tab_down(cfg::settings_pad_available(prefs.achievements_pad,guide_available));
        let mut preview_requested=false;
        // A settings row to apply: (page, row, direction). Theme rows act on files, so they
        // are applied here instead of in Preferences::change_page.
        let mut apply:Option<(usize,usize,i32)>=None;
        let before_prefs=prefs;
        let mouse = MOUSE_CLICK.swap(0,Ordering::Relaxed);
        let mouse = if input_lock::suppress_entry_mouse(){0}else{mouse};
        let hub_clicked=if focused&&list_open&&hub_open&&mouse!=0 {
            rect.map(|r|{let g=draw::dashboard::Geometry::for_session((r.right-r.left) as f32,(r.bottom-r.top) as f32,native_pause_origin);let n=mouse-1;{let (x,y)=g.point((n&0xffff) as f32,((n>>16)&0xffff) as f32); if native_pause_origin {g.pause_banner_point(x,y)}else{(x,y)}}})
        }else{None};
        let clicked = if focused && list_open && !hub_open && mouse != 0 {
            rect.map(|r| {let (base,_)=draw::drawer_geometry((r.right-r.left) as f32,(r.bottom-r.top) as f32);let s=base*prefs.scale_pct() as f32/100.0;let n=mouse-1;((n&0xffff) as f32/s,((n>>16)&0xffff) as f32/s)})
        } else {None};
        // Show the action glyph corresponding to the most recent real UI input.
        if let Some(e)=hub.update_playtime(focused&&!list_open){log(&format!("playtime: {e}"));}
        let clicked_hint=controller_hint;
        let nav_click=if !native_pause_origin&&hub_open&&focused&&list_open&&mouse!=0 {
            rect.and_then(|r|{let cw=(r.right-r.left) as f32;let ch=(r.bottom-r.top) as f32;
                let g=draw::dashboard::Geometry::for_session(cw,ch,native_pause_origin);let (base,_)=draw::drawer_geometry(cw,ch);
                let s=base*prefs.scale_pct() as f32/100.0;let n=mouse-1;
                draw::dashboard::nav_hit(g,s,&prefs,clicked_hint,(n&0xffff) as f32,((n>>16)&0xffff) as f32)})
        }else{clicked.and_then(|(x,y)|draw::nav_target(&prefs,clicked_hint,x,y))};
        let pad_edge=(0..b.len()).any(|i|b[i]&!prev_pad[i]&cfg::DIGITAL!=0);
        let next_hint=if focused && (pad_edge||stick!=0) {true} else if focused&&(keyboard_pressed||settings_pressed||achievements_pressed||mouse!=0||(0..keys.len()).any(|i|pressed(i))){false}else{controller_hint};
        if next_hint!=controller_hint {controller_hint=next_hint;list_dirty=true;}
        let remap_was_active=hub_remap.is_some();
        if let Some((start,row,mut armed,mut candidate,mut pc))=hub_remap {
            use cfg_remap::Candidate as C;
            let footer=hub_clicked.and_then(|(x,y)|hub.remap_footer(x,y));
            let down:Vec<usize>=(0x30..=0x87).filter(|&vk|cfg::candidate(vk)&&key(vk as i32)).collect();
            let neutral=down.is_empty()&&mods==0&&!win&&!key(0x0d)&&!key(0x1b)&&b.iter().all(|v|*v==0)&&!key(1);
            let cancel=!focused||native_quiet||!list_open||!hub_open||hub.pause_settings_row()!=Some(row)||pressed(16)||pressed(15)||pad_down(0x2000)||footer==Some(false)||start.elapsed()>Duration::from_secs(30);
            let mut done=cancel;
            if !done {
                if !armed {if neutral{armed=true;}}
                else if row%2==0 {
                    match pc.sample(b){
                        cfg::PadResult::Save(v)=>{candidate=C::ReadyPad(v);},
                        cfg::PadResult::Cancel=>done=true,
                        cfg::PadResult::Invalid=>{hub.remap_text=Some(crate::locale::interface("Invalid button. Try again").into());},
                        cfg::PadResult::Wait=>{},
                    }
                } else if let C::Key(v)=candidate {
                    if neutral{candidate=C::ReadyKey(v);}
                } else if down.len()==1&&!win {candidate=C::Key(mods|down[0]);}
                if !done && matches!(candidate,C::ReadyKey(_)|C::ReadyPad(_)) {
                    if let Some(next)=cfg_remap::proposal(prefs,row,candidate){prefs=next;done=true;}
                    else{candidate=C::Empty;pc=cfg::PadCapture::default();armed=false;hub.remap_text=Some(crate::locale::interface("Conflict / invalid. Try again").into());}
                }
            }
            if done{hub_remap=None;hub.remap_text=None;}else{hub_remap=Some((start,row,armed,candidate,pc));}
            list_dirty=true;
        } else if native_quiet {
            // Ignore pending input from the focus-loss/resume interval.
            // Edge detectors below still sample the physical input.
        } else if focused && rect.is_some() && !list_open && pause_lifecycle::take_hub_request() {
            input_lock::native_context(game,false,true);
            capture=None;pad_capture=None;capture_error=false;
            hub.swap_view(&mut pause_hub);
            hub.pause_auto_check();
            hub.leave();hub_open=true;list_open=true;settings_open=false;
            log("PAUSE06 R35 VIEW PAUSE: independent presentation");
            log("PAUSE06 R38 VIEW PAUSE: original iguana detail hub");
            native_pause_origin=true;list_dirty=true;hub_motion=None;
            log("PAUSE06 UI HUB OPEN: native pause entry; R38 original full page");
        } else if let Some((start,mut c))=pad_capture {
            if !focused||!list_open||!settings_open||pressed(16)||pressed(15)||start.elapsed()>Duration::from_secs(20)||clicked.is_some_and(|(x,y)|draw::nav_target(&prefs,clicked_hint,x,y).is_some()) {
                pad_capture=None;capture_error=false;list_dirty=true;
            } else {
                let before=c.pending;
                match c.sample(b) {
                    cfg::PadResult::Wait=>{pad_capture=Some((start,c));if c.pending!=before {list_dirty=true;}},
                    cfg::PadResult::Save(mask)=>{if runtime_common::apply_pad_binding(&mut prefs,capture_settings,mask){pad_capture=None;capture_error=false;}else{pad_capture=Some((start,c));capture_error=true;}list_dirty=true;},
                    cfg::PadResult::Cancel=>{pad_capture=None;capture_error=false;list_dirty=true;},
                    cfg::PadResult::Invalid=>{pad_capture=Some((start,c));capture_error=true;list_dirty=true;},
                }
            }
        } else if let Some((start,armed,pending))=capture {
            if !focused || !list_open || !settings_open || pressed(16) || pressed(15) || pad_down(0x2000) || start.elapsed()>Duration::from_secs(20) || clicked.is_some_and(|(x,y)|draw::nav_target(&prefs,clicked_hint,x,y).is_some()) {
                capture=None;capture_error=false;list_dirty=true;
            } else {
                let down:Vec<usize>=(0x30..=0x87).filter(|&vk|cfg::candidate(vk)&&key(vk as i32)).collect();
                if !armed {
                    if down.is_empty()&&mods==0&&!win&&!key(0x0d){capture=Some((start,true,None));list_dirty=true;}
                } else if let Some(code)=pending {
                    if !key((code&255) as i32)&&mods==0&&!win {
                        if runtime_common::apply_key_binding(&mut prefs,capture_settings,code){capture=None;capture_error=false;}else{capture=Some((start,true,None));capture_error=true;}list_dirty=true;
                    }
                } else if down.len()==1&&!win {
                    let code=mods|down[0];
                    if runtime_common::is_valid_capture_key(capture_settings,code) {capture=Some((start,true,Some(code)));capture_error=false;list_dirty=true;}
                    else if !capture_error {capture_error=true;list_dirty=true;}
                }
            }
        } else if focused && rect.is_some() && release_deadline.is_none() && (pressed(15) || controller_pressed || keyboard_pressed) {
            if list_open && !pressed(15) && (controller_pressed || keyboard_pressed) {
                list_open=false;hub_open=false;hub.leave();
            } else {
                if !list_open {hub.swap_view(&mut pause_hub);hub.leave();hub.pause_auto_check();}
                native_pause_origin=true;hub_open=true;list_open=true;settings_open=false;hub_motion=None;
                hub.set_pause_tab(if pressed(15){4}else{0});
                input_lock::native_context(game,false,true);
            }
            list_dirty=true;
            log(&format!("native hub shortcut: open={list_open}"));
        } else if list_open && hub_motion.is_some() {
            // A moving surface has no stable hit targets. Global close/recovery above remain available.
        } else if list_open && !native_pause_origin && ((!hub_open || !hub.editing) && (nav_click.is_some() || settings_pressed||settings_pad_pressed||achievements_pressed||achievements_pad_pressed)) {
            use draw::NavTarget;
            let current=if hub_open{1}else if settings_open{2}else{0};
            let target=if let Some(target)=nav_click{target}else if settings_pressed||settings_pad_pressed{NavTarget::Next}else if achievements_pressed||achievements_pad_pressed{NavTarget::Previous}else{NavTarget::Tab(current)};
            if let Some(next)=runtime_common::apply_nav_target(current,target,&mut hub_open,&mut settings_open,&mut settings_page,&mut settings_row){
                hub.leave();list_dirty=true;
                log(&format!("achievement navigation: {current} -> {next}"));
            }
        } else if list_open && hub_open {
            use draw::dashboard::{Action as HA,Outcome as HO};
            let ps=if native_pause_origin{pause_ps}else{prefs.effective_interface()==3};
            let before_tab=hub.pause_tab_index();
            let before_community=hub.pause_community_selection();
            let before_achievement=hub.pause_selected_achievement(&progress,ps);
            hub.keyboard_style(&prefs);
            // HUB12: analog triggers are separate from digital XInput button masks.
            let hub_triggers=if hub.editing&&focused {pad.triggers()}else{None};
            if hub.trigger_sample(hub_triggers){list_dirty=true;}
            let can_type=input_lock::installed();
            let search_edge=hub.search_edge(focused&&key(0x72));
            let escape_back=pressed(16);
            let controller_back=pad_down(0x2000);
            let backspace_back=!hub.editing&&pressed(17);
            let back=controller_back||escape_back||backspace_back;

            if back {
                log(&format!(
                    "TEST09B HUB BACK escape={} controller={} backspace={} gate={} native={} editing={}",
                    escape_back,controller_back,backspace_back,
                    can_type,native_pause_origin,hub.editing
                ));
            }
            let result=if native_pause_origin{
                    // The pause-only hub has five tabs and a list/detail
                    // cursor. Its controls never open the sidebar's keyboard.
                    if back{hub.action(HA::Back,&progress,ps,can_type)}
                    else if !hub.editing && (settings_pressed || settings_pad_pressed || achievements_pressed || achievements_pad_pressed) {
                        hub.action(if settings_pressed || settings_pad_pressed {HA::Right} else {HA::Left},&progress,ps,can_type)
                    }
                    else if hub.pause_settings_row().is_some() && (hub_clicked.is_some() || pressed(11)||pressed(12)||nav_down(0x4)||nav_down(0x8)||pressed(13)||pad_down(0x1000)) {
                        let mut target=None;let mut dir=1;let mut slider=None;
                        if let Some((x,y))=hub_clicked{
                            if let Some(i)=hub.pause_settings_click(x,y){
                                if i<6{target=Some(i);}
                                else if i==9&& (640. ..=845.).contains(&x){slider=Some((i,((x-650.)/185.).clamp(0.,1.)));}
                                else if matches!(i,7|8|14|17|18)|| (matches!(i,6|10|11|12|13|15|16)&&x>=920.){target=Some(i);dir=if x<960.&&matches!(i,6|10|11|12|13|15|16){-1}else{1};}
                            }else if hub.remap_footer(x,y)==Some(true){target=hub.pause_settings_row();}else{let _=hub.click(x,y,&progress,ps,can_type);}
                        }else{target=hub.pause_settings_row();dir=if pressed(11)||nav_down(0x4){-1}else{1};}
                        if let Some((i,t))=slider{match i{9=>prefs.volume=(t*4.).round() as usize,_=>{}}}
                        if let Some(i)=target{match i{0..=5=>{if hub_clicked.is_some()||pressed(13)||pad_down(0x1000){hub_remap=Some((Instant::now(),i,false,cfg_remap::Candidate::Empty,cfg::PadCapture::default()));hub.remap_text=Some(if i%2==0{crate::locale::interface("Press a button...")}else{crate::locale::interface("Press a key...")}.into());}else{prefs.toggle_overlay_binding(i);}},14=>{if hub_clicked.is_some()||pressed(13)||pad_down(0x1000){preview_requested=true;}},16=>apply=Some((3,cfg::THEME_ROW,dir)),17=>{if hub_clicked.is_some()||pressed(13)||pad_down(0x1000){apply=Some((3,cfg::FOLDER_ROW,dir));}},_=>{if let Some((page,row))=runtime_common::pause_setting_mapping(i){apply=Some((page,row,dir));}}}}
                        HO::Changed
                    }
                    else if let Some((x,y))=hub_clicked{hub.click(x,y,&progress,ps,can_type)}
                    else if pressed(11){hub.action(HA::Left,&progress,ps,can_type)}
                    else if pressed(12){hub.action(HA::Right,&progress,ps,can_type)}
                    else if pressed(1)||nav_down(0x4){hub.action(HA::Prev,&progress,ps,can_type)}
                    else if pressed(2)||nav_down(0x8){hub.action(HA::Next,&progress,ps,can_type)}
                    else if pressed(9)||nav_down(0x1){hub.action(HA::Up,&progress,ps,can_type)}
                    else if pressed(10)||nav_down(0x2){hub.action(HA::Down,&progress,ps,can_type)}
                    else if pressed(13)||pad_down(0x1000){hub.action(HA::Pin,&progress,ps,can_type)}
                    else{HO::None}
                }
                else if back {hub.action(HA::Back,&progress,ps,can_type)}
                else if let Some((x,y))=hub_clicked{hub.click(x,y,&progress,ps,can_type)}
                else if hub.editing&&pad_down(0x100){hub.action(HA::CursorLeft,&progress,ps,can_type)}
                else if hub.editing&&pad_down(0x200){hub.action(HA::CursorRight,&progress,ps,can_type)}
                else if hub.editing&&pad_down(0x40){hub.action(HA::Caps,&progress,ps,can_type)}
                else if hub.editing&&pad_down(0x10){hub.action(HA::Search,&progress,ps,can_type)}
                else if search_edge{hub.action(HA::Search,&progress,ps,can_type)}
                else if pressed(13)||pad_down(0x1000){hub.action(HA::Pin,&progress,ps,can_type)}
                else if pressed(14)||pad_down(0x4000){hub.action(HA::Filter,&progress,ps,can_type)}
                else if pressed(8)||pad_down(0x8000){hub.action(HA::Sort,&progress,ps,can_type)}
                else if pressed(1)||(native_pause_origin&&!hub.editing&&pad_down(0x100)){hub.action(HA::Prev,&progress,ps,can_type)}
                else if pressed(2)||(native_pause_origin&&!hub.editing&&pad_down(0x200)){hub.action(HA::Next,&progress,ps,can_type)}
                else if pressed(11)||nav_down(0x4){hub.action(HA::Left,&progress,ps,can_type)}
                else if pressed(12)||nav_down(0x8){hub.action(HA::Right,&progress,ps,can_type)}
                else if pressed(9)||nav_down(0x1){hub.action(HA::Up,&progress,ps,can_type)}
                else if pressed(10)||nav_down(0x2){hub.action(HA::Down,&progress,ps,can_type)}
                else{HO::None};
            if native_pause_origin && before_tab!=hub.pause_tab_index(){
                let sent=nav_sound.tick(prefs.volume);
                log(&format!("PAUSE06 R38 TAB CHANGE from={before_tab:?} to={:?} sound_queued={sent}",hub.pause_tab_index()));
            }
            if native_pause_origin&&before_tab==hub.pause_tab_index()&&before_community!=hub.pause_community_selection(){
                let sent=nav_sound.tick(prefs.volume);
                log(&format!("PAUSE06 R38 COMMUNITY SELECT from={before_community:?} to={:?} sound_queued={sent}",hub.pause_community_selection()));
            }
            if native_pause_origin&&before_tab==hub.pause_tab_index()&&before_achievement.is_some()&&hub.pause_selected_achievement(&progress,ps).is_some()&&before_achievement!=hub.pause_selected_achievement(&progress,ps){
                let _=nav_sound.tick(prefs.volume);
            }
            if result==HO::OpenSupport&&native_pause_origin&&focused{
                let code=unsafe{ShellExecuteW(std::ptr::null_mut(),wide("open").as_ptr(),wide(draw::dashboard::COMMUNITY_URL).as_ptr(),std::ptr::null(),std::ptr::null(),1)} as isize;
                hub.set_support_error(code<=32);
                log(&format!("PAUSE06 R38 COMMUNITY OPEN result={code}"));
            }
            if result==HO::Back {
                nav_sound.set_active(false);
                hub_open=false;hub.leave();
                if native_pause_origin {
                    list_open=false;
                    log("PAUSE06 UI HUB CLOSE: return to game pause");
                } else {log("achievement hub: return to sidebar");}
            }
            if result!=HO::None{list_dirty=true;}
            if hub_open&&focused&&hub.type_keys(key,ctrl,alt,win,can_type){list_dirty=true;}
        } else if list_open {
            if settings_open {
                use crate::settings as cfg;
                let back=pressed(17)||(pressed(16)&&input_lock::installed())||pad_down(0x2000);
                if back {
                    runtime_common::settings_back(&mut settings_open,&mut settings_page,&mut settings_row);
                    list_dirty=true;
                } else if let Some((x,y))=clicked {
                    if (8.0..336.0).contains(&x) {
                        if let Some(row)=cfg::row_at(settings_page,y) {
                            settings_row=row;
                            if settings_page==cfg::ROOT {
                                settings_page=row+1;settings_row=0;
                            } else if settings_page==1&&(row<6&&row%2==0) {capture_settings=row/2;pad_capture=Some((Instant::now(),cfg::PadCapture::default()));capture_error=false;}
                            else if settings_page==1&&(row<6&&row%2==1) {capture_settings=row/2;capture=Some((Instant::now(),false,None));capture_error=false;}
                            else if settings_page==2&&row==3 {preview_requested=true;}
                            else {apply=Some((settings_page,row,cfg::click_dir(settings_page,row,x)));}
                            list_dirty=true;
                        }
                    }
                } else if pressed(9)||nav_down(0x1) {
                    runtime_common::settings_move_row(settings_page,&mut settings_row,false);list_dirty=true;
                } else if pressed(10)||pressed(14)||nav_down(0x2) {
                    runtime_common::settings_move_row(settings_page,&mut settings_row,true);list_dirty=true;
                } else if pressed(11)||pressed(12)||pressed(13)||nav_down(0x4)||nav_down(0x8)||pad_down(0x1000) {
                    let left=pressed(11)||nav_down(0x4);
                    if settings_page==cfg::ROOT {
                        if !left && settings_row<cfg::page_rows(cfg::ROOT) {settings_page=settings_row+1;settings_row=0;}
                    } else if settings_page==1&&(settings_row<6&&settings_row%2==0) {
                        if pressed(13)||pad_down(0x1000){capture_settings=settings_row/2;pad_capture=Some((Instant::now(),cfg::PadCapture::default()));capture_error=false;}
                    } else if settings_page==1&&(settings_row<6&&settings_row%2==1) {
                        if pressed(13)||pad_down(0x1000){capture_settings=settings_row/2;capture=Some((Instant::now(),false,None));capture_error=false;}
                    } else if settings_page==1&&settings_row>=6 {
                        if settings_row==6 {prefs.change_page(1,settings_row,if left{-1}else{1});}else if pressed(13)||pad_down(0x1000){prefs.change_page(1,settings_row,1);}
                    } else if settings_page==2&&settings_row==3 {
                        if pressed(13)||pad_down(0x1000){preview_requested=true;}
                    } else if settings_page==3&&settings_row==cfg::FOLDER_ROW {
                        if pressed(13)||pad_down(0x1000){apply=Some((settings_page,settings_row,1));}
                    } else {apply=Some((settings_page,settings_row,if left{-1}else{1}));}
                    list_dirty=true;
                }
            } else if pressed(13)||pad_down(0x1000) {
                hub_open=true;hub.leave();list_dirty=true;log("achievement hub: open native pilot");
            } else if pad_down(0x2000)||(pressed(16)&&input_lock::installed()) {list_open=false;list_dirty=true;}
            else if (pressed(1)||pressed(9)||pressed(11)||nav_down(0x4)||nav_down(0x1))&&list_page>0 {list_page-=1;list_dirty=true;}
            else if (pressed(2)||pressed(10)||pressed(12)||nav_down(0x8)||nav_down(0x2))&&list_page+1<draw::pages() {list_page+=1;list_dirty=true;}
        }
        if let Some((page,row,dir))=apply {
            match (page,row) {
                (3,cfg::THEME_ROW)|(3,cfg::INTERFACE_RESET_ROW) => {
                    prefs_saved=runtime_common::apply_theme_setting(row,dir,&mut prefs,&mut themes);
                    log(&format!("theme selected: {:?}; registry saved={prefs_saved}",themes.selection()));
                }
                (3,cfg::FOLDER_ROW) => {
                    theme_folder_error=match crate::theme_store::prepare_folder(&state::dir()) {
                        Ok(dir)=>{
                            // A result above 32 is success.
                            let code=unsafe {ShellExecuteW(std::ptr::null_mut(),wide("open").as_ptr(),wide(&dir.to_string_lossy()).as_ptr(),std::ptr::null(),std::ptr::null(),1)} as isize;
                            log(&format!("themes folder open: {} result={code}",dir.display()));
                            code<=32
                        }
                        Err(e)=>{log(&format!("themes folder unavailable: {e}"));true}
                    };
                }
                _ => prefs.change_page(page,row,dir),
            }
            list_dirty=true;
        }
        if prefs != before_prefs {
            prefs_saved=prefs.save(); list_dirty=true;
            log(&format!("settings changed: {prefs:?}; registry saved={prefs_saved}"));
            if before_prefs.notifications && !prefs.notifications { web_clip=None; pending_console=None; queue.clear(); toast=None; toast_last_frame=None; unsafe {ShowWindow(toast_win,0); PlaySoundW(std::ptr::null(),std::ptr::null_mut(),0); } }
            else if !prefs.sound || prefs.volume==0 {unsafe {PlaySoundW(std::ptr::null(),std::ptr::null_mut(),0);}}
        }
        // Replay the real toast locally without modifying achievement state.
        // Keep the same queue and rendering/audio path, even with the drawer open.
        // Ignore repeat presses while a real or preview toast is pending/visible.
        if preview_requested || (!remap_was_active && hub_remap.is_none() && capture.is_none() && pad_capture.is_none() && pressed(3)) {
            if rect.is_none() || toast.is_some() || pending_console.is_some() || web_clip.is_some() || !queue.is_empty() {
                log("toast preview skipped: game window unavailable or toast busy");
            } else {
                queue.push_back((0,true)); // id 1: visual/audio preview only
                log("toast preview: id=1 (visual/audio only; progress unchanged)");
            }
        }
        prev_shortcut=cfg::shortcut_held(prefs.shortcut,mods,win,key);
        prev_settings_key=cfg::shortcut_held(prefs.settings_key,mods,win,key);
        prev_achievements_key=cfg::shortcut_held(prefs.achievements_key,mods,win,key);
        prev_keys = keys;
        prev_pad = b;

        // Present the drawer before activating the input gate.
        // Release any previous closing gate before starting the new transaction.
        if list_open && !was_open {
            input_lock::set(std::ptr::null_mut());
            input_lock::poll_sdl();
            release_deadline=None;
        }
        // Only the pause About page redraws for updater state transitions.
        let update_now=if list_open&&hub_open&&native_pause_origin{hub.pause_update_revision()}else{None};
        if update_now!=update_revision{if update_now.is_some(){list_dirty=true;}update_revision=update_now;}
        // list
        let pause_visible = list_open && hub_open && native_pause_origin;
        PAUSE_FOCUS_TARGET.store(if pause_visible && rect.is_some(){game as usize}else{0},Ordering::Release);
        if pause_visible && !game.is_null() && (!pause_owned || unsafe { r45d_get_owner(list_win,-8) } != game as isize) {
            pause_owned = pause_owner(list_win,game);
            list_dirty=true;
            log(&format!("PAUSE06 R45D OWNER attached={pause_owned}"));
        } else if !pause_visible && pause_owned {
            unsafe { ShowWindow(list_win,0); r45d_set_owner(list_win,-8,0); }
            pause_owned=false;list_dirty=true;
        }
        match (list_open && (focused || (pause_visible && pause_owned)), rect) {
            (true, Some(r)) if list_dirty => {
                let was_hub=hub_open;
                let (cw,ch) = ((r.right-r.left) as f32,(r.bottom-r.top) as f32);
                let (base, height) = draw::drawer_geometry(cw,ch);
                let s = base*prefs.scale_pct() as f32/100.0;
                log(&format!("menu render begin: page={list_page} scale={s}"));
                let rows=draw::ThemeRow{name:&themes.theme().name,file:themes.name(),folder_error:theme_folder_error};
                let canvas=if hub_open {
                    let g=draw::dashboard::Geometry::for_session(cw,ch,native_pause_origin);
                    draw::dashboard::render(&hub,&progress,&icons,if native_pause_origin{pause_ps}else{prefs.effective_interface()==3},g,input_lock::installed(),&prefs,controller_hint,themes.theme(),s,themes.name().is_some(),themes.position())
                }else if settings_open {draw::preferences(&prefs,settings_page,settings_row,s,height,prefs_saved,capture.map(|(_,_,pending)|pending),pad_capture.map(|(_,c)|c.pending),capture_error,capture_settings,controller_hint,input_lock::installed(),themes.theme(),&rows)} else {draw::list_with_hint(&progress,&icons,list_page,s,height,controller_hint,&prefs,themes.theme())};
                if let Some(c) = canvas {
                    log("menu render OK; presenting");
                    let x = if hub_open{r.left+((r.right-r.left-c.w)/2).max(0)}else if prefs.right_side { (r.right-c.w).max(r.left) } else { r.left };
                    let y = if hub_open{r.top+((r.bottom-r.top-c.h)/2).max(0)}else{r.top};
                    // A full pause page must hide its underlay, independent
                    // of the user's conventional drawer-opacity setting.
                    let alpha=if native_pause_origin&&hub_open{255}else{(255*prefs.opacity_pct()/100) as u8};
                    let target=draw::dashboard::PanelFrame{canvas:c,x,y,alpha,hub:hub_open};
                    // Redraws caused by live data or geometry changes supersede an in-flight animation.
                    hub_motion=None;
                    let prior=last_panel.take();
                    if let Some(from)=prior.filter(|f|!native_pause_origin&&draw::dashboard::Motion::compatible(f,&target,prefs.right_side)) {
                        hub_motion=Some(draw::dashboard::Motion::new(from,target,prefs.right_side));
                        log("achievement hub: width transition start");
                    }else{
                        let ok=layer_mode(list_win,&target.canvas,target.x,target.y,target.alpha,pause_visible&&pause_owned);
                        log(&format!("menu present result={ok}"));
                        if native_pause_origin&&hub_open{log(&format!("PAUSE06 R35 FULL PAGE result={ok} alpha={} size={}x{}",target.alpha,target.canvas.w,target.canvas.h));log(&format!("PAUSE06 R38 FULL PAGE result={ok} size={}x{}",target.canvas.w,target.canvas.h));}
                        if ok{last_panel=Some(target);}else{if !pause_visible{list_open=false;}unsafe{ShowWindow(list_win,0);}}
                    }
                } else {
                    hub_motion=None;last_panel=None;
                    if native_pause_origin{log("PAUSE06 R35 FULL PAGE unavailable; return to pause");list_open=false;}
                    else if hub_open {log("achievement hub: render unavailable; returning to sidebar");hub_open=false;hub.leave();}
                    else {log("menu render unavailable; closed safely");list_open=false;}
                    unsafe { ShowWindow(list_win,0) };
                }
                list_dirty = list_open && !hub_open && was_hub;
            }
            (true, Some(_)) => {}
            _ => {
                hub_motion=None;last_panel=None;
                if list_open && (!focused || rect.is_none()) && !native_pause_origin {
                    list_open = false;
                }
                unsafe { ShowWindow(list_win, 0) };
                list_dirty = true;
            }
        }

        // Check only an already presented, owned native Hub while the game has focus.
        // Unknown order or failed recovery leaves the original close/input paths intact.
        if list_open && pause_visible && pause_owned && focused && rect.is_some() && last_panel.is_some() {
            if hub04_last_check.map_or(true, |at| at.elapsed() >= Duration::from_millis(250)) {
                hub04_last_check=Some(Instant::now());
                hub04_recover(list_win,game);
            }
        } else { hub04_last_check=None; }
        // Animate cached, already rendered native DIBs, not the game or the HTML renderer.
        if let Some(mut motion)=hub_motion.take(){
            if list_open&&focused&&rect.is_some(){
                if motion.finished(){
                    let target=motion.to;
                    if layer(list_win,&target.canvas,target.x,target.y,target.alpha){last_panel=Some(target);log("achievement hub: width transition complete");}
                    else{list_open=false;unsafe{ShowWindow(list_win,0);}}
                }else if motion.due(){
                    let ok=if let Some(frame)=motion.frame(){layer(list_win,&frame.canvas,frame.x,frame.y,frame.alpha)}else{false};
                    if ok{hub_motion=Some(motion);}else{
                        let target=motion.to;
                        if layer(list_win,&target.canvas,target.x,target.y,target.alpha){last_panel=Some(target);log("achievement hub: transition fallback to final frame");}
                        else{list_open=false;unsafe{ShowWindow(list_win,0);}}
                    }
                }else{hub_motion=Some(motion);}
            }
        }
        // Successful presentation activates the input gate only.
        // Never synthesize Escape or modify the game pause state.
        if list_open && !was_open && game_focused(game) && rect.is_some() {
            input_lock::set(game);
            log(&format!("live overlay: open; gate_installed={}; no automatic pause",input_lock::installed()));
            was_open=true;
            if !game_focused(game)&&!native_pause_origin{list_open=false;}
        }
        if !list_open && was_open {
            hub_motion=None;last_panel=None;
            hub_open=false;hub.leave();hub_remap=None;
            capture=None;pad_capture=None;capture_error=false;settings_open=false;theme_folder_error=false;
            // Keep the gate active until the closing buttons are released.
            log("live overlay: close; waiting for input release");
            release_deadline=if game_focused(game)&&rect.is_some(){Some(Instant::now()+Duration::from_secs(2))}else{None};
            was_open=false;
        }
        if list_open && game_focused(game) && rect.is_some() {
            input_lock::set(game);release_deadline=None;
        } else if !game_focused(game)||rect.is_none(){
            input_lock::set(std::ptr::null_mut());release_deadline=None;
        } else if let Some(deadline)=release_deadline {
            let held=pad.buttons().iter().any(|v|*v&cfg::DIGITAL!=0)
                || key((prefs.shortcut&255) as i32)||key((prefs.settings_key&255) as i32)||key((prefs.achievements_key&255) as i32)||key(0x1b)||key(0x08)||key(0x11)||key(0x10)||key(0x12)||key(0x0d)||key(0x01);
            if !held||Instant::now()>=deadline {
                if held {log("input lock: release timeout; fail open");}
                input_lock::set(std::ptr::null_mut());release_deadline=None;
                // Synchronize edge detectors to prevent an immediate reopen.
                prev_pad=pad.buttons();let current_mods=(if key(0x11){cfg::CTRL}else{0})|(if key(0x10){cfg::SHIFT}else{0})|(if key(0x12){cfg::ALT}else{0});prev_shortcut=cfg::shortcut_held(prefs.shortcut,current_mods,key(0x5b)||key(0x5c),key);
            } else {input_lock::set(game);}
        } else {input_lock::set(std::ptr::null_mut());}
        if !list_open&&hub_open{hub_open=false;hub.leave();}
        if !list_open{
            PAUSE_FOCUS_TARGET.store(0,Ordering::Release);
            nav_sound.set_active(false);
            if native_pause_origin{
                hub.swap_view(&mut pause_hub);
                log("PAUSE06 R35 VIEW SIDEBAR RESTORED: original presentation");
            }
            native_pause_origin=false;native_suspended=false;native_resume_wait=false;
        }
        // Publish immediately after close/render failure as well as above.
        input_lock::native_context(game,!game.is_null()&&!list_open&&release_deadline.is_none(),list_open&&native_pause_origin);
        input_lock::poll_sdl();
        // Out-of-process renderer: asynchronous events only, no COM/WebView2 in LARP.
        let mut web_event=None;
        if let Some(c)=web_clip.as_mut(){
            if !focused||rect.is_none(){web_event=Some(isolated_toast::Event::Cancelled);}
            else if let Some(r)=rect{
                let cw=(r.right-r.left) as f32;let ch=(r.bottom-r.top) as f32;
                let panel_w=if list_open&&!hub_open{(draw::PANEL_W*draw::drawer_geometry(cw,ch).0*prefs.scale_pct() as f32/100.0).round() as i32}else{0};
                let area=toast_area(r,panel_w,prefs.right_side,c.width);
                web_event=c.tick(area,prefs.corner_for(c.style),r);
            }
        }
        match web_event {
            Some(isolated_toast::Event::Started)=>{
                log("FIX13 original HTML: started");
                if prefs.sound&&prefs.volume>0&&!console_audio.is_empty(){unsafe{PlaySoundW(console_audio.as_ptr(),std::ptr::null_mut(),0x4|0x1|0x2);}}
            }
            Some(isolated_toast::Event::Failed)=>{
                log("FIX13 original HTML failed; notification skipped, progress preserved; no visual fallback");
                web_clip=None;web_service=None;
                web_failures+=1;web_disabled=web_failures>=3;
                web_retry=Instant::now()+Duration::from_secs(5);
                log(&format!("TEST04B ToastHost playback failed; failures={web_failures}/3 disabled={web_disabled}"));
                unsafe{PlaySoundW(std::ptr::null(),std::ptr::null_mut(),0);}
            }
            Some(isolated_toast::Event::Done)|Some(isolated_toast::Event::Cancelled)=>{
                log("FIX13 original HTML: finished/cancelled");web_clip=None;
                unsafe{PlaySoundW(std::ptr::null(),std::ptr::null_mut(),0);}
            }
            None=>{}
        }
        // Select exactly one visual path. The console path never calls the native renderer.
        if toast.is_none() && pending_console.is_none() && web_clip.is_none() {
            if let (true, Some((id,preview)), Some(r)) = (focused, queue.front().copied(), rect) {
                queue.pop_front();
                let variant=runtime_common::toast_variant_for(id,preview,&prefs);
                if let Some(v)=variant {
                    pending_console=Some((id,preview,v.to_owned(),Instant::now()+Duration::from_secs(40)));
                    log(&format!("FIX13 console queued: {v} id={} preview={preview}",id+1));
                } else {
                let s = draw::fit_scale((r.right-r.left) as f32,(r.bottom-r.top) as f32,draw::TOAST_W,draw::TOAST_H);
                if let Some(c) = draw::toast_with_preview(id, icons.get(id).and_then(|i| i.as_ref()), s,preview,themes.theme()) {
                    log(&format!("toast queued: id={}",id+1));
                    toast = Some((c, Instant::now(), s, prefs.notification_seconds()));
                    toast_last_frame = None;
                    if prefs.sound && prefs.volume>0 { unsafe { PlaySoundW(sound_w[prefs.volume].as_ptr(), std::ptr::null_mut(), 0x4 | 0x1 | 0x2) }; }
                } else { log("toast render unavailable; progress preserved"); }
                }
            }
        }
        // Wait for READY, bounded by a deadline; never replace a console toast with native art.
        if let Some((id,preview,variant,deadline))=pending_console.take() {
            if web_disabled || Instant::now()>=deadline {
                log(&format!("FIX13 console skipped: {variant} id={} renderer unavailable or warm-up timed out; progress preserved",id+1));
            } else if let (true,Some(r),Some(service))=(focused,rect,web_service.as_ref()) {
                if service.ready() {
                    let cw=(r.right-r.left) as f32;let ch=(r.bottom-r.top) as f32;
                    let panel_w=if list_open&&!hub_open{(draw::PANEL_W*draw::drawer_geometry(cw,ch).0*prefs.scale_pct() as f32/100.0).round() as i32}else{0};
                    let area=toast_area(r,panel_w,prefs.right_side,0);
                    let style=if variant.starts_with("xbox-"){2}else if variant.starts_with("ps4-"){3}else{4};
                    if let Some(w)=isolated_toast::Clip::launch(service,&variant,id,preview,prefs.notification_seconds(),area,prefs.corner_for(style),r){
                        unsafe{PlaySoundW(std::ptr::null(),std::ptr::null_mut(),0);}
                        console_audio=if prefs.sound&&prefs.volume>0{console_audio::audio(&variant,prefs.volume).unwrap_or_else(||{log(&format!("FIX13 reference audio unavailable for {variant}; synthesized AUDIO only"));draw::console_clip::audio_for_variant(&variant,prefs.volume).unwrap_or_default()})}else{Vec::new()};
                        log(&format!("FIX13 isolated HTML queued: {variant} id={} preview={preview}",id+1));
                        web_clip=Some(w);
                    }else{log(&format!("FIX13 console skipped: {variant}; launch unavailable; no visual fallback"));}
                }else{pending_console=Some((id,preview,variant,deadline));}
            }else{pending_console=Some((id,preview,variant,deadline));}
        }
        if let Some((c, t0, s, hold)) = &toast {
            let (t, hold) = (t0.elapsed().as_secs_f32(), *hold);
            let linear = if t < TOAST_IN { t / TOAST_IN } else if t < TOAST_IN + hold { 1.0 } else { 1.0 - (t - TOAST_IN - hold) / TOAST_OUT };
            let v = linear.clamp(0.0,1.0);
            let a = v*v*(3.0-2.0*v); // subtle opacity fade only
            match rect {
                Some(r) if focused && c.w <= r.right-r.left && c.h <= r.bottom-r.top && t < TOAST_IN + hold + TOAST_OUT => {
                    let margin = (24.0*s).round() as i32;
                    let (cw, ch) = ((r.right-r.left) as f32, (r.bottom-r.top) as f32);
                    let panel_w = if list_open && !hub_open { (draw::PANEL_W*draw::drawer_geometry(cw,ch).0*prefs.scale_pct() as f32/100.0).round() as i32 } else { 0 };
                    let area = toast_area(r, panel_w, prefs.right_side, c.w);
                    if area.right-area.left<c.w {unsafe{ShowWindow(toast_win,0);}toast_last_frame=None;std::thread::sleep(Duration::from_millis(16));continue;}
                    let (x, y) = toast_origin(area, c.w, c.h, margin, prefs.corner_for(1));
                    let frame = (x,y,((a*255.0) as u8).max(1));
                    // During the hold, don't upload the same unchanged bitmap at 60 FPS.
                    if toast_last_frame != Some(frame) {
                        if !layer(toast_win,c,frame.0,frame.1,frame.2) {
                            log("toast present failed"); unsafe { ShowWindow(toast_win,0) }; toast=None;
                        } else { toast_last_frame=Some(frame); }
                    }
                }
                _ => { unsafe { ShowWindow(toast_win,0) }; toast=None; toast_last_frame=None; }
            }
        }

        std::thread::sleep(Duration::from_millis(if let Some(ms)=trophy.hover_sleep() { ms } else if trophy.active() || toast.is_some() || pending_console.is_some() || web_clip.is_some() || list_open || capture.is_some() || pad_capture.is_some() || release_deadline.is_some() { 16 } else { 40 }));
    }
}

/// Feeds an update as if the game had sent it (for testing outside the game).
pub fn inject(id: u32, pct: u32) {
    if let Some(tx) = TX.get() {
        let _ = tx.lock().map(|t| t.send((id, pct)));
    }
}

pub fn start() {
    let dir = state::dir();
    let _ = std::fs::create_dir_all(&dir);
    *LOG.lock().unwrap() = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("achievements.log")).ok();
    log(&format!("STORAGE02 selected={}; host={:?}; no automatic merge",dir.display(),std::env::current_exe().ok().and_then(|p|p.file_name().map(|n|n.to_owned()))));
    let (tx, rx) = channel();
    let _ = TX.set(Mutex::new(tx));
    std::thread::spawn(|| unsafe { install_hooks() });
    std::thread::spawn(|| unsafe { pause_lifecycle::run() });
    std::thread::spawn(move || ui(rx));
}

#[no_mangle]
extern "system" fn DllMain(_h: *mut c_void, reason: u32, _r: *mut c_void) -> i32 {
    if reason == 1 {
        start();
    }
    1
}
