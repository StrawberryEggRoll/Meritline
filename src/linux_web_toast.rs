//! Optional authorized HTML rendering in a separate, muted system WebKitGTK process.
//! No browser code in PengVIn and no persistent HTML/profile files.
use crate::{pengvin_abi::Overlay, settings::{self, Corner}};
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[cfg(feature = "linux-web-toasts")]
const PS: &str = include_str!("../private-assets/web/playstation-renderer.html");
#[cfg(feature = "linux-web-toasts")]
const XB: &str = include_str!("../private-assets/web/xbox-renderer.html");
#[cfg(feature = "linux-web-toasts")]
const HOST: &str = include_str!("../renderer/linux/toast_host.py");

struct Frame {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
    received: Instant,
}

pub struct WebToast {
    frame: Arc<Mutex<Option<Arc<Frame>>>>,
    cancel: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    xbox: bool,
}

fn json(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c < '\u{20}' || c == '\u{2028}' || c == '\u{2029}' =>
                out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn corner_name(c: Corner) -> &'static str {
    match c {
        Corner::TopLeft => "top-left",
        Corner::TopCenter => "top-center",
        Corner::TopRight => "top-right",
        Corner::BottomLeft => "bottom-left",
        Corner::BottomCenter => "bottom-center",
        Corner::BottomRight => "bottom-right",
    }
}

impl WebToast {
    #[cfg(not(feature = "linux-web-toasts"))]
    pub fn launch(_: &str, _: usize, _: bool, _: f32, _: Corner) -> Option<Self> { None }

    #[cfg(feature = "linux-web-toasts")]
    pub fn launch(variant: &str, id: usize, preview: bool, hold: f32, corner: Corner) -> Option<Self> {
        let (style, grade) = variant.split_once('-')?;
        let (w, h, html) = match style {
            "xbox" => (672u32, 294u32, XB),
            "ps4" => (554, 100, PS),
            "ps5" => (680, 136, PS),
            _ => return None,
        };
        let (title, score, desc) = if preview {
            (settings::new_text("Test notification", "Testar notificação").to_owned(),
            if grade == "rare" {50} else {10},
            settings::new_text("Notification preview", "Prévia da notificação").to_owned())
        } else {
            if id >= crate::data::LIST.len() { return None; }
            crate::locale::entry(id)
        };
        let lang = if crate::locale::active() == crate::locale::Locale::Fr {"fr"}
                   else {settings::new_text("en", "pt-BR")};
        let header = format!(
            "{{\"width\":{w},\"height\":{h},\"payload\":{{\"style\":{},\"variant\":{},\"grade\":{},\"title\":{},\"description\":{},\"score\":{score},\"duration\":{},\"language\":{},\"corner\":{},\"requestId\":\"1\"}}}}\n",
            json(style), json(grade), json(grade), json(&title), json(&desc),
            hold.clamp(3., 15.), json(lang), json(corner_name(corner)));
        let frame = Arc::new(Mutex::new(None));
        let cancel = Arc::new(AtomicBool::new(false));
        let dest = frame.clone();
        let stop = cancel.clone();
        let worker = thread::Builder::new().name("meritline-linux-web".into()).spawn(move || {
            let html = if html.contains("strImage:p.artwork||aQ") {
                std::borrow::Cow::Owned(html.replace(
                    "strImage:p.artwork||aQ",
                    "strImage:p.artwork||(style===\"ps4\"?tQ[grade]:xM[grade])||aQ"
                ))
            } else {
                std::borrow::Cow::Borrowed(html)
            };
            let result = run(header, html.into_owned(), w, h, dest, stop);
            if let Err(e) = result {
                super::log(&format!("WEB183 helper unavailable: {e}"));
            }
        }).ok()?;
        Some(Self {frame, cancel, worker: Some(worker), xbox: style == "xbox"})
    }

    pub fn ready(&self) -> bool { self.latest().is_some() }
    pub fn finished(&self) -> bool { self.worker.as_ref().is_none_or(|w| w.is_finished()) }
    pub fn stop(&self) { self.cancel.store(true, Ordering::Release); }
    pub fn join(&mut self) {
        self.stop();
        if let Some(w) = self.worker.take() { let _ = w.join(); }
    }
    fn latest(&self) -> Option<Arc<Frame>> {
        let frame = self.frame.lock().ok()?.clone()?;
        (frame.received.elapsed() < Duration::from_secs(1)).then_some(frame)
    }

