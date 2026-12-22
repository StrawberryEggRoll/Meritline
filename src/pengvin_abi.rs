//! Native PengVIn mod ABI v1.6 (`pengvin_mod_entry`) C-ABI definitions.
//! Matches `crates/pengvin-mod/src/*.rs` in PengVIn (`unstable`)
//! with zero external crate dependencies.

#![allow(dead_code)]

use std::mem::{align_of, offset_of, size_of};

pub const ABI_VERSION: u32 = 1;
pub const ABI_MINOR: u32 = 6;

pub const BLOCK_KEYBOARD: u32 = 1 << 0;
pub const BLOCK_PAD_NAV: u32 = 1 << 1;
pub const BLOCK_ALL_PAD: u32 = 1 << 2;
pub const BLOCK_MOUSE: u32 = 1 << 3;

pub const MOD_CTRL: u8 = 1 << 0;
pub const MOD_SHIFT: u8 = 1 << 1;
pub const MOD_ALT: u8 = 1 << 2;

pub const PAD_MENU: u32 = 1 << 0;
pub const PAD_VIEW: u32 = 1 << 1;
pub const PAD_A: u32 = 1 << 2;
pub const PAD_B: u32 = 1 << 3;
pub const PAD_X: u32 = 1 << 4;
pub const PAD_Y: u32 = 1 << 5;
pub const PAD_DPAD_UP: u32 = 1 << 6;
pub const PAD_DPAD_DOWN: u32 = 1 << 7;
pub const PAD_DPAD_LEFT: u32 = 1 << 8;
pub const PAD_DPAD_RIGHT: u32 = 1 << 9;
pub const PAD_LEFT_SHOULDER: u32 = 1 << 10;
pub const PAD_RIGHT_SHOULDER: u32 = 1 << 11;
pub const PAD_LEFT_THUMB: u32 = 1 << 12;
pub const PAD_RIGHT_THUMB: u32 = 1 << 13;

// Keep aliases used by existing unit tests.
pub const PAD_UP: u32 = PAD_DPAD_UP;
pub const PAD_DOWN: u32 = PAD_DPAD_DOWN;
pub const PAD_LEFT: u32 = PAD_DPAD_LEFT;
pub const PAD_RIGHT: u32 = PAD_DPAD_RIGHT;
pub const PAD_LEFT_STICK: u32 = PAD_LEFT_THUMB;

pub const PAD_EXTRA_GUIDE: u32 = 1 << 0;
pub const PAD_EXTRA_TOUCHPAD: u32 = 1 << 1;
pub const PAD_EXTRA_CREATE: u32 = 1 << 2;

pub const PAUSE_ROW_TITLE: u32 = 0;
pub const PAUSE_ROW_HOST: u32 = 1;
pub const PAUSE_ROW_THIS: u32 = 2;
pub const PAUSE_ROW_OTHER: u32 = 3;

pub const HOOK_OK: u32 = 0;
pub const HOOK_INVALID: u32 = 1;
pub const HOOK_BYTES_DIFFER: u32 = 2;
pub const HOOK_UNSUPPORTED: u32 = 3;
pub const HOOK_NO_MEMORY: u32 = 4;
pub const HOOK_BUSY: u32 = 5;
pub const HOOK_TAKEN: u32 = 6;
pub const HOOK_NOT_FOUND: u32 = 7;

pub const CODE_OK: u32 = 0;
pub const CODE_INVALID: u32 = 1;
pub const CODE_MISMATCH: u32 = 2;
pub const CODE_BUSY: u32 = 3;
pub const CODE_FAILED: u32 = 4;

pub const SAVE_BLOB_MOST: u32 = 65536;
pub const SAVE_ABSENT: i64 = -1;
pub const SAVE_FAILED: i64 = -2;

pub const LOG_DEBUG: u8 = 0;
pub const LOG_INFO: u8 = 1;
pub const LOG_WARN: u8 = 2;
pub const LOG_ERROR: u8 = 3;

/// Borrowed UTF-8 byte view across the C ABI. No trailing NUL is required.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Utf8 {
    pub data: *const u8,
    pub len: usize,
}

impl Utf8 {
    pub const fn empty() -> Self {
        Self {
            data: std::ptr::null(),
            len: 0,
        }
    }

    pub const fn new(text: &str) -> Self {
        Self {
            data: text.as_ptr(),
            len: text.len(),
        }
    }

    /// # Safety
    /// Caller must ensure `data` is valid for `len` bytes for the returned lifetime.
    pub unsafe fn as_str<'a>(&self) -> &'a str {
        if self.data.is_null() || self.len == 0 {
            return "";
        }
        let bytes = std::slice::from_raw_parts(self.data, self.len);
        std::str::from_utf8(bytes).unwrap_or("")
    }
}

