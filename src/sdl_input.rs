//! Controllers that the host's own SDL3 has open. This is how a Steam Controller reaches the
//! game: XInput does not list it and it is not a Sony HID device.
//! Reads only. It never loads SDL, and never opens, updates or closes a controller.
use crate::win::{wide, GetModuleHandleW, GetProcAddress, HANDLE};
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
#[link(name="kernel32")]
extern "system" {
    fn GetModuleHandleExW(flags:u32,name:*const u16,module:*mut HANDLE)->i32;
    fn FreeLibrary(module:HANDLE)->i32;
}

const INIT_GAMEPAD: u32 = 0x2000;
const SONY: u16 = 0x054c;
const VALVE: u16 = 0x28de;
const GUIDE: c_int = 5;
static STEAM_GUIDE: AtomicBool = AtomicBool::new(false);
static STEAM_GUIDE_AVAILABLE: AtomicBool = AtomicBool::new(false);

/// Only Guide has this extra path; navigation and all other buttons keep PR18's deduplication.
fn steam_guide_candidate(vendor: u16, is_virtual: bool) -> bool {
    vendor == VALVE && !is_virtual
}

pub fn steam_guide_available() -> bool {
    STEAM_GUIDE_AVAILABLE.load(Ordering::Relaxed)
}

pub fn steam_guide() -> bool {
    STEAM_GUIDE.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct GuideScan {
    initialized: bool,
    listed: u8,
    opened: u8,
    eligible: u8,
    first_vendor: u16,
    first_product: u16,
    steam_open: u8,
    steam_filtered: u8,
    steam_product: u16,
    steam_mapping: Option<bool>,
    steam_down: bool,
}

// Report backend/device changes, not every polling tick or ordinary button.
fn report_scan(scan: Option<GuideScan>) {
    static STATUS: Mutex<Option<Option<GuideScan>>> = Mutex::new(None);
    static START: OnceLock<Instant> = OnceLock::new();
    // Give the host time to load SDL before reporting it as unavailable.
    if scan.is_none() && START.get_or_init(Instant::now).elapsed() < Duration::from_secs(3) {
        return;
    }
    let Ok(mut status) = STATUS.lock() else { return; };
    let stable = scan.map(|mut s| { s.steam_down = false; s });
    if *status != Some(stable) {
        *status = Some(stable);
        drop(status);
        if let Some(s) = stable {
            crate::runtime::log(&format!(
                "TEST08 SDL3 init={} listed={} opened={} eligible={} first={:04x}:{:04x} steam_open={} steam_filtered={} steam_product={:04x} guide_mapped={:?}",
                s.initialized, s.listed, s.opened, s.eligible, s.first_vendor, s.first_product,
                s.steam_open, s.steam_filtered, s.steam_product, s.steam_mapping
            ));
        } else {
            crate::runtime::log("TEST08 SDL3 host API unavailable; original XInput and Sony readers retained");
        }
    }
}

fn set_steam_guide(down: bool) {
    let previous = STEAM_GUIDE.swap(down, Ordering::Relaxed);
    if down != previous {
        crate::runtime::log(if down { "TEST08 SDL3 Steam Guide DOWN" } else { "TEST08 SDL3 Steam Guide UP" });
    }
}
/// XInput button bits in SDL_GamepadButton order: south, east, west, north, back, guide, start,
/// left stick, right stick, left shoulder, right shoulder, D-pad up, down, left, right.
const BUTTONS: [u16; 15] = [
    0x1000, 0x2000, 0x4000, 0x8000, 0x0020, 0x0400, 0x0010, 0x0040, 0x0080, 0x0100, 0x0200, 0x0001, 0x0002, 0x0004, 0x0008,
];
const LEFT_X: c_int = 0;
const LEFT_Y: c_int = 1;
const TRIGGERS: [c_int; 2] = [4, 5];
/// The same share of the range as the XInput threshold of 40 in 255.
const TRIGGER_DOWN: i16 = 5140;

type Gamepad = *mut c_void;
struct Api {
    was_init: unsafe extern "C" fn(u32) -> u32,
    lock: unsafe extern "C" fn(),
    unlock: unsafe extern "C" fn(),
    list: unsafe extern "C" fn(*mut c_int) -> *mut u32,
    free: unsafe extern "C" fn(*mut c_void),
    from_id: unsafe extern "C" fn(u32) -> Gamepad,
    is_virtual: unsafe extern "C" fn(u32) -> bool,
    path: unsafe extern "C" fn(Gamepad) -> *const c_char,
    vendor: unsafe extern "C" fn(Gamepad) -> u16,
    product: unsafe extern "C" fn(Gamepad) -> u16,
    button: unsafe extern "C" fn(Gamepad, c_int) -> bool,
    has_button: Option<unsafe extern "C" fn(Gamepad, c_int) -> bool>,
    axis: unsafe extern "C" fn(Gamepad, c_int) -> i16,
}

/// What SDL says about one open controller.
struct Info<'a> { path: &'a str, vendor: u16, is_virtual: bool }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    /// XInput layout, with Guide as 0x0400.
    pub buttons: u16,
    /// Left stick in -1..1, up and right positive.
    pub stick: (f32, f32),
    pub triggers: [bool; 2],
}

