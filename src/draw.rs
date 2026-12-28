//! Xbox-style toast, the achievements list and the settings pages, drawn into a 32-bit DIB:
//! shapes in Rust (antialiased), text with GDI, then the alpha mask is applied (premultiplied
//! for UpdateLayeredWindow). Colors, gradients, fonts and corner radii come from the active
//! theme (see theme.rs).
use crate::data::LIST;
use crate::icons::Icon;
use crate::state::Progress;
use crate::theme::{Color, Fill, Font, Panel, Theme};
#[cfg(windows)]
use crate::win::*;
#[cfg(windows)]
use std::ffi::c_void;
#[path="dashboard.rs"]
pub mod dashboard;

/// Recorded image draw command for non-Windows hosts (e.g. PengVIn `Overlay::image_draw_memory`).
#[cfg(not(windows))]
#[derive(Clone, Copy, Debug)]
pub struct ImageCmd {
    pub id: usize,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub earned: bool,
}

/// Recorded text draw command for non-Windows hosts (e.g. PengVIn `Overlay::draw_text`).
#[cfg(not(windows))]
#[derive(Clone, Debug)]
pub struct TextCmd {
    pub text: String,
    pub face: String,
    pub weight: u16,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub size: f32,
    pub color: Color,
    pub fmt: u32,
}

/// Sans-serif faces to use when none of a font's faces is installed. Wine and Proton have no
/// Segoe UI; Linux systems usually have one of the others, and Proton has Arial. Wine names its
/// Arial "Liberation Sans", so both names are here.
#[cfg(windows)]
const FALLBACK_FACES: [&str; 7] = ["Segoe UI", "Noto Sans", "Selawik", "Open Sans", "Arial", "Liberation Sans", "DejaVu Sans"];

mod gdi {
use super::*;
#[cfg(windows)]
/// Whether the font selected into `dc` is `face`, and a name of the font GDI selected.
/// GDI substitutes missing faces silently, and Wine hides some substitutions: for a face that a
/// FontSubstitutes or Wine Replacements entry maps to another font, GetTextFaceW returns the
/// face that was asked for, and for a Replacements entry the font's family name is the face that
/// was asked for too. Proton maps "Segoe UI" to Times New Roman this way. The names in the font
/// file itself are the truth; GetTextFaceW is used only for fonts without a name table.
#[cfg(windows)]
unsafe fn selected_face_is(dc: HANDLE, face: &str) -> (bool, String) {
    if let Some(names) = file_names(dc) {
        return (names_match(face, &names), names[0].clone());
    }
    let mut got = [0u16; 64];
    let n = GetTextFaceW(dc, got.len() as i32, got.as_mut_ptr()).clamp(0, got.len() as i32) as usize;
    let reported = String::from_utf16_lossy(&got[..n]).trim_end_matches('\0').to_owned();
    (reported.eq_ignore_ascii_case(face), reported)
}

/// Whether `face` names the font that has these names: one of them, a longer form of one of them
/// ("Bahnschrift Condensed" is a named instance of the font "Bahnschrift"), or a shorter form
/// ("Segoe UI" for the font "Segoe UI Semibold").
#[cfg(windows)]
pub(super) fn names_match(face: &str, names: &[String]) -> bool {
    let face = face.to_lowercase();
    names.iter().map(|n| n.to_lowercase()).any(|n| n == face || face.starts_with(&format!("{n} ")) || n.starts_with(&format!("{face} ")))
}

/// The names that the selected font's file gives itself, in every language: the family, full,
/// typographic family and WWS family names (IDs 1, 4, 16 and 21 of the OpenType name table).
/// `None` for a font without a name table.
#[cfg(windows)]
pub(super) unsafe fn file_names(dc: HANDLE) -> Option<Vec<String>> {
    const GDI_ERROR: u32 = u32::MAX;
    let tag = u32::from_le_bytes(*b"name");
    let size = GetFontData(dc, tag, 0, std::ptr::null_mut(), 0);
    if size == GDI_ERROR || !(6..=1 << 20).contains(&size) { return None; }
    let mut table = vec![0u8; size as usize];
    if GetFontData(dc, tag, 0, table.as_mut_ptr().cast(), size) != size { return None; }
    let u16_at = |at: usize| table.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize);
    let (count, strings) = (u16_at(2)?, u16_at(4)?);
    let mut names: Vec<String> = Vec::new();
    for record in (0..count).map(|i| 6 + 12 * i) {
        let (Some(platform), Some(id), Some(len), Some(offset)) = (u16_at(record), u16_at(record + 6), u16_at(record + 8), u16_at(record + 10)) else { break };
        if !matches!(id, 1 | 4 | 16 | 21) { continue; }
        let Some(bytes) = table.get(strings + offset..strings + offset + len) else { continue };
        let name = match platform {
            // Unicode and Windows names are UTF-16, big-endian; Macintosh names are 8-bit.
            0 | 3 => String::from_utf16_lossy(&bytes.as_chunks::<2>().0.iter().map(|&c| u16::from_be_bytes(c)).collect::<Vec<_>>()),
            1 => bytes.iter().map(|&b| b as char).collect(),
            _ => continue,
        };
        if !name.is_empty() && !names.contains(&name) { names.push(name); }
    }
    (!names.is_empty()).then_some(names)
}

#[cfg(windows)]
thread_local! {
    /// Whether each face that was tried is installed, so that each face is checked once.
    pub(super) static FACES: std::cell::RefCell<std::collections::HashMap<String, bool>> = Default::default();
    /// Set once the "no listed face is installed" line is in the log.
    static FALLBACK_LOGGED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub struct Canvas {
    #[cfg(windows)]
    pub dc: HANDLE,
    #[cfg(windows)]
    bmp: HANDLE,
    #[cfg(windows)]
    old: HANDLE,
    #[cfg(windows)]
    bits: *mut u32,
    #[cfg(not(windows))]
    buf: Vec<u32>,
    #[cfg(not(windows))]
    pub texts: Vec<TextCmd>,
    #[cfg(not(windows))]
    pub images: Vec<ImageCmd>,
    pub w: i32,
    pub h: i32,
    pub(super) mask: Vec<u8>,
}

/// A GDI font selected into the canvas; restores the previous font when dropped.
#[cfg(windows)]
pub(super) struct Selected {
    dc: HANDLE,
    font: HANDLE,
    old: HANDLE,
}

#[cfg(windows)]
impl Drop for Selected {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.font);
        }
    }
}

