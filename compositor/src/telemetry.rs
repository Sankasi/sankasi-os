//! BL1635 / BL1636: the telemetry ring of docs/design/fluid.md Appendix D that the frame inspector and the motion recorder read.
//! `FramePresented` and `FrameMissed` come from the frame loop (a miss is attributed to the client whose commit was late, or
//! to the server's composition or the presentation), `MotionRetargeted` and `MotionSample` from the motion registry. The ring
//! is bounded; the inspect socket report carries it as `"telemetry"`, and `tools/sk-frame-inspect` and
//! `tools/sk-motion-record` print it.

use serde_json::{json, Value};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How many events the ring keeps.
pub const RING_EVENTS: usize = 4096;

/// The stage of a frame a miss belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    ClientWork,
    ServerComposition,
    Presentation,
}

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Stage::ClientWork => "client_work",
            Stage::ServerComposition => "server_composition",
            Stage::Presentation => "presentation",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    FramePresented {
        seq: u64,
        display: String,
        start_ms: f64,
        target_ms: f64,
        actual_ms: f64,
        client_ms: f64,
        server_ms: f64,
        present_ms: f64,
    },
    FrameMissed {
        seq: u64,
        display: String,
        client: Option<String>,
        deadline_ms: f64,
        actual_ms: f64,
        stage: Stage,
        cause: String,
    },
    MotionRetargeted {
        property: String,
        old_velocity: f64,
        new_velocity: f64,
        t_ms: f64,
    },
    MotionSample {
        property: String,
        t_ms: f64,
        value: f64,
        velocity: f64,
    },
    /// BL1634 (Appendix D): a surface's material was degraded (`surface` is a surface id or `"*"` for every surface).
    MaterialDegraded {
        surface: String,
        from_class: String,
        to_class: String,
        reason: String,
    },
    /// BL1634: Reduce motion (or another setting) substituted a motion token.
    AccessibilitySubstituted {
        token: String,
        setting: String,
        substitute: String,
    },
    /// BL1634: the compositor (re)started and restored `restored_surfaces`.
    CompositorRestarted {
        reason: String,
        restored_surfaces: u32,
    },
    /// BL1634: a capture of `surface` by `requester` was refused.
    CaptureBlocked {
        surface: String,
        requester: String,
        reason: String,
    },
    /// BL3175: first meaningful paint — the first frame where app chrome is fully
    /// composited and the content area is non-blank. Measured from process exec
    /// via presentation-feedback protocol timestamp.
    FirstMeaningfulPaint {
        app_id: String,
        fmp_ms: f64,
    },
    /// BL1633 (Appendix D): a surface was created (handle id, generation, size).
    SurfaceCreated {
        handle: u64,
        generation: u64,
        width: u32,
        height: u32,
    },
    /// BL2201: a spoken announcement for screen readers (the switcher's selected window: its title and place in the list).
    Announcement {
        text: String,
    },
    /// BL1633 (Appendix D): a surface was lost (handle id, the generation that was lost, size).
    SurfaceLost {
        handle: u64,
        generation: u64,
        width: u32,
        height: u32,
    },
}

