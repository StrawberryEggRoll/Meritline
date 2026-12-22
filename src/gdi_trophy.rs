//! Experimental CPU-rendered pause icon. No D3D hooks or native texture writes.
//! Automatic reference geometry; F8 optionally corrects the center. A flat-background mask
//! interpolates surrounding scanlines. This is not native hiding.
use super::{Canvas, HANDLE, RECT, POINT, pause_lifecycle, pause_owner, layer_mode, log};
use crate::win::{GetAsyncKeyState, GetDC, ReleaseDC, ShowWindow};
use std::time::Instant;
#[link(name="user32")]
extern "system" { fn GetCursorPos(p:*mut POINT)->i32; fn IsWindowVisible(w:HANDLE)->i32; }
#[link(name="gdi32")]
extern "system" {
    fn BitBlt(dst:HANDLE,dx:i32,dy:i32,w:i32,h:i32,src:HANDLE,x:i32,y:i32,rop:u32)->i32;
 }

pub(super) struct Trophy {
    win:HANDLE, owner:HANDLE, center:Option<(f32,f32)>, held:bool,
    capture:Option<Canvas>, fast_capture:Option<Canvas>, committed:Vec<u32>, skipped:bool, unfocused:bool, scene:usize, shown:bool, opened:Option<std::time::Instant>, visible_once:bool, edges:Vec<u32>, palette:[u32;2], last_palette:[u32;2], timing:[Delays;2],
    last_state:Option<i32>, hover:Hover, cover:Vec<bool>,
    glyphs:Option<(i32,Vec<u32>,Vec<u32>)>,
    cache:Option<(i32,i32,i32,i32,Canvas)>, // state, x, y, size, canvas
}
impl Trophy {
    pub(super) fn new(win:HANDLE)->Self {
        log("GDI PAT9: PAT16 recovery; CPU trophy; automatic reference positioning; F8 optional; row-interpolated visual mask only");
        Self{win,owner:std::ptr::null_mut(),center:None,held:false,capture:None,fast_capture:None,committed:Vec::new(),skipped:false,unfocused:false,scene:0,shown:false,opened:None,visible_once:false,edges:Vec::new(),palette:[0xf5f5f5,0x191919],last_palette:[0;2],timing:Default::default(),last_state:None,hover:Hover::default(),cover:Vec::new(),glyphs:None,cache:None}
    }
    pub(super) fn active(&self)->bool { self.scene!=0 }
    // Only shorten the next runtime sleep while a real selection is outstanding.
    pub(super) fn hover_sleep(&self)->Option<u64>{
        if !self.active() || self.unfocused || !self.shown {return None;}
        let t=self.hover.changed_at?;
        let (_,sel,_)=self.hover.prev?;
        let age=t.elapsed().as_millis() as u64;
        let estimate=self.timing[sel as usize].median();
        if age>(estimate*3).clamp(65,120){return None;}
        Some(if age+8<estimate {2} else {1})
    }
    fn hide(&mut self){if self.shown{unsafe{ShowWindow(self.win,0);};self.shown=false;pause_lifecycle::pat_visual("overlay_hidden");}}
    fn reset_visual(&mut self){
        self.hide();self.cache=None;self.scene=0;self.opened=None;
        self.visible_once=false;self.edges.clear();self.committed.clear();
        self.hover=Hover::default();self.last_state=None;self.skipped=false;
    }
    pub(super) fn tick(&mut self,game:HANDLE,rect:Option<RECT>,focused:bool,hub:bool){
        let pressed=unsafe{GetAsyncKeyState(0x77)}<0;
        let edge=pressed&&!self.held; self.held=pressed;
        if game!=self.owner {self.hide();self.cache=None;self.center=None;self.scene=0;self.unfocused=false;self.owner=game;self.timing=Default::default();self.palette=[0xf5f5f5,0x191919];}
        if hub||rect.is_none() {
            self.unfocused=!focused;
            self.reset_visual();
            return;
        }
        if !focused {
            if !self.unfocused {pause_lifecycle::pat_visual("PAT16 SUSPEND capture_only");}
            self.unfocused=true;
            // Retain only an already verified, owned non-topmost surface.
            // Never sample desktop pixels while another application has focus.
            let valid=match pause_lifecycle::pat4_sidebar_live(self.scene){
                Ok(live)=>live,
                Err(())=>self.shown, // contention is not a page transition
            };
            let r=rect.unwrap();
            let w=r.right-r.left;let h=r.bottom-r.top;
            let same_geometry=if w>=100&&h>=100 {
                let (cx,cy)=self.center.unwrap_or((64.0/1078.0*h as f32/w as f32,609.0/1078.0));
                let size=((h as f32*0.038).round() as i32).clamp(20,100);
                let x=r.left+(cx*w as f32).round() as i32-size/2;
                let y=r.top+(cy*h as f32).round() as i32-size/2;
                self.cache.as_ref().is_some_and(|c|(c.1,c.2,c.3)==(x,y,size))
            }else{false};
            if !valid||!same_geometry {self.reset_visual();}
            return;
        }
        if self.unfocused {
            self.unfocused=false;
            // Retain the verified surface until the next live page sample.
            // Invalidate the pixel comparison so the first focused tick repaints.
            self.edges.clear();self.committed.clear();self.hover=Hover::default();
            pause_lifecycle::pat_visual("PAT24 FOCUS visual resume");
        }
        if self.shown && unsafe { IsWindowVisible(self.win) }==0 {
            self.shown=false;self.edges.clear();self.committed.clear();
            pause_lifecycle::pat_visual("PAT24 FOCUS window hidden; revalidate");
        }
        let selection_start=Instant::now();
        let (seq,selected)=match pause_lifecycle::pat2_selection(){
            Ok(Some(pair))=>pair,
            Err(())=>{return;},
            _=>{
                if self.scene!=0 {pause_lifecycle::pat_visual("PAT16 HIDE page_or_selection_unverified");}
                self.scene=0;self.hide();self.cache=None;self.edges.clear();self.opened=None;self.visible_once=false;return;
            }
        };
        let selection_end=Instant::now();
        self.skipped=false;
        if self.scene!=seq {
            self.hide();self.cache=None;self.edges.clear();
            self.scene=seq;self.opened=Some(std::time::Instant::now());self.visible_once=false;
        }
        let Some(r)=rect else{self.hide();return;};
        let w=r.right-r.left;let h=r.bottom-r.top;
        if w<100||h<100||self.win.is_null(){self.hide();return;}
        if edge&&focused {
            let mut p=POINT::default();
            if unsafe{GetCursorPos(&mut p)}!=0 && p.x>=r.left&&p.x<r.right&&p.y>=r.top&&p.y<r.bottom {
                self.hide();self.cache=None;self.center=Some(((p.x-r.left) as f32/w as f32,(p.y-r.top) as f32/h as f32));
                log("GDI PAT9 calibrated");
            }
        }
        let (cx,cy)=self.center.unwrap_or((64.0/1078.0*h as f32/w as f32,609.0/1078.0));
        let size=((h as f32*0.038).round() as i32).clamp(20,100);
        let x=r.left+(cx*w as f32).round() as i32-size/2;
        let y=r.top+(cy*h as f32).round() as i32-size/2;
        if x-2<r.left||y<r.top||x+size+1>=r.right||y+size>r.bottom{self.hide();return;}
        let same_geometry=self.cache.as_ref().is_some_and(|c|(c.1,c.2,c.3)==(x,y,size));
        if !same_geometry {self.hide();self.cache=None;self.hover=Hover::default();}
        // Keep the owned window in its existing Z order while unfocused.
        // Never sample another foreground application to repaint the mask.
        let offset=(h as f32*72.0/1078.0).round() as i32;
        if y+offset+size>r.bottom {self.hide();return;}
        let capture_start=Instant::now();
        // During a selection transition only the trophy row is needed. Keep
        // separate DIBs so switching capture sizes never reallocates each tick.
        let fast=self.shown && same_geometry && (self.hover.prev.is_some_and(|(_,sel,_)|sel!=selected) || self.hover_sleep().is_some());
        let frame=if fast {capture(&mut self.fast_capture,x-2,y,size+4,size)}
            else {capture(&mut self.capture,x-2,y,size+4,size+offset)};
        let Some(frame)=frame else{self.hide();return;};
        let capture_end=Instant::now();
        // Only gate initial appearance on the original icons. During navigation
        // the Settings icon itself passes through a low contrast transition.
        if !fast && !visible(frame,size,offset) {
            if self.shown {pause_lifecycle::pat_visual("PAT16 HIDE sidebar_reference_missing");}
            self.hide();self.cache=None;self.edges.clear();return;
        }
        if !self.shown && !visible(frame,size,0){return;}
        if !self.shown { self.cover=slider_cover(frame,size,offset); }
        let render_start=Instant::now();
        if !fast {learn_palette(frame,size,offset,&mut self.palette);}
        let previous_hover=self.hover.prev;
        let bright=self.hover.sample(selected,frame,size,&mut self.timing);
        let detected=Instant::now();
        let selection_changed=previous_hover.is_some_and(|(_,sel,_)|sel!=selected);
        let visual_changed=previous_hover.is_some_and(|(_,_,level)|(level>=140)!=bright);
        let rendered_scene=if bright{2}else{1};
        let stride=(size+4) as usize;
        let sides=||frame.chunks_exact(stride).take(size as usize)
            .flat_map(|r|[r[0]&0xffffff,r[stride-1]&0xffffff]);
        if self.shown && same_geometry && self.last_state==Some(rendered_scene)
            && self.last_palette==self.palette && sides().eq(self.edges.iter().copied()){
            if selection_changed || visual_changed {pause_lifecycle::pat_visual(&format!("PAT16 TIMING selected={selected} bright={bright} selection_changed={selection_changed} visual_changed={visual_changed} selection_read_us={} capture_us={} result=unchanged",selection_end.duration_since(selection_start).as_micros(),capture_end.duration_since(capture_start).as_micros()));}
            return;
        }
        self.edges.clear();
        self.edges.extend(sides());
        self.last_palette=self.palette;
        let bg=background(frame,size);
        // Both premultiplied variants come from the same outline, once per size.
        if self.glyphs.as_ref().map(|g|g.0)!=Some(size){
            let (normal,filled)=glyph_pair(size);
            self.glyphs=Some((size,normal,filled));
        }
        let mut canvas=match self.cache.take(){
            Some((_,_,_,_,c))=>c,
            None=>{let Some(c)=Canvas::new(size,size) else{return;}; c}
        };
        let changed=self.last_state!=Some(rendered_scene);
        let (_,normal,filled)=self.glyphs.as_ref().unwrap();

        // Only erase the original sliders. Everywhere else Windows composites
        // the premultiplied trophy directly over the game's live highlight.
        for (i,dst) in canvas.px().iter_mut().enumerate(){
            let back=bg[i];
            let level=(((back>>16)&255)+((back>>8)&255)+(back&255))/3;
            let mix=level.saturating_sub(54).min(172);
            let a=(normal[i]*(172-mix)+filled[i]*mix+86)/172;
            let ink=|k:u32| (((self.palette[0]>>k)&255)*(172-mix)+((self.palette[1]>>k)&255)*mix+86)/172;
            if !self.cover[i] {
                let c=|k:u32| (ink(k)*a+127)/255;
                *dst=(a<<24)|(c(16)<<16)|(c(8)<<8)|c(0);
                continue;
            }
            let blend=|k:u32| (ink(k)*a+((back>>k)&255)*(255-a)+127)/255;
            *dst=0xff000000|(blend(16)<<16)|(blend(8)<<8)|blend(0);
        }
        // A logical selection alone cannot commit a new image. Compare the
        // actual premultiplied pixels, including the sparse background mask.
        if self.shown && same_geometry && canvas.px()==self.committed.as_slice() {
            self.cache=Some((rendered_scene,x,y,size,canvas));
            return;
        }
        let update_start=Instant::now();
        let updated=(self.shown || pause_owner(self.win,game))&&layer_mode(self.win,&canvas,x,y,255,true);
        let update_end=Instant::now();
        if selection_changed || visual_changed || changed || self.hover.changed_at.is_some_and(|t|t.elapsed().as_millis()<=120) {
            let direction=if selected {"in"}else{"out"};
            let age=self.hover.changed_at.map(|t|update_end.saturating_duration_since(t).as_micros().to_string()).unwrap_or_else(||"NA".to_string());
            let gap=previous_hover.map(|(t,_,_)|detected.saturating_duration_since(t).as_micros().to_string()).unwrap_or_else(||"NA".to_string());
            pause_lifecycle::pat_visual(&format!("PAT16 TIMING direction={direction} selected={selected} bright={bright} selection_changed={selection_changed} visual_changed={visual_changed} selection_read_us={} capture_us={} fast_capture={fast} sample_gap_us={gap} render_us={} update_us={} detected_to_update_us={} selection_age_us={age} tick_us={} updated={updated}",selection_end.duration_since(selection_start).as_micros(),capture_end.duration_since(capture_start).as_micros(),update_start.duration_since(render_start).as_micros(),update_end.duration_since(update_start).as_micros(),update_end.duration_since(detected).as_micros(),update_end.duration_since(selection_start).as_micros()));
        }
        if updated {
            self.committed.clear(); self.committed.extend_from_slice(canvas.px());
            if !self.visible_once {
                if let Some(t)=self.opened {log(&format!("GDI PAT9 sidebar visual ready after {} ms",t.elapsed().as_millis()));}
                self.visible_once=true;
            }
            if !self.shown {pause_lifecycle::pat_visual("overlay_shown");}
            if !self.shown || changed {pause_lifecycle::pat_visual(if bright {"overlay_filled"} else {"overlay_outline"});}
            self.shown=true;self.last_state=Some(rendered_scene);self.cache=Some((rendered_scene,x,y,size,canvas));
        }else{self.hide();self.cache=None;self.edges.clear();}
    }
}