/// The controllers in SDL that the other readers do not have, merged into one state.
/// `xinput` is which XInput slots are connected, `sony` whether the Sony HID reader has a pad.
pub fn read(xinput: [bool; 4], sony: bool) -> Option<State> {
    static USED: AtomicU32 = AtomicU32::new(0);
    let Some(api) = api() else {
        STEAM_GUIDE_AVAILABLE.store(false, Ordering::Relaxed);
        set_steam_guide(false);
        report_scan(None);
        return None;
    };
    let (found, scan) = unsafe { api.scan(|pad| wanted(pad, xinput, sony)) };
    STEAM_GUIDE_AVAILABLE.store(scan.steam_open != 0 && scan.steam_mapping.unwrap_or(true), Ordering::Relaxed);
    set_steam_guide(scan.steam_down);
    report_scan(Some(scan));
    let id = found.as_ref().map_or(0, |(id, ..)| *id);
    if USED.swap(id, Ordering::Relaxed) != id {
        crate::runtime::log(&match &found {
            Some((_, vendor, product, _)) => format!("controller: reading {vendor:04x}:{product:04x} through the host's SDL3"),
            None => "controller: no SDL3-only controller".into(),
        });
    }
    found.map(|(.., state)| state)
}

/// A pad that another reader already has would press everything twice. Virtual pads are the ones
/// other mods attach to send input to the game, not something the player is holding.
fn wanted(pad: &Info, xinput: [bool; 4], sony: bool) -> bool {
    if pad.is_virtual || (sony && pad.vendor == SONY) { return false; }
    if let Some(slot) = pad.path.strip_prefix("XInput#") {
        return !slot.parse::<usize>().ok().and_then(|i| xinput.get(i).copied()).unwrap_or(true);
    }
    // Windows puts IG_ in the path of every device that XInput can read.
    !(pad.path.to_ascii_uppercase().contains("IG_") && xinput.contains(&true))
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    if let Some(api) = API.get() { return api.as_ref(); }
    // The host loads SDL after the mods, so a missing module is not final.
    let module = unsafe { GetModuleHandleW(wide("SDL3.dll").as_ptr()) };
    if module.is_null() { return None; }
    API.get_or_init(|| {
        // Retain the loaded module while the cached function pointers are used.
        // GetModuleHandleExW never loads an absent SDL library.
        let mut held=std::ptr::null_mut();
        if unsafe{GetModuleHandleExW(0,wide("SDL3.dll").as_ptr(),&mut held)}==0{return None;}
        let api=unsafe{Api::load(held)};
        if api.is_none(){
            unsafe{let _=FreeLibrary(held);}
            crate::runtime::log("controller: the host's SDL3 lacks a needed function; XInput and Sony HID only");
        }
        // On success the process retains the reference for the lifetime of API.
        api
    }).as_ref()
}

impl Api {
    unsafe fn load(module: HANDLE) -> Option<Api> {
        macro_rules! get {
            ($name:literal) => {{
                let f = GetProcAddress(module, concat!($name, "\0").as_ptr());
                if f.is_null() { return None; }
                std::mem::transmute(f)
            }};
        }
        let has_button = GetProcAddress(module, b"SDL_GamepadHasButton\0".as_ptr());
        let has_button = if has_button.is_null() { None } else {
            Some(std::mem::transmute::<*mut c_void, unsafe extern "C" fn(Gamepad, c_int) -> bool>(has_button))
        };
        Some(Api {
            has_button,
            was_init: get!("SDL_WasInit"),
            lock: get!("SDL_LockJoysticks"),
            unlock: get!("SDL_UnlockJoysticks"),
            list: get!("SDL_GetGamepads"),
            free: get!("SDL_free"),
            from_id: get!("SDL_GetGamepadFromID"),
            is_virtual: get!("SDL_IsJoystickVirtual"),
            path: get!("SDL_GetGamepadPath"),
            vendor: get!("SDL_GetGamepadVendor"),
            product: get!("SDL_GetGamepadProduct"),
            button: get!("SDL_GetGamepadButton"),
            axis: get!("SDL_GetGamepadAxis"),
        })
    }

