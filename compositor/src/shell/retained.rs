//! CG10 retained animations: the shell's surfaces (top bar, dock, launcher, panels: layer-shell clients) and the
//! windows declare how they come and go (protocol `sankasi_motion_v1`, protocols/sankasi-motion-v1.xml), and the
//! compositor plays it on its own clock.
//!
//! A layer surface's enter motion starts with its first buffer and is drawn from a snapshot of that buffer (the
//! newest one when the client commits again meanwhile); its exit motion plays when the surface is destroyed or its
//! client goes away (a killed, crashed or stalled-then-stopped launcher too), from the last buffer it showed, which
//! the compositor keeps until the motion ends. Nothing waits on the client: it need not draw, answer frame callbacks
//! or even exist, so a busy app never stutters the motion. Input goes to the surface's final place at once, and an
//! exiting surface takes no input. Curves are evaluated in closed form at the frame's time, like windows::motion.
//!
//! Windows keep the motion of windows::motion (open, close, minimise, maximise); a window may declare `none` (it
//! appears and goes at once) or `fade` (opacity-only motion; instant under Reduce Motion) for its open and close.
//!
//! Off switch: layout.json `{"motion": {"retained": false}}` or `SANKASI_RETAINED_MOTION=0`: surfaces then appear and
//! disappear at once, as before CG10.

use crate::state::{
    ClientBufferPixels, CompositorState, Rect, ShellKind, ShellSurfaceId, ShellSurfaceState,
    WindowId,
};
use crate::windows::motion::{self, Band, FRect, Snapshot, Visual};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

/// How a surface comes or goes (the protocol's `effect` enum).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Effect {
    None,
    #[default]
    Default,
    Fade,
    Rise,
    Drop,
    Scale,
    /// MO41: quick settings panel enter — 8 px reveal from top-right edge with fade, 180 ms.
    /// Uses the motion registry's `quick_settings` token for duration and travel distance.
    QuickSettings,
}

impl Effect {
    pub fn from_wire(v: u32) -> Effect {
        match v {
            0 => Effect::None,
            2 => Effect::Fade,
            3 => Effect::Rise,
            4 => Effect::Drop,
            5 => Effect::Scale,
            _ => Effect::Default,
        }
    }

    pub fn parse(s: &str) -> Option<Effect> {
        Some(match s {
            "none" => Effect::None,
            "default" => Effect::Default,
            "fade" => Effect::Fade,
            "rise" => Effect::Rise,
            "drop" => Effect::Drop,
            "scale" => Effect::Scale,
            "quick_settings" => Effect::QuickSettings,
            _ => return None,
        })
    }
}

/// What a client declared for one surface (duration 0: the effect's own timing).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Decl {
    pub enter: Effect,
    pub enter_ms: u32,
    pub exit: Effect,
    pub exit_ms: u32,
}

/// A named duration token from the motion registry; the literal is only a fallback if the token is missing.
fn token_or(name: &str, fallback: u32) -> u32 {
    sankasi_motion::registry()
        .token(name)
        .map(|t| t.ms as u32)
        .unwrap_or(fallback)
}

/// Default timings, ms (design/feel.src.json `desk_*` families: an enter settles like a window opening).
pub const ENTER_FADE_MS: u32 = 180;
pub const EXIT_MS: u32 = 220;
/// Rise and drop travel this far (logical px), at most the surface's height.
pub const TRAVEL: f64 = 40.0;
pub const SCALE_FROM: f64 = 0.96;
/// Every motion ends within this, whatever a client asks.
pub const MAX_MS: u32 = 1000;
pub const MIN_MS: u32 = 60;

/// A motion being played.
#[derive(Debug, Clone)]
pub struct Play {
    pub effect: Effect,
    pub entering: bool,
    pub start: Instant,
    pub ms: u32,
    pub reduced: bool,
    pub snap: Arc<Snapshot>,
    pub layer: u32,
    /// BL1644: an exit driven by the surface's phase machine (a reversal in the middle of the enter): the machine's
    /// progress replaces the closed-form curve, so the exit carries the opening's position and velocity.
    pub driven: Option<Driven>,
    /// BL2027: the name its logical completion (and, for an exit, removal) is reported under.
    pub completion: Option<String>,
}

/// BL1644: the phase machine's view of a motion, refreshed every frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Driven {
    pub surface: ShellSurfaceId,
    pub progress: f64,
    pub settled: bool,
}