#[derive(Default)]
struct Delays { values:[u64;7], count:usize, next:usize }
impl Delays {
    fn add(&mut self,ms:u64){
        if !(1..=120).contains(&ms){return;}
        self.values[self.next]=ms;
        self.next=(self.next+1)%7;
        self.count=(self.count+1).min(7);
    }
    fn median(&self)->u64{
        if self.count==0{return 22;}
        let mut data=self.values;
        let v=&mut data[..self.count];
        v.sort_unstable();
        (v[(self.count-1)/2]+v[self.count/2]+1)/2
    }
}
// Sample the exposed native strip. The timing probe never paints ahead of it.
#[derive(Default)]
struct Hover {
    prev:Option<(Instant,bool,u32)>,
    origin:Option<bool>,
    onset:Option<(Instant,Instant)>,
    selection:Option<Instant>,
    changed_at:Option<Instant>,
}
impl Hover {
    fn sample(&mut self,sel:bool,f:&[u32],s:i32,timing:&mut [Delays;2])->bool{
        let now=Instant::now();
        let mut sum=0u32;
        for j in 2..=6 {
            let row=(s*j/8)*(s+4);
            for dx in [0,1,s+2,s+3] {
                let q=f[(row+dx) as usize];
                sum+=((q>>16)&255)+((q>>8)&255)+(q&255);
            }
        }
        let level=sum/60;
        let (last,old,previous)=self.prev.unwrap_or((now,sel,level));
        self.prev=Some((now,sel,level));
        if old!=sel {
            self.changed_at=Some(now);
            self.selection=if self.origin==Some(!sel){Some(now)}else{None};
        }
        if self.selection.is_some_and(|t|now.duration_since(t).as_millis()>120){
            self.selection=None;
        }
        // Nominal SDR endpoints 32 and 248. Track both edges, including
        // those where the game updates its selection after presentation.
        let endpoint=if level<=54 {Some(false)} else if level>=226 {Some(true)} else {None};
        if let Some(from)=self.origin {
            if endpoint==Some(from) {
                self.onset=None;
            } else {
                let (before,first)=*self.onset.get_or_insert((last,now));
                if endpoint==Some(!from) {
                    let direction=if from {"out"} else {"in"};
                    let lag=match self.selection.take(){
                        Some(t) if sel!=from && t<=first=>{
                            let ms=first.duration_since(t).as_millis() as u64;
                            timing[sel as usize].add(ms);
                            ms.to_string()
                        },
                        _=>"NA".to_string()
                    };
                    let learned=timing[(!from) as usize].median();
                    let lower=last.saturating_duration_since(first).as_micros();
                    let upper=now.duration_since(before).as_micros();
                    let sample=now.duration_since(last).as_micros();
                    pause_lifecycle::pat_visual(&format!("PAT9 HOVER direction={direction} onset_delay_ms={lag} median_ms={learned} fade_min_us={lower} fade_max_us={upper} sample_us={sample} previous={previous} level={level}"));
                    self.onset=None;
                }
            }
        }
        if endpoint.is_some(){self.origin=endpoint;}
        level>=140
    }
}
// Detect the stock icon before covering it. Include both hollow and solid
// slider knobs using the identical Settings row directly underneath.
fn luminance(p:u32)->u32 { (((p>>16)&255)+((p>>8)&255)+(p&255))/3 }
fn learn_palette(f:&[u32],s:i32,offset:i32,palette:&mut [u32;2]) {
    let stride=(s+4) as usize;
    let rows=&f[offset as usize*stride..(offset+s) as usize*stride];
    let first=luminance(rows[0]);
    let state=if first<=54 {0} else if first>=226 {1} else {return;};
    let mut candidates=Vec::new();
    for row in rows.chunks_exact(stride) {
        let l=luminance(row[0]); let r=luminance(row[stride-1]);
        if l.abs_diff(first)>12 || r.abs_diff(first)>12 {return;}
        for &p in &row[2..stride-2] {
            let v=luminance(p);
            let contrast=if state==0 {v.saturating_sub(l)} else {l.saturating_sub(v)};
            if contrast>=100 {candidates.push((contrast,p&0xffffff));}
        }
    }
    if candidates.len()<6 {return;}
    candidates.sort_unstable_by_key(|p|std::cmp::Reverse(p.0));
    // Median of the strongest six pixels rejects isolated capture noise.
    let mut rgb=0;
    for k in [0,8,16] {
        let mut channel=[0u32;6];
        for (i,p) in candidates.iter().take(6).enumerate(){channel[i]=(p.1>>k)&255;}
        channel.sort_unstable(); rgb|=((channel[2]+channel[3]+1)/2)<<k;
    }
    palette[state]=rgb;
}
fn slider_cover(f:&[u32],s:i32,offset:i32)->Vec<bool>{
    let mut mask=vec![false;(s*s) as usize];
    let pad=(s/20).max(1);
    for off in [0,offset] {
        for y in 0..s {
            let row=((off+y)*(s+4)) as usize;
            for x in 0..s {
                let p=f[row+2+x as usize];
                let b=f[row];
                if ((p&255) as i32-(b&255) as i32).abs()<45 {continue;}
                for v in (y-pad).max(0)..=(y+pad).min(s-1){
                    for u in (x-pad).max(0)..=(x+pad).min(s-1){
                        mask[(v*s+u) as usize]=true;
                    }
                }
            }
        }
    }
    mask
}
fn glyph_pair(size:i32)->(Vec<u32>,Vec<u32>){
    let sz=size as f32*0.60*1.24;
    let origin=(size as f32-sz)*0.5;
    let start=crate::draw::dashboard::TROPHY*2*96*96;
    let outline=&crate::draw::dashboard::ICON_MASKS[start..start+96*96];
    let normal=raster(size,sz,origin,outline);
    let selected=fill_outline(outline,96);
    (normal,raster(size,sz,origin,&selected))
}
// Label transparent components. Only the enclosed component containing the
// central cup seed is filled; handle openings and exterior remain untouched.
fn fill_outline(outline:&[u8],n:usize)->Vec<u8>{
    let mut seen=vec![false;n*n];
    let mut result=outline.to_vec();
    let mut best=Vec::new();
    let mut best_score=0usize;
    for start in 0..n*n {
        if seen[start] || outline[start]>=128 {continue;}
        let mut queue=std::collections::VecDeque::new();
        let mut component=Vec::new();
        let mut exterior=false;
        let mut score=0usize;
        seen[start]=true;queue.push_back(start);
        while let Some(i)=queue.pop_front(){
            let x=i%n;let y=i/n;
            component.push(i);
            exterior |= x==0||y==0||x+1==n||y+1==n;
            // The cup interior intersects the center of the upper half.
            if x*8>=n*3 && x*8<=n*5 && y*8>=n && y*8<=n*4 {score+=1;}
            for j in [if x>0{Some(i-1)}else{None},if x+1<n{Some(i+1)}else{None},if y>0{Some(i-n)}else{None},if y+1<n{Some(i+n)}else{None}].into_iter().flatten(){
                if !seen[j] && outline[j]<128 {seen[j]=true;queue.push_back(j);}
            }
        }
        if !exterior && score>best_score {best_score=score;best=component;}
    }
    for i in best {result[i]=255;}
    result
}