    /// The first wanted controller's id, vendor and product, and the state of all of them together.
    #[cfg(test)]
    unsafe fn read(&self, wanted: impl Fn(&Info) -> bool) -> Option<(u32, u16, u16, State)> {
        self.scan(wanted).0
    }

    unsafe fn scan(&self, wanted: impl Fn(&Info) -> bool) -> (Option<(u32, u16, u16, State)>, GuideScan) {
        let mut scan = GuideScan::default();
        if (self.was_init)(INIT_GAMEPAD) == 0 { return (None, scan); }
        scan.initialized = true;
        // The host closes a controller on its own thread. The lock keeps the handles valid here.
        (self.lock)();
        let mut found: Option<(u32, u16, u16, State)> = None;
        let mut count = 0;
        let ids = (self.list)(&mut count);
        if !ids.is_null() {
            scan.listed = count.clamp(0,64) as u8;
            for &id in std::slice::from_raw_parts(ids, scan.listed as usize) {
                let pad = (self.from_id)(id);
                if pad.is_null() { continue; } // Not opened by the host.
                let path = (self.path)(pad);
                let path = if path.is_null() { "".into() } else { CStr::from_ptr(path).to_string_lossy() };
                let vendor = (self.vendor)(pad);
                let product = (self.product)(pad);
                let is_virtual = (self.is_virtual)(id);
                let eligible = wanted(&Info { path: &path, vendor, is_virtual });
                scan.opened += 1;
                if scan.opened == 1 {
                    scan.first_vendor = vendor;
                    scan.first_product = product;
                }
                if steam_guide_candidate(vendor, is_virtual) {
                    scan.steam_open += 1;
                    scan.steam_product = product;
                    if !eligible { scan.steam_filtered += 1; }
                    if let Some(has) = self.has_button {
                        scan.steam_mapping = Some(scan.steam_mapping.unwrap_or(false) || has(pad, GUIDE));
                    }
                    // Don't guess a raw HID bit or open a second controller. SDL's mapped
                    // Guide is the only input from a Valve pad excluded by deduplication.
                    scan.steam_down |= (self.button)(pad, GUIDE);
                }
                if !eligible { continue; }
                scan.eligible += 1;
                let state = &mut found.get_or_insert_with(|| (id, vendor, product, State::default())).3;
                self.add(pad, state);
            }
            (self.free)(ids.cast());
        }
        (self.unlock)();
        (found, scan)
    }

