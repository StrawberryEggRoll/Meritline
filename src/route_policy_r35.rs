// Only a current, recent, exclusively focused custom row can capture input.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum FocusState { Clear, Row(usize), Uncertain }
pub const FOCUS_MS:usize=1500;
pub const FOCUS_LEASE_MS:usize=60000;
pub const BURST_MS:usize=350;
pub fn fresh(now:usize,at:usize,window:usize)->bool{
    at!=0&&now>=at&&now-at<=window
}
pub fn allow(target:usize,exact_clone:bool,focus:FocusState,recent:bool,lease:bool,foreground:bool)->bool{
    exact_clone && focus==FocusState::Row(target) && recent && (lease||!foreground)
}
#[cfg(test)] mod tests{
    use super::*;
    #[test] fn only_current_custom_focus(){
        assert!(allow(5,true,FocusState::Row(5),true,true,true));
        assert!(!allow(5,true,FocusState::Clear,true,true,true));
        assert!(!allow(5,true,FocusState::Row(6),true,true,true));
        assert!(!allow(5,false,FocusState::Row(5),true,true,true));
        assert!(!allow(5,true,FocusState::Uncertain,true,true,true));
    }
    #[test] fn background_can_only_block_exact_current_selection(){
        assert!(allow(5,true,FocusState::Row(5),true,false,false));
        assert!(!allow(5,false,FocusState::Row(5),true,true,false));
        assert!(!allow(5,true,FocusState::Row(6),true,true,false));
        assert!(!allow(5,true,FocusState::Clear,true,true,false));
        assert!(!allow(5,true,FocusState::Row(5),false,true,false));
    }
    #[test] fn rejects_stale_focus(){
        assert!(!allow(5,true,FocusState::Row(5),false,true,true));
        assert!(!allow(5,true,FocusState::Row(5),true,false,true));
        assert!(fresh(110,100,FOCUS_MS));
        assert!(!fresh(60101,100,FOCUS_LEASE_MS));
        assert!(!fresh(451,100,BURST_MS));
        assert!(!fresh(99,100,FOCUS_MS));
        assert!(!fresh(1,0,FOCUS_MS));
    }
}
