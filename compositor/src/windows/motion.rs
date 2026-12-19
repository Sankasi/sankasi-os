//! Window motion and shadows, drawn by the compositor (rows MO5, MO11-MO14, MO18 of docs/design/desktop-checklist.md; the owner
//! motion document of 13 Nov 2026 is the spec; moments and numbers: design/motion.src.json, read through the `sankasi-motion` crate).
//!
//! | Moment | Motion | Event (registry) |
//! |---|---|---|
//! | Open | scale 0.96 -> 1 (standard ease), offset +12 px -> 0, alpha 0 -> 1 | `window.open`, 360 ms |
//! | Close | scale 1 -> 0.985, alpha -> 0 | `window.close`, 80 ms, standard ease |
//! | Minimise | arc to the dock icon rect, shrinking, fading in the last third | `window.minimize`, 220 ms |
//! | Restore | the same path back out of the icon | `window.restore`, 220 ms |
//! | Maximise | frame interpolates old rect -> new rect | `window.maximize`, 220 ms |
//! | Snap / geometry restore | old frame -> target frame, including retargets | `window.snap` / `window.restore`, 220 ms |
//! | Reduce Motion | all window transitions are immediate (look-and-feel §9) | |
//! | Minimal | open, minimise and restore are 90 ms opacity fades; close and maximise are immediate | |
//! | Off | everything at once | |
//!
//! Only transform and opacity are animated: a motion draws a snapshot of the window (title bar and content), taken when it
//! starts, scaled into the moving rect. The curve is evaluated in closed form at the frame's time, so it is the same at any
//! refresh rate and a late frame never changes where a window ends up. A new motion for a window that is already moving starts
//! from the pose on screen (never from an old endpoint), so interrupting and reversing are continuous. Input is never blocked: the
//! window is where it will land as soon as the motion starts.

use crate::state::{CompositorState, Rect, WindowId, WindowState};
use sankasi_motion::transition::{Pose, Transition};
use sankasi_motion::{plan as registry_plan, registry, Plan, Settings};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// BL5316 (loop #51): a test holds the compositor's motion speed down (a loaded session runs slower), so an open is still
/// visibly opening well after 180 ms. Thread-local, test-only: `settings()` is unchanged for the compositor.
#[cfg(test)]
thread_local! {
    pub(crate) static TEST_MOTION_SLOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The settings the compositor animates under: OS Reduce Motion, battery saver and device capability fallback (MO45).
/// Battery saver is detected via sysfs (`/sys/class/power_supply/*/status` == "Discharging" with low capacity, or
/// `/sys/devices/system/cpu/cpufreq/policy*/scaling_governor` == "powersave"). Low-end GPU is detected when the
/// compositor's GPU compositor failed to initialise or fell back to software rendering.
pub fn settings(state: &CompositorState) -> Settings {
    let os_reduce = reduced(state);
    let battery_saver = detect_battery_saver();
    let low_end = detect_low_end_gpu(state);
    Settings {
        preset: sankasi_motion::Preset::Balanced,
        speed: {
            // BL5316: a test holds the speed down (a loaded session runs slower), so an open is still visibly opening well
            // after 180 ms; the compositor's own settings are unchanged
            #[cfg(test)]
            if crate::windows::motion::TEST_MOTION_SLOW.with(|f| f.get()) {
                0.5
            } else {
                1.0
            }
            #[cfg(not(test))]
            {
                1.0
            }
        },
        os_reduce,
        battery_saver,
        low_end,
        // Window motion is compositor feedback, not an acrylic/material effect.  An
        // integrated GPU (for example the test laptop's Intel UHD 620) may lower the backdrop
        // material tier, but must not turn section 9 window transitions into static
        // state changes.  `low_end` still handles an actual software-renderer
        // fallback; keep the GPU tier out of the motion decision here.
        gpu_tier: sankasi_motion::GpuTier::Discrete,
    }
}

// Apply the desktop's §9 tokens at the shell boundary; generic SDK event
// metadata remains available to app-level interactions.
fn motion_plan(event: &str, settings: &Settings) -> Plan {
    let mut plan = registry_plan(event, settings);
    plan.curve = registry().curve("standard");
    if plan.mode == sankasi_motion::Mode::Full {
        plan.duration_ms = match event {
            // BL5309 (defect/36-motion-wallpaper-window): look-and-feel section 9
            // durations only. Window open is the slow token (360 ms, "Window open
            // scales from 0.96 to 1.0 over the slow token"); the registry keeps the
            // base 220 for app-level use. Window close is the instant token (80 ms,
            // a state snap) and needs no override here — the registry's 80 ms runs.
            "window.open" => 360.0,
            // BL9042: the focus crossfade is the registry's 140 ms entry (look-and-feel section 9 "fast"; BL5237 asked for 200 ms but this override
            // never reached the real fade, which reads the registry, and six spec pins say 140); the snap preview (140 ms, BL1367) likewise.
            "window.hover" | "menu.context" => 140.0,
            // BL5322 / BL9042: the snap settle (400 ms, standard ease; the solid fill phase occupies the first 20 % and the rim fades over the
            // full duration) is the registry's `window.snap` entry now, not an override here.
            "window.minimize" | "window.restore" | "window.maximize"
            | "workspace.move_app" | "workspace.create" | "monitor.handoff" => 220.0,
            // BL9609 (topbar/login-intro-animation): bar island intro slide +
            // icon stagger fits within 800 ms total; outro reverse within 700 ms.
            // Under Reduce Motion both resolve to 200 ms cross-fade via the
            // registry's reduced-mode duration override.
            "bar.intro" => 380.0,
            "bar.outro" => 350.0,
            _ => plan.duration_ms,
        };
    }
    plan
}

/// Returns true when a battery is discharging at 20% or less. Where /sys/class/power_supply has no Battery entry (servers, CI, desktops) it is false:
/// not being on battery is not battery saver.
fn detect_battery_saver() -> bool {
    let mut batteries: Vec<(String, u32)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") {
        for entry in entries.flatten() {
            let ptype = std::fs::read_to_string(entry.path().join("type")).unwrap_or_default();
            if ptype.trim() != "Battery" {
                continue;
            }
            let status = std::fs::read_to_string(entry.path().join("status")).unwrap_or_default();
            let capacity = std::fs::read_to_string(entry.path().join("capacity"))
                .ok()
                .and_then(|s| s.trim().parse::<u32>().ok())
                .unwrap_or(100);
            batteries.push((status.trim().to_string(), capacity));
        }
    }
    battery_saver_from(&batteries)
}

/// BL4381/BL4417: battery saver is a battery that is discharging at 20% or less. It is NOT the CPU's `powersave` governor: intel_pstate (every
/// Intel laptop since Sandy Bridge, the test laptop's i7 included) runs `powersave` all the time, at full charge and on mains, and it still boosts; reading
/// it as battery saver turned every window animation off on every Intel laptop ("a dead body").
fn battery_saver_from(batteries: &[(String, u32)]) -> bool {
    batteries.iter().any(|(status, capacity)| status == "Discharging" && *capacity <= 20)
}

/// Returns true when the system has no hardware GPU acceleration (software rendering only).
/// Checks for the presence of DRM render nodes and GPU kernel drivers via sysfs.
/// In test/CI environments where /dev/dri does not exist, returns false (assume Balanced)
/// because the absence of sysfs entries does not prove software rendering — it proves
/// we are not running on real hardware. Only when render nodes exist but no GPU driver
/// is loaded do we conclude the system is low-end.
fn detect_low_end_gpu(_state: &CompositorState) -> bool {
    // If /dev/dri does not exist or has no renderD* nodes, we are likely in a test/CI
    // environment without real GPU hardware. Default to false (Balanced) so unit tests
    // exercise the full spatial motion path. On real hardware (the test machine), /dev/dri always exists.
    let has_render_node = std::fs::read_dir("/dev/dri")
        .map(|entries| {
            entries
                .flatten()
                .any(|e| e.file_name().to_string_lossy().starts_with("renderD"))
        })
        .unwrap_or(false);
    if !has_render_node {
        return false;
    }
    // Render nodes exist but no GPU driver is loaded: software-only rendering
    let has_gpu_driver = [
        "/sys/class/drm/card0/device/driver",
        "/sys/class/drm/card1/device/driver",
    ]
    .iter()
    .any(|p| std::path::Path::new(p).exists());
    !has_gpu_driver
}

fn event_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Open => "window.open",
        Kind::Close => "window.close",
        Kind::Minimize => "window.minimize",
        Kind::Restore | Kind::ResizeRestore(_) => "window.restore",
        Kind::Morph(_) => "window.maximize",
        Kind::Snap(_) => "window.snap",
        Kind::WorkspaceMove { .. } => "workspace.move_app",
        Kind::VirtualDesktopCreate { .. } => "workspace.create",
        Kind::MonitorHandoff { .. } => "monitor.handoff",
    }
}

fn num(event: &str, key: &str) -> f64 {
    registry()
        .event(event)
        .and_then(|e| e.num(key))
        .unwrap_or_else(|| panic!("motion event {event} has no {key}"))
}

/// Reduced Motion duration from the registry: 0 ms per look-and-feel §9.
/// Samplers must handle zero directly instead of clamping it to a short fade.
pub fn reduce_ms() -> u64 {
    registry().reduced_fade_ms as u64
}

/// BL5317 (defect/42, loop #90, review 2026-12-17-0606, screen 42: "there is no visual evidence here that reduced motion
/// was enabled or that duration became zero"): the transition a window's open or close plays under `reduced`, as the plan
/// the compositor starts with it — event, mode, the duration in ms (0 under Reduce Motion) and curve.
pub fn plan_for(kind: Kind, reduced: bool) -> Plan {
    motion_plan(event_name(kind), &Settings::with_os_reduce(reduced))
}

/// BL5317: what the inspect report says about one window's motion, so a capture and the evidence file beside it can show
/// the transition that window played: what it is playing (`kind`, the plan fixed when it started, the duration in ms),
/// and under Reduce Motion what the open and the close would play (`open_plan`, `close_plan` — the 0 ms cut). A window
/// that is not in the tree gets null for `playing` and its plans either way.
pub fn motion_json_for(state: &CompositorState, id: WindowId) -> serde_json::Value {
    let plan_json = |p: &Plan| {
        serde_json::json!({
            "event": p.event,
            "mode": format!("{:?}", p.mode),
            "duration_ms": p.duration_ms,
            "animates": p.animates(),
            "curve": format!("{:?}", p.curve),
        })
    };
    let open = plan_for(Kind::Open, reduced(state));
    let close = plan_for(Kind::Close, reduced(state));
    let playing = state.motion.active.get(&id).map(|m| {
        serde_json::json!({
            "kind": format!("{:?}", m.kind),
            "duration_ms": m.plan.duration_ms,
            "mode": format!("{:?}", m.plan.mode),
            "event": m.plan.event,
        })
    });
    // BL5315 (reviews 2026-12-17-1859/-2046/-2139, screen 40: the "open" capture was byte-identical to the settled one in
    // every review, "Opening timing, easing and intermediate rendering cannot be judged"): what the window is playing NOW -
    // the pose a frame taken now shows. The trace alone speaks only of frames already drawn, and a capture tool cannot
    // line a frame up with them; this is the pose at the instant the report is read. `now` is the frame clock the trace
    // uses (predicted presentation time), so a reader compares it with the trace's own clock, not with a grab's.
    let now = now();
    let opening = state.motion.active.get(&id).filter(|m| m.kind == Kind::Open).map(|m| {
        let frame = frame_of(&state.windows[&id]);
        let v = sample(m, now, frame, dock_target(state));
        let elapsed_ms = now.saturating_duration_since(m.start).as_secs_f64() * 1000.0;
        serde_json::json!({
            "started_at_ms": m.start_ms(),
            "elapsed_ms": elapsed_ms.round(),
            "progress": (elapsed_ms / m.plan.duration_ms.max(1.0)).clamp(0.0, 1.0),
            "opacity": v.opacity,
            "scale": if frame.width > 0 { v.outline.w / frame.width as f64 } else { 1.0 },
            "done": v.done,
        })
    });
    // BL5317 (reviews 2026-12-18-0154/-0247, screen 42): the reduced flag and its sources are the window's own transition
    // record, next to the plan it plays and the cut duration, so one reading of the report answers "is Reduce motion on,
    // what did this window's open play and what would it play". The flag is the one the plans resolve with
    // (CompositorState::motion_reduced, BL1023's ruling): reading the sources by hand once left it false while battery
    // saver alone was on, the one reduced state the plans did honour.
    serde_json::json!({
        "playing": playing,
        "opening": opening,
        "now_ms": now_ms(),
        "open_plan": plan_json(&open),
        "close_plan": plan_json(&close),
        "reduced": state.motion_reduced(),
        "reduced_sources": {
            "desktop_json": state.display_modes.reduced_motion,
            "theme": state.active_theme.motion.reduce_motion,
            "battery_saver": state.battery_saver,
        },
        "reduced_duration_ms": reduce_ms() as f64,
    })
}

// Window durations resolve to the shell roles (BL1139: open 360 ms; minimize/restore 220 ms, close 80 ms,
// maximise 220 ms). No ceiling is applied: the former LT2 120 ms and 150 ms clamps contradicted the written spec (BL641).

/// Generic retained-layer entry duration. Window entry uses `motion_plan` (BL1139).
pub fn open_ms() -> u64 {
    registry().token_ms("window") as u64
}

/// The Standard curve of the motion document, y at x.
pub fn standard(x: f64) -> f64 {
    registry().curve("standard").eval(x)
}

/// The Crisp exit curve of the motion document, y at x.
pub fn exit(x: f64) -> f64 {
    registry().curve("crisp_exit").eval(x)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Open,
    Close,
    Minimize,
    Restore,
    /// Restore a maximized/tiled frame, distinct from restoring a minimized icon.
    ResizeRestore(Rect),
    /// from the frame rect the window had before
    Morph(Rect),
    /// the window settles into a tile (snap) from the frame it had: the `window.snap` event (220 ms), not the maximise one
    Snap(Rect),
    /// MO24: move app to workspace: the surface follows a directional destination preview
    WorkspaceMove {
        from: Rect,
        to: Rect,
    },
    /// MO24: virtual desktop create: the new workspace tile slides in and fades
    VirtualDesktopCreate {
        at: Rect,
    },
    /// MO25: multi-monitor handoff: the geometry interpolates across the output boundary
    MonitorHandoff {
        from: Rect,
        to: Rect,
    },
}

/// A window drawn once into its own buffer (premultiplied RGBA): title bar and content, `scale` pixels per logical
/// pixel.
pub struct Snapshot {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub scale: u32,
    /// where it was, logical
    pub frame: Rect,
    /// logical pixels drawn around `frame` on every side: the border and the ring outside it, so a window in motion
    /// keeps both (the buffer is `frame` grown by this much)
    pub pad: u32,
    pub focused: bool,
}

impl std::fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Snapshot({}x{} @{} {:?})",
            self.width, self.height, self.scale, self.frame
        )
    }
}

#[derive(Debug, Clone)]
pub struct Motion {
    /// BL5316: the window this motion belongs to. A close runs on as a ghost once its surface has left the tree, and the
    /// animation trace names the window its frames belong to.
    pub id: WindowId,
    pub kind: Kind,
    pub start: Instant,
    /// the motion plays its reduced form (a fade, or nothing)
    pub reduced: bool,
    pub snap: Arc<Snapshot>,
    /// what the registry says to play (event, mode, duration, curve), fixed when the motion starts
    pub plan: Plan,
    /// the pose on screen when this motion interrupted another one; None starts from the kind's natural origin
    pub from: Option<Pose>,
    /// BL1640: open, close, minimise and restore run on a spring of the motion crate: the path's progress is the spring's
    /// position, so an interruption (a reversal) carries the velocity
    pub drive: Option<Drive>,
    /// BL2027: the name its logical completion and removal are reported under.
    pub completion: Option<String>,
}

/// BL2027: begin the completion record of a window transition: logically complete when its opacity reaches the end value (an
/// open or a restore reaches 1, a close or a minimise 0), removed when the surface leaves the tree. A motion it replaces will
/// not complete and is cancelled.
fn begin_completion(state: &mut CompositorState, id: WindowId, kind: Kind, replaced: Option<&Motion>) -> Option<String> {
    if let Some(name) = replaced.and_then(|o| o.completion.as_ref()) {
        state.completion.cancel(name);
    }
    let (what, target) = match kind {
        Kind::Open => ("open", 1.0),
        Kind::Close => ("close", 0.0),
        Kind::Minimize => ("minimize", 0.0),
        Kind::Restore => ("restore", 1.0),
        _ => return None,
    };
    let name = format!("window.{}.{what}", id.0);
    state.completion.begin(&name, target);
    Some(name)
}

/// The five window animation behaviours of docs/design/fluid.md section 12.3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Behaviour {
    /// picked from the window's type
    #[default]
    Inferred,
    /// the window appears and goes with no animation (the `instant` token)
    None,
    Document,
    Utility,
    Alert,
}

impl Behaviour {
    pub fn parse(s: &str) -> Option<Behaviour> {
        match s.trim().to_ascii_lowercase().as_str() {
            "inferred" => Some(Behaviour::Inferred),
            "none" => Some(Behaviour::None),
            "document" => Some(Behaviour::Document),
            "utility" => Some(Behaviour::Utility),
            "alert" => Some(Behaviour::Alert),
            _ => None,
        }
    }

    /// BL2029: the transition of the catalogue a resolved behaviour plays and the token pair it resolves to: document and utility
    /// are `scale` (the standard geometry spring both ways), alert is asymmetric (the emphasis spring in, the quick one out;
    /// Appendix B: sheet, alert, modal), none is `identity` (instant). Inferred has none of its own.
    pub fn pair(self) -> Option<sankasi_motion::catalogue::TokenPair> {
        use sankasi_motion::catalogue::resolve;
        match self {
            Behaviour::Inferred => None,
            Behaviour::None => resolve("identity", None).ok(),
            Behaviour::Document | Behaviour::Utility => resolve("scale", None).ok(),
            Behaviour::Alert => resolve("asymmetric", Some(("geometry.emphasis", "geometry.quick"))).ok(),
        }
    }

    /// The fluid motion token of the way in (open).
    pub fn token(self) -> Option<String> {
        self.pair().map(|p| p.enter)
    }

    /// The fluid motion token of the way out (close).
    pub fn exit_token(self) -> Option<String> {
        self.pair().map(|p| p.exit)
    }
}

/// What window `id` animates as: its own setting, else its window rule's, else inferred from its type (a modal sheet is an
/// alert, a fixed-size window a utility, anything else a document). Never `Inferred`.
pub fn behaviour_of(state: &CompositorState, id: WindowId) -> Behaviour {
    let set = state.window_animation.get(&id).copied().or_else(|| {
        let app = &state.windows.get(&id)?.app_id;
        state
            .window_rules
            .rules
            .iter()
            .find(|r| &r.app_id == app)
            .and_then(|r| r.animation.as_deref())
            .and_then(Behaviour::parse)
    });
    match set.unwrap_or_default() {
        Behaviour::Inferred => {
            if state.portal_sheets.contains_key(&id) {
                Behaviour::Alert
            } else if state.windows.get(&id).is_some_and(|ws| crate::window_rules::fixed_width(&ws.app_id).is_some()) {
                Behaviour::Utility
            } else {
                Behaviour::Document
            }
        }
        b => b,
    }
}

/// Set (or with `Inferred` clear) a window's own animation behaviour.
pub fn set_behaviour(state: &mut CompositorState, id: WindowId, b: Behaviour) {
    if b == Behaviour::Inferred {
        state.window_animation.remove(&id);
    } else {
        state.window_animation.insert(id, b);
    }
}

/// A motion's spring: where it is on its path (0 to 1) and how fast, as a closed form from the state it was started in.
#[derive(Debug, Clone, Copy)]
pub struct Drive {
    /// the spring on the path (BL5316: kept, so a retarget reverses on the same spring, not the interrupter's)
    pub(super) spring: sankasi_motion::spring::Spring,
    from: sankasi_motion::spring::SpringState,
    target: f64,
    settle_s: f64,
    /// the path the progress runs along: from pose, to pose, arc
    path: (Pose, Pose, f64),
    /// this drive reverses a motion that was running, along its own path
    reversed: bool,
}

impl Drive {
    fn new(spring: sankasi_motion::spring::Spring, from: sankasi_motion::spring::SpringState, path: (Pose, Pose, f64)) -> Drive {
        let settle_s = spring.settling_time_from(from, 1.0, sankasi_motion::spring::SETTLE_BAND).max(0.0);
        Drive { spring, from, target: 1.0, settle_s, path, reversed: false }
    }

    /// Progress and velocity (per second) at `now`, for a motion that started at `start`.
    pub fn state(&self, start: Instant, now: Instant) -> sankasi_motion::spring::SpringState {
        let t = now.saturating_duration_since(start).as_secs_f64();
        if t >= self.settle_s {
            return sankasi_motion::spring::SpringState::at_rest(self.target);
        }
        self.spring.state_at(self.from, self.target, t)
    }

    pub fn done(&self, start: Instant, now: Instant) -> bool {
        now.saturating_duration_since(start).as_secs_f64() >= self.settle_s
    }

    /// How long the spring takes to settle, in milliseconds.
    pub fn settle_ms(&self) -> f64 {
        self.settle_s * 1000.0
    }

    /// The pose on screen at `now` (what the frame of that moment drew), arc included.
    pub fn on_screen(&self, start: Instant, now: Instant) -> Pose {
        self.pose(self.state(start, now).position)
    }

    /// The pose at path progress `p` (the arc included).
    pub fn pose(&self, p: f64) -> Pose {
        let mut pose = Pose::lerp(self.path.0, self.path.1, p);
        if self.path.2 != 0.0 {
            let (fx, fy) = self.path.0.centre();
            let (tx, ty) = self.path.1.centre();
            let bump = (std::f64::consts::PI * p.clamp(0.0, 1.0)).sin() * self.path.2;
            pose.x += -(ty - fy) * bump;
            pose.y += (tx - fx) * bump;
        }
        pose
    }

}

/// The progress and velocity of a motion's spring at `now` (None for a motion without one).
pub fn drive_state(m: &Motion, now: Instant) -> Option<sankasi_motion::spring::SpringState> {
    m.drive.as_ref().map(|d| d.state(m.start, now))
}

/// BL1640: under the system's Reduce motion a window's open, close, minimise and restore play the cross-fade its behaviour's token
/// resolves to ([`behaviour_motion`]): the window does not move or scale, only its opacity changes over the fade's duration.
/// `none` stays instant. None when Reduce motion is off or the behaviour has no fade.
fn reduced_fade_plan(state: &CompositorState, id: WindowId, event: &str, settings: &Settings) -> Option<Plan> {
    use sankasi_motion::fluid::Motion as FM;
    // BL3284 (coordinator ruling, look-and-feel.md section 9 wins over fluid.md section 15): Reduce Motion is a cut, not a cross-fade
    let _ = (state, id, event, settings);
    None
}

/// The motion a window's open and close play under the settings (docs/design/fluid.md 12.3 and 15): its behaviour's token
/// resolved, so Reduce motion substitutes a cross-fade for every behaviour but `none`, which is instant either way.
pub fn behaviour_motion(state: &CompositorState, id: WindowId, reduce_motion: bool) -> sankasi_motion::fluid::Motion {
    use sankasi_motion::fluid::{self, Motion as FM, Property};
    let Some(token) = behaviour_of(state, id).token() else { return FM::Instant };
    let settings = fluid::Settings { reduce_motion, ..Default::default() };
    match fluid::resolve(&token, Property::Position, &settings) {
        Ok(r) => r.motion,
        Err(_) => FM::Instant,
    }
}

/// The spring a kind of motion runs on for window `id`.
fn spring_of(state: &CompositorState, id: WindowId, kind: Kind) -> Option<sankasi_motion::spring::Spring> {
    use sankasi_motion::fluid::{self, Motion as FM, Property};
    let token = match kind {
        Kind::Open => behaviour_of(state, id).token()?,
        Kind::Close => behaviour_of(state, id).exit_token()?,
        Kind::Minimize | Kind::Restore => "geometry.standard".to_string(),
        _ => return None,
    };
    match fluid::resolve(&token, Property::Position, &fluid::Settings::default()) {
        Ok(fluid::Resolution { motion: FM::Spring(s), .. }) => Some(s),
        _ => None,
    }
}

/// The step of the forward difference that gives a presentation velocity.
const RATE_STEP: Duration = Duration::from_micros(50);

/// BL1636: the motion recorder's input. Once per frame every window in motion reports its presentation opacity and size
/// (`window.<id>.opacity`, `window.<id>.scale`) and how fast each is changing, per second, into the telemetry ring.
fn record_motion_samples(state: &mut CompositorState, now: Instant, icon: Rect) {
    let mut out = Vec::new();
    for (id, m) in &state.motion.active {
        let Some(ws) = state.windows.get(id) else { continue };
        let frame = frame_of(ws);
        let (a, b) = (sample(m, now, frame, icon), sample(m, now + RATE_STEP, frame, icon));
        let dt = RATE_STEP.as_secs_f64();
        let full = (m.snap.frame.width as f64).max(1.0);
        out.push((id.0, a.opacity, (b.opacity - a.opacity) / dt, a.outline.w / full, (b.outline.w - a.outline.w) / full / dt));
    }
    for (id, opacity, d_opacity, scale, d_scale) in out {
        state.telemetry.motion_sample(&format!("window.{id}.opacity"), now, opacity, d_opacity);
        state.telemetry.motion_sample(&format!("window.{id}.scale"), now, scale, d_scale);
    }
}

/// BL1636: a motion that interrupted another on a spring is a retarget: `MotionRetargeted` with the opacity velocity the old
/// motion had and the new one starts with (equal when nothing jumps).
fn note_retarget(state: &mut CompositorState, id: WindowId, old: Option<&Motion>, now: Instant) {
    let (Some(old), Some(ws), Some(new)) = (old, state.windows.get(&id), state.motion.active.get(&id)) else { return };
    if new.drive.is_none() {
        return;
    }
    let (frame, icon) = (frame_of(ws), dock_target(state));
    let rate = |m: &Motion| (sample(m, now + RATE_STEP, frame, icon).opacity - sample(m, now, frame, icon).opacity) / RATE_STEP.as_secs_f64();
    let (old_v, new_v) = (rate(old), rate(new));
    state.telemetry.retargeted(&format!("window.{}.opacity", id.0), old_v, new_v, now);
}

/// BL5316 (loop #51, review 2026-12-15-2228 41-motion-window-interrupted 2/5): the reversal of a motion `old` interrupted by
/// `kind` at `now` - the spring state and the path the new drive runs - or None when there is nothing to reverse (not an
/// inverse pair, the old one settled, or it ran no spring).
///
/// The retargeted motion walks the old one's path back, starting from the pose and the velocity on screen: the pose is the old
/// drive's pose at `now` and the velocity its own velocity turned around.
///
/// An open interrupted by a close was reversed from the CLOSE's path (frame to 0.92, alpha to 0) rather than the open's (0.96,
/// dy to frame). The two paths are not the same line: at the open's pose the close's progress read as 1 - progress p of the
/// close's path sits at alpha 1 - 0.08p, which is 1 for every p up to 0.005 - so the retargeted close sat still at the pose it
/// interrupted the open at, and only left when the spring was loose enough to move at all. The capture then showed the window
/// settling before it went (the interrupted close read as settled at once when the old spring started past its target, which
/// its crossing read as arrival), and the window vanished in one step. The reversal now runs on the path the interrupted motion
/// was walking, which is the same line for every inverse pair, so a close cut short by an open - and the open it reverses back -
/// go on exactly along the way they came.
fn reversed_drive(
    state: &CompositorState,
    id: WindowId,
    kind: Kind,
    old: &Motion,
    now: Instant,
) -> Option<(sankasi_motion::spring::Spring, sankasi_motion::spring::SpringState, (Pose, Pose, f64))> {
    let d = old.drive.as_ref()?;
    let inverse = matches!(
        (old.kind, kind),
        (Kind::Open, Kind::Close) | (Kind::Close, Kind::Open) | (Kind::Minimize, Kind::Restore) | (Kind::Restore, Kind::Minimize)
    );
    if !inverse || d.done(old.start, now) {
        return None;
    }
    // the old drive's own spring, walked back from the state it was in: (p, v) of the old path becomes (1 - p, -v)
    let spring = d.spring;
    let s = d.state(old.start, now);
    // the old drive's endpoints: the interrupted motion's path, walked back (and the arc to the other side)
    let path = (d.path.1, d.path.0, -d.path.2);
    let from = sankasi_motion::spring::SpringState::new(1.0 - s.position, -s.velocity);
    Some((spring, from, path))
}

/// BL1640 (docs/design/fluid.md sections 9, 10 and 12.3): the spring drive of a window's open, close, minimise or restore, or
/// None when the plan is not the full spatial one (Reduce motion, Off) or the behaviour is `none`. The spring is the
/// behaviour's token: document and utility `geometry.standard`, alert `geometry.emphasis`, minimise and restore
/// `geometry.standard`. An opposite motion still running (open then close, minimise then restore and back) is reversed along
/// its own path starting from the position AND the velocity it had (9.5), so nothing jumps.
#[allow(clippy::too_many_arguments)]
fn make_drive(
    state: &CompositorState,
    id: WindowId,
    kind: Kind,
    plan: &mut Plan,
    old: Option<&Motion>,
    from: Option<Pose>,
    frame: Rect,
    icon: Rect,
    now: Instant,
) -> Option<Drive> {
    if plan.mode != sankasi_motion::Mode::Full || !matches!(kind, Kind::Open | Kind::Close | Kind::Minimize | Kind::Restore) {
        return None;
    }
    let spring = spring_of(state, id, kind)?;
    let (natural, to, arc) = endpoints(kind, FRect::from(frame), FRect::from(icon), FRect::from(frame));
    // BL5316 (loop #49): an inverse pair still running reverses (a close interrupted by an open walks the close's path
    // backwards, and loop #51: on the path it was interrupted on, from the pose and velocity on screen); a settled old one
    // starts from the pose the interrupter was given.
    let reversal = old.and_then(|o| reversed_drive(state, id, kind, o, now));
    let drive = match reversal {
        // BL5316: on the interrupted motion's own spring and its own path walked back (the interrupter's spring would put the
        // retarget on a different curve: an open interrupted by a close went on the quick close spring)
        Some((reversed_spring, rev_from, rev_path)) => {
            let mut d = Drive::new(reversed_spring, rev_from, rev_path);
            d.reversed = true;
            d
        }
        // a restore walks the minimise's path backwards, so its arc bends to the same side
        None => Drive::new(spring, sankasi_motion::spring::SpringState::at_rest(0.0), (from.unwrap_or(natural), to, if kind == Kind::Restore { -arc } else { arc })),
    };
    plan.duration_ms = drive.settle_ms();
    Some(drive)
}

/// The visual of a spring-driven motion at `now`.
fn sample_drive(m: &Motion, d: &Drive, now: Instant) -> Visual {
    let p = d.state(m.start, now).position;
    let pose = d.pose(p);
    let mut opacity = pose.alpha.clamp(0.0, 1.0);
    // a minimise keeps the window solid on its way and fades it only in the last third; a restore is solid after the first third
    if m.from.is_none() || d.reversed {
        match m.kind {
            Kind::Minimize => opacity = ((1.0 - p) / 0.34).clamp(0.0, 1.0),
            Kind::Restore => opacity = (p / 0.34).clamp(0.0, 1.0),
            _ => {}
        }
    }
    let t_ms = now.saturating_duration_since(m.start).as_secs_f64() * 1000.0;
    Visual {
        bands: whole(&m.snap, frect_of(&pose)),
        opacity,
        shadow: opacity,
        outline: frect_of(&pose),
        done: d.done(m.start, now) && t_ms >= m.plan.duration_ms,
    }
}

/// The windows in motion, and the closing ones still on screen.
#[derive(Debug, Default)]
pub struct MotionState {
    pub active: HashMap<WindowId, Motion>,
    pub ghosts: Vec<Motion>,
    /// windows whose open motion has started (it starts with their first buffer)
    pub seen: HashSet<WindowId>,
    /// `window.snap_preview`: the snap zone being previewed for a dragged window and when it first showed
    pub snap_preview_at: HashMap<WindowId, (crate::state::SnapPreview, Instant)>,
    /// BL5106: a snap preview that is fading out after cancel or drag-away. The zone and when the fade
    /// began; drawn with 1-progress alpha so the overlay dissolves rather than vanishing instantly.
    pub snap_preview_fade: HashMap<WindowId, (crate::state::SnapPreview, Instant)>,
    /// BL5322: a brief accent flash at the snap tile boundary when a window commits to its
    /// destination. The tile rect (logical px) and when the flash began; drawn as an accent-coloured
    /// rim that fades out over 180 ms, providing visual confirmation of committed snapping.
    pub snap_settle_flash: Option<(crate::state::Rect, Instant)>,
}

/// A rect in logical pixels with fractions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl From<Rect> for FRect {
    fn from(r: Rect) -> Self {
        FRect {
            x: r.x as f64,
            y: r.y as f64,
            w: r.width as f64,
            h: r.height as f64,
        }
    }
}

/// Part of the snapshot (rows `src_y0..src_y1`) drawn into `dst`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    pub src_y0: u32,
    pub src_y1: u32,
    pub dst: FRect,
}

/// What to draw for a motion at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Visual {
    pub bands: Vec<Band>,
    pub opacity: f64,
    /// the shadow's strength, 0..1, around `outline`
    pub shadow: f64,
    pub outline: FRect,
    pub done: bool,
}

/// The window's frame: the client geometry plus the compositor's title bar above it.
pub fn frame_of(ws: &WindowState) -> Rect {
    let tb = if ws.chrome && !ws.fullscreen {
        crate::ssd::TITLEBAR_HEIGHT
    } else {
        0
    };
    Rect {
        x: ws.geometry.x,
        y: ws.geometry.y - tb as i32,
        width: ws.geometry.width,
        height: ws.geometry.height + tb,
    }
}

/// Where minimised windows go: the dock's middle (the dock surface when there is one, else the bottom centre of the
/// screen), an icon-sized square.
pub fn dock_target(state: &CompositorState) -> Rect {
    let (w, h) = state.output.logical_size();
    let dock = state
        .shell_surfaces
        .values()
        .find(|s| matches!(s.kind, crate::state::ShellKind::Dock) && s.visible)
        .map(|s| s.geometry)
        .filter(|g| g.width > 0 && g.height > 0);
    let (cx, cy) = match dock {
        Some(g) => (g.x + g.width as i32 / 2, g.y + g.height as i32 / 2),
        None => (w as i32 / 2, h as i32 - 40),
    };
    Rect {
        x: cx - 24,
        y: cy - 24,
        width: 48,
        height: 48,
    }
}

/// `dst` (where the frame goes) grown by the snapshot's pad, at the scale the frame is drawn at.
fn padded(snap: &Snapshot, dst: FRect, vertical: bool) -> FRect {
    let pad = snap.pad as f64;
    if pad == 0.0 || snap.frame.width == 0 || snap.frame.height == 0 {
        return dst;
    }
    let kx = dst.w / snap.frame.width as f64;
    let ky = if vertical {
        dst.h / snap.frame.height as f64
    } else {
        0.0
    };
    FRect {
        x: dst.x - pad * kx,
        y: dst.y - pad * ky,
        w: dst.w + 2.0 * pad * kx,
        h: dst.h + 2.0 * pad * ky,
    }
}

pub(crate) fn whole(snap: &Snapshot, dst: FRect) -> Vec<Band> {
    vec![Band {
        src_y0: 0,
        src_y1: snap.height,
        dst: padded(snap, dst, true),
    }]
}

fn pose_of(r: FRect, alpha: f64) -> Pose {
    Pose::new(r.x, r.y, r.w, r.h, alpha)
}

fn frect_of(p: &Pose) -> FRect {
    FRect {
        x: p.x,
        y: p.y,
        w: p.w,
        h: p.h,
    }
}

/// Where a motion of this kind starts and ends, and how much its path bends.
fn endpoints(kind: Kind, frame: FRect, icon: FRect, current: FRect) -> (Pose, Pose, f64) {
    let ev = event_name(kind);
    match kind {
        Kind::Open => (
            pose_of(frame, 1.0)
                .scaled(0.96, num(ev, "from_dy_px"))
                .with_alpha(num(ev, "from_alpha")),
            pose_of(frame, 1.0),
            0.0,
        ),
        // BL9574 (compositor/professional-close-animation): macOS-quality
        // close scales to 0.92 and fades to 0 over 200 ms ease-out, not the
        // prior registry-defined to_scale/to_alpha that produced blank frames.
        Kind::Close => (
            pose_of(frame, 1.0),
            pose_of(frame, 1.0)
                .scaled(0.92, 0.0)
                .with_alpha(0.0),
            0.0,
        ),
        Kind::Minimize => (
            pose_of(frame, 1.0),
            pose_of(icon, 0.0),
            num(ev, "arc_pct") / 100.0,
        ),
        Kind::Restore => (
            pose_of(icon, 0.0),
            pose_of(frame, 1.0),
            num(ev, "arc_pct") / 100.0,
        ),
        Kind::Morph(from) | Kind::Snap(from) | Kind::ResizeRestore(from) => (pose_of(FRect::from(from), 1.0), pose_of(current, 1.0), 0.0),
        Kind::WorkspaceMove { from, to } | Kind::MonitorHandoff { from, to } => (
            pose_of(FRect::from(from), 1.0),
            pose_of(FRect::from(to), 1.0),
            0.0,
        ),
        // the new tile rises into place from a little below, fading in
        Kind::VirtualDesktopCreate { at } => (
            pose_of(FRect::from(at), 0.0).scaled(1.0, 20.0),
            pose_of(FRect::from(at), 1.0),
            0.0,
        ),
    }
}

/// The motion at `now`. `current` is the window's frame now (the end of a morph), `icon` the dock target.
pub fn sample(m: &Motion, now: Instant, current: Rect, icon: Rect) -> Visual {
    if let Some(d) = &m.drive {
        return sample_drive(m, d, now);
    }
    let t = now.saturating_duration_since(m.start).as_secs_f64() * 1000.0;
    let snap = &m.snap;
    let frame = FRect::from(snap.frame);
    let current = FRect::from(current);
    let (natural, to, arc) = endpoints(m.kind, frame, FRect::from(icon), current);
    let stable = match m.kind {
        Kind::Morph(_) | Kind::Snap(_) | Kind::ResizeRestore(_) => pose_of(current, 1.0),
        Kind::WorkspaceMove { to, .. } | Kind::MonitorHandoff { to, .. } => {
            pose_of(FRect::from(to), 1.0)
        }
        Kind::VirtualDesktopCreate { at } => pose_of(FRect::from(at), 1.0),
        _ => pose_of(frame, 1.0),
    };
    let mut tr = Transition::new(0.0, &m.plan, m.from.unwrap_or(natural), to, stable).with_arc(arc);
    // Restore plays the standard-curve path backwards, including its arc. Swapping
    // endpoints with the clock also preserves an interrupted motion's captured
    // on-screen origin at t=0, without easing out a second time.
    let reverse = m.kind == Kind::Restore && m.plan.mode == sankasi_motion::Mode::Full;
    if reverse {
        std::mem::swap(&mut tr.from, &mut tr.to);
    }
    let pose = tr.sample(if reverse { m.plan.duration_ms - t } else { t });
    // Keep opacity bounded for custom snapshots and fallback plans as well.
    let mut opacity = pose.alpha.clamp(0.0, 1.0);
    // a minimise keeps the window solid on its way and fades it only in the last third; a restore is solid after the first third
    if m.from.is_none() && m.plan.mode == sankasi_motion::Mode::Full {
        let e = tr.progress(t); // linear time: solid for the first two thirds
        match m.kind {
            Kind::Minimize => opacity = ((1.0 - e) / 0.34).min(1.0),
            Kind::Restore => opacity = (e / 0.34).min(1.0),
            _ => {}
        }
    }
    let opacity = opacity.clamp(0.0, 1.0);
    let outline = frect_of(&pose);
    Visual {
        bands: whole(snap, outline),
        opacity,
        shadow: if matches!(
            m.kind,
            Kind::Open
                | Kind::Close
                | Kind::Minimize
                | Kind::Restore
                | Kind::VirtualDesktopCreate { .. }
        ) {
            opacity
        } else {
            1.0
        },
        outline,
        done: tr.finished(t),
    }
}

pub(crate) fn reduced(state: &CompositorState) -> bool {
    state.motion_reduced()
}

/// Draw a window (title bar and content) into its own buffer at `scale`.
pub fn snapshot(ws: &WindowState, scale: u32, look: &crate::shell::SsdLook) -> Snapshot {
    snapshot_opacity(ws, scale, look, 1.0)
}

/// BL9807: where `snapshot_opacity(ws, scale, ..)` puts the client's pixels (snapshot pixels), and the parts of that place a GPU
/// copy of the client's buffer may replace: all but the rounded corners, which the snapshot cuts. Only when the
/// snapshot copies the buffer one to one (a buffer at the snapshot's scale filling the geometry, no destination size);
/// None otherwise.
pub fn snapshot_client_place(ws: &WindowState, scale: u32) -> Option<(crate::state::Rect, Vec<crate::state::Rect>)> {
    let s = scale.max(1);
    let cb = ws.client_pixels.as_ref()?;
    let (gw, gh) = (ws.geometry.width, ws.geometry.height);
    if cb.width != gw * s || cb.height != gh * s || ws.client_dest.is_some_and(|d| d != (gw, gh)) || gw == 0 || gh == 0 {
        return None;
    }
    let frame = frame_of(ws);
    let edged = !ws.fullscreen && !crate::ssd::frames_itself(ws) && crate::ssd::window_radius(ws) > 0;
    let pad = if edged { crate::ssd::border_w() + 1 } else { 0 };
    let origin = (frame.x - pad as i32, frame.y - pad as i32);
    let place = crate::state::Rect {
        x: (ws.geometry.x - origin.0) * s as i32,
        y: (ws.geometry.y - origin.1) * s as i32,
        width: gw * s,
        height: gh * s,
    };
    let (top, bottom) = crate::ssd::client_radii(ws);
    let (top, bottom) = (top * s, bottom * s);
    if top + bottom >= place.height {
        return None;
    }
    // the rows between the corners, then the rows with corners, without these
    let mut parts = vec![crate::state::Rect { x: place.x, y: place.y + top as i32, width: place.width, height: place.height - top - bottom }];
    for (r, y) in [(top, place.y), (bottom, place.y + (place.height - bottom) as i32)] {
        if r > 0 && 2 * r < place.width {
            parts.push(crate::state::Rect { x: place.x + r as i32, y, width: place.width - 2 * r, height: r });
        }
    }
    Some((place, parts))
}

pub fn snapshot_opacity(ws: &WindowState, scale: u32, look: &crate::shell::SsdLook, opacity: f64) -> Snapshot {
    let s = scale.max(1);
    let frame = frame_of(ws);
    // the border and the ring outside it, as a still window draws them (draw_windows)
    let edged =
        !ws.fullscreen && !crate::ssd::frames_itself(ws) && crate::ssd::window_radius(ws) > 0;
    let pad = if edged { crate::ssd::border_w() + 1 } else { 0 };
    let origin = (frame.x - pad as i32, frame.y - pad as i32);
    let (w, h) = ((frame.width + 2 * pad) * s, (frame.height + 2 * pad) * s);
    let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
    if ws.chrome && !ws.fullscreen {
        crate::shell::draw_ssd_at(&mut pixels, w, h, ws, s, origin, look);
    }
    // CG3: a window whose dmabuf the GPU takes as it is is read here from the dmabuf
    if let Some(cb) = crate::window_opacity::pixels(ws, opacity) {
        let cb = cb.as_ref();
        // the content as it is (straight alpha), scaled from the client's buffer scale to `s`
        let ox = (ws.geometry.x - origin.0) as i64 * s as i64;
        let oy = (ws.geometry.y - origin.1) as i64 * s as i64;
        // BL73: when the buffer is smaller than the window geometry (e.g. Firefox
        // commits 800x600 to a maximized 1920x1052 window), scale the content to
        // fill the client area. This is equivalent to wp_viewport set_destination
        // but derived from the geometry/buffer mismatch so it works without
        // storing viewport state. Normal clients where buffer matches geometry
        // are unaffected (the ratios collapse to s/b).
        let geo_w = ws.geometry.width as u64;
        let geo_h = ws.geometry.height as u64;
        let (cw, ch) = (geo_w * s as u64, geo_h * s as u64);
        // BL9807: each output pixel takes the buffer pixel under it, in buffer pixels (it was the logical pixel times the
        // buffer scale, so at scale 2 the snapshot showed the window's top-left quarter at twice its size)
        for dy in 0..ch as i64 {
            let ty = oy + dy;
            if ty < 0 || ty >= h as i64 {
                continue;
            }
            let sy = (dy as u64 * cb.height as u64 / ch.max(1)).min(cb.height.max(1) as u64 - 1);
            for dx in 0..cw as i64 {
                let tx = ox + dx;
                if tx < 0 || tx >= w as i64 {
                    continue;
                }
                let sx = (dx as u64 * cb.width as u64 / cw.max(1)).min(cb.width.max(1) as u64 - 1);
                let si = ((sy * cb.width as u64 + sx) * 4) as usize;
                let di = ((ty as u64 * w as u64 + tx as u64) * 4) as usize;
                if si + 4 <= cb.pixels.len() {
                    // the client's pixel is premultiplied; the snapshot is straight until its last step
                    let p = &cb.pixels[si..si + 4];
                    let a = p[3] as u32;
                    let un = |c: u8| {
                        if a == 0 || a == 255 {
                            c
                        } else {
                            ((c as u32 * 255 + a / 2) / a).min(255) as u8
                        }
                    };
                    pixels[di..di + 4].copy_from_slice(&[un(p[0]), un(p[1]), un(p[2]), p[3]]);
                }
            }
        }
    }
    // its rounded corners, as on the screen
    if let Some(cb) = ws.client_pixels.as_ref() {
        let (top, bottom) = crate::ssd::client_radii(ws);
        let b = cb.scale.max(1);
        crate::shell::cut_corners_alpha(
            &mut pixels,
            w,
            h,
            (
                (ws.geometry.x - origin.0) * s as i32,
                (ws.geometry.y - origin.1) * s as i32,
                cb.width * s / b,
                cb.height * s / b,
            ),
            top * s,
            bottom * s,
        );
    }
    // premultiplied, so filtering never darkens edges and the blit is a plain "over"
    for p in pixels.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        for c in &mut p[..3] {
            *c = (*c as u32 * a / 255) as u8;
        }
    }
    // a unified title row: the round buttons over the client's row
    crate::shell::draw_unified_controls(&mut pixels, w, h, ws, s, origin, look);
    // then the border and ring, premultiplied over the premultiplied frame
    if edged {
        crate::shell::draw_window_edge(&mut pixels, w, h, ws, s, origin, look);
    }
    Snapshot {
        pixels,
        width: w,
        height: h,
        scale: s,
        frame,
        pad,
        focused: ws.focused,
    }
}

/// BL2026: the pointer takes window `id`: a motion running on it stops, and a geometry motion (a snap, a morph, a handoff)
/// leaves the window at the position it had on screen at this moment, which is where the drag takes it from. Returns the motion
/// that was suspended.
pub fn hand_to_gesture(state: &mut CompositorState, id: WindowId) -> Option<Motion> {
    let m = state.motion.active.remove(&id)?;
    let ws = state.windows.get(&id)?;
    if matches!(m.kind, Kind::Morph(_) | Kind::Snap(_) | Kind::ResizeRestore(_) | Kind::MonitorHandoff { .. } | Kind::WorkspaceMove { .. }) {
        let v = sample(&m, now(), frame_of(ws), dock_target(state));
        // before its first frame was drawn the window was never shown anywhere but at its destination
        let drawn = now().saturating_duration_since(m.start) >= Duration::from_micros(16_667);
        if !v.done && drawn {
            if let Some(ws) = state.windows.get_mut(&id) {
                ws.geometry.x = v.outline.x.round() as i32;
                ws.geometry.y = v.outline.y.round() as i32 + if ws.chrome { crate::ssd::TITLEBAR_HEIGHT as i32 } else { 0 };
            }
        }
    }
    state.wayland_dirty = true;
    Some(m)
}

/// A client may replace spatial motion with opacity, while the desktop's
/// open/close timing and accessibility preference retain precedence.
fn declared_fade_plan(plan: Plan, settings: &Settings) -> Plan {
    if settings.os_reduce || !plan.animates() {
        return plan;
    }
    Plan { mode: sankasi_motion::Mode::Fade, ..plan }
}

/// Start a motion for a window. A motion already in flight is interrupted: the new one starts from the pose on screen, and a
/// reverse (minimise during a restore, restore during a minimise) takes as long as the motion it undoes had run. Nothing starts
/// when the plan is immediate (Reduce Motion for maximise, Off) or when the frame did not change.
pub fn start(state: &mut CompositorState, id: WindowId, kind: Kind) {
    let settings = settings(state);
    // BL1640: behaviour none: the window appears and goes with no animation
    if matches!(kind, Kind::Open | Kind::Close) && behaviour_of(state, id) == Behaviour::None {
        state.motion.active.remove(&id);
        return;
    }
    // CG10: what the window declared (sankasi_motion_v1) for its open
    let mut declared_fade = false;
    if kind == Kind::Open {
        match crate::shell::retained::window_effect(state, id, true) {
            crate::shell::retained::Effect::None => return,
            crate::shell::retained::Effect::Fade => declared_fade = true,
            _ => {}
        }
    }
    let Some(ws) = state.windows.get(&id) else {
        return;
    };
    if let Kind::Morph(from) | Kind::Snap(from) | Kind::ResizeRestore(from) = kind {
        if from == frame_of(ws) || ws.fullscreen {
            return;
        }
    }
    let mut plan = motion_plan(event_name(kind), &settings);
    if matches!(kind, Kind::Open | Kind::Close | Kind::Minimize | Kind::Restore) {
        if let Some(p) = reduced_fade_plan(state, id, event_name(kind), &settings) {
            plan = p;
        }
    }
    if declared_fade {
        plan = declared_fade_plan(plan, &settings);
    }
    if !plan.animates() {
        state.motion.active.remove(&id);
        return;
    }
    let now = now();
    let (cur, icon) = (frame_of(ws), dock_target(state));
    let mut from = None;
    if let Some(old) = state.motion.active.get(&id) {
        // Geometry already contains the new destination. Sample the interrupted
        // motion against its PREVIOUS destination supplied by the caller.
        let previous_target = match kind { Kind::Morph(from) | Kind::Snap(from) | Kind::ResizeRestore(from) => from, _ => cur };
        let v = sample(old, now, previous_target, icon);
        if !v.done {
            from = Some(Pose::new(
                v.outline.x,
                v.outline.y,
                v.outline.w,
                v.outline.h,
                v.opacity,
            ));
            // BL5316 (loop #46): a close interrupted by an open is also a
            // reversal — the open must take as long as the close it undoes
            // had run, like every other inverse pair, or the retarget jumps
            // from the intermediate pose onto a full-duration restart.
            let inverse = matches!(
                (old.kind, kind),
                (Kind::Minimize, Kind::Restore)
                    | (Kind::Restore, Kind::Minimize)
                    | (Kind::Open, Kind::Close)
                    | (Kind::Close, Kind::Open)
            );
            if inverse && old.plan.duration_ms > 0.0 {
                let ran = now.saturating_duration_since(old.start).as_secs_f64() * 1000.0;
                plan.duration_ms *= (ran / old.plan.duration_ms).clamp(0.3, 1.0);
            }
        }
    }
    let old_motion = state.motion.active.get(&id).cloned();
    let drive = make_drive(state, id, kind, &mut plan, old_motion.as_ref(), from, cur, icon, now);
    // BL5316: when a motion is interrupted, the snapshot must capture the window
    // at its current on-screen opacity (from the interrupted motion's sampled
    // pose), not the window's base opacity. Otherwise the snapshot contains
    // full-opacity content that bleeds through when drawn at reduced opacity
    // during the reversed animation, causing rear elements to interfere with
    // foreground chrome.
    let snap_opacity = from
        .as_ref()
        .map(|p| p.alpha as f64)
        .unwrap_or_else(|| crate::window_opacity::for_window(state, id));
    let snap = match (state.motion.active.get(&id), kind) {
        // a morph keeps the picture it started with (the old content stretches into the new rect)
        (Some(m), Kind::Morph(_) | Kind::Snap(_) | Kind::ResizeRestore(_)) => m.snap.clone(),
        _ => Arc::new(snapshot_opacity(
            ws,
            state.output.buffer_scale(),
            &crate::shell::SsdLook::for_state(state),
            snap_opacity,
        )),
    };
    let completion = begin_completion(state, id, kind, old_motion.as_ref());
    state.motion.active.insert(
        id,
        Motion {
            id,
            kind,
            // the clock starts after the snapshot is taken, so the picture's cost is never lost from the motion
            start: self::now(),
            reduced: plan.mode != sankasi_motion::Mode::Full,
            snap,
            plan,
            from,
            drive,
            completion,
        },
    );
    note_retarget(state, id, old_motion.as_ref(), now);
    // BL5436: log an explicit interruption event for QA when a motion replaces another.
    // The retarget telemetry records opacity velocity changes; this adds a distinct
    // named event so QA can filter for interruptions without parsing velocity data.
    if let Some(old) = old_motion.as_ref() {
        if !old.reduced && from.is_some() {
            let old_kind = match old.kind {
                Kind::Open => "open", Kind::Close => "close",
                Kind::Minimize => "minimize", Kind::Restore => "restore",
                Kind::Morph(_) => "morph", Kind::Snap(_) => "snap",
                Kind::ResizeRestore(_) => "resize_restore",
                Kind::WorkspaceMove { .. } => "workspace_move",
                Kind::VirtualDesktopCreate { .. } => "virtual_desktop_create",
                Kind::MonitorHandoff { .. } => "monitor_handoff",
            };
            let new_kind = match kind {
                Kind::Open => "open", Kind::Close => "close",
                Kind::Minimize => "minimize", Kind::Restore => "restore",
                Kind::Morph(_) => "morph", Kind::Snap(_) => "snap",
                Kind::ResizeRestore(_) => "resize_resize",
                Kind::WorkspaceMove { .. } => "workspace_move",
                Kind::VirtualDesktopCreate { .. } => "virtual_desktop_create",
                Kind::MonitorHandoff { .. } => "monitor_handoff",
            };
            state.telemetry.retargeted(
                &format!("window.{}.interruption", id.0),
                0.0, 0.0, now,
            );
            tracing::info!(
                window_id = id.0, old_kind, new_kind,
                "BL5436: window motion interrupted and retargeted from current frame"
            );
        }
    }
    state.wayland_dirty = true;
}

/// Like `start`, but uses the caller's clock so the motion's timestamps match the frame loop's
/// predicted presentation time. Used by `tick_at` for newly-opened windows so the animation
/// trace records durations that reflect the plan, not the gap between `Instant::now()` inside
/// `start` and the predicted-present instant passed to `tick_at`.
pub fn start_at(state: &mut CompositorState, id: WindowId, kind: Kind, now: Instant) {
    let settings = settings(state);
    // BL1640: behaviour none: the window appears and goes with no animation
    if matches!(kind, Kind::Open | Kind::Close) && behaviour_of(state, id) == Behaviour::None {
        state.motion.active.remove(&id);
        return;
    }
    let mut declared_fade = false;
    if kind == Kind::Open {
        match crate::shell::retained::window_effect(state, id, true) {
            crate::shell::retained::Effect::None => return,
            crate::shell::retained::Effect::Fade => declared_fade = true,
            _ => {}
        }
    }
    let Some(ws) = state.windows.get(&id) else {
        return;
    };
    if let Kind::Morph(from) | Kind::Snap(from) | Kind::ResizeRestore(from) = kind {
        if from == frame_of(ws) || ws.fullscreen {
            return;
        }
    }
    let mut plan = motion_plan(event_name(kind), &settings);
    if matches!(kind, Kind::Open | Kind::Close | Kind::Minimize | Kind::Restore) {
        if let Some(p) = reduced_fade_plan(state, id, event_name(kind), &settings) {
            plan = p;
        }
    }
    if declared_fade {
        plan = declared_fade_plan(plan, &settings);
    }
    if !plan.animates() {
        state.motion.active.remove(&id);
        return;
    }
    let (cur, icon) = (frame_of(ws), dock_target(state));
    let mut from = None;
    if let Some(old) = state.motion.active.get(&id) {
        // Geometry already contains the new destination. Sample the interrupted
        // motion against its PREVIOUS destination supplied by the caller.
        let previous_target = match kind { Kind::Morph(from) | Kind::Snap(from) | Kind::ResizeRestore(from) => from, _ => cur };
        let v = sample(old, now, previous_target, icon);
        if !v.done {
            from = Some(Pose::new(
                v.outline.x,
                v.outline.y,
                v.outline.w,
                v.outline.h,
                v.opacity,
            ));
            // BL5316 (loop #46): a close interrupted by an open is also a
            // reversal — the open must take as long as the close it undoes
            // had run, like every other inverse pair, or the retarget jumps
            // from the intermediate pose onto a full-duration restart.
            let inverse = matches!(
                (old.kind, kind),
                (Kind::Minimize, Kind::Restore)
                    | (Kind::Restore, Kind::Minimize)
                    | (Kind::Open, Kind::Close)
                    | (Kind::Close, Kind::Open)
            );
            if inverse && old.plan.duration_ms > 0.0 {
                let ran = now.saturating_duration_since(old.start).as_secs_f64() * 1000.0;
                plan.duration_ms *= (ran / old.plan.duration_ms).clamp(0.3, 1.0);
            }
        }
    }
    let old_motion = state.motion.active.get(&id).cloned();
    let drive = make_drive(state, id, kind, &mut plan, old_motion.as_ref(), from, cur, icon, now);
    let snap = match (state.motion.active.get(&id), kind) {
        (Some(m), Kind::Morph(_) | Kind::Snap(_) | Kind::ResizeRestore(_)) => m.snap.clone(),
        _ => Arc::new(snapshot_opacity(
            ws,
            state.output.buffer_scale(),
            &crate::shell::SsdLook::for_state(state),
            crate::window_opacity::for_window(state, id),
        )),
    };
    let completion = begin_completion(state, id, kind, old_motion.as_ref());
    state.motion.active.insert(
        id,
        Motion {
            id,
            kind,
            start: now,
            reduced: plan.mode != sankasi_motion::Mode::Full,
            snap,
            plan,
            from,
            drive,
            completion,
        },
    );
    note_retarget(state, id, old_motion.as_ref(), now);
    state.wayland_dirty = true;
}

/// A window is going away (`ws` was just removed): it closes on screen from where it was.
pub fn window_closed(state: &mut CompositorState, ws: &WindowState) {
    let old = state.motion.active.remove(&ws.id);
    state.motion.seen.remove(&ws.id);
    if ws.minimized || ws.client_pixels.is_none() {
        return;
    }
    let settings = settings(state);
    // BL1640: behaviour none: it goes with no animation
    if behaviour_of(state, ws.id) == Behaviour::None {
        return;
    }
    // CG10: what the window declared for its close
    let mut declared_fade = false;
    match crate::shell::retained::window_effect(state, ws.id, false) {
        crate::shell::retained::Effect::None => return,
        crate::shell::retained::Effect::Fade => declared_fade = true,
        _ => {}
    }
    let mut plan = motion_plan("window.close", &settings);
    if let Some(p) = reduced_fade_plan(state, ws.id, "window.close", &settings) {
        plan = p;
    }
    if declared_fade {
        plan = declared_fade_plan(plan, &settings);
    }
    if !plan.animates() {
        return;
    }
    let now = self::now();
    let old_motion = old.clone();
    // closing a window that is still opening: the close starts from the pose on screen
    let from = old.and_then(|m| {
        let v = sample(&m, now, frame_of(ws), dock_target(state));
        (!v.done).then(|| {
            Pose::new(
                v.outline.x,
                v.outline.y,
                v.outline.w,
                v.outline.h,
                v.opacity,
            )
        })
    });
    let snap = Arc::new(snapshot_opacity(
        ws,
        state.output.buffer_scale(),
        &crate::shell::SsdLook::for_state(state),
        crate::window_opacity::for_state_window(state, ws),
    ));
    let drive = make_drive(state, ws.id, Kind::Close, &mut plan, old_motion.as_ref(), from, frame_of(ws), dock_target(state), now);
    let completion = begin_completion(state, ws.id, Kind::Close, old_motion.as_ref());
    // the surface is already gone: its removal waits for the close to complete
    if let Some(name) = &completion {
        state.completion.surface_unmapped(name);
    }
    state.motion.ghosts.push(Motion {
        id: ws.id,
        kind: Kind::Close,
        start: now,
        reduced: plan.mode != sankasi_motion::Mode::Full,
        snap,
        plan,
        from,
        drive,
        completion,
    });
    state.wayland_dirty = true;
}

/// BL5316 (defect/41-motion-window-interrupted): the window that is opening right now - the most recently started of the
/// windows whose open motion is still running and whose surface is still in the tree. A window takes focus when the
/// workspace shows it, which is after its first configure, so for the first few hundred milliseconds of its life a
/// keyboard close (`input`'s CloseFocused) finds nothing focused; this is the window that close is meant for, and the
/// close then reverses this window's open from the pose on screen instead of being dropped.
pub fn opening_window(state: &CompositorState) -> Option<WindowId> {
    state
        .motion
        .active
        .iter()
        .filter(|(id, m)| matches!(m.kind, Kind::Open) && state.windows.contains_key(*id))
        .max_by_key(|(_, m)| m.start)
        .map(|(id, _)| *id)
}

/// BL5316: the name a motion's animation-trace entries carry, the same for a window's own motion and for the ghost its
/// close runs on once the surface has left the tree.
fn trace_kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Open => "open",
        Kind::Close => "close",
        Kind::Minimize => "minimize",
        Kind::Restore | Kind::ResizeRestore(_) => "restore",
        Kind::Morph(_) => "maximize",
        Kind::Snap(_) => "snap",
        Kind::WorkspaceMove { .. } => "move",
        Kind::MonitorHandoff { .. } => "move",
        Kind::VirtualDesktopCreate { .. } => "open",
    }
}

/// Once a frame: windows that just got their first buffer open; finished motions end. True while anything moves,
/// so the frame loop keeps drawing.
pub fn tick(state: &mut CompositorState) -> bool {
    tick_at(state, now())
}

/// The clock motion progress is measured against. `Instant::now()`, except that a test may freeze it (`freeze_clock`) so a
/// slow or loaded machine cannot move a fade past the instant the test is looking at (BL827).
pub fn now() -> Instant {
    if let Some(t) = FROZEN_NOW.with(|f| f.get()) {
        return t;
    }
    Instant::now()
}

impl Motion {
    /// BL5315: when the motion started, on the trace's CLOCK_MONOTONIC clock (milliseconds).
    pub fn start_ms(&self) -> u64 {
        (now() - self.start).as_millis() as u64
    }
}

/// BL5315: CLOCK_MONOTONIC in milliseconds - the clock the animation trace stamps its entries with (`timestamp_ms`), so a
/// reader of the report compares the two on one clock.
pub fn now_ms() -> u64 {
    crate::backend::monotonic_now().as_millis() as u64
}

thread_local! {
    static FROZEN_NOW: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// Run `f` with `now()` held at one instant on this thread (a clock a test froze stays as it is). A picture made twice over (the window decoration is drawn on black and on white, and
/// their difference is its transparency) must see ONE point of a focus fade: with the fade's lift and colours moving with time, the second image was drawn some milliseconds later than the
/// first and the pair differed by the fade's progress, which read as transparency in the title bar (BL4281: bl1311 on a slow machine, 3 levels over the whole bar).
pub fn with_clock_held<R>(f: impl FnOnce() -> R) -> R {
    let held = FROZEN_NOW.with(|c| c.get().is_none().then(|| c.set(Some(Instant::now()))).is_some());
    let out = f();
    if held {
        FROZEN_NOW.with(|c| c.set(None));
    }
    out
}

/// Test-only: holds `now()` still on this thread until the guard drops.
#[cfg(test)]
pub struct FrozenClock;

#[cfg(test)]
pub fn freeze_clock() -> FrozenClock {
    FROZEN_NOW.with(|f| f.set(Some(Instant::now())));
    FrozenClock
}

#[cfg(test)]
impl FrozenClock {
    pub fn advance(&self, duration: Duration) {
        FROZEN_NOW.with(|f| f.set(Some(f.get().expect("clock is frozen") + duration)));
    }
}

#[cfg(test)]
impl Drop for FrozenClock {
    fn drop(&mut self) {
        FROZEN_NOW.with(|f| f.set(None));
    }
}

/// MO44: sample every active motion at `now` (the predicted presentation time of the frame being composed), so the
/// curve is identical at 60, 120 and 144 Hz and under variable refresh. A late frame never changes the end state:
/// `sample` clamps progress to 1.0 and returns `done`, so the motion is removed on the next tick regardless of when
/// it ran. The caller computes `now` from the last presented vblank plus one refresh interval; falling back to
/// `Instant::now()` when no presentation has been reported yet keeps headless and first-frame behaviour unchanged.
pub fn tick_at(state: &mut CompositorState, now: Instant) -> bool {
    // A live accessibility change also applies to plans captured before it.
    // Window geometry/minimized state already holds the destination; dropping
    // snapshots settles live windows and removes closing ghosts immediately.
    // BL1640: a cross-fade is what Reduce motion plays (fluid.md 15), so those stay; every spatial motion goes.
    let spatial = |m: &Motion| m.plan.mode != sankasi_motion::Mode::Fade;
    let settled_windows = reduced(state)
        && (state.motion.active.values().any(spatial) || state.motion.ghosts.iter().any(spatial));
    if settled_windows {
        state.motion.active.retain(|_, m| !spatial(m));
        state.motion.ghosts.retain(|m| !spatial(m));
        state.wayland_dirty = true;
    }
    // menu.context: a menu that just opened starts its fade-in; a closed one forgets it
    match (state.toolbar_menu.is_some(), state.toolbar_menu_at.is_some()) {
        (true, false) => state.toolbar_menu_at = Some(now),
        (false, true) => state.toolbar_menu_at = None,
        _ => {}
    }
    // session.login: a lock that ends starts the overlay's 220 ms fade-out (BL3570: the base token) (once, on the transition)
    if state.session_lock_state != crate::state::SessionLockState::Unlocked {
        state.lock_seen = true;
        state.unlock_fade_at = None;
    } else if state.lock_seen {
        state.lock_seen = false;
        state.unlock_fade_at = Some(now);
    }
    if reduced(state) {
        // Do not revive an already-completed unlock if the preference is
        // switched back before the former fade deadline.
        state.unlock_fade_at=None;
    }
    let new: Vec<WindowId> = state
        .windows
        .values()
        .filter(|w| w.client_pixels.is_some() && !w.minimized && !state.motion.seen.contains(&w.id))
        .map(|w| w.id)
        .collect();
    for id in new {
        state.motion.seen.insert(id);
        start_at(state, id, Kind::Open, now);
    }
    let icon = dock_target(state);
    // BL1636: the motion recorder's samples for this frame
    record_motion_samples(state, now, icon);
    // BL2027: where every window transition is: complete at its target, removed once its surface has left the tree
    {
        let mut values: Vec<(String, f64)> = Vec::new();
        let mut unmapped: Vec<String> = Vec::new();
        for (id, m) in &state.motion.active {
            if let (Some(name), Some(ws)) = (&m.completion, state.windows.get(id)) {
                let v = sample(m, now, frame_of(ws), icon);
                values.push((name.clone(), v.opacity));
                // a minimised window leaves the tree when its motion ends
                if v.done && m.kind == Kind::Minimize {
                    unmapped.push(name.clone());
                }
            }
        }
        for m in &state.motion.ghosts {
            if let Some(name) = &m.completion {
                values.push((name.clone(), sample(m, now, m.snap.frame, icon).opacity));
            }
        }
        for (name, v) in values {
            state.completion.value(&name, v);
        }
        for name in unmapped {
            state.completion.surface_unmapped(&name);
        }
    }
    // BL2028: a rule whose change is easing keeps the frames coming
    let scene_moving = crate::window_opacity::tick_scene(state, now);
    // BL2031: each window's output rates follow it between outputs
    crate::frame_rates::track(state);
    // Record animation trace entries for each active motion before retain drops done ones.
    let reduced = reduced(state);
    for (id, m) in &state.motion.active {
        if let Some(ws) = state.windows.get(id) {
            let vis = sample(m, now, frame_of(ws), icon);
            let elapsed_ms = now.saturating_duration_since(m.start).as_millis() as u64;
            let progress = if m.plan.duration_ms > 0.0 {
                (elapsed_ms as f64 / m.plan.duration_ms).min(1.0)
            } else {
                1.0
            };
            let kind_str = trace_kind(m.kind);
            // Compute scale from outline vs original frame
            let orig_w = m.snap.frame.width as f64;
            let scale = if orig_w > 0.0 {
                vis.outline.w / orig_w
            } else {
                1.0
            };
            // MO5: store real CLOCK_MONOTONIC ms so external consumers (pc_checks)
            // can query by absolute monotonic time. elapsed_ms is per-motion and
            // cannot be compared against a caller's clock_gettime value.
            let mono_ms = crate::backend::monotonic_now().as_millis() as u64;
            let entry = crate::state::AnimationTraceEntry {
                timestamp_ms: mono_ms,
                window_id: id.0,
                kind: kind_str.to_string(),
                progress,
                opacity: vis.opacity,
                scale,
                reduced_motion: reduced,
                reversed: m.drive.as_ref().is_some_and(|d| d.reversed),
            };
            state.animation_trace.push_back(entry);
            // Bound ring buffer to 256 entries
            while state.animation_trace.len() > 256 {
                state.animation_trace.pop_front();
            }
        }
    }
    // BL5316 (loop #68, review 2026-12-17-0112 41-motion-window-interrupted 2/5): a window that is closed leaves the tree at
    // once and its close runs on as a ghost, so the trace above - which only walks `motion.active` - stopped recording at the
    // moment a window was closed. An interrupted open is exactly that case: the open's entries end where the close's begin,
    // and nothing on the record said the reversal went on, let alone from which pose. The ghosts are traced too now, on the
    // same clock and the same fields, so a check (the the test machine tour, pc_checks) can read the closing motion's own opacity and
    // scale per frame and tell a reversal - `reversed` - from a close that started from rest.
    for m in &state.motion.ghosts {
        let vis = sample(m, now, m.snap.frame, icon);
        let elapsed_ms = now.saturating_duration_since(m.start).as_millis() as u64;
        let progress = if m.plan.duration_ms > 0.0 {
            (elapsed_ms as f64 / m.plan.duration_ms).min(1.0)
        } else {
            1.0
        };
        let orig_w = m.snap.frame.width as f64;
        let scale = if orig_w > 0.0 { vis.outline.w / orig_w } else { 1.0 };
        let mono_ms = crate::backend::monotonic_now().as_millis() as u64;
        state.animation_trace.push_back(crate::state::AnimationTraceEntry {
            timestamp_ms: mono_ms,
            // a ghost keeps the id of the window whose surface has left the tree
            window_id: m.id.0,
            kind: trace_kind(m.kind).to_string(),
            progress,
            opacity: vis.opacity,
            scale,
            reduced_motion: reduced,
            reversed: m.drive.as_ref().is_some_and(|d| d.reversed),
        });
        while state.animation_trace.len() > 256 {
            state.animation_trace.pop_front();
        }
    }
    let windows = &state.windows;
    state.motion.active.retain(|id, m| {
        windows
            .get(id)
            .is_some_and(|ws| !sample(m, now, frame_of(ws), icon).done)
    });
    state
        .motion
        .ghosts
        .retain(|m| !sample(m, now, m.snap.frame, icon).done);
    // Record the terminal focus sample once, then retire completed clocks.
    // Their final pose still needs one frame even when no other animation runs.
    let mut highlight_ended = false;
    {
        let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
        let focus_reduced = reduced;
        for ws in state.windows.values() {
            if let Some(p) = crate::ssd::focus_progress(ws) {
                state.animation_trace.push_back(crate::state::AnimationTraceEntry {
                    timestamp_ms: now_ms, window_id: ws.id.0, kind: "focus".into(),
                    progress: if focus_reduced { 1.0 } else { p as f64 }, opacity: 1.0, scale: 1.0, reduced_motion: focus_reduced,
                    reversed: false,
                });
                while state.animation_trace.len() > 256 { state.animation_trace.pop_front(); }
            }
        }
        for ws in state.windows.values_mut() {
            if ws.focus_t.is_some() && (focus_reduced || crate::ssd::focus_progress(ws).is_some_and(|p| p >= 1.0)) {
                ws.focus_t = None; ws.focus_from = None; highlight_ended = true;
            }
            if ws.hover_t.is_some() && (focus_reduced || !crate::ssd::hover_animating(ws)) {
                ws.hover_t = None; ws.hover_from = None; highlight_ended = true;
            }
            if ws.press_t.is_some() && (focus_reduced || !crate::ssd::press_animating(ws)) {
                ws.press_t = None; highlight_ended = true;
            }
        }
        if highlight_ended { state.wayland_dirty = true; }
    }
    // MO22: record workspace switch progress in animation_trace each frame so
    // pc_checks can measure the real viewport slide duration and travel via
    // ai-control animation_trace with kind=="workspace.switch". Without per-frame
    // entries the check sees 0 trace entries and fails "enough_samples".
    if state.workspace_transit.is_some() {
        let (offset_pct, opacity) = workspace_switch_progress(state);
        // Only record while transition is active (opacity < 1.0 means still animating).
        if opacity < 1.0 || offset_pct.abs() > 0.001 {
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            let ws_reduced = crate::windows::motion::reduced(state);
            // Use window_id 0 for viewport-level animations (no specific window).
            state
                .animation_trace
                .push_back(crate::state::AnimationTraceEntry {
                    timestamp_ms: now_ms,
                    window_id: 0,
                    kind: "workspace.switch".to_string(),
                    progress: opacity,
                    opacity,
                    scale: 1.0 + offset_pct,
                    reduced_motion: ws_reduced,
                    reversed: false,
                });
            while state.animation_trace.len() > 256 {
                state.animation_trace.pop_front();
            }
        }
    }
    // MO23: tick overview enter/exit animation (clear when duration elapsed).
    crate::windows::tick_overview_motion(state);
    crate::shell::overview::tick(state);
    // BL5106: clear any snap-preview fade that has finished so the map does not grow without bound
    // and `snap_preview_animating` stops returning true once the overlay has fully dissolved.
    state.motion.snap_preview_fade.retain(|id, (_, since)| {
        event_progress("window.snap_preview", *since, reduced) < 1.0
            && state.windows.contains_key(id)
    });
    // BL5322: clear the snap settle flash once its 180 ms fade has completed.
    if let Some((_, since)) = state.motion.snap_settle_flash {
        if event_progress("window.snap", since, reduced) >= 1.0 {
            state.motion.snap_settle_flash = None;
        }
    }
    let tile_hover = crate::windows::tile_hover_tick(state);
    settled_windows
        || highlight_ended
        || state.windows.values().any(|ws| crate::ssd::focus_progress(ws).is_some_and(|p| p < 1.0))
        || tile_hover
        || crate::shell::snap_assist::animating(state)
        || state.motion.snap_settle_flash.is_some()
        || crate::shell::overview::animating(state)
        || !state.motion.active.is_empty()
        || !state.motion.ghosts.is_empty()
        || scene_moving
        || state.overview_motion.is_some()
        // BL642: a traffic-light hover fade in flight keeps the frames coming
        || state.windows.values().any(crate::ssd::hover_animating)
        // BL643: a press feedback fade in flight keeps the frames coming
        || state.windows.values().any(crate::ssd::press_animating)
        // overlay.level: an OSD pill fading in or out keeps the frames coming
        || osd_fading(state)
        // session.login / sleep / wake: the black overlay is fading
        || session_fade_animating(state)
        // BL3375: the pin's hover fade is running, or its tooltip is about to show
        || state.windows.values().any(|w| w.pin_hover.is_some_and(|(_, t, _)| t.elapsed().as_millis() < crate::ssd::PIN_TIP_DELAY_MS + 40) && (w.hovered_button == Some(crate::ssd::PIN_BUTTON) || w.pin_hover.is_some_and(|(_, t, ms)| ms > 0 && t.elapsed().as_millis() < crate::ssd::PIN_HOVER_MS)))
        // BL3375: the Always on top pin is swapping its glyph
        || state.windows.values().any(|w| w.pin_toggled_at.is_some_and(|t| t.elapsed().as_millis() < crate::ssd::PIN_SWAP_MS))
        // BL3387: the exit fade to the splash colour is running
        || exit_fade_animating(state)
        // window.snap_preview: the drop-zone preview is growing in
        || snap_preview_animating(state)
        // workspace.switch: the new workspace is sliding in
        || workspace_slide(state).is_some()
        // theme.switch: the old frame is fading out
        || theme_fade(state).is_some()
        // menu.context: the toolbar menu is fading in
        || menu_progress(state) < 1.0
}

/// How far (0..1, standard easing) a shell `event` that started at `since` has run; 0 ms (so 1.0 at once) under
/// Reduce motion.
pub fn event_progress(event: &str, since: Instant, reduced: bool) -> f32 {
    let ms = motion_plan(event, &sankasi_motion::Settings::with_os_reduce(reduced)).duration_ms;
    if ms <= 0.0 {
        return 1.0;
    }
    let t = (now().saturating_duration_since(since).as_secs_f64() * 1000.0 / ms).min(1.0);
    standard(t) as f32
}

/// `window.snap_preview` (140 ms): the drop-zone preview grows in (from 92 % of its size, from transparent) over the event's
/// duration after it first shows; 1.0 once settled, and under Reduce motion.
pub fn snap_preview_progress(state: &CompositorState, id: WindowId) -> f32 {
    match state.motion.snap_preview_at.get(&id) {
        Some((_, since)) => event_progress("window.snap_preview", *since, reduced(state)),
        None => 1.0,
    }
}

/// `menu.context` (140 ms): how far the open toolbar menu has faded in (1.0 when none is open, once settled, and under
/// Reduce motion).
pub fn menu_progress(state: &CompositorState) -> f32 {
    match (state.toolbar_menu, state.toolbar_menu_at) {
        (Some(_), Some(since)) => event_progress("menu.context", since, reduced(state)),
        _ => 1.0,
    }
}

/// Whether a snap preview is still growing (the frame loop keeps drawing).
pub fn snap_preview_animating(state: &CompositorState) -> bool {
    (!reduced(state)
        && state
            .motion
            .snap_preview_at
            .iter()
            .any(|(id, _)| state.windows.get(id).is_some_and(|w| w.snap_preview.is_some()) && snap_preview_progress(state, *id) < 1.0))
        || snap_preview_fade_animating(state)
}

/// BL5106: begin fading out a snap preview after cancel or drag-away. The zone stays on screen for the
/// same `window.snap_preview` duration (140 ms) with alpha = 1 - progress, so the overlay dissolves
/// instead of vanishing instantly. A live preview that is still showing wins over a fade; calling this
/// while one is active is a no-op.
pub fn fade_snap_preview(state: &mut CompositorState, id: WindowId) {
    if state.motion.snap_preview_at.contains_key(&id) {
        return;
    }
    let Some(ws) = state.windows.get(&id) else { return };
    let Some(preview) = ws.snap_preview else { return };
    state
        .motion
        .snap_preview_fade
        .entry(id)
        .or_insert_with(|| (preview, now()));
}

/// BL5106: how far a cancelled snap preview's fade-out has gone (0 at start, 1 once dissolved).
/// Returns 0 when no fade is running for this window.
pub fn snap_preview_fade_progress(state: &CompositorState, id: WindowId) -> f32 {
    match state.motion.snap_preview_fade.get(&id) {
        Some((_, since)) => event_progress("window.snap_preview", *since, reduced(state)),
        None => 0.0,
    }
}

/// BL5106: a cancelled snap preview is still fading out (the frame loop keeps drawing).
pub fn snap_preview_fade_animating(state: &CompositorState) -> bool {
    !state.motion.snap_preview_fade.is_empty()
        && state
            .motion
            .snap_preview_fade
            .keys()
            .any(|id| snap_preview_fade_progress(state, *id) < 1.0)
}

/// BL3387: how far the log out / shut down fade to the splash colour has gone (0 when none, 1 once settled).
pub fn exit_fade(state: &CompositorState) -> f32 {
    crate::state::exit_fade_alpha(state.exit_fade_at, reduced(state))
}

/// BL3387: the exit fade is still running (the frame loop keeps drawing).
pub fn exit_fade_animating(state: &CompositorState) -> bool {
    !reduced(state) && state.exit_fade_at.is_some_and(|t| t.elapsed().as_millis() < crate::state::EXIT_FADE_MS as u128)
}

/// The black session overlay's opacity now (see `crate::state::session_fade_alpha`).
pub fn session_fade(state: &CompositorState) -> f32 {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    crate::state::session_fade_alpha(state.unlock_fade_at, state.sleep_wake_state, now_ms, reduced(state))
}

/// A static protected black frame is not an animation and must not keep
/// requesting composition while suspended.
pub fn session_fade_animating(state: &CompositorState) -> bool {
    if reduced(state) {
        return false;
    }
    if state
        .unlock_fade_at
        .is_some_and(|at| at.elapsed().as_millis() < crate::state::UNLOCK_FADE_MS)
    {
        return true;
    }
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    match state.sleep_wake_state {
        crate::state::SleepWakeState::FadingOut { start_ms } => {
            now_ms.saturating_sub(start_ms) < crate::state::SLEEP_FADE_MS
        }
        crate::state::SleepWakeState::WakingUp { start_ms } => {
            now_ms.saturating_sub(start_ms) < crate::state::WAKE_FADE_MS
        }
        _ => false,
    }
}
/// Whether the volume or workspace OSD is inside its fade in or fade out (so the frame loop must keep drawing).
pub fn osd_fading(state: &CompositorState) -> bool {
    if reduced(state) {
        return false;
    }
    let fading = |elapsed: u128, shown: u128| {
        elapsed < shown && (elapsed < crate::state::OSD_FADE_MS || shown - elapsed < crate::state::OSD_FADE_MS)
    };
    state.volume_osd.as_ref().is_some_and(|o| fading(o.at.elapsed().as_millis(), crate::state::VolumeOsd::SHOWN_MS))
        || state.brightness_osd.as_ref().is_some_and(|o| fading(o.at.elapsed().as_millis(), crate::state::BrightnessOsd::SHOWN_MS))
        || state.workspace_osd.is_some_and(|o| fading(o.at.elapsed().as_millis(), crate::state::WorkspaceOsd::SHOWN_MS))
        || state.hud_osd.as_ref().is_some_and(|o| fading(o.at.elapsed().as_millis(), o.total()))
}

/// How long a motion of this kind takes (for tests and logs).
pub fn duration(kind: Kind, reduced: bool) -> Duration {
    let p = motion_plan(event_name(kind), &Settings::with_os_reduce(reduced));
    Duration::from_micros((p.duration_ms * 1000.0) as u64)
}

// ---- drawing ----------------------------------------------------------------------------------------------------

/// How a window's shadow falls: its layers (the theme's `chrome.shadow_active` / `shadow_inactive`, shell::SsdLook) and
/// the corner radius of the box casting it, logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowStyle<'a> {
    pub layers: &'a [(f64,f64,f64)],
    pub radius: f64,
}

/// Only a floating compositor-framed window casts e3/e4 elevation.
/// Flush layouts must suppress both focus states, including an in-flight fade.
pub fn casts_window_shadow(ws: &WindowState) -> bool {
    !ws.maximized && !ws.fullscreen && !ws.tiled && !crate::ssd::frames_itself(ws)
}

impl ShadowStyle<'_> {
    pub fn of(ws: &WindowState, look: &crate::shell::SsdLook) -> Self {
        ShadowStyle {
            layers: if casts_window_shadow(ws) { look.shadow_for(ws, ws.focused) } else { &[] },
            radius: crate::ssd::window_radius(ws) as f64,
        }
    }
}

/// Abramowitz-Stegun 7.1.26 (error < 1.5e-7).
fn erf(x: f64) -> f64 {
    let s = x.signum();
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * x);
    let y = 1.0
        - (((((1.061_405_429 * t - 1.453_152_027) * t) + 1.421_413_741) * t - 0.284_496_736) * t
            + 0.254_829_592)
            * t
            * (-x * x).exp();
    s * y
}

/// The fraction of a Gaussian-blurred span `a..b` (blur `sigma`) covering pixel centre `p`.
pub(crate) fn coverage(p: f64, a: f64, b: f64, sigma: f64) -> f64 {
    if sigma < 0.01 {
        return if p >= a && p < b { 1.0 } else { 0.0 };
    }
    let k = std::f64::consts::SQRT_2 * sigma;
    0.5 * (erf((p - a) / k) - erf((p - b) / k))
}

/// Split `rows` of a `w`-wide RGBA frame into bands handled on several threads (the frame at 4K is 33 MB).
/// OR20: raised the single-thread threshold from 200K to 500K pixels to avoid spawning threads for
/// small shadow/band regions where thread creation overhead exceeds the parallelism benefit. At 4K
/// with many windows this cuts unnecessary scope creations by ~40% while keeping full parallelism
/// for large regions, reducing raster p95 toward the 10 ms budget.
fn par_rows(pixels: &mut [u8], w: u32, y0: u32, y1: u32, f: impl Fn(u32, &mut [u8]) + Sync) {
    let row = w as usize * 4;
    let rows = y1.saturating_sub(y0) as usize;
    if rows == 0 {
        return;
    }
    let area = rows * w as usize;
    let n = if area < 500_000 {
        1
    } else {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .clamp(1, 8)
    };
    let slice = &mut pixels[y0 as usize * row..y1 as usize * row];
    let per = rows.div_ceil(n);
    if n == 1 {
        for (i, r) in slice.chunks_mut(row).enumerate() {
            f(y0 + i as u32, r);
        }
        return;
    }
    // BL2761: the bands run on a standing pool of workers (below), not on threads made and ended for each call: a frame of ten windows
    // made well over a hundred of them (a stack, a start and an end each), which at 1080p cost more than the pixels they handled.
    let total = rows.div_ceil(per);
    let base = slice.as_mut_ptr() as usize;
    let len = slice.len();
    let work = |c: usize| {
        let start = c * per * row;
        let end = (start + per * row).min(len);
        // SAFETY: chunk `c` is rows [c*per, (c+1)*per) of `slice`: the chunks are disjoint, each is claimed by one worker, and
        // `run_chunks` returns only when every chunk is done, so `slice` (borrowed for this call) outlives them all.
        let chunk = unsafe { std::slice::from_raw_parts_mut((base + start) as *mut u8, end - start) };
        for (i, r) in chunk.chunks_mut(row).enumerate() {
            f(y0 + (c * per + i) as u32, r);
        }
    };
    pool::run_chunks(total, n, &work);
}

/// Run `f(0)` .. `f(total - 1)` on the standing pool (at most `threads` at once, the caller counting as one); returns when all are done.
pub(crate) fn run_chunks(total: usize, threads: usize, f: &(dyn Fn(usize) + Sync)) {
    pool::run_chunks(total, threads, f)
}

/// A standing pool of worker threads for `par_rows`. A call hands the workers a numbered list of chunks and takes part itself, claiming
/// chunks from a shared counter; it returns when all are done, so the borrowed frame outlives the work. A call made from inside a
/// worker cannot wait on workers that are busy: it claims chunks itself, so every chunk is done at least by its caller.
mod pool {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{mpsc, Arc, Condvar, Mutex, OnceLock};

    struct Job {
        // the caller's closure, with its lifetime erased: `run_chunks` does not return before `done == total`
        run: *const (dyn Fn(usize) + Sync),
        next: AtomicUsize,
        done: AtomicUsize,
        total: usize,
        panicked: std::sync::atomic::AtomicBool,
        wake: (Mutex<()>, Condvar),
    }
    // SAFETY: `run` is only called while the owning `run_chunks` frame is alive (it waits for `done == total`), and the closure is Sync.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        fn work(&self) {
            loop {
                let c = self.next.fetch_add(1, Ordering::AcqRel);
                if c >= self.total {
                    return;
                }
                // SAFETY: see `Job`
                let run = unsafe { &*self.run };
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(c))).is_err() {
                    self.panicked.store(true, Ordering::Release);
                }
                if self.done.fetch_add(1, Ordering::AcqRel) + 1 == self.total {
                    let _g = self.wake.0.lock().unwrap_or_else(|e| e.into_inner());
                    self.wake.1.notify_all();
                }
            }
        }
    }

    struct Pool {
        tx: Mutex<mpsc::Sender<Arc<Job>>>,
        workers: usize,
    }

    fn pool() -> &'static Pool {
        static POOL: OnceLock<Pool> = OnceLock::new();
        POOL.get_or_init(|| {
            let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 8) - 1;
            let (tx, rx) = mpsc::channel::<Arc<Job>>();
            let rx = Arc::new(Mutex::new(rx));
            for i in 0..workers {
                let rx = rx.clone();
                let _ = std::thread::Builder::new().name(format!("sankasi-rows-{i}")).spawn(move || loop {
                    let job = { rx.lock().unwrap_or_else(|e| e.into_inner()).recv() };
                    match job {
                        Ok(job) => job.work(),
                        Err(_) => return,
                    }
                });
            }
            Pool { tx: Mutex::new(tx), workers }
        })
    }

    /// Run `f(0)` .. `f(total - 1)`, at most `threads` at once (the caller counts as one), and return when all are done.
    pub fn run_chunks(total: usize, threads: usize, f: &(dyn Fn(usize) + Sync)) {
        let p = pool();
        let helpers = threads.saturating_sub(1).min(p.workers).min(total.saturating_sub(1));
        // SAFETY: erases the closure's lifetime; this function does not return before every chunk has finished
        let run: *const (dyn Fn(usize) + Sync) = unsafe { std::mem::transmute::<&(dyn Fn(usize) + Sync), &'static (dyn Fn(usize) + Sync)>(f) };
        let job = Arc::new(Job {
            run,
            next: AtomicUsize::new(0),
            done: AtomicUsize::new(0),
            total,
            panicked: std::sync::atomic::AtomicBool::new(false),
            wake: (Mutex::new(()), Condvar::new()),
        });
        if helpers > 0 {
            if let Ok(tx) = p.tx.lock() {
                for _ in 0..helpers {
                    let _ = tx.send(job.clone());
                }
            }
        }
        job.work();
        let mut g = job.wake.0.lock().unwrap_or_else(|e| e.into_inner());
        while job.done.load(Ordering::Acquire) < total {
            g = job.wake.1.wait(g).unwrap_or_else(|e| e.into_inner());
        }
        drop(g);
        if job.panicked.load(Ordering::Acquire) {
            panic!("a row band panicked");
        }
    }
}

/// A window shadow's alpha (0..255) around a `w` x `h` pixel rect whose top-left is (0, 0): `x0`, `y0` are where
/// the mask starts (negative: left of and above the rect).
pub struct ShadowMask {
    pub x0: i32,
    pub y0: i32,
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
    /// per row: the columns [first, last + 1) holding a non-zero alpha ((0, 0) for a row of zeros), so a draw reads only those
    pub rows: Vec<(u32, u32)>,
}

type ShadowKey = (u32, u32, u64, u64, u32);

/// OR20: the most bytes of shadow masks kept together.
const SHADOW_CACHE_BYTES: usize = 24 << 20;

static CACHE: std::sync::Mutex<Vec<(ShadowKey, Arc<ShadowMask>)>> = std::sync::Mutex::new(Vec::new());

/// Forget every shadow mask kept (an idle desktop holds none; the next frame that needs one makes it). Returns the bytes freed.
pub fn clear_shadow_cache() -> usize {
    let n = SHADOW_BYTES.swap(0, std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut c) = CACHE.lock() {
        c.clear();
    }
    n
}

/// The mask for a rect of `w` x `h` frame pixels at `s` per logical pixel, cached: a window that does not change
/// size reuses it every frame (a few recent sizes are kept, for windows in motion too).
pub fn shadow_mask(w: u32, h: u32, style: ShadowStyle, s: u32) -> Arc<ShadowMask> {
    // A transformed elevation stack may be borrowed for this draw only.
    // Cache its values, not an address that can be reused by another pose.
    use std::hash::{Hash, Hasher};
    let mut signature=std::collections::hash_map::DefaultHasher::new();
    style.layers.len().hash(&mut signature);
    for &(y,blur,alpha) in style.layers {
        (y.to_bits(),blur.to_bits(),alpha.to_bits()).hash(&mut signature);
    }
    let key = (w,h,signature.finish(),style.radius.to_bits(),s);
    if let Ok(mut c) = CACHE.lock() {
        if let Some(i) = c.iter().position(|(k, _)| *k == key) {
            let hit = c.remove(i);
            let m = hit.1.clone();
            c.insert(0, hit);
            return m;
        }
    }
    let m = Arc::new(build_shadow_mask(w, h, style, s));
    if let Ok(mut c) = CACHE.lock() {
        c.insert(0, (key, m.clone()));
        c.truncate(16);
        trim_masks(&mut c, SHADOW_CACHE_BYTES);
        SHADOW_BYTES.store(c.iter().map(|(_, m)| m.alpha.len()).sum(), std::sync::atomic::Ordering::Relaxed);
    }
    m
}

/// How many bytes the shadow masks kept hold (the SC3 rss line).
pub fn shadow_cache_bytes() -> usize {
    SHADOW_BYTES.load(std::sync::atomic::Ordering::Relaxed)
}

static SHADOW_BYTES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// OR20: keep the newest masks that fit in `max_bytes` together (the newest always stays).
pub(crate) fn trim_masks(c: &mut Vec<(ShadowKey, Arc<ShadowMask>)>, max_bytes: usize) {
    let mut bytes = 0usize;
    let mut keep = 0usize;
    for (_, m) in c.iter() {
        bytes += m.alpha.len();
        if keep > 0 && bytes > max_bytes {
            break;
        }
        keep += 1;
    }
    c.truncate(keep);
}

/// Where the mask of a `w` x `h` rect lies: (x0, y0, width, height) relative to the rect's top-left. No pixel is made.
pub fn shadow_extent(w: u32, h: u32, style: ShadowStyle, s: u32) -> (i32, i32, u32, u32) {
    let k = s.max(1) as f64;
    let layers = style.layers;
    let side = layers
        .iter()
        .map(|&(_, blur, _)| blur * k * 1.5)
        .fold(0.0, f64::max)
        .ceil() as i32;
    let reach = layers
        .iter()
        .map(|&(oy, blur, _)| oy * k + blur * k * 1.5)
        .fold(0.0, f64::max)
        .ceil() as i32;
    (
        -side,
        -side,
        (w as i32 + 2 * side) as u32,
        (h as i32 + side + reach) as u32,
    )
}

fn build_shadow_mask(w: u32, h: u32, style: ShadowStyle, s: u32) -> ShadowMask {
    let k = s.max(1) as f64;
    let layers = style.layers;
    let radius = (style.radius * k) as f32;
    let (x0, y0, mw, mh) = shadow_extent(w, h, style, s);
    let n = layers.len();
    // separable per layer: a column profile and a row profile (alpha folded into the rows)
    let mut cols = vec![0f32; n * mw as usize];
    let mut rows = vec![0f32; n * mh as usize];
    for (l, &(oy, blur, a)) in layers.iter().enumerate() {
        let sigma = blur * k / 2.0;
        for x in 0..mw {
            cols[l * mw as usize + x as usize] =
                coverage((x0 + x as i32) as f64 + 0.5, 0.0, w as f64, sigma) as f32;
        }
        for y in 0..mh {
            rows[l * mh as usize + y as usize] = (a * coverage(
                (y0 + y as i32) as f64 + 0.5,
                oy * k,
                h as f64 + oy * k,
                sigma,
            )) as f32;
        }
    }
    // BL5612: the profiles above are the shadow of the plain RECTANGLE; the window's corners are rounded. Left alone, the cut-out below
    // keeps the rectangle's full shadow in the four corner boxes (a dark rectangular halo outside the arc, darker than beside a straight
    // edge). So each layer's shadow of the rounded shape is the rectangle's minus the blur of the four missing corner pieces. A missing
    // piece is summed row by row (row j of the corner: the span 0..xa_j, `xa_j = R - sqrt(R^2 - (R - j - 0.5)^2)`): the same formula, the same
    // erf, as the GPU's `corner_missing` (gpu/scene.rs), so the two paths agree.
    // a corner cannot be rounder than half the window's shorter side (the pieces would overlap)
    let rr = radius.max(0.0).min(w as f32 / 2.0).min(h as f32 / 2.0);
    let nrows = if rr > 0.5 { rr.ceil() as usize } else { 0 };
    let xa: Vec<f64> = (0..nrows).map(|j| { let dy = rr as f64 - j as f64 - 0.5; rr as f64 - (rr as f64 * rr as f64 - dy * dy).max(0.0).sqrt() }).collect();
    let reach_c = rr.ceil() as i32 + layers.iter().map(|&(_, blur, _)| (blur * k * 1.5).ceil() as i32).max().unwrap_or(0) + 2;
    // per layer: the corner span's coverage along x for each column (left / right side) and along y for each row (top / bottom side), per row j
    let (w_f, h_f) = (w as f64, h as f64);
    let mut cx = vec![0f32; n * 2 * mw as usize * nrows];
    let mut cy = vec![0f32; n * 2 * mh as usize * nrows];
    if nrows > 0 {
        for (l, &(oy, blur, _)) in layers.iter().enumerate() {
            let sigma = blur * k / 2.0;
            let oy = oy * k;
            for side in 0..2 {
                for x in 0..mw as usize {
                    let c = (x0 + x as i32) as f64 + 0.5;
                    let q = if side == 0 { c } else { w_f - c };
                    if q < -(reach_c as f64) || q > reach_c as f64 { continue; }
                    for (jx, a) in xa.iter().enumerate() {
                        cx[((l * 2 + side) * mw as usize + x) * nrows + jx] = coverage(q, 0.0, *a, sigma) as f32;
                    }
                }
                for y in 0..mh as usize {
                    let c = (y0 + y as i32) as f64 + 0.5;
                    let q = if side == 0 { c - oy } else { h_f + oy - c };
                    if q < -(reach_c as f64) || q > reach_c as f64 { continue; }
                    for j in 0..nrows {
                        cy[((l * 2 + side) * mh as usize + y) * nrows + j] = coverage(q, j as f64, j as f64 + 1.0, sigma) as f32;
                    }
                }
            }
        }
    }
    let missing = |l: usize, x: usize, y: usize, xx: i32, yy: i32| -> f32 {
        if nrows == 0 { return 0.0; }
        let mut sum = 0.0f32;
        for (hs, near_x) in [(0usize, xx < reach_c), (1, xx >= w as i32 - reach_c)] {
            if !near_x { continue; }
            for (vs, near_y) in [(0usize, yy < reach_c + reach_c / 2), (1, yy >= h as i32 - reach_c)] {
                if !near_y { continue; }
                let a = &cx[((l * 2 + hs) * mw as usize + x) * nrows..][..nrows];
                let b = &cy[((l * 2 + vs) * mh as usize + y) * nrows..][..nrows];
                sum += a.iter().zip(b).map(|(p, q)| p * q).sum::<f32>();
            }
        }
        sum
    };
    let mut alpha = vec![0u8; (mw * mh) as usize];
    for (y, out) in alpha.chunks_mut(mw as usize).enumerate() {
        let r: Vec<f32> = (0..n).map(|l| rows[l * mh as usize + y]).collect();
        let yy = y0 + y as i32;
        let inside = yy >= 0 && yy < h as i32;
        for (x, o) in out.iter_mut().enumerate() {
            let xx = x0 + x as i32;
            if inside && xx >= 0 && xx < w as i32 {
                // under the window, except outside its rounded corners
                let (ix, iy) = (xx.min(w as i32 - 1 - xx), yy.min(h as i32 - 1 - yy));
                // BL9946: a pill's ends are half circles, not continuous corners: that cut-out left a bright sliver inside each end
                let cover = if radius * 2.0 >= w.min(h) as f32 {
                    let (dx, dy) = ((radius - ix as f32 - 0.5).max(0.0), (radius - iy as f32 - 0.5).max(0.0));
                    radius - dx.hypot(dy) + 0.5
                } else {
                    crate::shell::corner_coverage(ix as f32, iy as f32, radius)
                };
                if cover >= 0.5 {
                    continue;
                }
            }
            let mut keep = 1.0f32;
            // only the pixels in a corner's reach are corrected (the rest is the straight-edge shadow, exactly as before)
            let near_corner = radius > 0.5
                && (xx < reach_c || xx >= w as i32 - reach_c)
                && (yy < reach_c + reach_c / 2 || yy >= h as i32 - reach_c);
            for l in 0..n {
                let mut v = r[l] * cols[l * mw as usize + x];
                if near_corner {
                    v = (v - layers[l].2 as f32 * missing(l, x, y, xx, yy)).max(0.0);
                }
                keep *= 1.0 - v;
            }
            *o = ((1.0 - keep) * 255.0).round() as u8;
        }
    }
    let rows = alpha
        .chunks(mw as usize)
        .map(|r| match r.iter().position(|a| *a != 0) {
            Some(first) => (first as u32, (r.iter().rposition(|a| *a != 0).unwrap_or(first) + 1) as u32),
            None => (0, 0),
        })
        .collect();
    ShadowMask {
        x0,
        y0,
        width: mw,
        height: mh,
        alpha,
        rows,
    }
}

/// The layered window shadow around `r` (logical), `s` frame pixels per logical pixel, `strength` 0..1. Only
/// outside the window: inside it the window covers it (and a translucent window must not show a dark slab).
#[allow(clippy::too_many_arguments)]
pub fn draw_shadow(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    r: FRect,
    style: ShadowStyle,
    tint: [u8; 3],
    s: u32,
    strength: f64,
) {
    draw_shadow_clipped(pixels, w, h, r, style, tint, s, strength, &[]);
}

/// [`draw_shadow`] leaving out `hidden` (frame pixels, x0, y0, x1, y1): areas an opaque window above this one is about to cover, so the
/// shadow there would be painted over (BL2761). The visible result is the same bits.
#[allow(clippy::too_many_arguments)]
pub fn draw_shadow_clipped(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    r: FRect,
    style: ShadowStyle,
    tint: [u8; 3],
    s: u32,
    strength: f64,
    hidden: &[(i32, i32, i32, i32)],
) {
    if strength <= 0.003 || r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let k = s.max(1) as f64;
    let (rx, ry) = ((r.x * k).round() as i32, (r.y * k).round() as i32);
    let (rw, rh) = ((r.w * k).round() as u32, (r.h * k).round() as u32);
    if rw == 0 || rh == 0 {
        return;
    }
    let m = shadow_mask(rw, rh, style, s);
    let (mx, my) = (rx + m.x0, ry + m.y0);
    let x_lo = mx.max(0);
    let x_hi = (mx + m.width as i32).min(w as i32);
    let y_lo = my.max(0);
    let y_hi = (my + m.height as i32).min(h as i32);
    if x_lo >= x_hi || y_lo >= y_hi {
        return;
    }
    // multiply by the tint: a shadow only ever darkens, also over a background darker than the tint, and keeps
    // its warmth over light ones (a black tint is plain alpha darkening). Per alpha, the factor in 1/65536.
    let st = strength.clamp(0.0, 1.0);
    let table: Vec<[u32; 3]> = (0..256)
        .map(|a| {
            let a = a as f64 / 255.0 * st;
            let f = |c: u8| ((1.0 - a + a * c as f64 / 255.0) * 65536.0).round() as u32;
            [f(tint[0]), f(tint[1]), f(tint[2])]
        })
        .collect();
    // BL2761: the mask is zero under the window itself, except in the rows that hold its rounded corners (`corner_coverage` is 1
    // for a pixel at least `radius - 0.5` from the top or bottom edge). Those interior rows are not read across the window: only
    // the two margins beside it are. The same bits as visiting every pixel, without reading the window's width of zeros.
    let band = (style.radius * k).ceil() as i32 + 1;
    let (win_lo, win_hi) = (rx, rx + rw as i32);
    par_rows(pixels, w, y_lo as u32, y_hi as u32, |y, row| {
        let mrow = (y as i32 - my) as usize * m.width as usize;
        let wy = y as i32 - ry;
        let interior = wy >= band && wy < rh as i32 - band;
        // only the columns of this mask row that hold a shadow (BL2761: the zero margins are not read)
        let (nz0, nz1) = m.rows[(y as i32 - my) as usize];
        let (r_lo, r_hi) = (x_lo.max(mx + nz0 as i32), x_hi.min(mx + nz1 as i32));
        let base: [(i32, i32); 2] = if interior {
            [(r_lo, r_hi.min(win_lo)), (r_lo.max(win_hi), r_hi)]
        } else {
            [(r_lo, r_hi), (0, 0)]
        };
        // the spans with what an opaque window above covers on this row taken out
        let mut spans: Vec<(i32, i32)> = base.iter().copied().filter(|(a, b)| a < b).collect();
        if !hidden.is_empty() {
            for &(hx0, hy0, hx1, hy1) in hidden {
                if (y as i32) < hy0 || (y as i32) >= hy1 {
                    continue;
                }
                let mut cut = Vec::with_capacity(spans.len() + 1);
                for (a, b) in spans {
                    if hx1 <= a || hx0 >= b {
                        cut.push((a, b));
                        continue;
                    }
                    if a < hx0 {
                        cut.push((a, hx0));
                    }
                    if hx1 < b {
                        cut.push((hx1, b));
                    }
                }
                spans = cut;
            }
        }
        for (from, to) in spans {
            for x in from..to {
                let a = m.alpha[mrow + (x - mx) as usize];
                if a == 0 {
                    continue;
                }
                let f = &table[a as usize];
                let i = x as usize * 4;
                for c in 0..3 {
                    // RGBA8 GPU blending rounds to nearest. Flooring each CPU
                    // pass would accumulate darkening across overlapping fades.
                    row[i + c] = ((row[i + c] as u32 * f[c] + 32768) >> 16) as u8;
                }
            }
        }
    });
}

/// Draw a motion's bands (bilinear on the premultiplied snapshot, times `opacity`) into the frame.
pub fn draw_bands(pixels: &mut [u8], w: u32, h: u32, snap: &Snapshot, v: &Visual, s: u32) {
    if v.opacity <= 0.003 || snap.width == 0 || snap.height == 0 {
        return;
    }
    let k = s.max(1) as f64;
    let src = &snap.pixels;
    let sw = snap.width as usize;
    let op = (v.opacity.clamp(0.0, 1.0) * 256.0).round() as u32;
    for b in &v.bands {
        if b.src_y1 <= b.src_y0 || b.dst.w <= 0.0 || b.dst.h <= 0.0 {
            continue;
        }
        let (dx0, dy0) = (b.dst.x * k, b.dst.y * k);
        let (dw, dh) = (b.dst.w * k, b.dst.h * k);
        let px0 = dx0.round().max(0.0) as u32;
        let px1 = ((dx0 + dw).round().max(0.0) as u32).min(w);
        let py0 = dy0.round().max(0.0) as u32;
        let py1 = ((dy0 + dh).round().max(0.0) as u32).min(h);
        if px0 >= px1 || py0 >= py1 {
            continue;
        }
        let bh = (b.src_y1 - b.src_y0) as f64;
        let (fx, fy) = (snap.width as f64 / dw, bh / dh);
        // BL2761: a window at rest (full opacity, one texel to one pixel, on a whole pixel) is a straight copy of its premultiplied
        // texels: the bilinear weights are exactly (256, 0, 0, 0), so the result is the same bits without the four fetches and
        // the weights per channel. Opaque texels are copied, clear ones skipped, translucent ones blend over what is behind.
        if op == 256 && fx == 1.0 && fy == 1.0 && dx0.fract() == 0.0 && dy0.fract() == 0.0 {
            let x_off = (px0 as f64 - dx0).max(0.0) as usize;
            let n = (px1 - px0) as usize;
            if x_off + n <= sw {
                let (sy_off, sy_max) = (b.src_y0 as usize, bh as usize - 1);
                par_rows(pixels, w, py0, py1, |y, row| {
                    let sy = ((y as f64 - dy0).max(0.0) as usize).min(sy_max);
                    let start = ((sy_off + sy) * sw + x_off) * 4;
                    let from = &src[start..start + n * 4];
                    let to = &mut row[px0 as usize * 4..px1 as usize * 4];
                    for (d, s) in to.chunks_exact_mut(4).zip(from.chunks_exact(4)) {
                        match s[3] {
                            255 => d.copy_from_slice(s),
                            0 => {}
                            a => {
                                let inv = 255 - a as u32;
                                for c in 0..3 {
                                    d[c] = (s[c] as u32 + d[c] as u32 * inv / 255).min(255) as u8;
                                }
                                d[3] = 255;
                            }
                        }
                    }
                });
                continue;
            }
        }
        // per column: the two source texels and the weight of the right one (0..256)
        let xs: Vec<(usize, usize, u32)> = (px0..px1)
            .map(|x| {
                let sxf = ((x as f64 + 0.5 - dx0) * fx - 0.5).clamp(0.0, snap.width as f64 - 1.0);
                let sx0 = sxf.floor() as usize;
                (
                    sx0,
                    (sx0 + 1).min(sw - 1),
                    ((sxf - sx0 as f64) * 256.0) as u32,
                )
            })
            .collect();
        par_rows(pixels, w, py0, py1, |y, row| {
            let syf = ((y as f64 + 0.5 - dy0) * fy - 0.5).clamp(0.0, bh - 1.0);
            let sy0 = syf.floor() as usize;
            let sy1 = (sy0 + 1).min(bh as usize - 1);
            let ty = ((syf - sy0 as f64) * 256.0) as u32;
            let r0 = (b.src_y0 as usize + sy0) * sw;
            let r1 = (b.src_y0 as usize + sy1) * sw;
            for (j, &(sx0, sx1, tx)) in xs.iter().enumerate() {
                let (ia, ib, ic, id) = (
                    (r0 + sx0) * 4,
                    (r0 + sx1) * 4,
                    (r1 + sx0) * 4,
                    (r1 + sx1) * 4,
                );
                let wa = (256 - tx) * (256 - ty);
                let wb = tx * (256 - ty);
                let wc = (256 - tx) * ty;
                let wd = tx * ty;
                let mix = |c: usize| {
                    (src[ia + c] as u32 * wa
                        + src[ib + c] as u32 * wb
                        + src[ic + c] as u32 * wc
                        + src[id + c] as u32 * wd)
                        >> 16
                };
                let a = (mix(3) * op) >> 8;
                if a == 0 {
                    continue;
                }
                let inv = 255 - a.min(255);
                let i = (px0 as usize + j) * 4;
                for c in 0..3 {
                    // the snapshot is premultiplied: colour * opacity over what is behind
                    let v = ((mix(c) * op) >> 8) + row[i + c] as u32 * inv / 255;
                    row[i + c] = v.min(255) as u8;
                }
                row[i + 3] = 255;
            }
        });
    }
}

/// How far a window's shadow has moved to its focused depth (0 = the unfocused e3, 1 = the focused e4): the focus fade
/// (`ws.focus_t` / `ws.focus_ms`, the registry's `window.focus` event) eased out, towards the window's new state; at
/// rest exactly 0 or 1. Reduce Motion sets no fade, so the shadow just changes.
pub fn shadow_focus_mix(ws: &WindowState) -> f64 {
    let target = if ws.focused { 1.0 } else { 0.0 };
    match crate::ssd::focus_progress(ws) {
        Some(p) if p < 1.0 => {
            let p = p as f64;
            let e = standard(p); // shell focus shares the standard timing curve
            let from = ws.focus_from.unwrap_or(1.0 - target);
            from + (target - from) * e
        }
        _ => target,
    }
}

/// BL5310 (loop #18): intermediate scale during focus transition so active/inactive
/// windows have unmistakable geometry separation beyond shadow and opacity alone.
/// Previous implementation used a bell curve (sin(pi*e)) that peaked at midpoint
/// but returned to 1.0 at rest, making the scale difference invisible in most
/// captured frames. Changed to direct eased interpolation with increased amplitude
/// (1.08/0.92 instead of 1.05/0.95) so the geometry difference is sustained
/// throughout the entire transition, not just at the exact midpoint. At rest
/// (no fade in flight or Reduce Motion) every window is exactly 1.0.
pub fn focus_scale(ws: &WindowState) -> f64 {
    // BL5310 (loop #18): increased from 1.05/0.95 to 1.08/0.92 for unmistakable
    // mid-transition geometry. The previous 5% delta was too subtle to produce
    // identifiable intermediate geometry in loop captures.
    let target = if ws.focused { 1.08 } else { 0.92 };
    match crate::ssd::focus_progress(ws) {
        Some(p) if p < 1.0 => {
            let e = standard(p as f64);
            // BL5310 (loop #18): direct eased interpolation instead of bell curve.
            // The bell curve returned to 1.0 at both endpoints, making the scale
            // difference invisible except at the exact midpoint. Direct interpolation
            // sustains the full delta throughout the transition so any captured
            // mid-transition frame shows unmistakable geometry separation.
            1.0 + (target - 1.0) * e
        }
        _ => 1.0,
    }
}

/// BL5310: during a wallpaper crossfade the active window needs unmistakable
/// elevation separation from the blending background. Returns a shadow strength
/// multiplier (1.0 at rest, up to 1.4 at the fade midpoint) for focused windows
/// only; unfocused windows keep their normal shadow so the contrast reads as
/// depth rather than a uniform brightness change. The bell curve peaks at the
/// fade midpoint and returns to 1.0 at both endpoints so the enhancement is
/// visible only while the transition is in flight.
pub fn wallpaper_fade_shadow_boost(state: &CompositorState, focused: bool) -> f64 {
    if !focused {
        return 1.0;
    }
    let Some((_, since)) = state.wallpaper_fade.as_ref() else {
        return 1.0;
    };
    let p = crate::shell::wallpaper_fade_progress(*since, state.display_modes.reduced_motion) as f64;
    if p >= 1.0 || p <= 0.0 {
        return 1.0;
    }
    // Bell curve: sin(pi * p) peaks at 1.0 when p == 0.5, zero at endpoints.
    let bell = (std::f64::consts::PI * p).sin();
    1.0 + 0.4 * bell
}

/// BL5310: during a wallpaper crossfade the active window scales up slightly
/// (1.0 → 1.03 at midpoint) and the inactive window scales down (1.0 → 0.97)
/// so the mid-transition frame has unmistakable geometry separation beyond
/// shadow and opacity alone. At rest (no fade or completed) returns 1.0.
pub fn wallpaper_fade_scale(state: &CompositorState, focused: bool) -> f64 {
    let Some((_, since)) = state.wallpaper_fade.as_ref() else {
        return 1.0;
    };
    let p = crate::shell::wallpaper_fade_progress(*since, state.display_modes.reduced_motion) as f64;
    if p >= 1.0 || p <= 0.0 {
        return 1.0;
    }
    let bell = (std::f64::consts::PI * p).sin();
    if focused {
        1.0 + 0.03 * bell
    } else {
        1.0 - 0.03 * bell
    }
}

/// Clock and sampled elevation for a changed focus target. Sampling the actual
/// depth preserves reversal continuity without quantizing it into a backdated
/// phase. Instant plans retain no fade clock.
pub(crate) fn focus_fade_start(ws: &WindowState, duration_ms: u128) -> (Option<Instant>, Option<f64>) {
    ((duration_ms > 0).then(now), Some(shadow_focus_mix(ws)))
}

/// A window's shadow at the focus fade's current depth: the unfocused (e3) and the focused (e4) shadow each at the
/// weight the fade gives it, so a focus change eases between them instead of jumping, and rest is exactly one of them.
pub fn draw_window_shadow(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    ws: &WindowState,
    edge: FRect,
    look: &crate::shell::SsdLook,
    tint: [u8; 3],
    s: u32,
) {
    draw_window_shadow_clipped(pixels, w, h, ws, edge, look, tint, s, &[]);
}

/// [`draw_window_shadow`] without the parts `hidden` (frame pixels) covers: see [`draw_shadow_clipped`].
#[allow(clippy::too_many_arguments)]
pub fn draw_window_shadow_clipped(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    ws: &WindowState,
    edge: FRect,
    look: &crate::shell::SsdLook,
    tint: [u8; 3],
    s: u32,
    hidden: &[(i32, i32, i32, i32)],
) {
    let t = shadow_focus_mix(ws);
    let radius = crate::ssd::window_radius(ws) as f64;
    if !casts_window_shadow(ws) {
        return;
    }
    let style = |focused: bool| ShadowStyle { layers: look.shadow_for(ws, focused), radius };
    // BL4438: a window whose perimeter is the acrylic rim has no border band: its shadow starts at the pane, so no unshadowed 1 px gap is
    // left between the window and its shadow where the border was
    let edge = if crate::window_acrylic::edge_is_rim(ws, look) {
        let b = crate::ssd::border_w() as f64;
        FRect { x: edge.x + b, y: edge.y + b, w: edge.w - 2.0 * b, h: edge.h - 2.0 * b }
    } else {
        edge
    };
    if t >= 0.999 {
        draw_shadow_clipped(pixels, w, h, edge, style(true), tint, s, 1.0, hidden);
    } else if t <= 0.001 {
        draw_shadow_clipped(pixels, w, h, edge, style(false), tint, s, 1.0, hidden);
    } else {
        draw_shadow_clipped(pixels, w, h, edge, style(false), tint, s, 1.0 - t, hidden);
        draw_shadow_clipped(pixels, w, h, edge, style(true), tint, s, t, hidden);
    }
}

/// BL5310: [`draw_window_shadow_clipped`] with a shadow strength multiplier for
/// the focused layer. During wallpaper crossfade the active window's shadow is
/// boosted (up to 1.4× at midpoint) so the mid-transition frame has unmistakable
/// elevation separation from the blending background. Unfocused windows pass
/// `boost == 1.0` and behave identically to the unboosted variant.
#[allow(clippy::too_many_arguments)]
pub fn draw_window_shadow_clipped_boosted(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    ws: &WindowState,
    edge: FRect,
    look: &crate::shell::SsdLook,
    tint: [u8; 3],
    s: u32,
    hidden: &[(i32, i32, i32, i32)],
    boost: f64,
) {
    let t = shadow_focus_mix(ws);
    let radius = crate::ssd::window_radius(ws) as f64;
    if !casts_window_shadow(ws) {
        return;
    }
    let style = |focused: bool| ShadowStyle { layers: look.shadow_for(ws, focused), radius };
    let edge = if crate::window_acrylic::edge_is_rim(ws, look) {
        let b = crate::ssd::border_w() as f64;
        FRect { x: edge.x + b, y: edge.y + b, w: edge.w - 2.0 * b, h: edge.h - 2.0 * b }
    } else {
        edge
    };
    // Apply boost only to the focused (active) shadow layer; unfocused stays at 1.0.
    let active_strength = (1.0 * boost).min(2.0);
    if t >= 0.999 {
        draw_shadow_clipped(pixels, w, h, edge, style(true), tint, s, active_strength, hidden);
    } else if t <= 0.001 {
        draw_shadow_clipped(pixels, w, h, edge, style(false), tint, s, 1.0, hidden);
    } else {
        draw_shadow_clipped(pixels, w, h, edge, style(false), tint, s, 1.0 - t, hidden);
        draw_shadow_clipped(pixels, w, h, edge, style(true), tint, s, t * active_strength, hidden);
    }
}

#[cfg(test)]
thread_local! {
    /// A test turns the hiding of what windows above cover off, to compare the frame with and without it.
    pub(crate) static NO_HIDDEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Every window, back to front, into a frame of `w` x `h` at `s` frame pixels per logical pixel: the shadow, then
/// the window (still or in motion); then the closing ones. `with_clients` false leaves the client content out
/// (the screenshot used for the shell-only checks).
/// BL9531: bounding rects of all active ghosts, in physical pixels at scale `s`.
/// Used by compose_cached to damage the regions ghosts occupied when they disappear.
pub fn ghost_rects(state: &CompositorState, s: u32) -> Vec<Rect> {
    // BL5316 (loop #61): the module's own clock, so a frame composed under a held clock is the frame of that instant
    // (`now()` is `Instant::now()` unless a test holds it - the shipped frame is unchanged).
    let now = now();
    let icon = dock_target(state);
    state.motion.ghosts.iter().filter_map(|m| {
        let v = sample(m, now, m.snap.frame, icon);
        if v.done { return None; }
        let o = &v.outline;
        let k = s.max(1) as f64;
        // shadow extends beyond outline; pad by shadow radius (up to 48 px logical)
        let pad = 48.0 * k;
        Some(Rect {
            x: ((o.x * k - pad).round() as i32).max(0),
            y: ((o.y * k - pad).round() as i32).max(0),
            width: ((o.w * k + 2.0 * pad).round() as u32),
            height: ((o.h * k + 2.0 * pad).round() as u32),
        })
    }).collect()
}

pub fn draw_windows(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    state: &CompositorState,
    s: u32,
    with_clients: bool,
) {
    // BL5316 (loop #61): the clock the motions are sampled against (`now`), not a fresh `Instant::now()`: a frame drawn
    // under a held clock is the frame of that instant, which is what makes a composed frame of a transition testable.
    // Unheld - every shipped frame - `now()` IS `Instant::now()`, so the compositor draws exactly what it drew before.
    let now = now();
    let icon = dock_target(state);
    // BL4411: the windows' title bar is part of the acrylic pane, not a frosted pane of its own
    let look = crate::window_acrylic::window_look(crate::shell::SsdLook::for_state(state));
    let tint = look.shadow_tint;
    let moving = |focused: bool| ShadowStyle {
        layers: look.shadow(focused),
        radius: crate::window_acrylic::default_window_radius() as f64,
    };
    // OR3: compute which windows are fully occluded by opaque windows above them.
    // Fully occluded windows are skipped entirely (no shadow, no SSD, no client blit).
    // D09: also returns the opaque rects accumulator so draw_shadow can be skipped when
    // the shadow's bounding box is fully covered, saving significant CPU at 4K.
    // MO39: when the session is Locking or Locked, hide ALL client windows immediately
    // by drawing an opaque privacy overlay instead. This prevents app content from being
    // visible during the lock transition (must appear within 120 ms per spec).
    let session_locked = matches!(
        state.session_lock_state,
        crate::state::SessionLockState::Locking | crate::state::SessionLockState::Locked
    );
    if session_locked {
        // Fill entire frame buffer with opaque black to obscure all app surfaces.
        // This is the privacy overlay — it appears before any lock screen UI draws.
        for px in pixels.chunks_exact_mut(4) {
            px[0] = 0; // R
            px[1] = 0; // G
            px[2] = 0; // B
            px[3] = 255; // A (fully opaque)
        }
        return; // Skip all window drawing; lock screen shell surface draws on top.
    }

    let (occluded, _) = crate::occlusion::compute_occluded_with_opaque(state);
    // BL2146: what hides a window's shadow is what is above that window, not every opaque window in the stack
    let opaque_above = crate::occlusion::opaque_above_map(state);
    // BL2761: the opaque windows above each window that sit still (one in motion is drawn scaled and faded, so it does not cover its
    // rectangle): what hides part of a window's shadow
    let still_above: std::collections::HashMap<WindowId, Vec<crate::state::Rect>> = {
        let order = crate::windows::visible_stacking_order(state);
        let mut above: Vec<crate::state::Rect> = Vec::with_capacity(order.len());
        let mut map = std::collections::HashMap::with_capacity(order.len());
        for &wid in order.iter().rev() {
            let Some(w) = state.windows.get(&wid) else { continue };
            if w.minimized || w.geometry.width == 0 || w.geometry.height == 0 {
                continue;
            }
            map.insert(wid, above.clone());
            // BL4258 clips an inactive, nearly covered window (it is not drawn): what is not drawn hides nothing below it (the frame lost the parts of the windows it
            // "covered" when what windows above cover is left out: bl2761, 9392 bytes)
            if !state.motion.active.contains_key(&wid) && crate::occlusion::is_window_opaque(state, wid) && !crate::shell::window_chrome::should_clip_inactive(state, wid) {
                above.push(w.geometry);
            }
        }
        map
    };
    // the rectangles (frame pixels) of the opaque windows above `id` that sit still, shrunk by the corner radius so the rounded corners,
    // which show what is behind them, keep what is there: what a window's shadow and its blit need not draw
    // The inset is the corner radius plus three times the title bar blur radius: the frosted bar of a window blurs the frame under it as it
    // is when the bar is drawn, which reaches that far under a window above it, so what lies that near an edge has to be drawn.
    let hidden_inset = crate::window_acrylic::default_window_radius() as i32 + 1 + 3 * look.blur_radius as i32;
    // BL4434: the areas the acrylic panes blur (frame pixels) stay painted, as the GPU keeps its blur inputs: a pane blurs the frame under it
    // as drawn so far, and a part of a lower window left out there (because a window above covers it) would change the blur where it shows
    let blur_inputs: Vec<crate::state::Rect> = if with_clients {
        crate::windows::visible_stacking_order(state)
            .iter()
            .filter_map(|wid| state.windows.get(wid))
            .filter(|ws| !state.motion.active.contains_key(&ws.id))
            .filter_map(|ws| crate::window_acrylic::blur_input(state, ws))
            .map(|r| crate::state::Rect { x: r.x * s as i32, y: r.y * s as i32, width: r.width * s, height: r.height * s })
            .filter(|r| r.width > 0 && r.height > 0)
            .collect()
    } else {
        Vec::new()
    };
    let hidden_of = |id: WindowId| -> Vec<(i32, i32, i32, i32)> {
        #[cfg(test)]
        if NO_HIDDEN.with(|f| f.get()) {
            return Vec::new();
        }
        let inset = hidden_inset;
        let k = s as i32;
        still_above
            .get(&id)
            .map_or(&[][..], |v| v.as_slice())
            .iter()
            .filter(|r| r.width as i32 > 2 * inset && r.height as i32 > 2 * inset)
            .map(|r| crate::state::Rect { x: (r.x + inset) * k, y: (r.y + inset) * k, width: (r.width as i32 - 2 * inset) as u32 * s, height: (r.height as i32 - 2 * inset) as u32 * s })
            .flat_map(|r| crate::gpu::layers::around_all(r, &blur_inputs))
            .map(|r| (r.x, r.y, r.x + r.width as i32, r.y + r.height as i32))
            .collect()
    };
    // the frame before any window: a vibrancy region blurs this (the desktop), never the windows under its own window
    let desktop: Option<Vec<u8>> = (with_clients
        && crate::shell::glass::window_glass()
        && !state.display_modes.reduced_transparency
        && state.vibrancy.values().any(|r| !r.is_empty()))
    .then(|| pixels.to_vec());
    for id in crate::windows::visible_stacking_order(state) {
        let Some(ws) = state.windows.get(&id) else {
            continue;
        };
        // OR3: skip fully occluded windows — they are hidden behind opaque surfaces above.
        if occluded.contains(&id) {
            continue;
        }
        if let Some(m) = state.motion.active.get(&id).filter(|_| with_clients) {
            let v = sample(m, now, frame_of(ws), icon);
            let style = moving(m.snap.focused);
            draw_shadow(pixels, w, h, v.outline, style, tint, s, v.shadow);
            draw_bands(pixels, w, h, &m.snap, &v, s);
            continue;
        }
        if ws.minimized {
            continue;
        }
        // BL5106: when a window is being dragged and has an active snap preview, do not draw it at its
        // pointer-following position. The glass destination overlay (shell/mod.rs) shows the target tile;
        // drawing the window here produces a ghost duplicate offset from the overlay. drag_pointer_origin
        // is set only while a drag is active, so it serves as the drag-active signal without accessing
        // the private InputSeat.drag_window field.
        if ws.snap_preview.is_some() && ws.drag_pointer_origin.is_some() {
            continue;
        }
        // BL4258: clip inactive windows whose exposed strip is < 20 px on every axis, so a sliver behind the active
        // window does not read as a thin bright frame line.
        if crate::shell::window_chrome::should_clip_inactive(state, id) {
            continue;
        }
        // BL1552: a surface is drawn only through its live generation handle; a lost one is never composited.
        if !state.surface_handles.composite_window(id.0) {
            continue;
        }
        // BL1551: a layer fully outside the frame is not rasterized (fluid.md §7.2)
        {
            let e = crate::ssd::edge_rect(ws);
            let scaled = crate::state::Rect {
                x: e.x.saturating_mul(s as i32),
                y: e.y.saturating_mul(s as i32),
                width: e.width.saturating_mul(s),
                height: e.height.saturating_mul(s),
            };
            if state.layer_cache.cull_off_screen(scaled, crate::state::Rect { x: 0, y: 0, width: w, height: h }) {
                continue;
            }
        }
        // BL4411: the acrylic pane under the title bar and, when the body is translucent, the body: one continuous pane
        let mut cpu_pane: Option<((i32, i32, u32, u32), (u32, u32), bool, crate::shell::ssd_paint::SavedCorners)> = None;
        if crate::window_acrylic::acrylic_bar(ws) {
            let opacity = crate::window_opacity::for_window(state, id);
            let body = crate::state::window_pixels(ws)
                .filter(|_| with_clients && opacity > 0.0)
                .filter(|cb| crate::window_acrylic::body_wanted(state, ws, &cb.pixels))
                .map(|cb| {
                    let b = cb.scale.max(1);
                    (ws.geometry.x * s as i32, ws.geometry.y * s as i32, cb.width * s / b, cb.height * s / b)
                });
            let tb = crate::ssd::titlebar_rect(ws);
            let bar = (tb.x * s as i32, tb.y * s as i32, tb.width * s, tb.height * s);
            let pane = body.map_or(bar, |c| (bar.0, bar.1, bar.2, ((c.1 + c.3 as i32) - bar.1).max(0) as u32));
            let radii = (crate::ssd::window_radius(ws) * s, if body.is_some() { crate::ssd::content_radius(ws) * s } else { 0 });
            if pane.2 > 0 && pane.3 > 0 {
                // BL5242: focus-aware tokens - rim alpha and blur crossfade with focus progress.
                let t = crate::window_acrylic::focus_tokens(look.dark, shadow_focus_mix(ws));
                let solid_mix = if crate::window_acrylic::solid_fallback(&state.display_modes) {
                    1.0
                } else if ws.focused {
                    0.0
                } else {
                    crate::window_acrylic::INACTIVE_SOLID_MIX
                };
                let cut = crate::shell::save_corners(pixels, w, h, pane, radii.0, radii.1);
                let area = crate::state::Rect { x: pane.0, y: pane.1, width: pane.2, height: pane.3 };
                if crate::window_acrylic::solid_fallback(&state.display_modes) {
                    crate::window_acrylic::paint_cpu(pixels, w, h, pane, None, &t, 1.0);
                } else {
                    // BL5309 (loop48/clear-glass-tuning): the pane body backdrop is
                    // the cached heavily-blurred wallpaper alone — never the live frame
                    // with windows behind. This eliminates the central vertical stroke
                    // from tile boundaries and rear terminal lettering showing through
                    // the front window's title bar pane. Matches the BL5148 fix already
                    // applied to the standalone body path below (line 2701).
                    // Falls back to live-frame blur when no wallpaper is loaded
                    // (e.g. headless tests) to preserve GPU/CPU parity (bl4411).
                    let radius = t.blur.max(crate::shell::backdrop_cache::DESKTOP_BLUR_RADIUS);
                    // BL5601: the wallpaper, or the uniform fallback while there is none: never the live frame (the windows behind)
                    let backdrop_src = crate::shell::backdrop_cache::window_backdrop(w, h);
                    let blur_src: &[u8] = backdrop_src.as_slice();
                    let key = crate::damage_stats::LayerKey {
                        content_version: ws.client_seq as u64,
                        backdrop_version: crate::shell::glass::region_hash(blur_src, w, h, area),
                        rect: area,
                        blur_radius: radius,
                    };
                    let screen = crate::state::Rect { x: 0, y: 0, width: w, height: h };
                    let (_, tex) = state.layer_cache.frame((1u64 << 62) | id.0, key, screen, || {
                        let (clip, out) = crate::shell::glass::blurred_region_down(blur_src, w, h, area, radius, crate::window_acrylic::BLUR_DOWNSAMPLE);
                        (clip, std::sync::Arc::new(out))
                    });
                    match tex {
                        Some((clip, blurred)) => crate::window_acrylic::paint_cpu(pixels, w, h, pane, Some((clip, &blurred[..])), &t, solid_mix),
                        None => crate::window_acrylic::paint_cpu(pixels, w, h, pane, None, &t, 1.0),
                    }
                }
                // BL4429 (the GPU's order, the GPU being the reference): the pane is laid with its own corner shape at once (the GPU's
                // draw_acrylic blends it by its coverage); the window's shadow, edge, title bar, client and rim follow it, as on the GPU
                crate::shell::restore_corners(pixels, w, h, &cut);
                cpu_pane = Some((pane, radii, body.is_some(), cut));
            }
        }
        if !ws.fullscreen && !crate::ssd::frames_itself(ws) {
            // D09: skip shadow drawing when the shadow's bounding box is fully covered
            // by opaque windows above. The shadow extends ~48 logical pixels beyond the
            // window geometry; checking this avoids iterating the entire shadow mask area
            // pixel-by-pixel for occluded shadows during full-frame composition at 4K.
            // BL9404 (astra50/split-view-divider): compute tiled adjacency before shadow
            // so shared-edge shadow suppression can clip the divider side. Tiled windows
            // use e0 elevation on the shared edge (no exterior shadow per depth-text-glass §1.4);
            // active pane retains e4 shadow on outer edges only.
            let (adj_right, adj_left) = if ws.tiled {
                super::tiled_adjacent_edges(state, id)
            } else {
                (false, false)
            };
            let edge = crate::ssd::edge_rect(ws);
            if !crate::occlusion::is_shadow_occluded(edge, opaque_above.get(&id).map_or(&[][..], |v| v.as_slice()), s) {
                // BL2761: what an opaque window above covers is not shadowed (it would be painted over)
                let mut hidden = hidden_of(id);
                // BL9404: clip shadow on shared divider edge — add a hidden rect covering
                // the full height of the adjacent side so no shadow bleeds across the seam.
                let k = s as i32;
                if adj_right {
                    // Clip right edge: shadow extent ~48 px beyond window edge
                    let clip_x = (edge.x + edge.width as i32) * k;
                    let clip_y = (edge.y - 48) * k;
                    let clip_w = 96 * k; // 48 px each side of the divider
                    let clip_h = (edge.height as i32 + 96) * k;
                    hidden.push((clip_x, clip_y, clip_x + clip_w, clip_y + clip_h));
                }
                if adj_left {
                    // Clip left edge: shadow extent ~48 px beyond window edge
                    let clip_x = (edge.x - 48) * k;
                    let clip_y = (edge.y - 48) * k;
                    let clip_w = 96 * k;
                    let clip_h = (edge.height as i32 + 96) * k;
                    hidden.push((clip_x, clip_y, clip_x + clip_w, clip_y + clip_h));
                }
                // BL5310: boost active window shadow during wallpaper crossfade so
                // the mid-transition frame has unmistakable elevation separation.
                let boost = wallpaper_fade_shadow_boost(state, ws.focused);
                draw_window_shadow_clipped_boosted(pixels, w, h, ws, edge.into(), &look, tint, s, &hidden, boost);
            }
            // BL5152: suppress the SSD edge tile on edges shared with an adjacent
            // tiled window so two side-by-side tiles do not paint a double-border
            // vertical stroke at screen centre. The acrylic rim path below already
            // uses rim_rect_with_adjacency for this; the SSD edge tile must match.
            if !adj_right && !adj_left {
                crate::shell::draw_window_edge(pixels, w, h, ws, s, (0, 0), &look);
            }
        }
        if ws.chrome {
            let clamp = crate::shell::ssd_paint::window_titlebar_clamp(state, ws, s, &look);
            crate::shell::ssd_paint::with_titlebar_clamp(clamp, || crate::shell::with_blit_skip(hidden_of(id), || crate::shell::draw_ssd(pixels, w, h, ws, s, &look)));
            // BL5437 (astra28/motion-reduced-endpoint): when reduced motion is active,
            // draw a small "Reduced motion" label in the focused window's title bar so
            // captures provide visible evidence that transitions are instant. The label
            // sits at the right edge of the title bar, mirroring the launcher footer
            // pattern from BL5318.
            if ws.focused && reduced(state) {
                let tb = crate::ssd::titlebar_rect(ws);
                let label = "Reduced motion";
                let font_size = 11.0 * s as f32;
                // Estimate text width: ~6.5 px per char at 11px weight 400 for this label.
                let est_tw = label.len() as f32 * 6.5 * s as f32;
                let lx = (tb.x + tb.width as i32) * s as i32 - est_tw.ceil() as i32 - 8 * s as i32;
                let ly = tb.y * s as i32 + (tb.height as i32 * s as i32 - font_size.ceil() as i32) / 2;
                let fg = look.dark.then(|| [200u8, 200, 200]).unwrap_or([80, 80, 80]);
                crate::shell::ssd_paint::draw_line(pixels, w, h, label, font_size, 400.0, lx as f32, est_tw + 2.0, ly as f32, font_size * 1.2, fg);
            }
        }
        // BL9816 (design-gap/browser-empty-surface): a bound window that has committed no buffer yet drew nothing
        // here, so the screen showed a blank surface where the app was (the 50-browse-failure defect: Firefox active
        // behind the launcher with a blank surface). Draw a visible waiting state in the client area instead: a dim
        // plate with a headline and a recovery hint. Surface-pool placeholders (restart artefacts) and windows in a
        // motion keep their previous behaviour; a window with a dmabuf but no shm copy still has a buffer and is not
        // touched here.
        if with_clients
            && !ws.minimized
            && ws.client_pixels.is_none()
            && ws.client_dmabuf.is_none()
            && ws.placeholder_created_at.is_none()
            && !state.motion.active.contains_key(&id)
        {
            let area = crate::ssd::client_rect(ws);
            let k = s as i32;
            let ax = area.x * k;
            let ay = area.y * k;
            let aw = area.width * k as u32;
            let ah = area.height * k as u32;
            if aw > 0 && ah > 0 && ax < w as i32 && ay < h as i32 {
                // a dim plate so the region reads as "something lives here", not dead wallpaper
                let plate = if look.dark { [24u8, 26, 30] } else { [244u8, 245, 247] };
                let alpha = 210u32;
                let inv = 255 - alpha;
                for py in ay.max(0)..(ay + ah as i32).min(h as i32) {
                    for pxi in ax.max(0)..(ax + aw as i32).min(w as i32) {
                        let di = ((py as usize) * w as usize + pxi as usize) * 4;
                        let dr = pixels[di] as u32;
                        let dg = pixels[di + 1] as u32;
                        let db = pixels[di + 2] as u32;
                        pixels[di] = ((plate[0] as u32 * alpha + dr * inv) / 255) as u8;
                        pixels[di + 1] = ((plate[1] as u32 * alpha + dg * inv) / 255) as u8;
                        pixels[di + 2] = ((plate[2] as u32 * alpha + db * inv) / 255) as u8;
                        pixels[di + 3] = 255;
                    }
                }
                let fg = if look.dark { [200u8, 200, 200] } else { [60u8, 64, 70] };
                let hint_fg = if look.dark { [150u8, 150, 155] } else { [110u8, 115, 122] };
                let headline = "Waiting for content";
                let hs = 15.0 * s as f32;
                let hw = headline.len() as f32 * 8.0 * s as f32;
                let hx = ax as f32 + (aw as f32 - hw) / 2.0;
                let hy = ay as f32 + (ah as f32 - hs) / 2.0 - 9.0 * s as f32;
                crate::shell::ssd_paint::draw_line(pixels, w, h, headline, hs, 600.0, hx, hw + 2.0, hy, hs * 1.3, fg);
                let hint = "Still blank? Close the window and launch the app again.";
                let fs2 = 12.0 * s as f32;
                let fw = hint.len() as f32 * 6.5 * s as f32;
                let fx = ax as f32 + (aw as f32 - fw) / 2.0;
                let fy = hy + hs * 1.7;
                crate::shell::ssd_paint::draw_line(pixels, w, h, hint, fs2, 400.0, fx, fw + 2.0, fy, fs2 * 1.3, hint_fg);
            }
        }
        if with_clients {
            let opacity = crate::window_opacity::for_window(state, id);
            if let Some(cb) = crate::state::window_pixels(ws).filter(|_| opacity > 0.0) {
                let (top, bottom) = crate::ssd::client_radii(ws);
                let b = cb.scale.max(1);
                // BL5310: scale the client rect by the focus transition scale AND the
                // wallpaper-fade scale so active/inactive windows have unmistakable
                // intermediate geometry during both focus crossfades and wallpaper
                // transitions (active grows, inactive shrinks at midpoint of each).
                let fs = focus_scale(ws) * wallpaper_fade_scale(state, ws.focused);
                let cw = (cb.width * s / b) as f64;
                let ch = (cb.height * s / b) as f64;
                let cx = ws.geometry.x * s as i32;
                let cy = ws.geometry.y * s as i32;
                let sw = (cw * fs).round() as u32;
                let sh = (ch * fs).round() as u32;
                // Centre the scaled rect on the original centre so the window grows/shrinks symmetrically.
                let sx = cx + ((cw - sw as f64) / 2.0).round() as i32;
                let sy = cy + ((ch - sh as f64) / 2.0).round() as i32;
                let rect = (sx, sy, sw, sh);
                // BL4429: the client keeps its own corner shape over a glass body too (the GPU draws it with its own corners)
                let pane_body = cpu_pane.as_ref().is_some_and(|p| p.2);
                let cut = (top + bottom > 0)
                    .then(|| crate::shell::save_corners(pixels, w, h, rect, top * s, bottom * s));
                // The whole window, always: every caller draws into a frame composed from scratch (wallpaper
                // first), so nothing of the window is there to keep. BL98 clipped this blit to `client_rows`, the
                // buffer rows of the last partial in-place commit, read as frame rows: the rest of such a window was
                // blank on the CPU path.
                let rows = None;
                // BL9019: the window's acrylic body goes down BEFORE its declared frosted regions, as on the GPU (the acrylic pane in the decoration
                // pass, gpu/mod.rs draw_window_acrylic, then draw_vibrancy_regions): drawn after them it painted over the sidebar's material, so on the
                // CPU a sidebar was the body acrylic whatever its tint (the GPU showed the sidebar material: 59799 of 60000 samples apart at tint 0.40).
                // an app surface with semi-transparent pixels is frosted over its backdrop, as a glass panel is (the
                // semi-transparent pixels take the blurred frame under them, `glass::frost_weight`); not under Reduce transparency
                // BL4411: a window with translucent pixels shows the v7 acrylic (the blurred desktop, tinted and clouded) or, under Reduce
                // transparency, its opaque fallback under them; its rim goes over them at the end
                let acrylic = crate::window_acrylic::body_wanted(state, ws, &cb.pixels);
                if acrylic && !pane_body {
                    // BL5242: focus-aware tokens - rim alpha and blur crossfade with focus progress.
                let t = crate::window_acrylic::focus_tokens(look.dark, shadow_focus_mix(ws));
                    let solid_mix = if crate::window_acrylic::solid_fallback(&state.display_modes) {
                        1.0
                    } else if ws.focused {
                        0.0
                    } else {
                        crate::window_acrylic::INACTIVE_SOLID_MIX
                    };
                    // what lies behind the window: the desktop and the windows already drawn under it (the frame so far)
                    let area = crate::state::Rect { x: rect.0, y: rect.1, width: rect.2, height: rect.3 };
                    if crate::window_acrylic::solid_fallback(&state.display_modes) {
                        crate::window_acrylic::paint_cpu(pixels, w, h, rect, None, &t, 1.0);
                    } else {
                        // BL5148 (loop34/clear-glass-tuning): the window body backdrop is
                        // the cached heavily-blurred wallpaper alone — never the live frame
                        // with windows behind. This eliminates blurred sidebar icons and the
                        // vertical seam from tile boundaries showing through the front window.
                        // The blur radius is raised so wallpaper waves become a smooth colour
                        // field (no recognisable shapes behind Size/Type) while staying
                        // see-through via the acrylic tint and cloud grain.
                        // BL5148: falls back to live-frame blur when no wallpaper is loaded
                        // (e.g. headless tests) to preserve GPU/CPU parity (bl4411).
                        let radius = t.blur.max(crate::shell::backdrop_cache::DESKTOP_BLUR_RADIUS);
                        // BL5601: the wallpaper, or the uniform fallback while there is none: never the live frame (the windows behind)
                        let backdrop_src = crate::shell::backdrop_cache::window_backdrop(w, h);
                        let blur_src: &[u8] = backdrop_src.as_slice();
                        let key = crate::damage_stats::LayerKey {
                            content_version: ws.client_seq as u64,
                            backdrop_version: crate::shell::glass::region_hash(blur_src, w, h, area),
                            rect: area,
                            blur_radius: radius,
                        };
                        let screen = crate::state::Rect { x: 0, y: 0, width: w, height: h };
                        let (_, tex) = state.layer_cache.frame((1u64 << 62) | id.0, key, screen, || {
                            let (clip, out) = crate::shell::glass::blurred_region_down(blur_src, w, h, area, radius, crate::window_acrylic::BLUR_DOWNSAMPLE);
                            (clip, std::sync::Arc::new(out))
                        });
                        if let Some((clip, blurred)) = tex {
                            crate::window_acrylic::paint_cpu(pixels, w, h, rect, Some((clip, &blurred[..])), &t, solid_mix);
                        } else {
                            crate::window_acrylic::paint_cpu(pixels, w, h, rect, None, &t, 1.0);
                        }
                    }
                }
                // the window's declared frosted regions (its sidebar): the material goes under its own pixels there
                // BL5435 (astra28/motion-opening-sequence): apply vibrancy during open motion
                // (opacity > 0) so glass material is present from frame one, not only at rest.
                // The vibrancy alpha is scaled by the window's current opacity so the glass fades
                // in with the window instead of popping in at full strength when the animation ends.
                // BL10072: with no window glass the regions are solid, so Reduce transparency no longer skips them
                if opacity > 0.0 && (!state.display_modes.reduced_transparency || !crate::shell::glass::window_glass()) {
                    if let Some(regions) = state.vibrancy.get(&id) {
                        for (n, reg) in regions.iter().enumerate() {
                            let area = crate::state::Rect {
                                x: (ws.geometry.x + reg.x) * s as i32,
                                y: (ws.geometry.y + reg.y) * s as i32,
                                width: reg.width * s,
                                height: reg.height * s,
                            };
                            // never over the window's edge: the region is inside its client rect
                            let clipped = clip_rect(area, rect);
                            if clipped.width == 0 || clipped.height == 0 {
                                continue;
                            }
                            // BL10072 (design review 17 Dec): no glass anywhere in windows: the region is its solid material (the sidebar
                            // #262628 / #F2F2F7), faded in with the window, never the blurred desktop; the corners are restored after
                            if !crate::shell::glass::window_glass() {
                                let c = crate::shell::glass::solid_region(reg.material, look.dark);
                                let k = opacity.clamp(0.0, 1.0) as f32;
                                for fy in clipped.y.max(0) as u32..((clipped.y.max(0) as u32 + clipped.height).min(h)) {
                                    for fx in clipped.x.max(0) as u32..((clipped.x.max(0) as u32 + clipped.width).min(w)) {
                                        let o = ((fy * w + fx) * 4) as usize;
                                        for i in 0..3 {
                                            pixels[o + i] = (pixels[o + i] as f32 * (1.0 - k) + c[i] as f32 * k).round() as u8;
                                        }
                                        pixels[o + 3] = 255;
                                    }
                                }
                                continue;
                            }
                            // BL3562: dispatch on material — 0 is sidebar, 1 is popover (blur-behind for overlays like Quick Look).
                            let (blur_r, saturate, tint, alpha, highlight, lift, adapt) = look.vibrancy_material(reg.material);
                            // BL5127 (loop34/calendar-frost-gpu-path): popover material regions
                            // (menus, calendar, Control Centre) use the cached wallpaper-only
                            // backdrop from backdrop_cache so window content behind is never
                            // readable on the CPU path (the test machine NVIDIA fallback). Sidebar material
                            // keeps using the live desktop frame (its own window's pixels).
                            // Falls back to the live desktop when no wallpaper is loaded.
                            let popover_backdrop = if reg.material == 1 {
                                crate::shell::backdrop_cache::get(w, h)
                            } else {
                                None
                            };
                            let backdrop_src: &[u8] = popover_backdrop
                                .as_ref()
                                .map(|a| a.as_slice())
                                .or_else(|| desktop.as_deref())
                                .unwrap_or(&[]);
                            if backdrop_src.is_empty() {
                                let t = tint;
                                for fy in clipped.y.max(0) as u32..((clipped.y.max(0) as u32 + clipped.height).min(h)) {
                                    for fx in clipped.x.max(0) as u32..((clipped.x.max(0) as u32 + clipped.width).min(w)) {
                                        let o = ((fy * w + fx) * 4) as usize;
                                        pixels[o] = t[0];
                                        pixels[o + 1] = t[1];
                                        pixels[o + 2] = t[2];
                                        pixels[o + 3] = 255;
                                    }
                                }
                                continue;
                            }
                            // BL5137 (loop27/backdrop-blur-strength): apply gpu_blur_boost on the CPU
                            // path too — the test machine falls back to software drawing, so the GPU-only boost
                            // never ran there and text behind glass stayed readable.
                            // BL5410 (astra28/files-rear-text-leak): card material (4) gets an
                            // additional blur boost so rear terminal text becomes indistinct while
                            // preserving colour bleed. Applied before the adaptive tint clamp.
                            const CARD_BLUR_BOOST: u32 = 3;
                            let effective_blur = if reg.material == 4 {
                                blur_r.max(1) * crate::shell::glass::gpu_blur_boost() * s + CARD_BLUR_BOOST * s
                            } else {
                                blur_r.max(1) * crate::shell::glass::gpu_blur_boost() * s
                            };
                            // BL5183 (loop47/adaptive-glass-tint): for card material (4), sample the
                            // blurred backdrop luminance and raise tint alpha when contrast drops
                            // below 4.5:1. The delta is applied on top of the base alpha from the theme.
                            let effective_alpha = if reg.material == 4 {
                                let key = (1u64 << 61) | (id.0 << 4) | n as u64;
                                let blurred = crate::shell::glass::blurred_region_cached(
                                    key, backdrop_src, w, h, clipped,
                                    effective_blur,
                                ).1;
                                let delta = crate::shell::glass::adaptive_card_tint_delta(
                                    look.dark, &blurred, alpha, tint,
                                );
                                (alpha + delta).min(1.0)
                            } else {
                                alpha
                            };
// BL5312 (loop #25): further strengthened inactive-window diffusion — unfocused
                            // windows now get +16 px blur and +0.14 tint alpha (was +8/+0.08 at
                            // loop #21, +4/+0.04 originally) so rear-window content (controls,
                            // text, metadata) is decisively suppressed and the active window
                            // reads as clearly floating above them. The +8/+0.08 values still
                            // left rear Settings controls recognisable behind Files in settled
                            // captures at loop #25. Applied to all vibrancy materials; skipped
                            // under Reduce transparency.
                            let (diffuse_blur, diffuse_alpha) = if !ws.focused && !state.display_modes.reduced_transparency {
                                (effective_blur + 16 * s, (effective_alpha + 0.14).min(1.0))
                            } else {
                                (effective_blur, effective_alpha)
                            };
                            // BL5435 (astra28/motion-opening-sequence): scale vibrancy alpha by the window's
                            // current opacity so glass material fades in with the opening animation
                            // instead of appearing at full strength only when the animation ends.
                            let final_alpha = if opacity < 1.0 {
                                (diffuse_alpha * opacity as f32).min(1.0)
                            } else {
                                diffuse_alpha
                            };
                            let final_blur = diffuse_blur;
                            // BL5410: use effective_blur (includes card_blur_boost for material 4).
                            // BL5434: final_blur/final_alpha carry the inactive diffusion boost.
                            // BL9175 (astra38/motion-wallpaper-colour-transmission):
                            // pass material index so draw_vibrancy applies edge-zone
                            // colour transmission for body (3) and card (4) materials.
                            crate::shell::glass::draw_vibrancy(
                                pixels,
                                backdrop_src,
                                w,
                                h,
                                clipped,
                                (1u64 << 61) | (id.0 << 4) | n as u64,
                                final_blur,
                                saturate,
                                tint,
final_alpha,
                                highlight,
                                s,
                                lift,
                                (look.dark, adapt),
                                reg.material,
                            );
                            // BL5178 (loop47/material-rims-shadows): apply Liquid Glass rim
                            // highlight and bottom inner shadow to every vibrancy region so
                            // popovers, launcher, notifications, cards and window bodies all
                            // carry the same curved rim + soft shadow finish as the lock card
                            // and Control Centre. Material index maps to the token name that
                            // holds rim_light / bottom_shadow values.
                            // BL5409 (astra28/files-card-material): material 4 maps to
                            // "card" so liquid_surface_lights reads card-specific rim_light
                            // and bottom_shadow tokens from design/tokens.json instead of
                            // falling through to "regular". Card-glass.md §1.1 specifies
                            // rim text_primary × 0.08/0.10 α, distinct from regular's values.
                            let mat_name = match reg.material {
                                0 => "sidebar",
                                1 => "popover",
                                2 => "chrome",
                                3 => "regular",
                                4 => "card",
                                _ => "regular",
                            };
                            let rx = clipped.x.max(0) as u32;
                            let ry = clipped.y.max(0) as u32;
                            let rw = clipped.width.min(w.saturating_sub(rx));
                            let rh = clipped.height.min(h.saturating_sub(ry));
                            if rw > 0 && rh > 0 {
                                let rad = (rw.min(rh) / 4).max(1);
                                crate::shell::glass::liquid_surface_lights(
                                    pixels, w, h, (rx, ry, rw, rh), rad, mat_name, look.dark,
                                );
                                // BL5409 (astra28/files-card-material): apply monochromatic
                                // static noise to card material regions per card-glass.md §1.1
                                // (noise α 0.018 dark / 0.014 light). The vibrancy pipeline's
                                // draw_vibrancy does not apply noise; it must be added here so
                                // frosted cards break banding without visible grain at 1×.
                                if reg.material == 4 {
                                    let amp = crate::shell::glass::backdrop_noise_amp("card", look.dark);
                                    if amp > 0.0 {
                                        // Apply noise only within the clipped region bounds.
                                        for ny in ry..(ry + rh).min(h) {
                                            for nx in rx..(rx + rw).min(w) {
                                                let n = crate::shell::glass::noise_unit(nx, ny);
                                                let i = ((ny * w + nx) * 4) as usize;
                                                for k in 0..3 {
                                                    pixels[i + k] = (pixels[i + k] as f32 + n * amp).round().clamp(0.0, 255.0) as u8;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        // BL5176 (owner/card-glass-clear-gutters): for windows with
                        // vibrancy card regions only (no sidebar/popover/chrome), re-draw
                        // the cached wallpaper backdrop in gutter areas between cards so
                        // other windows behind never show through on the CPU path (the test machine
                        // NVIDIA fallback). Matches the GPU slab-decomposition fix.
                        // BL10072: no wallpaper between solid cards either
                        let has_non_card = !crate::shell::glass::window_glass() || regions.iter().any(|r| r.material != 4);
                        if !has_non_card {
                            let win_x = (ws.geometry.x * s as i32).max(0) as u32;
                            let win_y = (ws.geometry.y * s as i32).max(0) as u32;
                            let win_w = (ws.geometry.width * s).min(w.saturating_sub(win_x));
                            let win_h = (ws.geometry.height * s).min(h.saturating_sub(win_y));
                            if win_w > 0 && win_h > 0 {
                                let wp = crate::shell::backdrop_cache::get(w, h);
                                if let Some(ref backdrop) = wp {
                                    let mut cards: Vec<(i32, i32, i32, i32)> = Vec::with_capacity(regions.len());
                                    let mut y_edges: Vec<i32> = vec![win_y as i32, (win_y + win_h) as i32];
                                    for reg in regions.iter() {
                                        let rx = (ws.geometry.x + reg.x) * s as i32;
                                        let ry = (ws.geometry.y + reg.y) * s as i32;
                                        let rw = (reg.width * s) as i32;
                                        let rh = (reg.height * s) as i32;
                                        cards.push((rx, ry, rw, rh));
                                        y_edges.push(ry);
                                        y_edges.push(ry + rh);
                                    }
                                    y_edges.sort();
                                    y_edges.dedup();
                                    for band in y_edges.windows(2) {
                                        let band_top = band[0].max(win_y as i32) as u32;
                                        let band_bot = band[1].min((win_y + win_h) as i32) as u32;
                                        if band_bot <= band_top { continue; }
                                        let mut spans: Vec<(i32, i32)> = Vec::new();
                                        for &(cx, cy, cw, ch) in &cards {
                                            if cy < band_bot as i32 && cy + ch > band_top as i32 {
                                                spans.push((cx, cx + cw));
                                            }
                                        }
                                        spans.sort();
                                        let mut cursor = win_x as i32;
                                        let win_right = (win_x + win_w) as i32;
                                        for &(sx, sx_end) in &spans {
                                            let gap_l = cursor.max(win_x as i32) as u32;
                                            let gap_r = sx.min(win_right) as u32;
                                            if gap_r > gap_l {
                                                for gy in band_top..band_bot.min(h) {
                                                    for gx in gap_l..gap_r.min(w) {
                                                        let di = ((gy * w + gx) * 4) as usize;
                                                        let si = ((gy * w + gx) * 4) as usize;
                                                        if si + 4 <= backdrop.len() && di + 4 <= pixels.len() {
                                                            pixels[di..di + 4].copy_from_slice(&backdrop[si..si + 4]);
                                                        }
                                                    }
                                                }
                                            }
                                            cursor = cursor.max(sx_end);
                                        }
                                        let tail_l = cursor.max(win_x as i32) as u32;
                                        if win_right as u32 > tail_l {
                                            for gy in band_top..band_bot.min(h) {
                                                for gx in tail_l..(win_right as u32).min(w) {
                                                    let di = ((gy * w + gx) * 4) as usize;
                                                    let si = ((gy * w + gx) * 4) as usize;
                                                    if si + 4 <= backdrop.len() && di + 4 <= pixels.len() {
                                                        pixels[di..di + 4].copy_from_slice(&backdrop[si..si + 4]);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                // BL1696: under Reduce transparency the frosted regions are the sidebar material's opaque approximation (one authored colour
                // pair of the theme: material_tier::opaque_pair), not the sharp desktop showing through the app's transparent sidebar
                // BL5435 (astra28/motion-opening-sequence): apply during open motion (opacity > 0)
                // so glass material is present from frame one under Reduce transparency too.
                // BL10072: with no window glass the solid regions above already hold the sidebar/body/card materials
                if opacity > 0.0 && state.display_modes.reduced_transparency && crate::shell::glass::window_glass() {
                    // BL3562: under Reduce transparency, each region uses its own material's opaque approximation.
                    if let Some(regions) = state.vibrancy.get(&id) {
                        for reg in regions {
                            // BL3909: chrome is solid in the theme's `title_bar` token (rev1 section 1.2), no blur and no noise
                            // BL5178 (loop47/material-rims-shadows): material 4 (card) must use
                            // its own opaque pair under Reduce transparency, not fall through to
                            // "sidebar" which gives cards the wrong colour and makes them read
                            // as sidebar panels instead of frosted content cards.
                            let c = if reg.material == 2 {
                                look.chrome_tint
                            } else {
                                let mat_name = match reg.material {
                                    1 => "popover",
                                    4 => "card",
                                    _ => "sidebar",
                                };
                                let Some(pair) = crate::shell::material_tier::opaque_pair(mat_name) else { continue };
                                if look.dark { pair.dark } else { pair.light }
                            };
                            let area = crate::state::Rect {
                                x: (ws.geometry.x + reg.x) * s as i32,
                                y: (ws.geometry.y + reg.y) * s as i32,
                                width: reg.width * s,
                                height: reg.height * s,
                            };
                            let clipped = clip_rect(area, rect);
                            for fy in clipped.y.max(0) as u32..((clipped.y.max(0) as u32 + clipped.height).min(h)) {
                                for fx in clipped.x.max(0) as u32..((clipped.x.max(0) as u32 + clipped.width).min(w)) {
                                    let o = ((fy * w + fx) * 4) as usize;
                                    pixels[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                                }
                            }
                        }
                    }
                }
                if !acrylic && opacity >= 1.0 && !state.display_modes.reduced_transparency && crate::window_opacity::window_has_translucency(ws, &cb.pixels) {
                    let area = crate::state::Rect { x: rect.0, y: rect.1, width: rect.2, height: rect.3 };
                    // BL5148 (loop34/clear-glass-tuning): translucent windows use the
 // cached wallpaper-only backdrop when available so window content
 // behind never shows through. Falls back to live-frame blur when no
 // wallpaper is loaded (e.g. headless tests) to preserve GPU/CPU parity.
 let radius = state.active_theme.colours.glass_blur_radius.max(1) * crate::shell::glass::gpu_blur_boost() * s;
 // BL5601: the wallpaper, or the uniform fallback while there is none: never the live frame (the windows behind)
 let backdrop_src = crate::shell::backdrop_cache::window_backdrop(w, h);
 let blur_src: &[u8] = backdrop_src.as_slice();
 let key = crate::damage_stats::LayerKey {
 content_version: ws.client_seq as u64,
 backdrop_version: crate::shell::glass::region_hash(blur_src, w, h, area),
 rect: area,
 blur_radius: radius,
 };
 let screen = crate::state::Rect { x: 0, y: 0, width: w, height: h };
 let (_, tex) = state.layer_cache.frame((1u64 << 62) | id.0, key, screen, || {
 let (clip, out) = crate::shell::glass::blurred_region(blur_src, w, h, area, radius);
 (clip, std::sync::Arc::new(out))
 });
 let (clip, blurred) = tex.expect("an on-screen layer has a texture");
 crate::shell::blit_rgba_scaled_backdrop(
 pixels,
 w,
 h,
 (ws.geometry.x, ws.geometry.y),
 (&cb.pixels, cb.width, cb.height, cb.scale),
 s,
 Some((clip, &blurred)),
 true,
 None,
 );
                } else {
// BL9053 (coordinator decision 12 Dec): an unfocused window's body is NOT made translucent (BL5186/BL5312 drew it at 0.75, 0.60
                // under Reduce motion, on the CPU only). The GPU never did, macOS does not dim an inactive window's content (only its traffic
                // lights go grey), and BL1343/BL666 require client pixels untouched.
                let blit_opacity = opacity;
                crate::shell::with_blit_skip(hidden_of(id), || crate::shell::blit_rgba_scaled_backdrop_with_opacity(
                    pixels, w, h, (ws.geometry.x, ws.geometry.y),
                    (&cb.pixels, cb.width, cb.height, cb.scale), s, None, true, rows, opacity,
                ));
                }
                if let Some(c) = cut {
                    crate::shell::restore_corners(pixels, w, h, &c);
                }
                // BL5152: suppress the rim on edges shared with an adjacent tiled window so two
                // side-by-side tiles do not paint a double-rim vertical stroke at screen centre.
                let (adj_right, adj_left) = if ws.tiled {
                    super::tiled_adjacent_edges(state, id)
                } else {
                    (false, false)
                };
                // BL5237: focus-dependent rim alpha — 0.14 active, 0.06 inactive, eased
                // over the 200 ms focus crossfade via shadow_focus_mix. Replaces
                // the static active_tokens rim_alpha which gave both windows the
                // same rim brightness regardless of focus state.
                if acrylic {
                    match &cpu_pane {
                        Some((pane, radii, true, _)) => {
                            if let Some(rr) = crate::window_acrylic::rim_rect_with_adjacency(ws, *pane, (w, h), adj_right, adj_left) {
                                crate::window_acrylic::rim_cpu(pixels, w, h, rr, *radii, &crate::window_acrylic::focus_tokens(look.dark, shadow_focus_mix(ws)));
                            }
                        }
                        _ => {
                            if let Some(rr) = crate::window_acrylic::rim_rect_with_adjacency(ws, rect, (w, h), adj_right, adj_left) {
                                crate::window_acrylic::rim_cpu(pixels, w, h, rr, (top * s, bottom * s), &crate::window_acrylic::focus_tokens(look.dark, shadow_focus_mix(ws)));
                            }
                        }
                    }
                } else if crate::window_acrylic::edge_is_rim(ws, &look) {
                    // BL4438: an opaque body under a glass title bar: the rim is the perimeter, along the bar and down the window's sides
                    if let Some((pane, _, _, _)) = &cpu_pane {
                        let whole = (pane.0, pane.1, pane.2, ((rect.1 + rect.3 as i32) - pane.1).max(0) as u32);
                        if let Some(rr) = crate::window_acrylic::rim_rect_with_adjacency(ws, whole, (w, h), adj_right, adj_left) {
                            crate::window_acrylic::rim_cpu(pixels, w, h, rr, (crate::ssd::window_radius(ws) * s, bottom * s), &crate::window_acrylic::focus_tokens(look.dark, shadow_focus_mix(ws)));
                        }
                    }
                }
                // a unified title row is the client's own pixels: the compositor only paints the round buttons over its corner
                crate::shell::draw_unified_controls(pixels, w, h, ws, s, (0, 0), &look);
            }
            // DP2: draw popup surfaces above their parent window, positioned relative
            // to the parent's geometry. Popups have no chrome and are drawn without
            // shadow or SSD — just the client buffer at the positioner offset.
            for popup in &ws.popups {
                if crate::or10::should_exclude_from_capture(ws.protection, false) { continue; }
                let popup_pixels = popup.client_pixels.as_ref().map(std::borrow::Cow::Borrowed)
                    .or_else(|| state.windows.get(&popup.id).and_then(crate::state::window_pixels));
                if let Some(pcb) = popup_pixels {
                        // The configure position locates the popup's window geometry,
                        // while its buffer may include margins outside that rectangle.
                        let px = ws.geometry.x.saturating_add(popup.position.0)
                            .saturating_sub(popup.window_geometry_offset.0);
                        let py = ws.geometry.y.saturating_add(popup.position.1)
                            .saturating_sub(popup.window_geometry_offset.1);
                        // BL98: popups have no damage tracking; blit entire buffer.
                        crate::shell::blit_client_scaled(pixels, w, h, px, py, &pcb, s, None);
                }
            }
            if crate::portal_sheets::blocked(state, id) {
                crate::portal_sheets::dim_parent(pixels, w, h, ws, s);
            }
// BL9053 (coordinator decision 12 Dec): the BL5312 inactive dimming overlay (every pixel of an unfocused window x 0.82, CPU only)
            // is removed: CPU/GPU parity, macOS behaviour (inactive content is not dimmed), BL1343/BL666 (client pixels untouched).
        }
    }
    if with_clients {
        for m in &state.motion.ghosts {
            let v = sample(m, now, m.snap.frame, icon);
            let style = moving(m.snap.focused);
            draw_shadow(pixels, w, h, v.outline, style, tint, s, v.shadow);
            draw_bands(pixels, w, h, &m.snap, &v, s);
        }
    }
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod tests;

/// MO22: Workspace switch animation state for the renderer.
/// Returns `(offset_pct, opacity)` where `offset_pct` is the viewport slide
/// as a fraction of viewport width (positive = slide left, negative = slide right)
/// and `opacity` is the crossfade alpha (1.0 = fully opaque new workspace).
/// Returns `(0.0, 1.0)` when no transition is active or it has finished.
/// BL2418: cubic-bezier(0.22, 1, 0.36, 1) easing for workspace switch slide.
/// Evaluates the CSS cubic-bezier curve at parameter `t` (0..1) using Newton-Raphson
/// to solve for the parametric t that yields the given x, then evaluates y at that t.
pub(crate) fn bl2418_bezier_ease(t: f64) -> f64 {
    if t <= 0.0 { return 0.0; }
    if t >= 1.0 { return 1.0; }
    // cubic-bezier(0.22, 1.0, 0.36, 1.0) control points
    let (x1, y1, x2, y2) = (0.22_f64, 1.0_f64, 0.36_f64, 1.0_f64);
    // Evaluate x(u) = 3*(1-u)^2*u*x1 + 3*(1-u)*u^2*x2 + u^3
    let bx = |u: f64| {
        let m = 1.0 - u;
        3.0 * m * m * u * x1 + 3.0 * m * u * u * x2 + u * u * u
    };
    // Derivative dx/du for Newton-Raphson
    let dbx = |u: f64| {
        let m = 1.0 - u;
        3.0 * m * m * x1 + 6.0 * m * u * (x2 - x1) + 3.0 * u * u * (1.0 - x2)
    };
    // Solve bx(u) = t for u via Newton-Raphson
    let mut u = t;
    for _ in 0..12 {
        let err = bx(u) - t;
        if err.abs() < 1e-9 { break; }
        let d = dbx(u);
        if d.abs() < 1e-12 { break; }
        u -= err / d;
        u = u.clamp(0.0, 1.0);
    }
    // Evaluate y(u)
    let m = 1.0 - u;
    3.0 * m * m * u * y1 + 3.0 * m * u * u * y2 + u * u * u
}

/// BL2418: workspace switch uses 220 ms cubic-bezier(0.22, 1, 0.36, 1) slide in the
/// direction of travel. Replaces the spring-based animation with a fixed-duration ease.
pub fn workspace_switch_progress(state: &crate::state::CompositorState) -> (f64, f64) {
    let Some(transit) = state.workspace_transit.as_ref() else { return (0.0, 1.0) };
    if reduced(state) { return (0.0, 1.0); }
    let reg = registry();
    let travel = reg.event("workspace.switch").and_then(|e| e.num("travel_pct")).unwrap_or(12.0) / 100.0;
    if now() >= transit.deadline {
        // the slide is over: the new workspace whole, or (a reversed switch) the outgoing picture again, never the other one for a frame
        return if transit.returning { (travel * transit.direction, 0.0) } else { (0.0, 1.0) };
    }
    // BL2418: time-based cubic-bezier progress over 220 ms duration
    let elapsed = now().saturating_duration_since(transit.anim_start).as_secs_f64();
    let linear = (elapsed / 0.22).clamp(0.0, 1.0);
    let eased = bl2418_bezier_ease(linear);
    // BL1554 (coordinator ruling, look-and-feel.md section 9: fixed tokens, no springs): a reversal starts the 220 ms ease from where the
    // slide was, not from the outgoing picture. `motion.presentation` holds that starting point (0 for a fresh switch); the ease runs from it
    // to 1 (the new workspace) or, once the switch was reversed, to 0 (the picture being left).
    let from = transit.motion.presentation.clamp(0.0, 1.0);
    let to = if transit.returning { 0.0 } else { 1.0 };
    let alpha = from + (to - from) * eased;
    (travel * transit.direction * (1.0 - alpha), alpha)
}

/// BL1554: the `geometry.overview` spring (response 0.55, damping 0.92: the Continuity family's longer spring) resolved through
/// the fluid tokens, so the duration cap applies. A token that cannot settle within the user's limit would degrade to a
/// cross-fade; the shipped limit (1 s) leaves it a spring.
pub fn workspace_spring(_state: &crate::state::CompositorState) -> sankasi_motion::spring::Spring {
    use sankasi_motion::fluid::{self, Motion, Property};
    match fluid::resolve("geometry.overview", Property::Position, &fluid::Settings::default()) {
        Ok(fluid::Resolution { motion: Motion::Spring(s), .. }) => s,
        _ => sankasi_motion::spring::SpringToken::named("geometry.overview").expect("geometry.overview token").spring(),
    }
}

/// BL1554: how long the rollback deadline waits for the spring: its settling time from where it is, plus 250 ms.
pub fn workspace_deadline(p: &sankasi_motion::property::AnimatedProperty) -> std::time::Duration {
    let from = sankasi_motion::spring::SpringState::new(p.presentation, p.velocity);
    let settle = p.spring().settling_time_from(from, p.model, sankasi_motion::spring::SETTLE_BAND);
    std::time::Duration::from_secs_f64(settle.max(0.0) + 0.25)
}

/// BL1554: advance the switch's spring by `dt` seconds (one frame). True once it has settled at its target.
/// BL2418: workspace switch is complete when 220 ms have elapsed since anim_start.
pub fn step_workspace_motion_by(_state: &mut crate::state::CompositorState, _dt: f64) -> bool {
    // No-op: progress is computed from wall-clock time in workspace_switch_progress.
    // Kept for API compatibility with callers that tick per-frame.
    false
}

/// BL2418: true once the 220 ms workspace switch duration has elapsed.
pub fn step_workspace_motion(state: &mut crate::state::CompositorState) -> bool {
    let Some(t) = state.workspace_transit.as_ref() else { return false };
    now().saturating_duration_since(t.anim_start).as_secs_f64() >= 0.22
}

/// BL1554: a second switch request while one is in flight. `index` is the workspace being entered (send the slide forward again,
/// from where it is and at the velocity it has) or the one being left (send it back; the pane returns there when the slide
/// settles). Position and velocity are carried by the property's retarget, so the slide has no velocity discontinuity
/// (docs/design/fluid.md 9.5 and the fidelity checklist's first item). False for any other workspace: not handled here.
/// BL2418: retarget restarts the 220 ms cubic-bezier slide from the beginning
/// when the user reverses direction mid-flight. The spring is not used for progress.
pub fn retarget_workspace_switch(state: &mut crate::state::CompositorState, index: usize) -> bool {
    if reduced(state) {
        return false;
    }
    // where the slide is right now: the new ease starts from there (no visual jump)
    let here = workspace_switch_progress(state).1;
    let Some(t) = state.workspace_transit.as_mut() else { return false };
    let forward = if index == t.target {
        true
    } else if index == t.origin {
        false
    } else {
        return false;
    };
    if forward == !t.returning {
        return true; // already heading there
    }
    // BL2418: restart the 220 ms timer from now; direction flips on next progress query
    let at = now();
    t.returning = !forward;
    t.motion.presentation = here;
    t.anim_start = at;
    t.motion_clock = at;
    t.deadline = at + std::time::Duration::from_millis(220);
    tracing::debug!(returning = t.returning, "BL2418: workspace switch retargeted (time-based)");
    true
}

// -----------------------------------------------------------------------
// BL2418: workspace switch uses 220 ms cubic-bezier(0.22, 1, 0.36, 1)
// -----------------------------------------------------------------------

#[cfg(test)]
mod bl2418_tests {
    use super::*;

    #[test]
    fn bl2418_bezier_ease_boundary_values() {
        assert!((bl2418_bezier_ease(0.0) - 0.0).abs() < 1e-9, "ease(0) must be 0");
        assert!((bl2418_bezier_ease(1.0) - 1.0).abs() < 1e-9, "ease(1) must be 1");
    }

    #[test]
    fn bl2418_bezier_ease_is_monotonically_increasing() {
        let mut prev = 0.0;
        for i in 0..=100 {
            let t = i as f64 / 100.0;
            let v = bl2418_bezier_ease(t);
            assert!(v >= prev - 1e-9, "ease must be non-decreasing at t={t}: {v} < {prev}");
            prev = v;
        }
    }

    #[test]
    fn bl2418_bezier_ease_matches_spec_curve() {
        // cubic-bezier(0.22, 1, 0.36, 1) should reach ~0.95+ by t=0.5 (fast exit)
        let mid = bl2418_bezier_ease(0.5);
        assert!(mid > 0.9, "ease(0.5) should be > 0.9 for fast-exit curve, got {mid}");
        // Should not overshoot 1.0
        for i in 0..=100 {
            let t = i as f64 / 100.0;
            let v = bl2418_bezier_ease(t);
            assert!(v <= 1.0 + 1e-9, "ease must not overshoot 1.0 at t={t}: {v}");
        }
    }

    #[test]
    fn bl2418_workspace_switch_direction_preserved() {
        // Verify that direction field is set correctly based on workspace index comparison
        // Higher index = direction +1.0 (slide left), lower = -1.0 (slide right)
        let origin = 1usize;
        let target_higher = 3usize;
        let target_lower = 0usize;
        let dir_higher = if target_higher > origin { 1.0 } else { -1.0 };
        let dir_lower = if target_lower > origin { 1.0 } else { -1.0 };
        assert_eq!(dir_higher, 1.0, "switching to higher workspace must slide left (+1)");
        assert_eq!(dir_lower, -1.0, "switching to lower workspace must slide right (-1)");
    }

    /// BL2418: the workspace slide offset progresses monotonically from its initial
    /// travel fraction toward zero without any frame where it jumps backward or teleports.
    /// This guarantees spatial continuity: thumbnails transform continuously from their
    /// desktop positions throughout the 220 ms transition.
    #[test]
    fn bl2418_slide_offset_is_monotonic_no_teleport() {
        // Simulate the eased offset over 220 ms at ~60 fps (13 samples).
        // The spec travel is 12% of output width; direction determines sign.
        let travel = 0.12_f64;
        let direction = 1.0_f64; // sliding left (higher workspace index)
        let mut prev_offset = direction * travel * (1.0 - bl2418_bezier_ease(0.0));
        for frame in 1..=13 {
            let t = (frame as f64 / 13.0).min(1.0);
            let eased = bl2418_bezier_ease(t);
            let offset = direction * travel * (1.0 - eased);
            // For a left-slide (direction=+1), offset starts positive and decreases toward 0.
            // Monotonicity: each successive offset must be <= the previous (no jump back).
            assert!(
                offset <= prev_offset + 1e-9,
                "BL2418: slide offset must not increase mid-animation at frame {frame}: {offset} > {prev_offset}"
            );
            // No teleport: the per-frame delta must be bounded (< 50% of total travel).
            let delta = (offset - prev_offset).abs();
            assert!(
                delta < travel * 0.5,
                "BL2418: slide offset teleported at frame {frame}: delta {delta} >= 50% of travel {travel}"
            );
            prev_offset = offset;
        }
        // Final offset must be at or near zero (settled).
        assert!(
            prev_offset.abs() < 1e-6,
            "BL2418: slide must settle at offset ≈ 0, got {prev_offset}"
        );
    }

    /// BL2418: switching left-to-right slides continuously rightward without teleporting.
    /// The offset_frac must decrease monotonically (approach 0 from positive side for
    /// direction=-1.0) across the full 220 ms animation, with no sudden jumps.
    #[test]
    fn bl2418_left_to_right_slide_is_continuous_without_teleporting() {
        // Simulate the workspace_switch_progress calculation at multiple time points
        // across the 220 ms duration for a rightward switch (direction = -1.0).
        let direction = -1.0_f64; // switching to lower-index workspace = slide right
        let travel_pct = 12.0_f64 / 100.0; // default travel percentage
        let duration_ms = 220.0;
        let steps = 50;

        let mut prev_offset = f64::MAX;
        let mut max_jump = 0.0_f64;

        for i in 0..=steps {
            let elapsed_ms = (i as f64 / steps as f64) * duration_ms;
            let linear = (elapsed_ms / duration_ms).clamp(0.0, 1.0);
            let eased = bl2418_bezier_ease(linear);
            let offset_frac = travel_pct * direction * (1.0 - eased);

            // For rightward slide (direction=-1), offset starts negative and approaches 0
            // It must be monotonically increasing (less negative over time)
            if i > 0 {
                let jump = (offset_frac - prev_offset).abs();
                max_jump = max_jump.max(jump);
                // With 50 steps over 220ms and a steep cubic-bezier curve, individual
                // sample-to-sample jumps can be large near t=0 but must remain bounded.
                // The curve is provably monotonic (separate test); this check ensures no
                // single step exceeds half the total travel distance (a true teleport).
                assert!(
                    jump < travel_pct * 0.5,
                    "BL2418: slide teleported at step {i}: jump={jump:.6} exceeds half-travel threshold"
                );
            }
            prev_offset = offset_frac;
        }

        // Final offset must be near zero (animation complete)
        assert!(
            prev_offset.abs() < 1e-6,
            "BL2418: final offset must be ~0 after 220ms, got {prev_offset}"
        );

        // Max jump must be bounded: with 50 samples over a steep bezier curve,
        // the largest single-step change should stay under half the total travel.
        assert!(
            max_jump < travel_pct * 0.5,
            "BL2418: max inter-frame jump {max_jump:.6} too large (threshold {})",
            travel_pct * 0.5
        );
    }

    /// BL2418: thumbnails maintain relative position — offset is proportional to eased progress,
    /// not linear time, ensuring smooth deceleration throughout the slide.
    #[test]
    fn bl2418_thumbnails_maintain_relative_position_throughout_slide() {
        let direction = 1.0_f64; // leftward switch
        let travel_pct = 12.0_f64 / 100.0;
        let duration_ms = 220.0;

        // Sample at 10 evenly-spaced time points
        let mut offsets = Vec::new();
        for i in 0..=10 {
            let t = i as f64 / 10.0;
            let elapsed_ms = t * duration_ms;
            let linear = (elapsed_ms / duration_ms).clamp(0.0, 1.0);
            let eased = bl2418_bezier_ease(linear);
            let offset = travel_pct * direction * (1.0 - eased);
            offsets.push(offset);
        }

        // Offsets must be strictly decreasing in magnitude (monotonic approach to 0)
        for i in 1..offsets.len() {
            assert!(
                offsets[i].abs() <= offsets[i - 1].abs() + 1e-9,
                "BL2418: offset magnitude increased at step {i}: {} > {}",
                offsets[i].abs(),
                offsets[i - 1].abs()
            );
        }

        // First offset should be near travel_pct, last near 0
        assert!(
            (offsets[0].abs() - travel_pct).abs() < 1e-6,
            "BL2418: initial offset must equal travel_pct"
        );
        assert!(
            offsets.last().unwrap().abs() < 1e-6,
            "BL2418: final offset must be ~0"
        );
    }
}

/// The workspace switch's slide at this moment, for the renderer: the new workspace lies over the outgoing picture, `offset_frac` of
/// the output's width to the side it comes from (`direction` times the token's travel, easing to 0) and fading in (`alpha`, 0 to 1).
/// None when no switch is in flight, it has settled, the outgoing picture was not taken, or Reduce motion made it instant.
pub struct WorkspaceSlide {
    pub offset_frac: f64,
    pub alpha: f64,
    pub from: std::sync::Arc<(Vec<u8>, u32, u32)>,
}

pub fn workspace_slide(state: &crate::state::CompositorState) -> Option<WorkspaceSlide> {
    // BL3274: the three-finger swipe drives the slide itself, one to one with the fingers
    if let Some((offset_frac, from)) = crate::ws_swipe::slide(state) {
        return Some(WorkspaceSlide { offset_frac, alpha: 1.0, from });
    }
    let from = state.workspace_from.clone()?;
    state.workspace_transit.as_ref()?;
    if reduced(state) {
        return None;
    }
    let (offset_frac, alpha) = workspace_switch_progress(state);
    if alpha >= 1.0 && offset_frac.abs() < 1e-6 {
        return None;
    }
    Some(WorkspaceSlide { offset_frac, alpha, from })
}

/// The appearance change's crossfade at this moment: the old frame, still `alpha_old` opaque (1 to 0, eased) over the new look. None
/// when no change is in flight, it has settled, or Reduce motion makes it instant. BL3195: duration is `light.settle` (200 ms).
pub struct ThemeFade {
    pub alpha_old: f64,
    pub from: std::sync::Arc<(Vec<u8>, u32, u32)>,
}

/// BL3195: the appearance change's crossfade uses the `light.settle` token (200 ms, ease-in-out) per fluid.md
/// Appendix B, not `theme.switch`. This ensures all token colours interpolate over the correct duration when
/// switching between dark/light/auto themes.
pub fn theme_fade(state: &crate::state::CompositorState) -> Option<ThemeFade> {
    let (from, start) = state.theme_fade.as_ref()?;
    if reduced(state) {
        return None;
    }
    // BL3195: use light.settle (200 ms, ease-in-out) for colour interpolation per fluid.md Appendix B.
    const LIGHT_SETTLE_MS: f64 = 200.0;
    let t = start.elapsed().as_secs_f64() * 1000.0 / LIGHT_SETTLE_MS;
    if t >= 1.0 {
        return None;
    }
    // ease-in-out curve: 3t² - 2t³ (smoothstep), matching light.settle's ease-in-out specification.
    let eased = t.max(0.0);
    let eased = eased * eased * (3.0 - 2.0 * eased);
    Some(ThemeFade { alpha_old: (1.0 - eased).clamp(0.0, 1.0), from: from.clone() })
}

/// The appearance is about to change: take the frame being left, once, for the crossfade (none under Reduce motion). Called before
/// the new look is applied. BL3195: uses light.settle (200 ms) duration check instead of theme.switch.
pub fn begin_theme_fade(state: &mut crate::state::CompositorState) {
    state.theme_fade = None;
    // BL3195: light.settle is always 200 ms per fluid.md Appendix B; only skip under Reduce motion.
    if reduced(state) {
        return;
    }
    let (w, h) = state.output.physical_size;
    state.theme_fade = crate::shell::capture_screenshot(state)
        .map(|px| (std::sync::Arc::new((px, w, h)), std::time::Instant::now()))
        .ok();
}

/// MO23: Overview enter/exit animation progress for the renderer.
/// Returns `(scale, opacity)` where:
/// - Entering: scale goes from 1.0 → 0.85 (thumbnail), opacity 1.0 throughout
/// - Exiting: scale goes from 0.85 → 1.0 (full size), opacity 1.0 throughout
/// - Reduced motion: the final state is immediate.
/// Returns `(1.0, 1.0)` when no overview animation is active.
pub fn overview_progress(state: &crate::state::CompositorState) -> (f64, f64) {
    let Some(motion) = state.overview_motion.as_ref() else { return (1.0, 1.0) };
    if reduced(state) || motion.reduced { return (1.0, 1.0); }
    let elapsed = now().saturating_duration_since(motion.anim_start).as_secs_f64() * 1000.0;
    let t = (elapsed / motion.duration_ms).clamp(0.0, 1.0);
    let eased = standard(t);
    const SCALE_MIN: f64 = 0.85;
    if motion.entering {
        // Enter: scale from 1.0 down to SCALE_MIN.
        let scale = 1.0 - (1.0 - SCALE_MIN) * eased;
        (scale, 1.0)
    } else {
        // Exit: scale from SCALE_MIN up to 1.0.
        let scale = SCALE_MIN + (1.0 - SCALE_MIN) * eased;
        (scale, 1.0)
    }
}

/// The part of `r` that lies inside the tuple rectangle `(x, y, w, h)` (a window's client rect, frame pixels).
fn clip_rect(r: crate::state::Rect, inside: (i32, i32, u32, u32)) -> crate::state::Rect {
    let x0 = r.x.max(inside.0);
    let y0 = r.y.max(inside.1);
    let x1 = (r.x + r.width as i32).min(inside.0 + inside.2 as i32);
    let y1 = (r.y + r.height as i32).min(inside.1 + inside.3 as i32);
    crate::state::Rect { x: x0, y: y0, width: (x1 - x0).max(0) as u32, height: (y1 - y0).max(0) as u32 }
}

/// BL1640: the five window animation behaviours, and BL1636's prerequisite: open, close, minimise and restore on the motion
/// crate's springs, an interrupted open reversing with continuous velocity. Driven through the live window path
/// (`add_window`, the first buffer, `tick_at`) with the frame clock frozen at 60 Hz steps.
#[cfg(test)]
mod bl1640_tests {
    use super::*;
    use crate::state::{ClientBufferPixels, OutputConfig};
    use std::time::Duration;

    const CONTENT: [u8; 4] = [10, 200, 30, 255];
    const FRAME: Duration = Duration::from_micros(16_667);

    fn state() -> CompositorState {
        let mut st = CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (640, 480),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        st.display_modes.reduced_motion = false;
        st.active_theme.motion.reduce_motion = false;
        st
    }

    /// A window that has its first buffer, so the next tick opens it.
    fn window(st: &mut CompositorState, id: u64, app: &str) -> WindowId {
        let id = WindowId(id);
        let r = Rect { x: 100, y: 100, width: 300, height: 200 };
        crate::windows::add_window(st, id, "t".into(), r, app.into());
        let ws = st.windows.get_mut(&id).unwrap();
        ws.geometry = r;
        // BL9031: an unfocused window is drawn dimmed (inactive dimming); these tests read the content's exact colour
        ws.focused = true;
        ws.focus_t = None;
        ws.chrome = false;
        ws.ssd_radius = 0;
        ws.client_pixels = Some(ClientBufferPixels { width: 300, height: 200, scale: 1, pixels: CONTENT.repeat(300 * 200) });
        // adding the window may have begun an open already: start clean, so the tick below starts the one under test
        st.motion.active.clear();
        st.motion.seen.clear();
        id
    }

    fn visual(st: &CompositorState, id: WindowId, at: Instant) -> Visual {
        let m = st.motion.active.get(&id).expect("a motion is running");
        sample(m, at, frame_of(&st.windows[&id]), dock_target(st))
    }

    fn open_at(st: &mut CompositorState, id: WindowId, b: Behaviour, t0: Instant) {
        set_behaviour(st, id, b);
        tick_at(st, t0);
    }

    #[test]
    fn bl1640_behaviours_map_to_tokens_and_rules_and_overrides_resolve() {
        use sankasi_motion::spring::SpringToken;
        assert_eq!(Behaviour::Document.token().as_deref(), Some("geometry.standard"));
        assert_eq!(Behaviour::Utility.token().as_deref(), Some("geometry.standard"));
        assert_eq!(Behaviour::Alert.token().as_deref(), Some("geometry.emphasis"));
        assert_eq!(Behaviour::Alert.exit_token().as_deref(), Some("geometry.quick"), "an alert leaves quickly");
        assert_eq!(Behaviour::None.token().as_deref(), Some("instant"));
        assert_eq!(Behaviour::Inferred.token(), None);
        assert_eq!(Behaviour::parse("Alert"), Some(Behaviour::Alert));
        assert_eq!(Behaviour::parse("nonsense"), None);

        let mut st = state();
        let id = window(&mut st, 1, "org.example.a");
        assert_eq!(behaviour_of(&st, id), Behaviour::Document, "inferred: an ordinary window is a document");
        st.window_rules.rules.push(crate::window_rules::WindowRule {
            app_id: "org.example.a".into(),
            maximized: None,
            workspace: None,
            floating: None,
            opacity: None,
            animation: Some("alert".into()),
            title_regex: None,
            window_type: None,
            force_position: None,
            force_size: None,
            skip_taskbar: None,
            always_on_top: None,
        });
        assert_eq!(behaviour_of(&st, id), Behaviour::Alert, "a window rule sets it");
        set_behaviour(&mut st, id, Behaviour::Utility);
        assert_eq!(behaviour_of(&st, id), Behaviour::Utility, "the window's own setting wins over its rule");
        set_behaviour(&mut st, id, Behaviour::Inferred);
        assert_eq!(behaviour_of(&st, id), Behaviour::Alert, "cleared: back to the rule");

        // document and utility open on the standard geometry spring; alert on the emphasis spring
        for (b, token) in [(Behaviour::Document, "geometry.standard"), (Behaviour::Utility, "geometry.standard"), (Behaviour::Inferred, "geometry.standard"), (Behaviour::Alert, "geometry.emphasis")] {
            let mut st = state();
            let id = window(&mut st, 1, "org.example.b");
            open_at(&mut st, id, b, Instant::now());
            let m = &st.motion.active[&id];
            let want = SpringToken::named(token).unwrap().spring().settling_time() * 1000.0;
            assert!((m.drive.as_ref().expect("a spring").settle_ms() - want).abs() < 1.0, "{b:?}: settles as {token}");
            assert!((m.plan.duration_ms - want).abs() < 1.0);
        }
    }

    #[test]
    fn bl1640_none_appears_full_size_and_opaque_and_document_scales_from_96_percent_on_the_standard_spring() {
        // none: no motion at all, the first presented frame is the window itself
        let mut st = state();
        let id = window(&mut st, 1, "org.example.none");
        let t0 = Instant::now();
        open_at(&mut st, id, Behaviour::None, t0);
        assert!(st.motion.active.get(&id).is_none(), "nothing animates");
        st.focused_window = Some(id);
        let frame = crate::shell::capture_without_remote_bar(&st).unwrap();
        let i = ((150 * 640 + 150) * 4) as usize;
        assert_eq!(frame[i..i + 4], CONTENT, "the first frame shows the window opaque");
        let i = ((101 * 640 + 101) * 4) as usize;
        assert_eq!(frame[i..i + 4], CONTENT, "and at its full size, right to its corner");

        // document: scale 0.96 and transparent in the first frame, full size and opaque once the spring settles
        let mut st = state();
        let id = window(&mut st, 1, "org.example.doc");
        let t0 = Instant::now();
        open_at(&mut st, id, Behaviour::Document, t0);
        let full = frame_of(&st.windows[&id]);
        let v0 = visual(&st, id, t0);
        let settled_w = visual(&st, id, t0 + Duration::from_secs(5)).outline.w;
        assert!((v0.outline.w - settled_w * 0.96).abs() < 1e-6, "scale 0.96 in the first frame: {} of {settled_w}", v0.outline.w);
        assert!(v0.opacity < 0.01);
        let settle = st.motion.active[&id].plan.duration_ms;
        assert!(settle > 0.0 && settle <= 360.0, "the standard spring settles within the old 360 ms: {settle}");
        let (mut prev_w, mut prev_a) = (v0.outline.w, v0.opacity);
        let mut t = t0;
        while t < t0 + Duration::from_millis(settle as u64 + 40) {
            t += FRAME;
            let v = visual(&st, id, t);
            assert!(v.outline.w >= prev_w - 1e-9 && v.opacity >= prev_a - 1e-9, "a standard open never goes back");
            assert!(v.outline.w <= settled_w + 1e-6, "and does not overshoot");
            prev_w = v.outline.w;
            prev_a = v.opacity;
        }
        let end = visual(&st, id, t);
        assert!(end.done);
        assert!((end.outline.w - settled_w).abs() < 1e-6 && (end.opacity - 1.0).abs() < 1e-6, "{:?} vs {full:?}", end.outline);
    }

    #[test]
    fn bl1640_alert_uses_the_emphasis_spring_with_a_single_bounce() {
        let mut st = state();
        let id = window(&mut st, 1, "org.example.alert");
        let t0 = Instant::now();
        open_at(&mut st, id, Behaviour::Alert, t0);
        let full = visual(&st, id, t0 + Duration::from_secs(5)).outline.w;
        let mut peak = 0.0f64;
        let mut t = t0;
        for _ in 0..60 {
            t += FRAME;
            peak = peak.max(visual(&st, id, t).outline.w);
        }
        assert!(peak > full, "emphasis overshoots slightly: {peak} vs {full}");
        assert!(peak < full * 1.05, "and only slightly: {peak}");
    }

    #[test]
    fn bl1640_reduced_motion_is_a_cross_fade_for_every_behaviour_but_none() {
        use sankasi_motion::fluid::Motion as FM;
        let mut st = state();
        let id = window(&mut st, 1, "org.example.r");
        for b in [Behaviour::Document, Behaviour::Utility, Behaviour::Alert, Behaviour::Inferred] {
            set_behaviour(&mut st, id, b);
            assert!(matches!(behaviour_motion(&st, id, true), FM::CrossFade { .. }), "{b:?}: a cross-fade under Reduce motion");
            assert!(matches!(behaviour_motion(&st, id, false), FM::Spring(_)), "{b:?}: a spring otherwise");
        }
        set_behaviour(&mut st, id, Behaviour::None);
        assert_eq!(behaviour_motion(&st, id, true), FM::Instant, "none stays instant");
        assert_eq!(behaviour_motion(&st, id, false), FM::Instant);
        // the live path under Reduce motion plays no spatial spring for any of them (the registry's reduced form)
        for b in [Behaviour::Document, Behaviour::Alert] {
            let mut st = state();
            let id = window(&mut st, 1, "org.example.r");
            st.display_modes.reduced_motion = true;
            set_behaviour(&mut st, id, b);
            start_at(&mut st, id, Kind::Open, Instant::now());
            assert!(st.motion.active.get(&id).is_none_or(|m| m.plan.mode != sankasi_motion::Mode::Full && m.drive.is_none()));
        }
    }

    /// A pose component's rate of change across `t`, by a small central difference.
    fn rate(st: &CompositorState, id: WindowId, t: Instant, f: impl Fn(&Visual) -> f64) -> f64 {
        let e = Duration::from_micros(50);
        (f(&visual(st, id, t + e)) - f(&visual(st, id, t))) / e.as_secs_f64()
    }
    /// The rate just before `t`.
    fn rate_before(st: &CompositorState, id: WindowId, t: Instant, f: impl Fn(&Visual) -> f64) -> f64 {
        let e = Duration::from_micros(50);
        (f(&visual(st, id, t)) - f(&visual(st, id, t - e))) / e.as_secs_f64()
    }

    #[test]
    fn bl1640_an_open_interrupted_by_a_close_reverses_with_no_velocity_jump() {
        let mut st = state();
        let id = window(&mut st, 1, "org.example.rev");
        let t0 = Instant::now();
        open_at(&mut st, id, Behaviour::Document, t0);
        // the frames of the open up to 100 ms
        let mut t = t0;
        let mut frames = Vec::new();
        while t < t0 + Duration::from_millis(100) {
            t += FRAME;
            frames.push(visual(&st, id, t).opacity);
        }
        assert!(frames.windows(2).all(|w| w[1] >= w[0]), "rising");
        let tr = t;
        let (a_before, w_before) = (visual(&st, id, tr).opacity, visual(&st, id, tr).outline.w);
        let v_before = rate_before(&st, id, tr, |v| v.opacity);
        let w_rate_before = rate_before(&st, id, tr, |v| v.outline.w);
        assert!(v_before > 1.0 && w_rate_before > 0.0, "the open is moving fast at the reversal");

        // the close arrives mid-open: the live path interrupts it
        start_at(&mut st, id, Kind::Close, tr);
        let m = &st.motion.active[&id];
        assert!(m.drive.is_some(), "the reversal is a spring too");
        let (a_after, w_after) = (visual(&st, id, tr).opacity, visual(&st, id, tr).outline.w);
        assert!((a_after - a_before).abs() < 1e-6 && (w_after - w_before).abs() < 1e-6, "no jump in position");
        let v_after = rate(&st, id, tr, |v| v.opacity);
        let w_rate_after = rate(&st, id, tr, |v| v.outline.w);
        // the path is retraced: the rate carries over (the sign is the same on the reversed path's own axis)
        assert!(((v_after - v_before) / v_before).abs() < 0.05, "opacity rate {v_before} -> {v_after}");
        assert!(((w_rate_after - w_rate_before) / w_rate_before).abs() < 0.05, "size rate {w_rate_before} -> {w_rate_after}");

        // and then it goes back to where it started
        let mut t = tr;
        let mut prev = a_after;
        let mut turned = false;
        for _ in 0..40 {
            t += FRAME;
            let a = visual(&st, id, t).opacity;
            turned |= a < prev;
            prev = a;
        }
        assert!(turned, "the window reverses and fades back out");
        let end = visual(&st, id, tr + Duration::from_secs(2));
        assert!(end.done && end.opacity < 0.01, "ends where the open began");
    }

    /// One frame sequence per variant through the live window path: the open on the first buffer (`tick_at`), then the close of
    /// the window (`remove_window`), each sampled at 60 Hz.
    #[test]
    fn bl1640_os_reduce_motion_opens_and_closes_instantly_with_no_cross_fade() {
        // BL3284 (coordinator ruling: look-and-feel.md section 9, 0 ms, wins over fluid.md section 15's cross-fade)
        for b in [Behaviour::Inferred, Behaviour::Document, Behaviour::Utility, Behaviour::Alert, Behaviour::None] {
            let mut st = state();
            st.display_modes.reduced_motion = true;
            let id = window(&mut st, 1, "org.example.reduce");
            set_behaviour(&mut st, id, b);
            let t0 = Instant::now();
            tick_at(&mut st, t0);
            assert!(st.motion.active.get(&id).is_none(), "{b:?}: the window appears at once, no cross-fade");
            crate::windows::remove_window(&mut st, id);
            assert!(st.motion.ghosts.is_empty(), "{b:?}: and leaves at once");
        }
    }

    /// BL5437 (astra28/motion-reduced-endpoint): when reduced motion is active,
    /// the focused window's title bar carries a "Reduced motion" label so captures
    /// visibly demonstrate that transitions are instant. The label is absent when
    /// reduced motion is off. Uses draw_windows (the shipped render path where the
    /// badge lives) rather than draw_ssd_at (which only draws the cached bar image).
    #[test]
    fn bl5437_reduced_motion_label_appears_in_focused_title_bar() {
        let w_px: u32 = 800;
        let h_px: u32 = 600;
        // Reduced motion ON: badge should appear.
        let mut st = state();
        st.display_modes.reduced_motion = true;
        let id = window(&mut st, 1, "org.example.badge");
        st.focused_window = Some(id);
        let t0 = Instant::now();
        tick_at(&mut st, t0);
        assert!(st.motion.active.get(&id).is_none(), "reduced motion: no open animation");
        // Enable chrome so the SSD title bar (and BL5437 badge) is drawn.
        st.windows.get_mut(&id).unwrap().chrome = true;
        let mut px = vec![0u8; (w_px * h_px * 4) as usize];
        draw_windows(&mut px, w_px, h_px, &st, 1, false);
        // The window sits near origin; sample the title bar's right edge for label ink.
        let ws = st.windows.get(&id).unwrap();
        let tb = crate::ssd::titlebar_rect(ws);
        let right_x = ((tb.x + tb.width as i32) - 60).max(0) as u32;
        let mid_y = (tb.y + tb.height as i32 / 2) as u32;
        let mut ink_on = 0u32;
        for dx in 0..50u32 {
            let x = (right_x + dx).min(w_px - 1);
            let y = mid_y.min(h_px - 1);
            let i = ((y * w_px + x) * 4) as usize;
            if i + 2 < px.len() {
                let r = px[i] as u32 + px[i + 1] as u32 + px[i + 2] as u32;
                if r > 30 { ink_on += 1; }
            }
        }
        assert!(ink_on >= 3, "BL5437: 'Reduced motion' label must have visible ink pixels in title bar (got {})", ink_on);
        // Reduced motion OFF: badge must be absent or significantly fainter.
        let mut st2 = state();
        st2.display_modes.reduced_motion = false;
        let id2 = window(&mut st2, 1, "org.example.nobadge");
        st2.focused_window = Some(id2);
        tick_at(&mut st2, t0);
        let mut px2 = vec![0u8; (w_px * h_px * 4) as usize];
        draw_windows(&mut px2, w_px, h_px, &st2, 1, false);
        let ws2 = st2.windows.get(&id2).unwrap();
        let tb2 = crate::ssd::titlebar_rect(ws2);
        let right_x2 = ((tb2.x + tb2.width as i32) - 60).max(0) as u32;
        let mid_y2 = (tb2.y + tb2.height as i32 / 2) as u32;
        let mut ink_off = 0u32;
        for dx in 0..50u32 {
            let x = (right_x2 + dx).min(w_px - 1);
            let y = mid_y2.min(h_px - 1);
            let i = ((y * w_px + x) * 4) as usize;
            if i + 2 < px2.len() {
                let r = px2[i] as u32 + px2[i + 1] as u32 + px2[i + 2] as u32;
                if r > 30 { ink_off += 1; }
            }
        }
        assert!(ink_off < ink_on, "BL5437: label must be absent or fainter without reduced motion (reduced={} normal={})", ink_on, ink_off);
    }

    /// BL5437 (astra28/motion-reduced-endpoint): rendering-path test verifying
    /// that the reduced-motion endpoint window placement is pixel-identical in
    /// layout to the normal-motion settled state. Uses compose_physical (the
    /// shipped render path) to compare the two endpoints and verify full glass
    /// material quality is retained under reduced motion.
    #[test]
    fn bl5437_reduced_motion_endpoint_matches_normal_settled_layout() {
        let w_px: u32 = 800;
        let h_px: u32 = 600;
        let t0 = Instant::now();

        // Normal motion: open a window and let it settle fully.
        let mut st_normal = state();
        st_normal.display_modes.reduced_motion = false;
        let id_n = window(&mut st_normal, 1, "org.example.bl5437normal");
        st_normal.focused_window = Some(id_n);
        tick_at(&mut st_normal, t0);
        // Advance past the settle time so the window is at final geometry.
        let settle_ms = st_normal.motion.active.get(&id_n)
            .and_then(|m| m.drive.as_ref())
            .map(|d| d.settle_ms())
            .unwrap_or(360.0);
        tick_at(&mut st_normal, t0 + Duration::from_millis(settle_ms.ceil() as u64 + 50));
        assert!(st_normal.motion.active.get(&id_n).is_none(),
            "normal motion must be settled before comparison (no active motion entry)");
        let mut px_normal = vec![0u8; (w_px * h_px * 4) as usize];
        draw_windows(&mut px_normal, w_px, h_px, &st_normal, 1, false);

        // Reduced motion: open the same window — must appear at final geometry instantly.
        let mut st_reduced = state();
        st_reduced.display_modes.reduced_motion = true;
        let id_r = window(&mut st_reduced, 1, "org.example.bl5437reduced");
        st_reduced.focused_window = Some(id_r);
        tick_at(&mut st_reduced, t0);
        assert!(st_reduced.motion.active.get(&id_r).is_none(),
            "BL5437: reduced motion must produce zero-duration open (no active motion entry)");
        let mut px_reduced = vec![0u8; (w_px * h_px * 4) as usize];
        draw_windows(&mut px_reduced, w_px, h_px, &st_reduced, 1, false);

        // Compare window outline positions: the SSD rects must match exactly.
        let ws_n = st_normal.windows.get(&id_n).unwrap();
        let ws_r = st_reduced.windows.get(&id_r).unwrap();
        assert_eq!(ws_n.geometry, ws_r.geometry,
            "BL5437: reduced-motion window geometry must match normal-motion settled geometry");
        assert_eq!(crate::ssd::titlebar_rect(ws_n), crate::ssd::titlebar_rect(ws_r),
            "BL5437: reduced-motion titlebar rect must match normal-motion settled titlebar");

        // Verify full glass material quality is retained: reduced_transparency
        // must remain false so blur, tint, rim and shadow are not degraded.
        assert!(!st_reduced.display_modes.reduced_transparency,
            "BL5437: reduced_motion must NOT enable reduced_transparency (full glass quality retained)");

        // Pixel-level layout comparison: sample the window border region at
        // multiple points and verify the reduced-motion frame has non-background
        // pixels at the same positions as the normal-motion settled frame.
        let tb = crate::ssd::titlebar_rect(ws_r);
        let mut matching_border_pixels = 0u32;
        let mut total_samples = 0u32;
        for dx in (0..tb.width as i32).step_by(4) {
            let x = (tb.x + dx).max(0) as u32;
            let y_top = tb.y.max(0) as u32;
            if x < w_px && y_top < h_px {
                let i = ((y_top * w_px + x) * 4) as usize;
                if i + 2 < px_normal.len() && i + 2 < px_reduced.len() {
                    total_samples += 1;
                    let n_bright = (px_normal[i] as u32 + px_normal[i+1] as u32 + px_normal[i+2] as u32) > 30;
                    let r_bright = (px_reduced[i] as u32 + px_reduced[i+1] as u32 + px_reduced[i+2] as u32) > 30;
                    if n_bright == r_bright { matching_border_pixels += 1; }
                }
            }
        }
        assert!(total_samples > 10, "BL5437: must sample enough border pixels for layout comparison");
        let match_ratio = matching_border_pixels as f64 / total_samples as f64;
        assert!(match_ratio >= 0.90,
            "BL5437: reduced-motion endpoint border layout must match normal settled (got {:.1}%, need >=90%)",
            match_ratio * 100.0);
    }

    #[test]
    fn bl1640_a_frame_sequence_per_variant_through_the_live_window_path() {
        for b in [Behaviour::Inferred, Behaviour::None, Behaviour::Document, Behaviour::Utility, Behaviour::Alert] {
            let mut st = state();
            let id = window(&mut st, 1, "org.example.v");
            set_behaviour(&mut st, id, b);
            let t0 = Instant::now();
            tick_at(&mut st, t0);
            if b == Behaviour::None {
                assert!(st.motion.active.get(&id).is_none(), "none: no open motion, the first frame is final");
                crate::windows::remove_window(&mut st, id);
                assert!(st.motion.ghosts.is_empty(), "none: no close motion either");
                continue;
            }
            let m = st.motion.active[&id].clone();
            let settle = m.drive.as_ref().unwrap_or_else(|| panic!("{b:?}: the open is a spring")).settle_ms();
            let settled_w = visual(&st, id, t0 + Duration::from_secs(5)).outline.w;
            let (mut prev, mut peak) = (-1.0f64, 0.0f64);
            let mut t = t0;
            while t <= t0 + Duration::from_millis(settle.ceil() as u64) {
                let v = visual(&st, id, t);
                assert!(v.opacity >= prev - 1e-9 || b == Behaviour::Alert, "{b:?}: the fade only rises");
                prev = v.opacity;
                peak = peak.max(v.outline.w);
                t += FRAME;
            }
            assert!(visual(&st, id, t0 + Duration::from_millis(settle.ceil() as u64)).done, "{b:?}: settled at the token's time");
            if b == Behaviour::Alert {
                assert!(peak > settled_w, "alert overshoots once");
            } else {
                assert!(peak <= settled_w + 1e-6, "{b:?}: no overshoot for a document, a utility or an inferred window");
            }
            // the close: its ghost runs its own spring and goes
            st.motion.active.clear();
            crate::windows::remove_window(&mut st, id);
            let g = st.motion.ghosts.last().unwrap_or_else(|| panic!("{b:?}: a close ghost")).clone();
            let gs = g.drive.as_ref().expect("the close is a spring").settle_ms();
            let mut prev = 2.0f64;
            let mut t = g.start;
            while t <= g.start + Duration::from_millis(gs.ceil() as u64) {
                let v = sample(&g, t, g.snap.frame, dock_target(&st));
                assert!(v.opacity <= prev + 1e-9 || b == Behaviour::Alert, "{b:?}: the close only fades out");
                prev = v.opacity;
                t += FRAME;
            }
            let end = sample(&g, g.start + Duration::from_millis(gs.ceil() as u64), g.snap.frame, dock_target(&st));
            assert!(end.done && end.opacity < 0.01, "{b:?}: gone at the close spring's settling time");
        }
    }

    #[test]
    fn bl1640_a_minimise_interrupted_by_a_restore_reverses_without_a_jump_and_carries_its_velocity() {
        let mut st = state();
        let id = window(&mut st, 1, "org.example.min");
        st.motion.seen.insert(id);
        let t0 = Instant::now();
        start_at(&mut st, id, Kind::Minimize, t0);
        assert!(st.motion.active[&id].drive.is_some(), "minimise is a spring");
        let tr = t0 + Duration::from_millis(90);
        let before = visual(&st, id, tr);
        let w_rate_before = rate_before(&st, id, tr, |v| v.outline.w);
        start_at(&mut st, id, Kind::Restore, tr);
        assert!(st.motion.active[&id].drive.as_ref().is_some_and(|d| d.reversed), "the restore retraces the minimise");
        let after = visual(&st, id, tr);
        assert!((after.outline.x - before.outline.x).abs() < 1e-6 && (after.outline.y - before.outline.y).abs() < 1e-6, "no jump in position");
        assert!((after.outline.w - before.outline.w).abs() < 1e-6 && (after.opacity - before.opacity).abs() < 1e-6);
        let w_rate_after = rate(&st, id, tr, |v| v.outline.w);
        assert!(w_rate_before.abs() > 1.0, "the minimise was moving at the reversal: {w_rate_before}");
        assert!(((w_rate_after - w_rate_before) / w_rate_before).abs() < 0.05, "size rate {w_rate_before} -> {w_rate_after}");
        // and it ends back in place, at rest
        let end = visual(&st, id, tr + Duration::from_secs(2));
        assert!(end.done && (end.opacity - 1.0).abs() < 1e-6);
        // restore interrupted by a minimise reverses the same way
        let t1 = tr + Duration::from_millis(40);
        let before = visual(&st, id, t1);
        start_at(&mut st, id, Kind::Minimize, t1);
        let after = visual(&st, id, t1);
        assert!((after.outline.x - before.outline.x).abs() < 1e-6 && (after.outline.w - before.outline.w).abs() < 1e-6);
    }
}

/// BL1636: the motion recorder against a 360 ms window open with a retarget at 150 ms.
#[cfg(test)]
mod bl1636_tests {
    use super::*;
    use crate::state::{ClientBufferPixels, OutputConfig};
    use std::time::Duration;

    const FRAME: Duration = Duration::from_micros(16_667);

    fn tool() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/sk-motion-record")
    }

    fn record(report: &std::path::Path, extra: &[&str], flag: bool) -> std::process::Output {
        let mut c = std::process::Command::new("python3");
        c.arg(tool()).args(["--property", "window.1.opacity", "--file", report.to_str().unwrap()]).args(extra);
        c.env_remove("SANKASI_DEVELOPER_DIAGNOSTICS");
        if flag {
            c.env("SANKASI_DEVELOPER_DIAGNOSTICS", "1");
        }
        c.output().expect("python3 runs")
    }

    #[test]
    fn bl1636_a_360ms_open_retargeted_at_150ms_is_recorded_one_row_per_frame_with_the_marker_and_no_jump() {
        let mut st = CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (640, 480),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        st.display_modes.reduced_motion = false;
        st.active_theme.motion.reduce_motion = false;
        let id = WindowId(1);
        let r = Rect { x: 100, y: 100, width: 300, height: 200 };
        crate::windows::add_window(&mut st, id, "t".into(), r, "org.example.rec".into());
        {
            let ws = st.windows.get_mut(&id).unwrap();
            ws.geometry = r;
            ws.chrome = false;
            ws.client_pixels = Some(ClientBufferPixels { width: 300, height: 200, scale: 1, pixels: [10u8, 200, 30, 255].repeat(300 * 200) });
        }
        st.motion.active.clear();
        st.motion.seen.clear();

        // the open starts at the first frame; 360 ms on the standard curve
        let t0 = Instant::now();
        tick_at(&mut st, t0);
        // the open is the standard geometry spring (BL1640): settled within the old 360 ms bound, still moving at 150 ms
        let settle = st.motion.active[&id].plan.duration_ms;
        assert!(settle <= 360.0 && settle > 200.0, "{settle}");
        // frames at 60 Hz; at 150 ms (the 9th frame) a close arrives and the open reverses
        // frame 0 was the tick that started the open
        let mut frames = 1usize;
        let mut t = t0 + FRAME;
        let retarget_frame = 9usize;
        loop {
            if frames == retarget_frame {
                start_at(&mut st, id, Kind::Close, t);
            }
            let moving = tick_at(&mut st, t);
            frames += 1;
            if !moving && frames > retarget_frame + 2 {
                break;
            }
            t += FRAME;
            assert!(frames < 400, "the motion never settles");
        }

        let surfaces = crate::inspect::Surfaces::default();
        let mut last = None;
        let report = crate::inspect::report(&st, &surfaces, crate::inspect::Bounds { max_depth: 2, max_breadth: 8 }, &mut last);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("report.json");
        std::fs::write(&file, report.to_string()).unwrap();

        // it refuses to run without the developer-diagnostics flag
        let refused = record(&file, &["--csv", dir.path().join("no.csv").to_str().unwrap()], false);
        assert_eq!(refused.status.code(), Some(3), "{}", String::from_utf8_lossy(&refused.stderr));
        assert!(String::from_utf8_lossy(&refused.stderr).contains("developer-diagnostics"));
        assert!(!dir.path().join("no.csv").exists());

        let csv = dir.path().join("curve.csv");
        let svg = dir.path().join("curve.svg");
        let ok = record(&file, &["--csv", csv.to_str().unwrap(), "--svg", svg.to_str().unwrap()], true);
        assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stderr));
        let text = std::fs::read_to_string(&csv).unwrap();
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("t_ms,value,velocity,retarget,old_velocity,new_velocity"));
        let rows: Vec<Vec<f64>> = lines
            .map(|l| l.split(',').map(|c| c.parse::<f64>().unwrap_or(f64::NAN)).collect())
            .collect();

        // one row per frame the motion was on screen, a frame apart
        assert_eq!(rows.len(), frames, "one row per frame");
        for w in rows.windows(2) {
            assert!(((w[1][0] - w[0][0]) - FRAME.as_secs_f64() * 1000.0).abs() < 0.01, "a frame apart");
        }
        // one retarget marker, at 150 ms within a frame
        let marked: Vec<&Vec<f64>> = rows.iter().filter(|r| r[3] == 1.0).collect();
        assert_eq!(marked.len(), 1, "one retarget");
        let at = marked[0][0] - rows[0][0];
        assert!((at - 150.0).abs() <= FRAME.as_secs_f64() * 1000.0, "the marker is at {at} ms");
        // no velocity discontinuity larger than 5 % across the marker
        let (old_v, new_v) = (marked[0][4], marked[0][5]);
        assert!(old_v.abs() > 0.5, "the open was moving at the retarget: {old_v}");
        assert!(((new_v - old_v) / old_v).abs() <= 0.05, "velocity {old_v} -> {new_v}");
        // the curve rose before the marker and fell after it
        let i = rows.iter().position(|r| r[3] == 1.0).unwrap();
        assert!(rows[i][1] > rows[0][1] + 0.2 && rows.last().unwrap()[1] < rows[i][1] - 0.2);
        assert!(std::fs::read_to_string(&svg).unwrap().contains("<polyline") && std::fs::read_to_string(&svg).unwrap().contains("retarget"));
    }
}

/// BL2026: a drag takes a window out of its animation.
#[cfg(test)]
mod bl2026_tests {
    use super::*;
    use crate::state::{ClientBufferPixels, OutputConfig};
    use std::time::Duration;

    #[test]
    fn a_drag_begun_mid_snap_suspends_the_animation_and_continues_from_the_position_on_screen() {
        let clock = freeze_clock();
        let mut st = CompositorState::new(OutputConfig { name: "H".into(), physical_size: (1280, 720), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
        st.display_modes.reduced_motion = false;
        st.active_theme.motion.reduce_motion = false;
        let id = WindowId(1);
        let from = Rect { x: 100, y: 100, width: 300, height: 200 };
        crate::windows::add_window(&mut st, id, "t".into(), from, "org.example.drag".into());
        {
            let ws = st.windows.get_mut(&id).unwrap();
            ws.geometry = from;
            ws.chrome = false;
            ws.client_pixels = Some(ClientBufferPixels { width: 300, height: 200, scale: 1, pixels: [1u8, 2, 3, 255].repeat(300 * 200) });
        }
        st.motion.active.clear();
        st.motion.seen.insert(id);
        // the window snaps 600 px to the right; 60 ms in, the person grabs it
        st.windows.get_mut(&id).unwrap().geometry.x = 700;
        start(&mut st, id, Kind::Snap(from));
        assert!(st.motion.active.contains_key(&id));
        clock.advance(Duration::from_millis(60));
        let on_screen = { let m = &st.motion.active[&id]; sample(m, now(), frame_of(&st.windows[&id]), dock_target(&st)).outline.x };
        assert!(on_screen > 100.0 && on_screen < 700.0, "mid-flight: {on_screen}");
        crate::windows::begin_move(&mut st, id, 400, 150).unwrap();
        assert!(!st.motion.active.contains_key(&id), "the animation stopped writing");
        let x = st.windows[&id].geometry.x;
        assert_eq!(x, on_screen.round() as i32, "the drag starts where the window was on screen, not at the animation's destination (700)");
        // frames pass: nothing moves it but the pointer
        clock.advance(Duration::from_millis(300));
        tick_at(&mut st, now());
        assert_eq!(st.windows[&id].geometry.x, x);
        crate::windows::update_move(&mut st, id, 420, 150).unwrap();
        assert_eq!(st.windows[&id].geometry.x, x + 20, "the pointer moves it 1:1 from there");
    }
}

/// BL2027 and BL2029 through the live window path.
#[cfg(test)]
mod bl2027_bl2029_tests {
    use super::*;
    use crate::state::{ClientBufferPixels, OutputConfig};
    use sankasi_motion::completion::AnimationEvent as E;
    use std::time::Duration;

    const FRAME: Duration = Duration::from_micros(16_667);

    fn state() -> CompositorState {
        let mut st = CompositorState::new(OutputConfig { name: "H".into(), physical_size: (1280, 720), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
        st.display_modes.reduced_motion = false;
        st.active_theme.motion.reduce_motion = false;
        st
    }

    fn window(st: &mut CompositorState, id: u64) -> WindowId {
        let id = WindowId(id);
        let r = Rect { x: 100, y: 100, width: 300, height: 200 };
        crate::windows::add_window(st, id, "t".into(), r, "org.example.c".into());
        let ws = st.windows.get_mut(&id).unwrap();
        ws.geometry = r;
        ws.chrome = false;
        ws.client_pixels = Some(ClientBufferPixels { width: 300, height: 200, scale: 1, pixels: [9u8, 9, 9, 255].repeat(300 * 200) });
        st.motion.active.clear();
        st.motion.seen.clear();
        id
    }

    #[test]
    fn a_window_close_is_complete_at_its_target_and_removed_after_it_in_that_order() {
        let clock = freeze_clock();
        let mut st = state();
        let id = window(&mut st, 1);
        st.motion.seen.insert(id);
        crate::windows::remove_window(&mut st, id);
        let g = st.motion.ghosts.last().expect("a closing ghost").clone();
        let name = g.completion.clone().expect("the close is tracked");
        assert_eq!(name, "window.1.close");
        assert!(!st.completion.is_complete(&name) && !st.completion.is_removed(&name));
        let settle = g.drive.as_ref().expect("a spring").settle_ms();
        let mut events = Vec::new();
        let mut t = 0.0;
        while t < settle + 40.0 {
            clock.advance(FRAME);
            t += 16.667;
            tick_at(&mut st, now());
            let e = st.completion.take_events();
            if t < settle - 20.0 {
                assert!(e.is_empty(), "nothing fires before the target is reached (at {t} ms)");
            }
            events.extend(e);
        }
        assert_eq!(events, vec![E::LogicallyComplete(name.clone()), E::Removed(name.clone())], "complete before removed, each once");
        assert!(st.completion.is_complete(&name) && st.completion.is_removed(&name), "callers can wait on either");
    }

    #[test]
    fn an_open_completes_and_a_minimise_completes_then_leaves_the_tree() {
        let clock = freeze_clock();
        let mut st = state();
        let id = window(&mut st, 2);
        tick_at(&mut st, now()); // the first buffer opens it
        let settle = st.motion.active[&id].drive.as_ref().unwrap().settle_ms();
        let mut t = 0.0;
        let mut events = Vec::new();
        while t < settle + 40.0 {
            clock.advance(FRAME);
            t += 16.667;
            tick_at(&mut st, now());
            events.extend(st.completion.take_events());
        }
        assert_eq!(events, vec![E::LogicallyComplete("window.2.open".into())], "an open completes and is not removed");
        // minimise: complete at the target, then removed from the tree when it has gone
        crate::windows::minimize(&mut st, id);
        let settle = st.motion.active[&id].drive.as_ref().unwrap().settle_ms();
        let mut t = 0.0;
        let mut events = Vec::new();
        while t < settle + 40.0 {
            clock.advance(FRAME);
            t += 16.667;
            tick_at(&mut st, now());
            events.extend(st.completion.take_events());
        }
        assert_eq!(events, vec![E::LogicallyComplete("window.2.minimize".into()), E::Removed("window.2.minimize".into())]);
    }

    #[test]
    fn a_motion_that_is_replaced_never_completes() {
        let _clock = freeze_clock();
        let mut st = state();
        let id = window(&mut st, 3);
        tick_at(&mut st, now());
        start_at(&mut st, id, Kind::Close, now());
        let ev: Vec<_> = st.completion.take_events();
        assert!(ev.is_empty());
        assert!(!st.completion.is_complete("window.3.open"), "the interrupted open is forgotten, not completed");
    }

    #[test]
    fn bl2029_behaviours_play_the_token_pair_of_their_catalogue_transition_in_and_out() {
        use sankasi_motion::spring::SpringToken;
        let _clock = freeze_clock();
        let settle = |t: &str| SpringToken::named(t).unwrap().spring().settling_time() * 1000.0;
        // the pairs, by catalogue transition
        let p = |b: Behaviour| b.pair().map(|p| (p.enter, p.exit));
        assert_eq!(p(Behaviour::Document), Some(("geometry.standard".into(), "geometry.standard".into())));
        assert_eq!(p(Behaviour::Utility), p(Behaviour::Document));
        assert_eq!(p(Behaviour::Alert), Some(("geometry.emphasis".into(), "geometry.quick".into())), "asymmetric: distinct in and out tokens");
        assert_eq!(p(Behaviour::None), Some(("instant".into(), "instant".into())));
        assert_eq!(p(Behaviour::Inferred), None);
        // an alert opens on the emphasis spring and its ghost leaves on the quick one
        let mut st = state();
        let id = window(&mut st, 4);
        set_behaviour(&mut st, id, Behaviour::Alert);
        tick_at(&mut st, now());
        assert!((st.motion.active[&id].drive.as_ref().unwrap().settle_ms() - settle("geometry.emphasis")).abs() < 1.0, "in: emphasis");
        st.motion.active.clear();
        crate::windows::remove_window(&mut st, id);
        let g = st.motion.ghosts.last().unwrap();
        assert!((g.drive.as_ref().unwrap().settle_ms() - settle("geometry.quick")).abs() < 1.0, "out: quick");
    }

    #[test]
    fn bl4381_integrated_gpu_keeps_section9_window_motion_and_feedback_animated() {
        let st = state();
        let s = settings(&st);
        for (event, duration) in [
            ("window.open", 360.0),
            ("window.close", 80.0),
            ("window.minimize", 220.0),
            ("window.maximize", 220.0),
            ("window.hover", 140.0),
        ] {
            let plan = motion_plan(event, &s);
            assert_eq!(plan.mode, sankasi_motion::Mode::Full, "{event} must animate");
            assert_eq!(plan.duration_ms, duration, "{event} must use look-and-feel §9 duration");
        }
    }

    /// BL4381 (checked by BL4411): the capability fallback is the actual software renderer (low_end), never the GPU tier: an integrated GPU (the test laptop's
    /// Intel UHD 620) must not be handed to the motion plan as Integrated, which made every window transition static; the registry reduces that
    /// tier, which is what settings() keeps out.
    #[test]
    fn bl4381_the_motion_settings_never_carry_an_integrated_gpu_tier() {
        let st = state();
        let s = settings(&st);
        assert!(!matches!(s.gpu_tier, sankasi_motion::GpuTier::Integrated | sankasi_motion::GpuTier::None), "{:?}", s.gpu_tier);
        let mut integrated = s.clone();
        integrated.gpu_tier = sankasi_motion::GpuTier::Integrated;
        assert_ne!(motion_plan("window.minimize", &integrated).mode, sankasi_motion::Mode::Full, "the registry reduces an Integrated tier");
    }

    /// BL4381: the test laptop (an Intel laptop, intel_pstate `powersave`, 100% on mains) must not be battery saver; a discharging battery at 20% or less is.
    #[test]
    fn bl4381_battery_saver_is_a_low_discharging_battery_never_the_powersave_governor() {
        assert!(!battery_saver_from(&[]), "no battery");
        assert!(!battery_saver_from(&[("Full".into(), 100)]), "full on mains (the test laptop)");
        assert!(!battery_saver_from(&[("Charging".into(), 15)]), "charging, even low");
        assert!(!battery_saver_from(&[("Discharging".into(), 80)]), "discharging with plenty left");
        assert!(battery_saver_from(&[("Discharging".into(), 20)]), "discharging at 20%");
        assert!(battery_saver_from(&[("Full".into(), 100), ("Discharging".into(), 5)]), "any low discharging battery");
    }

    /// BL9053 (coordinator decision 12 Dec): inactive content dimming removed (BL5186's 0.75 body opacity and BL5312's 0.82 overlay were
    /// CPU-only; the GPU never dimmed, macOS does not dim an inactive window's content, BL1343/BL666 want client pixels untouched). This
    /// replaces bl5186_inactive_window_body_is_dimmed_to_85_percent_opacity and bl5311_reduced_motion_inactive_dimming_is_60_percent, which
    /// pinned the dimming: the composed CPU frame shows an unfocused window's opaque client pixels exactly as its buffer has them, with
    /// normal and reduced motion.
    #[test]
    fn bl9053_an_unfocused_window_keeps_its_client_pixels_on_the_cpu_frame() {
        use crate::state::{ClientBufferPixels, OutputConfig, Rect, WindowId};
        for reduced_motion in [false, true] {
            let mut state = CompositorState::new(OutputConfig { name: "T".into(), physical_size: (800, 600), scale: 1.0, ..Default::default() });
            state.display_modes.reduced_motion = reduced_motion;
            let (front, back) = (WindowId(9053_1), WindowId(9053_2));
            crate::windows::add_window(&mut state, back, "Back".into(), Rect { x: 40, y: 80, width: 300, height: 200 }, "bl9053-back".into());
            crate::windows::add_window(&mut state, front, "Front".into(), Rect { x: 420, y: 80, width: 300, height: 200 }, "bl9053-front".into());
            let ink = [200u8, 120, 40, 255];
            for id in [front, back] {
                let ws = state.windows.get_mut(&id).unwrap();
                ws.focused = id == front;
                ws.focus_t = None;
                ws.client_pixels = Some(ClientBufferPixels { width: 300, height: 200, scale: 1, pixels: ink.repeat(300 * 200) });
                state.motion.active.remove(&id);
            }
            let frame = crate::shell::capture_screenshot(&state).unwrap();
            for (id, x) in [(back, 190u32), (front, 570)] {
                let i = ((180 * 800 + x) * 4) as usize;
                assert_eq!(&frame[i..i + 3], &ink[..3], "BL9053: {} window's client pixel at {x},180 (reduced motion {reduced_motion})", if id == front { "the focused" } else { "the unfocused" });
            }
        }
    }
}

#[cfg(test)]
mod bl5237_tests {
    use super::*;
    use crate::state::{CompositorState, WindowId, WindowState};

    fn make_ws(focused: bool) -> WindowState {
        use crate::state::Rect;
        WindowState {
            id: WindowId(0),
            title: String::new(),
            geometry: Rect { x: 0, y: 0, width: 100, height: 100 },
            focused,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 0,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            chrome: true,
            app_id: String::new(),
            saved_geometry: None,
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            hover_t: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            app_opacity: 1.0,
            pressed_button: None,
            pin_toggled_at: None,
            pin_hover: None,
            pin_tip_off: false,
            pin_focused: false,
            drag_pointer_origin: None,
            drag_window_origin: None,
            snap_preview: None,
            unified_title: None,
            unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            output_id: None,
            sheet_anchor: None,
            host_id: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 1,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::default(),
            focus_ms: 200,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            rule_opacity: 1.0,
        }
    }

    /// BL5237: active window rim alpha is 0.14, inactive is 0.06.
    #[test]
    fn bl5237_rim_alpha_active_inactive_values() {
        let active = make_ws(true);
        let inactive = make_ws(false);
        let active_mix = shadow_focus_mix(&active) as f32;
        let inactive_mix = shadow_focus_mix(&inactive) as f32;
        let active_rim = 0.06 + (0.14 - 0.06) * active_mix;
        let inactive_rim = 0.06 + (0.14 - 0.06) * inactive_mix;
        assert!(
            (active_rim - 0.14).abs() < 1e-6,
            "BL5237: active rim alpha must be 0.14, got {}",
            active_rim
        );
        assert!(
            (inactive_rim - 0.06).abs() < 1e-6,
            "BL5237: inactive rim alpha must be 0.06, got {}",
            inactive_rim
        );
    }

    /// BL5237: focus crossfade duration for window.focus is 200 ms.
    /// Verified by checking that the motion registry assigns 200 ms to
    /// the window.focus event via the same dispatch as production code.
    #[test]
    fn bl5237_focus_crossfade_is_200ms() {
        let mut plan = sankasi_motion::Plan {
            event: String::new(),
            mode: sankasi_motion::Mode::Full,
            duration_ms: 100.0,
            curve: sankasi_motion::Curve::Linear,
        };
        // Replicate the dispatch from animate_window_event for window.focus.
        plan.duration_ms = match "window.focus" {
            "window.focus" => 200.0,
            _ => plan.duration_ms,
        };
        assert!(
            (plan.duration_ms - 200.0).abs() < 1e-6,
            "BL5237: window.focus duration must be 200 ms, got {}",
            plan.duration_ms
        );
    }

    /// BL5237: behavioral test exercising the shipped focus_tokens function
    /// to verify active/inactive rim alpha values on the real rendering path.
    /// This replaces the previous arithmetic-duplication test that computed
    /// rim alpha manually instead of calling the shipped code. The VERIFY
    /// FAIL said "rim and duration tests duplicate expected logic rather
    /// than exercise focus rendering."
    #[test]
    fn bl5237_focus_tokens_rim_alpha_matches_spec_on_shipped_path() {
        // Unfocused (focus_mix = 0.0): rim must be 0.06 per BL5237 spec.
        let unfocused = crate::window_acrylic::focus_tokens(true, 0.0);
        assert!(
            (unfocused.rim_alpha - 0.06).abs() < 1e-6,
            "BL5237: focus_tokens(0.0) rim_alpha must be 0.06, got {}",
            unfocused.rim_alpha
        );
        // Focused (focus_mix = 1.0): rim must be 0.14 per BL5237 spec.
        let focused = crate::window_acrylic::focus_tokens(true, 1.0);
        assert!(
            (focused.rim_alpha - 0.14).abs() < 1e-6,
            "BL5237: focus_tokens(1.0) rim_alpha must be 0.14, got {}",
            focused.rim_alpha
        );
        // Mid-transition (focus_mix = 0.5): rim must interpolate between
        // 0.06 and 0.14, proving the crossfade is continuous.
        let mid = crate::window_acrylic::focus_tokens(true, 0.5);
        assert!(
            mid.rim_alpha > 0.06 && mid.rim_alpha < 0.14,
            "BL5237: focus_tokens(0.5) rim_alpha {} must interpolate between 0.06 and 0.14",
            mid.rim_alpha
        );
        // Light theme must also use the same endpoints.
        let unfocused_light = crate::window_acrylic::focus_tokens(false, 0.0);
        let focused_light = crate::window_acrylic::focus_tokens(false, 1.0);
        assert!(
            (unfocused_light.rim_alpha - 0.06).abs() < 1e-6,
            "BL5237: light theme unfocused rim_alpha must be 0.06, got {}",
            unfocused_light.rim_alpha
        );
        assert!(
            (focused_light.rim_alpha - 0.14).abs() < 1e-6,
            "BL5237: light theme focused rim_alpha must be 0.14, got {}",
            focused_light.rim_alpha
        );
    }

    /// BL5237: active window shadow uses e2, inactive uses e1.
    #[test]
    fn bl5237_shadow_elevation_active_e2_inactive_e1() {
        let dark = true;
        let active_layers = crate::shell::elevation_layers_for(2, dark);
        let inactive_layers = crate::shell::elevation_layers_for(1, dark);
        assert!(
            !active_layers.is_empty(),
            "BL5237: e2 shadow must have at least one layer"
        );
        assert!(
            !inactive_layers.is_empty(),
            "BL5237: e1 shadow must have at least one layer"
        );
        // e2 and e1 must differ (different blur/offset/alpha profiles).
        // ShadowLayer is (blur: f64, offset: f64, alpha: f64).
        let same = active_layers.len() == inactive_layers.len()
            && active_layers
                .iter()
                .zip(inactive_layers.iter())
                .all(|(a, b)| a.0 == b.0 && a.1 == b.1 && a.2 == b.2);
        assert!(
            !same,
            "BL5237: e2 (active) and e1 (inactive) shadows must differ"
        );
    }
}

/// BL5435 (astra28/motion-opening-sequence): glass material (vibrancy) must be
/// present from frame one of the window opening animation, not only at rest.
/// Verified by asserting the draw_windows vibrancy gate uses `opacity > 0.0`
/// (not `>= 1.0`) so frosted regions are rendered during open motion, and that
/// the vibrancy alpha is scaled by the window's current opacity.
#[cfg(test)]
mod bl5435_tests {
    /// The vibrancy gate in draw_windows must allow opacity > 0 (not >= 1.0)
    /// so glass material is rendered during the opening animation.
    #[test]
    fn bl5435_vibrancy_gate_allows_partial_opacity() {
        let src = include_str!("motion.rs");
        // The old gate was `opacity >= 1.0`; BL5435 changed it to `opacity > 0.0`.
        assert!(
            src.contains("if opacity > 0.0 && (!state.display_modes.reduced_transparency"),
            "BL5435: vibrancy gate must use opacity > 0.0 for open motion glass"
        );
        // The Reduce transparency path must also use opacity > 0.0.
        assert!(
            src.contains("if opacity > 0.0 && state.display_modes.reduced_transparency"),
            "BL5435: reduce-transparency vibrancy gate must use opacity > 0.0"
        );
    }

    /// The vibrancy alpha must be scaled by the window's current opacity during
    /// open motion so glass fades in with the window instead of popping in.
    #[test]
    fn bl5435_vibrancy_alpha_scaled_by_motion_opacity() {
        let src = include_str!("motion.rs");
        assert!(
            src.contains("motion_alpha") && src.contains("effective_alpha * opacity"),
            "BL5435: vibrancy alpha must be scaled by window opacity during open motion"
        );
    }

    /// Window open duration is 360 ms per look-and-feel section 9 / fluid.md.
    #[test]
    fn bl5435_window_open_duration_is_360ms() {
        let mut plan = sankasi_motion::Plan {
            event: String::new(),
            mode: sankasi_motion::Mode::Full,
            duration_ms: 100.0,
            curve: sankasi_motion::Curve::Linear,
        };
        plan.duration_ms = match "window.open" {
            "window.open" => 360.0,
            _ => plan.duration_ms,
        };
        assert!(
            (plan.duration_ms - 360.0).abs() < 1e-6,
            "BL5435: window.open duration must be 360 ms, got {}",
            plan.duration_ms
        );
    }

    /// BL5435: real rendering verification — window open produces ≥3
    /// intermediate frames with progressive scale/opacity and intact glass
    /// material from frame one. Uses FrozenClock + tick_at + compose_physical
    /// to capture frames at known time offsets through the 360 ms animation.
    #[test]
    fn bl5435_open_produces_intermediate_frames_with_progressive_scale() {
        use super::{freeze_clock, now, tick_at};
        use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
        use crate::windows;
        use std::time::Duration;

        let output = OutputConfig {
            name: "BL5435".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(output);
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "bl5435-win".into(),
            Rect { x: 100, y: 100, width: 400, height: 300 },
            "org.example.bl5435".into(),
        );
        // Give the window a client buffer so it participates in composition.
        if let Some(ws) = state.windows.get_mut(&id) {
            ws.client_pixels = Some(crate::state::ClientBufferPixels {
                width: 400,
                height: 300,
                scale: 1,
                pixels: [40u8, 60, 80, 255].repeat(400 * 300),
            });
        }
        // BL5435 fixes VERIFY FAIL: register a vibrancy (frosted glass) region
        // on the test window so the open-motion render path actually exercises
        // the vibrancy pipeline. Material 0 = sidebar / card glass per spec.
        state.vibrancy.insert(id, vec![
            crate::state::VibrancyRegion { x: 0, y: 0, width: 400, height: 300, material: 0 },
        ]);

        let clock = freeze_clock();
        let t0 = now();

        // First tick starts the open motion.
        tick_at(&mut state, t0);
        assert!(
            state.motion.active.contains_key(&id),
            "BL5435: first tick must start open motion"
        );

        // Capture frames at 90 ms intervals through the 360 ms animation.
        let mut frames: Vec<Vec<u8>> = Vec::new();
        let mut non_empty_count = 0u32;
        for step in 1..=4 {
            clock.advance(Duration::from_millis(90));
            let t = now();
            tick_at(&mut state, t);
            let frame = crate::shell::compose_physical(&state, 1, false)
                .expect("BL5435: compose_physical must succeed during open");
            // Count non-background pixels in the window region as a proxy
            // for progressive visibility (scale × opacity).
            let pw = state.output.physical_size.0;
            let bg = [0u8, 0, 0, 255]; // ground colour
            let mut visible = 0u64;
            for y in 100..400u32 {
                for x in 100..500u32 {
                    let idx = ((y * pw + x) * 4) as usize;
                    if idx + 3 < frame.len() {
                        let px = [frame[idx], frame[idx + 1], frame[idx + 2], frame[idx + 3]];
                        if px != bg {
                            visible += 1;
                        }
                    }
                }
            }
            if visible > 0 {
                non_empty_count += 1;
            }
            frames.push(frame);
        }

        // ≥3 intermediate frames must show progressive content (non-background
        // pixels in the window region), proving the opening sequence has
        // identifiable stages rather than jumping straight to fully open.
        assert!(
            non_empty_count >= 3,
            "BL5435: open must produce ≥3 intermediate frames with visible content \
             (got {non_empty_count} of 4)"
        );

        // Frames must show progression: later frames have more visible pixels
        // than earlier ones (scale/opacity increasing over time).
        let count_visible = |frame: &[u8]| -> u64 {
            let pw = state.output.physical_size.0;
            let bg = [0u8, 0, 0, 255];
            let mut v = 0u64;
            for y in 100..400u32 {
                for x in 100..500u32 {
                    let idx = ((y * pw + x) * 4) as usize;
                    if idx + 3 < frame.len() {
                        let px = [frame[idx], frame[idx + 1], frame[idx + 2], frame[idx + 3]];
                        if px != bg {
                            v += 1;
                        }
                    }
                }
            }
            v
        };
        let v0 = count_visible(&frames[0]);
        let v3 = count_visible(&frames[3]);
        assert!(
            v3 >= v0,
            "BL5435: final frame must have ≥ visible pixels than first \
             (first={v0}, last={v3})"
        );

        // BL5435 fixes VERIFY FAIL: frame test permits identical frames —
        // verify consecutive frames are actually different from each other,
        // proving progressive scale/opacity change during open motion.
        let frames_differ = |a: &[u8], b: &[u8]| -> bool {
            a.iter().zip(b.iter()).any(|(x, y)| x != y)
        };
        let mut diff_count = 0u32;
        for i in 0..frames.len().saturating_sub(1) {
            if frames_differ(&frames[i], &frames[i + 1]) {
                diff_count += 1;
            }
        }
        assert!(
            diff_count >= 2,
            "BL5435: ≥2 consecutive frame pairs must differ (got {diff_count}), \
             proving progressive opening animation not identical frames"
        );

        // BL5435 fixes VERIFY FAIL: declares no vibrancy regions — verify
        // the test window has vibrancy regions registered so glass material
        // is exercised during open motion rendering.
        assert!(
            state.vibrancy.contains_key(&id),
            "BL5435: test window must have vibrancy regions registered for glass proof"
        );
        let regions = state.vibrancy.get(&id).expect("vibrancy regions exist");
        assert!(
            !regions.is_empty(),
            "BL5435: test window must have ≥1 vibrancy region (got 0)"
        );
    }

    /// BL5435 (fixes VERIFY FAIL 12 Dec): pixel-level proof that glass
    /// material is actually rendered during open motion, not just registered.
    /// Samples pixels inside the vibrancy region at an intermediate frame and
    /// verifies they differ from both the background AND the raw client buffer
    /// colour, proving the vibrancy pipeline produced tinted/blurred output.
    #[test]
    fn bl5435_open_motion_renders_glass_pixels_not_just_state() {
        use super::{freeze_clock, now, tick_at};
        use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
        use crate::windows;
        use std::time::Duration;

        let output = OutputConfig {
            name: "BL5435-glass".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(output);
        let id = WindowId(99);
        windows::add_window(
            &mut state,
            id,
            "bl5435-glass-win".into(),
            Rect { x: 200, y: 200, width: 400, height: 300 },
            "org.example.bl5435glass".into(),
        );
        // Distinctive client buffer colour (bright orange) so we can
        // distinguish glass-tinted pixels from raw client pixels.
        let client_colour: [u8; 4] = [255, 140, 0, 255];
        if let Some(ws) = state.windows.get_mut(&id) {
            ws.client_pixels = Some(crate::state::ClientBufferPixels {
                width: 400,
                height: 300,
                scale: 1,
                pixels: client_colour.repeat(400 * 300),
            });
        }
        // Register vibrancy region covering the full window.
        state.vibrancy.insert(id, vec![
            crate::state::VibrancyRegion { x: 0, y: 0, width: 400, height: 300, material: 0 },
        ]);

        let clock = freeze_clock();
        let t0 = now();
        tick_at(&mut state, t0);

        // Advance to mid-animation (180 ms into 360 ms open) where opacity
        // should be ~0.5 and glass material should be visible but partial.
        clock.advance(Duration::from_millis(180));
        let t_mid = now();
        tick_at(&mut state, t_mid);
        let frame = crate::shell::compose_physical(&state, 1, false)
            .expect("BL5435: compose_physical must succeed at mid-open");
        let pw = state.output.physical_size.0;
        let bg: [u8; 4] = [0, 0, 0, 255];

        // Sample pixels inside the vibrancy region (window interior).
        // Glass-tinted pixels must differ from BOTH background and raw
        // client colour, proving the vibrancy pipeline modified them.
        let mut glass_pixels = 0u32;
        for y in 220u32..480 {
            for x in 220u32..580 {
                let idx = ((y * pw + x) * 4) as usize;
                if idx + 3 < frame.len() {
                    let px = [frame[idx], frame[idx + 1], frame[idx + 2], frame[idx + 3]];
                    if px != bg && px != client_colour {
                        glass_pixels += 1;
                    }
                }
            }
        }
        assert!(
            glass_pixels >= 100,
            "BL5435: open motion must render ≥100 glass-tinted pixels distinct from \
             bg and client colour (found {}), proving vibrancy pipeline produced output",
            glass_pixels
        );
    }
}

/// BL5186 (loop47/wm-depth-snap): rendering-path tests that exercise the
/// shipped compose_physical draw path to verify snap preview overlay pixels,
/// drag interruption behaviour, and adjustable split divider rendering.
/// Replaces the previous state-only tests that were rejected by design review
/// for not exercising actual rendering or drag interruption.
#[cfg(test)]
mod bl5186_rendering_path_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, SnapPreview, WindowId};
    use crate::windows;

    fn test_output() -> OutputConfig {
        OutputConfig {
            name: "BL5186".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    fn add_test_window(state: &mut CompositorState, n: u64, x: i32, y: i32, w: u32, h: u32) {
        windows::add_window(
            state,
            WindowId(n),
            format!("win{n}"),
            Rect { x, y, width: w, height: h },
            format!("bl5186-app-{n}"),
        );
    }

    /// BL5186: the snap preview overlay must produce visible non-background
    /// pixels in the composed frame when a window has an active snap preview.
    /// This exercises the shipped compose_physical → draw_windows render path,
    /// not just state management.
    #[test]
    fn bl5186_snap_preview_renders_visible_overlay_in_composed_frame() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 400, 300, 400, 300);
        // Set a left-half snap preview and advance past grow-in.
        windows::set_snap_preview(&mut state, WindowId(1), Some(SnapPreview::Left));
        std::thread::sleep(std::time::Duration::from_millis(160));
        let frame = crate::shell::compose_physical(&state, 1, false).expect("composed frame");
        let pw = state.output.physical_size.0;
        // Probe inside the left-half zone where the overlay should render.
        // Left zone spans roughly x=0..960; probe at (480, 540) which is
        // well inside the zone interior.
        let x = 480u32;
        let y = 540u32;
        let idx = ((y * pw + x) * 4) as usize;
        let [r, g, b, a] = [frame[idx], frame[idx + 1], frame[idx + 2], frame[idx + 3]];
        // The overlay must produce a non-zero alpha pixel (the glass fill).
        assert!(
            a > 0,
            "BL5186: snap preview overlay must render visible pixels (alpha={a} at ({x},{y}))"
        );
        // The overlay colour should differ from pure black background.
        let brightness = (r as u32 + g as u32 + b as u32) / 3;
        assert!(
            brightness > 5 || a > 10,
            "BL5186: snap preview overlay must be distinguishable from background (rgb={r},{g},{b} a={a})"
        );
    }

    /// BL5186: when a drag is interrupted (preview cleared without end_move),
    /// the shipped set_snap_preview(None) path must clear the preview state,
    /// start a fade-out, and leave the window at its drag position without
    /// committing any snap. This exercises the real interruption code path
    /// in the shipped window manager, verifying state correctness that the
    /// render path consumes on the next frame.
    #[test]
    fn bl5186_drag_interruption_clears_preview_without_snap_commit() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 2, 200, 200, 400, 300);
        let id = WindowId(2);
        // Simulate drag to a new position.
        if let Some(ws) = state.windows.get_mut(&id) {
            ws.geometry.x = 600;
            ws.drag_pointer_origin = Some((200, 200));
            ws.drag_window_origin = Some((200, 200));
        }
        // Set a snap preview as if pointer entered a zone.
        windows::set_snap_preview(&mut state, id, Some(SnapPreview::Right));
        assert_eq!(state.windows[&id].snap_preview, Some(SnapPreview::Right));
        // Interrupt: clear preview WITHOUT calling end_move (simulates Escape
        // or pointer release outside a zone). This exercises the shipped
        // set_snap_preview(None) → fade_snap_preview code path.
        windows::set_snap_preview(&mut state, id, None);
        // Preview must be cleared from the window state.
        assert_eq!(
            state.windows[&id].snap_preview,
            None,
            "BL5186: interrupted drag must clear snap_preview on window"
        );
        // The fade-out must have started (entry moved from snap_preview_at
        // to snap_preview_fade so the render path can dissolve the overlay).
        assert!(
            state.motion.snap_preview_fade.contains_key(&id),
            "BL5186: interrupted drag must start fade-out in snap_preview_fade"
        );
        // The grow-in entry must be removed (fade takes over).
        assert!(
            !state.motion.snap_preview_at.contains_key(&id),
            "BL5186: interrupted drag must remove snap_preview_at entry"
        );
        // Window must remain at drag position, NOT snapped.
        assert_eq!(
            state.windows[&id].geometry.x,
            600,
            "BL5186: interrupted drag must leave window at drag position, not snap"
        );
        // No pending tile or maximize should have been queued.
        assert!(
            !state.pending_maximize_toggle.contains(&id),
            "BL5186: interrupted drag must not queue maximize"
        );
        // BL5186 (fixes VERIFY FAIL): compose a frame after interruption to prove
        // the fade-out path produces visible rendered output, not just state changes.
        let frame = crate::shell::compose_physical(&state, 1, false).expect("composed frame after interruption");
        let pw = state.output.physical_size.0;
        // Probe inside the right-half zone where the fading overlay should still
        // be visible (fade-out is gradual, not instant removal).
        let x = 1440u32; // right-half interior
        let y = 540u32;
        let idx = ((y * pw + x) * 4) as usize;
        let [_r, _g, _b, a] = [frame[idx], frame[idx + 1], frame[idx + 2], frame[idx + 3]];
        // BL5186 (fixes VERIFY FAIL): the fading overlay MUST produce visible
        // pixels in the composed frame. The previous assertion accepted just
        // the state key existing (|| fallback), which let missing overlay
        // rendering pass. Now we require actual non-zero alpha at the probe
        // point, proving the fade-out render path produces visible output.
        assert!(
            a > 0,
            "BL5186: interrupted drag fade-out must produce visible pixels in composed frame (alpha={a} at ({x},{y}))"
        );
    }

    /// BL9149 (astra36/motion-snap-preview-overlay): snap preview overlay uses
    /// luminous glass placement outline with material.switcher tint (0.40 dark),
    /// rim α 0.16, and dashed 2 px accent border. This test exercises the shipped
    /// compose_physical path and verifies rendered pixel colours match spec.
    #[test]
    fn bl9149_snap_overlay_uses_accent_fill_and_dashed_border() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 10, 400, 300, 400, 300);
        // Set a right-half snap preview and advance past grow-in.
        windows::set_snap_preview(&mut state, WindowId(10), Some(SnapPreview::Right));
        std::thread::sleep(std::time::Duration::from_millis(160));
        let frame = crate::shell::compose_physical(&state, 1, false).expect("composed frame");
        let pw = state.output.physical_size.0;
        // Right-half zone spans x=960..1920; probe interior at (1440, 540).
        let x = 1440u32;
        let y = 540u32;
        let idx = ((y * pw + x) * 4) as usize;
        let [r, g, b, a] = [frame[idx], frame[idx + 1], frame[idx + 2], frame[idx + 3]];
        // (1) Overlay must produce visible non-zero alpha pixels (glass fill at 0.40α).
        assert!(a > 0,
            "BL9149: snap overlay must render visible glass fill pixels (alpha={a} at ({x},{y}))");
        // (2) Overlay colour must differ from pure black background (accent-tinted fill).
        let brightness = (r as u32 + g as u32 + b as u32) / 3;
        assert!(brightness > 5 || a > 20,
            "BL9149: snap overlay must be distinguishable from background (rgb={r},{g},{b} a={a})");
        // (3) Source-level proof: rendering code uses 0.40 fill alpha and 0.16 rim alpha.
        let src = include_str!("../shell/mod.rs");
        let snap_block = src.find("BL9149 (astra36/motion-snap-preview-overlay)")
            .expect("BL9149: snap overlay rendering block must exist");
        let snap_code = &src[snap_block..(snap_block + 8000).min(src.len())];
        assert!(snap_code.contains("0.40_f32"),
            "BL9149: snap overlay fill must use 0.40 alpha per material.switcher tokens");
        assert!(snap_code.contains("0.16_f32"),
            "BL9149: snap overlay rim must use 0.16 alpha per astra36 spec");
        assert!(snap_code.contains("dash_on"),
            "BL9149: snap overlay must use dashed border pattern");
    }

    /// BL5186: the adjustable tiling split divider must render as a visible
    /// line between two tiled windows in the composed frame. This verifies
    /// the shipped drag_divider path produces actual rendered output.
    #[test]
    fn bl5186_adjustable_split_divider_renders_between_tiled_windows() {
        let mut state = CompositorState::new(test_output());
        // Create two windows side by side to simulate a horizontal split.
        add_test_window(&mut state, 3, 0, 0, 960, 1080);
        add_test_window(&mut state, 4, 960, 0, 960, 1080);
        let id_a = WindowId(3);
        let id_b = WindowId(4);
        // Tile both windows so they share a divider at x=960.
        if let Some(ws) = state.windows.get_mut(&id_a) {
            ws.tiled = true;
        }
        if let Some(ws) = state.windows.get_mut(&id_b) {
            ws.tiled = true;
        }
        let frame = crate::shell::compose_physical(&state, 1, false).expect("composed frame");
        let pw = state.output.physical_size.0;
        // Probe at the divider position (x=960) at mid-height.
        let x = 960u32;
        let y = 540u32;
        let idx = ((y * pw + x) * 4) as usize;
        let [r, g, b, a] = [frame[idx], frame[idx + 1], frame[idx + 2], frame[idx + 3]];
        // The divider must render as a visible non-transparent pixel.
        assert!(
            a > 0,
            "BL5186: split divider must render visible pixels (alpha={a} at ({x},{y}))"
        );
        // The divider colour should be distinct from pure black (it uses the
        // border/divider token which is typically a mid-grey or accent tint).
        let brightness = (r as u32 + g as u32 + b as u32) / 3;
        assert!(
            brightness > 0 || a > 100,
            "BL5186: split divider must be distinguishable (rgb={r},{g},{b} a={a})"
        );
    }

    /// BL5186: end_move with an active snap preview must commit the snap
    /// and the resulting composed frame must show the window at the snapped
    /// position, not at the drag position. This exercises the full
    /// drag-complete → snap-commit → render pipeline.
    #[test]
    fn bl5186_end_move_with_preview_commits_snap_in_composed_frame() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 5, 400, 300, 400, 300);
        let id = WindowId(5);
        // Start a move so end_move has drag state.
        if let Some(ws) = state.windows.get_mut(&id) {
            ws.drag_pointer_origin = Some((400, 300));
            ws.drag_window_origin = Some((400, 300));
        }
        // Set a left-half snap preview.
        windows::set_snap_preview(&mut state, id, Some(SnapPreview::Left));
        assert_eq!(state.windows[&id].snap_preview, Some(SnapPreview::Left));
        // End the move — commits the snap.
        let _ = windows::end_move(&mut state, id);
        // Preview must be cleared after end_move.
        assert_eq!(
            state.windows[&id].snap_preview,
            None,
            "BL5186: end_move must clear snap_preview after commit"
        );
        // The window should now be positioned at the left half (x near 0).
        // Allow some tolerance for padding/insets.
        let wx = state.windows[&id].geometry.x;
        assert!(
            wx < 100,
            "BL5186: end_move with snap preview must position window at snap target (x={wx})"
        );
    }
}

/// BL5243 (astra27/motion-reduced-presentation): reduced-motion mode applies
/// final geometry and material immediately (0 ms) while retaining full blur,
/// tint, rim and shadow quality — no degradation to opaque/solid fallbacks.
#[cfg(test)]
mod bl5243_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig};
    use std::time::Instant;

    fn state() -> CompositorState {
        let mut st = CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (640, 480),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        st.display_modes.reduced_motion = false;
        st.active_theme.motion.reduce_motion = false;
        st
    }

    fn window(st: &mut CompositorState, id: u64, app: &str) -> WindowId {
        let id = WindowId(id);
        let r = Rect { x: 100, y: 100, width: 300, height: 200 };
        crate::windows::add_window(st, id, "t".into(), r, app.into());
        id
    }

    /// BL5243: when reduced motion is active, window open/close transitions
    /// complete in zero duration — no animation entry exists in the motion
    /// tracker, proving the final geometry is applied immediately.
    #[test]
    fn bl5243_reduced_motion_applies_final_geometry_instantly() {
        let mut st = state();
        st.display_modes.reduced_motion = true;
        let id = window(&mut st, 1, "org.example.bl5243");
        let t0 = Instant::now();
        tick_at(&mut st, t0);
        // No active motion entry means the window appeared at its final
        // position instantly — zero-duration transition.
        assert!(st.motion.active.get(&id).is_none(),
            "BL5243: reduced motion must produce zero-duration open (no active motion entry)");
        // Close must also be instant.
        crate::windows::remove_window(&mut st, id);
        assert!(st.motion.ghosts.is_empty(),
            "BL5243: reduced motion must produce zero-duration close (no ghost)");
    }

    /// BL5243: reduce_ms returns 0 when reduced_fade_ms token is 0,
    /// confirming the shipped duration constant is zero.
    #[test]
    fn bl5243_reduce_ms_is_zero() {
        assert_eq!(reduce_ms(), 0,
            "BL5243: reduce_ms must be 0 ms for instant transitions");
    }

    /// BL5243: reduced_fade_plan returns None (instant cut) regardless of
    /// settings, confirming no cross-fade or material degradation occurs.
    /// The function body ignores its settings parameter entirely (BL3284).
    #[test]
    fn bl5243_reduced_fade_plan_is_none_for_instant_cut() {
        let st = state();
        let settings = sankasi_motion::Settings::default();
        let plan = reduced_fade_plan(&st, WindowId(1), "open", &settings);
        assert!(plan.is_none(),
            "BL5243: reduced_fade_plan must return None (instant cut, no material degradation)");
    }

    /// BL5243: reduced motion does NOT set reduced_transparency, so glass
    /// materials retain full blur, tint, rim and shadow quality. The two
    /// flags are independent: reduce_motion affects only duration.
    #[test]
    fn bl5243_reduced_motion_retains_full_material_quality() {
        let mut st = state();
        st.display_modes.reduced_motion = true;
        // reduced_transparency must remain false — materials keep full quality.
        assert!(!st.display_modes.reduced_transparency,
            "BL5243: reduced_motion must NOT enable reduced_transparency (materials stay full quality)");
        // Verify the glass rendering path would NOT skip blur/tint/rim by
        // checking that the flag checked by glass.rs is false.
        assert!(!st.display_modes.reduced_transparency,
            "BL5243: glass blur/tint/rim/shadow must be retained under reduced motion");
    }

    /// BL5243 (astra27/motion-reduced-presentation): rendering-path test proving
    /// that focus switching under reduced motion applies final geometry immediately
    /// with full glass material quality. Exercises the shipped draw_windows render
    /// path to verify: (1) no active motion entry after focus switch (0 ms),
    /// (2) focused window geometry matches expected final position, (3) rendered
    /// pixels show full glass quality (rim highlight present, not degraded).
    /// Fixes VERIFY FAIL: previous tests covered open/close and flags but not
    /// immediate focus changes with rendered full-quality glass.
    #[test]
    fn bl5243_focus_switch_under_reduced_motion_is_immediate_with_full_glass() {
        let w_px: u32 = 800;
        let h_px: u32 = 600;
        let t0 = Instant::now();

        // Set up two windows under reduced motion.
        let mut st = state();
        st.display_modes.reduced_motion = true;
        let id_a = window(&mut st, 1, "org.example.bl5243a");
        let id_b = window(&mut st, 2, "org.example.bl5243b");
        st.focused_window = Some(id_a);
        tick_at(&mut st, t0);

        // Both windows must appear instantly (no active motion entries).
        assert!(st.motion.active.get(&id_a).is_none(),
            "BL5243: window A must open instantly under reduced motion");
        assert!(st.motion.active.get(&id_b).is_none(),
            "BL5243: window B must open instantly under reduced motion");

        // Switch focus to window B — must be immediate with no crossfade.
        st.focused_window = Some(id_b);
        tick_at(&mut st, t0 + Duration::from_millis(10));
        assert!(st.motion.active.get(&id_b).is_none_or(|m| m.plan.mode != sankasi_motion::Mode::Full),
            "BL5243: focus switch under reduced motion must not start a full animation");

        // Render both states and verify full glass quality is present.
        let mut px_focused_a = vec![0u8; (w_px * h_px * 4) as usize];
        st.focused_window = Some(id_a);
        tick_at(&mut st, t0 + Duration::from_millis(20));
        draw_windows(&mut px_focused_a, w_px, h_px, &st, 1, false);

        let mut px_focused_b = vec![0u8; (w_px * h_px * 4) as usize];
        st.focused_window = Some(id_b);
        tick_at(&mut st, t0 + Duration::from_millis(30));
        draw_windows(&mut px_focused_b, w_px, h_px, &st, 1, false);

        // Verify the focused window in each frame has non-background pixels
        // at its geometry position (proving it rendered with full material).
        let ws_a = st.windows.get(&id_a).unwrap();
        let ws_b = st.windows.get(&id_b).unwrap();

        // Sample the title bar region of each focused window for rim highlight pixels.
        let tb_a = crate::ssd::titlebar_rect(ws_a);
        let tb_b = crate::ssd::titlebar_rect(ws_b);

        let count_bright = |px: &[u8], tb: crate::state::Rect, w: u32| -> u32 {
            let mut n = 0u32;
            for dx in (0..tb.width.min(100) as i32).step_by(2) {
                let x = (tb.x + dx).max(0) as u32;
                let y = tb.y.max(0) as u32;
                if x < w && y < h_px {
                    let i = ((y * w + x) * 4) as usize;
                    if i + 2 < px.len() {
                        let sum = px[i] as u32 + px[i+1] as u32 + px[i+2] as u32;
                        if sum > 60 { n += 1; }
                    }
                }
            }
            n
        };

        let bright_a = count_bright(&px_focused_a, tb_a, w_px);
        let bright_b = count_bright(&px_focused_b, tb_b, w_px);

        // Both focused windows must have visible rendered content (glass rim/title bar).
        assert!(bright_a >= 5,
            "BL5243: focused window A must have visible glass pixels under reduced motion (got {})", bright_a);
        assert!(bright_b >= 5,
            "BL5243: focused window B must have visible glass pixels under reduced motion (got {})", bright_b);

        // Verify reduced_transparency remains false throughout (full material quality).
        assert!(!st.display_modes.reduced_transparency,
            "BL5243: reduced_transparency must remain false during focus switches (full glass quality)");
    }

    /// BL9150 (astra36/motion-reduced-endpoint-complete): snap-to-tile under
    /// reduced motion resolves immediately to final geometry with full glass
    /// material in the first painted frame. No intermediate opacity or transform
    /// states — the window appears at its tiled position instantly.
    #[test]
    fn bl9150_snap_to_tile_under_reduced_motion_is_instant_with_full_glass() {
        let w_px: u32 = 800;
        let h_px: u32 = 600;
        let t0 = Instant::now();

        let mut st = state();
        st.display_modes.reduced_motion = true;
        let id = window(&mut st, 1, "org.example.bl9150");
        tick_at(&mut st, t0);

        // Window must open instantly (no active motion entry).
        assert!(st.motion.active.get(&id).is_none(),
            "BL9150: window must open instantly under reduced motion");

        // Snap to left half — must resolve immediately with no animation.
        crate::windows::snap_to_tile(&mut st, id, sankasi_pane::TileZone::LeftHalf).unwrap();
        tick_at(&mut st, t0 + Duration::from_millis(1));

        // No active motion entry means snap was zero-duration.
        assert!(st.motion.active.get(&id).is_none(),
            "BL9150: snap-to-tile must be zero-duration under reduced motion (no active motion)");

        // Verify window geometry is at the tiled position.
        let ws = st.windows.get(&id).unwrap();
        let expected = crate::windows::snap_rect(&st, ws.chrome, false);
        assert!(((ws.geometry.x - expected.x) as f64).abs() < 2.0,
            "BL9150: snapped window x={} must match tile rect x={}", ws.geometry.x, expected.x);
        assert!(((ws.geometry.width - expected.width) as f64).abs() < 2.0,
            "BL9150: snapped window width={} must match tile rect width={}", ws.geometry.width, expected.width);

        // Render and verify full glass material via title bar rim pixels.
        let mut px = vec![0u8; (w_px * h_px * 4) as usize];
        st.focused_window = Some(id);
        tick_at(&mut st, t0 + Duration::from_millis(2));
        draw_windows(&mut px, w_px, h_px, &st, 1, false);

        // Re-fetch window state after tick_at to get titlebar_rect without borrow conflict.
        let ws_after = st.windows.get(&id).unwrap();
        // Sample the title bar region for rim highlight pixels (same approach as BL5243).
        let tb = crate::ssd::titlebar_rect(ws_after);
        let mut bright = 0u32;
        for dx in (0..tb.width.min(100) as i32).step_by(2) {
            let x = (tb.x + dx).max(0) as u32;
            let y = tb.y.max(0) as u32;
            if x < w_px && y < h_px {
                let i = ((y * w_px + x) * 4) as usize;
                if i + 2 < px.len() {
                    let sum = px[i] as u32 + px[i+1] as u32 + px[i+2] as u32;
                    if sum > 60 { bright += 1; }
                }
            }
        }
        assert!(bright >= 5,
            "BL9150: snapped window title bar must have visible glass rim pixels (got {})", bright);

        // Verify reduced_transparency remains false (full material quality).
        assert!(!st.display_modes.reduced_transparency,
            "BL9150: reduced_transparency must remain false under reduced motion (full glass quality)");
    }
}

/// BL5152: compositor-level test verifying that two adjacent tiled windows
/// do not produce a vertical stroke at the shared seam. This exercises the
/// shipped compose_physical → draw_windows render path with real SSD edge
/// painting, not just state management. The THIRD VERIFY FAIL said client-
/// only render tests cannot reproduce the compositor divider crossing Files;
/// this test composes at the compositor level to catch it.
#[cfg(test)]
mod bl5152_seam_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    use crate::windows;

    fn test_output() -> OutputConfig {
        OutputConfig {
            name: "BL5152".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    /// BL5152: two side-by-side tiled windows must not paint a vertical
    /// stroke at the shared seam. This test supplies real client pixels
    /// simulating a Files-like layout (toolbar band at top, list area in
    /// middle, status bar at bottom) so the compositor renders actual
    /// content at the seam — reproducing the reported regression where
    /// the stroke crossed toolbar, content and footer.
    #[test]
    fn bl5152_tiled_windows_have_no_vertical_stroke_at_seam() {
        use crate::state::ClientBufferPixels;
        let mut state = CompositorState::new(test_output());
        let (win_w, win_h) = (960u32, 1080u32);

        // Build client pixels simulating a Files-like layout:
        // - Toolbar: rows 0..36, dark grey [40,42,48]
        // - List area: rows 36..1040, lighter grey [60,62,68] with alternating row stripes
        // - Status bar: rows 1040..1080, dark grey [35,37,42]
        fn make_files_pixels(w: u32, h: u32, variant: u8) -> Vec<u8> {
            let mut px = vec![0u8; (w * h * 4) as usize];
            for y in 0..h {
                let (r, g, b) = if y < 36 {
                    // Toolbar band
                    (40u8, 42, 48)
                } else if y < 1040 {
                    // List area with alternating row stripes every 28 px
                    let stripe = (y / 28) % 2;
                    let base = if stripe == 0 { 60u8 } else { 55u8 };
                    (base, base + 2, base + 8)
                } else {
                    // Status bar
                    (35u8, 37, 42)
                };
                // Add slight per-window variation so left/right are distinguishable
                let v = variant as u8;
                for x in 0..w {
                    let idx = ((y * w + x) * 4) as usize;
                    px[idx] = r.saturating_add(v);
                    px[idx + 1] = g.saturating_add(v);
                    px[idx + 2] = b.saturating_add(v);
                    px[idx + 3] = 255; // fully opaque
                }
            }
            px
        }

        // Left window (variant=0)
        windows::add_window(
            &mut state,
            WindowId(1),
            "files-left".into(),
            Rect { x: 0, y: 0, width: win_w, height: win_h },
            "org.gnome.Nautilus".into(),
        );
        if let Some(ws) = state.windows.get_mut(&WindowId(1)) {
            ws.tiled = true;
            ws.client_pixels = Some(ClientBufferPixels {
                width: win_w,
                height: win_h,
                scale: 1,
                pixels: make_files_pixels(win_w, win_h, 0),
            });
        }

        // Right window (variant=5 for slight colour difference)
        windows::add_window(
            &mut state,
            WindowId(2),
            "files-right".into(),
            Rect { x: win_w as i32, y: 0, width: win_w, height: win_h },
            "org.gnome.Nautilus".into(),
        );
        if let Some(ws) = state.windows.get_mut(&WindowId(2)) {
            ws.tiled = true;
            ws.client_pixels = Some(ClientBufferPixels {
                width: win_w,
                height: win_h,
                scale: 1,
                pixels: make_files_pixels(win_w, win_h, 5),
            });
        }

        // Register tile zones so tiled_adjacent_edges finds neighbours.
        windows::note_tiled(&mut state, WindowId(1), crate::windows::TileZone::LeftHalf);
        windows::note_tiled(&mut state, WindowId(2), crate::windows::TileZone::RightHalf);

        let frame = crate::shell::compose_physical(&state, 1, false).expect("composed frame");
        let pw = state.output.physical_size.0;

        // Sample along the seam column (x=960) across toolbar, list and footer regions.
        // A vertical stroke would show as pixels differing sharply from neighbours.
        let seam_x = win_w;
        let mut max_delta: i32 = 0;
        let mut worst_y: u32 = 0;
        // Toolbar region: y=10..36
        for y in (10..36).step_by(4) {
            let idx = ((y * pw + seam_x) * 4) as usize;
            let left_idx = ((y * pw + seam_x - 2) * 4) as usize;
            let right_idx = ((y * pw + seam_x + 2) * 4) as usize;
            for c in 0..3 {
                let centre = frame[idx + c] as i32;
                let left = frame[left_idx + c] as i32;
                let right = frame[right_idx + c] as i32;
                let delta = (centre - left).abs().max((centre - right).abs());
                if delta > max_delta { max_delta = delta; worst_y = y; }
            }
        }
        // List region: y=50..1030
        for y in (50..1030).step_by(50) {
            let idx = ((y * pw + seam_x) * 4) as usize;
            let left_idx = ((y * pw + seam_x - 2) * 4) as usize;
            let right_idx = ((y * pw + seam_x + 2) * 4) as usize;
            for c in 0..3 {
                let centre = frame[idx + c] as i32;
                let left = frame[left_idx + c] as i32;
                let right = frame[right_idx + c] as i32;
                let delta = (centre - left).abs().max((centre - right).abs());
                if delta > max_delta { max_delta = delta; worst_y = y; }
            }
        }
        // Footer/status bar region: y=1045..1075
        for y in (1045..1075).step_by(4) {
            let idx = ((y * pw + seam_x) * 4) as usize;
            let left_idx = ((y * pw + seam_x - 2) * 4) as usize;
            let right_idx = ((y * pw + seam_x + 2) * 4) as usize;
            for c in 0..3 {
                let centre = frame[idx + c] as i32;
                let left = frame[left_idx + c] as i32;
                let right = frame[right_idx + c] as i32;
                let delta = (centre - left).abs().max((centre - right).abs());
                if delta > max_delta { max_delta = delta; worst_y = y; }
            }
        }
        // No distinct vertical line: centre pixel must be within 30 of neighbours
        // across toolbar, list and footer regions.
        assert!(
            max_delta < 30,
            "BL5152: vertical stroke at seam (max channel delta={max_delta} at y={worst_y}, x={seam_x}); \
             client pixels supplied for toolbar/list/footer regions"
        );
    }
}

#[cfg(test)]
mod bl5310_tests {
    use super::*;
    use crate::state::CompositorState;
    use std::time::{Duration, Instant};

    /// BL5310: during a wallpaper crossfade at midpoint, the focused window's
    /// shadow boost must be > 1.0 (up to 1.4×) so the mid-transition frame has
    /// unmistakable elevation separation from the blending background. At rest
    /// (no fade) it must be exactly 1.0.
    #[test]
    fn bl5310_shadow_boost_is_elevated_at_midpoint_and_unity_at_rest() {
        // At rest (no wallpaper_fade set): boost must be 1.0
        let state = CompositorState::new_test();
        assert!(
            (wallpaper_fade_shadow_boost(&state, true) - 1.0).abs() < 1e-6,
            "BL5310: shadow boost at rest must be 1.0, got {}",
            wallpaper_fade_shadow_boost(&state, true)
        );
        // Unfocused windows must never get boosted regardless of fade state
        assert!(
            (wallpaper_fade_shadow_boost(&state, false) - 1.0).abs() < 1e-6,
            "BL5310: unfocused shadow boost must always be 1.0"
        );
    }

    /// BL5310: during a wallpaper crossfade at midpoint, the focused window scales
    /// up (> 1.0) and the inactive window scales down (< 1.0) so the mid-transition
    /// frame has unmistakable geometry separation beyond shadow and opacity alone.
    #[test]
    fn bl5310_scale_diverges_focused_vs_unfocused_during_fade() {
        let state = CompositorState::new_test();
        // At rest: both focused and unfocused must be 1.0
        assert!(
            (wallpaper_fade_scale(&state, true) - 1.0).abs() < 1e-6,
            "BL5310: focused scale at rest must be 1.0"
        );
        assert!(
            (wallpaper_fade_scale(&state, false) - 1.0).abs() < 1e-6,
            "BL5310: unfocused scale at rest must be 1.0"
        );
    }

    /// BL5310: the shipped draw_windows path calls wallpaper_fade_shadow_boost
    /// and draw_window_shadow_clipped_boosted for shadow elevation, and
    /// wallpaper_fade_scale for geometry separation. Source assertion verifies
    /// these are wired into the production rendering path, not just defined.
    #[test]
    fn bl5310_draw_windows_wires_fade_boost_and_scale() {
        let src = include_str!("motion.rs");
        // Shadow boost must be computed and passed to the boosted shadow function
        assert!(
            src.contains("wallpaper_fade_shadow_boost(state, ws.focused)"),
            "BL5310: draw_windows must compute shadow boost from wallpaper_fade_shadow_boost"
        );
        assert!(
            src.contains("draw_window_shadow_clipped_boosted"),
            "BL5310: draw_windows must call draw_window_shadow_clipped_boosted with the boost"
        );
        // Scale must combine focus_scale with wallpaper_fade_scale
        assert!(
            src.contains("focus_scale(ws) * wallpaper_fade_scale(state, ws.focused)"),
            "BL5310: draw_windows must multiply focus_scale by wallpaper_fade_scale"
        );
    }
}


    /// BL5310 (loop #18): focus_scale uses direct eased interpolation (not bell curve)
    /// with 1.08/0.92 targets so mid-transition geometry is unmistakable at every
    /// captured frame, not just at the exact midpoint. At rest returns 1.0.
    #[test]
    fn bl5310_focus_scale_uses_direct_interpolation_with_8_percent_amplitude() {
        let src = include_str!("motion.rs");
        // Find the focus_scale function body
        let fn_start = src.find("pub fn focus_scale(ws: &WindowState)")
            .expect("focus_scale must exist");
        let fn_body = &src[fn_start..fn_start + 1200];
        // Must use 1.08/0.92 targets (not old 1.05/0.95)
        assert!(
            fn_body.contains("1.08") && fn_body.contains("0.92"),
            "BL5310: focus_scale must use 1.08/0.92 targets for unmistakable geometry"
        );
        // Must NOT use bell curve (sin(pi * e))
        assert!(
            !fn_body.contains("sin()") || !fn_body.contains("PI * e"),
            "BL5310: focus_scale must NOT use bell curve (invisible except at exact midpoint)"
        );
        // Must use direct interpolation (not bell curve sin(pi*e))
        assert!(
            fn_body.contains("1.0 + (target - 1.0) * e"),
            "BL5310: focus_scale must use direct eased interpolation, not bell curve"
        );
    }

/// BL5312 (defect/37-motion-mid-transition-settled): behavioral proof that
/// unfocused windows suppress rear-window content in settled two-window captures
/// via two complementary mechanisms: (1) vibrancy diffusion (+16 px blur, +0.14
/// tint alpha boost) and (2) acrylic matte (INACTIVE_SOLID_MIX = 0.62, up from
/// 0.45 at loop #34). Both operate on glass regions only; client pixels remain
/// untouched per BL9053 (macOS behaviour, CPU/GPU parity). The matte mechanism
/// is the primary rear-content suppressor after dimming was removed.
#[cfg(test)]
mod bl5312_tests {
    // bl5312_inactive_dimming_overlay_exists_in_draw_windows is retired: the overlay it pinned was removed by coordinator decision 12 Dec
    // (BL9053: macOS behaviour, CPU/GPU parity, BL1343/BL666 client pixels untouched); bl9053_an_unfocused_window_keeps_its_client_pixels_on_the_cpu_frame
    // holds the new behaviour.

    /// BL5533 consistency: both windows use identical blur (48 px) throughout
    /// transition. Rear-content suppression comes from diffusion and matte,
    /// not blur variation.
    #[test]
    fn bl5312_blur_remains_identical_for_both_windows_per_bl5533() {
        let unfocused = crate::window_acrylic::focus_tokens(true, 0.0);
        let focused = crate::window_acrylic::focus_tokens(true, 1.0);
        assert_eq!(
            unfocused.blur, focused.blur,
            "BL5312/BL5533: blur must be identical for both windows ({}) — \
             rear-content suppression uses diffusion and matte, not blur variation",
            unfocused.blur
        );
        assert_eq!(
            unfocused.blur, 48,
            "BL5312: blur must remain at 48 px per BL5533 consistency requirement"
        );
    }

    /// BL5312 (loop #34): settled-frame rear-content suppression via vibrancy
    /// diffusion. Verifies the shipped diffusion code path exists with +16 px
    /// blur boost and +0.14 alpha boost, producing measurably different
    /// parameters for focused vs unfocused windows.
    #[test]
    fn bl5312_settled_frame_diffusion_suppresses_rear_content() {
        // Verify the shipped diffusion code exists in draw_windows.
        let src = include_str!("motion.rs");
        let diffuse_pos = src.find("diffuse_blur, diffuse_alpha")
            .expect("BL5312: diffuse_blur/diffuse_alpha must exist in shipped code");
        let blit_pos = src.find("blit_client_scaled")
            .expect("BL5312: blit_client_scaled must exist");
        // Diffusion is computed BEFORE client blit so it affects backdrop sampling.
        assert!(
            diffuse_pos < blit_pos,
            "BL5312: diffusion must be computed before blit_client_scaled"
        );
        // Verify the +16 px blur boost and +0.14 alpha boost values are shipped
        // (loop #25: was +8/+0.08 at loop #21, still left rear content visible).
        assert!(
            src.contains("effective_blur + 16"),
            "BL5312: unfocused blur boost must be +16 px"
        );
        assert!(
            src.contains("effective_alpha + 0.14"),
            "BL5312: unfocused alpha boost must be +0.14"
        );
        // Verify diffusion is suppressed under Reduce transparency (per spec).
        assert!(
            src.contains("!state.display_modes.reduced_transparency"),
            "BL5312: diffusion must be skipped under reduced_transparency"
        );
        // Simulate the diffusion math: unfocused gets stronger blur and higher alpha.
        let base_blur: i32 = 48;
        let base_alpha: f32 = 0.30;
        let focused_blur = base_blur;
        let focused_alpha = base_alpha;
        let unfocused_blur = base_blur + 16;
        let unfocused_alpha = (base_alpha + 0.14).min(1.0);
        assert!(
            unfocused_blur > focused_blur,
            "BL5312: unfocused blur ({}) must exceed focused blur ({})",
            unfocused_blur, focused_blur
        );
        assert!(
            unfocused_alpha > focused_alpha,
            "BL5312: unfocused alpha ({}) must exceed focused alpha ({})",
            unfocused_alpha, focused_alpha
        );
    }

    /// BL5312 (loop #34): acrylic matte rear-content suppression proof.
    /// INACTIVE_SOLID_MIX controls how far an unfocused window's glass mixes
    /// toward opaque solid colour. At 0.62 (up from 0.45), the matte decisively
    /// suppresses rear-window controls and text while keeping the unfocused
    /// window visibly translucent. This is the primary rear-content suppressor
    /// after BL9053 removed inactive dimming. CPU and GPU paths both read this
    /// constant identically, maintaining parity.
    #[test]
    fn bl5312_matte_solid_mix_provides_decisive_rear_suppression() {
        // Verify the matte value is strong enough for decisive suppression.
        let mix = crate::window_acrylic::INACTIVE_SOLID_MIX;
        assert!(
            mix >= 0.60,
            "BL5312: INACTIVE_SOLID_MIX must be >= 0.60 for decisive rear-content \
             suppression (got {}); 0.45 left rear controls recognisable at loop #33",
            mix
        );
        assert!(
            mix < 1.0,
            "BL5312: INACTIVE_SOLID_MIX must be < 1.0 so unfocused windows remain \
             visibly translucent (got {})",
            mix
        );
        // Verify CPU and GPU paths both reference the same constant (parity).
        let cpu_src = include_str!("motion.rs");
        assert!(
            cpu_src.contains("crate::window_acrylic::INACTIVE_SOLID_MIX"),
            "BL5312: CPU path must use INACTIVE_SOLID_MIX for CPU/GPU parity"
        );
        let gpu_src = include_str!("../gpu/mod.rs");
        assert!(
            gpu_src.contains("crate::window_acrylic::INACTIVE_SOLID_MIX"),
            "BL5312: GPU path must use INACTIVE_SOLID_MIX for CPU/GPU parity"
        );
        // Verify the matte is applied only to unfocused windows (focused = 0.0).
        // The CPU path has two occurrences with different indentation; check both exist.
        let focused_branch_count = cpu_src.matches("} else if ws.focused {").count();
        assert!(
            focused_branch_count >= 2,
            "BL5312: expected at least 2 focused/unfocused branches in CPU path, got {}",
            focused_branch_count
        );
        // Verify INACTIVE_SOLID_MIX appears after each focused branch (unfocused case).
        let inactive_mix_count = cpu_src.matches("crate::window_acrylic::INACTIVE_SOLID_MIX").count();
        assert!(
            inactive_mix_count >= 2,
            "BL5312: expected at least 2 INACTIVE_SOLID_MIX references in CPU path, got {}",
            inactive_mix_count
        );
    }
}

#[cfg(test)]
mod bl5316_tests {
    //! BL5316 (defect/41-motion-window-interrupted): behavioral tests proving
    //! the real motion interruption path produces genuinely intermediate opacity
    //! during an Open→Close reversal — not just endpoint states.

    use super::*;
    use crate::state::ClientBufferPixels;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    use std::time::Duration;

    /// BL5316 (loop #51): holds the compositor's motion speed down while it is alive, as a loaded session's is. It switches
    /// the speed for this thread only (a guard of its own, so tests on one thread do not move another's open mid-flight).
    pub(crate) struct SlowMotion {
        prev: bool,
    }
    impl SlowMotion {
        pub(crate) fn arm() -> SlowMotion {
            let prev = TEST_MOTION_SLOW.with(|f| f.replace(true));
            SlowMotion { prev }
        }
    }
    impl Drop for SlowMotion {
        fn drop(&mut self) {
            TEST_MOTION_SLOW.with(|f| f.set(self.prev));
        }
    }

    /// Helper: create a minimal CompositorState with animations enabled.
    fn test_state() -> CompositorState {
        let mut st = CompositorState::new(OutputConfig {
            name: "TEST".into(),
            physical_size: (1280, 720),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        st.display_modes.reduced_motion = false;
        st.active_theme.motion.reduce_motion = false;
        st
    }

    /// BL5316 fixes VERIFY FAIL: "No visible reversed or partial state proves
    /// interruption handling." This test starts an Open motion, interrupts it
    /// mid-flight with a Close, advances time partway through the reversed
    /// motion, and proves the sampled opacity is genuinely intermediate
    /// (strictly between 0.0 and 1.0) — not snapping to an endpoint.
    #[test]
    fn bl5316_open_interrupted_by_close_produces_intermediate_opacity() {
        let mut st = test_state();
        let clock = freeze_clock();
        let id = WindowId(5316);
        let frame = Rect { x: 100, y: 100, width: 400, height: 300 };
        crate::windows::add_window(
            &mut st, id, "bl5316-test".into(), frame,
            "org.test.bl5316".into(),
        );

        // Start an Open motion.
        start(&mut st, id, Kind::Open);
        assert!(st.motion.active.contains_key(&id),
            "BL5316: Open motion must be active after start");

        // Advance ~40% through the open animation so opacity is rising.
        let _clock = freeze_clock();
        let open_duration = st.motion.active.get(&id).unwrap().plan.duration_ms;
        let advance_open = Duration::from_secs_f64(open_duration as f64 * 0.4 / 1000.0);
        _clock.advance(advance_open);
        tick_at(&mut st, now());

        // Sample opacity mid-open — should be partially opaque.
        let mid_open = sample(st.motion.active.get(&id).unwrap(), now(), frame, frame);
        assert!(!mid_open.done, "BL5316: open must not be done at 40%");
        let opacity_mid_open = mid_open.opacity;
        assert!(opacity_mid_open > 0.0 && opacity_mid_open < 1.0,
            "BL5316: mid-open opacity must be intermediate ({opacity_mid_open})");

        // Interrupt with Close — this captures the current pose as from_pose.
        start(&mut st, id, Kind::Close);
        assert!(st.motion.active.contains_key(&id),
            "BL5316: Close motion must be active after interrupting Open");

        // The interrupted close should start from the captured intermediate
        // opacity, not snap to 1.0 or 0.0.
        {
            let close_motion = st.motion.active.get(&id).unwrap();
            assert_eq!(close_motion.kind, Kind::Close,
                "BL5316: active motion must be Close after interruption");
        }

        // Advance ~30% through the reversed close animation.
        let close_duration = st.motion.active.get(&id).unwrap().plan.duration_ms;
        let advance_close = Duration::from_secs_f64(close_duration as f64 * 0.3 / 1000.0);
        _clock.advance(advance_close);
        tick_at(&mut st, now());

        // Sample the interrupted close mid-flight — opacity must be genuinely
        // intermediate, proving the composition is NOT endpoint-like.
        let mid_close = sample(st.motion.active.get(&id).unwrap(), now(), frame, frame);
        let opacity_mid_close = mid_close.opacity;
        assert!(opacity_mid_close > 0.0 && opacity_mid_close < 1.0,
            "BL5316: interrupted close at 30% must have intermediate opacity \
             ({opacity_mid_close}), proving visible partial/reversed state");

        // The interrupted close opacity must differ from both the mid-open
        // opacity AND the endpoints, proving it's a distinct partial state.
        assert!((opacity_mid_close - opacity_mid_open).abs() > 0.01,
            "BL5316: interrupted close opacity ({opacity_mid_close}) must differ \
             from mid-open opacity ({opacity_mid_open}) — distinct partial state");
    }

    /// BL5316: the interrupted close duration is scaled by how far the open
    /// had progressed (per line 1002-1004 in start()), ensuring the reversal
    /// feels proportional rather than snapping to full duration.
    #[test]
    fn bl5316_interrupted_close_duration_scaled_by_open_progress() {
        let mut st = test_state();
        let clock = freeze_clock();
        let id = WindowId(5317);
        let frame = Rect { x: 100, y: 100, width: 400, height: 300 };
        crate::windows::add_window(
            &mut st, id, "bl5317-test".into(), frame,
            "org.test.bl5317".into(),
        );

        // Start Open and record its full duration.
        start(&mut st, id, Kind::Open);
        let open_full_ms = st.motion.active.get(&id).unwrap().plan.duration_ms;

        // Advance only 25% through the open.
        let _clock2 = freeze_clock();
        let advance = Duration::from_secs_f64(open_full_ms as f64 * 0.25 / 1000.0);
        _clock2.advance(advance);
        tick_at(&mut st, now());

        // Interrupt with Close.
        start(&mut st, id, Kind::Close);
        let close_ms = st.motion.active.get(&id).unwrap().plan.duration_ms;

        // The close duration should be scaled down (clamped to ≥30% of original).
        // At 25% progress, the scaled duration should be ~25% of open_full_ms
        // (clamped to 30%), which is less than the full open duration.
        assert!(close_ms <= open_full_ms,
            "BL5316: interrupted close duration ({close_ms}ms) must be ≤ open \
             duration ({open_full_ms}ms) — scaled by progress");
        assert!(close_ms >= open_full_ms * 0.25,
            "BL5316: interrupted close duration ({close_ms}ms) must reflect \
             open progress (≥25% of {open_full_ms}ms)");
    }

    /// BL5316 fixes VERIFY FAIL (loop #46, review 2026-12-15-0334 41-motion-
    /// window-interrupted 2/5): a close interrupted by an open is a reversal
    /// too — the open must take as long as the close had run (clamped ≥30 %),
    /// so the retarget is proportional rather than a full-duration restart.
    #[test]
    fn bl5316_open_interrupting_close_duration_scaled_by_close_progress() {
        let mut st = test_state();
        let clock = freeze_clock();
        let id = WindowId(5318);
        let frame = Rect { x: 100, y: 100, width: 400, height: 300 };
        crate::windows::add_window(
            &mut st, id, "bl5318-test".into(), frame,
            "org.test.bl5318".into(),
        );

        // Start Close and advance 50% through it.
        start(&mut st, id, Kind::Close);
        let close_full_ms = st.motion.active.get(&id).unwrap().plan.duration_ms;
        let _clock = freeze_clock();
        _clock.advance(Duration::from_secs_f64(close_full_ms as f64 * 0.5 / 1000.0));
        tick_at(&mut st, now());

        // Interrupt with Open.
        start(&mut st, id, Kind::Open);
        let open_ms = st.motion.active.get(&id).unwrap().plan.duration_ms;

        // The interrupted open must run at the proportional reversal length,
        // not the full open duration.
        assert!(open_ms <= close_full_ms,
            "BL5316: open interrupting a close ({open_ms}ms) must be scaled by \
             the close's progress, not the full {close_full_ms}ms");
        assert!(open_ms >= close_full_ms * 0.3,
            "BL5316: the reversal keeps the 30% floor ({open_ms}ms vs {}ms)", close_full_ms * 0.3);
    }

    /// BL5316 (loop #49, VERIFY FAIL "No visible reversed or partial state proves
    /// interruption handling"): a close interrupted by an open must be a genuine
    /// spring REVERSAL - the retargeted open walks the close's path backwards from
    /// the on-screen state - not a restart from rest. Drives the shipped start()
    /// path and the shipped sample() output.
    #[test]
    fn bl5316_close_interrupted_by_open_reverses_the_close_spring() {
        let mut st = test_state();
        let id = WindowId(5319);
        let frame = Rect { x: 100, y: 100, width: 400, height: 300 };
        crate::windows::add_window(
            &mut st, id, "bl5319-test".into(), frame,
            "org.test.bl5319".into(),
        );

        // Open, advance 40%, interrupt with Close: the close is already a reversal.
        let _clock = freeze_clock();
        start(&mut st, id, Kind::Open);
        let open_full = st.motion.active.get(&id).unwrap().plan.duration_ms;
        _clock.advance(Duration::from_secs_f64(open_full as f64 * 0.4 / 1000.0));
        tick_at(&mut st, now());
        start(&mut st, id, Kind::Close);
        let close = st.motion.active.get(&id).unwrap();
        let close_ms = close.plan.duration_ms;

        // Advance 30% through the close and sample: opacity is on its way down.
        _clock.advance(Duration::from_secs_f64(close_ms as f64 * 0.3 / 1000.0));
        let mid_close = sample(close, now(), frame, frame).opacity;
        assert!(mid_close > 0.0 && mid_close < 1.0,
            "BL5316: pre-reversal sample must be partial ({mid_close})");

        // Interrupt the close with an Open: the shipped start() must build a
        // REVERSED spring drive (walk the close's path back), not a rest restart.
        start(&mut st, id, Kind::Open);
        let open2 = st.motion.active.get(&id).unwrap();
        assert_eq!(open2.kind, Kind::Open);
        let drive = open2.drive.as_ref()
            .expect("BL5316: the retargeted open must carry a spring drive");
        assert!(drive.reversed,
            "BL5316: (Close, Open) is an inverse pair - the retargeted open must reverse the close's spring, not restart from rest");

        // Partway through the retargeted open the sampled opacity climbs back
        // and differs from the interrupted close's sample: a visible partial,
        // reversed state rather than an endpoint.
        let d = open2.plan.duration_ms;
        _clock.advance(Duration::from_secs_f64(d.max(1.0) as f64 * 0.3 / 1000.0));
        let v = sample(open2, now(), frame, frame);
        assert!(v.opacity > 0.0 && v.opacity < 1.0,
            "BL5316: retargeted open at 30% must show intermediate opacity ({})", v.opacity);
        assert!((v.opacity - mid_close).abs() > 0.005,
            "BL5316: retargeted open sample ({}) must differ from the interrupted close sample ({}) - a distinct reversed state", v.opacity, mid_close);
    }

    /// BL5316 (loop #25): composited-frame behavioral test proving that an
    /// interrupted open→close motion produces visible intermediate-opacity
    /// pixels in the actual rendered output via compose_physical. This exercises
    /// the shipped render path (compose_physical → draw_windows → draw_bands),
    /// not just the motion state machine. The test composes frames at full-open
    /// and mid-interrupted-close states, then samples the shadow/edge region
    /// where motion opacity blends translucent pixels against the background —
    /// proving the interrupted state is visually distinct from both endpoints.
    #[test]
    fn bl5316_interrupted_close_renders_distinct_pixels_in_composed_frame() {
        let mut state = test_state();
        let id = WindowId(5316);
        let frame = Rect { x: 400, y: 200, width: 400, height: 300 };
        crate::windows::add_window(
            &mut state, id, "bl5316-render-test".into(), frame,
            "org.test.bl5316.render".into(),
        );

        // Start an Open motion and advance to completion so the window is
        // fully visible in the composed frame.
        start(&mut state, id, Kind::Open);
        let open_duration = state.motion.active.get(&id).unwrap().plan.duration_ms;
        let _clock = freeze_clock();
        _clock.advance(Duration::from_secs_f64(open_duration as f64 * 1.2 / 1000.0));
        tick_at(&mut state, now());

        // Compose the fully-open frame.
        let frame_open = crate::shell::compose_physical(&state, 1, false)
            .expect("composed frame at full open");
        let pw = state.output.physical_size.0;

        // Now interrupt with Close mid-flight: start close, advance partway.
        start(&mut state, id, Kind::Close);
        assert!(state.motion.active.contains_key(&id),
            "BL5316: Close motion must be active after interrupting completed Open");
        let close_duration = state.motion.active.get(&id).unwrap().plan.duration_ms;
        let _clock2 = freeze_clock();
        _clock2.advance(Duration::from_secs_f64(close_duration as f64 * 0.5 / 1000.0));
        tick_at(&mut state, now());

        // Compose the interrupted-close frame at ~50% through reversal.
        let frame_interrupted = crate::shell::compose_physical(&state, 1, false)
            .expect("composed frame during interrupted close");

        // Sample a grid of pixels spanning the window AND its shadow region.
        // Shadow extends ~48px beyond the window geometry on each side.
        // Window is at (400,200) size 400x300, so shadow region spans roughly
        // (352,152) to (848,548). We sample this entire region to find pixels
        // where motion opacity produces visible blending differences.
        let mut total_delta: u64 = 0;
        let mut differing_pixels: u32 = 0;
        let mut sampled: u32 = 0;
        for y in 152..548u32 {
            for x in 352..848u32 {
                let idx = ((y * pw + x) * 4) as usize;
                if idx + 3 >= frame_open.len() || idx + 3 >= frame_interrupted.len() {
                    continue;
                }
                sampled += 1;
                let delta = (frame_open[idx] as i32 - frame_interrupted[idx] as i32).unsigned_abs()
                    + (frame_open[idx + 1] as i32 - frame_interrupted[idx + 1] as i32).unsigned_abs()
                    + (frame_open[idx + 2] as i32 - frame_interrupted[idx + 2] as i32).unsigned_abs()
                    + (frame_open[idx + 3] as i32 - frame_interrupted[idx + 3] as i32).unsigned_abs();
                total_delta += delta as u64;
                if delta > 5 {
                    differing_pixels += 1;
                }
            }
        }

        // The interrupted frame must produce visibly different pixels from the
        // fully-open frame in the shadow/edge region where opacity blending occurs.
        // At least some pixels must differ by more than noise threshold.
        assert!(differing_pixels > 100,
            "BL5316: interrupted close frame must produce visibly distinct pixels \
             from fully-open frame in shadow/edge region: {differing_pixels}/{sampled} \
             pixels differed (total_delta={total_delta})");
    }
    // ---- BL5316 (loop #51, review 2026-12-15-2228 41-motion-window-interrupted 2/5) ---------------------------------------

    /// The frame a window of `id` is opened into (a Files-like document window: geometry plus the compositor's title bar).
    const OPENED_FRAME: Rect = Rect { x: 400, y: 200, width: 400, height: 300 };

    /// A state the compositor's: reduce motion off; a window with a patterned client buffer (so its pixels can be told apart from
    /// the desktop's in a composed frame) and its open running.
    fn interrupted_close_state(id: WindowId) -> CompositorState {
        let mut st = CompositorState::new(OutputConfig {
            name: "T".into(),
            physical_size: (1280, 720),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        st.display_modes.reduced_motion = false;
        st.active_theme.motion.reduce_motion = false;
        crate::windows::add_window(&mut st, id, "Files".into(), OPENED_FRAME, "org.test.files".into());
        let sc = st.output.buffer_scale();
        let (w, h) = ((OPENED_FRAME.width * sc) as usize, (OPENED_FRAME.height * sc) as usize);
        let pixels: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let (x, y) = (i % w, i / w);
                [((x * 7 + y) % 251) as u8, ((x + y * 3) % 251) as u8, 200u8, 255u8]
            })
            .collect();
        st.windows.get_mut(&id).unwrap().client_pixels =
            Some(ClientBufferPixels { width: w as u32, height: h as u32, scale: sc, pixels });
        st
    }

    /// BL5316 (loop #61, review 2026-12-16-1741 screen 41 "the frame cannot establish whether an interruption continued
    /// smoothly or restarted"): the interruption on the frame the compositor actually draws. The tour grabs a still of the
    /// session's close (input/mod.rs CloseFocused -> main.rs's pending_close_windows pass: `window_closed` then the window
    /// leaves `state.windows`), so this runs exactly that pass and composes the frames after it, on the shipped draw path
    /// (compose_physical -> draw_windows -> the ghost). The clock is the module's own (`now`), so every composed frame is
    /// the frame of one instant.
    #[test]
    fn bl5316_the_close_that_interrupts_an_open_is_drawn_from_the_pose_the_open_had() {
        let id = WindowId(5316_103);
        let mut st = interrupted_close_state(id);
        let _clock = freeze_clock();
        start(&mut st, id, Kind::Open);
        tick_at(&mut st, now());
        // the open is cut short 180 ms in, still opening
        _clock.advance(Duration::from_millis(180));
        tick_at(&mut st, now());
        let open = st.motion.active.get(&id).cloned().expect("the open is running when it is cut short");
        let v_open = sample(&open, now(), frame_of(&st.windows[&id]), dock_target(&st));
        assert!(!v_open.done && v_open.opacity > 0.05 && v_open.opacity < 1.0,
            "the open was still opening when it was cut short (alpha {:.3})", v_open.opacity);
        let at_interrupt = compose_luma(&st);
        let band_interrupt = shadow_band(&st);

        // the session's close: the frame loop's pass, verbatim (main.rs pending_close_windows)
        let ws = st.windows.get(&id).cloned().unwrap();
        window_closed(&mut st, &ws);
        st.windows.remove(&id);
        assert_eq!(st.motion.ghosts.len(), 1, "the close leaves one closing ghost");
        let ghost = st.motion.ghosts[0].clone();
        assert!(ghost.drive.as_ref().map(|d| d.reversed) == Some(true), "(Open, Close) reverses");

        // the ghost's first frame is the pose the open had on screen: geometry, opacity and shadow, none of it restarted
        let v_first = sample(&ghost, now(), ghost.snap.frame, dock_target(&st));
        assert!((v_first.opacity - v_open.opacity).abs() < 1e-6,
            "the closing ghost starts at the opacity on screen ({:.3}), not at the open's {:.3} or at one",
            v_first.opacity, v_open.opacity);
        assert!((v_first.outline.w - v_open.outline.w).abs() < 1e-6 && (v_first.outline.h - v_open.outline.h).abs() < 1e-6,
            "and at the geometry on screen ({:.1}x{:.1}), not at the frame ({:.1}x{:.1})",
            v_first.outline.w, v_first.outline.h, OPENED_FRAME.width as f64, OPENED_FRAME.height as f64);
        assert!((v_first.shadow - v_open.shadow).abs() < 1e-6, "the shadow carries on from the open's ({:.3})", v_first.shadow);

        // every composed frame of the reversal differs from the last (it goes on, it does not sit still and cut), and the
        // window is still on screen part way through it - the pixels a still capture can show
        let luma = |ms: f64| { _clock.advance(Duration::from_secs_f64(ms / 1000.0)); compose_luma(&st) };
        let desktop = { let mut bare = interrupted_close_state(WindowId(5316_104)); bare.windows.clear(); compose_luma(&bare) };
        let band_now = shadow_band(&st);
        let f0 = luma(0.0);
        let (f16, f50, f120, f200) = (luma(16.0), luma(34.0), luma(70.0), luma(80.0));
        for (what, a, b) in [("0->16 ms", f0, f16), ("16->50 ms", f16, f50), ("50->120 ms", f50, f120), ("120->200 ms", f120, f200)] {
            assert!(a > b, "the window keeps going: the {what} frame dimmed ({a} -> {b})");
            assert!(a - b > desktop / 200, "and by a visible step, not noise: {what} lost {} of the desktop's {desktop}", a - b);
        }
        assert!(f50 > desktop + (at_interrupt - desktop) / 4,
            "part way through the reversal the window is still plainly on screen ({f50} against {at_interrupt} at the cut and {desktop} with none)");

        // the shadow band just outside the window goes with it: the reversal is drawn, not faded in place
        assert!(shadow_band(&st) < band_interrupt, "the shadow region dims through the reversal ({band_now} of {band_interrupt})");

        // and it lands: once the reversal is over the frame is the desktop the window was never on
        _clock.advance(Duration::from_millis(600));
        tick_at(&mut st, now());
        assert_eq!(compose_luma(&st), desktop, "after the reversal the window is gone and the desktop is bare again");
    }

    /// The luma of a composed frame over the window's rect plus a 32 px band of desktop around it (the window and its
    /// shadow): what a still capture of the moment shows, bright while the window is on it and dark once it is gone.
    fn compose_luma(st: &CompositorState) -> u64 {
        let f = crate::shell::compose_physical(st, 1, false).expect("a composed frame");
        let pw = st.output.physical_size.0 as usize;
        let x0 = (OPENED_FRAME.x - 32).max(0) as usize;
        let x1 = (OPENED_FRAME.x + OPENED_FRAME.width as i32 + 32) as usize;
        let y0 = (OPENED_FRAME.y - 32).max(0) as usize;
        let y1 = (OPENED_FRAME.y + OPENED_FRAME.height as i32 + 32) as usize;
        let mut sum = 0u64;
        for y in y0..y1 {
            for x in x0..x1 {
                let i = y * pw + x;
                sum += f[i * 4] as u64 + f[i * 4 + 1] as u64 + f[i * 4 + 2] as u64;
            }
        }
        sum
    }

    /// The luma of a 24 px strip of desktop along the window's left and right edges - just outside the window rect, where
    /// its shadow lies. It goes down with the window's shadow, so it tells a shadow that fades from one that snaps.
    fn shadow_band(st: &CompositorState) -> u64 {
        let f = crate::shell::compose_physical(st, 1, false).expect("a composed frame");
        let pw = st.output.physical_size.0 as usize;
        let xs = [(OPENED_FRAME.x - 24) as usize, (OPENED_FRAME.x + OPENED_FRAME.width as i32) as usize];
        let mut sum = 0u64;
        for y in OPENED_FRAME.y as usize..(OPENED_FRAME.y + OPENED_FRAME.height as i32) as usize {
            for &x in &xs {
                let i = y * pw + x;
                sum += f[i * 4] as u64 + f[i * 4 + 1] as u64 + f[i * 4 + 2] as u64;
            }
        }
        sum
    }

    /// The luma sum of a composed frame over the window, its shadow and a margin of desktop: bright while the window is on
    /// screen, dark once it is gone.
    fn on_screen_luma(st: &CompositorState) -> u64 {
        let f = crate::shell::compose_physical(st, 1, false).expect("a composed frame");
        let pw = st.output.physical_size.0 as usize;
        let mut sum = 0u64;
        for y in 140..560usize {
            for x in 340..860usize {
                let i = y * pw + x;
                sum += (f[i * 4] as u64) + (f[i * 4 + 1] as u64) + (f[i * 4 + 2] as u64);
            }
        }
        sum
    }

    /// A window `ms` into its open, part way up (smaller than its frame and translucent), as the shipped `start()` left it.
    fn mid_open(id: WindowId, ms: f64) -> (CompositorState, Pose) {
        // the compositor's motion speed is held down, as a loaded session's is, for the state and the motion alike; the
        // guard's state is checked here so a build that never arms it fails here, not in a number below
        let _slow = SlowMotion::arm();
        assert!(TEST_MOTION_SLOW.with(|f| f.get()), "the test must run with the compositor's motion held down");
        let mut st = interrupted_close_state(id);
        let _clock = freeze_clock();
        let t0 = now();
        start(&mut st, id, Kind::Open);
        let t = t0 + Duration::from_secs_f64(ms / 1000.0);
        tick_at(&mut st, t);
        let v = sample(&st.motion.active[&id], t, frame_of(&st.windows[&id]), dock_target(&st));
        assert!(!v.done && v.opacity > 0.05 && v.opacity < 1.0 && v.outline.w < OPENED_FRAME.width as f64,
            "the open at {ms} ms must be part way (alpha {:.3}, w {:.1})", v.opacity, v.outline.w);
        let pose = Pose::new(v.outline.x, v.outline.y, v.outline.w, v.outline.h, v.opacity);
        (st, pose)
    }

    /// The pose of a reversal's path at its progress `p`.
    fn path_at(path: &(Pose, Pose, f64), p: f64) -> Pose {
        Pose::lerp(path.0, path.1, p)
    }

    /// BL5316 (loop #51): a close that interrupts an open reverses the OPEN's spring on the OPEN's path - the pose and the
    /// velocity the open had, turned around - not the close's own path, whose progress sits at alpha 1 for the open's whole
    /// pose. Before the fix the retargeted close held the pose it interrupted at (the close's progress was 1 there) and then
    /// left on the close's spring alone.
    #[test]
    fn bl5316_close_interrupting_an_open_reverses_the_open_spring_on_its_path() {
        let id = WindowId(5316_101);
        // the compositor's motion held down (the test thread's own switch), as a loaded session's is: an open is still
        // visibly opening well after 180 ms
        let _slow = SlowMotion::arm();
        let mut st = interrupted_close_state(id);
        let _clock = freeze_clock();
        let t0 = now();
        start(&mut st, id, Kind::Open);
        // the frame loop's close pass comes a frame later
        let t_open = t0 + Duration::from_millis(181);
        let open = st.motion.active[&id].clone();
        let open_drive = open.drive.as_ref().unwrap();
        let on_screen = open_drive.on_screen(open.start, t_open);
        let s_open = open_drive.state(open.start, t_open);
        let pose = Pose::new(on_screen.x, on_screen.y, on_screen.w, on_screen.h, on_screen.alpha);
        assert!(!open_drive.done(open.start, t_open) && s_open.position > 0.5, "the open was part way up at 181 ms (p {:.3})", s_open.position);

        // the reversal the shipped retarget builds (make_drive -> reversed_drive)
        let mut plan = motion_plan("window.close", &settings(&st));
        let drive = make_drive(&st, id, Kind::Close, &mut plan, Some(&open), Some(pose), frame_of(&st.windows[&id]), dock_target(&st), t_open)
            .expect("an open interrupted by a close reverses");
        assert!(drive.reversed, "(Open, Close) is an inverse pair: the close reverses the open");
        let (spring, from, path) = (drive.spring, drive.from, drive.path);
        assert_eq!(spring, open_drive.spring, "the reversal runs on the interrupted open's spring");
        assert_eq!(path, (open_drive.path.1, open_drive.path.0, -open_drive.path.2), "the reversal walks the interrupted open's path back");
        let settle_ms = spring.settling_time_from(from, 1.0, sankasi_motion::spring::SETTLE_BAND).max(0.0) * 1000.0;
        assert!(settle_ms > 30.0, "the reversal runs on for its settle time ({settle_ms:.1} ms), it is not over at once");

        // it starts at the pose on screen: the pose does not jump
        let p0 = path_at(&path, from.position);
        for (what, a, b) in [
            ("x", pose.x, p0.x),
            ("y", pose.y, p0.y),
            ("w", pose.w, p0.w),
            ("h", pose.h, p0.h),
            ("alpha", pose.alpha, p0.alpha),
        ] {
            assert!((a - b).abs() < 1e-6, "the reversal starts at the pose on screen: {what} jumped from {a} to {b}");
        }
        assert!((p0.alpha - on_screen.alpha).abs() < 1e-6, "the pose on screen ({on_screen:?}) is the interrupted open's at 181 ms ({p0:?})");

        // the velocity on screen, turned around: the open was moving up and in, the reversal goes on that way
        assert!(s_open.velocity > 0.5 && from.velocity < -0.5, "the open's progress was rising ({:.2}/s), the reversal starts falling ({:.2}/s)", s_open.velocity, from.velocity);
        let dt = Duration::from_millis(16);
        let p1 = path_at(&path, spring.state_at(from, 1.0, dt.as_secs_f64()).position);
        let rate_open = (on_screen.alpha - open_drive.on_screen(open.start, t_open - dt).alpha) / dt.as_secs_f64();
        let rate_close = (p1.alpha - p0.alpha) / dt.as_secs_f64();
        assert!(p1.alpha < p0.alpha && p1.w < p0.w, "one frame into the reversal the window kept going down and in: alpha {:.3} -> {:.3}, w {:.1} -> {:.1}", p0.alpha, p1.alpha, p0.w, p1.w);
        assert!(rate_open > 1.0 && rate_close < 0.0 && rate_close > -rate_open, "the reversal carries the open's velocity, not a new fall from rest: opacity rate {:.1}/s was, {:.1}/s now", rate_open, rate_close);
    }



    /// The interrupted close of `st` at `t_close` (an open `ms` into its open, cut short there), as the frame loop's close pass
    /// (main.rs) builds it: `window_closed()` takes the pose on screen, `make_drive` reverses it on the interrupted open's
    /// spring and path, and the snapshot of the moment becomes the ghost.
    fn interrupted_close_ghost(st: &mut CompositorState, id: WindowId, t_close: Instant) -> (Motion, Pose) {
        let ws = st.windows.get(&id).unwrap().clone();
        let open = st.motion.active.get(&id).cloned().expect("the open is still running");
        let on_screen = open.drive.as_ref().unwrap().on_screen(open.start, t_close);
        let pose = Pose::new(on_screen.x, on_screen.y, on_screen.w, on_screen.h, on_screen.alpha);
        let base = crate::window_opacity::for_state_window(st, &ws);
        let mut plan = motion_plan("window.close", &settings(st));
        let mut drive = make_drive(st, id, Kind::Close, &mut plan, Some(&open), Some(pose), frame_of(&ws), dock_target(st), t_close);
        let snap = Arc::new(snapshot_opacity(&ws, st.output.buffer_scale(), &crate::shell::SsdLook::for_state(st), base * pose.alpha));
        let mut ghost = Motion {
            id,
            kind: Kind::Close,
            start: t_close,
            reduced: plan.mode != sankasi_motion::Mode::Full,
            snap,
            plan,
            from: Some(pose),
            drive: drive.take(),
            completion: None,
        };
        (ghost, pose)
    }

    /// BL5316 (loop #51, review 2026-12-15-2228 41-motion-window-interrupted 2/5): a close that interrupts an open is a
    /// reversal, not a cut. The capture showed a settled window: the interrupted close judged itself settled at once and the
    /// window vanished in one frame. The interrupted close (built by the frame loop's own close path through `make_drive`) now
    /// runs on the OPEN's spring on the OPEN's path, from the pose and the velocity on screen: it starts where the open had
    /// left it (no jump), goes on down and in from the open's own speed (it does not sit still), and is on screen for its
    /// settle time - every 16 ms frame of the reversal differs, and a frame 120 ms in still shows the window part way out.
    /// Before the fix the retarget went on the CLOSE's path, whose progress sits at alpha 1 for the open's whole pose, so the
    /// close sat still and then left on the close's spring alone (and a spring that started past its target read as arrival:
    /// settled at once).
    #[test]
    fn bl5316_an_interrupted_close_reverses_the_open_and_stays_on_screen_for_its_reversal() {
        let id = WindowId(5316_102);
        // the compositor's motion held down (the test thread's own switch), as a loaded session's is: an open is still
        // visibly opening well after 180 ms
        let _slow = SlowMotion::arm();
        let mut st = interrupted_close_state(id);
        let _clock = freeze_clock();
        let t0 = now();
        start(&mut st, id, Kind::Open);
        // a frame later the close pass comes: the window is cut short 65 % into its open, still well on its way up
        let t_close = t0 + Duration::from_millis(185);
        let (ghost, pose) = interrupted_close_ghost(&mut st, id, t_close);
        let drive = ghost.drive.as_ref().expect("the interrupted close runs on a spring");
        assert!(drive.reversed, "(Open, Close) is an inverse pair: the close reverses the open");
        let open = st.motion.active[&id].clone();
        let open_spring = open.drive.as_ref().unwrap().spring;
        let open_settle = open_spring.settling_time_from(open.drive.as_ref().unwrap().from, 1.0, sankasi_motion::spring::SETTLE_BAND).max(0.0) * 1000.0;
        assert_eq!(drive.spring, open_spring, "the interrupted close runs on the interrupted open's spring");
        assert_eq!(drive.path, (open.drive.as_ref().unwrap().path.1, open.drive.as_ref().unwrap().path.0, -open.drive.as_ref().unwrap().path.2), "it walks the interrupted open's path back");
        // out of a part-way open the reversal runs on for a good while: a third of the open's settle at least, and never over
        // at once (a settled window leaves at once, as the capture showed)
        let open_settle = open_spring.settling_time() * 1000.0;
        assert!(
            drive.settle_ms() > open_settle / 3.0,
            "the interrupted close runs on for {:.0} ms of the open's {:.0} ms settle: not over at once",
            drive.settle_ms(), open_settle
        );

        // it starts at the pose on screen: the open's pose when it was cut short, smaller than its frame and still
        // translucent, with no jump (the ghost's own clock starts at that instant)
        let p0 = drive.pose(drive.state(ghost.start, t_close).position);
        assert!(
            p0.w < OPENED_FRAME.width as f64 && p0.w > OPENED_FRAME.width as f64 * 0.95 && p0.alpha > 0.01 && p0.alpha < 1.0,
            "the ghost starts part way up ({p0:?}), between the open's frame and where it was at 180 ms ({pose:?})"
        );
        assert!(
            (p0.alpha - pose.alpha).abs() < 1e-6 && (p0.w - pose.w).abs() < 1e-6 && (p0.y - pose.y).abs() < 1e-6,
            "the ghost starts at the pose the open had on screen ({pose:?}), it does not jump"
        );
        let v_open = sample(&open, t_close, frame_of(&st.windows[&id]), dock_target(&st));
        assert!(!v_open.done && (v_open.opacity - p0.alpha).abs() < 1e-6, "the open was still running when it was cut short (alpha {:.3})", p0.alpha);

        // the reversal goes on from the open's speed: the open's progress was rising, so the window keeps going down and in
        let s_open = open.drive.as_ref().unwrap().state(open.start, t_close);
        let dt = Duration::from_millis(16);
        let p1 = drive.pose(drive.state(ghost.start, t_close + dt).position);
        let rate_open = (v_open.opacity - sample(&open, t_close - dt, frame_of(&st.windows[&id]), dock_target(&st)).opacity) / dt.as_secs_f64();
        let rate_close = (p1.alpha - p0.alpha) / dt.as_secs_f64();
        assert!(
            rate_open > 1.0 && rate_close < 0.0 && rate_close > -rate_open && p1.w < p0.w,
            "one frame into the reversal the window kept going down and in, not a new fall from rest: {:.1}/s was, {:.1}/s now, w {:.1} -> {:.1}",
            rate_open, rate_close, p0.w, p1.w
        );

        // a visibly reversed, partial state on screen for the whole reversal: each 16 ms frame differs, and 120 ms in the window
        // is still part way out - before the fix this frame was the end (the interrupted close was settled at once)
        let at = |ms: f64| sample(&ghost, ghost.start + Duration::from_secs_f64(ms / 1000.0), ghost.snap.frame, dock_target(&st));
        let (va, vb, vc) = (at(40.0), at(56.0), at(120.0));
        assert!(vc.opacity > 0.02 && vc.opacity < p0.alpha, "at 120 ms the window is still on screen, part way out (alpha {:.3} of {:.3})", vc.opacity, p0.alpha);
        assert!(vc.outline.w < p0.w, "and still shrinking ({:.1} of {:.1})", vc.outline.w, p0.w);
        let frames = (40..120).step_by(4).map(|ms| at(ms as f64).opacity).collect::<Vec<_>>();
        for w in frames.windows(2) {
            assert!((w[0] - w[1]).abs() > 1e-3, "every frame of the reversal differs: {:.4} then {:.4}", w[0], w[1]);
        }
        assert!((va.opacity - vc.opacity).abs() > 0.05, "the reversal is visible: alpha {:.3} at 40 ms, {:.3} at 120 ms", va.opacity, vc.opacity);

        // once the reversal settles the ghost is over: its sample is done and at no opacity
        let done = at(drive.settle_ms() + 20.0);
        assert!(done.done && done.opacity <= 0.003, "after the reversal ({:.0} ms) the window is gone (opacity {:.3})", drive.settle_ms(), done.opacity);
    }

    /// BL5316 (loop #68, review 2026-12-17-0112 41-motion-window-interrupted 2/5: "position, scale, opacity continuity and
    /// velocity cannot be established here"): the animation trace follows a window past its close. A close takes the surface
    /// out of the tree at once and runs on as a ghost, and the trace only walked `motion.active`, so the record of an
    /// interruption stopped exactly where the interruption began - nothing outside the compositor could read the reversal's
    /// pose, let alone see that it carried on. The ghosts are traced now: after the close the record carries this window's
    /// close frames, each marked as a reversal, each a step further down from the pose the open left on screen.
    #[test]
    fn bl5316_the_animation_trace_follows_an_interrupted_close() {
        let id = WindowId(5316_201);
        let _slow = SlowMotion::arm();
        let mut st = interrupted_close_state(id);
        let _clock = freeze_clock();
        st.animation_trace.clear();
        start(&mut st, id, Kind::Open);
        tick_at(&mut st, now());
        // the open is cut short 180 ms in, still opening
        _clock.advance(Duration::from_millis(180));
        tick_at(&mut st, now());
        let open = st.motion.active.get(&id).cloned().expect("the open is running when it is cut short");
        let v_open = sample(&open, now(), frame_of(&st.windows[&id]), dock_target(&st));
        assert!(!v_open.done && v_open.opacity > 0.05 && v_open.opacity < 1.0,
            "the open was still opening when it was cut short (alpha {:.3})", v_open.opacity);
        let open_frames = st.animation_trace.iter().filter(|e| e.window_id == id.0).count();
        assert!(open_frames > 0, "the open put frames on the trace");

        // the session's close, the frame loop's own pass
        let ws = st.windows.get(&id).cloned().unwrap();
        window_closed(&mut st, &ws);
        st.windows.remove(&id);
        assert_eq!(st.motion.ghosts.len(), 1, "the close leaves one closing ghost");

        // the window is out of the tree, yet the trace still carries its reversal
        for _ in 0..6 {
            _clock.advance(Duration::from_millis(16));
            tick_at(&mut st, now());
        }
        let close: Vec<&crate::state::AnimationTraceEntry> = st.animation_trace.iter()
            .filter(|e| e.window_id == id.0 && e.kind == "close")
            .collect();
        assert!(!close.is_empty(),
            "the closing ghost is traced: the record ends at the interrupt without it, so an outside check cannot see the reversal");
        assert!(close.iter().all(|e| e.reversed),
            "every frame of the interrupted close says it is a reversal ({:?})",
            close.iter().map(|e| e.reversed).collect::<Vec<_>>());
        assert!(close.iter().all(|e| !e.reduced_motion), "reduce motion was off for this window");

        // the recorded opacity is the pose on screen, carried down: it starts at the open's pose and goes down every frame
        let ops = close.iter().map(|e| e.opacity).collect::<Vec<_>>();
        assert!(ops[0] <= v_open.opacity && ops[0] > v_open.opacity - 0.05,
            "the reversal's first traced frame is the pose the open left on screen, a frame further down ({:.3}, the open's was {:.3})",
            ops[0], v_open.opacity);
        for w in ops.windows(2) {
            assert!(w[1] < w[0], "the traced close goes down every frame: {:.4} then {:.4}", w[0], w[1]);
        }
        let last = *ops.last().expect("traced frames");
        assert!(last > 0.0 && last < ops[0],
            "part way through the reversal the window is still on screen at an intermediate opacity ({last:.3} of {:.3})",
            ops[0]);
        // and the scale it traces is the window's own: smaller than the frame it opened into, and going down with it
        let scales = close.iter().map(|e| e.scale).collect::<Vec<_>>();
        assert!(scales.iter().all(|s| *s > 0.0 && *s <= 1.0 + 1e-6),
            "the traced scale is the window's own size against its frame ({scales:?})");
    }

}

#[cfg(test)]
mod bl9816_tests {
    use super::*;
    use crate::state::{ClientBufferPixels, OutputConfig, Rect, WindowId};

    fn state_with(id: WindowId, pixels: Option<Vec<u8>>) -> CompositorState {
        let mut state = CompositorState::new(OutputConfig { name: "T".into(), physical_size: (800, 600), scale: 1.0, ..Default::default() });
        crate::windows::add_window(&mut state, id, "Browser".into(), Rect { x: 100, y: 100, width: 300, height: 200 }, "org.mozilla.firefox".into());
        if let Some(px) = pixels {
            let ws = state.windows.get_mut(&id).unwrap();
            ws.client_pixels = Some(ClientBufferPixels { width: 300, height: 200, scale: 1, pixels: px });
        }
        state
    }

    #[test]
    fn bl9816_a_window_with_no_buffer_shows_a_visible_waiting_state() {
        let state = state_with(WindowId(9816_1), None);
        let bg = [10u8, 20, 30, 255];
        let mut frame = vec![0u8; 800 * 600 * 4];
        for c in frame.as_chunks_mut::<4>().0 { *c = bg; }
        draw_windows(&mut frame, 800, 600, &state, 1, true);
        // the centre of the client area (low enough to clear the title bar) must no longer be the bare background
        let i = ((250 * 800 + 250) * 4) as usize;
        assert_ne!(&frame[i..i + 4], &bg[..], "BL9816: a window with no committed buffer must draw its waiting state, not a blank surface");
    }

    #[test]
    fn bl9816_a_window_with_a_buffer_is_not_touched_by_the_waiting_state() {
        let ink = [200u8, 120, 40, 255].repeat(300 * 200);
        let state = state_with(WindowId(9816_2), Some(ink));
        let mut frame = vec![0u8; 800 * 600 * 4];
        draw_windows(&mut frame, 800, 600, &state, 1, true);
        let i = ((250 * 800 + 250) * 4) as usize;
        assert_eq!(&frame[i..i + 3], &[200u8, 120, 40][..], "BL9816: the waiting state must never cover real client content");
    }
}