    unsafe fn add(&self, pad: Gamepad, state: &mut State) {
        for (i, bit) in BUTTONS.iter().enumerate() {
            if (self.button)(pad, i as c_int) { state.buttons |= bit; }
        }
        // SDL has down as positive.
        let axis = |i| ((self.axis)(pad, i) as f32 / 32767.0).max(-1.0);
        let (x, y) = (axis(LEFT_X), -axis(LEFT_Y));
        if x.abs().max(y.abs()) > state.stick.0.abs().max(state.stick.1.abs()) { state.stick = (x, y); }
        for (held, i) in state.triggers.iter_mut().zip(TRIGGERS) { *held |= (self.axis)(pad, i) >= TRIGGER_DOWN; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NONE: [bool; 4] = [false; 4];
    const FIRST: [bool; 4] = [true, false, false, false];
    fn pad(path: &str, vendor: u16) -> Info<'_> { Info { path, vendor, is_virtual: false } }

    #[test]
    fn a_steam_controller_is_read_even_next_to_an_xinput_pad() {
        let steam = pad(r"\\?\HID#VID_28DE&PID_1304&MI_02&Col03#8&2600470b&0&0002#{4d1e55b2}", 0x28de);
        assert!(wanted(&steam, NONE, false));
        assert!(wanted(&steam, FIRST, true));
    }
    #[test]
    fn steam_guide_only_does_not_relax_normal_deduplication() {
        let steam = pad(r"\?\hid#vid_28de&pid_11ff&ig_00#8", VALVE);
        assert!(!wanted(&steam, FIRST, false));
        assert!(steam_guide_candidate(steam.vendor, steam.is_virtual));
        assert!(!steam_guide_candidate(VALVE, true));
        assert!(!steam_guide_candidate(SONY, false));
        assert!(!steam_guide_candidate(0x045e, false));
    }
    #[test]
    fn a_pad_that_xinput_has_is_not_read_twice() {
        assert!(!wanted(&pad("XInput#0", 0x045e), FIRST, false));
        assert!(!wanted(&pad(r"\\?\hid#vid_28de&pid_11ff&ig_00#8", 0x28de), FIRST, false));
    }
    #[test]
    fn a_pad_that_xinput_lost_is_read() {
        assert!(wanted(&pad("XInput#0", 0x045e), NONE, false));
        assert!(wanted(&pad("XInput#1", 0x045e), FIRST, false));
        assert!(wanted(&pad(r"\\?\HID#VID_28DE&PID_11FF&IG_00", 0x28de), NONE, false));
    }
    #[test]
    fn sony_pads_are_left_to_the_hid_reader_only_when_it_has_one() {
        assert!(!wanted(&pad("ps5", SONY), NONE, true));
        assert!(wanted(&pad("ps5", SONY), NONE, false));
    }
    #[test]
    fn pads_attached_by_mods_are_ignored() {
        assert!(!wanted(&Info { path: "virtual", vendor: 0, is_virtual: true }, NONE, false));
    }

    // Runs against a real SDL3.dll, with a virtual controller in place of a held one:
    //   $env:MERITLINE_SDL3='...\SDL3.dll'; cargo test --lib real_sdl -- --ignored
    #[repr(C)]
    struct VirtualDesc {
        version: u32, kind: u16, pad: u16, vendor: u16, product: u16, axes: u16, buttons: u16, balls: u16, hats: u16,
        touchpads: u16, sensors: u16, pad2: [u16; 2], button_mask: u32, axis_mask: u32, name: *const c_char, rest: [usize; 11],
    }
    #[test]
    #[ignore = "needs MERITLINE_SDL3"]
    fn real_sdl_buttons_stick_and_triggers() {
        let dll = std::env::var("MERITLINE_SDL3").expect("path of an SDL3.dll");
        unsafe {
            let module = crate::win::LoadLibraryW(wide(&dll).as_ptr());
            assert!(!module.is_null());
            macro_rules! sdl { ($name:literal, $t:ty) => { std::mem::transmute::<*mut c_void, $t>(GetProcAddress(module, concat!($name, "\0").as_ptr())) }; }
            let api = Api::load(module).expect("all functions");
            let only_virtual = |p: &Info| p.is_virtual;
            assert_eq!(api.read(only_virtual), None, "before SDL_Init");
            assert!(sdl!("SDL_Init", unsafe extern "C" fn(u32) -> bool)(INIT_GAMEPAD));
            let desc = VirtualDesc {
                version: std::mem::size_of::<VirtualDesc>() as u32, kind: 1, pad: 0, vendor: 0x28de, product: 0x1304, axes: 6, buttons: 15,
                balls: 0, hats: 0, touchpads: 0, sensors: 0, pad2: [0; 2], button_mask: 0, axis_mask: 0, name: c"Test".as_ptr(), rest: [0; 11],
            };
            assert_eq!(desc.version, 136);
            let id = sdl!("SDL_AttachVirtualJoystick", unsafe extern "C" fn(*const VirtualDesc) -> u32)(&desc);
            assert_ne!(id, 0);
            assert_eq!(api.read(only_virtual), None, "a controller the host has not opened");
            assert!(!sdl!("SDL_OpenGamepad", unsafe extern "C" fn(u32) -> Gamepad)(id).is_null());
            let joystick = sdl!("SDL_OpenJoystick", unsafe extern "C" fn(u32) -> *mut c_void)(id);
            let set_button = sdl!("SDL_SetJoystickVirtualButton", unsafe extern "C" fn(*mut c_void, c_int, bool) -> bool);
            let set_axis = sdl!("SDL_SetJoystickVirtualAxis", unsafe extern "C" fn(*mut c_void, c_int, i16) -> bool);
            let update = sdl!("SDL_UpdateGamepads", unsafe extern "C" fn());
            for (i, v) in [(4, i16::MIN), (5, i16::MIN)] { assert!(set_axis(joystick, i, v)); }
            update();
            assert_eq!(api.read(only_virtual), Some((id, 0x28de, 0x1304, State::default())), "at rest");
            for (i, bit) in BUTTONS.iter().enumerate() {
                assert!(set_button(joystick, i as c_int, true));
                update();
                assert_eq!(api.read(only_virtual).unwrap().3.buttons, *bit, "button {i}");
                assert!(set_button(joystick, i as c_int, false));
            }
            assert!(set_axis(joystick, LEFT_X, 32767) && set_axis(joystick, LEFT_Y, -32768) && set_axis(joystick, 5, 32767));
            update();
            assert_eq!(api.read(only_virtual).unwrap().3, State { buttons: 0, stick: (1.0, 1.0), triggers: [false, true] });
            assert_eq!(api.read(|p| wanted(p, FIRST, false)).map(|f| f.0), None, "a mod's virtual pad");
            sdl!("SDL_Quit", unsafe extern "C" fn())();
        }
    }
}
