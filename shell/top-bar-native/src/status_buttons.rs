//! Right-cluster status buttons (docs/design/look-and-feel.md section 1.3): the volume wheel (BL1775), the network
//! connect spinner (BL1776) and the bell's unread badge (BL1777). Models only; the bar's draw functions paint them.

use crate::bar::Element;

/// BL1775: a wheel event at (x, y) over the bar. Over the volume button it steps the volume by 5 points through `set`
/// (the real wpctl write, or a fake in tests) and returns the new (level, muted); anywhere else it returns None.
/// It never opens the popover: the wheel only adjusts.
pub fn bar_wheel(
    elements: &[(Element, f32, f32, f32)],
    x: f32,
    y: f32,
    value: f64,
    level: u8,
    muted: bool,
    set: &mut dyn FnMut(u8) -> Result<(), String>,
) -> Option<Result<(u8, bool), String>> {
    if !value.is_finite() || value == 0.0 {
        return None;
    }
    match crate::output::element_at(elements, x, y) {
        Some(Element::Volume { .. }) => Some(crate::volume_slider::apply_wheel(level, muted, value, set)),
        _ => None,
    }
}

/// The glyph names the volume button draws: the bar's vector icon and the theme icon. A level of 0 is drawn as muted.
pub fn volume_glyphs(level: u8, muted: bool) -> (&'static str, &'static str) {
    let silent = muted || level == 0;
    (if silent { "volume-x" } else { "volume-2" }, crate::glyphs::volume_icon(level, muted))
}

/// BL1776: what NetworkManager is doing about a connection attempt.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum NetPhase {
    #[default]
    Idle,
    Connecting,
    /// The attempt ended without a connection; the popover shows the status.
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetAttempt {
    pub phase: NetPhase,
}

impl NetAttempt {
    /// Take one NetworkManager `nmcli -t -f STATE general` reading in. connecting -> Connecting; connected* -> Idle;
    /// disconnected after connecting -> Failed. Other readings leave the phase as it was.
    pub fn observe(&mut self, nm_state: &str) {
        let s = nm_state.trim().to_lowercase();
        if s == "connecting" {
            self.phase = NetPhase::Connecting;
        } else if s.starts_with("connected") {
            self.phase = NetPhase::Idle;
        } else if matches!(s.as_str(), "disconnected" | "disconnecting" | "asleep") && self.phase == NetPhase::Connecting {
            self.phase = NetPhase::Failed("Connection failed".into());
        }
    }

    pub fn is_connecting(&self) -> bool {
        self.phase == NetPhase::Connecting
    }

    /// The status line the popover raises after a failure.
    pub fn failure(&self) -> Option<&str> {
        match &self.phase {
            NetPhase::Failed(why) => Some(why),
            _ => None,
        }
    }
}

/// BL1756: the text label of the connect spinner (the network tooltip and the accessible name): it is what remains of the
/// indicator when Reduce motion pauses the spinner.
pub fn connecting_label(attempt: &NetAttempt) -> Option<&'static str> {
    attempt.is_connecting().then_some("Connecting\u{2026}")
}

/// Spinner rotation, degrees, `elapsed_ms` into the attempt. Reduced motion holds still at 0: a static indicator.
pub fn spinner_angle(elapsed_ms: u64, reduce_motion: bool) -> f32 {
    if reduce_motion {
        0.0
    } else {
        (elapsed_ms % 900) as f32 / 900.0 * 360.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn net_attempt_follows_connecting_connected_and_failed() {
        let mut a = NetAttempt::default();
        a.observe("disconnected");
        assert_eq!(a.phase, NetPhase::Idle, "a disconnected machine that never tried has not failed");
        a.observe("connecting");
        assert!(a.is_connecting());
        a.observe("connected");
        assert_eq!(a.phase, NetPhase::Idle);
        a.observe("connecting");
        a.observe("disconnected");
        assert_eq!(a.failure(), Some("Connection failed"));
        assert!(!a.is_connecting());
        a.observe("connecting");
        assert!(a.failure().is_none());
        a.observe("connected (site only)");
        assert_eq!(a.phase, NetPhase::Idle);
    }

    #[test]
    fn spinner_turns_and_reduced_motion_holds_still() {
        assert_ne!(spinner_angle(0, false), spinner_angle(150, false));
        assert_eq!(spinner_angle(0, false), spinner_angle(900, false));
        assert_eq!(spinner_angle(0, true), spinner_angle(450, true));
    }

    #[test]
    fn level_zero_is_the_muted_glyph() {
        assert_eq!(volume_glyphs(0, false), volume_glyphs(50, true));
        assert_ne!(volume_glyphs(5, false), volume_glyphs(0, false));
    }
}
