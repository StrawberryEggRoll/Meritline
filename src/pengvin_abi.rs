//! Native PengVIn mod ABI 2.5 (`pengvin_mod_v2`) C-ABI definitions.
//! Matches `crates/pengvin-mod/src/{lib,hooks,hud,session}.rs` in PengVIn (`unstable`)
//! with zero external crate dependencies.

#![allow(dead_code)]

use std::ffi::{c_char, c_void};
use std::sync::atomic::AtomicU64;

pub type Init =
    unsafe extern "C" fn(&Session, *const c_char, &mut Install, &mut Listeners) -> bool;

#[repr(C)]
#[derive(Default)]
pub struct Callbacks {
    pub reload: Option<extern "C" fn()>,
    pub keys: Option<unsafe extern "C" fn(*const u8, usize)>,
    pub captures: Option<extern "C" fn(u8) -> bool>,
    pub pad: Option<extern "C" fn(u32, f32, f32) -> u32>,
    pub wheel: Option<extern "C" fn(i32) -> bool>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Host {
    pub base: usize,
    pub image_size: u32,
    pub timestamp: u32,
    pub context: usize,
    read: unsafe extern "C" fn(usize, *mut u8, usize) -> bool,
    log: unsafe extern "C" fn(usize, *const u8, usize),
    show: unsafe extern "C" fn(usize, *const c_void),
}

impl Host {
    pub fn read(&self, address: usize, out: &mut [u8]) -> bool {
        unsafe { (self.read)(address, out.as_mut_ptr(), out.len()) }
    }

    pub fn log(&self, line: &str) {
        unsafe { (self.log)(self.context, line.as_ptr(), line.len()) }
    }
}

#[repr(C)]
pub struct Regs {
    pub r11: u64,
    pub r10: u64,
    pub r9: u64,
    pub r8: u64,
    pub rdx: u64,
    pub rcx: u64,
    pub rax: u64,
    pub flags: u64,
    pub ret: u64,
}

pub type Before = unsafe extern "win64" fn(*mut Regs);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Hook {
    pub before: Before,
    pub gate: *const u64,
    pub call_target: usize,
    pub skippable: bool,
}

pub type Stage =
    unsafe extern "C" fn(*mut c_void, usize, *const u8, usize, *const u8, *const Hook) -> bool;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RegsEx {
    pub xmm: [[u8; 16]; 16],
    pub rsp: u64,
    pub r15: u64,
    pub r14: u64,
    pub r13: u64,
    pub r12: u64,
    pub rbp: u64,
    pub rdi: u64,
    pub rsi: u64,
    pub rbx: u64,
    pub r11: u64,
    pub r10: u64,
    pub r9: u64,
    pub r8: u64,
    pub rdx: u64,
    pub rcx: u64,
    pub rax: u64,
    pub flags: u64,
    pub ret: u64,
}

pub type CallbackEx = unsafe extern "win64" fn(*mut RegsEx);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HookEx {
    pub size: u32,
    pub before: Option<CallbackEx>,
    pub after: Option<CallbackEx>,
    pub gate: *const u64,
    pub call_target: usize,
    pub skippable: bool,
}

pub type StageEx =
    unsafe extern "C" fn(*mut c_void, usize, *const u8, usize, *const HookEx) -> bool;

#[repr(C)]
pub struct Install {
    context: *mut c_void,
    stage: Stage,
    stage_ex: Option<StageEx>,
}

impl Install {
    pub unsafe fn patch(&mut self, address: usize, expected: &[u8], new: &[u8]) -> bool {
        expected.len() == new.len()
            && (self.stage)(
                self.context,
                address,
                expected.as_ptr(),
                expected.len(),
                new.as_ptr(),
                std::ptr::null(),
            )
    }

