// Pure pause-page geometry and cursor policy; used by both rendering and input.
pub const WIDTH:f32=1920.;
pub const UPDATE_BANNER_H:f32=25.;
// Visual preview only; never changes updater state. Set false before release.
pub const UPDATE_BANNER_DEMO:bool=false;
pub const HEIGHT:f32=1080.;
pub const ROWS:usize=8;
pub const ROW_X:f32=47.;
pub const ROW_W:f32=759.;
pub const ROW_Y:f32=221.;
pub const STEP:f32=84.;
pub const ROW_H:f32=78.;
// The game's own Settings tabs, measured at 1080 lines: capitals 19 px high, boxes 5 px apart,
// sides leaning 3 px.
pub const TABS:[(f32,f32);6]=[(92.,132.),(229.,240.),(474.,205.),(684.,150.),(839.,250.),(1094.,195.)];
pub const TAB_Y:f32=97.;
pub const TAB_H:f32=38.;
pub const TAB_LEAN:f32=3.;
pub const TAB_TEXT:f32=27.;
pub const TAB_NEXT_X:f32=1299.;
pub const SUPPORT_TAB:usize=5;
pub const SETTINGS_TAB:usize=4;
pub const SETTINGS_ROWS:usize=18;
pub const COMMUNITY_URL:&str=include_str!("community-url.txt");
pub const QR_SIDE:usize=410;