/// Coverage of a rounded rectangle, for `paint`.
fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> impl Fn(f32, f32) -> f32 {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    move |px, py| {
        let qx = (px - (x + w / 2.0)).abs() - (w / 2.0 - r);
        let qy = (py - (y + h / 2.0)).abs() - (h / 2.0 - r);
        let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
        0.5 - d
    }
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Option<Canvas> {
        if w <= 0 || h <= 0 || w > 4096 || h > 4096 { return None; }
        let count = (w as usize).checked_mul(h as usize)?;
        let mut mask = Vec::new();
        mask.try_reserve_exact(count).ok()?;
        mask.resize(count, 0);
        #[cfg(windows)]
        unsafe {
            let bi = BITMAPINFOHEADER { size: 40, width: w, height: -h, planes: 1, bit_count: 32, compression: 0,
                size_image: 0, xppm: 0, yppm: 0, clr_used: 0, clr_important: 0 };
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() { crate::runtime::log("GDI CreateCompatibleDC failed"); return None; }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(dc, &bi, 0, &mut bits, std::ptr::null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                crate::runtime::log("GDI CreateDIBSection failed");
                if !bmp.is_null() { DeleteObject(bmp); }
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp);
            if old.is_null() || old as isize == -1 {
                crate::runtime::log("GDI SelectObject failed");
                DeleteObject(bmp); DeleteDC(dc); return None;
            }
            SetBkMode(dc, 1); // TRANSPARENT
            std::ptr::write_bytes(bits as *mut u32, 0, count);
            Some(Canvas { dc, bmp, old, bits: bits as *mut u32, w, h, mask })
        }
        #[cfg(not(windows))]
        {
            let mut buf = Vec::new();
            buf.try_reserve_exact(count).ok()?;
            buf.resize(count, 0);
            Some(Canvas { buf, texts: Vec::new(), images: Vec::new(), w, h, mask })
        }
    }

    pub(crate) fn px(&mut self) -> &mut [u32] {
        #[cfg(windows)]
        { unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) } }
        #[cfg(not(windows))]
        { &mut self.buf }
    }

    /// Paints coverage `cov(x, y)` in 0..=1 (centre of pixel) with `color(x, y)`, composited
    /// over what is there (source-over): the color's alpha decides how much shows through.
    pub(super) fn paint(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, color: impl Fn(f32, f32) -> Color, cov: impl Fn(f32, f32) -> f32) {
        let (w, h) = (self.w, self.h);
        let xs = (x0.floor() as i32).max(0);
        let xe = (x1.ceil() as i32).min(w);
        let ys = (y0.floor() as i32).max(0);
        let ye = (y1.ceil() as i32).min(h);
        for y in ys..ye {
            for x in xs..xe {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let k = cov(fx, fy).clamp(0.0, 1.0);
                if k <= 0.0 {
                    continue;
                }
                let c = color(fx, fy);
                let s = k * c.a as f32 / 255.0;
                if s <= 0.0 {
                    continue;
                }
                let i = (y * w + x) as usize;
                let p = self.px()[i];
                let under = self.mask[i] as f32 / 255.0;
                let out = s + under * (1.0 - s);
                let (new, old) = (s / out, under * (1.0 - s) / out);
                let mix = |o: u32, n: u8| ((n as f32 * new + o as f32 * old + 0.5) as u32).min(255);
                let r = mix((p >> 16) & 255, c.r);
                let g = mix((p >> 8) & 255, c.g);
                let b = mix(p & 255, c.b);
                self.px()[i] = (r << 16) | (g << 8) | b;
                self.mask[i] = (out * 255.0 + 0.5) as u8;
            }
        }
    }

    pub fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
        self.paint(x, y, x + w, y + h, |_, _| c, rounded(x, y, w, h, r));
    }

    /// A rounded rectangle filled with a solid color or a gradient laid over it.
    pub fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, f: &Fill) {
        self.paint(x, y, x + w, y + h, f.sampler(x, y, w, h), rounded(x, y, w, h, r));
    }

    pub(super) fn disc(&mut self, cx: f32, cy: f32, r: f32, color: impl Fn(f32, f32) -> Color) {
        self.paint(cx - r - 1.0, cy - r - 1.0, cx + r + 1.0, cy + r + 1.0, color, |px, py| {
            r + 0.5 - ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
        });
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, c: Color) {
        self.disc(cx, cy, r, |_, _| c);
    }

    /// A ring of outer radius `r`; the inside stays as it was.
    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, width: f32, c: Color) {
        let inner = r - width;
        self.paint(cx - r - 1.0, cy - r - 1.0, cx + r + 1.0, cy + r + 1.0, |_, _| c, |px, py| {
            let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            (r + 0.5 - d).min(d - inner + 0.5)
        });
    }

    /// A trophy: cup with handles, stem and base, inside a circle of radius `r`.
    pub fn trophy(&mut self, cx: f32, cy: f32, r: f32, fg: Color) {
        for side in [-1.0, 1.0] {
            self.ring(cx + side * 0.36 * r, cy - 0.22 * r, 0.2 * r, 0.1 * r, fg);
        }
        self.rrect(cx - 0.36 * r, cy - 0.5 * r, 0.72 * r, 0.62 * r, 0.3 * r, fg);
        self.rrect(cx - 0.36 * r, cy - 0.5 * r, 0.72 * r, 0.2 * r, 0.0, fg);
        self.rrect(cx - 0.07 * r, cy + 0.05 * r, 0.14 * r, 0.3 * r, 0.0, fg);
        self.rrect(cx - 0.3 * r, cy + 0.32 * r, 0.6 * r, 0.14 * r, 0.04 * r, fg);
    }

    /// HUB18: shared outline trophy for sidebar and navigation; no solid cup fill.
    pub fn trophy_outline(&mut self, cx:f32, cy:f32, r:f32, fg:Color) {
        dashboard::sidebar_trophy(self,cx,cy,r,fg);
    }

    /// A check mark drawn as two thick strokes.
    pub fn check(&mut self, cx: f32, cy: f32, r: f32, c: Color) {
        let t = 0.13 * r;
        let seg = |s: &mut Canvas, ax: f32, ay: f32, bx: f32, by: f32| {
            s.paint(ax.min(bx) - t, ay.min(by) - t, ax.max(bx) + t, ay.max(by) + t, |_, _| c, |px, py| {
                let (dx, dy) = (bx - ax, by - ay);
                let k = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                t + 0.5 - ((px - ax - k * dx).powi(2) + (py - ay - k * dy).powi(2)).sqrt()
            });
        };
        seg(self, cx - 0.45 * r, cy + 0.0 * r, cx - 0.12 * r, cy + 0.33 * r);
        seg(self, cx - 0.12 * r, cy + 0.33 * r, cx + 0.48 * r, cy - 0.3 * r);
    }

    /// The outline of a rectangle, `t` wide, inside (x, y, w, h); the inside stays as it was.
    pub fn outline(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, c: Color) {
        self.rrect(x, y, w, t, 0.0, c);
        self.rrect(x, y + h - t, w, t, 0.0, c);
        self.rrect(x, y + t, t, h - 2.0 * t, 0.0, c);
        self.rrect(x + w - t, y + t, t, h - 2.0 * t, 0.0, c);
    }

    /// A gear of eight teeth with a hole and a hub, `k` = size factor (radius about 11k).
    pub fn gear(&mut self, cx: f32, cy: f32, k: f32, c: Color) {
        let teeth: Vec<(f32, f32)> = (0..8).map(|i| {
            let a = i as f32 * std::f32::consts::TAU / 8.0;
            (cx + a.cos() * 8.0 * k, cy + a.sin() * 8.0 * k)
        }).collect();
        let r = 11.0 * k + 1.0;
        self.paint(cx - r, cy - r, cx + r, cy + r, |_, _| c, |px, py| {
            let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            let tooth = teeth.iter().map(|(tx, ty)| 2.5 * k + 0.5 - ((px - tx).powi(2) + (py - ty).powi(2)).sqrt()).fold(f32::MIN, f32::max);
            let rim = tooth.max(8.7 * k + 0.5 - d).min(d - 6.0 * k + 0.5);
            let hub = (3.5 * k + 0.5 - d).min(d - 2.0 * k + 0.5);
            rim.max(hub)
        });
    }

    /// An icon scaled into a `size` square with rounded corners (area-averaged); `tint` turns it
    /// gray and multiplies it by the tint (for locked achievements).
    pub fn image(&mut self, icon: &Icon, x: f32, y: f32, size: f32, r: f32, tint: Option<Color>) {
        if icon.w == 0 || icon.h == 0 || icon.w.checked_mul(icon.h) != Some(icon.px.len()) { return; }
        let n = size.round().max(1.0) as usize;
        let (x0, y0) = (x.round() as i32, y.round() as i32);
        for ty in 0..n {
            for tx in 0..n {
                // source box of this target pixel
                let sx0 = tx * icon.w / n;
                let sx1 = ((tx + 1) * icon.w / n).max(sx0 + 1);
                let sy0 = ty * icon.h / n;
                let sy1 = ((ty + 1) * icon.h / n).max(sy0 + 1);
                let mut acc = [0f32; 4];
                for sy in sy0..sy1 {
                    for sx in sx0..sx1 {
                        let p = icon.px[sy * icon.w + sx];
                        let a = p[3] as f32;
                        for c in 0..3 {
                            acc[c] += p[c] as f32 * a;
                        }
                        acc[3] += a;
                    }
                }
                if acc[3] <= 0.0 {
                    continue;
                }
                let cnt = ((sx1 - sx0) * (sy1 - sy0)) as f32;
                let (mut b, mut g, mut rr) = (acc[0] / acc[3], acc[1] / acc[3], acc[2] / acc[3]);
                if let Some(t) = tint {
                    let l = 0.3 * rr + 0.59 * g + 0.11 * b;
                    b = l * t.b as f32 / 255.0;
                    g = l * t.g as f32 / 255.0;
                    rr = l * t.r as f32 / 255.0;
                }
                let alpha = acc[3] / cnt / 255.0;
                // rounded-square coverage
                let (cx, cy) = (tx as f32 + 0.5 - n as f32 / 2.0, ty as f32 + 0.5 - n as f32 / 2.0);
                let half = n as f32 / 2.0 - r;
                let (qx, qy) = (cx.abs() - half, cy.abs() - half);
                let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
                let k = (0.5 - d).clamp(0.0, 1.0) * alpha;
                let (px, py) = (x0 + tx as i32, y0 + ty as i32);
                if k > 0.0 && px >= 0 && py >= 0 && px < self.w && py < self.h {
                    let col = Color { r: rr as u8, g: g as u8, b: b as u8, a: 255 };
                    let fx = px as f32;
                    let fy = py as f32;
                    self.paint(fx, fy, fx + 1.0, fy + 1.0, |_, _| col, |_, _| k);
                }
            }
        }
    }

    /// Selects the first installed face of `font` (CJK text uses a CJK face) at `px` pixels,
    /// then the first installed face of `FALLBACK_FACES`.
    #[cfg(windows)]
    pub(super) fn font(&mut self, s: &str, px: f32, font: &Font) -> Option<Selected> {
        let cjk = s.chars().any(|ch| matches!(ch as u32, 0x3000..=0x30ff | 0x3400..=0x9fff | 0xac00..=0xd7af));
        let wanted: Vec<&str> = if cjk {
            use crate::locale::{self, Locale};
            let lang = if s.chars().any(|ch| matches!(ch as u32, 0xac00..=0xd7af)) { Locale::Ko }
                else if s.chars().any(|ch| matches!(ch as u32, 0x3040..=0x30ff)) { Locale::Ja }
                else if matches!(locale::active(), Locale::ZhCn | Locale::ZhTw | Locale::Ja) { locale::active() }
                else { locale::ui() };
            match lang {
                Locale::ZhCn => vec!["Microsoft YaHei UI", "Microsoft YaHei", "Noto Sans CJK SC"],
                Locale::ZhTw => vec!["Microsoft JhengHei UI", "Microsoft JhengHei", "Noto Sans CJK TC"],
                Locale::Ja => vec!["Yu Gothic UI", "Meiryo", "MS Gothic", "Noto Sans CJK JP"],
                Locale::Ko => vec!["Malgun Gothic", "Noto Sans CJK KR"],
                _ => vec![],
            }
        } else {
            font.faces().collect()
        };
        let mut faces: Vec<&str> = Vec::new();
        for face in wanted.into_iter().chain(FALLBACK_FACES) {
            if !faces.iter().any(|f| f.eq_ignore_ascii_case(face)) { faces.push(face); }
        }
        for (i, face) in faces.iter().enumerate() {
            let last = i + 1 == faces.len();
            let known = FACES.with(|f| f.borrow().get(*face).copied());
            if !last && known == Some(false) { continue; }
            unsafe {
                let name = wide(face);
                // FF_SWISS | VARIABLE_PITCH: if GDI must substitute, it picks a sans-serif face.
                let f = CreateFontW(-(px.round() as i32), 0, 0, 0, font.weight as i32, 0, 0, 0, 1, 0, 0, 5, 0x22, name.as_ptr());
                if f.is_null() { continue; }
                let old = SelectObject(self.dc, f);
                if old.is_null() || old as isize == -1 { DeleteObject(f); continue; }
                let selected = Selected { dc: self.dc, font: f, old };
                // Keep this face only if it is installed. The last face is kept whatever GDI gives.
                if known == Some(true) { return Some(selected); }
                let (installed, got) = if known.is_none() { selected_face_is(self.dc, face) } else { (false, String::new()) };
                if known.is_none() {
                    FACES.with(|f| f.borrow_mut().insert((*face).to_owned(), installed));
                    if installed {
                        if i > 0 { crate::runtime::log(&format!("font: using {face}")); }
                    } else {
                        crate::runtime::log(&format!("font: {face} is not installed (GDI substitutes {got})"));
                    }
                }
                if installed || last {
                    if !installed && !FALLBACK_LOGGED.replace(true) {
                        crate::runtime::log("font: no listed face is installed; using what GDI substitutes");
                    }
                    return Some(selected);
                }
            }
        }
        None
    }

    /// Text in a box; `fmt` is a DrawText format (DT_*). Text keeps the mask of what is under it;
    /// a translucent color is blended with what was there.
    pub fn text(&mut self, s: &str, x: f32, y: f32, w: f32, h: f32, size: f32, font: &Font, c: Color, fmt: u32) {
        if s.is_empty() || c.a == 0 { return; }
        let s = if font.uppercase { s.to_uppercase() } else { s.to_owned() };
        #[cfg(windows)]
        {
            let Some(_font) = self.font(&s, size * font.scale, font) else { return };
            let rect = RECT { left: x as i32, top: y as i32, right: (x + w) as i32, bottom: (y + h) as i32 };
            let before = (c.a < 255).then(|| self.region(rect));
            unsafe {
                SetTextColor(self.dc, (c.b as u32) << 16 | (c.g as u32) << 8 | c.r as u32);
                let mut r = rect;
                let t = wide(&s);
                DrawTextW(self.dc, t.as_ptr(), (t.len()-1) as i32, &mut r, fmt | DT_NOPREFIX);
                GdiFlush(); // synchronize GDI writes before CPU pixel access
            }
            if let Some(before) = before {
                let a = c.a as u32;
                for (i, old) in self.indices(rect).zip(before) {
                    let new = self.px()[i];
                    let mix = |sh: u32| ((((new >> sh) & 255) * a + ((old >> sh) & 255) * (255 - a) + 127) / 255) << sh;
                    self.px()[i] = mix(16) | mix(8) | mix(0);
                }
            }
        }
        #[cfg(not(windows))]
        {
            self.texts.push(TextCmd {
                text: s,
                face: font.face.clone(),
                weight: font.weight,
                x,
                y,
                w,
                h,
                size: size * font.scale,
                color: c,
                fmt,
            });
        }
    }

    /// Width of one line of text, in pixels.
    pub fn measure(&mut self, s: &str, size: f32, font: &Font) -> f32 {
        let s = if font.uppercase { s.to_uppercase() } else { s.to_owned() };
        #[cfg(windows)]
        {
            let Some(_font) = self.font(&s, size * font.scale, font) else { return 0.0 };
            let mut r = RECT::default();
            let t = wide(&s);
            unsafe { DrawTextW(self.dc, t.as_ptr(), (t.len()-1) as i32, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX) };
            (r.right - r.left) as f32
        }
        #[cfg(not(windows))]
        {
            // Conservative proportional width estimate for PengVIn's HUD font.
            s.chars().count() as f32 * size * font.scale * 0.56
        }
    }

    /// Pixel indices of `r`, clipped to the canvas, row by row.
    #[cfg(windows)]
    fn indices(&self, r: RECT) -> impl Iterator<Item = usize> {
        let w = self.w;
        let (x0, x1) = (r.left.clamp(0, w), r.right.clamp(0, w));
        let (y0, y1) = (r.top.clamp(0, self.h), r.bottom.clamp(0, self.h));
        (y0..y1).flat_map(move |y| (x0..x1).map(move |x| (y * w + x) as usize))
    }

    #[cfg(windows)]
    fn region(&mut self, r: RECT) -> Vec<u32> {
        unsafe { GdiFlush() };
        let idx: Vec<usize> = self.indices(r).collect();
        let px = self.px();
        idx.into_iter().map(|i| px[i]).collect()
    }

    /// Premultiplies colours by the mask; call once, after all drawing.
    pub fn finish(&mut self) {
        #[cfg(windows)]
        {
            unsafe { GdiFlush() };
            for i in 0..(self.w * self.h) as usize {
                let a = self.mask[i] as u32;
                let p = self.px()[i];
                let pm = |c: u32| (c * a + 127) / 255;
                self.px()[i] = a << 24 | pm((p >> 16) & 255) << 16 | pm((p >> 8) & 255) << 8 | pm(p & 255);
            }
        }
    }

    /// Straight-alpha RGBA8 bytes for GPU overlay upload (Linux / PengVIn).
    /// Unlike Windows `UpdateLayeredWindow` (premultiplied BGRA), PengVIn's
    /// `Overlay::canvas_update` expects straight-alpha RGBA8, and text is
    /// recorded in `self.texts` to be drawn via `Overlay::draw_text`.
    #[cfg(not(windows))]
    pub fn to_rgba(&self) -> Vec<u8> {
        let n = (self.w * self.h) as usize;
        let mut out = Vec::with_capacity(n * 4);
        for i in 0..n {
            let p = self.buf[i];
            let r = ((p >> 16) & 255) as u8;
            let g = ((p >> 8) & 255) as u8;
            let b = (p & 255) as u8;
            let a = self.mask[i];
            out.extend_from_slice(&[r, g, b, a]);
        }
        out
    }

    /// Straight-alpha BGRA rows over a dark checker, for looking at a render outside the game.
    pub fn to_bmp(&mut self) -> Vec<u8> {
        let (w, h) = (self.w as usize, self.h as usize);
        let mut out = Vec::with_capacity(54 + w * h * 4);
        let size = (54 + w * h * 4) as u32;
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0]);
        out.extend_from_slice(&(w as i32).to_le_bytes());
        out.extend_from_slice(&(-(h as i32)).to_le_bytes());
        out.extend_from_slice(&[1, 0, 32, 0, 0, 0, 0, 0]);
        out.extend_from_slice(&[0; 20]);
        for y in 0..h {
            for x in 0..w {
                let p = self.px()[y * w + x];
                let a = (p >> 24) as f32 / 255.0;
                let bg = if (x / 16 + y / 16) % 2 == 0 { 90.0 } else { 140.0 };
                for sh in [0, 8, 16] {
                    out.push((((p >> sh) & 255) as f32 + bg * (1.0 - a)) as u8);
                }
                out.push(255);
            }
        }
        out
    }
}