impl Event {
    pub fn to_json(&self) -> Value {
        match self {
            Event::FramePresented { seq, display, start_ms, target_ms, actual_ms, client_ms, server_ms, present_ms } => json!({
                "type": "FramePresented", "seq": seq, "display": display, "start_ms": start_ms, "target_ms": target_ms,
                "actual_ms": actual_ms, "latency_ms": actual_ms - start_ms,
                "client_ms": client_ms, "server_ms": server_ms, "present_ms": present_ms,
            }),
            Event::FrameMissed { seq, display, client, deadline_ms, actual_ms, stage, cause } => json!({
                "type": "FrameMissed", "seq": seq, "display": display, "client": client, "deadline_ms": deadline_ms,
                "actual_ms": actual_ms, "stage": stage.as_str(), "cause": cause,
            }),
            Event::MotionRetargeted { property, old_velocity, new_velocity, t_ms } => json!({
                "type": "MotionRetargeted", "property": property, "old_velocity": old_velocity,
                "new_velocity": new_velocity, "t_ms": t_ms,
            }),
            Event::MotionSample { property, t_ms, value, velocity } => json!({
                "type": "MotionSample", "property": property, "t_ms": t_ms, "value": value, "velocity": velocity,
            }),
            Event::Announcement { text } => json!({ "type": "Announcement", "text": text }),
            Event::MaterialDegraded { surface, from_class, to_class, reason } => json!({
                "type": "MaterialDegraded", "surface": surface, "from_class": from_class, "to_class": to_class, "reason": reason,
            }),
            Event::AccessibilitySubstituted { token, setting, substitute } => json!({
                "type": "AccessibilitySubstituted", "token": token, "setting": setting, "substitute": substitute,
            }),
            Event::CompositorRestarted { reason, restored_surfaces } => json!({
                "type": "CompositorRestarted", "reason": reason, "restored_surfaces": restored_surfaces,
            }),
            Event::CaptureBlocked { surface, requester, reason } => json!({
                "type": "CaptureBlocked", "surface": surface, "requester": requester, "reason": reason,
            }),
            Event::FirstMeaningfulPaint { app_id, fmp_ms } => json!({
                "type": "FirstMeaningfulPaint", "app_id": app_id, "fmp_ms": fmp_ms,
            }),
            Event::SurfaceCreated { handle, generation, width, height } => json!({
                "type": "SurfaceCreated", "handle": handle, "generation": generation, "width": width, "height": height,
            }),
            Event::SurfaceLost { handle, generation, width, height } => json!({
                "type": "SurfaceLost", "handle": handle, "generation": generation, "width": width, "height": height,
            }),
        }
    }
}

/// BL1634: move the capture guard's recorded refusals onto the telemetry ring; returns how many.
pub fn drain_capture_blocked(state: &mut crate::state::CompositorState) -> usize {
    let events = state.capture_guard.take_events();
    for e in &events {
        state.telemetry.capture_blocked(e);
    }
    events.len()
}

/// BL1633: move the surface pool's create and loss records onto the telemetry ring; returns how many.
pub fn drain_surface_events(state: &mut crate::state::CompositorState) -> usize {
    let events = state.surface_handles.take_telemetry();
    for e in &events {
        state.telemetry.surface_event(e);
    }
    events.len()
}

/// The bounded ring plus the per-frame inputs gathered between frames.
#[derive(Debug)]
pub struct Telemetry {
    epoch: Instant,
    ring: VecDeque<Event>,
    seq: u64,
    /// when the last frame callbacks went out: the clients' clock for their next commit
    callback_ms: Option<f64>,
    /// (client app id, commit time) since the last frame
    commits: Vec<(String, f64)>,
    /// BL1633: events ever recorded; a stream subscriber's cursor counts in these.
    total: u64,
    /// BL1633: when set, nothing is recorded (or even built) unless someone is listening
    gated: bool,
    /// BL1633: connected stream subscribers
    subscribers: usize,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self { epoch: Instant::now(), ring: VecDeque::new(), seq: 0, callback_ms: None, commits: Vec::new(), total: 0, gated: false, subscribers: 0 }
    }
}

impl Telemetry {
    /// Milliseconds since the ring began, for an instant.
    pub fn ms(&self, at: Instant) -> f64 {
        at.saturating_duration_since(self.epoch).as_secs_f64() * 1000.0
    }

    /// BL1633: with `gated` set the ring records only while a subscriber is connected, so a desktop nobody is
    /// inspecting pays nothing: no event is built, formatted or stored. The compositor gates the ring unless the inspect
    /// socket exists (its report carries the ring).
    pub fn set_gated(&mut self, gated: bool) {
        self.gated = gated;
    }

    /// BL1633: a stream subscriber connected or went away; `n` are connected now.
    pub fn set_subscribers(&mut self, n: usize) {
        self.subscribers = n;
    }

    /// True when an event would be recorded.
    pub fn enabled(&self) -> bool {
        !self.gated || self.subscribers > 0
    }

    pub fn push(&mut self, e: Event) {
        if !self.enabled() {
            return;
        }
        if self.ring.len() == RING_EVENTS {
            self.ring.pop_front();
        }
        self.ring.push_back(e);
        self.total += 1;
    }

    /// BL1633: the events recorded after `cursor` (a count of events ever recorded) that the ring still holds, and the new
    /// cursor. A cursor that fell behind the drop-oldest ring resumes at the oldest event kept.
    pub fn since(&self, cursor: u64) -> (impl Iterator<Item = &Event>, u64) {
        let oldest = self.total - self.ring.len() as u64;
        let skip = cursor.max(oldest) - oldest;
        (self.ring.iter().skip(skip as usize), self.total)
    }

