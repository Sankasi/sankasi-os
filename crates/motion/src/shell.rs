//! MO27: Sidebar collapse and search / command bar expansion.
//! Pure models driven by the motion tokens (`sidebar.collapse` 200 ms, `search.open` 165 ms).
//! The UI SDK asks for a width or scale at a presentation time; nothing here owns a clock.

use crate::transition::{Pose, Transition};
use crate::{plan, Mode, Preset, Settings};

// ---- Sidebar collapse (200 ms, width changes with clipped content, no text distortion) ----

/// One sidebar's collapse/expand animation state.
#[derive(Debug, Clone)]
pub struct Sidebar {
    t: Option<Transition>,
    /// current collapsed fraction 0..1 (0 = fully expanded, 1 = fully collapsed)
    collapsed: f64,
}

impl Default for Sidebar {
    fn default() -> Self {
        Sidebar {
            t: None,
            collapsed: 0.0,
        }
    }
}

impl Sidebar {
    pub fn new() -> Self {
        Self::default()
    }

    fn current(&self, now_ms: f64) -> f64 {
        match &self.t {
            Some(t) => t.sample(now_ms).x.clamp(0.0, 1.0),
            None => self.collapsed,
        }
    }

    /// Begin collapsing or expanding. Interruptible from the current pose.
    pub fn set_collapsed(&mut self, now_ms: f64, collapsed: bool, s: &Settings) {
        let target = if collapsed { 1.0 } else { 0.0 };
        let from_val = self.current(now_ms);
        if (from_val - target).abs() < 1e-9 && self.t.as_ref().is_none_or(|t| t.finished(now_ms)) {
            return;
        }
        let p = plan("sidebar.collapse", s);
        let moving = s.effective() == Preset::Balanced;
        let from = Pose::new(from_val, 0.0, 0.0, 0.0, 1.0);
        let to = Pose::new(target, 0.0, 0.0, 0.0, 1.0);
        self.collapsed = target;
        if !moving {
            self.t = None;
        } else {
            self.t = Some(Transition::new(now_ms, &p, from, to, to));
        }
    }

    /// Current collapsed fraction 0..1.
    pub fn fraction(&self, now_ms: f64) -> f64 {
        self.current(now_ms)
    }

    /// Width multiplier: 1.0 when expanded, `min_ratio` when collapsed.
    /// Content is clipped, never distorted (the caller applies overflow:hidden).
    pub fn width_ratio(&self, now_ms: f64, min_ratio: f64) -> f64 {
        let f = self.current(now_ms);
        1.0 - f * (1.0 - min_ratio)
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.t.as_ref().is_none_or(|t| t.finished(now_ms))
    }
}

// ---- Search / command bar (165 ms, expands from focus origin, cursor ready immediately) ----

/// One search/command bar's open/close animation state.
#[derive(Debug, Clone, Default)]
pub struct SearchBar {
    t: Option<Transition>,
    open: bool,
}

impl SearchBar {
    pub fn new() -> Self {
        Self::default()
    }