#[cfg(windows)]
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
}
pub use gdi::Canvas;
#[cfg(all(windows,test))]
use gdi::{file_names,names_match,FACES};

pub const DT_CENTER: u32 = 0x1;
pub const DT_RIGHT: u32 = 0x2;
pub const DT_VCENTER: u32 = 0x4;
pub const DT_WORDBREAK: u32 = 0x10;
pub const DT_SINGLELINE: u32 = 0x20;
pub const DT_CALCRECT: u32 = 0x400;
pub const DT_NOPREFIX: u32 = 0x800;
pub const DT_END_ELLIPSIS: u32 = 0x8000;
const LINE: u32 = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;

// Compact edge-docked drawer; logical coordinates at 1080p.
pub const PANEL_W: f32 = 344.0;
pub const PANEL_H: f32 = 1080.0;
pub const TOAST_W: f32 = 420.0;
pub const TOAST_H: f32 = 92.0;
pub const PER_PAGE: usize = 12;
const WRAP: u32 = DT_WORDBREAK | DT_END_ELLIPSIS;
const ROW_TOP: f32 = 182.0;
const ROW_H: f32 = 70.0;
const FOOTER_H: f32 = 46.0;

pub fn pages() -> usize { LIST.len().div_ceil(PER_PAGE) }