/// BL1644: where an enter motion is at `now` (0 to 1) and how fast it is moving, in progress per second: the position and
/// velocity a reversal must carry.
fn enter_progress(p: &Play, now: Instant) -> (f64, f64) {
    let ms = p.ms.max(1) as f64;
    let u = (now.saturating_duration_since(p.start).as_secs_f64() * 1000.0 / ms).clamp(0.0, 1.0);
    let h = 1e-3;
    let here = motion::standard(u);
    (here, (motion::standard((u + h).min(1.0)) - motion::standard((u - h).max(0.0))) / ((u + h).min(1.0) - (u - h).max(0.0)).max(1e-9) / ms * 1000.0)
}

#[derive(Debug)]
pub struct RetainedState {
    /// The off switch (see the module comment). A state made in code starts off (unit tests of other parts see
    /// surfaces appear at once); the compositor's main sets it from the switch, so it is on unless turned off.
    pub off: bool,
    pub layer_decl: HashMap<ShellSurfaceId, Decl>,
    pub window_decl: HashMap<WindowId, Decl>,
    pub entering: HashMap<ShellSurfaceId, Play>,
    /// Surfaces already gone, drawn from their last buffer until their exit ends.
    pub exiting: Vec<Play>,
    /// Layer surfaces that showed a buffer (their enter has started or was skipped).
    pub shown: HashSet<ShellSurfaceId>,
    /// BL1644: the launcher's phases (closed, opening, open, closing) per surface, with the instant each was last advanced.
    pub phases: HashMap<ShellSurfaceId, (sankasi_motion::phases::PhaseMachine, Instant)>,
}

impl Default for RetainedState {
    fn default() -> Self {
        RetainedState {
            off: true,
            layer_decl: HashMap::new(),
            window_decl: HashMap::new(),
            entering: HashMap::new(),
            exiting: Vec::new(),
            shown: HashSet::new(),
            phases: HashMap::new(),
        }
    }
}

/// Whether layout.json or the environment turns retained motion off.
pub fn switched_off() -> bool {
    if sankasi_env::var("SANKASI_RETAINED_MOTION").is_ok_and(|v| v == "0" || v == "off") {
        return true;
    }
    crate::config::load_layout()
        .ok()
        .and_then(|l| l.motion.retained)
        .is_some_and(|on| !on)
}

fn reduced(state: &CompositorState) -> bool {
    state.display_modes.reduced_motion || state.active_theme.motion.reduce_motion
}

/// The effect `Default` stands for on a layer surface: none on the background and bottom layers' full-screen
/// surfaces (wallpaper, Home), drop for the top bar and anything near the top edge, rise for the dock and anything
/// near the bottom, scale for a large overlay (the launcher). The top bar leaves with a fade.
pub fn resolve_layer(
    effect: Effect,
    ss: &ShellSurfaceState,
    output: (u32, u32),
    entering: bool,
) -> Effect {
    if effect != Effect::Default {
        return effect;
    }
    let g = ss.geometry;
    let (ow, oh) = (output.0.max(1) as f64, output.1.max(1) as f64);
    let big = g.width as f64 * g.height as f64 >= 0.6 * ow * oh;
    match ss.kind {
        ShellKind::Wallpaper => Effect::None,
        ShellKind::TopBar if entering => Effect::Drop,
        ShellKind::TopBar => Effect::Fade,
        ShellKind::Dock => Effect::Rise,
        // a full-screen client below the windows (Home) just shows, whatever its kind
        _ if big && ss.layer < crate::shell::ABOVE_WINDOWS => Effect::None,
        // MO41: quick settings panel uses its own motion token (8 px reveal, 180 ms).
        ShellKind::ControlCentre if entering => Effect::QuickSettings,
        _ if big => Effect::Scale,
        _ if (g.y as f64 + g.height as f64 / 2.0) < oh / 2.0 => Effect::Drop,
        _ => Effect::Rise,
    }
}

/// MO41: the quick settings reveal duration, from the `quick_settings` event token (180 ms).
fn quick_settings_ms() -> u32 {
    sankasi_motion::registry()
        .event("quick_settings")
        .and_then(|e| e.num("ms"))
        .unwrap_or(180.0) as u32
}

fn duration(effect: Effect, ms: u32, entering: bool, reduced: bool) -> u32 {
    if reduced {
        return 0;
    }
    if ms > 0 {
        return ms.clamp(MIN_MS, MAX_MS);
    }
    match (entering, effect) {
        // MO41: quick settings panel uses its own motion token (180 ms).
        (true, Effect::QuickSettings) => quick_settings_ms(),
        (true, Effect::Fade) => token_or("normal", ENTER_FADE_MS),
        (true, _) => motion::open_ms() as u32,
        (false, _) => token_or("window", EXIT_MS),
    }
}

