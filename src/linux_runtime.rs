//! Native Linux x86_64 `pengvin_mod_entry` (ABI v1.6) runtime for Meritline.
//! Replaces Windows Win32/GDI/WebView2/XInput/WIC glue with PengVIn's
//! `HostApi`, `MemoryApi`, `HooksApi`, `InputApi`/`InputMoreApi`, `AudioApi`,
//! `KeyboardApi`, `WindowApi`, `ActionsApi`, `ConfigApi`, `SessionApi`, and `Overlay`.

use crate::console_audio;
use crate::data::LIST;
use crate::draw::{
    self, button_label, drawer_geometry, fit_scale, nav_items, nav_target, nav_widths, pages,
    trophy_grade, NavTarget, ThemeRow, PANEL_W, PER_PAGE, TOAST_H, TOAST_W,
};
use crate::draw::dashboard::{
    date_utc, details, done, footer_buttons, grade, grade_name, key_label, key_readable,
    keyboard_focus_edge, keyboard_frame, keyboard_key_fill, keyboard_palette, nav_hit,
    nav_offset, nav_scale_for, observed, sidebar_hit, title, toolbar_rect, Action, Filter, Focus,
    Geometry, Hub, KeyboardStyle, Outcome, Sort, LEFT as HUB_LEFT,
};
use crate::icons;
use crate::locale;
use crate::pengvin_abi::{
    gameinput_to_xinput, ActionDesc, CodePatch, DetourDesc, HostApi, KeyChord, ModCallbacks,
    Overlay, Pad, PadChord, PadVendor, Utf8, ABI_VERSION, BLOCK_ALL_PAD, BLOCK_KEYBOARD,
    BLOCK_MOUSE, CODE_OK, HOOK_OK, PAD_EXTRA_GUIDE,
};
use crate::profile_language;
use crate::settings::{self, new_text, tr, PadCapture, PadResult, Preferences};
use crate::state::{self, Progress, COUNT};
use crate::theme::{Color, Fill, Theme};
use crate::theme_store::Themes;

use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::ffi::{c_char, c_void, CStr};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

// Import slot RVAs in the title PE image (libHttpClient.GDK.dll thunks).
const SLOT_SET_BODY_BYTES: usize = 0x6794070;
const SLOT_SET_BODY_STRING: usize = 0x6794078;
// Exports of libHttpClient.GDK.dll.
const RVA_SET_BODY_BYTES: usize = 0x2d10;
const RVA_SET_BODY_STRING: usize = 0x5c00;

const TOAST_IN: f32 = 0.25;
const TOAST_OUT: f32 = 0.25;
const ICON_KEY_BASE: u64 = 0x4D45_5249_0000_0000;

static HOST: OnceLock<HostApi> = OnceLock::new();
static TX: OnceLock<Mutex<Sender<(u32, u32)>>> = OnceLock::new();
static AUDIO_TX: OnceLock<Mutex<Sender<AudioCmd>>> = OnceLock::new();
static LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);
static APP: OnceLock<Mutex<AppState>> = OnceLock::new();
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);
static TOGGLE_REQUESTED: AtomicBool = AtomicBool::new(false);

static BODY_BYTES_CALLS: AtomicUsize = AtomicUsize::new(0);
static BODY_STRING_CALLS: AtomicUsize = AtomicUsize::new(0);
static PROGRESS_BODIES: AtomicUsize = AtomicUsize::new(0);
static VALID_EVENTS: AtomicUsize = AtomicUsize::new(0);
static UNPARSED_BODIES: AtomicUsize = AtomicUsize::new(0);

static ORIG_BYTES: AtomicUsize = AtomicUsize::new(0);
static ORIG_STRING: AtomicUsize = AtomicUsize::new(0);

enum AudioCmd {
    PlayVariant(String, usize),
    PlayChime(usize),
    Stop,
}