pub type ActionId = u32;
pub type ActionFn = unsafe extern "C" fn(user: usize, id: ActionId);

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct KeyChord {
    pub vk: u8,
    pub modifiers: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PadChord {
    pub buttons: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ActionDesc {
    pub size: u32,
    pub id: Utf8,
    pub label: Utf8,
    pub description: Utf8,
    pub default_key: KeyChord,
    pub consume: bool,
    pub default_pad: PadChord,
    pub callback: Option<ActionFn>,
    pub user: usize,
}

impl Default for ActionDesc {
    fn default() -> Self {
        Self {
            size: size_of::<Self>() as u32,
            id: Utf8::empty(),
            label: Utf8::empty(),
            description: Utf8::empty(),
            default_key: KeyChord::default(),
            consume: true,
            default_pad: PadChord::default(),
            callback: None,
            user: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ActionsApi {
    pub ctx: usize,
    pub register: unsafe extern "C" fn(ctx: usize, desc: *const ActionDesc) -> ActionId,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ActionsExtApi {
    pub ctx: usize,
    pub is_down: unsafe extern "C" fn(ctx: usize, id: ActionId) -> bool,
    pub get_binding: unsafe extern "C" fn(
        ctx: usize,
        id: ActionId,
        out_key: *mut KeyChord,
        out_pad: *mut PadChord,
    ) -> bool,
    pub format_binding:
        unsafe extern "C" fn(ctx: usize, id: ActionId, buf: *mut u8, cap: usize) -> usize,
}

pub type ConfigId = u32;
pub type ConfigBoolFn = unsafe extern "C" fn(user: usize, id: ConfigId, value: bool);
pub type ConfigIntFn = unsafe extern "C" fn(user: usize, id: ConfigId, value: i64);
pub type ConfigFloatFn = unsafe extern "C" fn(user: usize, id: ConfigId, value: f64);
pub type ConfigChoiceFn = unsafe extern "C" fn(user: usize, id: ConfigId, index: u32);
pub type ConfigButtonFn = unsafe extern "C" fn(user: usize, id: ConfigId);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ConfigApi {
    pub ctx: usize,
    pub register_bool: unsafe extern "C" fn(
        ctx: usize,
        key: Utf8,
        label: Utf8,
        description: Utf8,
        default_val: bool,
        on_change: Option<ConfigBoolFn>,
        user: usize,
    ) -> ConfigId,
    pub register_int: unsafe extern "C" fn(
        ctx: usize,
        key: Utf8,
        label: Utf8,
        description: Utf8,
        default_val: i64,
        min: i64,
        max: i64,
        step: i64,
        on_change: Option<ConfigIntFn>,
        user: usize,
    ) -> ConfigId,
    pub register_float: unsafe extern "C" fn(
        ctx: usize,
        key: Utf8,
        label: Utf8,
        description: Utf8,
        default_val: f64,
        min: f64,
        max: f64,
        step: f64,
        on_change: Option<ConfigFloatFn>,
        user: usize,
    ) -> ConfigId,
    pub register_choice: unsafe extern "C" fn(
        ctx: usize,
        key: Utf8,
        label: Utf8,
        description: Utf8,
        options: *const Utf8,
        option_count: usize,
        default_index: u32,
        on_change: Option<ConfigChoiceFn>,
        user: usize,
    ) -> ConfigId,
    pub register_button: unsafe extern "C" fn(
        ctx: usize,
        key: Utf8,
        label: Utf8,
        description: Utf8,
        on_press: Option<ConfigButtonFn>,
        user: usize,
    ) -> ConfigId,
    pub get_bool: extern "C" fn(ctx: usize, id: ConfigId) -> bool,
    pub set_bool: extern "C" fn(ctx: usize, id: ConfigId, value: bool) -> bool,
    pub get_int: extern "C" fn(ctx: usize, id: ConfigId) -> i64,
    pub set_int: extern "C" fn(ctx: usize, id: ConfigId, value: i64) -> bool,
    pub get_float: extern "C" fn(ctx: usize, id: ConfigId) -> f64,
    pub set_float: extern "C" fn(ctx: usize, id: ConfigId, value: f64) -> bool,
    pub get_choice: extern "C" fn(ctx: usize, id: ConfigId) -> u32,
    pub set_choice: extern "C" fn(ctx: usize, id: ConfigId, index: u32) -> bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MemoryApi {
    pub read: unsafe extern "C" fn(addr: usize, out: *mut u8, len: usize) -> bool,
    pub write: unsafe extern "C" fn(addr: usize, data: *const u8, len: usize) -> bool,
    pub is_readable: extern "C" fn(addr: usize, len: usize) -> bool,
    pub find_pattern: unsafe extern "C" fn(start: usize, len: usize, pattern: Utf8) -> usize,
    pub call_win64: unsafe extern "C" fn(
        func: usize,
        args: *const u64,
        arg_count: usize,
        out_rax: *mut u64,
        out_signal: *mut u32,
    ) -> bool,
    pub title_tls_block: extern "C" fn() -> usize,
    pub win32_tid: extern "C" fn() -> u32,
}

impl MemoryApi {
    pub fn read_bytes(&self, addr: usize, out: &mut [u8]) -> bool {
        unsafe { (self.read)(addr, out.as_mut_ptr(), out.len()) }
    }

    pub fn write_bytes(&self, addr: usize, data: &[u8]) -> bool {
        unsafe { (self.write)(addr, data.as_ptr(), data.len()) }
    }

    pub fn is_readable_range(&self, addr: usize, len: usize) -> bool {
        (self.is_readable)(addr, len)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HooksApi {
    pub ctx: usize,
    pub stage_patch: usize,
    pub stage_entry: usize,
    pub stage_call: usize,
    pub install_detour: unsafe extern "C" fn(
        ctx: usize,
        target: usize,
        expected: *const u8,
        expected_len: usize,
        detour: usize,
        out_trampoline: *mut usize,
    ) -> bool,
    pub remove_detour: unsafe extern "C" fn(ctx: usize, target: usize) -> bool,
    pub trampoline_for: extern "C" fn(addr: usize) -> usize,
    pub alloc_near_stub: unsafe extern "C" fn(code: *const u8, len: usize) -> usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pad {
    pub buttons: u32,
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub left_x: f32,
    pub left_y: f32,
    pub right_x: f32,
    pub right_y: f32,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PadVendor {
    #[default]
    Generic = 0,
    Xbox = 1,
    PlayStation = 2,
    Nintendo = 3,
}

impl PadVendor {
    pub const fn from_u8(raw: u8) -> Self {
        match raw {
            1 => Self::Xbox,
            2 => Self::PlayStation,
            3 => Self::Nintendo,
            _ => Self::Generic,
        }
    }
}

/// Converts PengVIn GameInput button mask to Meritline's XInput-style u16 button mask.
pub fn gameinput_to_xinput(buttons: u32) -> u16 {
    let mut out = 0u16;
    if buttons & PAD_DPAD_UP != 0 { out |= 0x0001; }
    if buttons & PAD_DPAD_DOWN != 0 { out |= 0x0002; }
    if buttons & PAD_DPAD_LEFT != 0 { out |= 0x0004; }
    if buttons & PAD_DPAD_RIGHT != 0 { out |= 0x0008; }
    if buttons & PAD_MENU != 0 { out |= 0x0010; }
    if buttons & PAD_VIEW != 0 { out |= 0x0020; }
    if buttons & PAD_LEFT_THUMB != 0 { out |= 0x0040; }
    if buttons & PAD_RIGHT_THUMB != 0 { out |= 0x0080; }
    if buttons & PAD_LEFT_SHOULDER != 0 { out |= 0x0100; }
    if buttons & PAD_RIGHT_SHOULDER != 0 { out |= 0x0200; }
    if buttons & PAD_A != 0 { out |= 0x1000; }
    if buttons & PAD_B != 0 { out |= 0x2000; }
    if buttons & PAD_X != 0 { out |= 0x4000; }
    if buttons & PAD_Y != 0 { out |= 0x8000; }
    out
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct InputApi {
    pub ctx: usize,
    pub focus: extern "C" fn(ctx: usize, active: bool) -> bool,
    pub block_title: extern "C" fn(ctx: usize, mask: u32),
    pub is_key_down: extern "C" fn(vk: u8) -> bool,
    pub pad_state: unsafe extern "C" fn(slot: u32, out: *mut Pad) -> bool,
    pub pad_vendor: extern "C" fn(slot: u32) -> u8,
    pub pointer_pos: unsafe extern "C" fn(out_x: *mut f32, out_y: *mut f32) -> bool,
    pub set_cursor_visible: extern "C" fn(ctx: usize, visible: bool),
    pub window_focused: extern "C" fn() -> bool,
}

impl InputApi {
    pub fn focus(&self, active: bool) -> bool {
        (self.focus)(self.ctx, active)
    }

    pub fn block(&self, mask: u32) {
        (self.block_title)(self.ctx, mask)
    }

    pub fn pad_vendor(&self, slot: u32) -> PadVendor {
        PadVendor::from_u8((self.pad_vendor)(slot))
    }

    pub fn set_cursor_visible(&self, visible: bool) {
        (self.set_cursor_visible)(self.ctx, visible)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointerView {
    pub size: u32,
    pub flags: u32,
    pub x: f32,
    pub y: f32,
    pub picture: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct InputMoreApi {
    pub ctx: usize,
    pub mouse_buttons: unsafe extern "C" fn(ctx: usize) -> u32,
    pub pad_extras: unsafe extern "C" fn(ctx: usize, slot: u32) -> u32,
    pub pointer_view: unsafe extern "C" fn(ctx: usize, out: *mut PointerView) -> bool,
    pub rumble:
        unsafe extern "C" fn(ctx: usize, slot: u32, low: u16, high: u16, duration_ms: u32) -> bool,
}

impl InputMoreApi {
    pub fn pad_extras(&self, slot: u32) -> u32 {
        unsafe { (self.pad_extras)(self.ctx, slot) }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioApi {
    pub ctx: usize,
    pub clip_play_file: unsafe extern "C" fn(ctx: usize, slot: u32, path: Utf8, gain: f32) -> bool,
    pub clip_play_pcm: unsafe extern "C" fn(
        ctx: usize,
        slot: u32,
        rate: u32,
        channels: u16,
        samples: *const f32,
        sample_count: usize,
        gain: f32,
    ) -> bool,
    pub clip_set_volume: unsafe extern "C" fn(ctx: usize, slot: u32, gain: f32),
    pub clip_stop: unsafe extern "C" fn(ctx: usize, slot: u32),
    pub clip_is_playing: unsafe extern "C" fn(ctx: usize, slot: u32) -> bool,
    pub stream_open: usize,
    pub stream_write: usize,
    pub stream_queued: usize,
    pub stream_set_volume: usize,
    pub stream_set_paused: usize,
    pub stream_flush: usize,
    pub stream_close: usize,
    pub spatial_set_listener: usize,
    pub spatial_play_at: usize,
    pub spatial_move_voice: usize,
    pub spatial_set_volume: usize,
    pub spatial_set_filter: usize,
    pub spatial_stop_voice: usize,
    pub spatial_is_playing: usize,
    pub register_apu_tap: usize,
    pub unregister_apu_tap: usize,
}

impl AudioApi {
    pub fn clip_stop_slot(&self, slot: u32) {
        unsafe { (self.clip_stop)(self.ctx, slot) }
    }

    pub fn clip_play_pcm_slot(
        &self,
        slot: u32,
        rate: u32,
        channels: u16,
        samples: &[f32],
        gain: f32,
    ) -> bool {
        unsafe {
            (self.clip_play_pcm)(
                self.ctx,
                slot,
                rate,
                channels,
                samples.as_ptr(),
                samples.len(),
                gain,
            )
        }
    }
}

pub const OWNER_TITLE: u32 = 1;
pub const OWNER_IMAGE: u32 = 2;
pub const OWNER_HOST: u32 = 3;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryRegion {
    pub size: u32,
    pub owner: u32,
    pub base: usize,
    pub allocation_base: usize,
    pub region_size: u64,
    pub state: u32,
    pub protect: u32,
    pub allocation_protect: u32,
    pub kind: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RegionsApi {
    pub ctx: usize,
    pub query: unsafe extern "C" fn(ctx: usize, addr: usize, out: *mut MemoryRegion) -> bool,
}

impl RegionsApi {
    pub fn query(&self, addr: usize) -> Option<MemoryRegion> {
        let mut out = MemoryRegion {
            size: size_of::<MemoryRegion>() as u32,
            ..MemoryRegion::default()
        };
        unsafe { (self.query)(self.ctx, addr, &mut out) }.then_some(out)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SessionApi {
    pub ctx: usize,
    pub request_exit: unsafe extern "C" fn(ctx: usize) -> bool,
    pub canvas_release: unsafe extern "C" fn(ctx: usize, id: u32) -> bool,
    pub to_title_path:
        unsafe extern "C" fn(ctx: usize, host_path: Utf8, out: *mut u8, cap: usize) -> usize,
    pub to_host_path:
        unsafe extern "C" fn(ctx: usize, title_path: Utf8, out: *mut u8, cap: usize) -> usize,
}

impl SessionApi {
    pub fn canvas_release(&self, id: u32) -> bool {
        unsafe { (self.canvas_release)(self.ctx, id) }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DetourDesc {
    pub size: u32,
    pub flags: u32,
    pub target: usize,
    pub expected: *const u8,
    pub expected_len: usize,
    pub detour: usize,
    pub out_original: *mut usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DetoursApi {
    pub ctx: usize,
    pub install:
        unsafe extern "C" fn(ctx: usize, desc: *const DetourDesc, out_handle: *mut u64) -> u32,
    pub remove: unsafe extern "C" fn(ctx: usize, handle: u64) -> u32,
    pub set_enabled: unsafe extern "C" fn(ctx: usize, handle: u64, enabled: bool) -> u32,
    pub set_target_enabled: unsafe extern "C" fn(ctx: usize, target: usize, enabled: bool) -> u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CodePatch {
    pub size: u32,
    pub len: u32,
    pub addr: usize,
    pub expected: *const u8,
    pub bytes: *const u8,
    pub out_previous: *mut u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CodeApi {
    pub ctx: usize,
    pub near_alloc: unsafe extern "C" fn(ctx: usize, len: usize, access: u32) -> usize,
    pub near_protect: unsafe extern "C" fn(ctx: usize, addr: usize, len: usize, access: u32) -> bool,
    pub near_free: unsafe extern "C" fn(ctx: usize, addr: usize) -> bool,
    pub patch_paused: unsafe extern "C" fn(
        ctx: usize,
        patches: *const CodePatch,
        count: usize,
        attempts: u32,
    ) -> u32,
    pub add_function_table: usize,
    pub delete_function_table: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PauseMenuApi {
    pub ctx: usize,
    pub row_owner: unsafe extern "C" fn(ctx: usize, row: usize) -> u32,
    pub claim_row: unsafe extern "C" fn(ctx: usize, row: usize) -> bool,
}

impl PauseMenuApi {
    pub fn row_owner(&self, row: usize) -> u32 {
        unsafe { (self.row_owner)(self.ctx, row) }
    }

    pub fn claim_row(&self, row: usize) -> bool {
        unsafe { (self.claim_row)(self.ctx, row) }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct KeyboardApi {
    pub ctx: usize,
    pub key_text:
        unsafe extern "C" fn(ctx: usize, vk: u8, modifiers: u8, out: *mut u8, cap: usize) -> usize,
    pub scan_code: unsafe extern "C" fn(ctx: usize, vk: u8) -> u32,
    pub window_state: unsafe extern "C" fn(ctx: usize) -> u32,
}

impl KeyboardApi {
    pub fn key_text(&self, vk: u8, modifiers: u8) -> String {
        let mut buf = [0u8; 32];
        let n = unsafe { (self.key_text)(self.ctx, vk, modifiers, buf.as_mut_ptr(), buf.len()) };
        if n == 0 {
            return String::new();
        }
        let len = n.min(buf.len());
        String::from_utf8_lossy(&buf[..len]).into_owned()
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SaveBlobs {
    pub ctx: usize,
    pub read: unsafe extern "C" fn(ctx: usize, name: Utf8, out: *mut u8, cap: usize) -> i64,
    pub write: unsafe extern "C" fn(ctx: usize, name: Utf8, data: *const u8, len: usize) -> bool,
    pub erase: unsafe extern "C" fn(ctx: usize, name: Utf8) -> bool,
    pub title_touches: unsafe extern "C" fn(ctx: usize, name: Utf8) -> bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SaveWatcher {
    pub size: u32,
    pub on_read_begins: Option<unsafe extern "C" fn(user: usize, container: Utf8)>,
    pub on_read: Option<unsafe extern "C" fn(user: usize, container: Utf8, blobs: *const SaveBlobs)>,
    pub on_write: Option<unsafe extern "C" fn(user: usize, container: Utf8, blobs: *const SaveBlobs)>,
    pub on_write_done: Option<unsafe extern "C" fn(user: usize, container: Utf8, accepted: bool)>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SavesApi {
    pub ctx: usize,
    pub watch: unsafe extern "C" fn(ctx: usize, watcher: *const SaveWatcher, user: usize) -> u64,
    pub unwatch: unsafe extern "C" fn(ctx: usize, handle: u64) -> bool,
    pub read_now: unsafe extern "C" fn(
        ctx: usize,
        container: Utf8,
        name: Utf8,
        out: *mut u8,
        cap: usize,
    ) -> i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WindowApi {
    pub ctx: usize,
    pub set_cursor_hidden: unsafe extern "C" fn(ctx: usize, hidden: bool),
    pub sample_shown: usize,
}

impl WindowApi {
    pub fn set_cursor_hidden(&self, hidden: bool) {
        unsafe { (self.set_cursor_hidden)(self.ctx, hidden) }
    }
}

/// Root C-ABI v1.6 host table passed to `pengvin_mod_entry`.
/// Exact byte-for-byte layout (1624 bytes, 8-byte aligned).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HostApi {
    pub abi_version: u32,
    pub size: u32,
    pub title_base: usize,
    pub title_image_size: u32,
    pub title_timestamp: u32,
    pub mod_id: Utf8,
    pub data_dir: Utf8,
    pub ctx: usize,
    pub log: unsafe extern "C" fn(ctx: usize, level: u8, msg: Utf8),
    pub toast: unsafe extern "C" fn(ctx: usize, msg: Utf8, duration_ms: u32),
    pub actions: ActionsApi,
    pub config: ConfigApi,
    pub natives: [usize; 5],
    pub memory: MemoryApi,
    pub hooks: HooksApi,
    pub input: InputApi,
    pub audio: AudioApi,
    pub events: [usize; 4],
    pub world: [usize; 7],
    pub mod_dir: Utf8,
    pub actions_ext: ActionsExtApi,
    pub memory_ext: [usize; 7],
    pub gpu_ext: [usize; 16],
    // ABI v1.2
    pub fibers: [usize; 4],
    pub draw2d: [usize; 10],
    pub input_ext: [usize; 7],
    pub natives_ext: [usize; 4],
    // ABI v1.3
    pub texture_layers: [usize; 4],
    // ABI v1.4
    pub screens: [usize; 4],
    pub programs: [usize; 2],
    // ABI v1.5
    pub register_command: usize,
    // ABI v1.6
    pub title_dir: Utf8,
    pub session: SessionApi,
    pub regions: RegionsApi,
    pub detours: DetoursApi,
    pub code: CodeApi,
    pub input_more: InputMoreApi,
    pub pause_menu: PauseMenuApi,
    pub native_watch: [usize; 3],
    pub keyboard: KeyboardApi,
    pub net: [usize; 2],
    pub saves: SavesApi,
    pub detours_more: [usize; 2],
    pub window: WindowApi,
    pub http: [usize; 3],
}

// SAFETY: PengVIn pins HostApi and all embedded sub-tables for the lifetime of the session.
unsafe impl Send for HostApi {}
unsafe impl Sync for HostApi {}

impl HostApi {
    pub fn log_info(&self, line: &str) {
        unsafe { (self.log)(self.ctx, LOG_INFO, Utf8::new(line)) }
    }

    pub fn has_v16(&self) -> bool {
        (self.size as usize) >= size_of::<Self>()
    }

    pub fn has_pause_menu(&self) -> bool {
        (self.size as usize) >= offset_of!(Self, pause_menu) + size_of::<PauseMenuApi>()
    }

    pub fn has_input_more(&self) -> bool {
        (self.size as usize) >= offset_of!(Self, input_more) + size_of::<InputMoreApi>()
    }

    pub fn has_keyboard(&self) -> bool {
        (self.size as usize) >= offset_of!(Self, keyboard) + size_of::<KeyboardApi>()
    }

    pub fn has_window(&self) -> bool {
        (self.size as usize) >= offset_of!(Self, window) + size_of::<WindowApi>()
    }

    pub fn has_session(&self) -> bool {
        (self.size as usize) >= offset_of!(Self, session) + size_of::<SessionApi>()
    }

    pub fn has_regions(&self) -> bool {
        (self.size as usize) >= offset_of!(Self, regions) + size_of::<RegionsApi>()
    }
}

/// Callback table populated by a mod inside `pengvin_mod_entry`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ModCallbacks {
    pub size: u32,
    pub user: usize,
    pub tick: Option<unsafe extern "C" fn(user: usize, frame: u32, dt: f64, player_ready: bool)>,
    pub overlay: Option<unsafe extern "C" fn(user: usize, surface: *const Overlay)>,
    pub on_key: Option<
        unsafe extern "C" fn(user: usize, vk: u8, down: bool, repeats: u16, modifiers: u8) -> bool,
    >,
    pub on_mouse:
        Option<unsafe extern "C" fn(user: usize, buttons: u8, dx: i32, dy: i32, wheel: i32) -> bool>,
    pub on_gamepad:
        Option<unsafe extern "C" fn(user: usize, slot: u32, connected: bool, pad: *mut Pad) -> u32>,
    pub shutdown: Option<unsafe extern "C" fn(user: usize)>,
}

pub type Shape = unsafe extern "C" fn(usize, f32, f32, f32, f32, f32, f32, f32, f32, f32);
pub type Outline = unsafe extern "C" fn(usize, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32);

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MeshVertex {
    pub x: f32,
    pub y: f32,
    pub u: f32,
    pub v: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

#[repr(C)]
pub struct Overlay {
    pub size: u32,
    pub ctx: usize,
    pub width: f32,
    pub height: f32,
    pub rect: Shape,
    pub outline: Outline,
    pub line: Shape,
    pub text: unsafe extern "C" fn(usize, f32, f32, Utf8, f32, f32, f32, f32, f32, i32),
    pub measure: unsafe extern "C" fn(usize, Utf8, f32, *mut f32, *mut f32),
    pub image: unsafe extern "C" fn(usize, Utf8, f32, f32, f32, f32, f32, f32, f32, f32) -> i32,
    pub push_clip: unsafe extern "C" fn(usize, f32, f32, f32, f32),
    pub pop_clip: unsafe extern "C" fn(usize),
    pub canvas_create: unsafe extern "C" fn(usize, u32, u32) -> u32,
    pub canvas_update: unsafe extern "C" fn(usize, u32, *const u8, usize, u32) -> i32,
    pub canvas_draw:
        unsafe extern "C" fn(usize, u32, f32, f32, f32, f32, f32, f32, f32, f32) -> i32,
    pub canvas_destroy: unsafe extern "C" fn(usize, u32),
    pub image_add:
        unsafe extern "C" fn(usize, Utf8, f32, f32, f32, f32, f32, f32, f32, f32) -> i32,
    pub image_release: unsafe extern "C" fn(usize, Utf8) -> i32,
    pub image_load_memory:
        unsafe extern "C" fn(usize, u64, *const u8, usize, *mut u32, *mut u32) -> i32,
    pub image_draw_memory:
        unsafe extern "C" fn(usize, u64, f32, f32, f32, f32, f32, f32, f32, f32, i32) -> i32,
    pub image_release_memory: unsafe extern "C" fn(usize, u64) -> i32,
    pub canvas_update_rect:
        unsafe extern "C" fn(usize, u32, u32, u32, u32, u32, *const u8, usize, u32) -> i32,
    pub canvas_draw_add:
        unsafe extern "C" fn(usize, u32, f32, f32, f32, f32, f32, f32, f32, f32) -> i32,
    pub circle: unsafe extern "C" fn(usize, f32, f32, f32, f32, f32, f32, f32, f32),
    pub triangle: unsafe extern "C" fn(usize, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32),
    pub rect_gradient: unsafe extern "C" fn(usize, f32, f32, f32, f32, *const [f32; 4]),
    pub draw_mesh:
        unsafe extern "C" fn(usize, u32, *const MeshVertex, usize, *const u32, usize),
}

impl Overlay {
    pub fn has_v25(&self) -> bool {
        (self.size as usize) >= size_of::<Self>()
    }

    pub fn draw_rect(&self, x: f32, y: f32, w: f32, h: f32, rgba: [f32; 4], radius: f32) {
        unsafe { (self.rect)(self.ctx, x, y, w, h, rgba[0], rgba[1], rgba[2], rgba[3], radius) }
    }

    pub fn draw_outline(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rgba: [f32; 4],
        radius: f32,
        thickness: f32,
    ) {
        unsafe {
            (self.outline)(
                self.ctx, x, y, w, h, rgba[0], rgba[1], rgba[2], rgba[3], radius, thickness,
            )
        }
    }

    pub fn draw_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, rgba: [f32; 4], thickness: f32) {
        unsafe { (self.line)(self.ctx, x1, y1, x2, y2, rgba[0], rgba[1], rgba[2], rgba[3], thickness) }
    }

    pub fn draw_text(&self, x: f32, y: f32, text: &str, scale: f32, rgba: [f32; 4], align: i32) {
        unsafe {
            (self.text)(
                self.ctx,
                x,
                y,
                Utf8::new(text),
                scale,
                rgba[0],
                rgba[1],
                rgba[2],
                rgba[3],
                align,
            )
        }
    }

    pub fn measure_text(&self, text: &str, scale: f32) -> (f32, f32) {
        let (mut w, mut h) = (0.0f32, 0.0f32);
        unsafe { (self.measure)(self.ctx, Utf8::new(text), scale, &mut w, &mut h) };
        (w, h)
    }

    pub fn push_clip(&self, x: f32, y: f32, w: f32, h: f32) {
        unsafe { (self.push_clip)(self.ctx, x, y, w, h) }
    }

    pub fn pop_clip(&self) {
        unsafe { (self.pop_clip)(self.ctx) }
    }

    pub fn load_memory_image(&self, key: u64, bytes: &[u8]) -> Option<(u32, u32)> {
        if !self.has_v25() {
            return None;
        }
        let (mut w, mut h) = (0u32, 0u32);
        let ok = unsafe {
            (self.image_load_memory)(self.ctx, key, bytes.as_ptr(), bytes.len(), &mut w, &mut h)
        };
        (ok != 0).then_some((w, h))
    }

    pub fn draw_memory_image(
        &self,
        key: u64,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rgba: [f32; 4],
    ) -> bool {
        if !self.has_v25() {
            return false;
        }
        unsafe {
            (self.image_draw_memory)(
                self.ctx, key, x, y, w, h, rgba[0], rgba[1], rgba[2], rgba[3], 0,
            ) != 0
        }
    }

    pub fn draw_rect_gradient(&self, x: f32, y: f32, w: f32, h: f32, corners: [[f32; 4]; 4]) {
        if self.has_v25() {
            unsafe { (self.rect_gradient)(self.ctx, x, y, w, h, corners.as_ptr()) }
        } else {
            self.draw_rect(x, y, w, h, corners[0], 0.0);
        }
    }

    pub fn draw_circle(&self, cx: f32, cy: f32, radius: f32, rgba: [f32; 4], thickness: f32) {
        if self.has_v25() {
            unsafe {
                (self.circle)(
                    self.ctx, cx, cy, radius, rgba[0], rgba[1], rgba[2], rgba[3], thickness,
                )
            }
        }
    }

    pub fn draw_triangle(
        &self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        rgba: [f32; 4],
    ) {
        if self.has_v25() {
            unsafe {
                (self.triangle)(
                    self.ctx, x0, y0, x1, y1, x2, y2, rgba[0], rgba[1], rgba[2], rgba[3],
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_api_v16_layout_matches_pengvin() {
        assert_eq!(align_of::<HostApi>(), 8);
        assert_eq!(size_of::<HostApi>(), 1624);
        assert_eq!(offset_of!(HostApi, abi_version), 0);
        assert_eq!(offset_of!(HostApi, size), 4);
        assert_eq!(offset_of!(HostApi, title_base), 8);
        assert_eq!(offset_of!(HostApi, title_image_size), 16);
        assert_eq!(offset_of!(HostApi, title_timestamp), 20);
        assert_eq!(offset_of!(HostApi, mod_id), 24);
        assert_eq!(offset_of!(HostApi, data_dir), 40);
        assert_eq!(offset_of!(HostApi, ctx), 56);
        assert_eq!(offset_of!(HostApi, log), 64);
        assert_eq!(offset_of!(HostApi, toast), 72);
        assert_eq!(offset_of!(HostApi, actions), 80);
        assert_eq!(offset_of!(HostApi, config), 96);
        assert_eq!(offset_of!(HostApi, natives), 208);
        assert_eq!(offset_of!(HostApi, memory), 248);
        assert_eq!(offset_of!(HostApi, hooks), 304);
        assert_eq!(offset_of!(HostApi, input), 368);
        assert_eq!(offset_of!(HostApi, audio), 440);
        assert_eq!(offset_of!(HostApi, events), 616);
        assert_eq!(offset_of!(HostApi, world), 648);
        assert_eq!(offset_of!(HostApi, mod_dir), 704);
        assert_eq!(offset_of!(HostApi, actions_ext), 720);
        assert_eq!(offset_of!(HostApi, memory_ext), 752);
        assert_eq!(offset_of!(HostApi, gpu_ext), 808);
        assert_eq!(offset_of!(HostApi, fibers), 936);
        assert_eq!(offset_of!(HostApi, draw2d), 968);
        assert_eq!(offset_of!(HostApi, input_ext), 1048);
        assert_eq!(offset_of!(HostApi, natives_ext), 1104);
        assert_eq!(offset_of!(HostApi, texture_layers), 1136);
        assert_eq!(offset_of!(HostApi, screens), 1168);
        assert_eq!(offset_of!(HostApi, programs), 1200);
        assert_eq!(offset_of!(HostApi, register_command), 1216);
        assert_eq!(offset_of!(HostApi, title_dir), 1224);
        assert_eq!(offset_of!(HostApi, session), 1240);
        assert_eq!(offset_of!(HostApi, regions), 1280);
        assert_eq!(offset_of!(HostApi, detours), 1296);
        assert_eq!(offset_of!(HostApi, code), 1336);
        assert_eq!(offset_of!(HostApi, input_more), 1392);
        assert_eq!(offset_of!(HostApi, pause_menu), 1432);
        assert_eq!(offset_of!(HostApi, native_watch), 1456);
        assert_eq!(offset_of!(HostApi, keyboard), 1480);
        assert_eq!(offset_of!(HostApi, net), 1512);
        assert_eq!(offset_of!(HostApi, saves), 1528);
        assert_eq!(offset_of!(HostApi, detours_more), 1560);
        assert_eq!(offset_of!(HostApi, window), 1576);
        assert_eq!(offset_of!(HostApi, http), 1600);
    }

    #[test]
    fn subtable_v16_layouts_match_pengvin() {
        assert_eq!(size_of::<ActionsApi>(), 16);
        assert_eq!(size_of::<ActionsExtApi>(), 32);
        assert_eq!(size_of::<ActionDesc>(), 80);
        assert_eq!(size_of::<ConfigApi>(), 112);
        assert_eq!(size_of::<MemoryApi>(), 56);
        assert_eq!(size_of::<HooksApi>(), 64);
        assert_eq!(size_of::<InputApi>(), 72);
        assert_eq!(size_of::<AudioApi>(), 176);
        assert_eq!(size_of::<SessionApi>(), 40);
        assert_eq!(size_of::<MemoryRegion>(), 48);
        assert_eq!(size_of::<RegionsApi>(), 16);
        assert_eq!(size_of::<DetoursApi>(), 40);
        assert_eq!(size_of::<DetourDesc>(), 48);
        assert_eq!(size_of::<CodeApi>(), 56);
        assert_eq!(size_of::<CodePatch>(), 40);
        assert_eq!(size_of::<InputMoreApi>(), 40);
        assert_eq!(size_of::<PauseMenuApi>(), 24);
        assert_eq!(size_of::<KeyboardApi>(), 32);
        assert_eq!(size_of::<SavesApi>(), 32);
        assert_eq!(size_of::<SaveBlobs>(), 40);
        assert_eq!(size_of::<SaveWatcher>(), 40);
        assert_eq!(size_of::<WindowApi>(), 24);
        assert_eq!(size_of::<ModCallbacks>(), 64);
        assert_eq!(size_of::<Overlay>(), 208);
        assert_eq!(size_of::<MeshVertex>(), 32);
        assert_eq!(size_of::<Pad>(), 28);
        assert_eq!(offset_of!(Overlay, rect_gradient), 192);
        assert_eq!(offset_of!(Overlay, draw_mesh), 200);
    }
}