    fn current_scale(&self, now_ms: f64) -> f64 {
        match &self.t {
            Some(t) => t.sample(now_ms).x.clamp(0.0, 1.0),
            None => {
                if self.open {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    /// Open or close the bar. Expands from the focus origin (scale 0→1).
    /// The cursor is ready immediately (the shell focuses the input on open, not on settle).
    pub fn set_open(&mut self, now_ms: f64, open: bool, s: &Settings) {
        if self.open == open && self.t.as_ref().is_none_or(|t| t.finished(now_ms)) {
            return;
        }
        let p = plan("search.open", s);
        let moving = s.effective() == Preset::Balanced;
        let from_val = self.current_scale(now_ms);
        let to_val = if open { 1.0 } else { 0.0 };
        let from = Pose::new(from_val, 0.0, 0.0, 0.0, from_val);
        let to = Pose::new(to_val, 0.0, 0.0, 0.0, to_val);
        self.open = open;
        if !moving {
            self.t = None;
        } else {
            self.t = Some(Transition::new(now_ms, &p, from, to, to));
        }
    }

    /// Current expansion scale 0..1 (0 = closed, 1 = fully open).
    pub fn scale(&self, now_ms: f64) -> f64 {
        self.current_scale(now_ms)
    }

    /// Current opacity 0..1 (tracks scale for the fade-in).
    pub fn opacity(&self, now_ms: f64) -> f64 {
        match &self.t {
            Some(t) => t.sample(now_ms).alpha.clamp(0.0, 1.0),
            None => {
                if self.open {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.t.as_ref().is_none_or(|t| t.finished(now_ms))
    }
}

// ---- Quick Settings panel (180 ms, 8 px reveal from top edge) ----

/// Quick Settings panel open/close animation state.
#[derive(Debug, Clone, Default)]
pub struct QuickSettings {
    t: Option<Transition>,
    open: bool,
}

impl QuickSettings {
    pub fn new() -> Self {
        Self::default()
    }

    /// Begin opening or closing. Interruptible from the current pose.
    pub fn set_open(&mut self, now_ms: f64, open: bool, s: &Settings) {
        if self.open == open && self.t.as_ref().is_none_or(|t| t.finished(now_ms)) {
            return;
        }
        let p = plan("quick_settings", s);
        let moving = s.effective() == Preset::Balanced;
        let from_dy = self.dy(now_ms);
        let from_op = self.opacity(now_ms);
        let to_dy = if open { 0.0 } else { -8.0 };
        let to_op = if open { 1.0 } else { 0.0 };
        self.open = open;
        if !moving {
            // Minimal / Off: fade in place (no travel), instant target.
            self.t = None;
        } else {
            let from = Pose::new(from_dy, 0.0, 0.0, 0.0, from_op);
            let to = Pose::new(to_dy, 0.0, 0.0, 0.0, to_op);
            self.t = Some(Transition::new(now_ms, &p, from, to, to));
        }
    }

    /// Current vertical offset in px (0 = at edge, negative = above edge).
    pub fn dy(&self, now_ms: f64) -> f64 {
        match &self.t {
            Some(t) => t.sample(now_ms).x,
            None => {
                if self.open {
                    0.0
                } else {
                    -8.0
                }
            }
        }
    }

    /// Current opacity 0..1.
    pub fn opacity(&self, now_ms: f64) -> f64 {
        match &self.t {
            Some(t) => t.sample(now_ms).alpha.clamp(0.0, 1.0),
            None => {
                if self.open {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.t.as_ref().is_none_or(|t| t.finished(now_ms))
    }
}

// ---- Ask Sankasi Rise (MO32): dock search → compact floating panel, 240 ms; fade fallback ----

/// Ask Sankasi Rise animation state: the dock search morphs into a compact floating panel
/// anchored to the dock. Token `ask.open` (240 ms, emphasized curve); reduced motion is a
/// 90 ms fade; Off / Minimal preset skips the spatial travel and shows the panel at its
/// final position immediately.
#[derive(Debug, Clone, Default)]
pub struct AskSankasiRise {
    t: Option<Transition>,
    open: bool,
}

impl AskSankasiRise {
    pub fn new() -> Self {
        Self::default()
    }

    /// Open or close the Ask Sankasi floating panel. Interruptible from the current pose.
    /// `dock_anchor` is the dock element's rect (the morph origin); `panel` is the final
    /// floating panel rect. The transition travels between them on the `ask.open` token.
    pub fn set_open(
        &mut self,
        now_ms: f64,
        open: bool,
        dock_anchor: Pose,
        panel: Pose,
        s: &Settings,
    ) {
        if open == self.open && self.t.as_ref().is_none_or(|t| t.finished(now_ms)) {
            return;
        }
        let p = plan("ask.open", s);
        let moving = s.effective() == Preset::Balanced;
        self.open = open;
        let to = if open { panel } else { dock_anchor };
        if !moving {
            // Minimal / Off: no spatial travel; panel appears at its final position.
            self.t = None;
        } else {
            // Start from wherever the animation currently is (interruption-safe).
            let from = match &self.t {
                Some(t) if !t.finished(now_ms) => t.sample(now_ms),
                _ => {
                    if open {
                        dock_anchor
                    } else {
                        panel
                    }
                }
            };
            self.t = Some(Transition::new(now_ms, &p, from, to, to));
        }
    }

    /// Current interpolated pose between dock anchor and panel rect.
    /// The transition samples the full pose (lerp + curve) internally.
    pub fn pose(&self, now_ms: f64, dock_anchor: Pose, panel: Pose) -> Pose {
        match &self.t {
            Some(t) => t.sample(now_ms),
            None => {
                if self.open {
                    panel
                } else {
                    dock_anchor
                }
            }
        }
    }

    /// Whether the panel is logically open (regardless of animation state).
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.t.as_ref().is_none_or(|t| t.finished(now_ms))
    }
}

// ---- Context Attach (MO33): active file / selected cells chip travels into composer, 160 ms ----

/// Context attach animation state: a small context chip representing the active file or
/// selected cells travels from its source location into the composer. Token `ask.attach`
/// (160 ms, standard curve); reduced motion is instant (chip appears at destination);
/// Off / Minimal preset skips the travel.
#[derive(Debug, Clone, Default)]
pub struct ContextAttach {
    t: Option<Transition>,
    attached: bool,
}

impl ContextAttach {
    pub fn new() -> Self {
        Self::default()
    }

    /// Begin attaching or detaching a context chip. Interruptible from the current pose.
    /// `source` is where the chip starts (e.g. the active file tab or selection);
    /// `destination` is where it lands in the composer.
    pub fn set_attached(
        &mut self,
        now_ms: f64,
        attached: bool,
        source: Pose,
        destination: Pose,
        s: &Settings,
    ) {
        if attached == self.attached && self.t.as_ref().is_none_or(|t| t.finished(now_ms)) {
            return;
        }
        let p = plan("ask.attach", s);
        let moving = s.effective() == Preset::Balanced;
        self.attached = attached;
        let to = if attached { destination } else { source };
        if !moving {
            // Reduced / Off: chip appears at destination instantly.
            self.t = None;
        } else {
            // Start from wherever the animation currently is (interruption-safe).
            let from = match &self.t {
                Some(t) if !t.finished(now_ms) => t.sample(now_ms),
                _ => {
                    if attached {
                        source
                    } else {
                        destination
                    }
                }
            };
            self.t = Some(Transition::new(now_ms, &p, from, to, to));
        }
    }

    /// Current interpolated pose between source and destination.
    /// The transition samples the full pose (lerp + curve) internally.
    pub fn pose(&self, now_ms: f64, source: Pose, destination: Pose) -> Pose {
        match &self.t {
            Some(t) => t.sample(now_ms),
            None => {
                if self.attached {
                    destination
                } else {
                    source
                }
            }
        }
    }

    /// Whether the chip is logically attached (regardless of animation state).
    pub fn is_attached(&self) -> bool {
        self.attached
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.t.as_ref().is_none_or(|t| t.finished(now_ms))
    }
}

// ---- Screen capture highlight (130 ms, peak alpha 0.25) ----

/// Screen capture flash/highlight animation state.
#[derive(Debug, Clone)]
pub struct ScreenCapture {
    t: Option<Transition>,
    /// Peak alpha for this trigger (from the event spec's max_alpha).
    max_alpha: f64,
}

impl Default for ScreenCapture {
    fn default() -> Self {
        ScreenCapture {
            t: None,
            max_alpha: 0.25,
        }
    }
}

impl ScreenCapture {
    pub fn new() -> Self {
        Self::default()
    }

    /// Trigger a screen-capture highlight flash.
    pub fn trigger(&mut self, now_ms: f64, s: &Settings) {
        let p = plan("screen_capture", s);
        self.max_alpha = crate::registry()
            .event("screen_capture")
            .and_then(|e| e.num("max_alpha"))
            .unwrap_or(0.25);
        let moving = s.effective() == Preset::Balanced;
        if !moving {
            // Minimal / Off: no animation, static (invisible).
            self.t = None;
        } else {
            // Animate opacity from 0 → max_alpha → 0 over the duration.
            // Use x channel for the normalised progress 0→1, alpha for the actual opacity.
            let from = Pose::new(0.0, 0.0, 0.0, 0.0, 0.0);
            let to = Pose::new(1.0, 0.0, 0.0, 0.0, 0.0);
            self.t = Some(Transition::new(now_ms, &p, from, to, to));
        }
    }

    /// The peak alpha value for this trigger.
    pub fn peak_alpha(&self) -> f64 {
        self.max_alpha
    }

    /// Whether the highlight animation is currently active.
    pub fn active(&self, now_ms: f64) -> bool {
        self.t.as_ref().is_some_and(|t| !t.finished(now_ms))
    }

    /// Current opacity 0..max_alpha. Uses a triangular envelope (ramp up then down).
    pub fn opacity(&self, now_ms: f64) -> f64 {
        match &self.t {
            Some(t) => {
                if t.finished(now_ms) {
                    return 0.0;
                }
                let progress = t.sample(now_ms).x.clamp(0.0, 1.0);
                // Triangular envelope: peak at progress=0.5.
                let envelope = if progress <= 0.5 {
                    progress * 2.0
                } else {
                    (1.0 - progress) * 2.0
                };
                (envelope * self.max_alpha).clamp(0.0, self.max_alpha)
            }
            None => 0.0,
        }
    }
}

// ---- Listening (MO34): quiet reactive audio meter, silence means stillness ----

/// Listening state animation: a reactive audio meter that responds to live audio levels.
/// Token `ask.listening` is live (0 ms, curve none) — the meter tracks real audio input,
/// not a timed transition. Silence means stillness; no persistent glowing orb. Under
/// Reduce Motion / Off, the meter is static (a fixed indicator replaces the reactive bar).
#[derive(Debug, Clone)]
pub struct Listening {
    /// Current audio level 0..1 (driven externally by the audio subsystem).
    level: f64,
    /// Whether listening mode is active.
    active: bool,
}

impl Default for Listening {
    fn default() -> Self {
        Listening {
            level: 0.0,
            active: false,
        }
    }
}

impl Listening {
    pub fn new() -> Self {
        Self::default()
    }

    /// Begin or end listening mode.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        if !active {
            self.level = 0.0;
        }
    }

    /// Update the current audio level (0..1). Clamped internally.
    /// Only has effect while active; when inactive, level stays at 0.
    pub fn set_level(&mut self, level: f64) {
        if self.active {
            self.level = level.clamp(0.0, 1.0);
        } else {
            self.level = 0.0;
        }
    }

    /// The current meter level 0..1. Under Reduce Motion / Off, callers should render
    /// a static indicator instead of this reactive value (check `is_static()`).
    pub fn level(&self) -> f64 {
        self.level
    }

    /// Whether listening mode is active.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Whether the meter should be rendered as a static indicator (Reduce Motion / Off).
    /// The caller checks this against their Settings; the model itself is always reactive
    /// so it can serve any preset without re-creation.
    pub fn is_static(s: &Settings) -> bool {
        s.effective() != Preset::Balanced
    }
}

// ---- Thinking (MO35): progress local to assistant, proposal appears with Apply/Cancel ----

/// Thinking state: the assistant is processing. Token `ask.thinking` is live (0 ms, curve
/// none) — progress stays local, never a faked duration or infinite theatre. The model
/// tracks whether thinking is active; the UI renders a static state text or subtle
/// indicator, not an indefinite animation.
#[derive(Debug, Clone, Default)]
pub struct Thinking {
    active: bool,
}

impl Thinking {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Whether the thinking indicator should be static (Reduce Motion / Off).
    pub fn is_static(s: &Settings) -> bool {
        s.effective() != Preset::Balanced
    }
}

/// Proposal appearance animation (MO35): suggested changes appear with a preview and
/// clear Apply / Cancel buttons. Token `ask.proposal` (180 ms, standard curve); reduced
/// motion is a 90 ms fade; Off is instant.
#[derive(Debug, Clone, Default)]
pub struct Proposal {
    t: Option<Transition>,
    visible: bool,
}

impl Proposal {
    pub fn new() -> Self {
        Self::default()
    }

    /// Show or hide the proposal. Interruptible from the current pose.
    pub fn set_visible(&mut self, now_ms: f64, visible: bool, s: &Settings) {
        if visible == self.visible && self.t.as_ref().is_none_or(|t| t.finished(now_ms)) {
            return;
        }
        let p = plan("ask.proposal", s);
        let moving = s.effective() == Preset::Balanced;
        let from_op = self.opacity(now_ms);
        let to_op = if visible { 1.0 } else { 0.0 };
        self.visible = visible;
        if !moving {
            // Minimal: 90 ms fade; Off: instant.
            if p.mode == Mode::Fade && p.duration_ms > 0.0 {
                let from = Pose::new(0.0, 0.0, 0.0, 0.0, from_op);
                let to = Pose::new(0.0, 0.0, 0.0, 0.0, to_op);
                self.t = Some(Transition::new(now_ms, &p, from, to, to));
            } else {
                self.t = None;
            }
        } else {
            let from = Pose::new(0.0, 0.0, 0.0, 0.0, from_op);
            let to = Pose::new(0.0, 0.0, 0.0, 0.0, to_op);
            self.t = Some(Transition::new(now_ms, &p, from, to, to));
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

// ---- Apply / Undo (MO36): modified regions highlight, 150-250 ms, undo preserved ----

/// Apply animation (MO36): only modified cells or window regions highlight. Token
/// `ask.apply` (200 ms, min 150, max 250, standard curve); reduced motion is a static
/// diff fallback (no highlight animation). The model tracks which regions were modified
/// and animates their highlight; undo always preserves the ability to revert.
#[derive(Debug, Clone, Default)]
pub struct ApplyHighlight {
    t: Option<Transition>,
    /// Number of modified regions being highlighted.
    region_count: usize,
}

impl ApplyHighlight {
    pub fn new() -> Self {
        Self::default()
    }

    /// Trigger the apply highlight for `regions` modified areas. Interruptible from the
    /// current pose. Under Reduce Motion / Off, the highlight is static (the caller
    /// renders a diff view instead of an animated highlight).
    pub fn trigger(&mut self, now_ms: f64, regions: usize, s: &Settings) {
        let p = plan("ask.apply", s);
        self.region_count = regions;
        if p.mode == Mode::Instant || p.mode == Mode::Static || p.duration_ms <= 0.0 {
            // Static diff fallback: no animation.
            self.t = None;
        } else {
            // Start from wherever the animation currently is (interruption-safe).
            let from_x = match &self.t {
                Some(t) if !t.finished(now_ms) => t.sample(now_ms).x.clamp(0.0, 1.0),
                _ => 0.0,
            };
            let from = Pose::new(from_x, 0.0, 0.0, 0.0, 0.0);
            let to = Pose::new(1.0, 0.0, 0.0, 0.0, 0.0);
            self.t = Some(Transition::new(now_ms, &p, from, to, to));
        }
    }

    /// Current highlight intensity 0..1. Returns 0 when settled or in static mode.
    /// Callers in static mode should render a diff view instead.
    pub fn intensity(&self, now_ms: f64) -> f64 {
        match &self.t {
            Some(t) => {
                if t.finished(now_ms) {
                    return 0.0;
                }
                let progress = t.sample(now_ms).x.clamp(0.0, 1.0);
                // Triangular envelope: peak at progress=0.5.
                if progress <= 0.5 {
                    progress * 2.0
                } else {
                    (1.0 - progress) * 2.0
                }
            }
            None => 0.0,
        }
    }

    /// Whether the highlight animation is currently active.
    pub fn active(&self, now_ms: f64) -> bool {
        self.t.as_ref().is_some_and(|t| !t.finished(now_ms))
    }

    /// Number of regions that were highlighted in the last trigger.
    pub fn region_count(&self) -> usize {
        self.region_count
    }

    /// Whether the apply should use a static diff fallback (Reduce Motion / Off).
    pub fn is_static(s: &Settings) -> bool {
        let p = plan("ask.apply", s);
        p.mode == Mode::Static || p.mode == Mode::Instant
    }
}

// ---- MO25: Multi-monitor handoff (180 ms geometry interpolation across output boundary) ----

/// A window's rect on a particular output, used as an endpoint for the handoff animation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutputRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl OutputRect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        OutputRect { x, y, w, h }
    }

    pub fn to_pose(&self) -> Pose {
        Pose::new(self.x, self.y, self.w, self.h, 1.0)
    }
}

/// Multi-monitor handoff animation state. When a window crosses an output boundary
/// (dragged between monitors, or its output is removed/rotated), the compositor interpolates
/// the window geometry from the old output rect to the new one over 180 ms (`monitor.handoff`
/// token, standard curve). Under Reduce Motion the handoff is immediate (the window snaps to
/// the new position). Fractional scaling and mixed DPI are handled by the compositor using
/// the per-output scale factor; this model operates in logical pixels.
///
/// Monitor removal and screen rotation never leave a window mid-animation off screen: when
/// the source output disappears, the handoff starts from the window's current on-screen
/// position (interruption-safe) and travels to the new output. The compositor clamps the
/// destination to the available output area before starting the animation.
#[derive(Debug, Clone)]
pub struct MonitorHandoff {
    t: Option<Transition>,
    /// The destination rect the handoff is travelling toward.
    destination: OutputRect,
    /// Whether a handoff has ever been started.
    active: bool,
}

impl Default for MonitorHandoff {
    fn default() -> Self {
        MonitorHandoff {
            t: None,
            destination: OutputRect::new(0.0, 0.0, 0.0, 0.0),
            active: false,
        }
    }
}

impl MonitorHandoff {
    pub fn new() -> Self {
        Self::default()
    }

    /// Begin a handoff from `from` to `to`. Interruptible from the current pose.
    /// Under Reduce Motion / Off, the handoff is instant (no transition).
    /// The compositor should clamp `to` to the available output area before calling this,
    /// so monitor removal and rotation never leave the window off-screen.
    pub fn begin(&mut self, now_ms: f64, from: OutputRect, to: OutputRect, s: &Settings) {
        self.destination = to;
        self.active = true;
        let p = plan("monitor.handoff", s);
        if !p.animates() {
            // Instant / Off / Reduce Motion: no transition, window snaps to destination.
            self.t = None;
            return;
        }
        // Interruption-safe: start from wherever the animation currently is.
        let from_pose = match &self.t {
            Some(t) if !t.finished(now_ms) => t.sample(now_ms),
            _ => from.to_pose(),
        };
        let to_pose = to.to_pose();
        self.t = Some(Transition::new(now_ms, &p, from_pose, to_pose, to_pose));
    }

    /// Current interpolated rect during the handoff. Returns the destination when settled
    /// or when no handoff is active.
    pub fn rect(&self, now_ms: f64) -> OutputRect {
        match &self.t {
            Some(t) => {
                let p = t.sample(now_ms);
                OutputRect::new(p.x, p.y, p.w, p.h)
            }
            None => self.destination,
        }
    }

    /// Current opacity during the handoff (always 1.0 for spatial interpolation).
    pub fn opacity(&self, now_ms: f64) -> f64 {
        match &self.t {
            Some(t) => t.sample(now_ms).alpha.clamp(0.0, 1.0),
            None => 1.0,
        }
    }

    /// Whether the handoff animation is currently in progress.
    pub fn animating(&self, now_ms: f64) -> bool {
        self.t.as_ref().is_some_and(|t| !t.finished(now_ms))
    }

    /// Whether a handoff has ever been started.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// The destination rect of the current (or last) handoff.
    pub fn destination(&self) -> OutputRect {
        self.destination
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.t.as_ref().is_none_or(|t| t.finished(now_ms))
    }
}

// ---- MO29: Toast notification enter/exit (180 ms enter with 8 px translate, 135 ms exit fade-first) ----

/// Direction from which a toast enters (nearest edge).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ToastEdge {
    Top,
    Bottom,
    Left,
    Right,
}

/// Toast notification enter/exit animation state.
/// Enter: fade + 8 px translate from nearest edge over 180 ms (standard curve).
/// Exit: fade-first then collapse layout over 135 ms (exit curve).
/// Interruptible: samples current pose before creating new transition.
/// Reduce Motion: fade-only (no translate). Off: instant.
#[derive(Debug, Clone)]
pub struct ToastGlide {
    t: Option<Transition>,
    visible: bool,
    /// The edge this toast entered from; determines translate direction.
    edge: ToastEdge,
    /// Pause-on-hover support: when paused, time_offset accumulates so that
    /// resuming continues from where it left off.
    paused: bool,
    pause_start_ms: f64,
    accumulated_pause_ms: f64,
}

impl Default for ToastGlide {
    fn default() -> Self {
        ToastGlide {
            t: None,
            visible: false,
            edge: ToastEdge::Top,
            paused: false,
            pause_start_ms: 0.0,
            accumulated_pause_ms: 0.0,
        }
    }
}

impl ToastGlide {
    pub fn new() -> Self {
        Self::default()
    }

    fn effective_time(&self, now_ms: f64) -> f64 {
        if self.paused {
            self.pause_start_ms - self.accumulated_pause_ms
        } else {
            now_ms - self.accumulated_pause_ms
        }
    }

    /// Begin showing or hiding the toast. Interruptible from the current pose.
    /// `edge` is only used when entering; exits always fade in place.
    pub fn set_visible(&mut self, now_ms: f64, visible: bool, edge: ToastEdge, s: &Settings) {
        // Unpause if transitioning
        if self.paused {
            self.accumulated_pause_ms += now_ms - self.pause_start_ms;
            self.paused = false;
        }
        let eff_now = self.effective_time(now_ms);

        // Skip if already at target and settled
        if self.visible == visible && self.t.as_ref().is_none_or(|t| t.finished(eff_now)) {
            return;
        }

        self.edge = edge;

        let event = if visible { "toast.enter" } else { "toast.exit" };
        let p = plan(event, s);

        // Sample current visual state for interruption safety BEFORE
        // updating self.visible, so the resting-state fallback uses the
        // old visibility (hidden → opacity 0, shown → opacity 1).
        let was_visible = self.visible;
        let (from_op, from_dy) = match &self.t {
            Some(t) if !t.finished(eff_now) => {
                let pose = t.sample(eff_now);
                (pose.alpha.clamp(0.0, 1.0), pose.x)
            }
            _ => {
                // Resting state: if previously visible, fully shown at position 0;
                // if previously hidden, fully gone at position 0.
                let op = if was_visible { 1.0 } else { 0.0 };
                (op, 0.0)
            }
        };

        self.visible = visible;

        let to_op = if visible { 1.0 } else { 0.0 };
        // stable pose: the final layout position (translate=0) with target opacity.
        // Used by Fade mode (Reduce Motion) so the toast fades in place.
        let stable = Pose::new(0.0, 0.0, 0.0, 0.0, to_op);

        if s.effective() == Preset::Off {
            // Instant: no transition at all.
            self.t = None;
        } else if s.effective() != Preset::Balanced {
            // Minimal / Reduce Motion: fade-only, no spatial travel.
            // Use Mode::Fade via stable pose so translate stays at 0.
            let from = Pose::new(0.0, 0.0, 0.0, 0.0, from_op);
            let to = Pose::new(0.0, 0.0, 0.0, 0.0, to_op);
            self.t = Some(Transition::new(eff_now, &p, from, to, stable));
        } else {
            // Balanced (Full): spatial interpolation.
            // Enter: translate from 8px toward 0. Exit: translate stays at 0 (fade-first).
            let from_dy_val = if visible {
                // Entering: if coming from rest (no active transition or settled),
                // start at 8px offset. If interrupted mid-animation, continue from
                // wherever the translate currently is.
                if from_dy.abs() < 1e-9 && from_op < 0.01 {
                    8.0 // fresh enter from off-screen
                } else {
                    from_dy // interrupted or re-entering
                }
            } else {
                // Exiting: sample current translate for interruption safety.
                // If the toast was mid-enter, continue from that position and
                // fade out in place; the caller collapses layout after settled.
                from_dy
            };
            let from = Pose::new(from_dy_val, 0.0, 0.0, 0.0, from_op);
            let to = Pose::new(0.0, 0.0, 0.0, 0.0, to_op);
            self.t = Some(Transition::new(eff_now, &p, from, to, stable));
        }
    }

    /// Pause animation on hover. Resumes from where it left off.
    pub fn set_paused(&mut self, now_ms: f64, paused: bool) {
        if paused && !self.paused {
            self.paused = true;
            self.pause_start_ms = now_ms;
        } else if !paused && self.paused {
            self.accumulated_pause_ms += now_ms - self.pause_start_ms;
            self.paused = false;
        }
    }

    /// Whether the toast is currently paused (hover).
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Current opacity 0..1.
    pub fn opacity(&self, now_ms: f64) -> f64 {
        let eff = self.effective_time(now_ms);
        match &self.t {
            Some(t) => t.sample(eff).alpha.clamp(0.0, 1.0),
            None => {
                if self.visible {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    /// Current translate offset in pixels (positive = away from edge).
    /// The caller maps this to x or y based on `self.edge`.
    pub fn translate_px(&self, now_ms: f64) -> f64 {
        let eff = self.effective_time(now_ms);
        match &self.t {
            Some(t) => t.sample(eff).x,
            None => 0.0,
        }
    }

    /// The edge this toast entered from.
    pub fn edge(&self) -> ToastEdge {
        self.edge
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.t
            .as_ref()
            .is_none_or(|t| t.finished(self.effective_time(now_ms)))
    }
}

// ---- MO29: Alert nudge (3 px, one-time, never a window shake) ----

/// Important alert nudge animation: a single 3 px displacement that returns
/// to rest. Never a window shake. Uses `alert.nudge` token (120 ms, standard curve).
/// Reduce Motion / Off: static (no nudge).
#[derive(Debug, Clone, Default)]
pub struct AlertNudge {
    t: Option<Transition>,
    /// Whether a nudge has been triggered at least once.
    triggered: bool,
}

impl AlertNudge {
    pub fn new() -> Self {
        Self::default()
    }

    /// Trigger the one-time 3 px nudge. Interruptible from current pose.
    /// Under Reduce Motion / Off, the nudge is skipped entirely (caller shows
    /// icon + colour + short copy instead).
    pub fn trigger(&mut self, now_ms: f64, s: &Settings) {
        self.triggered = true;
        let p = plan("alert.nudge", s);
        if p.mode == Mode::Instant || p.mode == Mode::Static || p.duration_ms <= 0.0 {
            self.t = None;
            return;
        }
        // Nudge: x goes 0 -> 1 -> 0 over the duration (triangular envelope mapped to 3 px).
        // We model this as a transition from 0 to 1 in progress space; the
        // caller maps progress to a triangular displacement via displacement_px().
        let from_x = match &self.t {
            Some(t) if !t.finished(now_ms) => t.sample(now_ms).x.clamp(0.0, 1.0),
            _ => 0.0,
        };
        let from = Pose::new(from_x, 0.0, 0.0, 0.0, 1.0);
        let to = Pose::new(1.0, 0.0, 0.0, 0.0, 1.0);
        let stable = Pose::new(0.0, 0.0, 0.0, 0.0, 1.0);
        self.t = Some(Transition::new(now_ms, &p, from, to, stable));
    }

    /// Current nudge displacement in pixels (0..3, triangular envelope).
    /// Returns 0 when settled or in static mode.
    pub fn displacement_px(&self, now_ms: f64) -> f64 {
        match &self.t {
            Some(t) => {
                if t.finished(now_ms) {
                    return 0.0;
                }
                let progress = t.sample(now_ms).x.clamp(0.0, 1.0);
                // Triangular: peak at progress=0.5, max 3 px.
                let envelope = if progress <= 0.5 {
                    progress * 2.0
                } else {
                    (1.0 - progress) * 2.0
                };
                envelope * 3.0
            }
            None => 0.0,
        }
    }

    /// Whether the nudge animation is currently active.
    pub fn active(&self, now_ms: f64) -> bool {
        self.t.as_ref().is_some_and(|t| !t.finished(now_ms))
    }

    /// Whether a nudge has ever been triggered.
    pub fn was_triggered(&self) -> bool {
        self.triggered
    }

    /// Whether the nudge should be skipped (Reduce Motion / Off).
    pub fn is_static(s: &Settings) -> bool {
        let p = plan("alert.nudge", s);
        p.mode == Mode::Static || p.mode == Mode::Instant
    }
}

// ---- BL604: Shell hover/focus and press/close transitions ----------------------------------

/// BL604: hover/focus highlight transition for shell elements (buttons, list rows).
/// Uses the `shell.hover_focus` event (140 ms ease-out). The compositor samples
/// `opacity()` at each presentation time; the value ramps from 0 → 1 over the
/// event duration and back when the pointer leaves or focus moves away.
#[derive(Debug, Clone)]
pub struct HoverFocus {
    t: Option<Transition>,
    /// current opacity 0..1
    active: bool,
}

impl Default for HoverFocus {
    fn default() -> Self {
        HoverFocus {
            t: None,
            active: false,
        }
    }
}

impl HoverFocus {
    pub fn new() -> Self {
        Self::default()
    }

    fn current(&self, now_ms: f64) -> f64 {
        match &self.t {
            Some(t) => t.sample(now_ms).alpha.clamp(0.0, 1.0),
            None => {
                if self.active {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    /// Begin or end a hover/focus highlight. Interruptible from the current pose.
    pub fn set_active(&mut self, now_ms: f64, active: bool, s: &Settings) {
        let target_alpha = if active { 1.0 } else { 0.0 };
        let from_alpha = self.current(now_ms);
        let from = Pose::new(0.0, 0.0, 1.0, 1.0, from_alpha);
        let to = Pose::new(0.0, 0.0, 1.0, 1.0, target_alpha);
        let stable = to;
        let p = plan("shell.hover_focus", s);
        self.t = Some(Transition::new(now_ms, &p, from, to, stable));
        self.active = active;
    }

    /// Current highlight opacity 0..1 at `now_ms`.
    pub fn opacity(&self, now_ms: f64) -> f64 {
        self.current(now_ms)
    }

    /// Whether the transition has settled at its target.
    pub fn settled(&self, now_ms: f64) -> bool {
        match &self.t {
            Some(t) => t.finished(now_ms),
            None => true,
        }
    }

    /// Duration of the hover/focus event in ms under the given settings.
    pub fn duration_ms(s: &Settings) -> f64 {
        plan("shell.hover_focus", s).duration_ms
    }
}

/// BL604: press/close feedback transition for shell elements.
/// Uses the `shell.press_close` event (80 ms ease-in). The value ramps from
/// 0 → 1 over the event duration and resets when released.
#[derive(Debug, Clone)]
pub struct PressClose {
    t: Option<Transition>,
    pressed: bool,
}

impl Default for PressClose {
    fn default() -> Self {
        PressClose {
            t: None,
            pressed: false,
        }
    }
}

impl PressClose {
    pub fn new() -> Self {
        Self::default()
    }

    fn current(&self, now_ms: f64) -> f64 {
        match &self.t {
            Some(t) => t.sample(now_ms).alpha.clamp(0.0, 1.0),
            None => {
                if self.pressed {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    /// Begin or end a press/close feedback. Interruptible from the current pose.
    pub fn set_pressed(&mut self, now_ms: f64, pressed: bool, s: &Settings) {
        let target_alpha = if pressed { 1.0 } else { 0.0 };
        let from_alpha = self.current(now_ms);
        let from = Pose::new(0.0, 0.0, 1.0, 1.0, from_alpha);
        let to = Pose::new(0.0, 0.0, 1.0, 1.0, target_alpha);
        let stable = to;
        let p = plan("shell.press_close", s);
        self.t = Some(Transition::new(now_ms, &p, from, to, stable));
        self.pressed = pressed;
    }

    /// Current press feedback intensity 0..1 at `now_ms`.
    pub fn intensity(&self, now_ms: f64) -> f64 {
        self.current(now_ms)
    }

    /// Whether the transition has settled at its target.
    pub fn settled(&self, now_ms: f64) -> bool {
        match &self.t {
            Some(t) => t.finished(now_ms),
            None => true,
        }
    }

    /// Duration of the press/close event in ms under the given settings.
    pub fn duration_ms(s: &Settings) -> f64 {
        plan("shell.press_close", s).duration_ms
    }
}

#[cfg(test)]
mod bl604_tests {
    use super::*;
    use crate::{Preset, Settings};

    fn balanced() -> Settings {
        Settings {
            preset: Preset::Balanced,
            ..Settings::default()
        }
    }

    // ── HoverFocus ────────────────────────────────────────────────

    #[test]
    fn bl604_hover_focus_duration_is_140ms() {
        let d = HoverFocus::duration_ms(&balanced());
        assert!(
            (d - 140.0).abs() < 1.0,
            "shell.hover_focus must be 140 ms, got {d}"
        );
    }

    #[test]
    fn bl604_hover_focus_ramps_over_duration() {
        let s = balanced();
        let mut hf = HoverFocus::new();
        assert_eq!(hf.opacity(0.0), 0.0);
        hf.set_active(0.0, true, &s);
        // At t=0 opacity should still be near 0 (just started).
        assert!(hf.opacity(0.0) < 0.05, "opacity at start must be near 0");
        // At t=70 ms (halfway) opacity should be between 0 and 1.
        let mid = hf.opacity(70.0);
        assert!(
            mid > 0.1 && mid < 0.95,
            "opacity at midpoint must be partial, got {mid}"
        );
        // At t=140 ms opacity should be at or very near 1.
        let end = hf.opacity(140.0);
        assert!(end > 0.95, "opacity at end must be near 1, got {end}");
        assert!(hf.settled(140.0));
    }

    #[test]
    fn bl604_hover_focus_reverses_on_deactivate() {
        let s = balanced();
        let mut hf = HoverFocus::new();
        hf.set_active(0.0, true, &s);
        // Let it fully activate.
        assert!(hf.settled(200.0));
        assert!(hf.opacity(200.0) > 0.95);
        // Deactivate at t=200.
        hf.set_active(200.0, false, &s);
        // Should ramp back down over another 140 ms.
        let mid = hf.opacity(270.0);
        assert!(
            mid > 0.05 && mid < 0.95,
            "deactivation midpoint must be partial, got {mid}"
        );
        assert!(hf.settled(340.0));
        assert!(hf.opacity(340.0) < 0.05);
    }

    #[test]
    fn bl604_hover_focus_reduce_motion_is_static() {
        let s = Settings {
            os_reduce: true,
            ..Settings::default()
        };
        let p = plan("shell.hover_focus", &s);
        assert_eq!(p.mode, Mode::Static, "Reduce Motion must make hover_focus static");
    }

    // ── PressClose ────────────────────────────────────────────────

    #[test]
    fn bl604_press_close_duration_is_80ms() {
        let d = PressClose::duration_ms(&balanced());
        assert!(
            (d - 80.0).abs() < 1.0,
            "shell.press_close must be 80 ms, got {d}"
        );
    }

    #[test]
    fn bl604_press_close_ramps_over_duration() {
        let s = balanced();
        let mut pc = PressClose::new();
        assert_eq!(pc.intensity(0.0), 0.0);
        pc.set_pressed(0.0, true, &s);
        assert!(pc.intensity(0.0) < 0.05, "intensity at start must be near 0");
        let mid = pc.intensity(40.0);
        assert!(
            mid > 0.1 && mid < 0.95,
            "intensity at midpoint must be partial, got {mid}"
        );
        let end = pc.intensity(80.0);
        assert!(end > 0.95, "intensity at end must be near 1, got {end}");
        assert!(pc.settled(80.0));
    }

    #[test]
    fn bl604_press_close_releases_quickly() {
        let s = balanced();
        let mut pc = PressClose::new();
        pc.set_pressed(0.0, true, &s);
        assert!(pc.settled(100.0));
        pc.set_pressed(100.0, false, &s);
        // Should settle within another 80 ms.
        assert!(pc.settled(180.0));
        assert!(pc.intensity(180.0) < 0.05);
    }

    #[test]
    fn bl604_press_close_reduce_motion_is_static() {
        let s = Settings {
            os_reduce: true,
            ..Settings::default()
        };
        let p = plan("shell.press_close", &s);
        assert_eq!(p.mode, Mode::Static, "Reduce Motion must make press_close static");
    }

    #[test]
    fn bl604_headless_frame_timing_hover_focus_10_frames() {
        // Sample ≥10 frames across the 140 ms transition and verify monotonic increase.
        let s = balanced();
        let mut hf = HoverFocus::new();
        hf.set_active(0.0, true, &s);
        let mut prev = 0.0;
        let mut samples = 0;
        for i in 0..=14 {
            let t = i as f64 * 10.0; // 0, 10, 20, ..., 140 ms
            let v = hf.opacity(t);
            assert!(
                v >= prev - 0.001,
                "hover_focus opacity must be non-decreasing (frame {i}: {v} < {prev})"
            );
            prev = v;
            samples += 1;
        }
        assert!(samples >= 10, "must sample at least 10 frames");
    }

    /// BL643: press/close feedback uses ease-in curve — intensity accelerates
    /// over the 80 ms transition from pointer-down to settled state. The first
    /// half of the transition covers less distance than the second half,
    /// distinguishing ease-in from linear or ease-out.
    #[test]
    fn bl643_press_close_ease_in_accelerates_over_80ms() {
        let s = balanced();
        let mut pc = PressClose::new();
        pc.set_pressed(0.0, true, &s);

        // Measure intensity at quarter, half, and three-quarter points.
        let q1 = pc.intensity(20.0);  // 25% through 80 ms
        let q2 = pc.intensity(40.0);  // 50% through 80 ms
        let q3 = pc.intensity(60.0);  // 75% through 80 ms

        // Ease-in: first half covers less distance than second half.
        let first_half = q2 - q1;
        let second_half = q3 - q2;
        assert!(
            second_half > first_half,
            "BL643: ease-in requires accelerating intensity (first_half={first_half:.3}, second_half={second_half:.3})"
        );

        // Transition must settle at exactly 80 ms.
        assert!(pc.settled(80.0), "BL643: press_close must settle at 80 ms");
        assert!(
            pc.intensity(80.0) > 0.95,
            "BL643: intensity at 80 ms must be near 1, got {}",
            pc.intensity(80.0)
        );
    }

    #[test]
    fn bl604_headless_frame_timing_press_close_10_frames() {
        // Sample ≥10 frames across the 80 ms transition and verify monotonic increase.
        let s = balanced();
        let mut pc = PressClose::new();
        pc.set_pressed(0.0, true, &s);
        let mut prev = 0.0;
        let mut samples = 0;
        for i in 0..=10 {
            let t = i as f64 * 8.0; // 0, 8, 16, ..., 80 ms
            let v = pc.intensity(t);
            assert!(
                v >= prev - 0.001,
                "press_close intensity must be non-decreasing (frame {i}: {v} < {prev})"
            );
            prev = v;
            samples += 1;
        }
        assert!(samples >= 10, "must sample at least 10 frames");
    }

    // ── BL643: Press and close feedback animations use 80 ms ease-in ──

    /// BL643: shell.press_close token is 80 ms with ease-in curve per §Motion Tokens.
    #[test]
    fn bl643_press_close_is_80ms_ease_in() {
        let d = PressClose::duration_ms(&balanced());
        assert!(
            (d - 80.0).abs() < 1.0,
            "BL643: shell.press_close must be 80 ms, got {d}"
        );
    }

    /// BL643: press/close tokens honour reduced-motion (static/instant fallback).
    #[test]
    fn bl643_press_close_reduced_motion_is_static() {
        let s = Settings {
            os_reduce: true,
            ..balanced()
        };
        let d = PressClose::duration_ms(&s);
        assert!(
            d < 1.0,
            "BL643: shell.press_close must be instant under os_reduce, got {d} ms"
        );
    }

}