// Keep the full client height (within the existing DIB safety limit).
pub fn drawer_geometry(w: f32, h: f32) -> (f32, i32) {
    let height = h.clamp(1.0, 4096.0).round() as i32;
    let s = (height as f32 / PANEL_H).min(w.max(1.0) / PANEL_W);
    (s, height)
}

pub fn fit_scale(w: f32, h: f32, base_w: f32, base_h: f32) -> f32 {
    (h / 1080.0).min(w / 1920.0 * 1.35).min(2.0)
        .min((w - 16.0).max(1.0) / base_w)
        .min((h - 16.0).max(1.0) / base_h)
}

/// Arrows and the settings symbols: a plain face that has these glyphs, whatever the theme.
fn symbols() -> Font {
    Font { face: "Segoe UI".into(), weight: 400, scale: 1.0, uppercase: false }
}

/// Compact toast: themed surface, original icon, no glow or decorative effects.
pub fn toast(id: usize, icon: Option<&Icon>, s: f32, theme: &Theme) -> Option<Canvas> {
    toast_with_preview(id, icon, s, false, theme)
}
pub fn toast_with_preview(id: usize, icon: Option<&Icon>, s: f32, preview: bool, theme: &Theme) -> Option<Canvas> {
    let (name, score, how) = crate::locale::entry(id);
    let (t, f) = (&theme.toast, &theme.fonts);
    let mut c = Canvas::new((TOAST_W*s).round() as i32, (TOAST_H*s).round() as i32)?;
    c.fill(0.0, 0.0, TOAST_W*s, TOAST_H*s, t.radius*s, &t.background);
    match icon {
        Some(i) => c.image(i, 14.0*s, 17.0*s, 58.0*s, t.icon_radius*s, None),
        None => {
            #[cfg(not(windows))]
            if id < crate::state::COUNT {
                c.images.push(ImageCmd {
                    id,
                    x: 14.0 * s,
                    y: 17.0 * s,
                    size: 58.0 * s,
                    earned: true,
                });
            } else {
                c.circle(43.0*s, 46.0*s, 24.0*s, t.accent);
                c.trophy(43.0*s, 46.0*s, 21.0*s, t.on_accent);
            }
            #[cfg(windows)]
            {
                c.circle(43.0*s, 46.0*s, 24.0*s, t.accent);
                c.trophy(43.0*s, 46.0*s, 21.0*s, t.on_accent);
            }
        }
    }
    let label = if preview { crate::settings::tr("Notification preview","Notificação de teste") } else { crate::locale::text(crate::locale::Word::Unlocked) };
    c.text(label, 84.0*s, 9.0*s, 252.0*s, 19.0*s, 12.0*s, &f.label, t.label, LINE);
    let points = format!("{score} G");
    if t.score_background.a > 0 {
        // A pill hugging the score, right-aligned where the plain score would end.
        let (pad, ph) = (9.0*s, 21.0*s);
        let pw = c.measure(&points, 13.0*s, &f.strong) + 2.0*pad;
        let px = 406.0*s - pw;
        c.rrect(px, 8.0*s, pw, ph, ph/2.0, t.score_background);
        c.text(&points, px, 8.0*s, pw, ph, 13.0*s, &f.strong, t.score, LINE | DT_CENTER);
    } else {
        c.text(&points, 341.0*s, 9.0*s, 65.0*s, 19.0*s, 13.0*s, &f.strong, t.score, LINE | DT_RIGHT);
    }
    c.text(&name, 84.0*s, 29.0*s, 322.0*s, 25.0*s, 19.0*s, &f.strong, t.title, LINE);
    c.text(&how, 84.0*s, 55.0*s, 322.0*s, 30.0*s, 12.0*s, &f.body, t.text, WRAP);
    c.finish();
    Some(c)
}

/// The drawer's background and the edge line on its inner side (away from the window edge).
fn surface(c: &mut Canvas, s: f32, height: i32, t: &Panel, right_side: bool) {
    c.fill(0.0, 0.0, PANEL_W*s, height as f32, 0.0, &t.background);
    let x = if right_side { 0.0 } else { (PANEL_W-1.0)*s };
    c.rrect(x, 0.0, s, height as f32, 0.0, t.edge);
}