fn raster(size:i32,sz:f32,origin:f32,outline:&[u8])->Vec<u32>{
    let mut pixels=vec![0u32;(size*size) as usize];
        for (i,pixel) in pixels.iter_mut().enumerate(){
            let px=(i % size as usize) as f32+0.5;
            let py=(i / size as usize) as f32+0.5;
            let mut sum=0u32;
            for dy in [-0.375f32,-0.125,0.125,0.375]{for dx in [-0.375f32,-0.125,0.125,0.375]{
                let u=((px+dx-origin)*96.0/sz).floor() as i32;
                let v=((py+dy-origin)*96.0/sz).floor() as i32;
                if (0..96).contains(&u)&&(0..96).contains(&v){
                    let j=(v*96+u) as usize;
                    sum+=u32::from(outline[j]);
                }
            }}
            *pixel=(sum+8)/16;
        }
    pixels
}
// Single top-down BGRA DIB read per active tick. Never store screenshots on disk.
fn capture(slot:&mut Option<Canvas>,x:i32,y:i32,w:i32,h:i32)->Option<&[u32]>{
    if slot.as_ref().map(|c|(c.w,c.h))!=Some((w,h)){*slot=Canvas::new(w,h);}
    let c=slot.as_mut()?;
    unsafe{
        let dc=GetDC(std::ptr::null_mut());
        if dc.is_null(){return None;}
        let copied=BitBlt(c.dc,0,0,w,h,dc,x,y,0x00cc0020);
        let flushed=crate::win::GdiFlush();
        ReleaseDC(std::ptr::null_mut(),dc);
        if copied==0||flushed==0{return None;}
    }
    Some(c.px())
}
fn visible(frame:&[u32],s:i32,offset:i32)->bool{
    let mut hits=0;
    for j in 1..8 {
        let row=((offset+s*j/8)*(s+4)) as usize;
        let bg=frame[row+3];
        for i in 1..8 {
            let q=frame[row+2+(s*i/8) as usize];
            if [0u32,8,16].iter().all(|&k|(((q>>k)&255) as i32-((bg>>k)&255) as i32).abs()>100){
                hits+=1;if hits>=2{return true;}
            }
        }
    }
    false
}
fn background(frame:&[u32],s:i32)->Vec<u32>{
    let mut out=Vec::with_capacity((s*s) as usize);
    for row in frame.chunks_exact((s+4) as usize).take(s as usize){
        let l=row[0];let r=row[(s+3) as usize];
        for i in 0..s{
            let t=(i+2) as u32;let d=(s+3) as u32;
            let c=|k:u32| (((l>>k)&255)*(d-t)+((r>>k)&255)*t+d/2)/d;
            out.push(0xff000000|(c(16)<<16)|(c(8)<<8)|c(0));
        }
    }
    out
}

