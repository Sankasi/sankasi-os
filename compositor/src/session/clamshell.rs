//! BL3247: clamshell mode. With the lid closed and an external monitor connected the laptop keeps running on the external display: the internal
//! panel goes off (DPMS, in the same pass as the lid event, far inside the 220 ms base token) and the lid action (suspend, lock) is not
//! carried out. Detection is the lid state plus the connector count: at least two connected, one of them not the internal panel (ACPI lid state
//! from the libinput switch or /proc, connectors from the DRM backend). When the lid opens, or the external display goes away with the lid
//! still closed, clamshell ends: opening powers the panel back on; losing the display hands the lid event to the normal lid action (a closed
//! lid with nothing to show suspends, as it always did). Pure, so a test drives it with fixtures; `main.rs` applies the steps to the outputs.
//! Needs real hardware: the DPMS write on a real eDP panel and the backlight (the compositor writes the connector power, not the backlight).
use std::time::{Duration, Instant};

/// The panel must be off within this of the lid event (the base token); the step is returned in the same pass, so it is met by construction.
pub const INTERNAL_OFF_BUDGET: Duration = Duration::from_millis(220);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connector {
    pub name: String,
    pub connected: bool,
    pub internal: bool,
}

/// eDP, LVDS and DSI connectors are laptop panels.
pub fn is_internal_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("edp") || n.starts_with("lvds") || n.starts_with("dsi")
}

/// The connectors the compositor drives now (every active output is connected).
pub fn connectors(state: &crate::state::CompositorState) -> Vec<Connector> {
    state.outputs.iter().filter(|o| o.active).map(|o| Connector { name: o.config.name.clone(), connected: true, internal: is_internal_name(&o.config.name) }).collect()
}

/// What `main.rs` does after this pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    None,
    /// Clamshell began: switch these (internal) outputs off and skip the lid action.
    Enter { internal: Vec<String> },
    /// Clamshell ended. `lid_closed` says why: false, the lid was opened (switch the panels back on); true, the external display went away with
    /// the lid still closed (run the lid action now).
    Leave { internal: Vec<String>, lid_closed: bool },
}

#[derive(Debug, Default)]
pub struct Clamshell {
    active: bool,
    internal_off: Vec<String>,
    entered_at: Option<Instant>,
}

impl Clamshell {
    pub fn active(&self) -> bool {
        self.active
    }

    pub fn entered_at(&self) -> Option<Instant> {
        self.entered_at
    }