    /// BL1633: events ever recorded.
    pub fn total(&self) -> u64 {
        self.total
    }

    /// BL1633: a surface-pool record onto the ring.
    pub fn surface_event(&mut self, e: &crate::surface_pool::SurfaceTelemetry) {
        use crate::surface_pool::SurfaceTelemetry as T;
        match *e {
            T::SurfaceCreated { handle, width, height } => self.push(Event::SurfaceCreated { handle: handle.id, generation: handle.generation, width, height }),
            T::SurfaceLost { handle, width, height } => self.push(Event::SurfaceLost { handle: handle.id, generation: handle.generation, width, height }),
        }
    }

    /// Frame callbacks went out at `at`.
    pub fn callback_sent(&mut self, at: Instant) {
        self.callback_ms = Some(self.ms(at));
    }

    /// `client` committed a buffer at `at`.
    pub fn client_commit(&mut self, client: &str, at: Instant) {
        let t = self.ms(at);
        self.commits.push((client.to_string(), t));
    }

    /// A frame of `budget` (one refresh interval) that began at `start` was presented at `presented_at`; composing and
    /// presenting it took `server_took`. Records `FramePresented`, and one `FrameMissed` for the stage that was late: a client
    /// whose commit came more than a budget after its frame callback, the server's own work over the budget, or (when neither)
    /// presentation after the target.
    pub fn frame(&mut self, display: &str, budget: Duration, start: Instant, server_took: Duration, presented_at: Instant) {
        if !self.enabled() {
            self.commits.clear();
            return;
        }
        self.seq += 1;
        let seq = self.seq;
        let budget_ms = budget.as_secs_f64() * 1000.0;
        let start_ms = self.ms(start);
        let target_ms = start_ms + budget_ms;
        let actual_ms = self.ms(presented_at);
        let server_ms = server_took.as_secs_f64() * 1000.0;
        let commits = std::mem::take(&mut self.commits);
        let cb = self.callback_ms.unwrap_or(start_ms);
        let mut client_ms = 0.0f64;
        let mut missed = false;
        for (client, at) in &commits {
            let work = (at - cb).max(0.0);
            client_ms = client_ms.max(work);
            if work > budget_ms {
                missed = true;
                self.push(Event::FrameMissed {
                    seq,
                    display: display.to_string(),
                    client: Some(client.clone()),
                    deadline_ms: cb + budget_ms,
                    actual_ms: *at,
                    stage: Stage::ClientWork,
                    cause: format!("the client committed {:.1} ms after its frame callback, over the {:.1} ms budget", work, budget_ms),
                });
            }
        }
        if server_ms > budget_ms {
            missed = true;
            self.push(Event::FrameMissed {
                seq,
                display: display.to_string(),
                client: None,
                deadline_ms: start_ms + budget_ms,
                actual_ms: start_ms + server_ms,
                stage: Stage::ServerComposition,
                cause: format!("composition took {:.1} ms, over the {:.1} ms budget", server_ms, budget_ms),
            });
        }
        if !missed && actual_ms > target_ms + 0.5 {
            self.push(Event::FrameMissed {
                seq,
                display: display.to_string(),
                client: None,
                deadline_ms: target_ms,
                actual_ms,
                stage: Stage::Presentation,
                cause: format!("presented {:.1} ms after the target", actual_ms - target_ms),
            });
        }
        let present_ms = (actual_ms - start_ms - server_ms).max(0.0);
        self.push(Event::FramePresented {
            seq,
            display: display.to_string(),
            start_ms,
            target_ms,
            actual_ms,
            client_ms,
            server_ms,
            present_ms,
        });
    }

    /// A running property was retargeted (Appendix D `MotionRetargeted`).
    /// BL3175: record first meaningful paint for an app — the timestamp (ms since
    /// compositor epoch) when its first fully-composited, non-blank frame was presented.
    pub fn fmp(&mut self, app_id: &str, fmp_ms: f64) {
        self.push(Event::FirstMeaningfulPaint { app_id: app_id.to_string(), fmp_ms });
    }

    pub fn retargeted(&mut self, property: &str, old_velocity: f64, new_velocity: f64, at: Instant) {
        let t_ms = self.ms(at);
        self.push(Event::MotionRetargeted { property: property.to_string(), old_velocity, new_velocity, t_ms });
    }