/// Full-height sidebar, no floating container or card backgrounds.
pub fn list(p: &Progress, icons: &[Option<Icon>], page: usize, s: f32, height: i32, theme: &Theme) -> Option<Canvas> {
    list_with_hint(p, icons, page, s, height, true, &crate::settings::Preferences::default(), theme)
}
pub fn list_with_hint(p: &Progress, icons: &[Option<Icon>], page: usize, s: f32, height: i32, controller_hint: bool, prefs: &crate::settings::Preferences, theme: &Theme) -> Option<Canvas> {
    if !s.is_finite() || s <= 0.0 { return None; }
    let page = page.min(pages().saturating_sub(1));
    let mut c = Canvas::new((PANEL_W*s).round().max(1.0) as i32, height)?;
    let h = height as f32 / s;
    let (t, f) = (&theme.panel, &theme.fonts);
    surface(&mut c, s, height, t, prefs.right_side);
    // The background as it is at each pixel, for cutouts that must match it exactly.
    let backdrop = t.background.sampler(0.0, 0.0, PANEL_W*s, height as f32);
    let (n, score) = p.unlocked();
    navigation(&mut c, s, controller_hint, prefs, false, theme);
    let ps=prefs.effective_interface()==3;
    let label=if ps{crate::settings::new_text("Trophies","Troféus")}else{crate::locale::text(crate::locale::Word::Title)};
    c.text(label, 16.0*s, 62.0*s, 312.0*s, 31.0*s, 23.0*s, &f.title, t.title, LINE);
    if ps {
        let mut total=[1usize,0,0,0];let mut earned=[usize::from(n==LIST.len()),0,0,0];
        for (i,a) in LIST.iter().enumerate(){let g=trophy_grade(a.1);total[g]+=1;if p.items[i].unlocked_at!=0{earned[g]+=1;}}
        for g in 0..4{let x=16.0+g as f32*78.0;c.trophy_outline((x+10.0)*s,117.0*s,17.0*s,trophy_color(g));c.text(&format!("{}/{}",earned[g],total[g]),(x+23.0)*s,105.0*s,55.0*s,24.0*s,13.0*s,&f.strong,t.text,LINE);}
    }else{
    c.ring(29.0*s, 117.0*s, 13.0*s, 2.0*s, t.accent);
    c.text("G", 17.0*s, 105.0*s, 24.0*s, 24.0*s, 13.0*s, &f.strong, t.text, LINE | DT_CENTER);
    c.text(&format!("{score} / {}", crate::data::total_score()), 49.0*s, 105.0*s, 112.0*s, 24.0*s, 15.0*s, &f.strong, t.text, LINE);
    c.ring(186.0*s, 117.0*s, 13.0*s, 2.0*s, t.accent);
    c.trophy_outline(186.0*s, 117.0*s, 14.0*s, t.text);
    c.text(&format!("{n} / {}", LIST.len()), 206.0*s, 105.0*s, 122.0*s, 24.0*s, 15.0*s, &f.strong, t.text, LINE);
    }
    c.rrect(16.0*s, 140.0*s, 312.0*s, 3.0*s, 1.5*s, t.track);
    if n > 0 { c.rrect(16.0*s, 140.0*s, 312.0*s*n as f32/LIST.len() as f32, 3.0*s, 1.5*s, t.accent); }
    c.text(crate::locale::text(crate::locale::Word::All), 16.0*s, 152.0*s, 312.0*s, 23.0*s, 13.0*s, &f.label, t.label, LINE);
    for slot in 0..PER_PAGE {
        let i = page * PER_PAGE + slot;
        if i >= LIST.len() {
            if ps && i==LIST.len(){let y=ROW_TOP+slot as f32*ROW_H;let done=n==LIST.len();let col=trophy_color(0);
                c.trophy_outline(33.0*s,(y+25.0)*s,32.0*s,col);
                c.text(crate::settings::new_text("Platinum","Platina"),62.0*s,(y+4.0)*s,210.0*s,21.0*s,14.0*s,&f.strong,t.text,LINE);
                c.trophy_outline(315.0*s,(y+14.0)*s,19.0*s,col);
                c.text(crate::settings::new_text("Unlock all original achievements","Desbloqueie todas as conquistas originais"),62.0*s,(y+26.0)*s,266.0*s,27.0*s,12.0*s,&f.body,t.muted,WRAP);
                c.rrect(62.0*s,(y+59.0)*s,266.0*s,2.0*s,s,t.track);
                if done{c.rrect(62.0*s,(y+59.0)*s,266.0*s,2.0*s,s,t.accent);}
            }break;
        }
        let (name, pts, how) = crate::locale::entry(i);
        let e = p.items[i];
        let done = e.unlocked_at != 0;
        let y = ROW_TOP + slot as f32 * ROW_H;
        let (ix, iy, sz) = (16.0*s, (y+8.0)*s, 34.0*s);
        if let Some(Some(icon)) = icons.get(i) { c.image(icon, ix, iy, sz, t.icon_radius*s, (!done).then_some(t.locked_icon)); }
        else if done { c.trophy_outline(ix+sz/2.0, iy+sz/2.0, 15.0*s, t.text); }
        else { c.text("—", ix, iy, sz, sz, 13.0*s, &f.strong, t.muted, LINE | DT_CENTER); }
        if done {
            c.disc(47.0*s, (y+40.0)*s, 7.0*s, |x, y| backdrop(x, y).opaque());
            c.circle(47.0*s, (y+40.0)*s, 6.0*s, t.accent);
            c.check(47.0*s, (y+40.0)*s, 6.0*s, t.on_accent);
        }
        c.text(&name, 62.0*s, (y+4.0)*s, 210.0*s, 21.0*s, 14.0*s, &f.strong, t.text, LINE);
        if ps {c.trophy_outline(315.0*s,(y+14.0)*s,19.0*s,trophy_color(trophy_grade(pts)));}else{c.text(&format!("{pts} G"), 275.0*s, (y+4.0)*s, 53.0*s, 21.0*s, 13.0*s, &f.body, if done { t.accent_text } else { t.muted }, LINE | DT_RIGHT);}
        c.text(&how, 62.0*s, (y+26.0)*s, 266.0*s, 27.0*s, 12.0*s, &f.body, t.muted, WRAP);
        let pct = if done { 100 } else { e.pct.min(100) };
        let bar_w = if pct > 0 && !done { 220.0 } else { 266.0 };
        c.rrect(62.0*s, (y+59.0)*s, bar_w*s, 2.0*s, 1.0*s, t.track);
        if pct > 0 { c.rrect(62.0*s, (y+59.0)*s, bar_w*s*pct as f32/100.0, 2.0*s, 1.0*s, t.accent); }
        if pct > 0 && !done { c.text(&format!("{pct}%"), 284.0*s, (y+53.0)*s, 44.0*s, 14.0*s, 11.0*s, &f.body, t.muted, LINE | DT_RIGHT); }
    }
    let fy = h - FOOTER_H;
    c.rrect(16.0*s, fy*s, 312.0*s, s, 0.0, t.divider);
    c.text(&format!("{} / {}", page+1, pages()), 16.0*s, (fy+9.0)*s, 312.0*s, 26.0*s, 14.0*s, &f.strong, t.text, LINE | DT_CENTER);
    c.finish();
    Some(c)
}

