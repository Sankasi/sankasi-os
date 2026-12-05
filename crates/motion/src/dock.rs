//! The magnetic dock (MO7-MO10, MO37): hover magnet, press and release, the one-time Launch Hop, and the launch tracker
//! that keeps the dock icon and the window honest about each other. Pure models: the shell asks for a pose at a time.
//!
//! "The dock should feel magnetic, not rubbery": the hovered icon scales 1.08 and rises 4 px, its immediate neighbours
//! 1.025; press goes to 0.95 for 65 ms and springs back; a launch hops once (about 16 px at a 36 px icon, 320 ms) and never
//! repeats; progress is a dot or a ring while startup continues; a failure is a brief badge and message, not another hop.

use crate::transition::{Pose, Transition};
use crate::{plan, registry, Curve, Mode, Preset, Settings};

/// What the shell draws for one dock icon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IconPose {
    pub scale: f64,
    /// negative is up
    pub dy: f64,
    /// the static hover or press highlight (the fallback when nothing moves)
    pub highlight: bool,
}

impl IconPose {
    pub const REST: IconPose = IconPose {
        scale: 1.0,
        dy: 0.0,
        highlight: false,
    };
}

fn spec_num(event: &str, key: &str) -> f64 {
    let e = registry()
        .event(event)
        .unwrap_or_else(|| panic!("no motion event {event}"));
    if key == "ms" {
        return e.ms;
    }
    e.num(key)
        .unwrap_or_else(|| panic!("motion event {event} has no {key}"))
}

/// The resting target of icon `index` while `hovered` is under the pointer (MO7). Neighbours respond only in Balanced; with
/// Reduce Motion there is no wave, a static highlight on the hovered icon instead.
pub fn hover_target(hovered: Option<usize>, index: usize, s: &Settings) -> IconPose {
    let Some(h) = hovered else {
        return IconPose::REST;
    };
    let moving = s.effective() == Preset::Balanced;
    if index == h {
        if moving {
            IconPose {
                scale: spec_num("dock.hover", "scale"),
                dy: spec_num("dock.hover", "dy_px"),
                highlight: true,
            }
        } else {
            IconPose {
                scale: 1.0,
                dy: 0.0,
                highlight: true,
            }
        }
    } else if moving && index.abs_diff(h) == 1 {
        IconPose {
            scale: spec_num("dock.hover", "neighbor_scale"),
            dy: 0.0,
            highlight: false,
        }
    } else {
        IconPose::REST
    }
}

/// One dock icon's animation: hover target changes retarget from the pose on screen (interruptible), press and release too.
#[derive(Debug, Clone)]
pub struct DockIcon {
    t: Option<Transition>,
    rest: IconPose,
    pub pressed: bool,
}

fn pose_of(p: IconPose) -> Pose {
    Pose::new(p.scale, p.dy, 0.0, 0.0, 1.0)
}

fn icon_of(p: Pose, highlight: bool) -> IconPose {
    IconPose {
        scale: p.x,
        dy: p.y,
        highlight,
    }
}

impl Default for DockIcon {
    fn default() -> Self {
        DockIcon {
            t: None,
            rest: IconPose::REST,
            pressed: false,
        }
    }
}

impl DockIcon {
    pub fn new() -> DockIcon {
        DockIcon::default()
    }

    fn current(&self, now_ms: f64) -> Pose {
        match &self.t {
            Some(t) => t.sample(now_ms),
            None => pose_of(self.rest),
        }
    }

    /// The pointer moved on or off: move to the new target from where the icon is (140 ms standard).
    pub fn set_target(&mut self, now_ms: f64, target: IconPose, s: &Settings) {
        let p = plan("dock.hover", s);
        let from = self.current(now_ms);
        let moving = s.effective() == Preset::Balanced;
        self.rest = target;
        let to = pose_of(target);
        // a pose change that does not move (Minimal / Off) is applied at once: the static highlight carries it
        let pl = if moving {
            p
        } else {
            crate::Plan {
                mode: Mode::Instant,
                duration_ms: 0.0,
                ..p
            }
        };
        self.t = Some(Transition::new(now_ms, &pl, from, to, to));
    }

