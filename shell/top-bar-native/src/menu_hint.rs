//! BL9915: the brief first-use app-menu teaching animation.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase { Idle, Expand, Hold, Collapse, Glow }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hint { pub phase: Phase, pub elapsed_ms: u32 }

impl Hint {
    pub const EXPAND_MS: u32 = 250;
    pub const HOLD_MS: u32 = 1200;
    pub const COLLAPSE_MS: u32 = 250;
    pub fn start(reduce_motion: bool) -> Self { Self { phase: if reduce_motion { Phase::Glow } else { Phase::Expand }, elapsed_ms: 0 } }
    pub fn tick(&mut self, delta_ms: u32) -> bool {
        self.elapsed_ms = self.elapsed_ms.saturating_add(delta_ms);
        let (limit, next) = match self.phase { Phase::Expand => (Self::EXPAND_MS, Phase::Hold), Phase::Hold => (Self::HOLD_MS, Phase::Collapse), Phase::Collapse => (Self::COLLAPSE_MS, Phase::Idle), Phase::Glow => (600, Phase::Idle), Phase::Idle => return false };
        if self.elapsed_ms >= limit { self.elapsed_ms -= limit; self.phase = next; }
        self.phase != Phase::Idle
    }
    pub fn cancel(&mut self) { self.phase = Phase::Idle; self.elapsed_ms = 0; }
    pub fn progress(&self) -> f32 { match self.phase { Phase::Expand => self.elapsed_ms as f32 / Self::EXPAND_MS as f32, Phase::Hold => 1.0, Phase::Collapse => 1.0 - self.elapsed_ms as f32 / Self::COLLAPSE_MS as f32, Phase::Glow => 0.0, Phase::Idle => 0.0 } }
}

/// Return whether this app may receive another hint (the first three launches).
pub fn should_show(open_count: u8, enabled: bool, menu_open: bool, typing: bool) -> bool { enabled && !menu_open && !typing && open_count < 3 }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn bl9915_three_opens_then_suppresses() { assert!(should_show(0,true,false,false)); assert!(should_show(2,true,false,false)); assert!(!should_show(3,true,false,false)); }
    #[test] fn bl9915_animation_expands_holds_collapses() { let mut h=Hint::start(false); assert_eq!(h.phase,Phase::Expand); h.tick(250); assert_eq!(h.phase,Phase::Hold); h.tick(1200); assert_eq!(h.phase,Phase::Collapse); h.tick(250); assert_eq!(h.phase,Phase::Idle); }
    #[test] fn bl9915_reduce_motion_is_glow_and_cancel_works() { let mut h=Hint::start(true); assert_eq!(h.phase,Phase::Glow); h.cancel(); assert_eq!(h.phase,Phase::Idle); }
}