pub(crate) fn trophy_grade(score:u32)->usize {if score>=40{1}else if score>=20{2}else{3}}
pub(crate) fn trophy_color(g:usize)->Color {let (r,g,b)=[(180,199,230),(215,180,100),(192,200,211),(187,132,89)][g.min(3)];Color{r,g,b,a:255}}
pub(crate) fn button_label(mask:u16,ps:bool)->String {
    use crate::settings as cfg;
    if !ps{return cfg::controller_name(mask);}
    if mask==0{return cfg::controller_name(mask);}
    [(cfg::GUIDE,"PS"),(0x100,"L1"),(0x200,"R1"),(0x10,"Options"),(0x20,"Share"),(0x40,"L3"),(0x80,"R3"),(1,"D-Pad ↑"),(2,"D-Pad ↓"),(4,"D-Pad ←"),(8,"D-Pad →"),(0x1000,"×"),(0x2000,"○"),(0x4000,"□"),(0x8000,"△")].into_iter().filter_map(|(bit,name)|(mask&bit!=0).then_some(name)).collect::<Vec<_>>().join(" + ")
}
fn pad_tokens(mask:u16,ps:bool)->Vec<String>{
    let prefix=if ps{"ps_"}else{"xb_"};
    [(0x400,"Guide"),(0x100,"LB"),(0x200,"RB"),(0x10,"Menu"),(0x20,"View"),(0x40,"LS"),(0x80,"RS"),(1,"D-Up"),(2,"D-Down"),(4,"D-Left"),(8,"D-Right"),(0x1000,"A"),(0x2000,"B"),(0x4000,"X"),(0x8000,"Y")].into_iter().filter_map(|(bit,name)|(mask&bit!=0).then(||format!("{prefix}{name}"))).collect()
}
fn key_tokens(code:usize)->Vec<String>{crate::settings::shortcut_name(code).split(" + ").map(|x|format!("pc_{x}")).collect()}
fn prompt_width(tokens:&[String],label:&str)->f32 {
    if !tokens.is_empty()&&tokens.len()<=4&&tokens.iter().all(|x|crate::prompts::get(x).is_some()) { tokens.len() as f32*25.0+(tokens.len()-1) as f32*3.0 }
    else {(label.chars().count() as f32*5.5+8.0).clamp(24.0,112.0)}
}
fn prompt(c:&mut Canvas,x:f32,y:f32,s:f32,tokens:&[String],label:&str,w:f32,theme:&Theme){
    if !tokens.is_empty()&&tokens.len()<=4&&tokens.iter().all(|x|crate::prompts::get(x).is_some()){
        for (i,k) in tokens.iter().enumerate(){if let Some(icon)=crate::prompts::get(k){c.image(icon,(x+i as f32*28.0)*s,y*s,25.0*s,0.0,None);}}
    }else{
        let t=&theme.panel;
        c.rrect(x*s,(y+2.0)*s,w*s,21.0*s,3.0*s,t.keycap);
        c.text(label,(x+2.0)*s,(y+2.0)*s,(w-4.0)*s,21.0*s,if label.len()>18{9.0*s}else{11.0*s},&theme.fonts.strong,t.keycap_text,LINE|DT_CENTER);
    }
}
pub(crate) fn nav_items(p:&crate::settings::Preferences,controller:bool)->(Vec<String>,String,Vec<String>,String){
    if controller {(pad_tokens(p.achievements_pad,p.ps_icons()),button_label(p.achievements_pad,p.ps_icons()),pad_tokens(p.settings_pad,p.ps_icons()),button_label(p.settings_pad,p.ps_icons()))}
    else {(key_tokens(p.achievements_key),crate::settings::shortcut_name(p.achievements_key),key_tokens(p.settings_key),crate::settings::shortcut_name(p.settings_key))}
}
// Sidebar tab order: achievements, full Achievement Hub, settings.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum NavTarget { Tab(usize), Previous, Next }
impl NavTarget {
    pub fn resolve(self,current:usize)->usize {match self{Self::Tab(i)=>i.min(2),Self::Previous=>(current+2)%3,Self::Next=>(current+1)%3}}
}
pub(crate) fn nav_widths(p:&crate::settings::Preferences,controller:bool)->(f32,f32){
    let (l,ll,r,rl)=nav_items(p,controller);
    (prompt_width(&l,&ll).min(80.0),prompt_width(&r,&rl).min(80.0))
}
pub fn nav_target(p:&crate::settings::Preferences,controller:bool,x:f32,y:f32)->Option<NavTarget>{
    if !(8.0..40.0).contains(&y){return None;}
    let (lw,rw)=nav_widths(p,controller);let start=16.0+lw+5.0;
    if (16.0..start-2.5).contains(&x){return Some(NavTarget::Previous);}
    for i in 0..3 {let left=start+i as f32*47.0;if (left-2.5..left+44.5).contains(&x){return Some(NavTarget::Tab(i));}}
    let end=start+141.0;
    if (end-2.5..end+rw).contains(&x){Some(NavTarget::Next)}else{None}
}
fn nav_prompt(c:&mut Canvas,x:f32,s:f32,tokens:&[String],label:&str,w:f32,theme:&Theme){
    if prompt_width(tokens,label)<=w{prompt(c,x,10.0,s,tokens,label,w,theme);}
    else{let t=&theme.panel;c.rrect(x*s,12.0*s,w*s,21.0*s,3.0*s,t.keycap);c.text(label,(x+2.0)*s,12.0*s,(w-4.0)*s,21.0*s,9.0*s,&theme.fonts.strong,t.keycap_text,LINE|DT_CENTER);}
}
fn navigation(c:&mut Canvas,s:f32,controller:bool,p:&crate::settings::Preferences,settings:bool,theme:&Theme){
    navigation_at(c,s,0.0,controller,p,if settings{2}else{0},theme);
}
// Shared strip for sidebar, full Hub and Settings. x offset is in logical units.
fn navigation_at(c:&mut Canvas,s:f32,offset:f32,controller:bool,p:&crate::settings::Preferences,active_tab:usize,theme:&Theme){
    let t=&theme.panel;
    let (l,ll,r,rl)=nav_items(p,controller);let (lw,rw)=nav_widths(p,controller);
    nav_prompt(c,offset+16.0,s,&l,&ll,lw,theme);
    let start=offset+16.0+lw+5.0;
    for i in 0..3 {
        let x=start+i as f32*47.0;let active=i==active_tab;
        let (bg,fg)=if active{(t.tab_active,t.tab_active_text)}else{(t.tab,t.tab_text)};
        c.outline(x*s,10.0*s,42.0*s,25.0*s,s,t.tab_edge);
        c.rrect((x+1.0)*s,11.0*s,40.0*s,23.0*s,0.0,bg);
        match i {0=>c.trophy_outline((x+21.0)*s,22.5*s,17.0*s,fg),1=>{
            // Three list rows, aligned to the existing trophy and gear glyphs.
            for dy in [0.0f32,5.0,10.0]{c.rrect((x+12.0)*s,(16.5+dy)*s,3.0*s,2.0*s,s,fg);c.rrect((x+18.0)*s,(16.5+dy)*s,12.0*s,2.0*s,s,fg);}
        },_=>c.gear((x+21.0)*s,22.5*s,0.8*s,fg)}
    }
    nav_prompt(c,start+141.0,s,&r,&rl,rw,theme);
}

/// What the Interface page shows about themes.
pub struct ThemeRow<'a> {
    /// The active theme's name.
    pub name: &'a str,
    /// The active theme file's name without .ini; `None` for the built-in theme.
    pub file: Option<&'a str>,
    /// The last try to open the themes folder failed.
    pub folder_error: bool,
}

