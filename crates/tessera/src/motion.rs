//! TS22: window-arrangement motion specs from platform tokens.
//!
//! Every arrangement transition reads its duration, curve and reduced-motion fallback from the
//! `sankasi-motion` registry (`design/motion.src.json`). This module is pure: it resolves a named
//! arrangement action into a [`MotionSpec`] that the compositor's animator consumes. The spec
//! carries the event name (for the registry lookup), the allowed duration range, whether the
//! transition is interruptible (always true for arrangement — MO5), and the reduced-motion mode.

use sankasi_motion::{self, Plan, Settings};
use serde::{Deserialize, Serialize};

/// A named window-arrangement action whose motion comes from the platform registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArrangementMotion {
    /// Maximize / restore in the current workspace (TS22: 180–220 ms).
    Maximize,
    /// Restore from maximized to prior geometry (TS22: 180–220 ms).
    Restore,
    /// Enter Focus Space: create workspace, move window, record origin (TS22: 240–300 ms).
    FocusSpace,
    /// Split: tile left or right half (TS22: 220–280 ms).
    Split,
    /// Workspace switch (TS22: 200–260 ms).
    WorkspaceSwitch,
    /// Overview enter (TS22: 220–280 ms).
    OverviewEnter,
    /// Overview exit (TS22: 220–280 ms).
    OverviewExit,
}

impl ArrangementMotion {
    /// The registry event name this action maps to.
    pub fn event_name(self) -> &'static str {
        match self {
            Self::Maximize => "window.maximize",
            Self::Restore => "window.restore",
            Self::FocusSpace => "window.focus_space",
            Self::Split => "window.split",
            Self::WorkspaceSwitch => "workspace.switch",
            Self::OverviewEnter => "overview.enter",
            Self::OverviewExit => "overview.exit",
        }
    }

    /// The TS22-specified duration range in milliseconds (min, max).
    pub fn duration_range_ms(self) -> (f64, f64) {
        match self {
            Self::Maximize | Self::Restore => (180.0, 220.0),
            Self::FocusSpace => (240.0, 300.0),
            Self::Split => (220.0, 280.0),
            Self::WorkspaceSwitch => (200.0, 260.0),
            Self::OverviewEnter | Self::OverviewExit => (220.0, 280.0),
        }
    }
}

/// A resolved motion specification for one arrangement action.
#[derive(Debug, Clone, PartialEq)]
pub struct MotionSpec {
    /// The arrangement action this spec describes.
    pub action: ArrangementMotion,
    /// The resolved plan from the motion registry (duration, curve, mode).
    pub plan: Plan,
    /// Whether this transition is interruptible (TS22: always true — MO5 retarget/reverse).
    pub interruptible: bool,
    /// The TS22-specified duration range; the resolved duration must fall within after speed scaling.
    pub range_ms: (f64, f64),
}

impl MotionSpec {
    /// Resolve an arrangement action against the current motion settings.
    ///
    /// The returned spec's `plan.duration_ms` is clamped to the TS22 range (after speed scaling)
    /// only when the registry produced a full-motion plan. When the settings produce an instant,
    /// fade or static plan (Off, Minimal, reduced motion), that plan is kept as-is so the
    /// compositor respects the user's accessibility preference. `interruptible` is always `true`
    /// (every arrangement transition supports MO5 retarget).
    pub fn resolve(action: ArrangementMotion, settings: &Settings) -> Self {
        let plan = sankasi_motion::plan(action.event_name(), settings);
        let range = action.duration_range_ms();
        // Only clamp when the registry produced a spatial/full plan; instant/fade/static plans
        // from Off, Minimal or reduced-motion must not be inflated back to the TS22 range.
        let plan = if plan.mode == sankasi_motion::Mode::Full && plan.duration_ms > 0.0 {
            let speed = settings.speed_clamped();
            let clamped_ms = plan.duration_ms.clamp(range.0 / speed, range.1 / speed);
            Plan {
                duration_ms: clamped_ms,
                ..plan
            }
        } else {
            plan
        };
        MotionSpec {
            action,
            plan,
            interruptible: true,
            range_ms: range,
        }
    }

