//! Use one Pango/Cairo text backend for every string in a software canvas.
//! Preserve requested theme families and weights; fail open as a whole canvas
//! if optional libraries are missing, avoiding a mixed ASCII/Unicode font.
use crate::{draw::{self, TextCmd}, theme::Color};
use std::{cell::RefCell, collections::VecDeque, ffi::{c_char,c_void}, rc::Rc};
type Ptr=*mut c_void;
#[link(name="dl")]
extern "C" {
    fn dlopen(name:*const c_char,flags:i32)->Ptr;
    fn dlsym(handle:Ptr,name:*const c_char)->Ptr;
    fn dlclose(handle:Ptr)->i32;
}
struct Api {
    handle:Ptr,
    surface:unsafe extern "C" fn(*mut u8,i32,i32,i32,i32)->Ptr,
    surface_status:unsafe extern "C" fn(Ptr)->i32,
    surface_destroy:unsafe extern "C" fn(Ptr),
    flush:unsafe extern "C" fn(Ptr),
    create:unsafe extern "C" fn(Ptr)->Ptr,
    status:unsafe extern "C" fn(Ptr)->i32,
    destroy:unsafe extern "C" fn(Ptr),
    move_to:unsafe extern "C" fn(Ptr,f64,f64),
    source:unsafe extern "C" fn(Ptr,f64,f64,f64,f64),
    layout:unsafe extern "C" fn(Ptr)->Ptr,
    desc:unsafe extern "C" fn(*const c_char)->Ptr,
    desc_free:unsafe extern "C" fn(Ptr),
    desc_size:unsafe extern "C" fn(Ptr,f64),
    desc_family:unsafe extern "C" fn(Ptr,*const c_char),
    desc_weight:unsafe extern "C" fn(Ptr,i32),
    set_desc:unsafe extern "C" fn(Ptr,Ptr),
    text:unsafe extern "C" fn(Ptr,*const c_char,i32),
    width:unsafe extern "C" fn(Ptr,i32),
    wrap:unsafe extern "C" fn(Ptr,i32),
    alignment:unsafe extern "C" fn(Ptr,i32),
    size:unsafe extern "C" fn(Ptr,*mut i32,*mut i32),
    unknown:unsafe extern "C" fn(Ptr)->i32,
    show:unsafe extern "C" fn(Ptr,Ptr),
    unref:unsafe extern "C" fn(Ptr),
}
impl Drop for Api{fn drop(&mut self){unsafe{dlclose(self.handle);}}}
impl Api {
    fn load()->Option<Self>{
        unsafe {
            let handle=dlopen(c"libpangocairo-1.0.so.0".as_ptr(),2|0x1000); // RTLD_NOW | RTLD_NODELETE (GLib global types)
            if handle.is_null(){return None;}
            macro_rules! sym{($name:literal,$t:ty)=>{{
                let p=dlsym(handle,concat!($name,"\0").as_ptr().cast());
                if p.is_null(){dlclose(handle);return None;}
                std::mem::transmute::<Ptr,$t>(p)
            }};}
            Some(Self{handle,
                surface:sym!("cairo_image_surface_create_for_data",unsafe extern "C" fn(*mut u8,i32,i32,i32,i32)->Ptr),
                surface_status:sym!("cairo_surface_status",unsafe extern "C" fn(Ptr)->i32),
                surface_destroy:sym!("cairo_surface_destroy",unsafe extern "C" fn(Ptr)),
                flush:sym!("cairo_surface_flush",unsafe extern "C" fn(Ptr)),
                create:sym!("cairo_create",unsafe extern "C" fn(Ptr)->Ptr),
                status:sym!("cairo_status",unsafe extern "C" fn(Ptr)->i32),
                destroy:sym!("cairo_destroy",unsafe extern "C" fn(Ptr)),
                move_to:sym!("cairo_move_to",unsafe extern "C" fn(Ptr,f64,f64)),
                source:sym!("cairo_set_source_rgba",unsafe extern "C" fn(Ptr,f64,f64,f64,f64)),
                layout:sym!("pango_cairo_create_layout",unsafe extern "C" fn(Ptr)->Ptr),
                desc:sym!("pango_font_description_from_string",unsafe extern "C" fn(*const c_char)->Ptr),
                desc_free:sym!("pango_font_description_free",unsafe extern "C" fn(Ptr)),
                desc_size:sym!("pango_font_description_set_absolute_size",unsafe extern "C" fn(Ptr,f64)),
                desc_family:sym!("pango_font_description_set_family",unsafe extern "C" fn(Ptr,*const c_char)),
                desc_weight:sym!("pango_font_description_set_weight",unsafe extern "C" fn(Ptr,i32)),
                set_desc:sym!("pango_layout_set_font_description",unsafe extern "C" fn(Ptr,Ptr)),
                text:sym!("pango_layout_set_text",unsafe extern "C" fn(Ptr,*const c_char,i32)),
                width:sym!("pango_layout_set_width",unsafe extern "C" fn(Ptr,i32)),
                wrap:sym!("pango_layout_set_wrap",unsafe extern "C" fn(Ptr,i32)),
                alignment:sym!("pango_layout_set_alignment",unsafe extern "C" fn(Ptr,i32)),
                size:sym!("pango_layout_get_pixel_size",unsafe extern "C" fn(Ptr,*mut i32,*mut i32)),
                unknown:sym!("pango_layout_get_unknown_glyphs_count",unsafe extern "C" fn(Ptr)->i32),
                show:sym!("pango_cairo_show_layout",unsafe extern "C" fn(Ptr,Ptr)),
                unref:sym!("g_object_unref",unsafe extern "C" fn(Ptr)),
            })
        }
    }
    fn raster(&self,key:&Key)->Option<Mask>{
        let (w,h)=(key.w,key.h);
        if w<=0||h<=0||w>2048||h>2048||key.text.len()>16384{return None;}
        let stride=(w+3)&!3;
        let mut bytes=vec![0u8;(stride*h) as usize];
        unsafe{
            // Objects must be released before the backing memory is moved/read.
            struct Owned(Ptr,unsafe extern "C" fn(Ptr));
            impl Drop for Owned{fn drop(&mut self){if !self.0.is_null(){unsafe{(self.1)(self.0)}}}}
            let surface=Owned((self.surface)(bytes.as_mut_ptr(),2,w,h,stride),self.surface_destroy); // CAIRO_FORMAT_A8
            if surface.0.is_null()||(self.surface_status)(surface.0)!=0{return None;}
            let cr=Owned((self.create)(surface.0),self.destroy);
            if cr.0.is_null()||(self.status)(cr.0)!=0{return None;}
            let layout=Owned((self.layout)(cr.0),self.unref);
            let desc=Owned((self.desc)(c"Sans".as_ptr()),self.desc_free);
            if layout.0.is_null()||desc.0.is_null(){return None;}
            let family=std::ffi::CString::new(format!("{}, Noto Sans, Open Sans, Liberation Sans, DejaVu Sans, Sans",key.face)).ok()?;
            (self.desc_family)(desc.0,family.as_ptr());
            (self.desc_weight)(desc.0,i32::from(key.weight.clamp(100,1000)));
            (self.text)(layout.0,key.text.as_ptr().cast(),key.text.len() as i32);
            let wrapped=key.fmt&draw::DT_WORDBREAK!=0;
            let align=if key.fmt&draw::DT_CENTER!=0{1}else if key.fmt&draw::DT_RIGHT!=0{2}else{0};
            (self.width)(layout.0,if wrapped{w*1024}else{-1});
            (self.wrap)(layout.0,2); // PANGO_WRAP_WORD_CHAR
            (self.alignment)(layout.0,align);
            let mut px=f32::from_bits(key.size).clamp(4.,128.) as f64;
            let(mut tw,mut th)=(0,0);
            for _ in 0..12{
                (self.desc_size)(desc.0,px*1024.);
                (self.set_desc)(layout.0,desc.0);
                (self.size)(layout.0,&mut tw,&mut th);
                if tw<=w&&th<=h{break;}
                px=(px*0.85).max(3.);
            }
            // Missing installed fonts are reported, not silently transliterated.
            if (self.unknown)(layout.0)>0{
                static WARN:std::sync::Once=std::sync::Once::new();
                WARN.call_once(||super::log("LANG183 missing system font glyphs; install appropriate Noto fonts"));
            }
            let x=if wrapped{0.}else{match align{1=>(w-tw).max(0) as f64/2.,2=>(w-tw).max(0) as f64,_=>0.}};
            let y=if key.fmt&draw::DT_VCENTER!=0{(h-th).max(0) as f64/2.}else{0.};
            (self.source)(cr.0,1.,1.,1.,1.);
            (self.move_to)(cr.0,x,y);
            (self.show)(cr.0,layout.0);
            (self.flush)(surface.0);
            if (self.status)(cr.0)!=0{return None;}
        }
        Some(Mask{stride:stride as usize,bytes})
    }
}
#[derive(Clone,PartialEq,Eq)]
struct Key{text:String,face:String,weight:u16,w:i32,h:i32,size:u32,fmt:u32}
struct Mask{stride:usize,bytes:Vec<u8>}
struct Cache{api:Option<Api>,recent:VecDeque<(Key,Option<Rc<Mask>>)>,bytes:usize}
thread_local!{
    static CACHE:RefCell<Cache>=RefCell::new({
        let api=Api::load();
        super::log(if api.is_some(){"FONT183 unified text raster backend active (Pango/Cairo)"}else{"LANG183 optional Pango/Cairo unavailable; using HUD font"});
        Cache{api,recent:VecDeque::new(),bytes:0}
    });
}
fn mask(key:Key)->Option<Rc<Mask>>{
    CACHE.with(|cache|{
        let mut cache=cache.borrow_mut();
        if let Some(i)=cache.recent.iter().position(|(k,_)|*k==key){
            let entry=cache.recent.remove(i)?;
            let result=entry.1.clone();
            cache.recent.push_back(entry);return result;
        }
        let result=cache.api.as_ref()?.raster(&key).map(Rc::new);
        let n=result.as_ref().map_or(0,|m|m.bytes.len());
        while cache.recent.len()>=128||cache.bytes+n>8*1024*1024{
            if let Some((_,old))=cache.recent.pop_front(){cache.bytes-=old.map_or(0,|m|m.bytes.len());}else{break;}
        }
        cache.bytes+=n;
        cache.recent.push_back((key,result.clone()));
        result
    })
}
#[cfg(test)]
pub fn requires_unicode(text:&str)->bool{
    text.chars().any(|c|!c.is_ascii()&&!matches!(c,'°'|'µ'|'·'|'×'|'–'))
}
// Straight alpha (RGBA) source-over from Cairo's grayscale coverage mask.
fn blend(dst:&mut [u8],color:Color,coverage:u8){
    let a=(u32::from(color.a)*u32::from(coverage)+127)/255;
    if a==0{return;}
    let old=u32::from(dst[3]);let inverse=255-a;let out=a*255+old*inverse;
    for (i,ch) in [color.r,color.g,color.b].into_iter().enumerate(){
        dst[i]=((u32::from(ch)*a*255+u32::from(dst[i])*old*inverse+out/2)/out) as u8;
    }
    dst[3]=((out+127)/255) as u8;
}
/// Returns true only when the text was drawn into the existing software canvas.
pub fn paint(cmd:&TextCmd,rgba:&mut [u8],cw:i32,ch:i32)->bool{
    if !cmd.x.is_finite()||!cmd.y.is_finite()||!cmd.w.is_finite()||!cmd.h.is_finite()||!cmd.size.is_finite(){return false;}
    let (x,y)=(cmd.x.round() as i32,cmd.y.round() as i32);
    let (w,h)=(cmd.w.floor() as i32,cmd.h.floor() as i32);
    if cmd.text.trim().is_empty()||cmd.color.a==0||w<=0||h<=0||x>=cw||y>=ch||x.saturating_add(w)<=0||y.saturating_add(h)<=0{return true;}
    if w>2048||h>2048||cw<=0||ch<=0{return false;}
    let key=Key{text:cmd.text.clone(),face:cmd.face.clone(),weight:cmd.weight,w,h,size:cmd.size.to_bits(),fmt:cmd.fmt};
    let Some(mask)=mask(key)else{return false;};
    for dy in 0..h{
        let py=y.saturating_add(dy);if py<0||py>=ch{continue;}
        for dx in 0..w{
            let px=x.saturating_add(dx);if px<0||px>=cw{continue;}
            let i=(py as usize*cw as usize+px as usize)*4;
            if let Some(pixel)=rgba.get_mut(i..i+4){blend(pixel,cmd.color,mask.bytes[dy as usize*mask.stride+dx as usize]);}
        }
    }
    true
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn glyph_selection(){assert!(!requires_unicode("LB · 100% × 2"));for s in ["Configurações","Paraíso","Été","Русский","日本語","한국어","中文"]{assert!(requires_unicode(s));}}
    #[test]fn straight_alpha(){let mut p=[0,0,0,0];blend(&mut p,Color{r:255,g:40,b:20,a:255},128);assert_eq!(p,[255,40,20,128]);blend(&mut p,Color{r:0,g:0,b:255,a:255},255);assert_eq!(p,[0,0,255,255]);}
    #[test]fn system_raster_when_available(){
        let Some(api)=Api::load()else{assert!(std::env::var_os("MERITLINE_REQUIRE_UNICODE_TEST").is_none(),"Pango/Cairo required by CI");return;};
        let key=Key{text:"Configurações · Paraíso · É".into(),face:"Sans".into(),weight:400,w:480,h:48,size:24f32.to_bits(),fmt:0};
        let m=api.raster(&key).expect("Pango text raster");assert!(m.bytes.iter().any(|&v|v!=0));
        let plain=Key{text:"Configuracoes · Paraiso · E".into(),..key};
        let n=api.raster(&plain).unwrap();assert_ne!(m.bytes,n.bytes);
    }
}