/// The settings pages: the root list of categories, or one category's rows.
pub fn preferences(p:&crate::settings::Preferences,page:usize,selected:usize,s:f32,height:i32,saved:bool,capture:Option<Option<usize>>,pad_capture:Option<u16>,capture_error:bool,capture_settings:usize,controller_hint:bool,_gate_installed:bool,theme:&Theme,themes:&ThemeRow)->Option<Canvas>{
    use crate::settings::{self as cfg,tr};
    let (t,f)=(&theme.panel,&theme.fonts);
    let sym=symbols();
    let mut c=Canvas::new((PANEL_W*s).round().max(1.0) as i32,height)?;
    let h=height as f32/s;
    surface(&mut c,s,height,t,p.right_side);
    navigation(&mut c,s,controller_hint,p,true,theme);
    c.text(cfg::title(page),16.0*s,62.0*s,312.0*s,31.0*s,23.0*s,&f.title,t.title,LINE);
    c.rrect(16.0*s,108.0*s,312.0*s,s,0.0,t.divider);
    // The selected row: its fill and marker, and the text colors on it.
    let highlight=|c:&mut Canvas,y:f32,rh:f32,inset:f32| {
        c.fill(8.0*s,y*s,328.0*s,rh*s,t.selection_radius*s,&t.selection);
        c.rrect(8.0*s,(y+inset)*s,2.0*s,(rh-2.0*inset)*s,0.0,t.selection_marker);
    };
    let colors=|on:bool| if on {(t.selection_text,t.selection_muted)} else {(t.text,t.muted)};
    if page==cfg::ROOT {
        let descriptions=[tr("Controller and keyboard shortcuts","Controle e atalhos do teclado"),tr("Unlock alerts and sounds","Avisos e sons de conquistas"),tr("Scale, opacity and theme","Escala, opacidade e tema"),tr("Automatic game pause","Pausa automática do jogo"),tr("Preferences only","Somente preferências")];
        let symbols=["⌨","♪","▣","◇","↺"];
        for i in 0..cfg::page_rows(page) {
            let y=cfg::row_top(page,i);
            if i==selected {highlight(&mut c,y,62.0,8.0);}
            let (text,muted)=colors(i==selected);
            let name=if i<4 {cfg::title(i+1)} else {tr("Restore defaults","Restaurar padrões")};
            c.text(symbols[i],16.0*s,(y+13.0)*s,30.0*s,32.0*s,20.0*s,&sym,muted,LINE|DT_CENTER);
            c.text(name,57.0*s,(y+8.0)*s,236.0*s,24.0*s,16.0*s,&f.strong,text,LINE);
            c.text(descriptions[i],57.0*s,(y+32.0)*s,240.0*s,20.0*s,12.0*s,&f.body,muted,LINE);
            if i<4 {c.text("›",302.0*s,(y+12.0)*s,26.0*s,32.0*s,23.0*s,&sym,muted,LINE|DT_CENTER);}
            c.rrect(16.0*s,(y+62.0)*s,312.0*s,s,0.0,t.divider);
        }
    } else {
        let on=|v:bool| if v {tr("On","Sim")}else{tr("Off","Não")};
        let reset=(tr("Restore defaults","Restaurar padrões"),String::new(),tr("This category only","Apenas esta categoria").to_owned());
        let theme_desc=match themes.file {Some(file)=>format!("{file}.ini"),None=>tr("Built-in or from the themes folder","Padrão ou da pasta themes").to_owned()};
        let folder_desc=if themes.folder_error {tr("Could not open the themes folder","Não foi possível abrir a pasta themes")} else {tr("Add, edit or share theme files","Adicione, edite ou compartilhe temas")};
        let seconds=p.notification_seconds();
        let entries:Vec<(&str,String,String)>=match page {
            1=>vec![
                (tr("Controller","Controle"),button_label(p.controller,p.ps_icons()),String::new()),
                (tr("Keyboard","Teclado"),cfg::shortcut_name(p.shortcut),String::new()),
                (tr("Controller","Controle"),button_label(p.achievements_pad,p.ps_icons()),String::new()),
                (tr("Keyboard","Teclado"),cfg::shortcut_name(p.achievements_key),String::new()),
                (tr("Controller","Controle"),button_label(p.settings_pad,p.ps_icons()),String::new()),
                (tr("Keyboard","Teclado"),cfg::shortcut_name(p.settings_key),String::new()),
                (tr("Controller icons","Ícones do controle"),p.prompt_label().into(),cfg::new_text("Automatic or manual controller icons","Ícones automáticos ou manuais").into()),
                (if p.controller==0{tr("Restore Xbox Guide","Restaurar Xbox Guide")}else{tr("Disable controller shortcut","Desativar atalho do controle")},String::new(),tr("Keyboard access stays available","O atalho do teclado permanece ativo").into()),reset],
            2=>vec![
                (tr("Unlock notifications","Notificações"),on(p.notifications).into(),tr("Show achievement alerts","Exibir avisos de conquistas").into()),
                (tr("Notification sound","Som de notificação"),on(p.sound).into(),tr("Play the achievement chime","Reproduzir som de conquista").into()),
                (tr("Volume","Volume"),format!("{}%",p.volume_pct()),tr("Notification audio","Áudio das notificações").into()),
                (tr("Test notification","Testar notificação"),String::new(),tr("Preview the current sound and alert","Prévia do aviso e som atuais").into()),
                (tr("Notification position","Posição da notificação"),p.position_label().into(),tr("Corner of the game window","Canto da janela do jogo").into()),
                (tr("Notification duration","Duração da notificação"),format!("{seconds} s"),tr("Time on screen","Tempo na tela").into()),
                (cfg::new_text("Notification style","Estilo da notificação"),p.notification_label().into(),cfg::new_text("Console style for unlocks and previews","Estilo para conquistas e prévias").into()),
                (cfg::new_text("Test variant","Tipo de teste"),p.preview_label().into(),cfg::new_text("Select a native test animation","Selecione uma animação nativa").into()),
                reset],
            3=>vec![
                (tr("Interface scale","Escala da interface"),format!("{}%",p.scale_pct()),tr("Relative to the game window","Relativa à janela do jogo").into()),
                (tr("Panel opacity","Opacidade do painel"),format!("{}%",p.opacity_pct()),tr("Sidebar transparency","Transparência da barra lateral").into()),
                (tr("Panel side","Lado do painel"),if p.right_side{tr("Right","Direita")}else{tr("Left","Esquerda")}.into(),tr("Edge of the game window","Borda da janela do jogo").into()),
                (tr("Theme","Tema"),crate::locale::theme_name(themes.name).to_owned(),theme_desc),
                (tr("Open themes folder","Abrir pasta themes"),String::new(),folder_desc.into()),
                (cfg::new_text("Interface style","Estilo da interface"),p.interface_label().into(),cfg::new_text("Gamerscore or local trophies","Gamerscore ou troféus locais").into()),
                reset],
            _=>vec![(tr("Automatic pause","Pausa automática"),on(p.pause).into(),tr("Applies next time you open","Vale na próxima abertura").into()),reset]
        };
        for (i,(name,value,desc)) in entries.iter().enumerate(){
            let y=cfg::row_top(page,i);
            let (text,muted)=colors(i==selected);
            let binding=page==1&&i<6;
            if binding {
                // Three action groups, each with its controller and keyboard bindings.
                if i%2==0 {
                    let group=[tr("Open / close overlay","Abrir / fechar painel"),tr("Go to achievements","Acessar conquistas"),tr("Go to settings","Acessar configurações")][i/2];
                    c.text(group,16.0*s,(y-24.0)*s,312.0*s,22.0*s,14.0*s,&f.strong,t.text,LINE);
                }
                if i==selected {highlight(&mut c,y,36.0,5.0);}
                c.text(name,22.0*s,(y+5.0)*s,103.0*s,26.0*s,13.0*s,&f.body,muted,LINE);
                let target=i/2==capture_settings;
                let capturing=target&&(if i%2==0{pad_capture.is_some()}else{capture.is_some()});
                let display=if !capturing{value.clone()}else if i%2==0 {match pad_capture{Some(0)=>tr("Press buttons...","Pressione os botões...").into(),Some(mask)=>button_label(mask,p.ps_icons()),None=>value.clone()}}else{match capture {Some(Some(code))=>cfg::shortcut_name(code),Some(None)=>tr("Press keys...","Pressione as teclas...").into(),None=>value.clone()}};
                // Controller/keycap artwork is reserved for the top navigation bar.
                // Keep bindings and live capture feedback as plain, right-aligned text.
                c.text(&display,126.0*s,(y+5.0)*s,174.0*s,26.0*s,if display.chars().count()>22{11.0*s}else{13.0*s},&f.body,text,LINE|DT_RIGHT);
                if !capturing{c.text("›",306.0*s,(y+5.0)*s,20.0*s,26.0*s,18.0*s,&sym,muted,LINE|DT_CENTER);}
                if i%2==1{c.rrect(16.0*s,(y+38.0)*s,312.0*s,s,0.0,t.divider);}
                continue;
            }
            if i==selected {highlight(&mut c,y,62.0,8.0);}
            let name_w=if value.is_empty(){284.0}else{cfg::value_arrow_x(page,i)-24.0};
            // Long names use a smaller size instead of an ellipsis, where that is enough.
            let size=if c.measure(name,15.0*s,&f.strong)>name_w*s {12.0} else {15.0};
            c.text(name,16.0*s,(y+5.0)*s,name_w*s,23.0*s,size*s,&f.strong,text,LINE);
            if value.is_empty() {
                c.text("›",302.0*s,(y+8.0)*s,26.0*s,32.0*s,23.0*s,&sym,muted,LINE|DT_CENTER);
            } else {
                let ax=cfg::value_arrow_x(page,i);
                c.text("‹",ax*s,(y+5.0)*s,20.0*s,23.0*s,18.0*s,&sym,muted,LINE|DT_CENTER);
                c.text(value,(ax+20.0)*s,(y+5.0)*s,(285.0-ax)*s,23.0*s,14.0*s,&f.body,text,LINE|DT_CENTER);
                c.text("›",305.0*s,(y+5.0)*s,23.0*s,23.0*s,18.0*s,&sym,muted,LINE|DT_CENTER);
            }
            c.text(desc,16.0*s,(y+31.0)*s,312.0*s,30.0*s,12.0*s,&f.body,muted,WRAP);
            c.rrect(16.0*s,(y+62.0)*s,312.0*s,s,0.0,t.divider);
        }
        if page==1 {
            let hint=if capture_error {tr("Reserved input. Try another shortcut.","Comando reservado. Tente outro atalho.")}else if pad_capture.is_some(){if p.ps_icons(){tr("Release to save · Circle or Esc cancels","Solte para salvar · Círculo ou Esc cancela")}else{tr("Release to save · B or Esc cancels","Solte para salvar · B ou Esc cancela")}}else if capture.is_some(){tr("Release keys to save · Esc to cancel","Solte para salvar · Esc cancela")}else{tr("Select shortcut to change it","Selecione o atalho para alterá-lo")};
            c.text(hint,16.0*s,(cfg::rows_end(page)+10.0)*s,312.0*s,36.0*s,12.0*s,&f.body,t.muted,WRAP);
        }
    }
    if !saved {c.text(tr("Could not save preferences","Não foi possível salvar"),16.0*s,(h-37.0)*s,312.0*s,26.0*s,12.0*s,&f.body,t.muted,LINE|DT_CENTER);}
    c.finish();Some(c)
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test] fn navigation_hit_targets() {
        let p=crate::settings::Preferences::default();
        for controller in [true,false] {
            let (lw,rw)=nav_widths(&p,controller);let start=16.0+lw+5.0;
            assert_eq!(nav_target(&p,controller,20.0,20.0),Some(NavTarget::Previous));
            for i in 0..3 {assert_eq!(nav_target(&p,controller,start+i as f32*47.0+21.0,20.0),Some(NavTarget::Tab(i)));}
            assert_eq!(nav_target(&p,controller,start+141.0+rw/2.0,20.0),Some(NavTarget::Next));
            assert_eq!(nav_target(&p,controller,130.0,55.0),None);
            assert!(start+141.0+rw<=PANEL_W-16.0);
        }
        assert_eq!(NavTarget::Next.resolve(0),1);assert_eq!(NavTarget::Next.resolve(1),2);assert_eq!(NavTarget::Next.resolve(2),0);
        assert_eq!(NavTarget::Previous.resolve(0),2);assert_eq!(NavTarget::Previous.resolve(1),0);assert_eq!(NavTarget::Previous.resolve(2),1);
    }
    #[test]
    fn drawer_covers_all_achievements_and_fits_client() {
        assert_eq!(pages(), 5);
        assert_eq!(LIST.len() - (pages()-1)*PER_PAGE, 6);
        assert!(ROW_TOP + PER_PAGE as f32 * ROW_H <= PANEL_H-FOOTER_H);
        for (w,h) in [(640.0,360.0),(1280.0,720.0),(1920.0,1080.0),(3840.0,2160.0),(600.0,1000.0),(300.0,1080.0),(7680.0,4320.0)] {
            let (s, height) = drawer_geometry(w,h);
            assert!(s>0.0 && (PANEL_W*s).round() <= w && height as f32 <= h);
            assert_eq!(height, h.min(4096.0) as i32);
            assert!(ROW_TOP+PER_PAGE as f32*ROW_H <= height as f32/s-FOOTER_H+0.01);
            let ts = fit_scale(w,h,TOAST_W,TOAST_H);
            assert!(ts>0.0 && TOAST_W*ts <= w-15.0 && TOAST_H*ts <= h-15.0);
        }
    }

    /// The premultiplied pixel a fill sampler predicts.
    fn premultiplied(c: Color) -> [u32; 4] {
        let pm = |v: u8| (v as u32 * c.a as u32 + 127) / 255;
        [c.a as u32, pm(c.r), pm(c.g), pm(c.b)]
    }

    fn channels(p: u32) -> [u32; 4] {
        [p >> 24, (p >> 16) & 255, (p >> 8) & 255, p & 255]
    }

    #[cfg(windows)]
    #[test]
    fn missing_faces_fall_back_to_an_installed_sans_serif_face() {
        let mut c = Canvas::new(8, 8).expect("canvas");
        // The names in the font file GDI selected: no substitution entry can change them.
        let names = |c: &mut Canvas, font: &Font| {
            let _selected = c.font("Aa", 16.0, font).expect("a font");
            unsafe { file_names(c.dc) }.expect("a font with a name table")
        };
        let missing = Font { face: "No Such Face, Nor This One".into(), weight: 400, scale: 1.0, uppercase: false };
        let first = names(&mut c, &missing);
        let fallback = FALLBACK_FACES.iter().find(|f| names_match(f, &first)).unwrap_or_else(|| panic!("not a fallback face: {first:?}"));
        // Again, with the missing faces remembered: the same font.
        assert_eq!(names(&mut c, &missing), first);
        assert_eq!(FACES.with(|f| f.borrow().get("No Such Face").copied()), Some(false));
        // A face that is installed is used.
        let installed = Font { face: fallback.to_string(), weight: 700, scale: 1.0, uppercase: false };
        assert!(names_match(fallback, &names(&mut c, &installed)));
    }

    #[cfg(windows)]
    #[test]
    fn face_names_match_the_font_file() {
        let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(names_match("Segoe UI", &names(&["Segoe UI", "Segoe UI Bold"])));
        assert!(names_match("segoe ui", &names(&["Segoe UI Semibold"])));
        assert!(names_match("Bahnschrift Condensed", &names(&["Bahnschrift"])));
        // Proton's replacement for Segoe UI, and a face that only shares a first word.
        assert!(!names_match("Segoe UI", &names(&["Times New Roman", "Liberation Serif"])));
        assert!(!names_match("Segoe UI", &names(&["Segoe Print"])));
        assert!(!names_match("Noto Sans", &names(&["Noto Serif"])));
    }

    #[cfg(windows)]
    #[test]
    fn translucent_text_blends_with_the_surface() {
        let font = Font { face: "Segoe UI".into(), weight: 700, scale: 1.0, uppercase: false };
        let brightest = |alpha: u8| {
            let mut c = Canvas::new(48, 32).expect("canvas");
            c.rrect(0.0, 0.0, 48.0, 32.0, 0.0, Color { r: 0, g: 0, b: 0, a: 255 });
            c.text("HI", 0.0, 0.0, 48.0, 32.0, 26.0, &font, Color { r: 255, g: 255, b: 255, a: alpha }, LINE | DT_CENTER);
            c.px().iter().map(|p| (p >> 8) & 255).max().unwrap()
        };
        assert!(brightest(255) >= 250);
        assert!((120..=136).contains(&brightest(128)), "{}", brightest(128));
        assert_eq!(brightest(0), 0);
    }

    #[cfg(windows)]
    #[test]
    fn themed_surfaces_use_the_theme_backgrounds() {
        let classic = Theme::parse(include_str!("../themes/classic.ini")).theme;
        let mut p = Progress::new();
        p.apply(1, 100, 5);
        p.apply(2, 40, 5);
        let rows = ThemeRow { name: "Dusk", file: None, folder_error: true };
        for theme in [Theme::builtin(), classic] {
            let at = theme.panel.background.sampler(0.0, 0.0, 344.0, 1080.0);
            let background = |c: &mut Canvas, x: usize, y: usize| {
                let (want, got) = (premultiplied(at(x as f32 + 0.5, y as f32 + 0.5)), channels(c.px()[y * 344 + x]));
                want.iter().zip(got).all(|(a, b)| a.abs_diff(b) <= 1)
            };
            for right_side in [false, true] {
                let prefs = crate::settings::Preferences { right_side, ..Default::default() };
                let mut drawers = vec![list_with_hint(&p, &[], 0, 1.0, 1080, false, &prefs, &theme).expect("drawer canvas")];
                for page in 0..=4 {
                    drawers.push(preferences(&prefs, page, 1, 1.0, 1080, false, None, None, false, 0, true, false, &theme, &rows).expect("settings canvas"));
                }
                for c in &mut drawers {
                    assert_eq!((c.w, c.h), (344, 1080));
                    // Margins left of the content: background only.
                    for (x, y) in [(4, 4), (6, 540), (4, 1075)] {
                        assert!(background(c, x, y), "{}: drawer ({x},{y})", theme.name);
                    }
                    // The edge line is on the inner side: away from the window edge.
                    let (inner, outer) = if right_side { (0, 343) } else { (343, 0) };
                    assert!(!background(c, inner, 540) && background(c, outer, 540), "{}: right_side={right_side} edge", theme.name);
                }
            }
            let mut t = toast(0, None, 1.0, &theme).expect("toast canvas");
            assert_eq!((t.w, t.h), (420, 92));
            let at = theme.toast.background.sampler(0.0, 0.0, 420.0, 92.0);
            let (want, got) = (premultiplied(at(200.5, 3.5)), channels(t.px()[3 * 420 + 200]));
            assert!(want.iter().zip(got).all(|(a, b)| a.abs_diff(b) <= 1), "{}: toast {got:?} != {want:?}", theme.name);
        }
    }
}

#[path = "console_clip.rs"]
pub mod console_clip;