/// A layer buffer as a premultiplied snapshot (what windows::motion::draw_bands draws): a client's buffer is
/// premultiplied already (wl_shm ARGB8888), so it is taken as it is.
pub fn snapshot(cb: &ClientBufferPixels, frame: Rect) -> Snapshot {
    let mut pixels = cb.pixels.clone();
    pixels.truncate(cb.width as usize * cb.height as usize * 4);
    pixels.resize(cb.width as usize * cb.height as usize * 4, 0);
    Snapshot {
        pixels,
        width: cb.width,
        height: cb.height,
        scale: cb.scale.max(1),
        frame,
        pad: 0,
        focused: false,
    }
}

/// Where and how opaque the surface is at `now`: `done` once the motion ended.
pub fn sample(p: &Play, now: Instant) -> Visual {
    let t = now.saturating_duration_since(p.start).as_secs_f64() * 1000.0;
    let ms = p.ms.max(1) as f64;
    let g: FRect = p.snap.frame.into();
    let done = match p.driven {
        Some(d) => d.settled,
        None => p.reduced || p.ms == 0 || t >= ms,
    };
    let u = if done { 1.0 } else { (t / ms).clamp(0.0, 1.0) };
    // progress 0 (hidden) -> 1 (in place) for an enter; an exit runs it backwards
    let (moved, opacity) = if let Some(d) = p.driven {
        // BL1644: the phase machine's progress: the exit continues from where the opening was, at its velocity
        let m = d.progress.clamp(0.0, 1.0);
        (m, if p.effect == Effect::Fade { m } else { (m / 0.5).clamp(0.0, 1.0) })
    } else if p.reduced || p.effect == Effect::Fade {
        let e = motion::standard(u);
        if p.entering {
            (1.0, e)
        } else {
            (1.0, 1.0 - e)
        }
    } else if p.entering {
        // the spring's curve, stretched to the declared duration; the fade is quicker than the move
        let s = motion::standard(u);
        (
            if done { 1.0 } else { s },
            (t / (ms * 0.46)).clamp(0.0, 1.0),
        )
    } else {
        let e = motion::exit(u);
        (1.0 - e, 1.0 - e)
    };
    // MO41: quick settings panel uses its own travel distance from the motion token (8 px).
    let travel = if p.effect == Effect::QuickSettings {
        sankasi_motion::registry()
            .event("quick_settings")
            .and_then(|e| e.num("from_dy_px"))
            .unwrap_or(TRAVEL)
            .min(g.h.max(1.0))
    } else {
        TRAVEL.min(g.h.max(1.0))
    };
    let off = 1.0 - moved;
    let dst = match p.effect {
        Effect::Rise if !p.reduced => FRect {
            y: g.y + travel * off,
            ..g
        },
        Effect::Drop if !p.reduced => FRect {
            y: g.y - travel * off,
            ..g
        },
        // MO41: quick settings panel drops in from top edge with 8 px reveal.
        Effect::QuickSettings if !p.reduced => FRect {
            y: g.y - travel * off,
            ..g
        },
        Effect::Scale if !p.reduced => {
            let k = SCALE_FROM + (1.0 - SCALE_FROM) * moved;
            FRect {
                x: g.x + g.w * (1.0 - k) / 2.0,
                y: g.y + g.h * (1.0 - k) / 2.0,
                w: g.w * k,
                h: g.h * k,
            }
        }
        _ => g,
    };
    Visual {
        bands: vec![Band {
            src_y0: 0,
            src_y1: p.snap.height,
            dst,
        }],
        opacity: if done && p.entering {
            1.0
        } else {
            opacity.clamp(0.0, 1.0)
        },
        shadow: 0.0,
        outline: dst,
        done,
    }
}

/// A client declared motion for a layer surface.
pub fn declare_layer(state: &mut CompositorState, id: ShellSurfaceId, d: Decl) {
    state.retained.layer_decl.insert(id, d);
}

/// A client declared motion for a window's surface.
pub fn declare_window(state: &mut CompositorState, id: WindowId, d: Decl) {
    let enter = d.enter;
    state.retained.window_decl.insert(id, d);
    // The window's open motion starts when it is mapped (BL230), usually before its declaration arrives: one still playing is
    // replaced by what the window declared for its enter (none: nothing, fade: the 90 ms fade).
    if !matches!(enter, Effect::Default) {
        if state
            .motion
            .active
            .get(&id)
            .is_some_and(|m| m.kind == crate::windows::motion::Kind::Open)
        {
            state.motion.active.remove(&id);
            crate::windows::motion::start(state, id, crate::windows::motion::Kind::Open);
        }
    }
}

