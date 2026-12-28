//! Per-user settings in HKCU on Windows, or `<mod>.ini` on Linux (PengVIn).
#[cfg(windows)]
use crate::win::{wide, HANDLE};
#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
const HKCU: HANDLE = -2147483647isize as HANDLE;
#[cfg(windows)]
const PATH: &str = "Software\\Meritline";
#[cfg(windows)]
const VALUE: &str = "PreferencesV6";
#[cfg(windows)]
const V5_VALUE: &str = "PreferencesV5";
#[cfg(windows)]
const V4_VALUE: &str = "PreferencesV4";
#[cfg(windows)]
const V3_VALUE: &str = "PreferencesV3";
#[cfg(windows)]
const V2_VALUE: &str = "PreferencesV2";
#[cfg(windows)]
const LEGACY_VALUE: &str = "PreferencesV1";
// Layout and theme live in their own values, so builds that predate them read PreferencesV5 unchanged.
#[cfg(windows)]
const LAYOUT_VALUE: &str = "LayoutV1";
#[cfg(windows)]
const THEME_VALUE: &str = "Theme";
#[cfg(windows)]
const CONSOLE_VALUE: &str = "ConsoleLayoutV2";
static DEVICE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
pub fn device() -> u8 { DEVICE.load(std::sync::atomic::Ordering::Relaxed) }
pub fn set_device(v:u8) -> bool { DEVICE.swap(v,std::sync::atomic::Ordering::Relaxed)!=v }
pub fn new_text(en: &'static str, pt: &'static str) -> &'static str { if matches!(crate::locale::ui(),crate::locale::Locale::Pt|crate::locale::Locale::PtPt) { pt } else { tr(en,pt) } }
#[cfg(windows)]
#[link(name="advapi32")]
extern "system" {
    fn RegGetValueW(key: HANDLE, sub: *const u16, value: *const u16, flags: u32, ty: *mut u32, data: *mut c_void, size: *mut u32) -> i32;
    fn RegCreateKeyExW(key: HANDLE, sub: *const u16, reserved: u32, class: *mut u16, options: u32, access: u32, security: *const c_void, result: *mut HANDLE, disposition: *mut u32) -> i32;
    fn RegSetValueExW(key: HANDLE, value: *const u16, reserved: u32, ty: u32, data: *const u8, size: u32) -> i32;
    fn RegCloseKey(key: HANDLE) -> i32;
    fn RegDeleteKeyValueW(key: HANDLE, sub: *const u16, value: *const u16) -> i32;
}
#[cfg(not(windows))]
static INI_PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
#[cfg(not(windows))]
pub fn set_ini_path(path: std::path::PathBuf) {
    let _ = INI_PATH.set(path);
}
#[cfg(not(windows))]
fn ini_path() -> std::path::PathBuf {
    INI_PATH
        .get()
        .cloned()
        .unwrap_or_else(|| crate::state::dir().join("meritline.ini"))
}
pub const CTRL:usize=0x100;
pub const SHIFT:usize=0x200;
pub const ALT:usize=0x400;
pub const DEFAULT_SHORTCUT:usize=CTRL|SHIFT|0x77;
pub const DEFAULT_SETTINGS_KEY:usize=0x45; // E
pub const DEFAULT_SETTINGS_PAD:u16=0x0200; // RB
pub const DEFAULT_ACHIEVEMENTS_KEY:usize=0x51; // Q
pub const DEFAULT_ACHIEVEMENTS_PAD:u16=0x0100; // LB
pub fn valid_settings_key(code:usize)->bool {code==0x75 || (code<0x100 && matches!(code,0x30..=0x39|0x41..=0x5a)) || valid_shortcut(code)}
const LEGACY:[usize;5]=[DEFAULT_SHORTCUT,CTRL|0x7b,0x77,0x78,CTRL|0x77];
// Only ordinary keyboard keys. Reserve OS shortcuts and Meritline's recovery/test chords.
pub fn candidate(vk:usize)->bool {matches!(vk,0x30..=0x39|0x41..=0x5a|0x70..=0x87|0x60..=0x69)}
pub fn valid_shortcut(code:usize)->bool {
    let vk=code&255; let mods=code&0x700;
    if code>0x7ff||!candidate(vk){return false;}
    if mods==0 && !(0x70..=0x87).contains(&vk){return false;}
    if mods==0 && matches!(vk,0x75|0x79){return false;} // F6 Settings / F10 runtime
    if (mods&ALT!=0 && vk==0x73) || (mods==(CTRL|SHIFT|ALT) && matches!(vk,0x77|0x54)){return false;}
    true
}
pub fn shortcut_name(code:usize)->String {
    if code==0 {return tr("Disabled","Desativado").into();}
    let mut v=Vec::<String>::new();
    for (flag,name) in [(CTRL,"Ctrl"),(SHIFT,"Shift"),(ALT,"Alt")] {if code&flag!=0{v.push(name.into());}}
    let vk=code&255;
    v.push(match vk {0x70..=0x87=>format!("F{}",vk-0x6f),0x60..=0x69=>format!("Num {}",vk-0x60),_=>char::from_u32(vk as u32).unwrap_or('?').to_string()});
    v.join(" + ")
}
pub fn shortcut_held(code:usize,mods:usize,win:bool,key:impl Fn(i32)->bool)->bool {
    code!=0 && !win && mods==(code&0x700) && key((code&255) as i32)
}
// Normalized digital XInput buttons. Reserved solo navigation keys are allowed in chords.
pub const GUIDE:u16=0x0400;
pub const DIGITAL:u16=0xf7ff;
pub fn valid_controller(mask:u16)->bool {
    mask & !DIGITAL == 0 && (mask==0 || mask.count_ones()>1 || !matches!(mask,0x1|0x2|0x4|0x8|0x1000|0x2000|0x8000))
}
pub fn valid_settings_pad(mask:u16)->bool {mask!=0&&mask&GUIDE==0&&mask.count_ones()<=3&&(mask==0x8000||valid_controller(mask))}
pub fn pad_conflict(a:u16,b:u16)->bool {a!=0&&b!=0&&(a&b==a||a&b==b)}
pub fn settings_pad_available(mask:u16,guide:bool)->u16 {if mask&GUIDE!=0&&!guide{0}else{mask}}
pub fn effective_controller(mask:u16,guide:bool)->u16 {
    if mask&GUIDE!=0 && !guide {0} else {mask}
}
pub fn controller_name(mask:u16)->String {
    if mask==0 {return tr("Disabled","Desativado").into();}
    [(GUIDE,"Xbox Guide"),(0x100,"LB"),(0x200,"RB"),(0x10,"Menu"),(0x20,"View"),(0x40,"LS"),(0x80,"RS"),(1,"D-Pad ↑"),(2,"D-Pad ↓"),(4,"D-Pad ←"),(8,"D-Pad →"),(0x1000,"A"),(0x2000,"B"),(0x4000,"X"),(0x8000,"Y")].into_iter().filter_map(|(bit,name)|(mask&bit!=0).then_some(name)).collect::<Vec<_>>().join(" + ")
}
pub fn controller_edge<const N:usize>(mask:u16,now:[u16;N],prev:[u16;N])->bool {
    mask!=0 && (0..N).any(|i|now[i]&mask==mask && prev[i]&mask!=mask)
}
#[derive(Clone,Copy,Debug,Default)]
pub struct PadCapture { armed:bool, device:Option<usize>, pub pending:u16 }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum PadResult { Wait, Save(u16), Invalid, Cancel }
impl PadCapture {
    pub fn sample<const N:usize>(&mut self,buttons:[u16;N])->PadResult {
        let buttons=buttons.map(|v|v&DIGITAL);
        if !self.armed {self.armed=buttons.iter().all(|&v|v==0);return PadResult::Wait;}
        if let Some(i)=self.device {
            let mask=buttons[i];
            if mask==0 {let code=self.pending;self.pending=0;self.device=None;
                if code==0x2000{return PadResult::Cancel;}
                return if code!=0&&(valid_controller(code)||valid_settings_pad(code)){PadResult::Save(code)}else{PadResult::Invalid};}
            if mask.count_ones()>self.pending.count_ones(){self.pending=mask;}
        } else if let Some(i)=buttons.iter().position(|&v|v!=0){self.device=Some(i);self.pending=buttons[i];}
        PadResult::Wait
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences { pub controller: u16, pub shortcut: usize, pub settings_pad:u16, pub settings_key:usize, pub achievements_pad:u16, pub achievements_key:usize, pub ps_prompts:bool, pub pause: bool, pub notifications: bool, pub sound: bool,
    /// Sounds for moving in the pause Hub. Also needs `sound`.
    pub nav_sound: bool, pub volume: usize, pub scale: usize, pub opacity: usize,
    /// The panel is docked to the right edge of the game window instead of the left.
    pub right_side: bool,
    /// Index into `CORNERS`: where notifications show.
    pub corner: usize,
    /// Index into `DURATIONS`: how long notifications stay on screen.
    pub duration: usize, pub interface_style:usize, pub notification_style:usize, pub preview_kind:usize, pub prompt_mode:usize }
impl Default for Preferences {
    fn default() -> Self {
        let controller = GUIDE;
        Self { controller, shortcut:DEFAULT_SHORTCUT, settings_pad:DEFAULT_SETTINGS_PAD, settings_key:DEFAULT_SETTINGS_KEY, achievements_pad:DEFAULT_ACHIEVEMENTS_PAD, achievements_key:DEFAULT_ACHIEVEMENTS_KEY, ps_prompts:false, pause:false, notifications:true, sound:true, nav_sound:true, volume:4, scale:5, opacity:4, right_side:false, corner:0, duration:DEFAULT_DURATION, interface_style:0, notification_style:0, preview_kind:0, prompt_mode:0 }
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Corner { TopRight, BottomRight, BottomLeft, TopLeft, TopCenter, BottomCenter }
/// Clockwise, so Left and Right in the menu move the notification around the window.
pub const CORNERS:[Corner;6]=[Corner::TopRight,Corner::BottomRight,Corner::BottomLeft,Corner::TopLeft,Corner::TopCenter,Corner::BottomCenter];
pub const DURATIONS:[f32;6]=[3.0,4.5,6.0,8.0,10.0,15.0];
const DEFAULT_DURATION:usize=1;
pub fn corner_name(c:Corner)->&'static str {match c {Corner::TopRight=>tr("Top right",""),Corner::BottomRight=>tr("Bottom right",""),Corner::BottomLeft=>tr("Bottom left",""),Corner::TopLeft=>tr("Top left",""),Corner::TopCenter=>new_text("Top center","Superior central"),Corner::BottomCenter=>new_text("Bottom center","Inferior central")}}
impl Preferences {
    // New registry value; migrate V1 on read and preserve it for rollback. No new files.
    fn pack(self) -> u64 { 0x4f00000000000000 | (self.controller as u64)<<24 | (self.pause as u64)<<1 | (self.notifications as u64)<<2 | (self.sound as u64)<<3 | (self.volume as u64)<<4 | (self.scale as u64)<<7 | (self.opacity as u64)<<10 | (self.shortcut as u64)<<13 }
    fn unpack(n:u64)->Option<Self> {
        let mut p=Self {controller:if n&1!=0 {GUIDE}else{0},pause:n&2!=0,notifications:n&4!=0,sound:n&8!=0,..Self::default()};
        if n>>16==0x4d01 {
            p.shortcut=*LEGACY.get(((n>>4)&7) as usize)?;
            p.volume=((n>>7)&7) as usize;p.scale=((n>>10)&7) as usize;p.opacity=((n>>13)&7) as usize;
        } else if n>>24==0x4e || n>>56==0x4f {
            if n>>56==0x4f {p.controller=((n>>24)&0xffff) as u16;}
            p.shortcut=((n>>13)&0x7ff) as usize;
            p.volume=((n>>4)&7) as usize;p.scale=((n>>7)&7) as usize;p.opacity=((n>>10)&7) as usize;
        } else {return None;}
        ((p.shortcut==0||valid_shortcut(p.shortcut))&&valid_controller(p.controller)&&p.volume<=4&&p.scale<=5&&p.opacity<=4).then_some(p)
    }
    pub fn shortcuts_valid(self)->bool {
        let keys=[self.shortcut,self.settings_key,self.achievements_key];
        if (keys[0]!=0&&!valid_shortcut(keys[0]))||!valid_settings_key(keys[1])||!valid_settings_key(keys[2])||keys[0]==keys[1]||keys[0]==keys[2]||keys[1]==keys[2]{return false;}
        let r=self.settings_pad;let l=self.achievements_pad;
        let ctrl_conflict = |c: u16, nav: u16| if c.count_ones() > 1 { c == nav } else { pad_conflict(c, nav) };
        valid_controller(self.controller)&&valid_settings_pad(r)&&valid_settings_pad(l)
        &&!pad_conflict(r,l)&&!ctrl_conflict(self.controller,r)&&!ctrl_conflict(self.controller,l)
        &&!ctrl_conflict(effective_controller(self.controller,false),r)&&!ctrl_conflict(effective_controller(self.controller,false),l)
    }
    // Preserve open/close binds and other preferences. Default old Y/F6 becomes RB/E;
    // custom old toggle is retained as the new Settings destination when possible.
    fn migrate_nav(mut self)->Self {
        if self.settings_pad==0x8000 {self.settings_pad=DEFAULT_SETTINGS_PAD;}
        if self.settings_key==0x75 {self.settings_key=DEFAULT_SETTINGS_KEY;}
        let mut p=self;
        for r in [self.settings_pad,DEFAULT_SETTINGS_PAD,0x8000,0x4000,0x40,0x80,0x10,0x20] {
            for l in [DEFAULT_ACHIEVEMENTS_PAD,0x4000,0x40,0x80,0x10,0x20,0x8000,0x200] {
                for rk in [self.settings_key,DEFAULT_SETTINGS_KEY,0x75,0x78] {
                    for lk in [DEFAULT_ACHIEVEMENTS_KEY,0x52,0x54,0x76] {
                        p.settings_pad=r;p.achievements_pad=l;p.settings_key=rk;p.achievements_key=lk;
                        if p.shortcuts_valid(){return p;}
                    }
                }
            }
        }
        Self{controller:GUIDE,shortcut:DEFAULT_SHORTCUT,settings_pad:DEFAULT_SETTINGS_PAD,settings_key:DEFAULT_SETTINGS_KEY,achievements_pad:DEFAULT_ACHIEVEMENTS_PAD,achievements_key:DEFAULT_ACHIEVEMENTS_KEY,..self}
    }
    fn pack_v4(self)->[u8;16] {
        let mut out=[0u8;16];out[..8].copy_from_slice(&self.pack().to_le_bytes());
        let nav=0x4f06000000000000u64|((self.settings_pad as u64)<<16)|(self.settings_key as u64);
        out[8..].copy_from_slice(&nav.to_le_bytes());out
    }
    fn unpack_v4(bytes:[u8;16])->Option<Self> {
        let mut p=Self::unpack(u64::from_le_bytes(bytes[..8].try_into().ok()?))?;
        let nav=u64::from_le_bytes(bytes[8..].try_into().ok()?);
        if nav>>48!=0x4f06{return None;}
        p.settings_pad=((nav>>16)&0xffff) as u16;p.settings_key=(nav&0xffff) as usize;
        Some(p)
    }
    fn pack_v5(self)->[u8;24] {
        let mut b=[0u8;24];b[..16].copy_from_slice(&self.pack_v4());
        let nav=0x4f07000000000000u64|((self.ps_prompts as u64)<<32)|((self.achievements_pad as u64)<<16)|self.achievements_key as u64;
        b[16..].copy_from_slice(&nav.to_le_bytes());b
    }
    fn unpack_v5(b:[u8;24])->Option<Self>{
        let mut p=Self::unpack_v4(b[..16].try_into().ok()?)?;
        let n=u64::from_le_bytes(b[16..].try_into().ok()?);
        if n>>48!=0x4f07{return None;}
        p.achievements_key=(n&0xffff) as usize;p.achievements_pad=((n>>16)&0xffff) as u16;p.ps_prompts=n&(1<<32)!=0;
        p.shortcuts_valid().then_some(p)
    }
    // Preserve the wire format for rollback. Automatic pause is retired;
    // ignore the old pause bit on every load.
    #[cfg(windows)]
    fn read_current(value:&str)->Option<Self> {
        let mut data=[0u8;24];let mut size=24u32;
        let status=unsafe{RegGetValueW(HKCU,wide(PATH).as_ptr(),wide(value).as_ptr(),0x8,std::ptr::null_mut(),data.as_mut_ptr().cast(),&mut size)};
        if status==0&&size==24 {Self::unpack_v5(data)} else {None}
    }
    fn without_legacy_auto_pause(mut self)->Self {self.pause=false;self}
    #[cfg(windows)]
    fn migrate_pause_default(self)->Self {
        let p=self.without_legacy_auto_pause().with_layout(read_layout());
        let _=p.save();
        p
    }
    #[cfg(windows)]
    fn load_legacy()->Self {
        if let Some(p)=Self::read_current(VALUE){return p.without_legacy_auto_pause().with_layout(read_layout());}
        if let Some(p)=Self::read_current(V5_VALUE){return p.migrate_pause_default();}
        let mut old=[0u8;16];let mut size=16u32;
        let status=unsafe{RegGetValueW(HKCU,wide(PATH).as_ptr(),wide(V4_VALUE).as_ptr(),0x8,std::ptr::null_mut(),old.as_mut_ptr().cast(),&mut size)};
        if status==0&&size==16 {if let Some(p)=Self::unpack_v4(old){return p.migrate_nav().migrate_pause_default();}}
        for value in [V3_VALUE,V2_VALUE,LEGACY_VALUE] {
            let mut n=0u64; let expected=if value==V3_VALUE{8}else{4}; let mut bytes=expected;
            let flags=if value==V3_VALUE{0x40}else{0x10};
            let status=unsafe {RegGetValueW(HKCU,wide(PATH).as_ptr(),wide(value).as_ptr(),flags,std::ptr::null_mut(),(&mut n as *mut u64).cast(),&mut bytes)};
            if status==0 && bytes==expected {if let Some(p)=Self::unpack(n){return p.migrate_nav().migrate_pause_default();}}
        }
        Self::default().with_layout(read_layout())
    }
    fn pack_layout(self)->u64 {0x4c31_0000_0000_0000|(self.right_side as u64)|((self.corner as u64)<<1)|((self.duration as u64)<<4)}
    fn with_layout(mut self,n:Option<u64>)->Self {
        if let Some(n)=n.filter(|n|n>>48==0x4c31) {
            let (corner,duration)=(((n>>1)&7) as usize,((n>>4)&15) as usize);
            if corner<CORNERS.len()&&duration<DURATIONS.len() {self.right_side=n&1!=0;self.corner=corner;self.duration=duration;}
        }
        self
    }
    #[cfg(windows)]
    pub fn load()->Self {
        let mut p=Self::load_legacy();
        let mut n=0u64; let mut size=8u32;
        let status=unsafe{RegGetValueW(HKCU,wide(PATH).as_ptr(),wide(CONSOLE_VALUE).as_ptr(),0x8,std::ptr::null_mut(),(&mut n as *mut u64).cast(),&mut size)};
        if status==0 && size==8 {p=p.with_console(n);}
        else {if read_layout().is_none(){p.corner=6;} if p.ps_prompts{p.prompt_mode=2;}}
        p
    }
    #[cfg(not(windows))]
    pub fn load()->Self {
        let mut p = Self::default();
        let Ok(text) = std::fs::read_to_string(ini_path()) else { return p; };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with('[') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue; };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "controller" => if let Ok(n) = v.parse::<u16>() { p.controller = n; },
                "shortcut" => if let Ok(n) = v.parse::<usize>() { p.shortcut = n; },
                "settings_pad" => if let Ok(n) = v.parse::<u16>() { p.settings_pad = n; },
                "settings_key" => if let Ok(n) = v.parse::<usize>() { p.settings_key = n; },
                "achievements_pad" => if let Ok(n) = v.parse::<u16>() { p.achievements_pad = n; },
                "achievements_key" => if let Ok(n) = v.parse::<usize>() { p.achievements_key = n; },
                "notifications" => p.notifications = v == "true" || v == "1",
                "sound" => p.sound = v == "true" || v == "1",
                "nav_sound" => p.nav_sound = v == "true" || v == "1",
                "volume" => if let Ok(n) = v.parse::<usize>() { p.volume = n.min(4); },
                "scale" => if let Ok(n) = v.parse::<usize>() { p.scale = n.min(5); },
                "opacity" => if let Ok(n) = v.parse::<usize>() { p.opacity = n.min(4); },
                "right_side" => p.right_side = v == "true" || v == "1",
                "corner" => if let Ok(n) = v.parse::<usize>() { p.corner = n.min(6); },
                "duration" => if let Ok(n) = v.parse::<usize>() { p.duration = n.min(DURATIONS.len() - 1); },
                "interface_style" => if let Ok(n) = v.parse::<usize>() { p.interface_style = n.min(3); },
                "notification_style" => if let Ok(n) = v.parse::<usize>() { p.notification_style = n.min(4); },
                "preview_kind" => if let Ok(n) = v.parse::<usize>() { p.preview_kind = n.min(3); },
                "prompt_mode" => if let Ok(n) = v.parse::<usize>() { p.prompt_mode = n.min(2); },
                _ => {}
            }
        }
        if !p.shortcuts_valid() {
            return Self::default();
        }
        p
    }
    fn pack_console(self)->u64 {0x4d32_0000_0000_0000 | self.corner as u64 | (self.interface_style as u64)<<3 | (self.notification_style as u64)<<6 | (self.preview_kind as u64)<<9 | (self.prompt_mode as u64)<<12 | (!self.nav_sound as u64)<<14}
    fn with_console(mut self,n:u64)->Self {
        if n>>48!=0x4d32{return self;}
        self.nav_sound=n&(1<<14)==0;
        let (c,i,s,k,p)=((n&7) as usize,((n>>3)&7) as usize,((n>>6)&7) as usize,((n>>9)&7) as usize,((n>>12)&3) as usize);
        if c<=6&&i<=3&&s<=4&&k<=3&&p<=2 {self.corner=c;self.interface_style=i;self.notification_style=s;self.preview_kind=k;self.prompt_mode=p;}self
    }
    pub fn effective_interface(self)->usize {if self.interface_style==0 {match device(){1=>2,2|3=>3,_=>1}} else {self.interface_style}}
    pub fn effective_notification(self)->usize {if cfg!(all(windows,feature="community-build")){return 1;}if self.notification_style==0 {match device(){1=>2,2=>4,3=>3,_=>1}} else {self.notification_style}}
    pub fn ps_icons(self)->bool {match self.prompt_mode {1=>false,2=>true,_=>matches!(device(),2|3)}}
    pub fn prompt_label(self)->&'static str {match self.prompt_mode {1=>"Xbox",2=>"PS",_=>new_text("Automatic","Automático")}}
    pub fn interface_label(self)->&'static str { [new_text("Automatic","Automático"),"Meritline","Xbox","PlayStation"][self.interface_style.min(3)] }
    pub fn notification_label(self)->&'static str { if cfg!(all(windows,feature="community-build")){return "Meritline";}[new_text("Automatic","Automático"),"Meritline","Xbox Series X|S","PlayStation 4","PlayStation 5"][self.notification_style.min(4)] }
    pub fn preview_label(self)->&'static str {match self.effective_notification(){2=>[new_text("Normal","Normal"),new_text("Rare","Raro"),new_text("Mythic","Mítico")][self.preview_kind.min(2)],3|4=>[new_text("Bronze","Bronze"),new_text("Silver","Prata"),new_text("Gold","Ouro"),new_text("Platinum","Platina")][self.preview_kind.min(3)],_=>"Meritline"}}
    pub fn preview_variant(self)->Option<&'static str> {let k=self.preview_kind;match self.effective_notification(){2=>Some(["xbox-normal","xbox-rare","xbox-mythic"][k.min(2)]),3=>Some(["ps4-bronze","ps4-silver","ps4-gold","ps4-platinum"][k.min(3)]),4=>Some(["ps5-bronze","ps5-silver","ps5-gold","ps5-platinum"][k.min(3)]),_=>None}}
    pub fn position_label(self)->&'static str {if self.corner==6 {new_text("Automatic","Automático")} else {corner_name(self.notification_corner())}}
    pub fn notification_corner(self)->Corner {self.corner_for(self.effective_notification())}
    pub fn corner_for(self,style:usize)->Corner {if self.corner==6 {match style{2=>Corner::BottomCenter,3=>Corner::TopLeft,_=>Corner::TopRight}}else{CORNERS[self.corner.min(5)]}}

    pub fn notification_seconds(self)->f32 {DURATIONS[self.duration.min(DURATIONS.len()-1)]}
    #[cfg(windows)]
    pub fn save(self)->bool {
        if !self.shortcuts_valid(){return false;}
        let mut key=std::ptr::null_mut();
        unsafe {
            if RegCreateKeyExW(HKCU,wide(PATH).as_ptr(),0,std::ptr::null_mut(),0,2,std::ptr::null(),&mut key,std::ptr::null_mut())!=0 {return false;}
            let n=self.without_legacy_auto_pause().pack_v5(); let mut ok=RegSetValueExW(key,wide(VALUE).as_ptr(),0,3,n.as_ptr(),24)==0;
            let layout=Self{corner:self.corner.min(3),..self}.pack_layout().to_le_bytes();
            let console=self.pack_console().to_le_bytes();
            ok&=RegSetValueExW(key,wide(CONSOLE_VALUE).as_ptr(),0,3,console.as_ptr(),8)==0;
            ok&=RegSetValueExW(key,wide(LAYOUT_VALUE).as_ptr(),0,3,layout.as_ptr(),8)==0;
            RegCloseKey(key); ok
        }
    }
    #[cfg(not(windows))]
    pub fn save(self)->bool {
        if !self.shortcuts_valid() { return false; }
        let theme = load_theme();
        write_ini(self, theme.as_deref())
    }
    pub fn scale_pct(self)->usize {75+self.scale*5}
    pub fn opacity_pct(self)->usize {60+self.opacity*10}
    pub fn volume_pct(self)->usize {self.volume*25}
    pub fn change(&mut self, tab:usize,row:usize,dir:i32) {
        let step=|v:usize,max:usize| (v as i32+dir).clamp(0,max as i32) as usize;
        match (tab,row) {
            (0,0)=>{}, // controller capture is explicit
            (0,1)=>{}, // capture is an explicit action, not a selector
            (1,0)=>self.pause=false,(1,1)=>self.notifications=!self.notifications,(1,2)=>self.sound=!self.sound,(1,3)=>self.volume=step(self.volume,4),
            (2,0)=>self.scale=step(self.scale,5),(2,1)=>self.opacity=step(self.opacity,4),
            (_,r) if r==rows(tab)-1=>*self=Self::default(), _=>{}
        }
    }
}
#[cfg(windows)]
fn read_layout()->Option<u64> {
    let mut n=0u64;let mut size=8u32;
    let status=unsafe{RegGetValueW(HKCU,wide(PATH).as_ptr(),wide(LAYOUT_VALUE).as_ptr(),0x8,std::ptr::null_mut(),(&mut n as *mut u64).cast(),&mut size)};
    (status==0&&size==8).then_some(n)
}
/// The selected theme file's name; `None` means the built-in theme.
#[cfg(windows)]
pub fn load_theme()->Option<String> {
    let mut buf=[0u16;260];let mut size=(buf.len()*2) as u32;
    let status=unsafe{RegGetValueW(HKCU,wide(PATH).as_ptr(),wide(THEME_VALUE).as_ptr(),0x2,std::ptr::null_mut(),buf.as_mut_ptr().cast(),&mut size)};
    if status!=0 {return None;}
    let n=(size as usize/2).min(buf.len());
    let name=String::from_utf16_lossy(&buf[..n]);
    let name=name.trim_end_matches('\0').trim();
    (!name.is_empty()).then(||name.to_owned())
}
#[cfg(windows)]
pub fn save_theme(name:Option<&str>)->bool {
    unsafe {
        match name {
            None=>{let status=RegDeleteKeyValueW(HKCU,wide(PATH).as_ptr(),wide(THEME_VALUE).as_ptr());status==0||status==2}
            Some(name)=>{
                let mut key=std::ptr::null_mut();
                if RegCreateKeyExW(HKCU,wide(PATH).as_ptr(),0,std::ptr::null_mut(),0,2,std::ptr::null(),&mut key,std::ptr::null_mut())!=0 {return false;}
                let v=wide(name);let ok=RegSetValueExW(key,wide(THEME_VALUE).as_ptr(),0,1,v.as_ptr().cast(),(v.len()*2) as u32)==0;
                RegCloseKey(key);ok
            }
        }
    }
}
#[cfg(not(windows))]
fn write_ini(p: Preferences, theme: Option<&str>) -> bool {
    let path = ini_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut out = format!(
        "[Meritline]\n\
        controller={}\n\
        shortcut={}\n\
        settings_pad={}\n\
        settings_key={}\n\
        achievements_pad={}\n\
        achievements_key={}\n\
        notifications={}\n\
        sound={}\n\
        nav_sound={}\n\
        volume={}\n\
        scale={}\n\
        opacity={}\n\
        right_side={}\n\
        corner={}\n\
        duration={}\n\
        interface_style={}\n\
        notification_style={}\n\
        preview_kind={}\n\
        prompt_mode={}\n",
        p.controller,
        p.shortcut,
        p.settings_pad,
        p.settings_key,
        p.achievements_pad,
        p.achievements_key,
        p.notifications,
        p.sound,
        p.nav_sound,
        p.volume,
        p.scale,
        p.opacity,
        p.right_side,
        p.corner,
        p.duration,
        p.interface_style,
        p.notification_style,
        p.preview_kind,
        p.prompt_mode,
    );
    if let Some(t) = theme {
        out.push_str(&format!("theme={t}\n"));
    }
    std::fs::write(path, out).is_ok()
}
#[cfg(not(windows))]
pub fn load_theme()->Option<String> {
    let text = std::fs::read_to_string(ini_path()).ok()?;
    for line in text.lines() {
        let line = line.trim();
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == "theme" {
                let name = v.trim();
                if !name.is_empty() {
                    return Some(name.to_owned());
                }
            }
        }
    }
    None
}
#[cfg(not(windows))]
pub fn save_theme(name:Option<&str>)->bool {
    let p = Preferences::load();
    write_ini(p, name)
}
pub fn rows(tab:usize)->usize {match tab {0=>3,1=>5,_=>3}}
pub fn tr(en:&'static str,_br:&'static str)->&'static str {crate::locale::interface(en)}
// Hierarchical menu. Root = 0; categories = 1..=3. Page 4 is legacy only.
pub const ROOT:usize=0;
pub const ROW_Y:f32=122.0;
pub const ROW_H:f32=68.0;
pub fn row_y(page:usize)->f32 {if page==ROOT{122.0}else{ROW_Y}}
// Keep the render and pointer hit areas in the same coordinate system.
pub fn row_top(page:usize,row:usize)->f32 {
    if page==1 {
        if row<6 {ROW_Y+(row/2) as f32*110.0+24.0+(row%2) as f32*38.0}
        else {ROW_Y+330.0+(row-6) as f32*ROW_H}
    } else {row_y(page)+row as f32*ROW_H}
}
pub fn row_height(page:usize,row:usize)->f32 {if page==1&&row<6{38.0}else{ROW_H}}
pub fn row_at(page:usize,y:f32)->Option<usize> {
    (0..page_rows(page)).find(|&r| (row_top(page,r)..row_top(page,r)+row_height(page,r)).contains(&y))
}
pub fn rows_end(page:usize)->f32 {let n=page_rows(page);if n==0{row_y(page)}else{row_top(page,n-1)+row_height(page,n-1)}}
pub fn page_rows(page:usize)->usize {match page {0=>3,1=>9,2=>9,3=>7,4=>2,_=>0}}
/// Rows whose values are words, not short numbers: they get a wider value box.
pub fn wide_value(page:usize,row:usize)->bool {matches!((page,row),(1,6)|(2,4)|(2,6)|(2,7)|(3,2)|(3,3)|(3,5))}
pub const VALUE_W:f32=55.0;
pub const WIDE_VALUE_W:f32=120.0;
/// The x of the left arrow of a row's value, at the 1080p scale.
pub fn value_arrow_x(page:usize,row:usize)->f32 {305.0-if wide_value(page,row){WIDE_VALUE_W}else{VALUE_W}-20.0}
/// A click left of the value's center steps back, as the left arrow does.
pub fn click_dir(page:usize,row:usize,x:f32)->i32 {let a=value_arrow_x(page,row);if x>=a-50.0&&x<a+20.0{-1}else{1}}
fn step_wrap(v:usize,n:usize,dir:i32)->usize {(v as i32+dir).rem_euclid(n as i32) as usize}
// Interface page rows that the runtime handles, because they act on theme files.
pub const THEME_ROW:usize=3;
pub const FOLDER_ROW:usize=4;
pub const INTERFACE_RESET_ROW:usize=6;
pub fn title(page:usize)->&'static str {match page {1=>tr("Controls","Controles"),2=>tr("Notifications","Notificações"),3=>tr("Interface","Interface"),4=>tr("Gameplay","Jogabilidade"),_=>tr("Settings","Configurações")}}
impl Preferences {
    /// Turns the controller button (row 0) or keyboard shortcut (row 1) that opens the overlay off,
    /// or back to its default. The pause menu entry always stays available.
    pub fn toggle_overlay_binding(&mut self,row:usize) {
        let mut next=*self;
        match row {
            0=>next.controller=if self.controller==0{GUIDE}else{0},
            1=>next.shortcut=if self.shortcut==0{DEFAULT_SHORTCUT}else{0},
            _=>return,
        }
        if next.shortcuts_valid(){*self=next;}
    }
    pub fn change_page(&mut self,page:usize,row:usize,dir:i32) {
        match (page,row) {
            (1,6)=>{self.prompt_mode=step_wrap(self.prompt_mode,3,dir);self.ps_prompts=self.ps_icons();},
            (1,7)=>{let mut next=*self;next.controller=if self.controller==0{GUIDE}else{0};if next.shortcuts_valid(){*self=next;}},
            (1,8)=>{let d=Self::default();self.controller=d.controller;self.shortcut=d.shortcut;self.settings_pad=d.settings_pad;self.settings_key=d.settings_key;self.achievements_pad=d.achievements_pad;self.achievements_key=d.achievements_key;self.ps_prompts=false;self.prompt_mode=0;},
            (2,8)=>{let d=Self::default();self.notifications=true;self.sound=true;self.volume=4;self.corner=6;self.duration=d.duration;self.notification_style=0;self.preview_kind=0;},
            (2,6) if !cfg!(all(windows,feature="community-build"))=>{self.notification_style=step_wrap(self.notification_style,5,dir);self.preview_kind=0;},
            (2,7) if !cfg!(all(windows,feature="community-build"))=>{let count=match self.effective_notification(){2=>3,3|4=>4,_=>1};self.preview_kind=step_wrap(self.preview_kind,count,dir);},
            (2,4)=>self.corner=step_wrap(self.corner,7,dir),
            (2,5)=>self.duration=(self.duration as i32+dir).clamp(0,DURATIONS.len() as i32-1) as usize,
            (3,2)=>self.right_side = !self.right_side,
            (3,5)=>self.interface_style=step_wrap(self.interface_style,4,dir),
            // Only the pause Hub shows this row.
            (3,7)=>self.nav_sound=!self.nav_sound,
            (3,6)=>{self.nav_sound=true;self.scale=5;self.opacity=4;self.right_side=false;self.interface_style=0;},
            (4,1)=>self.pause=Self::default().pause,
            (2,0..=2)=>self.change(1,row+1,dir),
            (3,0..=1)=>self.change(2,row,dir),
            (4,0)=>self.change(1,0,dir),
            _=>{}
        }
    }
}
#[cfg(test)] mod tests { use super::*;
    #[test] fn roundtrip(){let mut p=Preferences::default(); for i in 0..5 {p.shortcut=LEGACY[i];p.volume=i;p.opacity=i;assert_eq!(Preferences::unpack(p.pack()),Some(p));}assert!(Preferences::unpack(0).is_none());}
    #[test] fn legacy(){let n=0x4d010000u64|15|(1<<4)|(4<<7)|(5<<10)|(4<<13);let p=Preferences::unpack(n).unwrap();assert_eq!(p.shortcut,CTRL|0x7b);assert_eq!(p.scale,5);assert!(p.pause);}
    #[test] fn shortcuts(){assert!(valid_shortcut(CTRL|0x7b));assert!(valid_shortcut(0x78));assert!(valid_shortcut(CTRL|SHIFT|0x4b));assert!(!valid_shortcut(ALT|0x73));assert!(!valid_shortcut(CTRL|SHIFT|ALT|0x77));assert!(!valid_shortcut(0x75));assert_eq!(shortcut_name(CTRL|0x7b),"Ctrl + F12");assert!(shortcut_held(CTRL|0x7b,CTRL,false,|k|k==0x7b));}
    #[test] fn hierarchical_mapping(){let mut p=Preferences::default();p.change_page(1,1,1);assert_eq!(p.shortcut,DEFAULT_SHORTCUT);p.change_page(2,0,1);assert!(!p.notifications);assert!(!p.pause);p.change_page(4,0,1);assert!(!p.pause);p.change_page(4,1,1);assert!(!p.pause);let old=p;p.change_page(0,4,1);p.change_page(2,3,1);assert_eq!(p,old);assert_eq!(page_rows(0),3);assert_eq!(page_rows(2),9);assert_eq!(page_rows(3),7);}
    #[test] fn controller_capture() {let mut c=PadCapture::default();assert_eq!(c.sample([0x1000,0,0,0]),PadResult::Wait);c.sample([0;4]);c.sample([0x100,0x200,0,0]);c.sample([0x300,0,0,0]);assert_eq!(c.sample([0;4]),PadResult::Save(0x300));assert!(!controller_edge(0x300,[0x100,0x200,0,0],[0;4]));assert!(!controller_edge(0,[0;4],[0;4]));assert_eq!(effective_controller(GUIDE,false),0);assert_eq!(effective_controller(0,false),0);}
    #[test] fn v2_migration_and_v3(){let legacy=0x4e000000u64|1|2|4|8|(4<<4)|(5<<7)|(4<<10)|((DEFAULT_SHORTCUT as u64)<<13);let mut p=Preferences::unpack(legacy).unwrap();assert_eq!(p.controller,GUIDE);assert_eq!(Preferences::unpack(legacy&!1).unwrap().controller,0);p.controller=0x300;assert_eq!(Preferences::unpack(p.pack()),Some(p));}
    #[test] fn nav_bindings(){let mut p=Preferences::default();assert!(p.shortcuts_valid());p.settings_key=CTRL|0x7b;p.settings_pad=0x4000;p.ps_prompts=true;assert_eq!(Preferences::unpack_v5(p.pack_v5()),Some(p));p.shortcut=p.settings_key;assert!(!p.shortcuts_valid());p.shortcut=DEFAULT_SHORTCUT;p.settings_pad=GUIDE;assert!(!p.shortcuts_valid());p.settings_pad=0x300;assert!(!p.shortcuts_valid());p.settings_pad=0x200;p.controller=0;assert!(p.shortcuts_valid());}
    #[test] fn overlay_bindings_can_be_disabled(){
        let mut p=Preferences::default();p.toggle_overlay_binding(0);p.toggle_overlay_binding(1);
        assert_eq!((p.controller,p.shortcut),(0,0));assert!(p.shortcuts_valid());
        assert_eq!(Preferences::unpack_v5(p.pack_v5()),Some(p));
        assert!(!shortcut_held(0,0,false,|_|true));
        p.toggle_overlay_binding(0);p.toggle_overlay_binding(1);assert_eq!(p,Preferences::default());
    }
    #[test] fn nav_sound_is_saved(){
        let mut p=Preferences::default();assert!(p.with_console(0x4d32_0000_0000_0000).nav_sound);
        p.change_page(3,7,1);assert!(!p.nav_sound&&p.sound);
        assert!(!Preferences::default().with_console(p.pack_console()).nav_sound);
        p.change_page(3,INTERFACE_RESET_ROW,1);assert!(p.nav_sound);
    }
    #[test] fn old_nav_migrates(){let mut p=Preferences::default();p.settings_pad=0x8000;p.settings_key=0x75;p.volume=2;let q=Preferences::unpack_v4(p.pack_v4()).unwrap().migrate_nav();assert_eq!(q.settings_pad,DEFAULT_SETTINGS_PAD);assert_eq!(q.settings_key,DEFAULT_SETTINGS_KEY);assert_eq!(q.volume,2);assert!(q.shortcuts_valid());}
    #[test] fn grouped_controls_hit_areas(){
        for page in 0..=4 {for row in 0..page_rows(page) {
            let y=row_top(page,row);assert_eq!(row_at(page,y+1.0),Some(row));
            assert_eq!(row_at(page,y+row_height(page,row)-1.0),Some(row));
            if row+1<page_rows(page){assert!(y+row_height(page,row)<=row_top(page,row+1));}
        }assert!(rows_end(page)<1000.0);}
        for group in 0..3 {assert_eq!(row_at(1,ROW_Y+group as f32*110.0+10.0),None);}
    }
    #[test] fn layout_rows_and_storage(){
        let mut p=Preferences::default();
        assert_eq!((p.notification_corner(),p.notification_seconds(),p.right_side),(Corner::TopRight,4.5,false));
        p.change_page(2,4,-1);assert_eq!(p.corner,6);
        p.change_page(2,4,1);p.change_page(2,4,1);assert_eq!(p.notification_corner(),Corner::BottomRight);
        for _ in 0..9 {p.change_page(2,5,1);}assert_eq!(p.notification_seconds(),15.0);
        p.change_page(3,2,1);assert!(p.right_side);
        let q=Preferences::default().with_layout(Some(p.pack_layout()));
        assert_eq!((q.right_side,q.corner,q.duration),(p.right_side,p.corner,p.duration));
        // Unknown or out-of-range layout values keep the defaults.
        assert_eq!(Preferences::default().with_layout(Some(0x4c31_0000_0000_00f0)),Preferences::default());
        assert_eq!(Preferences::default().with_layout(Some(1)),Preferences::default());
        p.change_page(2,8,1);assert_eq!((p.corner,p.duration),(6,DEFAULT_DURATION));assert!(p.right_side);
        p.change_page(3,INTERFACE_RESET_ROW,1);assert!(!p.right_side);
        // The test notification and theme rows change no preference.
        let old=p;p.change_page(2,3,1);p.change_page(3,THEME_ROW,1);p.change_page(3,FOLDER_ROW,1);assert_eq!(p,old);
        assert_eq!((click_dir(2,0,240.0),click_dir(2,0,300.0),click_dir(3,THEME_ROW,170.0),click_dir(3,THEME_ROW,260.0)),(-1,1,-1,1));
    }
    #[test] fn automatic_pause_is_retired_after_upgrade(){
        let mut old=Preferences::default();old.pause=true;old.ps_prompts=true;old.volume=2;old.right_side=true;old.duration=4;old.corner=2;
        let migrated=old.without_legacy_auto_pause();
        assert_eq!(migrated,Preferences{pause:false,..old});
        assert!(!Preferences::default().pause);
        let mut retired=migrated;retired.change_page(4,0,1);assert!(!retired.pause);
        assert!(!Preferences::unpack_v5(retired.pack_v5()).unwrap().pause);
        retired.change_page(4,1,1);assert!(!retired.pause);
        assert_eq!(page_rows(ROOT),3);
        assert_eq!(row_at(ROOT,row_top(ROOT,3)+1.0),None);
    }
    #[test] fn bounds_and_reset(){let mut p=Preferences::default();p.change(2,0,1);assert_eq!(p.scale,5);p.change(1,4,1);assert_eq!(p,Preferences::default());}
}