    /// Press: to 0.95 over 65 ms. Under Reduce Motion the icon does not scale; the highlight is the feedback.
    pub fn press(&mut self, now_ms: f64, s: &Settings) {
        self.pressed = true;
        if s.effective() != Preset::Balanced {
            return;
        }
        let ms = spec_num("dock.press", "down_ms");
        let k = spec_num("dock.press", "scale");
        let from = self.current(now_ms);
        let to = Pose::new(k * self.rest.scale, from.y, 0.0, 0.0, 1.0);
        let pl = crate::Plan {
            event: "dock.press".into(),
            mode: Mode::Full,
            duration_ms: ms / s.speed_clamped(),
            curve: registry().curve("standard"),
        };
        self.t = Some(Transition::new(now_ms, &pl, from, to, to));
    }

    /// Release: spring back to the resting scale (120 ms); the click is confirmed here, before navigation fires.
    pub fn release(&mut self, now_ms: f64, s: &Settings) {
        self.pressed = false;
        if s.effective() != Preset::Balanced {
            return;
        }
        let from = self.current(now_ms);
        let to = pose_of(self.rest);
        let pl = plan("dock.press", s);
        self.t = Some(Transition::new(now_ms, &pl, from, to, to));
    }

    pub fn pose(&self, now_ms: f64) -> IconPose {
        icon_of(self.current(now_ms), self.rest.highlight || self.pressed)
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.t.as_ref().is_none_or(|t| t.finished(now_ms))
    }
}

/// The Launch Hop at `t_ms` after the click (MO9): (dy, scale). Tap 0, Lift 75, Apex 150, Settle 265, Ready 320 ms. It rises
/// to the apex on the standard curve, settles on the soft spring, and is exactly at rest from 320 ms on: it never repeats. The
/// travel scales with the icon (16 px at 36 px). Nothing moves unless the preset is Balanced.
pub fn launch_hop(t_ms: f64, icon_px: f64, s: &Settings) -> (f64, f64) {
    if s.effective() != Preset::Balanced || t_ms <= 0.0 {
        return (0.0, 1.0);
    }
    let sp = registry().event("dock.launch").expect("dock.launch");
    let keys = sp
        .extra
        .get("keys_ms")
        .and_then(|v| v.as_array())
        .expect("keys_ms");
    let k = |i: usize| keys[i].as_f64().expect("key");
    let (apex, settle, ready) = (k(2), k(3), k(4));
    let speed = s.speed_clamped();
    let t = t_ms * speed;
    if t >= ready {
        return (0.0, 1.0);
    }
    let hop = spec_num("dock.launch", "hop_px") * icon_px / spec_num("dock.launch", "icon_px");
    let peak_scale = spec_num("dock.launch", "scale");
    let up = registry().curve("standard");
    let spring = Curve::SoftSpring {
        zeta: 0.7,
        residual: 0.005,
    };
    let lift = if t < apex {
        up.eval(t / apex)
    } else if t < settle {
        1.0 - spring.eval((t - apex) / (settle - apex))
    } else {
        0.0
    };
    (-hop * lift, 1.0 + (peak_scale - 1.0) * lift)
}

/// What the dock shows besides the icon's own pose (MO10).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Indicator {
    None,
    /// startup continues: a discreet dot
    ProgressDot,
    /// real progress 0..1 (an activity ring); None is unknown
    Ring(Option<f32>),
    /// the small solid running dot, after the first window appeared
    Running,
    /// the brief error badge and message
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Idle,
    /// the hop is playing (started at this time)
    Hopping(f64),
    /// the hop is over, startup continues
    Starting,
    Running,
    Failed(f64),
}

/// Launch state of one dock item: click, window mapped, failure, minimised before ready. The indicator and the window
/// state always agree (MO10).
#[derive(Debug, Clone)]
pub struct LaunchTracker {
    phase: Phase,
    progress: Option<f32>,
    /// the user minimised the window before it was ready: map it minimised, do not reveal it
    pub minimized_before_ready: bool,
    pub message: Option<String>,
    pub hops: u32,
}

impl Default for LaunchTracker {
    fn default() -> Self {
        LaunchTracker {
            phase: Phase::Idle,
            progress: None,
            minimized_before_ready: false,
            message: None,
            hops: 0,
        }
    }
}