    pub fn draw(&self, ov: &Overlay, slot: &mut Option<(u32, i32, i32)>, corner: Corner) -> bool {
        let Some(frame) = self.latest() else { return false; };
        let (w, h) = (frame.w as i32, frame.h as i32);
        let id = match *slot {
            Some((id, cw, ch)) if cw == w && ch == h => id,
            prev => {
                if let Some((id, _, _)) = prev { unsafe { (ov.canvas_destroy)(ov.ctx, id) }; }
                *slot = None;
                let id = unsafe { (ov.canvas_create)(ov.ctx, frame.w, frame.h) };
                if id == 0 { return false; }
                *slot = Some((id, w, h));
                id
            }
        };
        let scale = (ov.width / 1920.).min(ov.height / 1080.);
        if !scale.is_finite() || scale <= 0. {return false;}
        let (dw, dh) = (w as f32 * scale, h as f32 * scale);
        let margin = if self.xbox {0.} else {16. * scale};
        let (x,y) = crate::runtime_common::toast_origin(
            0,0,ov.width.round() as i32,ov.height.round() as i32,
            dw.round() as i32,dh.round() as i32,margin.round() as i32,corner);
        if unsafe {(ov.canvas_update)(ov.ctx,id,frame.rgba.as_ptr(),frame.rgba.len(),frame.w*4)} == 0 {
            return false;
        }
        unsafe {(ov.canvas_draw)(ov.ctx,id,x as f32,y as f32,dw,dh,1.,1.,1.,1.);}
        true
    }
}
impl Drop for WebToast {
    fn drop(&mut self) { self.stop(); }
}

// Cairo on x86_64 emits premultiplied BGRA; PengVIn takes straight RGBA.
fn straight_rgba(bytes: &mut [u8]) {
    for p in bytes.chunks_exact_mut(4) {
        p.swap(0,2);
        let a = u32::from(p[3]);
        for v in &mut p[..3] {
            *v = if a == 0 {0} else {((u32::from(*v)*255+a/2)/a).min(255) as u8};
        }
    }
}

#[cfg(feature = "linux-web-toasts")]
fn run(header: String, html: String, w: u32, h: u32,
       frame: Arc<Mutex<Option<Arc<Frame>>>>, cancel: Arc<AtomicBool>) -> std::io::Result<()> {
    let mut child = Command::new("/usr/bin/python3").args(["-I","-u","-c",HOST])
        .env_remove("LD_PRELOAD").env_remove("LD_LIBRARY_PATH")
        .env_remove("PYTHONPATH").env_remove("PYTHONHOME")
        .env("GDK_SCALE","1").env("GDK_DPI_SCALE","1")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut output = child.stdout.take().unwrap();
    // Separate pipe threads so a hung browser can always be cancelled.
    let writer = thread::Builder::new().name("meritline-web-input".into()).spawn(move || {
        let _ = input.write_all(header.as_bytes()).and_then(|_| input.write_all(html.as_bytes()));
    });
    if let Err(e) = writer {let _=child.kill();let _=child.wait();return Err(e);}
    let writer = writer.unwrap();
    let reader = thread::Builder::new().name("meritline-web-frames".into()).spawn(move || {
        let n = (w*h*4) as usize;
        let mut head = [0u8;16];
        while output.read_exact(&mut head).is_ok() {
            let get = |i:usize|u32::from_le_bytes(head[i..i+4].try_into().unwrap());
            if &head[..4] != b"MLTF" || get(4)!=w || get(8)!=h || get(12) as usize!=n {break;}
            let mut rgba=vec![0;n];
            if output.read_exact(&mut rgba).is_err(){break;}
            straight_rgba(&mut rgba);
            if let Ok(mut f)=frame.lock(){*f=Some(Arc::new(Frame{w,h,rgba,received:Instant::now()}));}
        }
    });
    if let Err(e)=reader {let _=child.kill();let _=child.wait();let _=writer.join();return Err(e);}
    let reader=reader.unwrap();
    let until=Instant::now()+Duration::from_secs(32);
    let result=loop {
        // Read the exit status before treating EOF as cancellation. The helper
        // can close stdout just before its exit code becomes available.
        match child.try_wait() {
            Ok(Some(status)) => break if status.success(){Ok(())}else{
                Err(std::io::Error::other(match status.code(){
                    Some(10)=>"GTK/WebKit2 4.1/PyGObject/Cairo runtime unavailable",
                    Some(11)=>"no compatible GTK display",
                    Some(12)=>"renderer input/document invalid",
                    Some(13)=>"WebKit initialization failed",
                    Some(14)=>"renderer produced no usable frame",
                    _=>"WebKit helper exited",
                }))
            },
            Ok(None) => {
                if cancel.load(Ordering::Acquire)||Instant::now()>=until{
                    let _=child.kill();break child.wait().map(|_|());
                }
                thread::sleep(Duration::from_millis(20));
            },
            Err(e) => {let _=child.kill();let _=child.wait();break Err(e);}
        }
    };
    let _=writer.join();let _=reader.join();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn pixel_alpha() {
        let mut bytes=[10,20,100,128,10,20,100,0,10,20,100,255];
        straight_rgba(&mut bytes);
        assert_eq!(bytes,[199,40,20,128,0,0,0,0,100,20,10,255]);
    }
    #[test] fn escape_payload() {
        assert_eq!(json("a\"\n"), "\"a\\\"\\u000a\"");
    }
}