    /// BL1634: a material changed class (`from_class` and `to_class` are class labels such as `class 4` or `opaque`).
    pub fn material_degraded(&mut self, surface: &str, from_class: &str, to_class: &str, reason: &str) {
        self.push(Event::MaterialDegraded { surface: surface.into(), from_class: from_class.into(), to_class: to_class.into(), reason: reason.into() });
    }

    /// BL1634: the material governor's own record, onto the ring.
    pub fn material_governor_event(&mut self, e: &crate::shell::material_tier::MaterialDegraded) {
        use crate::shell::material_tier::ResolvedMaterial;
        let label = |m: ResolvedMaterial| match m {
            ResolvedMaterial::Class(c) => format!("class {c}"),
            ResolvedMaterial::Opaque => "opaque".to_string(),
        };
        self.material_degraded(&e.surface.to_string(), &label(e.from), &label(e.to), e.reason.label());
    }

    /// BL1634: a motion token was substituted for `setting`.
    pub fn accessibility_substituted(&mut self, token: &str, setting: &str, substitute: &str) {
        self.push(Event::AccessibilitySubstituted { token: token.into(), setting: setting.into(), substitute: substitute.into() });
    }

    /// BL1634: the compositor started or restarted.
    pub fn compositor_restarted(&mut self, reason: &str, restored_surfaces: u32) {
        self.push(Event::CompositorRestarted { reason: reason.into(), restored_surfaces });
    }

    /// BL1634: a capture was refused.
    pub fn capture_blocked(&mut self, e: &crate::or10::CaptureBlocked) {
        use crate::or10::{CaptureBlockReason, CaptureRequester};
        let requester = match e.requester {
            CaptureRequester::Screenshot => "screenshot",
            CaptureRequester::Screencast => "screencast",
            CaptureRequester::Overview => "overview",
            CaptureRequester::SwitcherPreview => "switcher_preview",
            CaptureRequester::WorkspaceThumbnail => "workspace_thumbnail",
        };
        let reason = match e.reason {
            CaptureBlockReason::Excluded => "excluded",
            CaptureBlockReason::SecureInput => "secure_input",
        };
        self.push(Event::CaptureBlocked { surface: e.surface.to_string(), requester: requester.into(), reason: reason.into() });
    }

    /// A property's presentation value and velocity for the frame presented at `at`.
    pub fn motion_sample(&mut self, property: &str, at: Instant, value: f64, velocity: f64) {
        let t_ms = self.ms(at);
        self.push(Event::MotionSample { property: property.to_string(), t_ms, value, velocity });
    }

    /// The ring as the inspect report carries it.
    pub fn to_json(&self) -> Value {
        json!({ "events": self.ring.iter().map(Event::to_json).collect::<Vec<_>>() })
    }

    pub fn events(&self) -> impl Iterator<Item = &Event> {
        self.ring.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_client_commit_is_attributed_to_the_client_and_the_ring_is_bounded() {
        let mut t = Telemetry::default();
        let start = Instant::now();
        t.callback_sent(start);
        t.client_commit("org.example.fast", start + Duration::from_millis(5));
        t.client_commit("org.example.slow", start + Duration::from_millis(40));
        t.frame("D", Duration::from_micros(16_667), start, Duration::from_millis(2), start + Duration::from_millis(41));
        let misses: Vec<_> = t.events().filter(|e| matches!(e, Event::FrameMissed { .. })).collect();
        assert_eq!(misses.len(), 1);
        match misses[0] {
            Event::FrameMissed { client, stage, .. } => {
                assert_eq!(client.as_deref(), Some("org.example.slow"));
                assert_eq!(*stage, Stage::ClientWork);
            }
            _ => unreachable!(),
        }
        for _ in 0..(RING_EVENTS + 10) {
            t.motion_sample("p", start, 0.0, 0.0);
        }
        assert_eq!(t.events().count(), RING_EVENTS);
    }

    #[test]
    fn a_slow_composition_is_the_servers_and_a_late_present_alone_is_presentations() {
        let mut t = Telemetry::default();
        let start = Instant::now();
        t.frame("D", Duration::from_micros(16_667), start, Duration::from_millis(30), start + Duration::from_millis(31));
        t.frame("D", Duration::from_micros(16_667), start, Duration::from_millis(2), start + Duration::from_millis(25));
        let stages: Vec<Stage> = t
            .events()
            .filter_map(|e| if let Event::FrameMissed { stage, .. } = e { Some(*stage) } else { None })
            .collect();
        assert_eq!(stages, vec![Stage::ServerComposition, Stage::Presentation]);
    }
}

#[cfg(test)]
mod bl1634_tests {
    //! BL1634 (docs/design/fluid.md Appendix D): MaterialDegraded, MotionRetargeted, AccessibilitySubstituted, CompositorRestarted and
    //! CaptureBlocked each reach the one telemetry ring with their documented payload, from the real cause.
    use super::*;
    use crate::shell::material_tier::{MaterialGovernor, ThermalStage};
    use crate::state::{CompositorState, OutputConfig};

