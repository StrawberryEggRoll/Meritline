//! Linux-only Guide fallback. Reads the host's existing SDL3 gamepads without
//! initializing SDL, opening devices, grabbing input, or pumping events.
use std::ffi::{c_char, c_int, c_void};
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicU8, Ordering};

static SONY_DEVICE: AtomicU8 = AtomicU8::new(2);

fn sony_model(vendor: u16, product: u16) -> Option<u8> {
    if vendor != 0x054c { return None; }
    match product {
        0x05c4 | 0x09cc => Some(3),
        0x0ce6 | 0x0df2 => Some(2),
        _ => None,
    }
}

pub(super) fn sony_device() -> u8 {
    SONY_DEVICE.load(Ordering::Relaxed)
}
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct GuideLatch {
    held: bool,
    released: Option<Instant>,
}
impl GuideLatch {
    /// Merge both sources before detecting an edge. Keep a short release
    /// grace period because the host and SDL snapshots can arrive on different ticks.
    pub(super) fn sample(&mut self, down: bool, focused: bool, now: Instant) -> bool {
        if down {
            self.released = None;
            let edge = !self.held;
            self.held = true;
            return focused && edge;
        }
        if self.held {
            let release = *self.released.get_or_insert(now);
            if now.saturating_duration_since(release) >= Duration::from_millis(60) {
                self.held = false;
                self.released = None;
            }
        }
        false
    }
}

type Ptr = *mut c_void;
#[link(name = "dl")]
extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> Ptr;
    fn dlsym(handle: Ptr, name: *const c_char) -> Ptr;
    fn dlclose(handle: Ptr) -> c_int;
}
struct Sdl {
    // Pin the already loaded SDL library for the process lifetime.
    _handle: usize,
    was_init: unsafe extern "C" fn(u32) -> u32,
    lock: unsafe extern "C" fn(),
    unlock: unsafe extern "C" fn(),
    list: unsafe extern "C" fn(*mut c_int) -> *mut u32,
    free: unsafe extern "C" fn(Ptr),
    from_id: unsafe extern "C" fn(u32) -> Ptr,
    virtual_pad: unsafe extern "C" fn(u32) -> bool,
    button: unsafe extern "C" fn(Ptr, c_int) -> bool,
    vendor: Option<unsafe extern "C" fn(Ptr) -> u16>,
    product: Option<unsafe extern "C" fn(Ptr) -> u16>,
}
impl Sdl {
    unsafe fn load() -> Option<Self> {
        // Linux RTLD_NOW | RTLD_NOLOAD: do not load a second SDL instance.
        let mut handle = dlopen(c"libSDL3.so.0".as_ptr(), 2 | 4);
        if handle.is_null() {
            handle = dlopen(c"libSDL3.so".as_ptr(), 2 | 4);
        }
        if handle.is_null() { return None; }
        macro_rules! sym {
            ($name:literal, $ty:ty) => {{
                let p = dlsym(handle, concat!($name, "\0").as_ptr().cast());
                if p.is_null() { dlclose(handle); return None; }
                std::mem::transmute::<Ptr, $ty>(p)
            }};
        }
        let vendor = dlsym(handle, c"SDL_GetGamepadVendor".as_ptr());
        let product = dlsym(handle, c"SDL_GetGamepadProduct".as_ptr());

        Some(Self {
            vendor: if vendor.is_null() { None } else {
                Some(std::mem::transmute::<Ptr, unsafe extern "C" fn(Ptr) -> u16>(vendor))
            },
            product: if product.is_null() { None } else {
                Some(std::mem::transmute::<Ptr, unsafe extern "C" fn(Ptr) -> u16>(product))
            },
            _handle: handle as usize,
            was_init: sym!("SDL_WasInit", unsafe extern "C" fn(u32) -> u32),
            lock: sym!("SDL_LockJoysticks", unsafe extern "C" fn()),
            unlock: sym!("SDL_UnlockJoysticks", unsafe extern "C" fn()),
            list: sym!("SDL_GetGamepads", unsafe extern "C" fn(*mut c_int) -> *mut u32),
            free: sym!("SDL_free", unsafe extern "C" fn(Ptr)),
            from_id: sym!("SDL_GetGamepadFromID", unsafe extern "C" fn(u32) -> Ptr),
            virtual_pad: sym!("SDL_IsJoystickVirtual", unsafe extern "C" fn(u32) -> bool),
            button: sym!("SDL_GetGamepadButton", unsafe extern "C" fn(Ptr, c_int) -> bool),
        })
    }
    unsafe fn guide(&self) -> Option<bool> {
        if (self.was_init)(0x2000) == 0 { return None; } // SDL_INIT_GAMEPAD
        (self.lock)();
        let mut n = 0;
        let ids = (self.list)(&mut n);
        let mut result = None;
        let mut sony_mask = 0u8;
        if !ids.is_null() {
            for &id in std::slice::from_raw_parts(ids, n.clamp(0, 64) as usize) {
                if (self.virtual_pad)(id) { continue; } // Not SDL mod-created pads.
                let pad = (self.from_id)(id);
                if pad.is_null() { continue; } // Never open a device ourselves.
                if let (Some(vendor), Some(product)) = (self.vendor, self.product) {
                    if let Some(model) = sony_model(vendor(pad), product(pad)) {
                        sony_mask |= 1 << model;
                    }
                }
                let down = (self.button)(pad, 5); // SDL_GAMEPAD_BUTTON_GUIDE
                result = Some(result.unwrap_or(false) || down);
            }
            (self.free)(ids.cast());
        }
        let device = if sony_mask == (1 << 3) { 3 } else { 2 };
        SONY_DEVICE.store(device, Ordering::Relaxed);
        (self.unlock)();
        result
    }
}

