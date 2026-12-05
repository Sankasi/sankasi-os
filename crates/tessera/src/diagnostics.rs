//! TS29: Diagnostics endpoint for the tessera process.
//!
//! Every field is answerable without a debugger or log scraping. The
//! struct is serialisable so the parent compositor, a CLI tool or a
//! test harness can read it over the tessera socket.

use crate::Mode;
use serde::{Deserialize, Serialize};

/// A snapshot of the tessera process's observable state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostics {
    /// Current shell mode.
    pub mode: Mode,
    /// The workspace currently visible on the primary output, if any.
    pub visible_workspace: Option<String>,
    /// Logical pixels available for window placement (width, height).
    pub available_area: (u32, u32),
    /// Monotonic generation counter; advances on every workspace or mode change.
    pub generation: u64,
    /// Which input source currently owns gesture interpretation.
    pub gesture_owner: GestureOwner,
    /// Active holds that block mode transitions (e.g. drag in progress).
    pub holds: Vec<String>,
    /// Recent refusals with their reason, newest first.
    pub refusals: Vec<DiagnosticRefusal>,
}

/// Who currently owns gesture interpretation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GestureOwner {
    None,
    Compositor,
    Client,
    SessionGate,
}

impl std::fmt::Display for GestureOwner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GestureOwner::None => write!(f, "none"),
            GestureOwner::Compositor => write!(f, "compositor"),
            GestureOwner::Client => write!(f, "client"),
            GestureOwner::SessionGate => write!(f, "session-gate"),
        }
    }
}

/// A recorded refusal in the diagnostics snapshot (distinct from the
/// TS10/TS11 `Refusal` which uses `&'static str` names).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticRefusal {
    pub what: String,
    pub reason: String,
    pub generation: u64,
}

impl Diagnostics {
    /// Create a diagnostics snapshot from the current tessera state.
    pub fn snapshot(
        mode: Mode,
        visible_workspace: Option<&str>,
        available_area: (u32, u32),
        generation: u64,
        gesture_owner: GestureOwner,
        holds: &[String],
        refusals: &[DiagnosticRefusal],
    ) -> Self {
        Self {
            mode,
            visible_workspace: visible_workspace.map(String::from),
            available_area,
            generation,
            gesture_owner,
            holds: holds.to_vec(),
            refusals: refusals.to_vec(),
        }
    }

    /// Serialise to JSON for transmission over the tessera socket.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }

    /// Deserialise from JSON received over the tessera socket.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ts29_diagnostics_snapshot_captures_all_fields() {
        let d = Diagnostics::snapshot(
            Mode::Overview,
            Some("ws-3"),
            (1920, 1080),
            42,
            GestureOwner::Compositor,
            &["drag-overview".into()],
            &[DiagnosticRefusal {
                what: "preview-capability".into(),
                reason: "stale generation".into(),
                generation: 41,
            }],
        );
        assert_eq!(d.mode, Mode::Overview);
        assert_eq!(d.visible_workspace.as_deref(), Some("ws-3"));
        assert_eq!(d.available_area, (1920, 1080));
        assert_eq!(d.generation, 42);
        assert_eq!(d.gesture_owner, GestureOwner::Compositor);
        assert_eq!(d.holds, vec!["drag-overview"]);
        assert_eq!(d.refusals.len(), 1);
        assert_eq!(d.refusals[0].what, "preview-capability");
    }

    #[test]
    fn ts29_diagnostics_round_trips_through_json() {
        let d = Diagnostics::snapshot(
            Mode::Stage,
            None,
            (2560, 1440),
            99,
            GestureOwner::None,
            &[],
            &[],
        );
        let json = d.to_json();
        let d2 = Diagnostics::from_json(&json).expect("valid JSON");
        assert_eq!(d, d2);
    }

    #[test]
    fn ts29_gesture_owner_displays_human_readable_name() {
        assert_eq!(GestureOwner::None.to_string(), "none");
        assert_eq!(GestureOwner::Compositor.to_string(), "compositor");
        assert_eq!(GestureOwner::Client.to_string(), "client");
        assert_eq!(GestureOwner::SessionGate.to_string(), "session-gate");
    }

    #[test]
    fn ts29_refusal_records_what_reason_and_generation() {
        let r = DiagnosticRefusal {
            what: "mode-transition".into(),
            reason: "hold active: drag-overview".into(),
            generation: 10,
        };
        assert_eq!(r.what, "mode-transition");
        assert!(r.reason.contains("drag-overview"));
        assert_eq!(r.generation, 10);
    }
}