pub(crate) fn log(line: &str) {
    if let Some(h) = HOST.get() {
        h.log_info(&format!("[meritline] {line}"));
    }
    if let Ok(mut g) = LOG.lock() {
        if let Some(f) = g.as_mut() {
            let _ = writeln!(f, "[{}] {line}", now());
            let _ = f.flush();
        }
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn host_read_bytes(address: usize, out: &mut [u8]) -> bool {
    HOST.get()
        .is_some_and(|h| h.memory.read_bytes(address, out))
}

static TEXT_DETOUR_HANDLE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[derive(Clone)]
pub(crate) struct Image {
    pub name: String,
    pub base: usize,
    pub size: usize,
}

pub(crate) fn images() -> Vec<Image> {
    let Some(h) = HOST.get() else {
        return Vec::new();
    };
    vec![Image {
        name: "title".into(),
        base: h.title_base,
        size: h.title_image_size as usize,
    }]
}

pub(crate) fn executable(address: usize) -> bool {
    HOST.get()
        .is_some_and(|h| h.memory.is_readable_range(address, 1))
}

pub(crate) fn read_slot(address: usize) -> Option<usize> {
    let mut buf = [0u8; 8];
    platform_read(address, &mut buf).then(|| usize::from_le_bytes(buf))
}

pub(crate) fn patch_if(address: usize, expected: usize, replacement: usize) -> bool {
    let Some(h) = HOST.get() else {
        return false;
    };
    if !h.has_v16() {
        return false;
    }
    let exp = expected.to_le_bytes();
    let new = replacement.to_le_bytes();
    let patch = CodePatch {
        size: std::mem::size_of::<CodePatch>() as u32,
        len: 8,
        addr: address,
        expected: exp.as_ptr(),
        bytes: new.as_ptr(),
        out_previous: std::ptr::null_mut(),
    };
    unsafe { (h.code.patch_paused)(h.code.ctx, &patch, 1, 8) == CODE_OK }
}

pub(crate) fn platform_read(address: usize, out: &mut [u8]) -> bool {
    HOST.get()
        .is_some_and(|h| h.memory.read_bytes(address, out))
}

pub(crate) fn platform_write(address: usize, bytes: &[u8]) -> bool {
    HOST.get()
        .is_some_and(|h| h.memory.write_bytes(address, bytes))
}

pub(crate) fn platform_tid() -> u32 {
    HOST.get().map_or(0, |h| (h.memory.win32_tid)())
}

pub(crate) fn platform_claim_row(row: usize) -> bool {
    HOST.get()
        .filter(|h| h.has_pause_menu())
        .is_some_and(|h| h.pause_menu.claim_row(row))
}

pub(crate) fn platform_row_owner(row: usize) -> u32 {
    HOST.get()
        .filter(|h| h.has_pause_menu())
        .map_or(0, |h| h.pause_menu.row_owner(row))
}

pub(crate) fn platform_query_region_owner(addr: usize) -> Option<u32> {
    HOST.get()
        .filter(|h| h.has_regions())
        .and_then(|h| h.regions.query(addr))
        .map(|r| r.owner)
}

pub(crate) fn platform_install_text_hook(target: usize, detour: usize) -> usize {
    let Some(h) = HOST.get() else {
        return 0;
    };
    if !h.has_v16() {
        return 0;
    }
    let mut orig = 0usize;
    let mut handle = 0u64;
    let desc = DetourDesc {
        size: std::mem::size_of::<DetourDesc>() as u32,
        flags: 0,
        target,
        expected: std::ptr::null(),
        expected_len: 0,
        detour,
        out_original: &mut orig,
    };
    let rc = unsafe { (h.detours.install)(h.detours.ctx, &desc, &mut handle) };
    if rc != HOOK_OK || orig == 0 {
        log(&format!("PAUSE06 detours.install({target:#x}) failed rc={rc}"));
        return 0;
    }
    TEXT_DETOUR_HANDLE.store(handle, Ordering::Release);
    orig
}

pub(crate) fn platform_remove_text_hook() {
    let handle = TEXT_DETOUR_HANDLE.swap(0, Ordering::AcqRel);
    if handle != 0 {
        if let Some(h) = HOST.get() {
            if h.has_v16() {
                unsafe {
                    let _ = (h.detours.remove)(h.detours.ctx, handle);
                }
            }
        }
    }
}

#[path = "pause_lifecycle.rs"]
pub(crate) mod pause_lifecycle;

fn on_body(b: &[u8]) {
    if b.len() > 64 * 1024 || !b.windows(14).any(|w| w == b"progressUpdate") {
        return;
    }
    PROGRESS_BODIES.fetch_add(1, Ordering::Relaxed);
    let updates = std::str::from_utf8(b)
        .map(state::parse_update)
        .unwrap_or_default();
    if updates.is_empty() {
        UNPARSED_BODIES.fetch_add(1, Ordering::Relaxed);
    }
    if let Some(tx) = TX.get() {
        for u in updates {
            if tx.lock().is_ok_and(|t| t.send(u).is_ok()) {
                VALID_EVENTS.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

unsafe extern "win64" fn set_body_bytes(call: *mut c_void, body: *const u8, size: u32) -> i32 {
    BODY_BYTES_CALLS.fetch_add(1, Ordering::Relaxed);
    if !body.is_null() && size <= 64 * 1024 {
        let len = size as usize;
        if let Some(h) = HOST.get() {
            if h.memory.is_readable_range(body as usize, len) {
                let mut buf = vec![0u8; len];
                if h.memory.read_bytes(body as usize, &mut buf) {
                    on_body(&buf);
                }
            }
        }
    }
    let orig = ORIG_BYTES.load(Ordering::Acquire);
    let f: unsafe extern "win64" fn(*mut c_void, *const u8, u32) -> i32 =
        std::mem::transmute(orig);
    f(call, body, size)
}

unsafe extern "win64" fn set_body_string(call: *mut c_void, body: *const c_char) -> i32 {
    BODY_STRING_CALLS.fetch_add(1, Ordering::Relaxed);
    if !body.is_null() {
        if let Some(h) = HOST.get() {
            if h.memory.is_readable_range(body as usize, 1) {
                let cstr = CStr::from_ptr(body);
                on_body(cstr.to_bytes());
            }
        }
    }
    let orig = ORIG_STRING.load(Ordering::Acquire);
    let f: unsafe extern "win64" fn(*mut c_void, *const c_char) -> i32 =
        std::mem::transmute(orig);
    f(call, body)
}

fn read_usize(h: &HostApi, addr: usize) -> Option<usize> {
    let mut buf = [0u8; 8];
    h.memory
        .read_bytes(addr, &mut buf)
        .then(|| usize::from_le_bytes(buf))
}

fn install_hooks_worker(h: HostApi) {
    let base = h.title_base;
    let size = h.title_image_size as usize;
    log(&format!(
        "title image: base={base:#x} size={size} timestamp={:#x}",
        h.title_timestamp
    ));
    if size < SLOT_SET_BODY_STRING + 8 {
        log("image too small for libHttpClient IAT slots; hooks off");
        return;
    }
    let slot = base + SLOT_SET_BODY_BYTES;
    let other = base + SLOT_SET_BODY_STRING;
    let started = Instant::now();
    let mut last = None;

    let (bytes_fn, string_fn) = loop {
        if SHUTTING_DOWN.load(Ordering::Acquire) {
            return;
        }
        let (Some(a), Some(b)) = (read_usize(&h, slot), read_usize(&h, other)) else {
            log("unreadable libHttpClient import slots; hooks off");
            return;
        };
        if last != Some((a, b)) {
            log(&format!("IAT candidates: bytes={a:#x} string={b:#x}"));
            last = Some((a, b));
        }
        if let (Some(base_a), Some(base_b)) = (
            a.checked_sub(RVA_SET_BODY_BYTES),
            b.checked_sub(RVA_SET_BODY_STRING),
        ) {
            if base_a == base_b
                && base_a != base
                && h.memory.is_readable_range(a, 1)
                && h.memory.is_readable_range(b, 1)
            {
                let mut mz = [0u8; 2];
                if h.memory.read_bytes(base_a, &mut mz) && mz == [0x4d, 0x5a] {
                    log(&format!(
                        "libHttpClient.GDK.dll pair validated at base={base_a:#x}"
                    ));
                    break (a, b);
                }
            }
        }
        if started.elapsed() > Duration::from_secs(45) {
            log("libHttpClient pair not verified within 45s; hooks off");
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    };

    // Prefer ABI v1.6 install_detour; fall back to IAT slot patching if unavailable.
    let mut tramp_a = 0usize;
    let mut tramp_b = 0usize;
    let ok_a = unsafe {
        (h.hooks.install_detour)(
            h.hooks.ctx,
            bytes_fn,
            std::ptr::null(),
            0,
            set_body_bytes as *const () as usize,
            &mut tramp_a,
        )
    };
    let ok_b = unsafe {
        (h.hooks.install_detour)(
            h.hooks.ctx,
            string_fn,
            std::ptr::null(),
            0,
            set_body_string as *const () as usize,
            &mut tramp_b,
        )
    };
    if ok_a && ok_b && tramp_a != 0 && tramp_b != 0 {
        ORIG_BYTES.store(tramp_a, Ordering::Release);
        ORIG_STRING.store(tramp_b, Ordering::Release);
        log("libHttpClient runtime detours installed");
        return;
    }
    if ok_a {
        unsafe {
            let _ = (h.hooks.remove_detour)(h.hooks.ctx, bytes_fn);
        }
    }
    if ok_b {
        unsafe {
            let _ = (h.hooks.remove_detour)(h.hooks.ctx, string_fn);
        }
    }

    ORIG_BYTES.store(bytes_fn, Ordering::Release);
    ORIG_STRING.store(string_fn, Ordering::Release);
    let ha = (set_body_bytes as *const () as usize).to_le_bytes();
    let hb = (set_body_string as *const () as usize).to_le_bytes();
    if h.memory.write_bytes(slot, &ha) && h.memory.write_bytes(other, &hb) {
        log("libHttpClient IAT slots patched");
    } else {
        log("libHttpClient hook installation failed");
    }
}

fn audio_worker(h: HostApi, rx: Receiver<AudioCmd>) {
    while let Ok(cmd) = rx.recv() {
        match cmd {
            AudioCmd::Stop => {
                h.audio.clip_stop_slot(0);
            }
            AudioCmd::PlayVariant(variant, volume) => {
                if let Some((rate, ch, pcm)) = console_audio::audio_pcm_f32(&variant, volume) {
                    let _ = h.audio.clip_play_pcm_slot(0, rate, ch, &pcm, 1.0);
                }
            }
            AudioCmd::PlayChime(volume) => {
                let (rate, ch, pcm) = console_audio::chime_f32(volume);
                let _ = h.audio.clip_play_pcm_slot(0, rate, ch, &pcm, 1.0);
            }
        }
    }
}

fn send_audio(cmd: AudioCmd) {
    if let Some(tx) = AUDIO_TX.get() {
        if let Ok(g) = tx.lock() {
            let _ = g.send(cmd);
        }
    }
}

struct ActiveToast {
    id: usize,
    preview: bool,
    variant: Option<String>,
    started: Instant,
    hold: f32,
}

struct AppState {
    rx: Receiver<(u32, u32)>,
    progress_path: PathBuf,
    progress: Progress,
    save_pending: bool,
    save_retry: Instant,
    icons_raw: Vec<Cow<'static, [u8]>>,
    icons_loaded: [bool; COUNT],
    empty_icons: Vec<Option<icons::Icon>>,
    trophy_canvas: Option<u32>,
    ui_canvas: Option<(u32, i32, i32)>,
    toast_canvas: Option<(u32, i32, i32)>,
    prefs: Preferences,
    prefs_saved: bool,
    themes: Themes,
    theme_folder_error: bool,
    hub: Hub,
    list_open: bool,
    was_open: bool,
    hub_open: bool,
    settings_open: bool,
    settings_page: usize,
    settings_row: usize,
    list_page: usize,
    controller_hint: bool,
    release_deadline: Option<Instant>,
    prev_pads: HashMap<u32, u16>,
    prev_guides: HashMap<u32, bool>,
    confirm_pad_hold: HashMap<u32, bool>,
    confirm_key_hold: bool,
    confirm_mouse_hold: bool,
    mouse_left_prev: bool,
    chord_guard: HashMap<u32, u16>,
    held_vks: [bool; 256],
    prev_keys: [bool; 18],
    prev_shortcut: bool,
    prev_settings_key: bool,
    prev_achievements_key: bool,
    capture: Option<(Instant, bool, Option<usize>)>,
    capture_error: bool,
    capture_settings: usize,
    pad_capture: Option<(Instant, PadCapture)>,
    queue: VecDeque<(usize, bool)>,
    toast: Option<ActiveToast>,
    last_locale: Instant,
    last_theme_poll: Instant,
    last_stats: Instant,
    previous_stats: Option<[usize; 5]>,
    last_screen: (f32, f32),
}

impl AppState {
    fn new(rx: Receiver<(u32, u32)>) -> Self {
        let dir = state::dir();
        let progress_path = state::file();
        let first_run = !progress_path.exists();
        let progress = std::fs::read_to_string(&progress_path)
            .map(|t| Progress::from_text(&t))
            .unwrap_or_else(|_| Progress::new());
        let (n, score) = progress.unlocked();
        log(&format!(
            "loaded {n} unlocked, {score} G{}",
            if first_run {
                " (first run)"
            } else {
                ""
            }
        ));
        let icons_raw = icons::load_raw_all(&dir.join("icons"));
        let prefs = Preferences::load();
        if let Err(e) = crate::theme_store::prepare_folder(&dir) {
            log(&format!("themes: preset preparation failed: {e}"));
        }
        let themes = Themes::open(&dir, settings::load_theme());
        let mut hub = Hub::open(dir.join("pinned-achievements.txt"));
        hub.pause_page = true;
        Self {
            rx,
            progress_path,
            progress,
            save_pending: false,
            save_retry: Instant::now(),
            icons_raw,
            icons_loaded: [false; COUNT],
            empty_icons: (0..COUNT).map(|_| None).collect(),
            trophy_canvas: None,
            ui_canvas: None,
            toast_canvas: None,
            prefs,
            prefs_saved: true,
            themes,
            theme_folder_error: false,
            hub,
            list_open: false,
            was_open: false,
            hub_open: false,
            settings_open: false,
            settings_page: 0,
            settings_row: 0,
            list_page: 0,
            controller_hint: false,
            release_deadline: None,
            prev_pads: HashMap::new(),
            prev_guides: HashMap::new(),
            confirm_pad_hold: HashMap::new(),
            confirm_key_hold: false,
            confirm_mouse_hold: false,
            mouse_left_prev: false,
            chord_guard: HashMap::new(),
            held_vks: [false; 256],
            prev_keys: [false; 18],
            prev_shortcut: false,
            prev_settings_key: false,
            prev_achievements_key: false,
            capture: None,
            capture_error: false,
            capture_settings: 0,
            pad_capture: None,
            queue: VecDeque::new(),
            toast: None,
            last_locale: Instant::now() - Duration::from_secs(5),
            last_theme_poll: Instant::now(),
            last_stats: Instant::now(),
            previous_stats: None,
            last_screen: (1920.0, 1080.0),
        }
    }

    fn key(&self, vk: i32) -> bool {
        usize::try_from(vk)
            .ok()
            .and_then(|i| self.held_vks.get(i).copied())
            .unwrap_or(false)
    }

    fn save_progress_now(&mut self) {
        let tmp = self.progress_path.with_extension("tmp");
        let res = std::fs::create_dir_all(state::dir())
            .and_then(|_| std::fs::write(&tmp, self.progress.to_text()))
            .and_then(|_| std::fs::rename(&tmp, &self.progress_path));
        match res {
            Ok(()) => {
                self.save_pending = false;
                log("progress saved");
            }
            Err(e) => {
                log(&format!("progress save failed: {e}; retry in 5s"));
                self.save_retry = Instant::now() + Duration::from_secs(5);
            }
        }
    }

    fn tick(&mut self, h: &HostApi) {
        if self.last_locale.elapsed() >= Duration::from_secs(5) {
            self.last_locale = Instant::now();
            if let Some((l, _)) = profile_language::read_saved() {
                if l != locale::Locale::Unknown && l != locale::active() {
                    locale::set(l);
                }
            }
        }
        if self.last_theme_poll.elapsed() >= Duration::from_secs(1) {
            self.last_theme_poll = Instant::now();
            let _ = self.themes.refresh();
        }
        if self.last_stats.elapsed() >= Duration::from_secs(30) {
            self.last_stats = Instant::now();
            let stats = [
                BODY_BYTES_CALLS.load(Ordering::Relaxed),
                BODY_STRING_CALLS.load(Ordering::Relaxed),
                PROGRESS_BODIES.load(Ordering::Relaxed),
                VALID_EVENTS.load(Ordering::Relaxed),
                UNPARSED_BODIES.load(Ordering::Relaxed),
            ];
            if self.previous_stats != Some(stats) {
                self.previous_stats = Some(stats);
                log(&format!(
                    "capture stats: bytes_calls={} string_calls={} progress_bodies={} valid_events={} unparsed_bodies={}",
                    stats[0], stats[1], stats[2], stats[3], stats[4]
                ));
            }
        }

        let mut changed = false;
        while let Ok((id, pct)) = self.rx.try_recv() {
            if !(1..=COUNT as u32).contains(&id) {
                continue;
            }
            let before = self.progress.items.get(id as usize - 1).copied();
            let newly = self.progress.apply(id, pct, now());
            let updated = self.progress.items.get(id as usize - 1).copied() != before;
            changed |= updated;
            if updated {
                log(&format!("achievement event: id={id} percent={pct}"));
            }
            if newly {
                log(&format!("unlocked id={id}"));
                if self.prefs.notifications {
                    self.queue.push_back((id as usize - 1, false));
                }
            }
        }
        if changed {
            self.save_pending = true;
        }
        if self.save_pending && Instant::now() >= self.save_retry {
            self.save_progress_now();
        }

        let focused = (h.input.window_focused)();
        if !focused && self.list_open {
            self.list_open = false;
        }
        if let Some(msg) = self.hub.update_playtime(focused && !self.list_open) {
            log(&msg);
        }

        // Handle host-managed hotkey action toggle (ABI v1.6 ActionsApi).
        if TOGGLE_REQUESTED.swap(false, Ordering::AcqRel) {
            self.hub_open = !self.hub_open;
            self.list_open = self.hub_open;
            self.hub.pause_page = true;
            self.settings_open = false;
            if !self.hub_open {
                self.hub.leave();
            }
        }

        // Poll ABI v1.6 pad_extras across slots in tick() as well as on_gamepad_cb,
        // in case a Guide-only press does not trigger a pad_state button callback.
        if h.has_input_more() {
            for slot in 0..4u32 {
                let extras = h.input_more.pad_extras(slot);
                let guide_down = extras & PAD_EXTRA_GUIDE != 0;
                let prev_guide = self.prev_guides.insert(slot, guide_down).unwrap_or(false);
                if guide_down && !prev_guide {
                    if self.pad_capture.is_some() {
                        if self.capture_settings == 0 {
                            let mut next = self.prefs;
                            next.controller = settings::GUIDE;
                            if next.shortcuts_valid() {
                                self.prefs = next;
                                self.prefs_saved = self.prefs.save();
                                self.pad_capture = None;
                                self.capture_error = false;
                                self.hub.remap_text = None;
                            }
                        } else {
                            self.capture_error = true;
                            self.hub.remap_text =
                                Some(tr("Guide is reserved", "Guia é reservado").into());
                        }
                    } else if self.prefs.controller == settings::GUIDE
                        && self.release_deadline.is_none()
                    {
                        self.controller_hint = true;
                        self.list_open = !self.list_open;
                        self.hub_open = self.list_open;
                        self.hub.pause_page = true;
                        self.settings_open = false;
                        if !self.list_open {
                            self.hub.leave();
                        }
                    }
                }
            }
        }

        // Consume pause-menu entry launch request (when verified confirm input fired).
        if focused && !self.list_open && pause_lifecycle::take_hub_request() {
            self.list_open = true;
            self.hub_open = true;
            self.hub.pause_page = true;
            self.settings_open = false;
            self.controller_hint = true;
        }
        if !focused || self.list_open {
            pause_lifecycle::discard_hub_request();
        }

        // Manage focus & input blocking
        if self.list_open && !self.was_open {
            let _ = h.input.focus(true);
            h.input.set_cursor_visible(true);
            if h.has_window() {
                h.window.set_cursor_hidden(false);
            }
            self.was_open = true;
            self.release_deadline = None;
        } else if !self.list_open && self.was_open {
            let _ = h.input.focus(false);
            h.input.set_cursor_visible(false);
            self.hub_open = false;
            self.hub.leave();
            self.capture = None;
            self.pad_capture = None;
            self.capture_error = false;
            self.settings_open = false;
            self.theme_folder_error = false;
            self.release_deadline = Some(Instant::now() + Duration::from_secs(1));
            self.was_open = false;
        }

        if self.list_open {
            h.input.block(BLOCK_KEYBOARD | BLOCK_ALL_PAD | BLOCK_MOUSE);
        } else if let Some(deadline) = self.release_deadline {
            let mut pad_held = false;
            let mut tmp = Pad::default();
            for slot in 0..4u32 {
                if unsafe { (h.input.pad_state)(slot, &mut tmp) }
                    && gameinput_to_xinput(tmp.buttons) & settings::DIGITAL != 0
                {
                    pad_held = true;
                    break;
                }
            }
            let key_held = self.key((self.prefs.shortcut & 255) as i32)
                || self.key((self.prefs.settings_key & 255) as i32)
                || self.key((self.prefs.achievements_key & 255) as i32)
                || self.key(0x1b);
            if !pad_held && !key_held || Instant::now() >= deadline {
                self.release_deadline = None;
            } else {
                h.input.block(BLOCK_KEYBOARD | BLOCK_ALL_PAD | BLOCK_MOUSE);
            }
        }

        // Advance active toast or dequeue next
        if let Some(t) = &self.toast {
            let elapsed = t.started.elapsed().as_secs_f32();
            if !focused || elapsed >= TOAST_IN + t.hold + TOAST_OUT {
                self.toast = None;
            }
        }
        if self.toast.is_none() && focused {
            if let Some((id, preview)) = self.queue.pop_front() {
                let variant = if preview {
                    self.prefs.preview_variant().map(str::to_owned)
                } else {
                    LIST.get(id).and_then(|a| {
                        draw::console_clip::unlock_variant(self.prefs.effective_notification(), a.1)
                            .map(str::to_owned)
                    })
                };
                let hold = self.prefs.notification_seconds();
                if self.prefs.sound && self.prefs.volume > 0 {
                    if let Some(ref v) = variant {
                        send_audio(AudioCmd::PlayVariant(v.clone(), self.prefs.volume));
                    } else {
                        send_audio(AudioCmd::PlayChime(self.prefs.volume));
                    }
                }
                self.toast = Some(ActiveToast {
                    id,
                    preview,
                    variant,
                    started: Instant::now(),
                    hold,
                });
            }
        }
    }

    fn apply_pause_setting(&mut self, row: usize, dir: i32) {
        match row {
            6 => self.prefs.change_page(1, 6, dir),
            7 => self.prefs.change_page(2, 0, dir),
            8 => self.prefs.change_page(2, 1, dir),
            9 => self.prefs.change_page(2, 2, dir),
            10 => self.prefs.change_page(2, 4, dir),
            11 => self.prefs.change_page(2, 5, dir),
            12 => self.prefs.change_page(2, 6, dir),
            13 => self.prefs.change_page(2, 7, dir),
            15 => self.prefs.change_page(3, 5, dir),
            16 => {
                self.themes.step(dir);
                let _ = settings::save_theme(self.themes.name());
            }
            _ => {}
        }
    }

    fn on_keys(&mut self, vks: &[u8]) {
        self.held_vks.fill(false);
        for &vk in vks {
            self.held_vks[vk as usize] = true;
        }
        let key = |vk: i32| -> bool {
            usize::try_from(vk)
                .ok()
                .and_then(|i| self.held_vks.get(i).copied())
                .unwrap_or(false)
        };
        let ctrl = key(0x11) || key(0xa2) || key(0xa3);
        let shift = key(0x10) || key(0xa0) || key(0xa1);
        let alt = key(0x12) || key(0xa4) || key(0xa5);
        let win = key(0x5b) || key(0x5c);

        let keys = [
            ctrl && shift && !alt && !win && key(0x77),
            key(0x21),
            key(0x22),
            ctrl && shift && alt && key(0x54),
            ctrl && !shift && !alt && !win && key(0x7b),
            !ctrl && !shift && !alt && !win && key(0x77),
            !ctrl && !shift && !alt && !win && key(0x78),
            ctrl && !shift && !alt && !win && key(0x77),
            key(0x75),
            key(0x26),
            key(0x28),
            key(0x25),
            key(0x27),
            key(0x0d),
            key(0x09),
            ctrl && shift && alt && !win && key(0x77),
            key(0x1b),
            key(0x08),
        ];
        let pressed = |i: usize| keys[i] && !self.prev_keys[i];
        let mods = (if ctrl { settings::CTRL } else { 0 })
            | (if shift { settings::SHIFT } else { 0 })
            | (if alt { settings::ALT } else { 0 });

        let shortcut_held = settings::shortcut_held(self.prefs.shortcut, mods, win, key);
        let keyboard_pressed = shortcut_held && !self.prev_shortcut;
        let settings_held = settings::shortcut_held(self.prefs.settings_key, mods, win, key);
        let settings_pressed = settings_held && !self.prev_settings_key;
        let ach_held = settings::shortcut_held(self.prefs.achievements_key, mods, win, key);
        let ach_pressed = ach_held && !self.prev_achievements_key;

        if keyboard_pressed
            || settings_pressed
            || ach_pressed
            || (0..keys.len()).any(pressed)
        {
            self.controller_hint = false;
        }

        let before_prefs = self.prefs;
        let mut apply: Option<(usize, usize, i32)> = None;
        let mut pause_apply: Option<(usize, i32)> = None;
        let mut preview_requested = false;

        if let Some((start, armed, pending)) = self.capture {
            if !self.list_open
                || (!self.settings_open && !self.hub.settings_open)
                || pressed(16)
                || pressed(15)
                || start.elapsed() > Duration::from_secs(20)
            {
                self.capture = None;
                self.capture_error = false;
                self.hub.remap_text = None;
            } else {
                let down: Vec<usize> = (0x30..=0x87)
                    .filter(|&vk| settings::candidate(vk) && key(vk as i32))
                    .collect();
                if !armed {
                    if down.is_empty() && mods == 0 && !win && !key(0x0d) {
                        self.capture = Some((start, true, None));
                        self.hub.remap_text = Some(tr("Press keys...", "Pressione as teclas...").into());
                    }
                } else if let Some(code) = pending {
                    if !key((code & 255) as i32) && mods == 0 && !win {
                        let mut next = self.prefs;
                        match self.capture_settings {
                            1 => next.achievements_key = code,
                            2 => next.settings_key = code,
                            _ => next.shortcut = code,
                        }
                        if next.shortcuts_valid() {
                            self.prefs = next;
                            self.capture = None;
                            self.capture_error = false;
                            self.hub.remap_text = None;
                        } else {
                            self.capture = Some((start, true, None));
                            self.capture_error = true;
                            self.hub.remap_text = Some(tr("Conflict — try again", "Conflito — tente novamente").into());
                        }
                    }
                } else if down.len() == 1 && !win {
                    let code = mods | down[0];
                    let ok = if self.capture_settings != 0 {
                        settings::valid_settings_key(code)
                    } else {
                        settings::valid_shortcut(code)
                    };
                    if ok {
                        self.capture = Some((start, true, Some(code)));
                        self.capture_error = false;
                        self.hub.remap_text = Some(settings::shortcut_name(code));
                    } else {
                        self.capture_error = true;
                    }
                }
            }
        } else if self.pad_capture.is_some() {
            if !self.list_open
                || (!self.settings_open && !self.hub.settings_open)
                || pressed(16)
                || pressed(15)
            {
                self.pad_capture = None;
                self.capture_error = false;
                self.hub.remap_text = None;
            }
        } else if pressed(15) {
            self.hub_open = false;
            self.hub.leave();
            self.list_open = true;
            self.settings_open = true;
            self.settings_page = 0;
            self.settings_row = 0;
        } else if keyboard_pressed && self.release_deadline.is_none() {
            self.hub_open = false;
            self.hub.leave();
            self.list_open = !self.list_open;
            self.settings_open = false;
        } else if self.list_open && ((!self.hub_open || !self.hub.editing) && (settings_pressed || ach_pressed)) {
            let current = if self.hub_open {
                1
            } else if self.settings_open {
                2
            } else {
                0
            };
            let target = if settings_pressed {
                NavTarget::Next
            } else {
                NavTarget::Previous
            };
            let next = target.resolve(current);
            if next != current || (next == 2 && self.settings_page != settings::ROOT) {
                self.hub.leave();
                self.hub_open = next == 1;
                self.settings_open = next == 2;
                self.settings_page = settings::ROOT;
                self.settings_row = 0;
            }
        } else if self.list_open && self.hub_open {
            let ps = self.prefs.effective_interface() == 3;
            self.hub.keyboard_style(&self.prefs);
            let search_edge = self.hub.search_edge(key(0x72));
            let back = pressed(16) || (!self.hub.editing && pressed(17));
            let result = if back {
                self.hub.action(Action::Back, &self.progress, ps, true)
            } else if search_edge {
                self.hub.action(Action::Search, &self.progress, ps, true)
            } else if self.hub.settings_open && !self.hub.editing && pressed(11) {
                pause_apply = Some((self.hub.settings_selected, -1));
                Outcome::None
            } else if self.hub.settings_open && !self.hub.editing && pressed(12) {
                pause_apply = Some((self.hub.settings_selected, 1));
                Outcome::None
            } else if self.hub.settings_open && !self.hub.editing && pressed(13) {
                match self.hub.settings_selected {
                    0..=5 => {
                        let row = self.hub.settings_selected;
                        self.capture_settings = row / 2;
                        if row % 2 == 0 {
                            self.pad_capture = Some((Instant::now(), PadCapture::default()));
                            self.hub.remap_text = Some(tr("Press buttons...", "Pressione os botões...").into());
                        } else {
                            self.capture = Some((Instant::now(), false, None));
                            self.hub.remap_text = Some(tr("Press keys...", "Pressione as teclas...").into());
                        }
                        self.capture_error = false;
                    }
                    7 | 8 => pause_apply = Some((self.hub.settings_selected, 1)),
                    14 => preview_requested = true,
                    17 => apply = Some((3, settings::FOLDER_ROW, 1)),
                    _ => {}
                }
                Outcome::None
            } else if pressed(13) && !self.hub.editing {
                self.hub.action(Action::Pin, &self.progress, ps, true)
            } else if pressed(14) && !self.hub.editing {
                self.hub.action(Action::Filter, &self.progress, ps, true)
            } else if pressed(8) && !self.hub.editing {
                self.hub.action(Action::Sort, &self.progress, ps, true)
            } else if pressed(1) {
                self.hub.action(Action::Prev, &self.progress, ps, true)
            } else if pressed(2) {
                self.hub.action(Action::Next, &self.progress, ps, true)
            } else if pressed(11) {
                self.hub.action(Action::Left, &self.progress, ps, true)
            } else if pressed(12) {
                self.hub.action(Action::Right, &self.progress, ps, true)
            } else if pressed(9) {
                self.hub.action(Action::Up, &self.progress, ps, true)
            } else if pressed(10) {
                self.hub.action(Action::Down, &self.progress, ps, true)
            } else {
                Outcome::None
            };
            if result == Outcome::Back {
                // Back from the Hub leaves the overlay entirely (no intermediate sidebar).
                self.hub_open = false;
                self.hub.leave();
                self.list_open = false;
            }
        } else if self.list_open && self.settings_open {
            let back = pressed(17) || pressed(16);
            if back {
                if self.settings_page == settings::ROOT {
                    self.settings_open = false;
                    self.settings_row = 0;
                } else {
                    self.settings_row = self.settings_page - 1;
                    self.settings_page = settings::ROOT;
                }
            } else if pressed(9) {
                let n = settings::page_rows(self.settings_page);
                self.settings_row = (self.settings_row + n - 1) % n;
            } else if pressed(10) || pressed(14) {
                let n = settings::page_rows(self.settings_page);
                self.settings_row = (self.settings_row + 1) % n;
            } else if pressed(11) || pressed(12) || pressed(13) {
                let left = pressed(11);
                if self.settings_page == settings::ROOT {
                    if !left && self.settings_row < settings::page_rows(settings::ROOT) {
                        self.settings_page = self.settings_row + 1;
                        self.settings_row = 0;
                    }
                } else if self.settings_page == 1 && self.settings_row < 6 {
                    if pressed(13) {
                        self.capture_settings = self.settings_row / 2;
                        if self.settings_row % 2 == 0 {
                            self.pad_capture = Some((Instant::now(), PadCapture::default()));
                        } else {
                            self.capture = Some((Instant::now(), false, None));
                        }
                        self.capture_error = false;
                    }
                } else if self.settings_page == 1 && self.settings_row >= 6 {
                    if self.settings_row == 6 {
                        self.prefs.change_page(1, self.settings_row, if left { -1 } else { 1 });
                    } else if pressed(13) {
                        self.prefs.change_page(1, self.settings_row, 1);
                    }
                } else if self.settings_page == 2 && self.settings_row == 3 {
                    if pressed(13) {
                        preview_requested = true;
                    }
                } else if self.settings_page == 3 && self.settings_row == settings::FOLDER_ROW {
                    if pressed(13) {
                        apply = Some((self.settings_page, self.settings_row, 1));
                    }
                } else {
                    apply = Some((self.settings_page, self.settings_row, if left { -1 } else { 1 }));
                }
            }
        } else if self.list_open {
            if pressed(13) {
                self.hub_open = true;
                self.hub.leave();
            } else if pressed(16) {
                self.list_open = false;
            } else if (pressed(1) || pressed(9) || pressed(11)) && self.list_page > 0 {
                self.list_page -= 1;
            } else if (pressed(2) || pressed(10) || pressed(12)) && self.list_page + 1 < pages() {
                self.list_page += 1;
            }
        }

        if pressed(3) && self.capture.is_none() && self.pad_capture.is_none() {
            preview_requested = true;
        }
        if preview_requested && self.toast.is_none() && self.queue.is_empty() {
            self.queue.push_back((0, true));
        }

        if let Some((row, dir)) = pause_apply {
            self.apply_pause_setting(row, dir);
        }
        if let Some((page, row, dir)) = apply {
            self.apply_setting(page, row, dir);
        }
        if self.prefs != before_prefs {
            self.prefs_saved = self.prefs.save();
            if before_prefs.notifications && !self.prefs.notifications {
                self.queue.clear();
                self.toast = None;
                send_audio(AudioCmd::Stop);
            } else if !self.prefs.sound || self.prefs.volume == 0 {
                send_audio(AudioCmd::Stop);
            }
        }

        self.prev_shortcut = shortcut_held;
        self.prev_settings_key = settings_held;
        self.prev_achievements_key = ach_held;
        self.prev_keys = keys;
    }

    fn on_gamepad(&mut self, slot: u32, connected: bool, pad: Pad) -> u32 {
        if !connected {
            self.prev_pads.remove(&slot);
            self.prev_guides.remove(&slot);
            self.chord_guard.remove(&slot);
            return if self.list_open { u32::MAX } else { 0 };
        }

        let vendor = HOST
            .get()
            .map(|h| h.input.pad_vendor(slot))
            .unwrap_or(PadVendor::Generic);
        let dev = match vendor {
            PadVendor::PlayStation => 2,
            _ => 1,
        };
        settings::set_device(dev);

        let cur = gameinput_to_xinput(pad.buttons);
        let prev = self.prev_pads.get(&slot).copied().unwrap_or(0);
        let pad_down = |mask: u16| mask != 0 && (cur & mask == mask) && (prev & mask != mask);
        if cur & !prev & settings::DIGITAL != 0 {
            self.controller_hint = true;
        }

        // Capture a confirm (A) on the verified Achievements pause-menu row, and keep
        // consuming it until release so the title never sees a delayed press edge.
        let a_held = cur & 0x1000 != 0;
        if !a_held {
            self.confirm_pad_hold.remove(&slot);
        }
        if a_held && self.confirm_pad_hold.contains_key(&slot) {
            self.prev_pads.insert(slot, cur);
            return crate::pengvin_abi::PAD_A;
        }
        if !self.list_open
            && self.release_deadline.is_none()
            && pad_down(0x1000)
            && pause_lifecycle::confirm_native_input(1, "pengvin_pad_a", true)
        {
            self.confirm_pad_hold.insert(slot, true);
            self.prev_pads.insert(slot, cur);
            return crate::pengvin_abi::PAD_A;
        }

        let mut chord_busy = false;
        if let Some(&mask) = self.chord_guard.get(&slot) {
            if cur & mask == 0 {
                self.chord_guard.remove(&slot);
            } else {
                chord_busy = true;
            }
        }

        let guide_available = HOST.get().map_or(false, |h| h.has_input_more());
        let pad_binding = settings::effective_controller(self.prefs.controller, guide_available);
        let controller_pressed =
            pad_binding != 0 && pad_binding != settings::GUIDE && pad_down(pad_binding);
        let settings_pad_pressed = !chord_busy && pad_down(self.prefs.settings_pad);
        let ach_pad_pressed = !chord_busy && pad_down(self.prefs.achievements_pad);

        let before_prefs = self.prefs;
        let mut apply: Option<(usize, usize, i32)> = None;
        let pause_apply: Option<(usize, i32)> = None;
        let mut preview_requested = false;

        if let Some((start, mut cap)) = self.pad_capture {
            if !self.list_open
                || (!self.settings_open && !self.hub.settings_open)
                || start.elapsed() > Duration::from_secs(20)
            {
                self.pad_capture = None;
                self.capture_error = false;
                self.hub.remap_text = None;
            } else {
                match cap.sample([cur]) {
                    PadResult::Wait => {
                        self.pad_capture = Some((start, cap));
                        if self.hub.settings_open {
                            let label = if cap.pending == 0 {
                                tr("Press buttons...", "Pressione os botões...").into()
                            } else {
                                settings::controller_name(cap.pending)
                            };
                            self.hub.remap_text = Some(label);
                        }
                    }
                    PadResult::Save(mask) => {
                        let mut next = self.prefs;
                        match self.capture_settings {
                            1 => next.achievements_pad = mask,
                            2 => next.settings_pad = mask,
                            _ => next.controller = mask,
                        }
                        if next.shortcuts_valid() {
                            self.prefs = next;
                            self.pad_capture = None;
                            self.capture_error = false;
                            self.hub.remap_text = None;
                        } else {
                            self.pad_capture = Some((start, cap));
                            self.capture_error = true;
                            self.hub.remap_text = Some(tr("Conflict — try again", "Conflito — tente novamente").into());
                        }
                    }
                    PadResult::Cancel => {
                        self.pad_capture = None;
                        self.capture_error = false;
                        self.hub.remap_text = None;
                    }
                    PadResult::Invalid => {
                        self.pad_capture = Some((start, cap));
                        self.capture_error = true;
                    }
                }
            }
        } else if controller_pressed && self.release_deadline.is_none() {
            self.list_open = !self.list_open;
            self.hub_open = self.list_open;
            self.hub.pause_page = true;
            self.settings_open = false;
            if !self.list_open {
                self.hub.leave();
            }
            if pad_binding.count_ones() > 1 {
                self.chord_guard.insert(slot, pad_binding);
                if !self.list_open {
                    self.release_deadline = Some(Instant::now() + Duration::from_millis(500));
                }
            }
        } else if chord_busy {
            // Wait for all chord buttons to be released before processing tab/menu actions.
        // In the redesigned full Hub (`pause_page == true`), LB/RB cycle the 6 Hub tabs
        // (`ALL`, `UNLOCKED`, `LOCKED`, `PINNED`, `SETTINGS`, `ABOUT`) instead of switching
        // out to the legacy sidebar list/settings views.
        } else if self.list_open
            && self.hub_open
            && !self.hub.editing
            && (settings_pad_pressed || ach_pad_pressed)
        {
            self.hub.pause_page = true;
            let cur = self.hub.pause_tab_index().unwrap_or(0);
            let next = if settings_pad_pressed {
                (cur + 1) % 6
            } else {
                (cur + 5) % 6
            };
            self.hub.set_pause_tab(next);
        } else if self.list_open
            && (!self.hub_open || !self.hub.editing)
            && (settings_pad_pressed || ach_pad_pressed)
        {
            let current = if self.hub_open {
                1
            } else if self.settings_open {
                2
            } else {
                0
            };
            let target = if settings_pad_pressed {
                NavTarget::Next
            } else {
                NavTarget::Previous
            };
            let next = target.resolve(current);
            if next != current || (next == 2 && self.settings_page != settings::ROOT) {
                self.hub.leave();
                self.hub_open = next == 1;
                self.settings_open = next == 2;
                self.settings_page = settings::ROOT;
                self.settings_row = 0;
            }
        } else if self.list_open && self.hub_open {
            let ps = self.prefs.effective_interface() == 3;
            self.hub.keyboard_style(&self.prefs);
            if self.hub.editing {
                self.hub
                    .trigger_sample(Some([pad.left_trigger >= 0.25, pad.right_trigger >= 0.25]));
            }
            let result = if pad_down(0x2000) {
                self.hub.action(Action::Back, &self.progress, ps, true)
            } else if self.hub.editing && pad_down(0x0100) {
                self.hub.action(Action::CursorLeft, &self.progress, ps, true)
            } else if self.hub.editing && pad_down(0x0200) {
                self.hub.action(Action::CursorRight, &self.progress, ps, true)
            } else if self.hub.editing && pad_down(0x0040) {
                self.hub.action(Action::Caps, &self.progress, ps, true)
            } else if self.hub.editing && pad_down(0x0010) {
                self.hub.action(Action::Search, &self.progress, ps, true)
            } else if self.hub.settings_open && !self.hub.editing && pad_down(0x0004) {
                self.apply_pause_setting(self.hub.settings_selected, -1);
                Outcome::None
            } else if self.hub.settings_open && !self.hub.editing && pad_down(0x0008) {
                self.apply_pause_setting(self.hub.settings_selected, 1);
                Outcome::None
            } else if self.hub.settings_open && !self.hub.editing && pad_down(0x1000) {
                match self.hub.settings_selected {
                    0..=5 => {
                        let row = self.hub.settings_selected;
                        self.capture_settings = row / 2;
                        if row % 2 == 0 {
                            self.pad_capture = Some((Instant::now(), PadCapture::default()));
                            self.hub.remap_text = Some(tr("Press buttons...", "Pressione os botões...").into());
                        } else {
                            self.capture = Some((Instant::now(), false, None));
                            self.hub.remap_text = Some(tr("Press keys...", "Pressione as teclas...").into());
                        }
                        self.capture_error = false;
                    }
                    7 | 8 => self.apply_pause_setting(self.hub.settings_selected, 1),
                    14 => preview_requested = true,
                    17 => apply = Some((3, settings::FOLDER_ROW, 1)),
                    _ => {}
                }
                Outcome::None
            } else if pad_down(0x1000) {
                self.hub.action(Action::Pin, &self.progress, ps, true)
            } else if pad_down(0x4000) {
                self.hub.action(Action::Filter, &self.progress, ps, true)
            } else if pad_down(0x8000) {
                self.hub.action(Action::Sort, &self.progress, ps, true)
            } else if pad_down(0x0004) {
                self.hub.action(Action::Left, &self.progress, ps, true)
            } else if pad_down(0x0008) {
                self.hub.action(Action::Right, &self.progress, ps, true)
            } else if pad_down(0x0001) {
                self.hub.action(Action::Up, &self.progress, ps, true)
            } else if pad_down(0x0002) {
                self.hub.action(Action::Down, &self.progress, ps, true)
            } else {
                Outcome::None
            };
            if result == Outcome::Back {
                // Back from the Hub leaves the overlay entirely (no intermediate sidebar).
                self.hub_open = false;
                self.hub.leave();
                self.list_open = false;
            }
        } else if self.list_open && self.settings_open {
            if pad_down(0x2000) {
                if self.settings_page == settings::ROOT {
                    self.settings_open = false;
                    self.settings_row = 0;
                } else {
                    self.settings_row = self.settings_page - 1;
                    self.settings_page = settings::ROOT;
                }
            } else if pad_down(0x0001) {
                let n = settings::page_rows(self.settings_page);
                self.settings_row = (self.settings_row + n - 1) % n;
            } else if pad_down(0x0002) {
                let n = settings::page_rows(self.settings_page);
                self.settings_row = (self.settings_row + 1) % n;
            } else if pad_down(0x0004) || pad_down(0x0008) || pad_down(0x1000) {
                let left = pad_down(0x0004);
                if self.settings_page == settings::ROOT {
                    if !left && self.settings_row < settings::page_rows(settings::ROOT) {
                        self.settings_page = self.settings_row + 1;
                        self.settings_row = 0;
                    }
                } else if self.settings_page == 1 && self.settings_row < 6 {
                    if pad_down(0x1000) {
                        self.capture_settings = self.settings_row / 2;
                        if self.settings_row % 2 == 0 {
                            self.pad_capture = Some((Instant::now(), PadCapture::default()));
                        } else {
                            self.capture = Some((Instant::now(), false, None));
                        }
                        self.capture_error = false;
                    }
                } else if self.settings_page == 1 && self.settings_row >= 6 {
                    if self.settings_row == 6 {
                        self.prefs.change_page(1, self.settings_row, if left { -1 } else { 1 });
                    } else if pad_down(0x1000) {
                        self.prefs.change_page(1, self.settings_row, 1);
                    }
                } else if self.settings_page == 2 && self.settings_row == 3 {
                    if pad_down(0x1000) {
                        preview_requested = true;
                    }
                } else if self.settings_page == 3 && self.settings_row == settings::FOLDER_ROW {
                    if pad_down(0x1000) {
                        apply = Some((self.settings_page, self.settings_row, 1));
                    }
                } else {
                    apply = Some((self.settings_page, self.settings_row, if left { -1 } else { 1 }));
                }
            }
        } else if self.list_open {
            if pad_down(0x1000) {
                self.hub_open = true;
                self.hub.leave();
            } else if pad_down(0x2000) {
                self.list_open = false;
            } else if (pad_down(0x0004) || pad_down(0x0001)) && self.list_page > 0 {
                self.list_page -= 1;
            } else if (pad_down(0x0008) || pad_down(0x0002)) && self.list_page + 1 < pages() {
                self.list_page += 1;
            }
        }

        if preview_requested && self.toast.is_none() && self.queue.is_empty() {
            self.queue.push_back((0, true));
        }
        if let Some((row, dir)) = pause_apply {
            self.apply_pause_setting(row, dir);
        }
        if let Some((page, row, dir)) = apply {
            self.apply_setting(page, row, dir);
        }
        if self.prefs != before_prefs {
            self.prefs_saved = self.prefs.save();
            if before_prefs.notifications && !self.prefs.notifications {
                self.queue.clear();
                self.toast = None;
                send_audio(AudioCmd::Stop);
            } else if !self.prefs.sound || self.prefs.volume == 0 {
                send_audio(AudioCmd::Stop);
            }
        }

        self.prev_pads.insert(slot, cur);
        if self.list_open || chord_busy {
            u32::MAX
        } else {
            0
        }
    }

    fn on_mouse(&mut self, buttons: u8, _dx: i32, _dy: i32, wheel: i32) -> bool {
        let left = buttons & 1 != 0;
        let left_edge = left && !self.mouse_left_prev;
        self.mouse_left_prev = left;
        if !left {
            self.confirm_mouse_hold = false;
        }
        if !self.list_open {
            if left && self.confirm_mouse_hold {
                return true;
            }
            if left_edge
                && self.release_deadline.is_none()
                && pause_lifecycle::confirm_native_input(4, "pengvin_mouse", true)
            {
                self.confirm_mouse_hold = true;
                return true;
            }
            return false;
        }
        if buttons != 0 || wheel != 0 {
            self.controller_hint = false;
        }
        let (cw, ch) = self.last_screen;
        if buttons & 1 != 0 {
            if let Some(h) = HOST.get() {
                let (mut px, mut py) = (0.0f32, 0.0f32);
                if unsafe { (h.input.pointer_pos)(&mut px, &mut py) } {
                    let (w, h) = (cw, ch);
                    if self.hub_open {
                        let g = Geometry::new(w, h);
                        let (base, _) = drawer_geometry(w, h);
                        let nav_s = base * self.prefs.scale_pct() as f32 / 100.0;
                        if let Some(target) = nav_hit(g, nav_s, &self.prefs, false, px, py) {
                            let next = target.resolve(1);
                            self.hub.leave();
                            self.hub_open = next == 1;
                            self.settings_open = next == 2;
                            self.settings_page = settings::ROOT;
                            self.settings_row = 0;
                        } else {
                            let (hx, hy) = g.point(px, py);
                            let ps = self.prefs.effective_interface() == 3;
                            if self.hub.click(hx, hy, &self.progress, ps, true) == Outcome::Back {
                                self.hub_open = false;
                                self.hub.leave();
                                self.list_open = false;
                            }
                        }
                    } else {
                        let (base, _) = drawer_geometry(w, h);
                        let sc = base * self.prefs.scale_pct() as f32 / 100.0;
                        let panel_w = PANEL_W * sc;
                        let ox = if self.prefs.right_side { (w - panel_w).max(0.0) } else { 0.0 };
                        let lx = (px - ox) / sc;
                        let ly = py / sc;
                        if (0.0..PANEL_W).contains(&lx) {
                            if let Some(target) = nav_target(&self.prefs, false, lx, ly) {
                                let cur = if self.settings_open { 2 } else { 0 };
                                let next = target.resolve(cur);
                                self.hub_open = next == 1;
                                self.settings_open = next == 2;
                                self.settings_page = settings::ROOT;
                                self.settings_row = 0;
                            } else if self.settings_open {
                                if let Some(row) = settings::row_at(self.settings_page, ly) {
                                    self.settings_row = row;
                                    if self.settings_page == settings::ROOT {
                                        self.settings_page = row + 1;
                                        self.settings_row = 0;
                                    } else if self.settings_page == 1 && row < 6 {
                                        self.capture_settings = row / 2;
                                        if row % 2 == 0 {
                                            self.pad_capture = Some((Instant::now(), PadCapture::default()));
                                        } else {
                                            self.capture = Some((Instant::now(), false, None));
                                        }
                                        self.capture_error = false;
                                    } else if self.settings_page == 2 && row == 3 {
                                        if self.toast.is_none() && self.queue.is_empty() {
                                            self.queue.push_back((0, true));
                                        }
                                    } else {
                                        let dir = settings::click_dir(self.settings_page, row, lx);
                                        let before = self.prefs;
                                        self.apply_setting(self.settings_page, row, dir);
                                        if self.prefs != before {
                                            self.prefs_saved = self.prefs.save();
                                        }
                                    }
                                }
                            } else if sidebar_hit(lx, ly) {
                                self.hub_open = true;
                                self.hub.leave();
                            }
                        }
                    }
                }
            }
        }
        if wheel != 0 {
            if !self.hub_open && !self.settings_open {
                if wheel > 0 && self.list_page > 0 {
                    self.list_page -= 1;
                } else if wheel < 0 && self.list_page + 1 < pages() {
                    self.list_page += 1;
                }
            }
        }
        true
    }

    fn apply_setting(&mut self, page: usize, row: usize, dir: i32) {
        match (page, row) {
            (3, settings::THEME_ROW) | (3, settings::INTERFACE_RESET_ROW) => {
                if row == settings::THEME_ROW {
                    self.themes.step(dir);
                } else {
                    self.themes.select(None);
                    self.prefs.change_page(page, row, dir);
                }
                self.prefs_saved = settings::save_theme(self.themes.selection());
            }
            (3, settings::FOLDER_ROW) => {
                self.theme_folder_error = crate::theme_store::prepare_folder(&state::dir()).is_err();
            }
            _ => self.prefs.change_page(page, row, dir),
        }
    }
}

// --- Native Overlay Rendering ---

fn rgba_f(c: Color, alpha_mul: f32) -> [f32; 4] {
    [
        c.r as f32 / 255.0,
        c.g as f32 / 255.0,
        c.b as f32 / 255.0,
        (c.a as f32 / 255.0) * alpha_mul,
    ]
}

fn fill_rect(ov: &Overlay, x: f32, y: f32, w: f32, h: f32, r: f32, fill: &Fill, alpha_mul: f32) {
    if fill.from == fill.to || r > 0.5 || !ov.has_v25() {
        let c = fill.from;
        ov.draw_rect(x, y, w, h, rgba_f(c, alpha_mul), r);
    } else {
        let tl = rgba_f(fill.from, alpha_mul);
        let br = rgba_f(fill.to, alpha_mul);
        let tr = [
            (tl[0] + br[0]) * 0.5,
            (tl[1] + br[1]) * 0.5,
            (tl[2] + br[2]) * 0.5,
            (tl[3] + br[3]) * 0.5,
        ];
        ov.draw_rect_gradient(x, y, w, h, [tl, tr, br, tr]);
    }
}

fn ensure_icon(state: &mut AppState, ov: &Overlay, id: usize) -> Option<u64> {
    if id >= COUNT || !ov.has_v25() {
        return None;
    }
    let key = ICON_KEY_BASE + id as u64;
    if !state.icons_loaded[id] {
        if ov.load_memory_image(key, &state.icons_raw[id]).is_some() {
            state.icons_loaded[id] = true;
        } else {
            return None;
        }
    }
    Some(key)
}

/// Maps punctuation and symbol glyphs absent from PengVIn's HUD font atlas
/// (printable ASCII plus `°`, `µ`, `·`, `×`, `–`) to readable supported equivalents.
fn sanitize_hud_text(text: &str) -> Cow<'_, str> {
    let needs_map = |c: char| {
        matches!(
            c,
            '‹' | '›' | '│' | '⌄' | '↑' | '↓' | '←' | '→' | '✕' | '○' | '□' | '△'
                | '“' | '”' | '‘' | '’' | '…' | '—'
        )
    };
    if !text.chars().any(needs_map) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '‹' => out.push('<'),
            '›' => out.push('>'),
            '│' => out.push('|'),
            '⌄' => out.push('v'),
            '↑' => out.push_str("Up"),
            '↓' => out.push_str("Down"),
            '←' => out.push_str("Left"),
            '→' => out.push_str("Right"),
            '✕' => out.push('×'),
            '○' => out.push('O'),
            '□' => out.push_str("Square"),
            '△' => out.push_str("Triangle"),
            '“' | '”' => out.push('"'),
            '‘' | '’' => out.push('\''),
            '…' => out.push_str("..."),
            '—' => out.push('–'),
            other => out.push(other),
        }
    }
    Cow::Owned(out)
}

fn draw_chevron(
    ov: &Overlay,
    cx: f32,
    cy: f32,
    half_w: f32,
    half_h: f32,
    point_right: bool,
    col: [f32; 4],
    thickness: f32,
) {
    let (tip_x, tail_x) = if point_right {
        (cx + half_w, cx - half_w)
    } else {
        (cx - half_w, cx + half_w)
    };
    ov.draw_line(tail_x, cy - half_h, tip_x, cy, col, thickness);
    ov.draw_line(tip_x, cy, tail_x, cy + half_h, col, thickness);
}

fn draw_text_fit(
    ov: &Overlay,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    px_size: f32,
    col: [f32; 4],
    align: i32,
) {
    if text.is_empty() || w <= 2.0 {
        return;
    }
    let clean = sanitize_hud_text(text);
    let text = clean.as_ref();
    let scale = (px_size / 18.0).clamp(0.45, 4.0);
    let (mw, _mh) = ov.measure_text(text, scale);
    let fit_scale = if mw > w && mw > 0.0 {
        (scale * (w / mw)).max(0.42)
    } else {
        scale
    };
    let (_, fmh) = ov.measure_text(text, fit_scale);
    let ty = y + ((h - fmh) * 0.5).max(0.0);
    let tx = match align {
        1 => x + w * 0.5,
        2 => x + w,
        _ => x,
    };
    ov.push_clip(x, y, w, h);
    ov.draw_text(tx, ty, text, fit_scale, col, align);
    ov.pop_clip();
}

/// Blits a cross-platform software `draw::Canvas` to PengVIn's `Overlay`
/// (scaled cleanly to `(dw, dh)` so the GPU canvas always stays within
/// PengVIn's `MAX_CANVAS_DIM = 2048`), then renders its recorded `TextCmd`s
/// with PengVIn's native HUD font.
fn blit_canvas(
    ov: &Overlay,
    slot: &mut Option<(u32, i32, i32)>,
    canvas: &draw::Canvas,
    icons_raw: &[Cow<'static, [u8]>],
    icons_loaded: &mut [bool; COUNT],
    ox: f32,
    oy: f32,
    dw: f32,
    dh: f32,
    alpha: f32,
) {
    let (w, h) = (canvas.w, canvas.h);
    if w <= 0 || h <= 0 {
        return;
    }
    let id = match *slot {
        Some((id, cw, ch)) if cw == w && ch == h => id,
        prev => {
            if let Some((old, _, _)) = prev {
                unsafe { (ov.canvas_destroy)(ov.ctx, old) };
            }
            let new_id = unsafe { (ov.canvas_create)(ov.ctx, w as u32, h as u32) };
            if new_id == 0 {
                log(&format!("blit_canvas: canvas_create({w}x{h}) returned 0"));
                *slot = None;
                return;
            }
            *slot = Some((new_id, w, h));
            new_id
        }
    };
    let rgba = canvas.to_rgba();
    let stride = (w as u32) * 4;
    let ok = unsafe { (ov.canvas_update)(ov.ctx, id, rgba.as_ptr(), rgba.len(), stride) };
    if ok != 0 {
        unsafe {
            (ov.canvas_draw)(ov.ctx, id, ox, oy, dw, dh, 1.0, 1.0, 1.0, alpha);
        }
    }
    let sx = dw / w as f32;
    let sy = dh / h as f32;
    for cmd in &canvas.images {
        if cmd.id >= COUNT {
            continue;
        }
        let key = ICON_KEY_BASE + cmd.id as u64;
        if !icons_loaded[cmd.id] {
            if let Some(bytes) = icons_raw.get(cmd.id) {
                if ov.load_memory_image(key, bytes).is_some() {
                    icons_loaded[cmd.id] = true;
                } else {
                    continue;
                }
            } else {
                continue;
            }
        }
        let tint = if cmd.earned {
            [1.0, 1.0, 1.0, alpha]
        } else {
            [0.45, 0.45, 0.48, alpha]
        };
        ov.draw_memory_image(
            key,
            ox + cmd.x * sx,
            oy + cmd.y * sy,
            cmd.size * sx,
            cmd.size * sy,
            tint,
        );
    }
    for cmd in &canvas.texts {
        let align = if cmd.fmt & draw::DT_CENTER != 0 {
            1
        } else if cmd.fmt & draw::DT_RIGHT != 0 {
            2
        } else {
            0
        };
        let col = [
            cmd.color.r as f32 / 255.0,
            cmd.color.g as f32 / 255.0,
            cmd.color.b as f32 / 255.0,
            (cmd.color.a as f32 / 255.0) * alpha,
        ];
        draw_text_fit(
            ov,
            &cmd.text,
            ox + cmd.x * sx,
            oy + cmd.y * sy,
            cmd.w * sx,
            cmd.h * sy,
            cmd.size * sy,
            col,
            align,
        );
    }
}

fn render_shared_overlay(g: &mut AppState, ov: &Overlay) {
    let (sw, sh) = (ov.width, ov.height);
    let theme = g.themes.theme().clone();
    // Keep software canvas within PengVIn's MAX_CANVAS_DIM (2048).
    let max_dim = 1920.0f32;
    let downscale = (max_dim / sw.max(sh).max(1.0)).min(1.0);
    let (cw, ch) = ((sw * downscale).round().max(1.0), (sh * downscale).round().max(1.0));
    let (base, height) = drawer_geometry(cw, ch);
    let sc = base * g.prefs.scale_pct() as f32 / 100.0;

    if g.list_open {
        let canvas = if g.hub_open {
            // Use the redesigned 1920x1080 pause-hub layout (`native: true`).
            let geom = Geometry::for_session(cw, ch, true);
            let ps = g.prefs.effective_interface() == 3;
            let theme_pos = g.themes.position();
            let custom_theme = g.themes.name().is_some();
            draw::dashboard::render(
                &g.hub,
                &g.progress,
                &g.empty_icons,
                ps,
                geom,
                true,
                &g.prefs,
                g.controller_hint,
                &theme,
                sc,
                custom_theme,
                theme_pos,
            )
            .map(|c| (c, 0.0f32, 0.0f32, sw, sh))
        } else if g.settings_open {
            let row = ThemeRow {
                name: theme.name.as_str(),
                file: g.themes.name(),
                folder_error: g.theme_folder_error,
            };
            let cap = g.capture.map(|(_, _, k)| k);
            let p_cap = g.pad_capture.map(|(_, c)| c.pending);
            let dw = PANEL_W * sc / downscale;
            let ox = if g.prefs.right_side {
                (sw - dw).max(0.0)
            } else {
                0.0
            };
            draw::preferences(
                &g.prefs,
                g.settings_page,
                g.settings_row,
                sc,
                height,
                g.prefs_saved,
                cap,
                p_cap,
                g.capture_error,
                g.capture_settings,
                g.controller_hint,
                true,
                &theme,
                &row,
            )
            .map(|c| (c, ox, 0.0f32, dw, sh))
        } else {
            let dw = PANEL_W * sc / downscale;
            let ox = if g.prefs.right_side {
                (sw - dw).max(0.0)
            } else {
                0.0
            };
            draw::list_with_hint(
                &g.progress,
                &g.empty_icons,
                g.list_page,
                sc,
                height,
                g.controller_hint,
                &g.prefs,
                &theme,
            )
            .map(|c| (c, ox, 0.0f32, dw, sh))
        };
        if let Some((c, ox, oy, dw, dh)) = canvas {
            let mut slot = g.ui_canvas.take();
            blit_canvas(
                ov,
                &mut slot,
                &c,
                &g.icons_raw,
                &mut g.icons_loaded,
                ox,
                oy,
                dw,
                dh,
                1.0,
            );
            g.ui_canvas = slot;
        }
    }

    if let Some(ref t) = g.toast {
        let elapsed = t.started.elapsed().as_secs_f32();
        let total = TOAST_IN + t.hold + TOAST_OUT;
        if elapsed < total {
            let alpha = if elapsed < TOAST_IN {
                (elapsed / TOAST_IN).clamp(0.0, 1.0)
            } else if elapsed > TOAST_IN + t.hold {
                ((total - elapsed) / TOAST_OUT).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let ts = fit_scale(cw, ch, TOAST_W, TOAST_H);
            if let Some(c) = draw::toast_with_preview(t.id, None, ts, t.preview, &theme) {
                let (tw, th) = (c.w as f32 / downscale, c.h as f32 / downscale);
                let margin = 24.0 * ts / downscale;
                let (ox, oy) = match g.prefs.corner {
                    1 => (sw - tw - margin, sh - th - margin),
                    2 => (margin, sh - th - margin),
                    3 => (margin, margin),
                    4 => ((sw - tw) * 0.5, margin),
                    5 => ((sw - tw) * 0.5, sh - th - margin),
                    _ => (sw - tw - margin, margin),
                };
                let mut slot = g.toast_canvas.take();
                blit_canvas(
                    ov,
                    &mut slot,
                    &c,
                    &g.icons_raw,
                    &mut g.icons_loaded,
                    ox,
                    oy,
                    tw,
                    th,
                    alpha,
                );
                g.toast_canvas = slot;
            }
        }
    }
}

fn draw_toast(state: &mut AppState, ov: &Overlay) {
    let Some(t) = state.toast.as_ref() else {
        return;
    };
    let elapsed = t.started.elapsed().as_secs_f32();
    let linear = if elapsed < TOAST_IN {
        elapsed / TOAST_IN
    } else if elapsed < TOAST_IN + t.hold {
        1.0
    } else {
        1.0 - (elapsed - TOAST_IN - t.hold) / TOAST_OUT
    };
    let v = linear.clamp(0.0, 1.0);
    let a = v * v * (3.0 - 2.0 * v);
    if a <= 0.01 {
        return;
    }

    let id = t.id;
    let preview = t.preview;
    let style = t
        .variant
        .as_deref()
        .map(|var| {
            if var.starts_with("xbox-") {
                2
            } else if var.starts_with("ps4-") {
                3
            } else {
                4
            }
        })
        .unwrap_or(1);

    let (cw, ch) = (ov.width, ov.height);
    let s = fit_scale(cw, ch, TOAST_W, TOAST_H);
    let tw = TOAST_W * s;
    let th = TOAST_H * s;
    let margin = 24.0 * s;

    let panel_w = if state.list_open && !state.hub_open {
        let (base, _) = drawer_geometry(cw, ch);
        PANEL_W * base * state.prefs.scale_pct() as f32 / 100.0
    } else {
        0.0
    };
    let (ax0, ax1) = if state.prefs.right_side {
        (0.0, (cw - panel_w).max(0.0))
    } else {
        (panel_w, cw)
    };
    let corner = state.prefs.corner_for(style);
    let tx = match corner {
        settings::Corner::TopRight | settings::Corner::BottomRight => (ax1 - tw - margin).max(ax0),
        settings::Corner::TopCenter | settings::Corner::BottomCenter => {
            ax0 + ((ax1 - ax0 - tw) * 0.5).max(0.0)
        }
        settings::Corner::TopLeft | settings::Corner::BottomLeft => ax0 + margin,
    };
    let ty = match corner {
        settings::Corner::BottomRight
        | settings::Corner::BottomLeft
        | settings::Corner::BottomCenter => (ch - th - margin).max(0.0),
        _ => margin,
    };

    let theme = state.themes.theme().clone();
    let tt = &theme.toast;
    let (name, score, how) = locale::entry(id);
    let label = if preview {
        tr("Notification preview", "Notificação de teste")
    } else {
        locale::text(locale::Word::Unlocked)
    };

    fill_rect(ov, tx, ty, tw, th, tt.radius * s, &tt.background, a);
    ov.draw_outline(tx, ty, tw, th, rgba_f(tt.accent, a * 0.65), tt.radius * s, (1.5 * s).max(1.0));

    if let Some(key) = ensure_icon(state, ov, id) {
        ov.draw_memory_image(
            key,
            tx + 14.0 * s,
            ty + 17.0 * s,
            58.0 * s,
            58.0 * s,
            [1.0, 1.0, 1.0, a],
        );
    } else {
        ov.draw_circle(tx + 43.0 * s, ty + 46.0 * s, 24.0 * s, rgba_f(tt.accent, a), 0.0);
    }

    draw_text_fit(
        ov,
        label,
        tx + 84.0 * s,
        ty + 9.0 * s,
        252.0 * s,
        19.0 * s,
        12.0 * s,
        rgba_f(tt.label, a),
        0,
    );
    let points = format!("{score} G");
    draw_text_fit(
        ov,
        &points,
        tx + 341.0 * s,
        ty + 9.0 * s,
        65.0 * s,
        19.0 * s,
        13.0 * s,
        rgba_f(tt.score, a),
        2,
    );
    draw_text_fit(
        ov,
        &name,
        tx + 84.0 * s,
        ty + 29.0 * s,
        322.0 * s,
        25.0 * s,
        18.0 * s,
        rgba_f(tt.title, a),
        0,
    );
    draw_text_fit(
        ov,
        &how,
        tx + 84.0 * s,
        ty + 55.0 * s,
        322.0 * s,
        28.0 * s,
        12.0 * s,
        rgba_f(tt.text, a),
        0,
    );
}

fn ensure_trophy_canvas(state: &mut AppState, ov: &Overlay) -> Option<u32> {
    if let Some(id) = state.trophy_canvas {
        return (id != 0).then_some(id);
    }
    let id = unsafe { (ov.canvas_create)(ov.ctx, 96, 96) };
    if id == 0 {
        state.trophy_canvas = Some(0);
        return None;
    }
    let mask = &crate::draw::dashboard::ICON_MASKS
        [crate::draw::dashboard::TROPHY * 2 * 96 * 96..(crate::draw::dashboard::TROPHY * 2 + 1) * 96 * 96];
    let mut rgba = Vec::with_capacity(96 * 96 * 4);
    for &a in mask {
        rgba.extend_from_slice(&[255, 255, 255, a]);
    }
    let ok = unsafe { (ov.canvas_update)(ov.ctx, id, rgba.as_ptr(), rgba.len(), 96 * 4) };
    if ok != 0 {
        state.trophy_canvas = Some(id);
        Some(id)
    } else {
        unsafe { (ov.canvas_destroy)(ov.ctx, id) };
        state.trophy_canvas = Some(0);
        None
    }
}

fn draw_nav_strip(
    state: &mut AppState,
    ov: &Overlay,
    ox: f32,
    s: f32,
    controller: bool,
    prefs: &Preferences,
    active_tab: usize,
    theme: &Theme,
    alpha: f32,
) {
    let t = &theme.panel;
    let (_l, ll, _r, rl) = nav_items(prefs, controller);
    let (lw, rw) = nav_widths(prefs, controller);
    ov.draw_rect(
        ox + 16.0 * s,
        12.0 * s,
        lw * s,
        21.0 * s,
        rgba_f(t.keycap, alpha),
        3.0 * s,
    );
    draw_text_fit(
        ov,
        &ll,
        ox + 18.0 * s,
        12.0 * s,
        (lw - 4.0) * s,
        21.0 * s,
        10.0 * s,
        rgba_f(t.keycap_text, alpha),
        1,
    );
    let start = ox + (16.0 + lw + 5.0) * s;
    let trophy_id = ensure_trophy_canvas(state, ov);
    for i in 0..3 {
        let x = start + i as f32 * 47.0 * s;
        let active = i == active_tab;
        let (bg, fg) = if active {
            (t.tab_active, t.tab_active_text)
        } else {
            (t.tab, t.tab_text)
        };
        let col = rgba_f(fg, alpha);
        ov.draw_outline(x, 10.0 * s, 42.0 * s, 25.0 * s, rgba_f(t.tab_edge, alpha), 0.0, s.max(1.0));
        ov.draw_rect(x + s, 11.0 * s, 40.0 * s, 23.0 * s, rgba_f(bg, alpha), 0.0);
        match i {
            0 => {
                let sz = 21.0 * s;
                let tx = x + 21.0 * s - sz * 0.5;
                let ty = 22.5 * s - sz * 0.5;
                if let Some(cid) = trophy_id {
                    unsafe {
                        (ov.canvas_draw)(ov.ctx, cid, tx, ty, sz, sz, col[0], col[1], col[2], col[3]);
                    }
                } else {
                    ov.draw_circle(x + 21.0 * s, 22.5 * s, 6.0 * s, col, (1.5 * s).max(1.0));
                }
            }
            1 => {
                for dy in [0.0f32, 5.0, 10.0] {
                    ov.draw_rect(x + 12.0 * s, (16.5 + dy) * s, 3.0 * s, 2.0 * s, col, s);
                    ov.draw_rect(x + 18.0 * s, (16.5 + dy) * s, 12.0 * s, 2.0 * s, col, s);
                }
            }
            _ => {
                let (cx, cy) = (x + 21.0 * s, 22.5 * s);
                let r_ring = 4.6 * s;
                let r_in = 5.4 * s;
                let r_out = 7.4 * s;
                let stroke = (1.6 * s).max(1.2);
                ov.draw_circle(cx, cy, r_ring, col, stroke);
                for k in 0..8 {
                    let ang = k as f32 * std::f32::consts::FRAC_PI_4;
                    let (sin, cos) = ang.sin_cos();
                    ov.draw_line(
                        cx + cos * r_in,
                        cy + sin * r_in,
                        cx + cos * r_out,
                        cy + sin * r_out,
                        col,
                        stroke,
                    );
                }
            }
        }
    }
    let rx = start + 141.0 * s;
    ov.draw_rect(rx, 12.0 * s, rw * s, 21.0 * s, rgba_f(t.keycap, alpha), 3.0 * s);
    draw_text_fit(
        ov,
        &rl,
        rx + 2.0 * s,
        12.0 * s,
        (rw - 4.0) * s,
        21.0 * s,
        10.0 * s,
        rgba_f(t.keycap_text, alpha),
        1,
    );
}

fn draw_sidebar_list(state: &mut AppState, ov: &Overlay) {
    let (cw, ch) = (ov.width, ov.height);
    let (base, _) = drawer_geometry(cw, ch);
    let s = base * state.prefs.scale_pct() as f32 / 100.0;
    let pw = PANEL_W * s;
    let ox = if state.prefs.right_side { (cw - pw).max(0.0) } else { 0.0 };
    let alpha = state.prefs.opacity_pct() as f32 / 100.0;
    let theme = state.themes.theme().clone();
    let t = &theme.panel;

    fill_rect(ov, ox, 0.0, pw, ch, 0.0, &t.background, alpha);
    let edge_x = if state.prefs.right_side { ox } else { ox + (PANEL_W - 1.0) * s };
    ov.draw_rect(edge_x, 0.0, s.max(1.0), ch, rgba_f(t.edge, alpha), 0.0);

    let controller_hint = state.controller_hint;
    let prefs = state.prefs;
    draw_nav_strip(state, ov, ox, s, controller_hint, &prefs, 0, &theme, alpha);

    let ps = state.prefs.effective_interface() == 3;
    let (n, score) = state.progress.unlocked();
    let heading = if ps {
        new_text("Trophies", "Troféus")
    } else {
        locale::text(locale::Word::Title)
    };
    draw_text_fit(ov, heading, ox + 16.0 * s, 56.0 * s, 312.0 * s, 30.0 * s, 22.0 * s, rgba_f(t.title, alpha), 0);

    let summary = if ps {
        format!("{n} / {}", LIST.len())
    } else {
        format!("{score} / {} G · {n}/{}", crate::data::total_score(), LIST.len())
    };
    draw_text_fit(ov, &summary, ox + 16.0 * s, 96.0 * s, 312.0 * s, 22.0 * s, 13.0 * s, rgba_f(t.muted, alpha), 0);

    ov.draw_rect(ox + 16.0 * s, 140.0 * s, 312.0 * s, 3.0 * s, rgba_f(t.track, alpha), 1.5 * s);
    if n > 0 {
        ov.draw_rect(
            ox + 16.0 * s,
            140.0 * s,
            312.0 * s * n as f32 / LIST.len() as f32,
            3.0 * s,
            rgba_f(t.accent, alpha),
            1.5 * s,
        );
    }
    ov.draw_rect(ox + 124.0 * s, 150.0 * s, 204.0 * s, 26.0 * s, rgba_f(t.tab, alpha), 4.0 * s);
    let hub_btn = if state.controller_hint {
        if ps { tr("× · View all", "× · Ver todos") } else { tr("A · View all", "A · Ver todas") }
    } else {
        tr("Enter · View all", "Enter · Ver todas")
    };
    draw_text_fit(ov, hub_btn, ox + 130.0 * s, 151.0 * s, 192.0 * s, 24.0 * s, 12.0 * s, rgba_f(t.text, alpha), 1);

    let page = state.list_page.min(pages().saturating_sub(1));
    let row_top = 186.0;
    let row_h = 68.0;
    for slot in 0..PER_PAGE {
        let i = page * PER_PAGE + slot;
        if i >= LIST.len() {
            break;
        }
        let (name, pts, how) = locale::entry(i);
        let e = state.progress.items[i];
        let is_done = e.unlocked_at != 0;
        let y = (row_top + slot as f32 * row_h) * s;
        if y + row_h * s > ch - 46.0 * s {
            break;
        }
        let (ix, iy, sz) = (ox + 16.0 * s, y + 8.0 * s, 34.0 * s);
        if let Some(key) = ensure_icon(state, ov, i) {
            let tint = if is_done {
                [1.0, 1.0, 1.0, alpha]
            } else {
                [0.45, 0.45, 0.45, alpha * 0.65]
            };
            ov.draw_memory_image(key, ix, iy, sz, sz, tint);
        }
        if is_done {
            ov.draw_circle(ox + 47.0 * s, y + 40.0 * s, 5.5 * s, rgba_f(t.accent, alpha), 0.0);
        }
        draw_text_fit(ov, &name, ox + 62.0 * s, y + 4.0 * s, 210.0 * s, 21.0 * s, 14.0 * s, rgba_f(t.text, alpha), 0);
        let pts_str = if ps {
            grade_name(trophy_grade(pts)).to_owned()
        } else {
            format!("{pts} G")
        };
        let pts_col = if is_done { t.accent_text } else { t.muted };
        draw_text_fit(ov, &pts_str, ox + 275.0 * s, y + 4.0 * s, 53.0 * s, 21.0 * s, 12.0 * s, rgba_f(pts_col, alpha), 2);
        draw_text_fit(ov, &how, ox + 62.0 * s, y + 26.0 * s, 266.0 * s, 24.0 * s, 11.5 * s, rgba_f(t.muted, alpha), 0);

        let pct = if is_done { 100 } else { e.pct.min(100) };
        let bar_w = if pct > 0 && !is_done { 220.0 } else { 266.0 };
        ov.draw_rect(ox + 62.0 * s, y + 59.0 * s, bar_w * s, 2.0 * s, rgba_f(t.track, alpha), s);
        if pct > 0 {
            ov.draw_rect(ox + 62.0 * s, y + 59.0 * s, bar_w * s * pct as f32 / 100.0, 2.0 * s, rgba_f(t.accent, alpha), s);
        }
        if pct > 0 && !is_done {
            draw_text_fit(ov, &format!("{pct}%"), ox + 284.0 * s, y + 53.0 * s, 44.0 * s, 14.0 * s, 10.5 * s, rgba_f(t.muted, alpha), 2);
        }
    }

    let fy = ch - 42.0 * s;
    ov.draw_rect(ox + 16.0 * s, fy, 312.0 * s, s.max(1.0), rgba_f(t.divider, alpha), 0.0);
    draw_text_fit(
        ov,
        &format!("{} / {}", page + 1, pages()),
        ox + 16.0 * s,
        fy + 9.0 * s,
        312.0 * s,
        26.0 * s,
        14.0 * s,
        rgba_f(t.text, alpha),
        1,
    );
}

fn draw_sidebar_settings(state: &mut AppState, ov: &Overlay) {
    let (cw, ch) = (ov.width, ov.height);
    let (base, _) = drawer_geometry(cw, ch);
    let s = base * state.prefs.scale_pct() as f32 / 100.0;
    let pw = PANEL_W * s;
    let ox = if state.prefs.right_side { (cw - pw).max(0.0) } else { 0.0 };
    let alpha = state.prefs.opacity_pct() as f32 / 100.0;
    let theme = state.themes.theme().clone();
    let t = &theme.panel;

    fill_rect(ov, ox, 0.0, pw, ch, 0.0, &t.background, alpha);
    let edge_x = if state.prefs.right_side { ox } else { ox + (PANEL_W - 1.0) * s };
    ov.draw_rect(edge_x, 0.0, s.max(1.0), ch, rgba_f(t.edge, alpha), 0.0);
    let controller_hint = state.controller_hint;
    let prefs = state.prefs;
    draw_nav_strip(state, ov, ox, s, controller_hint, &prefs, 2, &theme, alpha);

    let page = state.settings_page;
    draw_text_fit(ov, settings::title(page), ox + 16.0 * s, 62.0 * s, 312.0 * s, 31.0 * s, 22.0 * s, rgba_f(t.title, alpha), 0);
    ov.draw_rect(ox + 16.0 * s, 108.0 * s, 312.0 * s, s.max(1.0), rgba_f(t.divider, alpha), 0.0);

    let p = state.prefs;
    let on = |b: bool| if b { tr("On", "Ativado") } else { tr("Off", "Desativado") };
    let reset = (tr("Reset to defaults", "Restaurar padrões"), String::new(), tr("Restore original settings", "Voltar aos valores originais").to_owned());
    let themes = ThemeRow {
        name: &theme.name,
        file: state.themes.name(),
        folder_error: state.theme_folder_error,
    };
    let entries: Vec<(&str, String, String)> = if page == settings::ROOT {
        vec![
            (tr("Controls", "Controles"), String::new(), tr("Overlay shortcuts and prompts", "Atalhos do painel e ícones").into()),
            (tr("Notifications", "Notificações"), String::new(), tr("Alerts, sound and position", "Alertas, som e posição").into()),
            (tr("Interface", "Interface"), String::new(), tr("Scale, opacity, side and theme", "Escala, opacidade, lado e tema").into()),
        ]
    } else {
        match page {
            1 => vec![
                (tr("Controller", "Controle"), button_label(p.controller, p.ps_icons()), String::new()),
                (tr("Keyboard", "Teclado"), settings::shortcut_name(p.shortcut), String::new()),
                (tr("Controller", "Controle"), button_label(p.achievements_pad, p.ps_icons()), String::new()),
                (tr("Keyboard", "Teclado"), settings::shortcut_name(p.achievements_key), String::new()),
                (tr("Controller", "Controle"), button_label(p.settings_pad, p.ps_icons()), String::new()),
                (tr("Keyboard", "Teclado"), settings::shortcut_name(p.settings_key), String::new()),
                (new_text("Controller icons", "Ícones do controle"), p.prompt_label().into(), new_text("Auto, Xbox or PlayStation", "Automático, Xbox ou PlayStation").into()),
                reset,
            ],
            2 => vec![
                (tr("Achievement alerts", "Alertas de conquista"), on(p.notifications).into(), tr("Show unlock notifications", "Exibir avisos ao desbloquear").into()),
                (tr("Notification sound", "Som de notificação"), on(p.sound).into(), tr("Play the achievement chime", "Reproduzir som de conquista").into()),
                (tr("Volume", "Volume"), format!("{}%", p.volume_pct()), tr("Notification audio", "Áudio das notificações").into()),
                (tr("Test notification", "Testar notificação"), String::new(), tr("Preview the current sound and alert", "Prévia do aviso e som atuais").into()),
                (tr("Notification position", "Posição da notificação"), p.position_label().into(), tr("Corner of the game window", "Canto da janela do jogo").into()),
                (tr("Notification duration", "Duração da notificação"), format!("{:.1} s", p.notification_seconds()), tr("Time on screen", "Tempo na tela").into()),
                (new_text("Notification style", "Estilo da notificação"), p.notification_label().into(), new_text("Console style for unlocks and previews", "Estilo para conquistas e prévias").into()),
                (new_text("Test variant", "Tipo de teste"), p.preview_label().into(), new_text("Select a native test animation", "Selecione uma animação nativa").into()),
                reset,
            ],
            _ => vec![
                (tr("Interface scale", "Escala da interface"), format!("{}%", p.scale_pct()), tr("Relative to the game window", "Relativa à janela do jogo").into()),
                (tr("Panel opacity", "Opacidade do painel"), format!("{}%", p.opacity_pct()), tr("Sidebar transparency", "Transparência da barra lateral").into()),
                (tr("Panel side", "Lado do painel"), if p.right_side { tr("Right", "Direita") } else { tr("Left", "Esquerda") }.into(), tr("Edge of the game window", "Borda da janela do jogo").into()),
                (tr("Theme", "Tema"), themes.name.to_owned(), themes.file.map(|n| format!("{n}.ini")).unwrap_or_else(|| tr("Built-in theme", "Tema padrão").into())),
                (tr("Open themes folder", "Abrir pasta themes"), String::new(), tr("Themes stored in data_dir/themes", "Temas em data_dir/themes").into()),
                (new_text("Interface style", "Estilo da interface"), p.interface_label().into(), new_text("Gamerscore or local trophies", "Gamerscore ou troféus locais").into()),
                reset,
            ],
        }
    };

    for (i, (name, value, desc)) in entries.iter().enumerate() {
        let y = settings::row_top(page, i) * s;
        let sel = i == state.settings_row;
        let (fg, muted) = if sel {
            (t.selection_text, t.selection_muted)
        } else {
            (t.text, t.muted)
        };
        let binding = page == 1 && i < 6;
        if binding {
            if i % 2 == 0 {
                let group = [
                    tr("Open / close overlay", "Abrir / fechar painel"),
                    tr("Go to achievements", "Acessar conquistas"),
                    tr("Go to settings", "Acessar configurações"),
                ][i / 2];
                draw_text_fit(ov, group, ox + 16.0 * s, y - 24.0 * s, 312.0 * s, 22.0 * s, 14.0 * s, rgba_f(t.text, alpha), 0);
            }
            if sel {
                fill_rect(ov, ox + 8.0 * s, y, 328.0 * s, 36.0 * s, t.selection_radius * s, &t.selection, alpha);
            }
            draw_text_fit(ov, name, ox + 22.0 * s, y + 5.0 * s, 103.0 * s, 26.0 * s, 13.0 * s, rgba_f(muted, alpha), 0);
            let target = i / 2 == state.capture_settings;
            let capturing = target && (if i % 2 == 0 { state.pad_capture.is_some() } else { state.capture.is_some() });
            let display = if !capturing {
                value.clone()
            } else if i % 2 == 0 {
                match state.pad_capture.map(|(_, c)| c.pending) {
                    Some(0) => tr("Press buttons...", "Pressione os botões...").into(),
                    Some(mask) => button_label(mask, p.ps_icons()),
                    None => value.clone(),
                }
            } else {
                match state.capture.map(|(_, _, pending)| pending) {
                    Some(Some(code)) => settings::shortcut_name(code),
                    Some(None) => tr("Press keys...", "Pressione as teclas...").into(),
                    None => value.clone(),
                }
            };
            draw_text_fit(ov, &display, ox + 126.0 * s, y + 5.0 * s, 174.0 * s, 26.0 * s, 12.5 * s, rgba_f(fg, alpha), 2);
            if i % 2 == 1 {
                ov.draw_rect(ox + 16.0 * s, y + 38.0 * s, 312.0 * s, s.max(1.0), rgba_f(t.divider, alpha), 0.0);
            }
            continue;
        }
        if sel {
            fill_rect(ov, ox + 8.0 * s, y, 328.0 * s, 62.0 * s, t.selection_radius * s, &t.selection, alpha);
        }
        draw_text_fit(ov, name, ox + 16.0 * s, y + 5.0 * s, 180.0 * s, 23.0 * s, 14.5 * s, rgba_f(fg, alpha), 0);
        if value.is_empty() {
            draw_chevron(
                ov,
                ox + 315.0 * s,
                y + 24.0 * s,
                3.5 * s,
                6.0 * s,
                true,
                rgba_f(muted, alpha),
                (1.6 * s).max(1.2),
            );
        } else {
            let ax = settings::value_arrow_x(page, i);
            let arrow_col = rgba_f(muted, alpha);
            let arrow_stroke = (1.5 * s).max(1.1);
            draw_chevron(
                ov,
                ox + (ax + 10.0) * s,
                y + 16.5 * s,
                2.8 * s,
                4.8 * s,
                false,
                arrow_col,
                arrow_stroke,
            );
            draw_text_fit(ov, value, ox + (ax + 20.0) * s, y + 5.0 * s, (285.0 - ax) * s, 23.0 * s, 13.5 * s, rgba_f(fg, alpha), 1);
            draw_chevron(
                ov,
                ox + 316.5 * s,
                y + 16.5 * s,
                2.8 * s,
                4.8 * s,
                true,
                arrow_col,
                arrow_stroke,
            );
        }
        draw_text_fit(ov, desc, ox + 16.0 * s, y + 31.0 * s, 312.0 * s, 28.0 * s, 11.5 * s, rgba_f(muted, alpha), 0);
        ov.draw_rect(ox + 16.0 * s, y + 62.0 * s, 312.0 * s, s.max(1.0), rgba_f(t.divider, alpha), 0.0);
    }
}

fn draw_hub(state: &mut AppState, ov: &Overlay) {
    let (cw, ch) = (ov.width, ov.height);
    let g = Geometry::new(cw, ch);
    let (base, _) = drawer_geometry(cw, ch);
    let nav_s = base * state.prefs.scale_pct() as f32 / 100.0;
    let alpha = state.prefs.opacity_pct() as f32 / 100.0;
    let theme = state.themes.theme().clone();
    let t = &theme.panel;

    fill_rect(ov, 0.0, 0.0, cw, ch, 0.0, &t.background, alpha);

    let ns = nav_scale_for(g, nav_s);
    let nx = nav_offset(g, ns);
    let controller_hint = state.controller_hint;
    let prefs = state.prefs;
    draw_nav_strip(state, ov, nx * ns, ns, controller_hint, &prefs, 1, &theme, alpha);

    let ps = state.prefs.effective_interface() == 3;
    let dy = if ps { 62.0 } else { 0.0 };
    let hx = |x: f32| g.x + x * g.s;
    let hy = |y: f32| g.y + y * g.s;
    let hs = |v: f32| v * g.s;

    draw_text_fit(ov, "Grand Theft Auto VI", hx(HUB_LEFT), hy(100.0), hs(700.0), hs(24.0), hs(13.0), rgba_f(t.muted, alpha), 0);
    draw_text_fit(ov, title(ps), hx(HUB_LEFT), hy(123.0), hs(830.0), hs(54.0), hs(34.0), rgba_f(t.title, alpha), 0);

    let (n, score) = state.progress.unlocked();
    let earned = n + usize::from(ps && n == LIST.len());
    let total = LIST.len() + usize::from(ps);
    let played = state.hub.playtime_display();

    if ps {
        draw_text_fit(ov, &format!("{earned} / {total}"), hx(HUB_LEFT), hy(199.0), hs(170.0), hs(31.0), hs(22.0), rgba_f(t.text, alpha), 0);
        draw_text_fit(ov, tr("Unlocked", "Desbloqueados"), hx(HUB_LEFT), hy(229.0), hs(170.0), hs(20.0), hs(12.0), rgba_f(t.muted, alpha), 0);
        if let Some(ref text) = played {
            draw_text_fit(ov, text, hx(HUB_LEFT + 190.0), hy(199.0), hs(160.0), hs(31.0), hs(22.0), rgba_f(t.text, alpha), 0);
            draw_text_fit(ov, tr("Time played", "Tempo jogado"), hx(HUB_LEFT + 190.0), hy(229.0), hs(160.0), hs(20.0), hs(12.0), rgba_f(t.muted, alpha), 0);
        }
    } else {
        draw_text_fit(ov, &format!("{score} / {}", crate::data::total_score()), hx(HUB_LEFT), hy(199.0), hs(165.0), hs(31.0), hs(22.0), rgba_f(t.text, alpha), 0);
        draw_text_fit(ov, "Gamerscore", hx(HUB_LEFT), hy(229.0), hs(165.0), hs(20.0), hs(12.0), rgba_f(t.muted, alpha), 0);
        draw_text_fit(ov, &format!("{n} / {}", LIST.len()), hx(HUB_LEFT + 176.0), hy(199.0), hs(155.0), hs(31.0), hs(22.0), rgba_f(t.text, alpha), 0);
        draw_text_fit(ov, tr("Unlocked", "Desbloqueadas"), hx(HUB_LEFT + 176.0), hy(229.0), hs(155.0), hs(20.0), hs(12.0), rgba_f(t.muted, alpha), 0);
        if let Some(ref text) = played {
            draw_text_fit(ov, text, hx(HUB_LEFT + 344.0), hy(199.0), hs(160.0), hs(31.0), hs(22.0), rgba_f(t.text, alpha), 0);
            draw_text_fit(ov, tr("Time played", "Tempo jogado"), hx(HUB_LEFT + 344.0), hy(229.0), hs(160.0), hs(20.0), hs(12.0), rgba_f(t.muted, alpha), 0);
        }
    }

    let fraction = earned as f32 / total as f32;
    ov.draw_rect(hx(HUB_LEFT), hy(275.0 + dy), hs(824.0), hs(4.0), rgba_f(t.track, alpha), hs(2.0));
    if earned > 0 {
        ov.draw_rect(hx(HUB_LEFT), hy(275.0 + dy), hs(824.0 * fraction), hs(4.0), rgba_f(t.accent, alpha), hs(2.0));
    }
    draw_text_fit(ov, &format!("{:.0}%", fraction * 100.0), hx(940.0), hy(262.0 + dy), hs(48.0), hs(30.0), hs(13.0), rgba_f(t.accent, alpha), 2);

    // Filter tabs & search/sort
    let tabs = [
        (Filter::All, 100.0, 58.0, if ps { tr("All", "Todos") } else { tr("All", "Todas") }),
        (Filter::Done, 166.0, 126.0, if ps { tr("Unlocked", "Desbloqueados") } else { tr("Unlocked", "Desbloqueadas") }),
        (Filter::Locked, 300.0, 113.0, if ps { tr("Locked", "Bloqueados") } else { tr("Locked", "Bloqueadas") }),
        (Filter::Pinned, 421.0, 104.0, if ps { tr("Pinned", "Fixados") } else { tr("Pinned", "Fixadas") }),
    ];
    for (f, x, w, l) in tabs {
        let active = state.hub.filter == f;
        draw_text_fit(ov, l, hx(x), hy(318.0 + dy), hs(w), hs(50.0), hs(14.0), rgba_f(if active { t.text } else { t.muted }, alpha), 0);
        if active {
            ov.draw_rect(hx(x), hy(367.0 + dy), hs(w * 0.6), hs(2.0), rgba_f(t.accent, alpha), 0.0);
        }
    }

    ov.draw_rect(hx(991.0), hy(322.0 + dy), hs(211.0), hs(34.0), rgba_f(t.tab, alpha), hs(4.0));
    let q = if state.hub.query.is_empty() {
        if ps { tr("Search trophy", "Buscar troféu") } else { tr("Search achievement", "Buscar conquista") }.to_owned()
    } else {
        state.hub.query.clone()
    };
    draw_text_fit(ov, &format!("{}{}", q, if state.hub.editing { " |" } else { "" }), hx(1001.0), hy(323.0 + dy), hs(192.0), hs(32.0), hs(12.0), rgba_f(if state.hub.editing { t.accent } else { t.muted }, alpha), 0);

    ov.draw_rect(hx(1212.0), hy(322.0 + dy), hs(128.0), hs(34.0), rgba_f(t.tab, alpha), hs(4.0));
    let order = match state.hub.sort {
        Sort::Game => tr("Game order", "Ordem do jogo"),
        Sort::Name => tr("Name (A-Z)", "Nome (A-Z)"),
        Sort::Score => if ps { tr("Trophy type", "Tipo de troféu") } else { "Gamerscore" },
    };
    draw_text_fit(ov, order, hx(1220.0), hy(323.0 + dy), hs(112.0), hs(32.0), hs(12.0), rgba_f(t.muted, alpha), 0);
    ov.draw_rect(hx(HUB_LEFT), hy(368.0 + dy), hs(1240.0), hs(1.0).max(1.0), rgba_f(t.divider, alpha), 0.0);

    let top = state.hub.row_top(ps);
    let items = state.hub.items(&state.progress, ps);
    let per = state.hub.per_page(ps);
    let pages_n = items.len().div_ceil(per).max(1);
    let page = state.hub.page.min(pages_n - 1);
    let sel = state.hub.selected.min(items.len().saturating_sub(page * per).min(per).saturating_sub(1));

    for (slot, &id) in items.iter().skip(page * per).take(per).enumerate() {
        let y = top + slot as f32 * 78.0;
        let earned_row = done(&state.progress, id);
        let (n_str, pts, d_str) = details(id);
        let selected = slot == sel && state.hub.focus == Focus::Rows;
        if selected {
            fill_rect(ov, hx(HUB_LEFT), hy(y), hs(1240.0), hs(77.0), hs(t.selection_radius), &t.selection, alpha);
        }
        let row_fg = if selected { t.selection_text } else { t.text };
        let row_muted = if selected { t.selection_muted } else { t.muted };
        if id < COUNT {
            if let Some(key) = ensure_icon(state, ov, id) {
                let tint = if earned_row { [1.0, 1.0, 1.0, alpha] } else { [0.45, 0.45, 0.45, alpha * 0.65] };
                ov.draw_memory_image(key, hx(HUB_LEFT + 4.0), hy(y + 15.0), hs(48.0), hs(48.0), tint);
            }
        }
        draw_text_fit(ov, &n_str, hx(HUB_LEFT + 66.0), hy(y + 13.0), hs(850.0), hs(22.0), hs(15.0), rgba_f(row_fg, alpha), 0);
        draw_text_fit(ov, &d_str, hx(HUB_LEFT + 66.0), hy(y + 37.0), hs(850.0), hs(22.0), hs(13.0), rgba_f(row_muted, alpha), 0);
        let status = if earned_row {
            if ps { tr("Unlocked", "Desbloqueado") } else { tr("Unlocked", "Desbloqueada") }
        } else if ps {
            tr("Locked", "Bloqueado")
        } else {
            tr("Locked", "Bloqueada")
        };
        let status_col = if earned_row { t.accent_text } else { row_muted };
        draw_text_fit(ov, status, hx(1080.0), hy(y + 16.0), hs(120.0), hs(22.0), hs(12.0), rgba_f(status_col, alpha), 0);
        if earned_row {
            draw_text_fit(ov, &date_utc(observed(&state.progress, id)), hx(1080.0), hy(y + 42.0), hs(133.0), hs(16.0), hs(10.0), rgba_f(row_muted, alpha), 0);
        }
        let pts_label = if ps { grade_name(grade(id)).to_owned() } else { format!("{pts} G") };
        draw_text_fit(ov, &pts_label, hx(1220.0), hy(y + 24.0), hs(80.0), hs(28.0), hs(13.0), rgba_f(if earned_row { t.accent_text } else { row_muted }, alpha), 2);
        if state.hub.pins.contains(&id) {
            ov.draw_circle(hx(1312.0), hy(y + 38.0), hs(5.0), rgba_f(t.accent, alpha), 0.0);
        }
        ov.draw_rect(hx(HUB_LEFT), hy(y + 77.0), hs(1240.0), hs(1.0).max(1.0), rgba_f(t.divider, alpha), 0.0);
    }

    draw_text_fit(ov, &format!("{} / {}", page + 1, pages_n), hx(660.0), hy(1020.0), hs(120.0), hs(40.0), hs(13.0), rgba_f(t.text, alpha), 1);

    if !state.hub.editing {
        let f_rect = match state.hub.focus {
            Focus::Toolbar(i) => Some(toolbar_rect(i, ps)),
            Focus::Pinned(i) => Some((HUB_LEFT + i as f32 * 626.0, 425.0 + dy, 614.0, 76.0)),
            Focus::Footer(_) => Some((660.0, 1025.0, 120.0, 30.0)),
            Focus::Rows => None,
        };
        if let Some((rx, ry, rw, rh)) = f_rect {
            ov.draw_outline(hx(rx), hy(ry), hs(rw), hs(rh), rgba_f(t.accent, alpha), hs(4.0), hs(2.0).max(1.0));
        }
    } else {
        draw_hub_keyboard(state, ov, g, t, ps, alpha);
    }
}

fn draw_hub_keyboard(state: &AppState, ov: &Overlay, g: Geometry, t: &crate::theme::Panel, ps: bool, alpha: f32) {
    let hx = |x: f32| g.x + x * g.s;
    let hy = |y: f32| g.y + y * g.s;
    let hs = |v: f32| v * g.s;
    ov.draw_rect(0.0, 0.0, ov.width, ov.height, [0.0, 0.0, 0.0, 0.57 * alpha], 0.0);
    let style = state.hub.keyboard_style;
    let f = keyboard_frame(style);
    let pal = keyboard_palette(t);
    ov.draw_rect(hx(f.x), hy(f.y), hs(f.w), hs(f.h), rgba_f(pal.surface, alpha), hs(f.r));
    ov.draw_outline(hx(f.x), hy(f.y), hs(f.w), hs(f.h), rgba_f(pal.edge, alpha), hs(f.r), hs(1.5).max(1.0));
    let k_title = if ps { tr("Search trophies", "Buscar troféus") } else { tr("Search achievements", "Buscar conquistas") };
    draw_text_fit(ov, k_title, hx(f.x + 22.0), hy(f.y + 11.0), hs(f.w - 44.0), hs(29.0), hs(19.0), rgba_f(key_readable(pal.surface, t.title), alpha), 0);
    let field_y = f.y + 50.0;
    let field_w = f.w - 44.0;
    let fr = if style == KeyboardStyle::Ps4 { 1.0 } else { 7.0 };
    ov.draw_rect(hx(f.x + 22.0), hy(field_y), hs(field_w), hs(46.0), rgba_f(pal.field, alpha), hs(fr));
    ov.draw_outline(hx(f.x + 22.0), hy(field_y), hs(field_w), hs(46.0), rgba_f(pal.edge, alpha), hs(fr), 1.0);
    let at = state.hub.cursor_byte();
    let shown = format!("{}|{}", &state.hub.query[..at], &state.hub.query[at..]);
    draw_text_fit(ov, &shown, hx(f.x + 37.0), hy(field_y), hs(field_w - 30.0), hs(46.0), hs(18.0), rgba_f(key_readable(pal.field, pal.fg), alpha), 0);

    for (i, slot) in state.hub.slots().iter().enumerate() {
        let selected = i == state.hub.keyboard_sel;
        let special = !matches!(slot.key, crate::draw::dashboard::Key::Char(_));
        let active_mode = matches!(slot.key, crate::draw::dashboard::Key::Shift) && state.hub.key_shift
            || matches!(slot.key, crate::draw::dashboard::Key::Symbols) && state.hub.key_symbols
            || matches!(slot.key, crate::draw::dashboard::Key::Accent) && state.hub.key_accents;
        let fill = keyboard_key_fill(&pal, special, selected, active_mode);
        let fg = key_readable(fill, pal.fg);
        let border = if selected { keyboard_focus_edge(&pal, fill) } else { pal.edge };
        let radius = match style { KeyboardStyle::Xbox => 7.0, KeyboardStyle::Ps4 => 2.0, KeyboardStyle::Ps5 => 11.0 };
        ov.draw_rect(hx(slot.x), hy(slot.y), hs(slot.w), hs(slot.h), rgba_f(fill, alpha), hs(radius));
        ov.draw_outline(hx(slot.x), hy(slot.y), hs(slot.w), hs(slot.h), rgba_f(border, alpha), hs(radius), if selected { hs(2.0).max(1.5) } else { 1.0 });
        let lbl = key_label(slot.key, state.hub.key_shift, state.hub.key_symbols, state.hub.key_accents);
        draw_text_fit(ov, &lbl, hx(slot.x + 3.0), hy(slot.y), hs(slot.w - 6.0), hs(slot.h), hs(if special { 13.0 } else { 19.0 }), rgba_f(fg, alpha), 1);
    }
    let (sel_btn, cancel_btn) = footer_buttons(style);
    let fy = f.y + f.h - 36.0;
    draw_text_fit(
        ov,
        &format!("{sel_btn} {}   {cancel_btn} {}", tr("Select", "Selecionar"), tr("Cancel", "Cancelar")),
        hx(f.x + 24.0),
        hy(fy),
        hs(f.w - 48.0),
        hs(24.0),
        hs(13.0),
        rgba_f(pal.muted, alpha),
        0,
    );
}

// --- PengVIn ABI v1.6 Callbacks ---

unsafe extern "C" fn on_action_toggle_cb(_user: usize, _id: u32) {
    TOGGLE_REQUESTED.store(true, Ordering::Release);
}

unsafe extern "C" fn on_config_notifications_cb(_user: usize, _id: u32, value: bool) {
    if let Some(app) = APP.get() {
        if let Ok(mut g) = app.lock() {
            if g.prefs.notifications != value {
                g.prefs.notifications = value;
                let _ = g.prefs.save();
            }
        }
    }
}

unsafe extern "C" fn on_config_sound_cb(_user: usize, _id: u32, value: bool) {
    if let Some(app) = APP.get() {
        if let Ok(mut g) = app.lock() {
            if g.prefs.sound != value {
                g.prefs.sound = value;
                let _ = g.prefs.save();
            }
        }
    }
}

unsafe extern "C" fn on_key_cb(
    _user: usize,
    vk: u8,
    down: bool,
    _repeats: u16,
    modifiers: u8,
) -> bool {
    let Some(app) = APP.get() else {
        return false;
    };
    let Ok(mut g) = app.lock() else {
        return false;
    };
    g.held_vks[vk as usize] = down;

    // Capture Enter on the verified Achievements pause-menu row, held until release.
    if vk == 0x0D {
        if !down {
            g.confirm_key_hold = false;
        } else if g.confirm_key_hold {
            return true;
        } else if !g.list_open
            && g.release_deadline.is_none()
            && pause_lifecycle::confirm_native_input(3, "pengvin_enter", true)
        {
            g.confirm_key_hold = true;
            return true;
        }
    }

    // Layout-aware text typing for the Hub search bar via ABI v1.6 KeyboardApi.
    if down && g.list_open && g.hub_open && g.hub.editing {
        let ps = g.prefs.effective_interface() == 3;
        if vk == 0x08 {
            let AppState {
                ref mut hub,
                ref progress,
                ..
            } = *g;
            let _ = hub.action(Action::Filter, progress, ps, true);
        } else if let Some(h) = HOST.get().filter(|h| h.has_keyboard()) {
            let typed = h.keyboard.key_text(vk, modifiers);
            let AppState {
                ref mut hub,
                ref progress,
                ..
            } = *g;
            for ch in typed.chars() {
                if !ch.is_control() && hub.query.chars().count() < 80 {
                    let at = hub.cursor_byte();
                    hub.query.insert(at, ch);
                    let _ = hub.action(Action::CursorRight, progress, ps, true);
                }
            }
        }
    }

    let mut active = Vec::with_capacity(16);
    for (i, &held) in g.held_vks.iter().enumerate() {
        if held {
            active.push(i as u8);
        }
    }
    g.on_keys(&active);
    g.list_open || g.capture.is_some() || g.pad_capture.is_some()
}

unsafe extern "C" fn on_gamepad_cb(
    _user: usize,
    slot: u32,
    connected: bool,
    pad: *mut Pad,
) -> u32 {
    if pad.is_null() {
        return 0;
    }
    APP.get()
        .and_then(|a| a.lock().ok())
        .map_or(0, |mut g| g.on_gamepad(slot, connected, *pad))
}

unsafe extern "C" fn on_mouse_cb(
    _user: usize,
    buttons: u8,
    dx: i32,
    dy: i32,
    wheel: i32,
) -> bool {
    APP.get()
        .and_then(|a| a.lock().ok())
        .is_some_and(|mut g| g.on_mouse(buttons, dx, dy, wheel))
}

unsafe extern "C" fn on_tick_cb(_user: usize, _frame: u32, _elapsed: f64, _player: bool) {
    let (Some(h), Some(app)) = (HOST.get(), APP.get()) else {
        return;
    };
    if let Ok(mut g) = app.lock() {
        g.tick(h);
    }
}

unsafe extern "C" fn on_overlay_cb(_user: usize, ov: *const Overlay) {
    let Some(app) = APP.get() else {
        return;
    };
    if ov.is_null() {
        return;
    }
    let ov = &*ov;
    if let Ok(mut g) = app.lock() {
        g.last_screen = (ov.width, ov.height);
        render_shared_overlay(&mut g, ov);
    }
}

unsafe extern "C" fn on_shutdown_cb(_user: usize) {
    SHUTTING_DOWN.store(true, Ordering::Release);
    send_audio(AudioCmd::Stop);
    if let Some(app) = APP.get() {
        if let Ok(mut g) = app.lock() {
            if g.save_pending {
                g.save_progress_now();
            }
            let _ = g.prefs.save();
        }
    }
}

/// PengVIn native mod ABI v1.6 entry point (`pengvin_mod_entry`).
#[no_mangle]
pub unsafe extern "C" fn pengvin_mod_entry(
    host: *const HostApi,
    callbacks: *mut ModCallbacks,
) -> bool {
    if host.is_null() || callbacks.is_null() {
        return false;
    }
    let host = &*host;
    if host.abi_version != ABI_VERSION || (host.size as usize) < 704 {
        let msg = format!(
            "[meritline] unsupported host ABI: version={} size={} (need version={} size>=704)",
            host.abi_version, host.size, ABI_VERSION
        );
        host.log_info(&msg);
        return false;
    }

    let host_raw = host;
    let mut host_uninit = std::mem::MaybeUninit::<HostApi>::zeroed();
    let copy_len = (host_raw.size as usize).min(std::mem::size_of::<HostApi>());
    std::ptr::copy_nonoverlapping(
        host_raw as *const HostApi as *const u8,
        host_uninit.as_mut_ptr() as *mut u8,
        copy_len,
    );
    let host_copy = host_uninit.assume_init();
    let host = &host_copy;

    let data_dir_str = host.data_dir.as_str();
    if !data_dir_str.is_empty() {
        let dir = PathBuf::from(data_dir_str);
        settings::set_ini_path(dir.join("achievements.ini"));
        state::set_data_dir(dir);
    }

    let dir = state::dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut g) = LOG.lock() {
        *g = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("achievements.log"))
            .ok();
    }

    let _ = HOST.set(host_copy);
    crate::draw::dashboard::native_playtime::set_host(
        host.title_base,
        host.title_image_size,
        host_read_bytes,
    );

    let (tx, rx) = mpsc::channel();
    let _ = TX.set(Mutex::new(tx));

    let (atx, arx) = mpsc::channel();
    let _ = AUDIO_TX.set(Mutex::new(atx));
    let h_audio = *host;
    let _ = std::thread::Builder::new()
        .name("meritline-audio".into())
        .spawn(move || audio_worker(h_audio, arx));

    let app_state = AppState::new(rx);
    let default_notif = app_state.prefs.notifications;
    let default_sound = app_state.prefs.sound;
    let _ = APP.set(Mutex::new(app_state));

    // Register ABI v1.6 host-managed hotkey action.
    let toggle_desc = ActionDesc {
        size: std::mem::size_of::<ActionDesc>() as u32,
        id: Utf8::new("toggle_hub"),
        label: Utf8::new("Toggle Meritline"),
        description: Utf8::new("Open or close the Meritline achievements overlay."),
        default_key: KeyChord {
            vk: 0x77, // F8
            modifiers: crate::pengvin_abi::MOD_CTRL | crate::pengvin_abi::MOD_SHIFT,
        },
        consume: true,
        default_pad: PadChord { buttons: 0 },
        callback: Some(on_action_toggle_cb),
        user: 0,
    };
    let _ = (host.actions.register)(host.actions.ctx, &toggle_desc);

    // Register ABI v1.6 Mod Menu settings.
    let _ = (host.config.register_bool)(
        host.config.ctx,
        Utf8::new("notifications"),
        Utf8::new("Achievement Toasts"),
        Utf8::new("Show unlock notification toasts in-game."),
        default_notif,
        Some(on_config_notifications_cb),
        0,
    );
    let _ = (host.config.register_bool)(
        host.config.ctx,
        Utf8::new("sound"),
        Utf8::new("Unlock Sound"),
        Utf8::new("Play sound effects when unlocking achievements."),
        default_sound,
        Some(on_config_sound_cb),
        0,
    );

    let h_hooks = *host;
    let _ = std::thread::Builder::new()
        .name("meritline-hooks".into())
        .spawn(move || install_hooks_worker(h_hooks));
    let _ = std::thread::Builder::new()
        .name("meritline-pause".into())
        .spawn(|| unsafe { pause_lifecycle::run() });

    let cb = &mut *callbacks;
    cb.tick = Some(on_tick_cb);
    cb.overlay = Some(on_overlay_cb);
    cb.on_key = Some(on_key_cb);
    cb.on_mouse = Some(on_mouse_cb);
    cb.on_gamepad = Some(on_gamepad_cb);
    cb.shutdown = Some(on_shutdown_cb);

    log(&format!(
        "pengvin_mod_entry initialized (ABI v{}, host_size={}, expected_v16={}, data_dir={})",
        host.abi_version,
        host.size,
        std::mem::size_of::<HostApi>(),
        dir.display()
    ));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pengvin_abi::{PAD_DOWN, PAD_RIGHT_SHOULDER};

    fn test_app() -> AppState {
        let (_tx, rx) = mpsc::channel();
        let mut app = AppState::new(rx);
        app.prefs = Preferences::default();
        app
    }

    #[test]
    fn multi_slot_gamepad_does_not_retrigger_held_buttons() {
        let mut app = test_app();
        app.list_open = true;

        // Frame 1: slot 0 presses D-Pad Down -> page advances 0 -> 1; slot 1 is idle/disconnected.
        let down_pad = Pad { buttons: PAD_DOWN, ..Pad::default() };
        let idle_pad = Pad::default();
        assert_eq!(app.on_gamepad(0, true, down_pad), u32::MAX);
        assert_eq!(app.list_page, 1);
        assert_eq!(app.on_gamepad(1, true, idle_pad), u32::MAX);
        assert_eq!(app.on_gamepad(2, false, idle_pad), u32::MAX);
        assert_eq!(app.list_page, 1);

        // Frame 2-4: slot 0 continues holding D-Pad Down while slot 1 stays idle.
        for _ in 0..3 {
            app.on_gamepad(0, true, down_pad);
            app.on_gamepad(1, true, idle_pad);
            assert_eq!(app.list_page, 1);
        }

        // Disconnecting slot 0 resets its prev state without affecting list_open.
        assert_eq!(app.on_gamepad(0, false, idle_pad), u32::MAX);
        assert!(!app.prev_pads.contains_key(&0));
    }

    #[test]
    fn lb_rb_chord_guards_against_staggered_release_tab_switch() {
        let mut app = test_app();
        app.list_open = true;
        app.chord_guard.insert(0, 0x0300);

        // Release LB one frame before RB while chord_guard is still active:
        // should NOT switch tabs to Settings.
        let rb_only = Pad { buttons: PAD_RIGHT_SHOULDER, ..Pad::default() };
        app.on_gamepad(0, true, rb_only);
        assert!(!app.settings_open);

        // Release both bumpers -> chord_guard clears.
        app.on_gamepad(0, true, Pad::default());
        assert!(!app.chord_guard.contains_key(&0));

        // Now a fresh RB press switches to Hub (Next from 0 is 1).
        app.on_gamepad(0, true, rb_only);
        assert!(app.hub_open);
    }

    #[test]
    fn passive_mouse_motion_does_not_clear_controller_hint() {
        let mut app = test_app();
        app.list_open = true;
        app.on_gamepad(0, true, Pad { buttons: PAD_DOWN, ..Pad::default() });
        assert!(app.controller_hint);

        // Passive mouse movement (no button click, no wheel) must keep controller_hint = true.
        assert!(app.on_mouse(0, 12, -8, 0));
        assert!(app.controller_hint);

        // An actual mouse wheel or click switches back to keyboard/mouse hints.
        assert!(app.on_mouse(0, 0, 0, 1));
        assert!(!app.controller_hint);
    }

    #[test]
    fn sanitize_hud_text_replaces_missing_pengvin_atlas_glyphs() {
        assert!(matches!(sanitize_hud_text("LB + RB · 100% × 2"), Cow::Borrowed(_)));
        assert_eq!(sanitize_hud_text("D-Pad ↑ + D-Pad ←"), "D-Pad Up + D-Pad Left");
        assert_eq!(sanitize_hud_text("✕ ○ □ △"), "× O Square Triangle");
        assert_eq!(sanitize_hud_text("‹ 100% › │ ⌄"), "< 100% > | v");
        assert_eq!(sanitize_hud_text("“Quote”… — ok"), "\"Quote\"... – ok");
    }
}