pub fn pause_platform(device:u8,prompt_mode:usize,fallback_ps:bool)->bool{
    match prompt_mode{1=>false,2=>true,_=>match device{1=>false,2|3=>true,_=>fallback_ps}}
}
// Community uses the existing left-hand cursor, with its own selection.
pub const COMMUNITY_ROWS:usize=3;
pub const COMMUNITY_ROW_Y:f32=221.;
pub const COMMUNITY_ROW_STEP:f32=84.;
pub const CREDIT_PAGE_SIZE:usize=14;
pub const COMMUNITY_LINK_X:f32=1093.;
pub const COMMUNITY_LINK_Y:f32=345.;
pub const COMMUNITY_LINK_W:f32=690.;
pub const COMMUNITY_LINK_H:f32=80.;
pub const QR_CX:f32=998.;
pub const QR_CY:f32=372.5;
pub const CREDITS_TEXT:&str=include_str!("community-credits.txt");
pub fn credit_names(src:&str)->Vec<&str>{
    src.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|name|{
        !name.is_empty()&&!name.starts_with('#')&&name.chars().count()<=64&&!name.chars().any(char::is_control)
    }).take(512).collect()
}
pub fn credits()->&'static [&'static str]{
    static NAMES:std::sync::OnceLock<Vec<&'static str>>=std::sync::OnceLock::new();
    NAMES.get_or_init(||credit_names(CREDITS_TEXT)).as_slice()
}
pub fn credit_pages()->usize{credits().len().div_ceil(CREDIT_PAGE_SIZE).max(1)}
pub fn community_row_hit(x:f32,y:f32)->Option<usize>{
    if !(ROW_X..ROW_X+ROW_W).contains(&x)||y<COMMUNITY_ROW_Y{return None;}
    let i=((y-COMMUNITY_ROW_Y)/COMMUNITY_ROW_STEP).floor() as usize;
    if i<COMMUNITY_ROWS&&y<COMMUNITY_ROW_Y+i as f32*COMMUNITY_ROW_STEP+ROW_H{Some(i)}else{None}
}
pub fn community_link_hit(x:f32,y:f32)->bool{
    (COMMUNITY_LINK_X..COMMUNITY_LINK_X+COMMUNITY_LINK_W).contains(&x)&&(COMMUNITY_LINK_Y..COMMUNITY_LINK_Y+COMMUNITY_LINK_H).contains(&y)
}
pub fn credit_page_hit(x:f32,y:f32)->Option<bool>{
    if !(880.0..925.0).contains(&y){return None;}
    if (908.0..960.0).contains(&x){Some(false)}else if (1100.0..1152.0).contains(&x){Some(true)}else{None}
}
// One measured right-aligned group, shared by the pause renderer and mouse input.
pub const FOOTER_RIGHT:f32=1866.;
pub const FOOTER_CENTER_Y:f32=1036.;
pub const FOOTER_BADGE_H:f32=29.;
pub const FOOTER_TEXT_H:f32=42.;
pub const FOOTER_LABEL_GAP:f32=11.;
pub const FOOTER_ACTION_GAP:f32=20.;
pub const FOOTER_FONT_SIZE:f32=24.;
pub const FOOTER_OPTICAL_Y:f32=-1.5;
pub const FOOTER_STROKE:f32=1.4;
// Round radial offsets only after applying the display scale. Opposite
// samples are exact integer negatives to avoid asymmetric GDI truncation.
pub fn footer_stroke_offsets(scale:f32)->[(f32,f32);8]{
    let r=(FOOTER_STROKE*scale).round().max(1.);
    let d=(FOOTER_STROKE*scale*std::f32::consts::FRAC_1_SQRT_2).round().max(1.);
    [(-r,0.),(r,0.),(0.,-r),(0.,r),(-d,-d),(d,d),(-d,d),(d,-d)]
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct FooterItem { pub left:f32, pub text_width:f32, pub badge_x:f32, pub badge_width:f32 }
impl FooterItem {
    pub fn right(self)->f32{self.badge_x+self.badge_width}
    fn contains(self,x:f32,y:f32)->bool{
        (self.left..=self.right()).contains(&x)
            && (FOOTER_CENTER_Y-FOOTER_TEXT_H/2.0..=FOOTER_CENTER_Y+FOOTER_TEXT_H/2.).contains(&y)
    }
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct FooterLayout { pub primary:Option<FooterItem>, pub back:FooterItem }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum FooterAction { Primary, Back }
impl FooterLayout {
    pub fn hit(self,x:f32,y:f32)->Option<FooterAction>{
        if self.back.contains(x,y){Some(FooterAction::Back)}
        else if self.primary.is_some_and(|r|r.contains(x,y)){Some(FooterAction::Primary)}
        else{None}
    }
}
pub fn footer_layout(primary_width:Option<f32>,back_width:f32,controller:bool)->FooterLayout{
    let badge_width=if controller{FOOTER_BADGE_H}else{48.};
    let item=|right:f32,width:f32|{
        let text_width=if width.is_finite(){width.ceil().clamp(1.,480.)+4.}else{4.};
        let badge_x=right-badge_width;
        FooterItem{left:badge_x-FOOTER_LABEL_GAP-text_width,text_width,badge_x,badge_width}
    };
    let back=item(FOOTER_RIGHT,back_width);
    let primary=primary_width.map(|w|item(back.left-FOOTER_ACTION_GAP,w));
    FooterLayout{primary,back}
}
pub fn tab_hit(x:f32,y:f32)->Option<usize>{
    if !(TAB_Y..TAB_Y+TAB_H).contains(&y){return None;}
    let t=(y-TAB_Y)/TAB_H;
    TABS.iter().position(|&(left,w)|x>=left+TAB_LEAN*(1.-t)&&x<left+w-TAB_LEAN*t)
}
pub fn row_hit(x:f32,y:f32)->Option<usize>{
    if !(ROW_X..ROW_X+ROW_W).contains(&x)||y<ROW_Y{return None;}
    let i=((y-ROW_Y)/STEP).floor() as usize;
    if i<ROWS && y<ROW_Y+i as f32*STEP+ROW_H{Some(i)}else{None}
}
pub fn position(n:usize,page:usize,row:usize)->usize{
    (page.saturating_mul(ROWS).saturating_add(row.min(ROWS-1))).min(n.saturating_sub(1))
}
pub fn split(n:usize,index:usize)->(usize,usize){
    let i=index.min(n.saturating_sub(1));(i/ROWS,i%ROWS)
}
pub fn moved(n:usize,page:usize,row:usize,step:i32)->(usize,usize){
    let i=position(n,page,row);
    let next=if step<0{i.saturating_sub(step.unsigned_abs() as usize)}else{i.saturating_add(step as usize)};
    split(n,next)
}
/// One step up or down that wraps from one end of a list to the other.
pub fn cycled(n:usize,index:usize,down:bool)->usize{
    if n==0{return 0;}
    let i=index.min(n-1);
    if down{(i+1)%n}else{(i+n-1)%n}
}
pub fn filter_step(index:usize,next:bool)->usize{(index+if next{1}else{TABS.len()-1})%TABS.len()}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn footer_stroke_is_symmetric_at_render_scales(){
        for scale in [0.3,0.5,0.6667,1.,1.3333,2.]{
            let offsets=footer_stroke_offsets(scale);
            for (x,y) in offsets{
                assert!(x!=0.||y!=0.);
                assert_eq!(x,x.round());assert_eq!(y,y.round());
                assert!(offsets.contains(&(-x,-y)));
            }
        }
        assert!(FOOTER_OPTICAL_Y.abs()+FOOTER_FONT_SIZE/2.<FOOTER_TEXT_H/2.);
    }
    #[test]fn footer_is_compact_and_hits_follow_visible_actions(){
        for controller in [true,false]{
            for (primary,back) in [(Some(40.),55.),(Some(240.),90.),(Some(480.),480.),(None,75.)]{
                let layout=footer_layout(primary,back,controller);
                let b=layout.back;
                assert_eq!(b.right(),FOOTER_RIGHT);
                assert_eq!(b.badge_x-b.left-b.text_width,FOOTER_LABEL_GAP);
                assert_eq!(layout.hit(b.badge_x+2.,FOOTER_CENTER_Y),Some(FooterAction::Back));
                assert_eq!(layout.hit(b.left+2.,FOOTER_CENTER_Y),Some(FooterAction::Back));
                assert_eq!(layout.hit(b.left+2.,970.),None);
                if let Some(p)=layout.primary{
                    assert_eq!(b.left-p.right(),FOOTER_ACTION_GAP);
                    assert!(p.left>=47.);
                    assert_eq!(p.badge_x-p.left-p.text_width,FOOTER_LABEL_GAP);
                    assert_eq!(layout.hit(p.left+2.,FOOTER_CENTER_Y),Some(FooterAction::Primary));
                    assert_eq!(layout.hit(p.badge_x+2.,FOOTER_CENTER_Y),Some(FooterAction::Primary));
                    assert_eq!(layout.hit(p.right()+FOOTER_ACTION_GAP/2.,FOOTER_CENTER_Y),None);
                }else{
                    assert_eq!(layout.hit(b.left-20.,FOOTER_CENTER_Y),None);
                }
            }
        }
    }
    #[test]fn community_navigation_and_credits(){
        assert_eq!(community_row_hit(100.,250.),Some(0));
        assert_eq!(community_row_hit(100.,335.),Some(1));
        assert_eq!(community_row_hit(100.,419.),Some(2));
        assert_eq!(community_row_hit(100.,510.),None);
        assert_eq!(community_row_hit(100.,303.),None);
        assert_eq!(community_row_hit(850.,335.),None);
        assert!(community_link_hit(1300.,380.));assert!(!community_link_hit(998.,372.));
        assert_eq!(credit_page_hit(930.,900.),Some(false));assert_eq!(credit_page_hit(1120.,900.),Some(true));
        assert_eq!(credit_names("\u{feff}# comment\n  Name A  \n\nName B\n"),vec!["Name A","Name B"]);
        assert!(credit_names("# no names").is_empty());
        assert_eq!(credit_pages(),credits().len().div_ceil(CREDIT_PAGE_SIZE).max(1));
    }
    #[test]fn platform_and_support(){
        assert!(pause_platform(2,0,false));assert!(pause_platform(3,0,false));
        assert!(!pause_platform(1,0,true));assert!(pause_platform(1,2,false));
        assert!(!pause_platform(2,1,true));
        assert_eq!(COMMUNITY_URL,"https://fluxer.gg/rHJRWvaw");
        assert_eq!(super::super::packed_rgb::qr().len(),410*410*3);
        assert_eq!(tab_hit(1190.,116.),Some(SUPPORT_TAB));
    }
    #[test]fn cursor_crosses_pages_without_losing_selection(){
        assert_eq!(moved(54,0,7,1),(1,0));assert_eq!(moved(54,1,0,-1),(0,7));
        assert_eq!(moved(54,6,5,1),(6,5));assert_eq!(moved(0,42,7,1),(0,0));
        assert_eq!(moved(54,0,0,-1),(0,0));assert_eq!(moved(54,0,2,8),(1,2));
    }
    #[test]fn lists_wrap_round(){
        assert_eq!(cycled(54,53,true),0);assert_eq!(cycled(54,0,false),53);assert_eq!(cycled(54,7,true),8);
        assert_eq!(cycled(1,0,true),0);assert_eq!(cycled(0,3,false),0);
    }
    #[test]fn settings_list_moves_only_when_it_has_to(){
        let last=settings_scroll(0,SETTINGS_ROWS-1);
        assert_eq!((settings_last(0),settings_last(last)),(6,SETTINGS_ROWS-1));
        for start in 0..=last{
            for i in 0..SETTINGS_ROWS{
                let next=settings_scroll(start,i);
                assert!((next..=settings_last(next)).contains(&i));
                if (start..=settings_last(start)).contains(&i){assert_eq!(next,start);}
            }
            for i in start..=settings_last(start){
                assert_eq!(settings_hit(start,100.,settings_y(start,i)+36.),Some(i));
            }
        }
    }
    #[test]fn hit_test_agrees_with_drawn_rows_and_tabs(){
        assert_eq!(row_hit(100.,221.),Some(0));assert_eq!(row_hit(100.,298.),Some(0));
        assert_eq!(row_hit(100.,300.),None);assert_eq!(row_hit(100.,309.),Some(1));
        assert_eq!(row_hit(900.,309.),None);assert_eq!(row_hit(100.,221.+7.*84.+20.),Some(7));
        for (i,(l,w)) in TABS.into_iter().enumerate(){assert_eq!(tab_hit(l+w/2.,116.),Some(i));}
        assert_eq!(tab_hit(TAB_NEXT_X,116.),None);for pair in TABS.windows(2){assert_eq!(pair[0].0+pair[0].1+5.,pair[1].0);}assert_eq!(filter_step(0,false),5);assert_eq!(filter_step(3,true),4);assert_eq!(filter_step(4,true),5);assert_eq!(filter_step(5,true),0);
    }
}