    fn state() -> CompositorState {
        CompositorState::new(OutputConfig { name: "T".into(), physical_size: (640, 360), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() })
    }

    fn of_type(t: &Telemetry, name: &str) -> Vec<Value> {
        t.to_json()["events"].as_array().unwrap().iter().filter(|e| e["type"] == name).cloned().collect()
    }

    fn has_fields(e: &Value, fields: &[&str]) {
        for f in fields {
            assert!(e.get(*f).is_some(), "{} lacks the documented field {f}: {e}", e["type"]);
        }
    }

    #[test]
    fn thermal_degradation_emits_one_material_degraded_per_surface_with_surface_from_to_and_reason() {
        let mut tel = Telemetry::default();
        let mut gov = MaterialGovernor::new();
        gov.register(7, "hud").unwrap();
        gov.register(8, "popover").unwrap(); // class 2: unaffected by thermal pressure
        gov.set_thermal(ThermalStage::Critical);
        for e in gov.events() {
            tel.material_governor_event(e);
        }
        let ev = of_type(&tel, "MaterialDegraded");
        assert_eq!(ev.len(), 1, "{ev:?}");
        has_fields(&ev[0], &["surface", "from_class", "to_class", "reason"]);
        assert_eq!((ev[0]["surface"].as_str(), ev[0]["from_class"].as_str(), ev[0]["to_class"].as_str(), ev[0]["reason"].as_str()), (Some("7"), Some("class 4"), Some("opaque"), Some("thermal_pressure")));
    }

    #[test]
    fn a_mid_flight_retarget_emits_one_motion_retargeted_with_both_velocities() {
        use sankasi_motion::{property::{AnimatedProperty, VelocityPolicy}, spring::SpringToken};
        let spring = SpringToken::named("geometry.standard").unwrap().spring();
        let mut p = AnimatedProperty::new("window.x", 0.0, spring.clone());
        p.retarget(400.0, spring.clone(), VelocityPolicy::Preserve);
        for _ in 0..6 {
            p.advance(1.0 / 60.0);
        }
        let mut tel = Telemetry::default();
        let rec = p.retarget(100.0, spring, VelocityPolicy::Preserve);
        tel.retargeted(&p.name, rec.old_velocity, rec.new_velocity, Instant::now());
        let ev = of_type(&tel, "MotionRetargeted");
        assert_eq!(ev.len(), 1);
        has_fields(&ev[0], &["property", "old_velocity", "new_velocity"]);
        assert!(ev[0]["old_velocity"].as_f64().unwrap().abs() > 1.0, "it was moving when retargeted: {}", ev[0]);
        assert_eq!(ev[0]["old_velocity"], ev[0]["new_velocity"], "the velocity is handed over unchanged");
    }

    #[test]
    fn reduce_motion_emits_an_accessibility_substituted_per_substituted_token() {
        let mut st = state();
        st.display_modes.reduced_motion = true;
        let n = crate::inspect_fluid::record_substitutions(&mut st);
        let ev = of_type(&st.telemetry, "AccessibilitySubstituted");
        assert!(n > 0 && ev.len() == n, "{n} substitutions, {} events", ev.len());
        for e in &ev {
            has_fields(e, &["token", "setting", "substitute"]);
        }
        let first = ev[0]["token"].as_str().unwrap();
        assert_eq!(ev.iter().filter(|e| e["token"] == first).count(), 1, "one event per token");
        // nothing is substituted with the setting off
        let mut plain = state();
        assert_eq!(crate::inspect_fluid::record_substitutions(&mut plain), 0);
    }

    #[test]
    fn a_start_emits_compositor_restarted_with_reason_and_restored_surfaces() {
        let mut tel = Telemetry::default();
        tel.compositor_restarted("session_start", 3);
        let ev = of_type(&tel, "CompositorRestarted");
        assert_eq!(ev.len(), 1);
        has_fields(&ev[0], &["reason", "restored_surfaces"]);
        assert_eq!((ev[0]["reason"].as_str(), ev[0]["restored_surfaces"].as_u64()), (Some("session_start"), Some(3)));
    }