/// After a layer surface got a buffer: its enter starts with the first one; a newer one replaces the picture of
/// an enter in progress (the client caught up).
pub fn layer_buffer(state: &mut CompositorState, id: ShellSurfaceId) {
    let output = state.output.logical_size();
    let reduced = reduced(state);
    let r = &mut state.retained;
    let Some(ss) = state.shell_surfaces.get(&id) else {
        return;
    };
    let Some(cb) = ss.client_pixels.as_ref() else {
        return;
    };
    if let Some(p) = r.entering.get_mut(&id) {
        p.snap = Arc::new(snapshot(cb, ss.geometry));
        return;
    }
    if !r.shown.insert(id) || r.off {
        return;
    }
    // MO41: auto-declare enter motion for ControlCentre (layer-shell clients can't use
    // sankasi_motion_v1 protocol directly). Uses quick_settings token (180 ms, Rise).
    let mut d = r.layer_decl.get(&id).copied().unwrap_or_default();
    if ss.kind == ShellKind::ControlCentre
        && d.enter_ms == 0
        && resolve_layer(Effect::Default, ss, output, true) != Effect::None
    {
        d.enter = Effect::Rise;
        d.enter_ms = quick_settings_ms();
        d.exit = Effect::Fade;
        d.exit_ms = token_or("fast", 120);
        r.layer_decl.insert(id, d);
    }
    let effect = resolve_layer(d.enter, ss, output, true);
    if effect == Effect::None {
        return;
    }
    if ss.kind == ShellKind::Launcher && !reduced {
        // BL1644: the launcher's phases: closed, then show starts opening
        let mut m = sankasi_motion::phases::PhaseMachine::new(sankasi_motion::phases::LAUNCHER, "closed");
        m.fire("show");
        r.phases.insert(id, (m, motion::now()));
    }
    r.entering.insert(
        id,
        Play {
            effect,
            entering: true,
            start: Instant::now(),
            ms: duration(effect, d.enter_ms, true, reduced),
            reduced,
            snap: Arc::new(snapshot(cb, ss.geometry)),
            layer: ss.layer,
            driven: None,
            completion: Some(format!("layer.{}.enter", id.0)),
        },
    );
    state.completion.begin(&format!("layer.{}.enter", id.0), 1.0);
    state.wayland_dirty = true;
}

/// A layer surface is gone (`ss` was just removed): it leaves on screen from its last buffer.
pub fn layer_removed(state: &mut CompositorState, ss: ShellSurfaceState) {
    let output = state.output.logical_size();
    let reduced = reduced(state);
    let r = &mut state.retained;
    let entering = r.entering.remove(&ss.id);
    r.shown.remove(&ss.id);
    let d = r.layer_decl.remove(&ss.id).unwrap_or_default();
    // BL1644: a launcher closed while it is still opening reverses where it is: the phase machine takes the opening's position
    // and velocity and retargets to closing (the reversal, not a restart), and drives the exit.
    let mut driven = None;
    if let Some((mut m, _)) = r.phases.remove(&ss.id) {
        if let (Some(play), "opening") = (entering.as_ref(), m.phase()) {
            let (progress, velocity) = enter_progress(play, Instant::now());
            if progress > 0.01 && progress < 0.99 {
                m.seed(progress, velocity);
                if m.fire("hide") {
                    driven = Some(Driven { surface: ss.id, progress, settled: false });
                    r.phases.insert(ss.id, (m, motion::now()));
                }
            }
        }
    }
    if r.off || !ss.visible {
        r.phases.remove(&ss.id);
        return;
    }
    let Some(cb) = ss.client_pixels.as_ref() else {
        return;
    };
    let effect = resolve_layer(d.exit, &ss, output, false);
    if effect == Effect::None {
        return;
    }
    r.exiting.push(Play {
        effect,
        entering: false,
        start: Instant::now(),
        ms: duration(effect, d.exit_ms, false, reduced),
        reduced,
        snap: Arc::new(snapshot(cb, ss.geometry)),
        layer: ss.layer,
        driven,
        completion: Some(format!("layer.{}.exit", ss.id.0)),
    });
    // BL2027: the surface is gone; its removal is reported once the exit has completed
    let name = format!("layer.{}.exit", ss.id.0);
    state.completion.cancel(&format!("layer.{}.enter", ss.id.0));
    state.completion.begin(&name, 0.0);
    state.completion.surface_unmapped(&name);
    state.wayland_dirty = true;
}