    pub unsafe fn entry(
        &mut self,
        address: usize,
        expected: &[u8],
        before: Before,
        gate: Option<&AtomicU64>,
    ) -> bool {
        let hook = Hook {
            before,
            gate: gate.map_or(std::ptr::null(), |g| g.as_ptr()),
            call_target: 0,
            skippable: false,
        };
        (self.stage)(
            self.context,
            address,
            expected.as_ptr(),
            expected.len(),
            std::ptr::null(),
            &hook,
        )
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Utf8 {
    pub data: *const u8,
    pub len: usize,
}

impl Utf8 {
    pub fn new(text: &str) -> Self {
        Self {
            data: text.as_ptr(),
            len: text.len(),
        }
    }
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
    // ABI 2.5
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
        (self.size as usize) >= std::mem::size_of::<Self>()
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
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Session {
    pub size: u32,
    pub major: u16,
    pub minor: u16,
    pub host: Host,
    pub resolve: unsafe extern "C" fn(*const u8, usize) -> u64,
    pub invoke: unsafe extern "C" fn(u64, *const u64, usize, *mut u64) -> bool,
    pub focus: extern "C" fn(usize, bool) -> bool,
    pub audio: Audio,
    pub data_dir: *const c_char,
    pub events: Events,
    pub streams: Streams,
    pub apu: ApuTap,
    pub natives_ext: NativesExt,
    pub fibers: Fibers,
    pub input_ext: InputExt,
    pub draw2d: Draw2d,
    pub host_ext: HostExt,
    pub hooks_ext: HooksExt,
    pub input_v25: InputV25,
    pub audio_v25: AudioV25,
    pub draw2d_v25: Draw2dV25,
    pub world_ext: WorldExt,
}

// SAFETY: PengVIn keeps the Session function tables and `data_dir` string alive and thread-safe for the process.
unsafe impl Send for Session {}
unsafe impl Sync for Session {}

impl Session {
    pub fn focus(&self, active: bool) -> bool {
        (self.focus)(self.host.context, active)
    }

    pub fn has_v25(&self) -> bool {
        (self.size as usize) >= std::mem::size_of::<Self>() && self.major >= 2 && self.minor >= 5
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Listeners {
    pub size: u32,
    pub input: Callbacks,
    pub tick: Option<extern "C" fn(u32, f64, bool)>,
    pub shutdown: Option<extern "C" fn()>,
    pub gamepad: Option<extern "C" fn(u32, bool, Pad) -> u32>,
    pub mouse: Option<extern "C" fn(u8, i32, i32, i32) -> bool>,
    pub overlay: Option<extern "C" fn(&Overlay)>,
    pub gamepad_mut: Option<extern "C" fn(u32, bool, &mut Pad) -> u32>,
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

pub const PAD_MENU: u32 = 0x1;
pub const PAD_VIEW: u32 = 0x2;
pub const PAD_A: u32 = 0x4;
pub const PAD_B: u32 = 0x8;
pub const PAD_X: u32 = 0x10;
pub const PAD_Y: u32 = 0x20;
pub const PAD_UP: u32 = 0x40;
pub const PAD_DOWN: u32 = 0x80;
pub const PAD_LEFT: u32 = 0x100;
pub const PAD_RIGHT: u32 = 0x200;
pub const PAD_LEFT_SHOULDER: u32 = 0x400;
pub const PAD_RIGHT_SHOULDER: u32 = 0x800;
pub const PAD_LEFT_STICK: u32 = 0x1000;
pub const PAD_RIGHT_STICK: u32 = 0x2000;

/// Converts PengVIn GameInput button mask to Meritline's XInput-style u16 button mask.
pub fn gameinput_to_xinput(buttons: u32) -> u16 {
    let mut out = 0u16;
    if buttons & PAD_UP != 0 { out |= 0x0001; }
    if buttons & PAD_DOWN != 0 { out |= 0x0002; }
    if buttons & PAD_LEFT != 0 { out |= 0x0004; }
    if buttons & PAD_RIGHT != 0 { out |= 0x0008; }
    if buttons & PAD_MENU != 0 { out |= 0x0010; }
    if buttons & PAD_VIEW != 0 { out |= 0x0020; }
    if buttons & PAD_LEFT_STICK != 0 { out |= 0x0040; }
    if buttons & PAD_RIGHT_STICK != 0 { out |= 0x0080; }
    if buttons & PAD_LEFT_SHOULDER != 0 { out |= 0x0100; }
    if buttons & PAD_RIGHT_SHOULDER != 0 { out |= 0x0200; }
    if buttons & PAD_A != 0 { out |= 0x1000; }
    if buttons & PAD_B != 0 { out |= 0x2000; }
    if buttons & PAD_X != 0 { out |= 0x4000; }
    if buttons & PAD_Y != 0 { out |= 0x8000; }
    out
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Audio {
    ctx: usize,
    play_file: unsafe extern "C" fn(usize, *const c_char, f32) -> bool,
    play_pcm: unsafe extern "C" fn(usize, u32, u16, *const f32, usize, f32) -> bool,
    volume: unsafe extern "C" fn(usize, f32),
    stop: unsafe extern "C" fn(usize),
}

impl Audio {
    pub fn pcm(&self, rate: u32, channels: u16, samples: &[f32], gain: f32) -> bool {
        unsafe {
            (self.play_pcm)(
                self.ctx,
                rate,
                channels,
                samples.as_ptr(),
                samples.len(),
                gain,
            )
        }
    }

    pub fn stop(&self) {
        unsafe { (self.stop)(self.ctx) }
    }
}

pub type EventFn = unsafe extern "C" fn(usize, *const u8, usize, *const u8, usize);

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Events {
    ctx: usize,
    subscribe: unsafe extern "C" fn(usize, *const u8, usize, EventFn, usize) -> u64,
    unsubscribe: unsafe extern "C" fn(usize, u64) -> bool,
    emit: unsafe extern "C" fn(usize, *const u8, usize, *const u8, usize, u32) -> bool,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Streams {
    ctx: usize,
    open: unsafe extern "C" fn(usize, u32, u16, f32) -> u32,
    write: unsafe extern "C" fn(usize, u32, *const f32, usize) -> usize,
    queued: unsafe extern "C" fn(usize, u32) -> usize,
    volume: unsafe extern "C" fn(usize, u32, f32),
    close: unsafe extern "C" fn(usize, u32),
}

pub type PcmTapFn = unsafe extern "C" fn(usize, u32, u16, *mut f32, usize);

#[derive(Clone, Copy)]
#[repr(C)]
pub struct ApuTap {
    ctx: usize,
    register: unsafe extern "C" fn(usize, PcmTapFn, usize) -> u64,
    unregister: unsafe extern "C" fn(usize, u64) -> bool,
}

pub const BLOCK_KEYBOARD: u32 = 1 << 0;
pub const BLOCK_PAD_NAV: u32 = 1 << 1;
pub const BLOCK_ALL_PAD: u32 = 1 << 2;
pub const BLOCK_MOUSE: u32 = 1 << 3;

#[derive(Clone, Copy)]
#[repr(C)]
pub struct NativesExt {
    exists: unsafe extern "C" fn(u64) -> bool,
    invoke16: unsafe extern "C" fn(u64, *const u64, usize, *mut u64) -> bool,
    script_thread: extern "C" fn() -> usize,
}

pub type FiberFn = extern "C" fn(usize);

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Fibers {
    ctx: usize,
    spawn: unsafe extern "C" fn(usize, FiberFn, usize) -> u64,
    cancel: unsafe extern "C" fn(usize, u64) -> bool,
    wait: extern "C" fn(f64) -> bool,
}

pub type KeyEdgeFn = extern "C" fn(usize, u32, bool, u32);

#[derive(Clone, Copy)]
#[repr(C)]
pub struct InputExt {
    ctx: usize,
    block_input: extern "C" fn(u32),
    pad_state: unsafe extern "C" fn(*mut Pad) -> bool,
    in_view: extern "C" fn() -> bool,
    subscribe_key_edges: unsafe extern "C" fn(usize, KeyEdgeFn, usize) -> u64,
    unsubscribe_key_edges: unsafe extern "C" fn(usize, u64) -> bool,
}

impl InputExt {
    pub fn block(&self, mask: u32) {
        (self.block_input)(mask);
    }

    pub fn pad_state(&self) -> Option<Pad> {
        let mut pad = Pad::default();
        unsafe { (self.pad_state)(&raw mut pad) }.then_some(pad)
    }

    pub fn in_view(&self) -> bool {
        (self.in_view)()
    }

    pub fn subscribe_key_edges(&self, callback: KeyEdgeFn, user: usize) -> Option<u64> {
        let handle = unsafe { (self.subscribe_key_edges)(self.ctx, callback, user) };
        (handle != 0).then_some(handle)
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Draw2d {
    ctx: usize,
    rect: unsafe extern "C" fn(usize, f32, f32, f32, f32, u32),
    text: unsafe extern "C" fn(usize, *const u8, usize, f32, f32, f32, u32, i32),
    create_texture: unsafe extern "C" fn(usize, *const u8, usize) -> i32,
    draw_image: unsafe extern "C" fn(usize, i32, f32, f32, f32, f32, f32),
    notify: unsafe extern "C" fn(usize, *const u8, usize),
}

pub type KeyEdgeExFn = extern "C" fn(usize, u32, bool, bool, u32, u32);
pub type ScriptStartFilterFn = extern "C" fn(usize, u32) -> bool;
pub type ReplyFn = unsafe extern "C" fn(usize, *const u8, usize);
pub type CommandFn = unsafe extern "C" fn(usize, *const u8, usize, ReplyFn, usize);
pub type FarewellFn = extern "C" fn(usize, u32);

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PadVendor {
    #[default]
    Generic = 0,
    Xbox = 1,
    PlayStation = 2,
    Switch = 3,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct HostExt {
    pub write: unsafe extern "C" fn(usize, *const u8, usize) -> bool,
    pub is_readable: extern "C" fn(usize, usize) -> bool,
    pub call_win64:
        unsafe extern "C" fn(usize, *const u64, usize, *mut u64, *mut u32) -> bool,
    pub find_pattern: unsafe extern "C" fn(usize, usize, *const u8, usize) -> usize,
    pub title_tls_block: extern "C" fn() -> usize,
    pub win32_tid: extern "C" fn() -> u32,
}

impl HostExt {
    pub fn write_bytes(&self, address: usize, data: &[u8]) -> bool {
        unsafe { (self.write)(address, data.as_ptr(), data.len()) }
    }

    pub fn is_readable(&self, address: usize, len: usize) -> bool {
        (self.is_readable)(address, len)
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct HooksExt {
    pub trampoline_for: extern "C" fn(usize) -> usize,
    pub alloc_near_stub: unsafe extern "C" fn(*const u8, usize) -> usize,
    pub runtime_hook: unsafe extern "C" fn(usize, usize, *const u8, usize) -> usize,
    pub runtime_unhook: extern "C" fn(usize) -> bool,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct InputV25 {
    pub ctx: usize,
    pub block_key: extern "C" fn(usize, u8),
    pub subscribe_key_edges_ex: unsafe extern "C" fn(usize, KeyEdgeExFn, usize) -> u64,
    pub set_want_text: extern "C" fn(usize, bool),
    pub drain_typed: unsafe extern "C" fn(*mut u32, usize) -> usize,
    pub pointer_abs: unsafe extern "C" fn(*mut f32, *mut f32, *mut f32, *mut f32),
    pub set_cursor_visible: extern "C" fn(usize, bool),
    pub inject_key: extern "C" fn(usize, u8, bool) -> bool,
    pub pad_vendor: extern "C" fn(u32) -> u8,
}

impl InputV25 {
    pub fn pointer_abs(&self) -> (f32, f32, f32, f32) {
        let (mut x, mut y, mut w, mut h) = (0.0, 0.0, 0.0, 0.0);
        unsafe { (self.pointer_abs)(&mut x, &mut y, &mut w, &mut h) };
        (x, y, w, h)
    }

    pub fn set_cursor_visible(&self, visible: bool) {
        (self.set_cursor_visible)(self.ctx, visible);
    }

    pub fn set_want_text(&self, want: bool) {
        (self.set_want_text)(self.ctx, want);
    }

    pub fn drain_typed(&self, out: &mut [u32]) -> usize {
        unsafe { (self.drain_typed)(out.as_mut_ptr(), out.len()) }
    }

    pub fn pad_vendor(&self, slot: u32) -> PadVendor {
        match (self.pad_vendor)(slot) {
            1 => PadVendor::Xbox,
            2 => PadVendor::PlayStation,
            3 => PadVendor::Switch,
            _ => PadVendor::Generic,
        }
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct AudioV25 {
    pub ctx: usize,
    pub stream_pause: unsafe extern "C" fn(usize, u32, bool) -> bool,
    pub stream_flush: unsafe extern "C" fn(usize, u32) -> bool,
    pub clip_play_file_slot: unsafe extern "C" fn(usize, u32, *const c_char, f32) -> bool,
    pub clip_play_pcm_slot:
        unsafe extern "C" fn(usize, u32, u32, u16, *const f32, usize, f32) -> bool,
    pub clip_volume_slot: unsafe extern "C" fn(usize, u32, f32),
    pub clip_stop_slot: unsafe extern "C" fn(usize, u32),
    pub clip_is_playing_slot: unsafe extern "C" fn(usize, u32) -> bool,
    pub spatial_set_listener: unsafe extern "C" fn(usize, f32, f32, f32, f32),
    pub spatial_play_at: unsafe extern "C" fn(
        usize,
        *const f32,
        usize,
        u32,
        u16,
        f32,
        f32,
        f32,
        f32,
        f32,
        f32,
    ) -> u32,
    pub spatial_move_voice: unsafe extern "C" fn(usize, u32, f32, f32, f32) -> bool,
    pub spatial_set_volume: unsafe extern "C" fn(usize, u32, f32) -> bool,
    pub spatial_set_filter: unsafe extern "C" fn(usize, u32, f32) -> bool,
    pub spatial_stop_voice: unsafe extern "C" fn(usize, u32) -> bool,
    pub spatial_is_playing: unsafe extern "C" fn(usize, u32) -> bool,
}

impl AudioV25 {
    pub fn clip_play_pcm_slot(
        &self,
        slot: u32,
        rate: u32,
        channels: u16,
        samples: &[f32],
        gain: f32,
    ) -> bool {
        unsafe {
            (self.clip_play_pcm_slot)(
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

    pub fn clip_stop_slot(&self, slot: u32) {
        unsafe { (self.clip_stop_slot)(self.ctx, slot) }
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Draw2dV25 {
    pub ctx: usize,
    pub notify_for: unsafe extern "C" fn(usize, *const u8, usize, u32),
    pub create_texture_memory: unsafe extern "C" fn(usize, *const u8, usize) -> i32,
    pub release_texture: unsafe extern "C" fn(usize, i32) -> bool,
    pub draw_image_add: unsafe extern "C" fn(usize, i32, f32, f32, f32, f32, u32),
    pub line: unsafe extern "C" fn(usize, f32, f32, f32, f32, f32, u32),
    pub circle: unsafe extern "C" fn(usize, f32, f32, f32, u32),
}

impl Draw2dV25 {
    pub fn notify_for(&self, message: &str, duration_ms: u32) {
        unsafe { (self.notify_for)(self.ctx, message.as_ptr(), message.len(), duration_ms) }
    }
}

pub type VkGetDeviceProcAddr =
    unsafe extern "system" fn(usize, *const core::ffi::c_char) -> Option<unsafe extern "system" fn()>;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct PreUpscaleFrame {
    pub size: u32,
    pub device: usize,
    pub physical_device: usize,
    pub get_device_proc_addr: Option<VkGetDeviceProcAddr>,
    pub cmd: usize,
    pub color_image: u64,
    pub color_width: u32,
    pub color_height: u32,
    pub depth_image: u64,
    pub motion_image: u64,
    pub output_image: u64,
}

pub type PreUpscaleHookFn = unsafe extern "C" fn(usize, *const PreUpscaleFrame);

#[derive(Clone, Copy)]
#[repr(C)]
pub struct WorldExt {
    pub ctx: usize,
    pub register_script_start_filter: extern "C" fn(ScriptStartFilterFn, usize) -> u64,
    pub unregister_script_start_filter: extern "C" fn(u64) -> bool,
    pub set_bare_content: extern "C" fn(usize, bool),
    pub register_command: unsafe extern "C" fn(*const u8, usize, CommandFn, usize) -> u64,
    pub unregister_command: extern "C" fn(u64) -> bool,
    pub register_farewell: extern "C" fn(FarewellFn, usize) -> u64,
    pub unregister_farewell: extern "C" fn(u64) -> bool,
    pub world_get_all: unsafe extern "C" fn(u32, *mut [u64; 2], usize) -> usize,
    pub entity_ptr: extern "C" fn(u64, u64) -> usize,
    pub vfs_register_override: unsafe extern "C" fn(*const u8, usize, u64, *const u8, usize) -> u64,
    pub vfs_unregister_override: extern "C" fn(u64) -> bool,
    pub register_pre_upscale: extern "C" fn(PreUpscaleHookFn, usize) -> u64,
    pub unregister_pre_upscale: extern "C" fn(u64) -> bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    #[test]
    fn abi_v25_layout_matches_pengvin_mod() {
        assert_eq!(offset_of!(Session, size), 0);
        assert_eq!(offset_of!(Session, host), 8);
        assert_eq!(offset_of!(Session, data_dir), 120);
        assert_eq!(offset_of!(Session, natives_ext), 232);
        assert_eq!(offset_of!(Session, host_ext), 384);
        assert_eq!(offset_of!(Session, hooks_ext), 432);
        assert_eq!(offset_of!(Session, input_v25), 464);
        assert_eq!(offset_of!(Session, audio_v25), 536);
        assert_eq!(offset_of!(Session, draw2d_v25), 656);
        assert_eq!(offset_of!(Session, world_ext), 712);
        assert_eq!(size_of::<Session>(), 824);

        assert_eq!(offset_of!(Listeners, overlay), 80);
        assert_eq!(offset_of!(Listeners, gamepad_mut), 88);
        assert_eq!(size_of::<Listeners>(), 96);

        assert_eq!(offset_of!(Overlay, rect), 24);
        assert_eq!(offset_of!(Overlay, image_load_memory), 136);
        assert_eq!(offset_of!(Overlay, rect_gradient), 192);
        assert_eq!(size_of::<Overlay>(), 208);

        assert_eq!(size_of::<HookEx>(), 0x30);
        assert_eq!(size_of::<RegsEx>(), 0x190);
        assert_eq!(align_of::<RegsEx>(), 8);
    }
}
