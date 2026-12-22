//! Left-stick navigation: one step when the stick is pushed, then repeats while it is held
//! up or down. Left and right do not repeat, as they change tabs, pages and settings.
use std::time::{Duration,Instant};
pub const UP:u16=1;
pub const DOWN:u16=2;
pub const LEFT:u16=4;
pub const RIGHT:u16=8;
const PRESS:f32=0.55;
const RELEASE:f32=0.35;
const FIRST_REPEAT:Duration=Duration::from_millis(400);
const NEXT_REPEAT:Duration=Duration::from_millis(110);

pub struct StickNav{held:u16,next:Option<Instant>,blocked:bool}
impl StickNav{
    pub fn new()->Self{Self{held:0,next:None,blocked:true}}
    /// Ignores the stick until it is back at rest, for one that is already pushed when the menu opens.
    pub fn block(&mut self){*self=Self::new();}
    /// `x` and `y` are in -1..1, up and right positive. Returns the D-pad bit to act on now, or 0.
    pub fn sample(&mut self,x:f32,y:f32,now:Instant)->u16{
        if self.blocked{
            if x.abs().max(y.abs())>=RELEASE{return 0;}
            self.blocked=false;
        }
        let along=match self.held{UP=>y,DOWN=>-y,LEFT=>-x,RIGHT=>x,_=>0.};
        if along>=RELEASE{
            if self.next.is_some_and(|at|now>=at){self.next=Some(now+NEXT_REPEAT);return self.held;}
            return 0;
        }
        self.held=if x.abs().max(y.abs())<PRESS{0}else if y.abs()>=x.abs(){if y>0.{UP}else{DOWN}}else if x>0.{RIGHT}else{LEFT};
        self.next=matches!(self.held,UP|DOWN).then(||now+FIRST_REPEAT);
        self.held
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn one_step_then_repeats(){
        let t=Instant::now();let ms=Duration::from_millis;let mut s=StickNav::new();
        assert_eq!(s.sample(0.,0.,t),0);assert_eq!(s.sample(0.1,-0.9,t),DOWN);
        assert_eq!(s.sample(0.1,-0.9,t+ms(390)),0);assert_eq!(s.sample(0.1,-0.9,t+ms(400)),DOWN);
        assert_eq!(s.sample(0.1,-0.4,t+ms(450)),0);assert_eq!(s.sample(0.1,-0.9,t+ms(510)),DOWN);
        assert_eq!(s.sample(0.,0.,t+ms(520)),0);assert_eq!(s.sample(0.,0.9,t+ms(530)),UP);
    }
    #[test]fn sideways_does_not_repeat(){
        let t=Instant::now();let mut s=StickNav::new();s.sample(0.,0.,t);
        assert_eq!(s.sample(-1.,0.2,t),LEFT);assert_eq!(s.sample(-1.,0.2,t+Duration::from_secs(5)),0);
        assert_eq!(s.sample(1.,0.2,t+Duration::from_secs(6)),RIGHT);
    }
    #[test]fn held_at_open_is_ignored_until_released(){
        let t=Instant::now();let mut s=StickNav::new();
        assert_eq!(s.sample(0.,1.,t),0);assert_eq!(s.sample(0.,0.5,t),0);assert_eq!(s.sample(0.,0.1,t),0);
        assert_eq!(s.sample(0.,1.,t),UP);s.block();assert_eq!(s.sample(0.,1.,t),0);
    }
}