/// What a window declared for its open (`opening`) or close: `None` skips the motion, `Fade` asks for the
/// short fades, anything else is the window's own motion.
pub fn window_effect(state: &CompositorState, id: WindowId, opening: bool) -> Effect {
    if state.retained.off {
        return Effect::Default;
    }
    state
        .retained
        .window_decl
        .get(&id)
        .map(|d| if opening { d.enter } else { d.exit })
        .unwrap_or_default()
}

/// Once a frame: finished motions end. True while anything plays, so the frame loop keeps drawing.
pub fn tick(state: &mut CompositorState) -> bool {
    tick_at(state, Instant::now())
}

pub fn tick_at(state: &mut CompositorState, now: Instant) -> bool {
    let instant = reduced(state);
    let r = &mut state.retained;
    if instant {
        let changed = !r.entering.is_empty() || !r.exiting.is_empty();
        r.entering.clear();
        r.exiting.clear();
        r.phases.clear();
        if changed { state.wayland_dirty = true; }
    }
    // BL2027: a transition of a layer surface (the launcher among them) is logically complete when its play is done
    for p in r.entering.values() {
        if let Some(name) = &p.completion {
            state.completion.value(name, if sample(p, now).done { 1.0 } else { 0.0 });
        }
    }
    for p in r.exiting.iter() {
        if let Some(name) = &p.completion {
            state.completion.value(name, if sample(p, now).done { 0.0 } else { 1.0 });
        }
    }
    r.entering.retain(|_, p| !sample(p, now).done);
    // BL1644: a closing machine moves to this frame and its exit takes its progress; an opening machine whose enter has
    // finished settles to open
    for (id, (m, last)) in r.phases.iter_mut() {
        match m.phase() {
            "closing" => {
                m.advance(now.saturating_duration_since(*last).as_secs_f64().min(0.1));
                *last = now;
            }
            "opening" if !r.entering.contains_key(id) => {
                m.seed(1.0, 0.0);
                m.advance(0.0);
            }
            _ => {}
        }
    }
    for p in r.exiting.iter_mut() {
        if let Some(d) = p.driven.as_mut() {
            match r.phases.get(&d.surface) {
                Some((m, _)) => {
                    d.progress = m.progress();
                    d.settled = m.phase() == "closed";
                }
                None => d.settled = true,
            }
        }
    }
    r.exiting.retain(|p| !sample(p, now).done);
    r.phases.retain(|_, (m, _)| m.phase() != "closed");
    // a window's declaration is moved here when the window exists (wayland_socket keeps it until then); its close
    // motion reads it as the window goes, so it is dropped on the frame after
    let live = &state.windows;
    r.window_decl.retain(|id, _| live.contains_key(id));
    !r.entering.is_empty() || !r.exiting.is_empty()
}

/// Draw a layer client: in its enter motion from the snapshot, else its buffer as it is (`blit`). True when the
/// motion drew it.
pub fn draw_entering(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    state: &CompositorState,
    id: ShellSurfaceId,
    s: u32,
) -> bool {
    let Some(p) = state.retained.entering.get(&id) else {
        return false;
    };
    // A live preference change affects this frame even before the next tick
    // retires a motion that began under normal settings.
    let now = if reduced(state) { p.start + std::time::Duration::from_millis(p.ms as u64) } else { Instant::now() };
    let v = sample(p, now);
    motion::draw_bands(pixels, w, h, &p.snap, &v, s);
    true
}

/// The surfaces leaving, below the windows (`above` false) or above them.
pub fn draw_exiting(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    state: &CompositorState,
    s: u32,
    above: bool,
) {
    draw_exiting_at(pixels, w, h, state, s, above, Instant::now());
}

/// The same at the frame time `now`.
pub fn draw_exiting_at(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    state: &CompositorState,
    s: u32,
    above: bool,
    now: Instant,
) {
    for p in state
        .retained
        .exiting
        .iter()
        .filter(|p| (p.layer >= crate::shell::ABOVE_WINDOWS) == above)
    {
        let at = if reduced(state) { p.start + std::time::Duration::from_millis(p.ms as u64) } else { now };
        let v = sample(p, at);
        motion::draw_bands(pixels, w, h, &p.snap, &v, s);
    }
}

#[cfg(test)]
#[path = "retained_tests.rs"]
mod tests;