    /// Whether the resolved duration falls within the TS22 range (accounting for speed).
    pub fn in_range(&self, settings: &Settings) -> bool {
        let speed = settings.speed_clamped();
        let lo = self.range_ms.0 / speed;
        let hi = self.range_ms.1 / speed;
        self.plan.duration_ms >= lo && self.plan.duration_ms <= hi
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_motion::{Preset, Settings};

    fn balanced() -> Settings {
        Settings::default()
    }

    fn minimal() -> Settings {
        Settings {
            preset: Preset::Minimal,
            ..Settings::default()
        }
    }

    fn off() -> Settings {
        Settings {
            preset: Preset::Off,
            ..Settings::default()
        }
    }

    #[test]
    fn ts22_maximize_duration_in_range() {
        let spec = MotionSpec::resolve(ArrangementMotion::Maximize, &balanced());
        assert!(spec.in_range(&balanced()));
        assert!(spec.plan.duration_ms >= 180.0 && spec.plan.duration_ms <= 220.0);
    }

    #[test]
    fn ts22_restore_duration_in_range() {
        let spec = MotionSpec::resolve(ArrangementMotion::Restore, &balanced());
        assert!(spec.in_range(&balanced()));
        assert!(spec.plan.duration_ms >= 180.0 && spec.plan.duration_ms <= 220.0);
    }

    #[test]
    fn ts22_focus_space_duration_in_range() {
        let spec = MotionSpec::resolve(ArrangementMotion::FocusSpace, &balanced());
        assert!(spec.in_range(&balanced()));
        assert!(spec.plan.duration_ms >= 240.0 && spec.plan.duration_ms <= 300.0);
    }

    #[test]
    fn ts22_split_duration_in_range() {
        let spec = MotionSpec::resolve(ArrangementMotion::Split, &balanced());
        assert!(spec.in_range(&balanced()));
        assert!(spec.plan.duration_ms >= 220.0 && spec.plan.duration_ms <= 280.0);
    }

    #[test]
    fn ts22_workspace_switch_duration_in_range() {
        let spec = MotionSpec::resolve(ArrangementMotion::WorkspaceSwitch, &balanced());
        assert!(spec.in_range(&balanced()));
        assert!(spec.plan.duration_ms >= 200.0 && spec.plan.duration_ms <= 260.0);
    }

    #[test]
    fn ts22_overview_enter_duration_in_range() {
        let spec = MotionSpec::resolve(ArrangementMotion::OverviewEnter, &balanced());
        assert!(spec.in_range(&balanced()));
        assert!(spec.plan.duration_ms >= 220.0 && spec.plan.duration_ms <= 280.0);
    }

    #[test]
    fn ts22_overview_exit_duration_in_range() {
        let spec = MotionSpec::resolve(ArrangementMotion::OverviewExit, &balanced());
        assert!(spec.in_range(&balanced()));
        assert!(spec.plan.duration_ms >= 220.0 && spec.plan.duration_ms <= 280.0);
    }

    #[test]
    fn ts22_all_arrangement_transitions_are_interruptible() {
        let actions = [
            ArrangementMotion::Maximize,
            ArrangementMotion::Restore,
            ArrangementMotion::FocusSpace,
            ArrangementMotion::Split,
            ArrangementMotion::WorkspaceSwitch,
            ArrangementMotion::OverviewEnter,
            ArrangementMotion::OverviewExit,
        ];
        for action in &actions {
            let spec = MotionSpec::resolve(*action, &balanced());
            assert!(
                spec.interruptible,
                "{:?} must be interruptible (MO5)",
                action
            );
        }
    }

    #[test]
    fn ts22_reduced_motion_produces_fade_or_instant() {
        let s = minimal();
        let spec = MotionSpec::resolve(ArrangementMotion::Maximize, &s);
        // Under Minimal, spatial events become fades or instant; duration should be short.
        assert!(
            spec.plan.duration_ms <= 120.0,
            "reduced maximize should be ≤120 ms, got {}",
            spec.plan.duration_ms
        );
    }

    #[test]
    fn ts22_off_preset_produces_instant() {
        let s = off();
        let spec = MotionSpec::resolve(ArrangementMotion::Maximize, &s);
        assert_eq!(spec.plan.duration_ms, 0.0);
    }

    #[test]
    fn ts22_speed_scaling_stays_in_range() {
        let mut s = balanced();
        s.speed = 2.0; // twice as fast
        let spec = MotionSpec::resolve(ArrangementMotion::Maximize, &s);
        assert!(spec.in_range(&s));
        // At 2× speed, 200 ms base → 100 ms, clamped to 180/2=90 .. 220/2=110
        assert!(spec.plan.duration_ms >= 90.0 && spec.plan.duration_ms <= 110.0);
    }

    #[test]
    fn ts22_event_names_match_registry() {
        let reg = sankasi_motion::registry();
        let actions = [
            ArrangementMotion::Maximize,
            ArrangementMotion::Restore,
            ArrangementMotion::FocusSpace,
            ArrangementMotion::Split,
            ArrangementMotion::WorkspaceSwitch,
            ArrangementMotion::OverviewEnter,
            ArrangementMotion::OverviewExit,
        ];
        for action in &actions {
            assert!(
                reg.event(action.event_name()).is_some(),
                "{:?} event '{}' not in registry",
                action,
                action.event_name()
            );
        }
    }
}