#[cfg(test)]
mod pat8_tests {
    use super::*;
    #[test]
    fn fill_preserves_exterior(){
        let mut a=vec![0u8;49];
        for y in 1..6 {for x in 1..6 {if x==1||x==5||y==1||y==5 {a[y*7+x]=255;}}}
        let b=fill_outline(&a,7);
        assert_eq!(b[24],255);assert_eq!(b[0],0);assert_eq!(b[7],0);
        assert_eq!(b.iter().filter(|&&v|v==255).count(),25);
    }
    #[test]
    fn fill_keeps_handle_holes(){
        let n=21;let mut a=vec![0u8;n*n];
        for (l,r,t,b) in [(7,13,3,12),(2,7,4,9),(13,18,4,9)] {
            for y in t..=b {for x in l..=r {
                if x==l||x==r||y==t||y==b {a[y*n+x]=255;}
            }}
        }
        let b=fill_outline(&a,n);
        assert_eq!(b[7*n+10],255);
        assert_eq!(b[6*n+4],0);assert_eq!(b[6*n+16],0);
        assert_eq!(b[0],0);
        for (i,&v) in a.iter().enumerate(){assert!(b[i]>=v);}
    }
    #[test]
    fn direction_history_is_bounded(){
        let mut d=Delays::default();
        for ms in [20,21,22,44,23,22,45,400]{d.add(ms);}
        assert_eq!(d.median(),22);
        for _ in 0..7{d.add(10);}
        assert_eq!(d.median(),10);
    }
    #[test]
    fn rapid_reversal_cancels_wait(){
        let mut h=Hover::default();
        let mut t:[Delays;2]=Default::default();
        let dark=[0x232323u32;24*20];
        assert!(!h.sample(false,&dark,20,&mut t));
        assert!(!h.sample(true,&dark,20,&mut t));
        assert!(h.selection.is_some());
        assert!(!h.sample(false,&dark,20,&mut t));
        assert!(h.selection.is_none());
    }
}