impl LaunchTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// A click on an icon that is not running: the response starts now. A second click while it is starting does not hop again.
    pub fn click(&mut self, now_ms: f64) -> bool {
        match self.phase {
            Phase::Idle | Phase::Failed(_) => {
                self.phase = Phase::Hopping(now_ms);
                self.hops += 1;
                self.message = None;
                true
            }
            _ => false,
        }
    }

    pub fn set_progress(&mut self, p: Option<f32>) {
        self.progress = p.map(|v| v.clamp(0.0, 1.0));
    }

    /// The user minimised before the app was ready.
    pub fn minimize(&mut self) {
        if matches!(self.phase, Phase::Hopping(_) | Phase::Starting) {
            self.minimized_before_ready = true;
        }
    }

    /// The first window is drawable. Returns whether to reveal it (false when it was minimised before it was ready).
    pub fn window_ready(&mut self) -> bool {
        self.phase = Phase::Running;
        self.progress = None;
        !std::mem::take(&mut self.minimized_before_ready)
    }

    pub fn fail(&mut self, now_ms: f64, message: &str) {
        self.phase = Phase::Failed(now_ms);
        self.message = Some(message.to_string());
        self.minimized_before_ready = false;
    }

    /// The last window closed.
    pub fn closed(&mut self) {
        self.phase = Phase::Idle;
        self.progress = None;
        self.minimized_before_ready = false;
    }

    /// The hop's (dy, scale) now: only while Hopping, and only once.
    pub fn hop(&self, now_ms: f64, icon_px: f64, s: &Settings) -> (f64, f64) {
        match self.phase {
            Phase::Hopping(t0) => launch_hop(now_ms - t0, icon_px, s),
            _ => (0.0, 1.0),
        }
    }

    /// The indicator to draw. The hop ends into the progress dot while startup continues.
    pub fn indicator(&self, now_ms: f64) -> Indicator {
        let _ = now_ms;
        match self.phase {
            Phase::Idle => Indicator::None,
            Phase::Hopping(_) | Phase::Starting => match self.progress {
                Some(p) => Indicator::Ring(Some(p)),
                None => Indicator::ProgressDot,
            },
            Phase::Running => Indicator::Running,
            Phase::Failed(_) => Indicator::Error,
        }
    }

    /// BL1403: the accent dot below an app icon is shown only when the app
    /// is focused, not merely running. Returns `Indicator::Running` only
    /// when the tracker is in the Running phase *and* `focused` is true;
    /// otherwise returns `Indicator::None` for the running-but-not-focused
    /// case. Startup/failure indicators are unaffected.
    pub fn focused_indicator(&self, now_ms: f64, focused: bool) -> Indicator {
        match self.indicator(now_ms) {
            Indicator::Running if focused => Indicator::Running,
            Indicator::Running => Indicator::None,
            other => other,
        }
    }

    /// Housekeeping at a frame: a finished hop moves on to Starting; a shown failure fades back to Idle after its time + 3 s.
    pub fn tick(&mut self, now_ms: f64, s: &Settings) {
        if let Phase::Hopping(t0) = self.phase {
            let done = (now_ms - t0) * s.speed_clamped() >= spec_num("dock.launch", "ms")
                || s.effective() != Preset::Balanced;
            if done {
                self.phase = Phase::Starting;
            }
        }
        if let Phase::Failed(t0) = self.phase {
            if now_ms - t0 > spec_num("dock.launch_failure", "ms") + 3000.0 {
                self.phase = Phase::Idle;
            }
        }
    }

    pub fn is_pending(&self) -> bool {
        matches!(self.phase, Phase::Hopping(_) | Phase::Starting)
    }
}

// ---- MO37: reorder, auto-hide, badge, install ring ----------------------------------------

/// The pose of one dock item being dragged to reorder (MO37): lifted 6 px with a shadow cue,
/// neighbours ease aside over 150 ms without layout jitter. Pure model; the shell draws it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReorderPose {
    /// vertical lift in px (negative is up); 0 when not dragging
    pub lift_px: f64,
    /// horizontal offset for the neighbour easing aside (positive = right)
    pub dx_px: f64,
    /// shadow/opacity cue strength 0..1
    pub shadow: f64,
}

impl ReorderPose {
    pub const REST: ReorderPose = ReorderPose {
        lift_px: 0.0,
        dx_px: 0.0,
        shadow: 0.0,
    };
}

/// One dock item's reorder animation state.
#[derive(Debug, Clone)]
pub struct ReorderItem {
    t: Option<Transition>,
    target: ReorderPose,
}

impl Default for ReorderItem {
    fn default() -> Self {
        ReorderItem {
            t: None,
            target: ReorderPose::REST,
        }
    }
}

impl ReorderItem {
    pub fn new() -> Self {
        Self::default()
    }