    /// Feed the lid and the connectors; the step to take. At least two connected connectors with one external, and the lid closed, is clamshell.
    pub fn update(&mut self, lid_closed: bool, conns: &[Connector], now: Instant) -> Step {
        let connected: Vec<&Connector> = conns.iter().filter(|c| c.connected).collect();
        let external = connected.iter().any(|c| !c.internal);
        let want = lid_closed && connected.len() >= 2 && external;
        match (self.active, want) {
            (false, true) => {
                self.active = true;
                self.entered_at = Some(now);
                self.internal_off = connected.iter().filter(|c| c.internal).map(|c| c.name.clone()).collect();
                Step::Enter { internal: self.internal_off.clone() }
            }
            (true, false) => {
                self.active = false;
                self.entered_at = None;
                Step::Leave { internal: std::mem::take(&mut self.internal_off), lid_closed }
            }
            _ => Step::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(name: &str) -> Connector {
        Connector { name: name.into(), connected: true, internal: is_internal_name(name) }
    }

    #[test]
    fn panel_names_are_recognised() {
        for n in ["eDP-1", "LVDS-1", "DSI-1", "edp-2"] {
            assert!(is_internal_name(n), "{n}");
        }
        for n in ["HDMI-A-1", "DP-2", "VGA-1", "HEADLESS-1"] {
            assert!(!is_internal_name(n), "{n}");
        }
    }

    #[test]
    fn closing_the_lid_with_an_external_display_enters_clamshell_and_switches_the_panel_off() {
        let mut cl = Clamshell::default();
        let t = Instant::now();
        let both = [c("eDP-1"), c("HDMI-A-1")];
        assert_eq!(cl.update(false, &both, t), Step::None, "lid open: nothing");
        let step = cl.update(true, &both, t);
        assert_eq!(step, Step::Enter { internal: vec!["eDP-1".into()] });
        assert!(cl.active());
        assert_eq!(cl.update(true, &both, t), Step::None, "once");
    }

    #[test]
    fn a_lid_closed_with_only_the_panel_is_not_clamshell() {
        let mut cl = Clamshell::default();
        let t = Instant::now();
        assert_eq!(cl.update(true, &[c("eDP-1")], t), Step::None, "one connector: the normal lid action");
        // two connectors but both panels (a dual-screen laptop): no external display to carry on with
        assert_eq!(cl.update(true, &[c("eDP-1"), c("eDP-2")], t), Step::None);
        assert!(!cl.active());
    }

    #[test]
    fn opening_the_lid_ends_it_and_the_panel_comes_back() {
        let mut cl = Clamshell::default();
        let t = Instant::now();
        let both = [c("eDP-1"), c("HDMI-A-1")];
        cl.update(true, &both, t);
        assert_eq!(cl.update(false, &both, t), Step::Leave { internal: vec!["eDP-1".into()], lid_closed: false });
        assert!(!cl.active());
    }

    #[test]
    fn unplugging_the_display_with_the_lid_closed_hands_back_to_the_lid_action() {
        let mut cl = Clamshell::default();
        let t = Instant::now();
        cl.update(true, &[c("eDP-1"), c("DP-1")], t);
        let step = cl.update(true, &[c("eDP-1")], t);
        assert_eq!(step, Step::Leave { internal: vec!["eDP-1".into()], lid_closed: true });
    }

    #[test]
    fn plugging_the_display_in_after_the_lid_closed_also_enters_it() {
        let mut cl = Clamshell::default();
        let t = Instant::now();
        assert_eq!(cl.update(true, &[c("eDP-1")], t), Step::None);
        assert!(matches!(cl.update(true, &[c("eDP-1"), c("HDMI-A-1")], t), Step::Enter { .. }));
    }

    #[test]
    fn an_external_that_is_not_connected_does_not_count() {
        let mut cl = Clamshell::default();
        let t = Instant::now();
        let mut hdmi = c("HDMI-A-1");
        hdmi.connected = false;
        assert_eq!(cl.update(true, &[c("eDP-1"), hdmi], t), Step::None);
    }

    /// The outputs of a headless state: the step switches exactly the panel off through the same writer the DRM path uses, in one call.
    #[test]
    fn the_step_applied_to_a_state_switches_only_the_panel_off_at_once() {
        use crate::state::{CompositorState, OutputConfig};
        let mut state = CompositorState::new(OutputConfig { name: "eDP-1".into(), physical_size: (1920, 1080), ..Default::default() });
        state.register_secondary_output(OutputConfig { name: "HDMI-A-1".into(), physical_size: (3840, 2160), ..Default::default() }, (1920, 0));
        let mut cl = Clamshell::default();
        let t = Instant::now();
        let step = cl.update(true, &connectors(&state), t);
        let Step::Enter { internal } = step else { panic!("clamshell expected") };
        let mut writes: Vec<(String, bool)> = vec![];
        for n in &internal {
            super::super::power_mgr::set_output_power(&mut state, Some(n), false, |name, on| {
                writes.push((name.to_string(), on));
                true
            });
        }
        assert_eq!(writes, vec![("eDP-1".to_string(), false)]);
        assert!(!super::super::power_mgr::output_powered(&state, "eDP-1"));
        assert!(super::super::power_mgr::output_powered(&state, "HDMI-A-1"), "the external stays active");
        assert!(t.elapsed() < INTERNAL_OFF_BUDGET, "inside the 220 ms budget");
        // lid opens: the panel is switched back on
        let Step::Leave { internal, lid_closed: false } = cl.update(false, &connectors(&state), t) else { panic!("leave expected") };
        for n in &internal {
            super::super::power_mgr::set_output_power(&mut state, Some(n), true, |_, _| true);
        }
        assert!(super::super::power_mgr::output_powered(&state, "eDP-1"));
    }
}
