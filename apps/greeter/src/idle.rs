//! BL1975: idle blanking. After five minutes without input the greeter switches the outputs off (DPMS); the next key or pointer
//! motion switches them on again, puts the focus back on the password field and is itself swallowed, so nothing is typed or
//! changed by the press that woke the screen. The clock is passed in, so a test moves time without waiting.
use std::time::{Duration, Instant};

pub const BLANK_AFTER: Duration = Duration::from_secs(5 * 60);

/// Switches the outputs. The window does it through wlr-output-power-management; a test records the calls.
pub trait Power {
    /// True when the compositor took the request.
    fn set_on(&mut self, on: bool) -> bool;
}

impl Power for sankasi_toolkit::window::Window {
    fn set_on(&mut self, on: bool) -> bool {
        self.set_outputs_power(on)
    }
}

pub struct IdleBlank {
    last_input: Instant,
    blanked: bool,
}

impl IdleBlank {
    pub fn new(now: Instant) -> Self {
        Self { last_input: now, blanked: false }
    }

    #[cfg(test)]
    pub fn is_blanked(&self) -> bool {
        self.blanked
    }

    /// How long until the screen blanks (None once it has, or when asleep already).
    pub fn until_blank(&self, now: Instant) -> Option<Duration> {
        (!self.blanked).then(|| BLANK_AFTER.saturating_sub(now.saturating_duration_since(self.last_input)))
    }

    /// Call on a clock tick. True when this call blanked the outputs.
    pub fn tick(&mut self, now: Instant, power: &mut dyn Power) -> bool {
        if self.blanked || now.saturating_duration_since(self.last_input) < BLANK_AFTER {
            return false;
        }
        if power.set_on(false) {
            self.blanked = true;
            return true;
        }
        // the compositor cannot blank: look again after another interval rather than every tick
        self.last_input = now;
        false
    }

    /// Call for every key or pointer event. True when it woke the outputs: the caller must then not act on the event itself
    /// and must put the focus on the password field.
    pub fn input(&mut self, now: Instant, power: &mut dyn Power) -> bool {
        self.last_input = now;
        if !self.blanked {
            return false;
        }
        self.blanked = false;
        power.set_on(true);
        true
    }
}

/// Keys, typed text and pointer movement or buttons count as activity.
pub fn is_input(ev: &sankasi_toolkit::window::WindowEvent) -> bool {
    use sankasi_toolkit::window::WindowEvent as E;
    matches!(ev, E::Key { .. } | E::TextInput { .. } | E::PointerMotion { .. } | E::PointerButton { .. })
}