    fn current(&self, now_ms: f64) -> Pose {
        match &self.t {
            Some(t) => t.sample(now_ms),
            None => Pose::new(
                0.0,
                self.target.lift_px,
                self.target.dx_px,
                0.0,
                self.target.shadow,
            ),
        }
    }

    /// Begin or update a drag: lift the item and shift neighbours. Interruptible from current pose.
    pub fn set_drag(&mut self, now_ms: f64, dragging: bool, neighbour_dx: f64, s: &Settings) {
        let p = plan("dock.reorder", s);
        let from = self.current(now_ms);
        let moving = s.effective() == Preset::Balanced;
        let lift = if dragging {
            spec_num("dock.reorder", "lift_px")
        } else {
            0.0
        };
        let shadow = if dragging { 1.0 } else { 0.0 };
        self.target = ReorderPose {
            lift_px: -lift,
            dx_px: neighbour_dx,
            shadow,
        };
        let to = Pose::new(
            0.0,
            self.target.lift_px,
            self.target.dx_px,
            0.0,
            self.target.shadow,
        );
        self.target = ReorderPose {
            lift_px: -lift,
            dx_px: neighbour_dx,
            shadow,
        };
        if !moving {
            self.t = None;
        } else {
            self.t = Some(Transition::new(now_ms, &p, from, to, to));
        }
    }

    pub fn pose(&self, now_ms: f64) -> ReorderPose {
        let p = self.current(now_ms);
        ReorderPose {
            lift_px: p.y,
            dx_px: p.w,
            shadow: p.alpha,
        }
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.t.as_ref().is_none_or(|t| t.finished(now_ms))
    }
}

/// Auto-hide dock reveal/hide animation (MO37): reveals from the edge by 10 px plus opacity
/// in 175 ms, keeps a hit-target edge, no slow hiding.
#[derive(Debug, Clone)]
pub struct AutoHide {
    t: Option<Transition>,
    revealed: bool,
}

impl Default for AutoHide {
    fn default() -> Self {
        AutoHide {
            t: None,
            revealed: true,
        }
    }
}

impl AutoHide {
    pub fn new() -> Self {
        Self::default()
    }

    fn current_offset(&self, now_ms: f64) -> f64 {
        match &self.t {
            Some(t) => t.sample(now_ms).x,
            None => {
                if self.revealed {
                    0.0
                } else {
                    -spec_num("dock.autohide", "reveal_px")
                }
            }
        }
    }

    /// Show or hide the dock. Interruptible from current position.
    pub fn set_revealed(&mut self, now_ms: f64, revealed: bool, s: &Settings) {
        if self.revealed == revealed && self.t.as_ref().is_none_or(|t| t.finished(now_ms)) {
            return;
        }
        let p = plan("dock.autohide", s);
        let from_x = self.current_offset(now_ms);
        let to_x = if revealed {
            0.0
        } else {
            -spec_num("dock.autohide", "reveal_px")
        };
        let moving = s.effective() == Preset::Balanced;
        let from_alpha = if self.revealed { 1.0 } else { 0.0 };
        let to_alpha = if revealed { 1.0 } else { 0.0 };
        let from = Pose::new(from_x, 0.0, 0.0, 0.0, from_alpha);
        let to = Pose::new(to_x, 0.0, 0.0, 0.0, to_alpha);
        self.revealed = revealed;
        if !moving {
            self.t = None;
        } else {
            self.t = Some(Transition::new(now_ms, &p, from, to, to));
        }
    }

    /// Current reveal offset (0 = fully visible, negative = hidden behind edge).
    pub fn offset(&self, now_ms: f64) -> f64 {
        self.current_offset(now_ms)
    }