    #[test]
    fn a_blocked_screencast_emits_one_capture_blocked_with_surface_requester_and_reason() {
        let mut st = state();
        st.capture_guard.set_excluded(42, true);
        assert!(!st.capture_guard.include_in_screencast(42));
        assert!(st.capture_guard.include_in_screencast(43), "an allowed surface records nothing");
        assert_eq!(drain_capture_blocked(&mut st), 1);
        let ev = of_type(&st.telemetry, "CaptureBlocked");
        assert_eq!(ev.len(), 1);
        has_fields(&ev[0], &["surface", "requester", "reason"]);
        assert_eq!((ev[0]["surface"].as_str(), ev[0]["requester"].as_str(), ev[0]["reason"].as_str()), (Some("42"), Some("screencast"), Some("excluded")));
        assert_eq!(drain_capture_blocked(&mut st), 0, "drained once");
    }
}

/// BL2114: why the GPU's preview area filter is not in use (the shader would not build, or the hook says so): the GPU path drops to the
/// software area filter and says so once per spell. Drained into the ring as a `MaterialDegraded` record by the main loop.
static PREVIEW_DEGRADED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn note_preview_degraded(reason: &str) {
    if let Ok(mut g) = PREVIEW_DEGRADED.lock() {
        g.push(reason.to_string());
    }
}

pub fn drain_preview_degraded(state: &mut crate::state::CompositorState) {
    let reasons: Vec<String> = PREVIEW_DEGRADED.lock().map(|mut g| std::mem::take(&mut *g)).unwrap_or_default();
    for r in reasons {
        state.telemetry.material_degraded("window-previews", "gpu area filter", "software area filter", &r);
    }
}

/// Test access to the same queue without a state: take what was noted.
#[cfg(test)]
pub(crate) fn take_preview_degraded_for_tests() -> Vec<String> {
    PREVIEW_DEGRADED.lock().map(|mut g| std::mem::take(&mut *g)).unwrap_or_default()
}

#[cfg(test)]
mod bl3175_tests {
    use super::*;

    /// BL3175: recording an FMP event produces a FirstMeaningfulPaint record
    /// with the correct app_id and fmp_ms fields in JSON output.
    #[test]
    fn bl3175_fmp_event_records_app_id_and_timestamp() {
        let mut t = Telemetry::default();
        t.fmp("sankasi-files", 487.0);
        let events: Vec<Value> = t.ring.iter().map(|e| e.to_json()).collect();
        assert_eq!(events.len(), 1, "exactly one FMP event recorded");
        let ev = &events[0];
        assert_eq!(ev["type"].as_str(), Some("FirstMeaningfulPaint"));
        assert_eq!(ev["app_id"].as_str(), Some("sankasi-files"));
        assert!((ev["fmp_ms"].as_f64().unwrap() - 487.0).abs() < 0.01);
    }

    /// BL3175: multiple FMP events for different apps are all recorded.
    #[test]
    fn bl3175_multiple_fmp_events_recorded_per_app() {
        let mut t = Telemetry::default();
        t.fmp("sankasi-files", 320.0);
        t.fmp("sankasi-terminal", 180.0);
        t.fmp("sankasi-settings", 410.0);
        let events: Vec<Value> = t.ring.iter().map(|e| e.to_json()).collect();
        assert_eq!(events.len(), 3, "three FMP events recorded");
        let ids: Vec<&str> = events.iter().filter_map(|e| e["app_id"].as_str()).collect();
        assert!(ids.contains(&"sankasi-files"));
        assert!(ids.contains(&"sankasi-terminal"));
        assert!(ids.contains(&"sankasi-settings"));
    }

    /// BL3175: FMP event is gated — not recorded when telemetry is gated with no subscribers.
    #[test]
    fn bl3175_fmp_gated_when_no_subscribers() {
        let mut t = Telemetry::default();
        t.set_gated(true);
        t.set_subscribers(0);
        t.fmp("sankasi-files", 500.0);
        assert_eq!(t.ring.len(), 0, "gated telemetry must not record FMP without subscribers");
        // With a subscriber, it records.
        t.set_subscribers(1);
        t.fmp("sankasi-files", 500.0);
        assert_eq!(t.ring.len(), 1, "FMP recorded when subscriber is connected");
    }
}