#[cfg(test)]
#[test]
fn native_controller_has_an_independent_slot() {
    assert!(controller_edge(GUIDE,[0,0,0,0,GUIDE],[0;5]));
    assert!(!controller_edge(0x300,[0x100,0,0,0,0x200],[0;5]));
}

#[cfg(test)]
#[test] fn console_layout_roundtrip(){let p=Preferences{corner:5,interface_style:3,notification_style:4,preview_kind:3,prompt_mode:2,..Preferences::default()};assert_eq!(Preferences::default().with_console(p.pack_console()),p);assert_eq!(p.preview_variant(),if cfg!(all(windows,feature="community-build")){None}else{Some("ps5-platinum")});assert_eq!(Preferences{corner:6,..p}.corner_for(2),Corner::BottomCenter);}

#[cfg(all(test,windows,feature="community-build"))]
#[test] fn community_notifications_are_native_without_overwriting_preference(){
    let mut p=Preferences{notification_style:4,preview_kind:3,..Preferences::default()};
    assert_eq!(p.effective_notification(),1);
    assert_eq!(p.notification_label(),"Meritline");
    assert_eq!(p.preview_variant(),None);
    p.change_page(2,6,1);p.change_page(2,7,1);
    assert_eq!((p.notification_style,p.preview_kind),(4,3));
}
