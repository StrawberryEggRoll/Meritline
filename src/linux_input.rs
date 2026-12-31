//! Linux-only Guide fallback. Reads the host's existing SDL3 gamepads without
//! initializing SDL, opening devices, grabbing input, or pumping events.
use std::ffi::{c_char, c_int, c_void};
use std::sync::{Mutex, OnceLock};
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
        Some(Self {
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
        if !ids.is_null() {
            for &id in std::slice::from_raw_parts(ids, n.clamp(0, 64) as usize) {
                if (self.virtual_pad)(id) { continue; } // Not SDL mod-created pads.
                let pad = (self.from_id)(id);
                if pad.is_null() { continue; } // Never open a device ourselves.
                let down = (self.button)(pad, 5); // SDL_GAMEPAD_BUTTON_GUIDE
                result = Some(result.unwrap_or(false) || down);
            }
            (self.free)(ids.cast());
        }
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