// Shared scroll geometry for the settings list, including section headers.
pub const SETTINGS_BOTTOM:f32=821.;
/// First visible row once `selected` is in view. The list moves only as far as it has to,
/// so a row stays under the mouse however often it is clicked.
pub fn settings_scroll(start:usize,selected:usize)->usize{
    let selected=selected.min(SETTINGS_ROWS-1);
    let mut start=start.min(selected);
    while settings_y(start,selected)+72.>SETTINGS_BOTTOM {start+=1;}
    start
}
pub fn settings_group(i:usize)->usize{if i<7{0}else if i<15{1}else{2}}
pub fn settings_y(start:usize,i:usize)->f32{221.+(i-start) as f32*76.+(settings_group(i)-settings_group(start)) as f32*54.}
/// Last row that fits below `start`.
pub fn settings_last(start:usize)->usize{
    (start..SETTINGS_ROWS).take_while(|&i|settings_y(start,i)+72.<=SETTINGS_BOTTOM).last().unwrap_or(start)
}
pub fn settings_hit(start:usize,x:f32,y:f32)->Option<usize>{
    if !(47.0..1000.0).contains(&x){return None;}
    (start..SETTINGS_ROWS).find(|&i|{let top=settings_y(start,i);top+72.<=SETTINGS_BOTTOM&&(top..top+72.).contains(&y)})
}