/// Called outside AppState's mutex, avoiding lock inversion with host callbacks.
pub(super) fn sdl_guide() -> Option<bool> {
    static API: OnceLock<Sdl> = OnceLock::new();
    static RETRY: Mutex<Option<Instant>> = Mutex::new(None);
    if let Some(api) = API.get() { return unsafe { api.guide() }; }
    let mut last = RETRY.lock().ok()?;
    if last.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) { return None; }
    *last = Some(Instant::now());
    if let Some(api) = unsafe { Sdl::load() } {
        let _ = API.set(api);
        super::log("LIN183 SDL3 Guide reader: existing host library");
    }
    drop(last);
    API.get().and_then(|api| unsafe { api.guide() })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guide_first_press_and_duplicate_sources() {
        let t = Instant::now();
        let ms = Duration::from_millis;
        let mut g = GuideLatch::default();
        assert!(g.sample(true, true, t));
        assert!(!g.sample(true, true, t + ms(20)));
        assert!(!g.sample(false, true, t + ms(40)));
        assert!(!g.sample(true, true, t + ms(70))); // delayed second source
        assert!(!g.sample(false, true, t + ms(100)));
        assert!(!g.sample(false, true, t + ms(165)));
        assert!(g.sample(true, true, t + ms(200)));
    }
    #[test]
    fn background_press_does_not_toggle_on_refocus() {
        let t = Instant::now();
        let mut g = GuideLatch::default();
        assert!(!g.sample(true, false, t));
        assert!(!g.sample(true, true, t + Duration::from_millis(100)));
    }
}

#[cfg(test)]
mod test06_tests {
    use super::*;

    #[test]
    fn sony_controller_models() {
        assert_eq!(sony_model(0x054c, 0x05c4), Some(3));
        assert_eq!(sony_model(0x054c, 0x09cc), Some(3));
        assert_eq!(sony_model(0x054c, 0x0ce6), Some(2));
        assert_eq!(sony_model(0x054c, 0x0df2), Some(2));
        assert_eq!(sony_model(0x045e, 0x028e), None);
        assert_eq!(sony_model(0x054c, 0xffff), None);
    }
}