    /// Current opacity 0..1.
    pub fn opacity(&self, now_ms: f64) -> f64 {
        match &self.t {
            Some(t) => t.sample(now_ms).alpha.clamp(0.0, 1.0),
            None => {
                if self.revealed {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    pub fn is_revealed(&self) -> bool {
        self.revealed
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.t.as_ref().is_none_or(|t| t.finished(now_ms))
    }
}

/// Badge appearance animation (MO37): scale/fade in 140 ms, never pulses continuously.
#[derive(Debug, Clone, Default)]
pub struct BadgeAnim {
    t: Option<Transition>,
    visible: bool,
}

impl BadgeAnim {
    pub fn new() -> Self {
        Self::default()
    }

    /// Show or hide the badge. Scale goes 0→1 and opacity 0→1 over 140 ms.
    pub fn set_visible(&mut self, now_ms: f64, visible: bool, s: &Settings) {
        if self.visible == visible && self.t.as_ref().is_none_or(|t| t.finished(now_ms)) {
            return;
        }
        let p = plan("dock.badge", s);
        let from = match &self.t {
            Some(t) => t.sample(now_ms),
            None => Pose::new(
                if self.visible { 1.0 } else { 0.0 },
                0.0,
                0.0,
                0.0,
                if self.visible { 1.0 } else { 0.0 },
            ),
        };
        let to_val = if visible { 1.0 } else { 0.0 };
        let to = Pose::new(to_val, 0.0, 0.0, 0.0, to_val);
        self.visible = visible;
        let moving = s.effective() == Preset::Balanced;
        if !moving {
            self.t = None;
        } else {
            self.t = Some(Transition::new(now_ms, &p, from, to, to));
        }
    }

    /// Current scale 0..1.
    pub fn scale(&self, now_ms: f64) -> f64 {
        match &self.t {
            Some(t) => t.sample(now_ms).x.clamp(0.0, 1.0),
            None => {
                if self.visible {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    /// Current opacity 0..1.
    pub fn opacity(&self, now_ms: f64) -> f64 {
        match &self.t {
            Some(t) => t.sample(now_ms).alpha.clamp(0.0, 1.0),
            None => {
                if self.visible {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.t.as_ref().is_none_or(|t| t.finished(now_ms))
    }
}

/// Determinate install progress ring for the dock (MO37): a ring that tracks real progress 0..1,
/// distinct from the indeterminate activity dot. The shell draws it; this is the data model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InstallRing {
    /// progress 0..1; None means indeterminate (use ProgressDot instead)
    pub progress: Option<f32>,
}

impl InstallRing {
    pub fn new(progress: f32) -> Self {
        InstallRing {
            progress: Some(progress.clamp(0.0, 1.0)),
        }
    }

    pub fn indeterminate() -> Self {
        InstallRing { progress: None }
    }

    pub fn update(&mut self, progress: f32) {
        self.progress = Some(progress.clamp(0.0, 1.0));
    }

    pub fn done(&mut self) {
        self.progress = None;
    }
}

// ---------------------------------------------------------------------------
// BL3243: Top bar notification badge animation
// ---------------------------------------------------------------------------

/// BL3243: top bar badge hide/show animation using `light.fade` (120 ms).
/// The badge scales from 1→0 when the count drops to zero and 0→1 when it
/// becomes non-zero. Scale drives both geometry and opacity so the badge
/// shrinks rather than just fading.
#[derive(Debug, Clone)]
pub struct TopBarBadgeAnim {
    /// Current animated scale 0.0–1.0.
    scale: f64,
    /// Target scale (1.0 when visible, 0.0 when hidden).
    target: f64,
    /// Milliseconds elapsed in the current transition.
    elapsed_ms: f64,
    /// Whether a transition is active.
    animating: bool,
}

impl TopBarBadgeAnim {
    pub fn new() -> Self {
        Self {
            scale: 0.0,
            target: 0.0,
            elapsed_ms: 0.0,
            animating: false,
        }
    }

    /// Duration of the light.fade token in milliseconds (fluid.md Appendix B).
    pub const DURATION_MS: f64 = 120.0;

    /// Set whether the badge should be visible (count > 0). Starts or restarts
    /// the animation if the target changed.
    pub fn set_visible(&mut self, visible: bool) {
        let new_target = if visible { 1.0 } else { 0.0 };
        if (self.target - new_target).abs() < f64::EPSILON && !self.animating {
            return;
        }
        self.target = new_target;
        self.elapsed_ms = 0.0;
        self.animating = true;
    }

    /// Advance the animation by `delta_ms`. Returns true if still animating
    /// (caller should request another frame).
    pub fn tick(&mut self, delta_ms: f64) -> bool {
        if !self.animating {
            return false;
        }
        self.elapsed_ms += delta_ms;
        let t = (self.elapsed_ms / Self::DURATION_MS).min(1.0);
        // Ease-out curve matching light.fade (fluid.md Appendix B).
        let eased = 1.0 - (1.0 - t) * (1.0 - t);
        let from = if self.target > 0.5 { 0.0 } else { 1.0 };
        self.scale = from + (self.target - from) * eased;
        if t >= 1.0 {
            self.scale = self.target;
            self.animating = false;
            false
        } else {
            true
        }
    }

    /// Current scale 0.0–1.0 for rendering. Use this to scale the badge
    /// geometry and modulate its opacity.
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// Whether the badge is currently visible (scale > 0).
    pub fn is_visible(&self) -> bool {
        self.scale > 0.001
    }

    /// Whether an animation is in progress.
    pub fn is_animating(&self) -> bool {
        self.animating
    }
}

impl Default for TopBarBadgeAnim {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod bl3243_tests {
    use super::*;

    #[test]
    fn bl3243_new_badge_starts_hidden() {
        let anim = TopBarBadgeAnim::new();
        assert_eq!(anim.scale(), 0.0, "BL3243: new badge must start at scale 0");
        assert!(!anim.is_visible(), "BL3243: new badge must not be visible");
        assert!(!anim.is_animating(), "BL3243: new badge must not be animating");
    }

    #[test]
    fn bl3243_set_visible_starts_animation() {
        let mut anim = TopBarBadgeAnim::new();
        anim.set_visible(true);
        assert!(anim.is_animating(), "BL3243: set_visible(true) must start animation");
        assert_eq!(anim.scale(), 0.0, "BL3243: scale must still be 0 at t=0");
    }

    #[test]
    fn bl3243_scale_in_completes_at_120ms() {
        let mut anim = TopBarBadgeAnim::new();
        anim.set_visible(true);
        let still = anim.tick(120.0);
        assert!(!still, "BL3243: animation must complete at 120 ms");
        assert!((anim.scale() - 1.0).abs() < 1e-9, "BL3243: scale must be 1.0 after 120 ms, got {}", anim.scale());
        assert!(anim.is_visible(), "BL3243: badge must be visible after scale-in");
    }

    #[test]
    fn bl3243_scale_out_completes_at_120ms() {
        let mut anim = TopBarBadgeAnim::new();
        anim.set_visible(true);
        anim.tick(120.0); // complete scale-in
        anim.set_visible(false);
        let still = anim.tick(120.0);
        assert!(!still, "BL3243: scale-out must complete at 120 ms");
        assert!(anim.scale() < 1e-9, "BL3243: scale must be 0.0 after scale-out, got {}", anim.scale());
        assert!(!anim.is_visible(), "BL3243: badge must not be visible after scale-out");
    }

    #[test]
    fn bl3243_midpoint_scale_is_partial() {
        let mut anim = TopBarBadgeAnim::new();
        anim.set_visible(true);
        anim.tick(60.0); // halfway through 120 ms
        let s = anim.scale();
        assert!(s > 0.3 && s < 0.9, "BL3243: midpoint scale must be partial, got {}", s);
        assert!(anim.is_animating(), "BL3243: must still be animating at midpoint");
    }

    #[test]
    fn bl3243_duration_constant_is_120() {
        assert_eq!(TopBarBadgeAnim::DURATION_MS, 120.0,
            "BL3243: duration must match light.fade token (120 ms per fluid.md Appendix B)");
    }

    #[test]
    fn bl3243_no_animation_when_target_unchanged() {
        let mut anim = TopBarBadgeAnim::new();
        anim.set_visible(false); // already hidden
        assert!(!anim.is_animating(), "BL3243: setting same target must not start animation");
    }

    #[test]
    fn bl3243_tick_returns_false_when_idle() {
        let mut anim = TopBarBadgeAnim::new();
        assert!(!anim.tick(16.0), "BL3243: tick must return false when not animating");
    }

    #[test]
    fn bl3243_scale_never_exceeds_bounds() {
        let mut anim = TopBarBadgeAnim::new();
        anim.set_visible(true);
        for _ in 0..20 {
            anim.tick(10.0);
            assert!(anim.scale() >= 0.0 && anim.scale() <= 1.0,
                "BL3243: scale must stay in [0,1], got {}", anim.scale());
        }
    }

    #[test]
    fn bl3243_reverse_mid_animation() {
        let mut anim = TopBarBadgeAnim::new();
        anim.set_visible(true);
        anim.tick(60.0); // halfway scaling in
        anim.set_visible(false); // reverse to scale out
        assert!(anim.is_animating(), "BL3243: reversing must restart animation");
        anim.tick(120.0);
        assert!(!anim.is_visible(), "BL3243: reversed badge must end hidden");
    }
}
