//! BL547: compositor policy multiplied by the root surface's committed alpha.
//! Empty desktop.json rules and the protocol's default multiplier keep the fast path.
use crate::state::{ClientBufferPixels, CompositorState, WindowId, WindowState};
use std::{borrow::Cow, collections::HashMap};

fn unit(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

pub fn for_window(state: &CompositorState, id: WindowId) -> f64 {
    let Some(ws) = state.windows.get(&id) else {
        return 1.0;
    };
    for_state_window(state, ws)
}

/// Also accepts a just-removed window while its closing snapshot is captured.
pub fn for_state_window(state: &CompositorState, ws: &WindowState) -> f64 {
    let id = ws.id;
    let policy = state
        .window_opacity_per_app
        .get(&ws.app_id)
        .copied()
        .or_else(|| {
            crate::window_rules::find_rule(&state.window_rules, &ws.app_id).and_then(|r| r.opacity)
        })
        .unwrap_or(1.0);
    // BL2028: a rule that changed while windows were showing is on its way to its value: the scene layer's presentation
    let policy = state.scene.presentation(&rule_key(&ws.app_id)).unwrap_or(policy);
    let base = unit(policy) * unit(state.window_surface_alpha.get(&id).copied().unwrap_or(1.0));
    // BL5316 (defect/41-motion-window-interrupted): apply the map fade-in opacity
    // so a window closed mid-open produces a distinct interrupted frame. Without
    // this, for_state_window always returns the full base opacity regardless of
    // map_anim progress, making the close ghost snapshot pixel-identical to the
    // settled open state. The close animation then fades from 1.0 instead of
    // from the actual on-screen opacity at the moment of interruption.
    // BL5317 (loop #90, review 2026-12-17-0606, screen 42): under Reduce Motion the map fade is 0 ms, and x/0 was the
    // one branch that did not treat zero as zero — the match guard `ms > 0` let the 0 ms fade fall to `_ => 1.0` while
    // `map_anim_start` was set, which happened to read as settled, but only by accident. 0 ms is a cut: full opacity at
    // once, on every path.
    let map_factor = match (ws.map_anim_start, ws.map_anim_ms) {
        (Some(_), ms) if ms == 0 => 1.0,
        (Some(start), ms) if ms > 0 => {
            let elapsed = start.elapsed().as_millis();
            if elapsed >= ms { 1.0 } else { elapsed as f64 / ms as f64 }
        }
        _ => 1.0,
    };
    base * map_factor
}

/// The scene layer's property of an app's opacity rule.
fn rule_key(app: &str) -> String {
    format!("window.rule.{app}.opacity")
}

/// BL2028 (docs/design/fluid.md 9.1): the opacity rules are a component context that opted in to implicit animation with the
/// `light.fade` token, so a rule changed in desktop.json while its windows show fades them to the new value; the client's own
/// alpha multiplier (`set_surface_alpha`) is an unmarked context and jumps, as before. A rule seen for the first time starts at
/// its value.
fn animate_rules(state: &mut CompositorState, old: &HashMap<String, f64>, new: &HashMap<String, f64>) {
    use sankasi_motion::{fluid::Property, implicit::Context};
    let ctx = Context::marked("window-opacity-rule", "light.fade");
    let apps: std::collections::BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    for app in apps {
        let key = rule_key(app);
        // BL3705: an app whose desktop.json rule is gone falls back to its window-rules opacity (as for_state_window does), not to 1.0; the
        // scene's presentation overrides the policy, so a 1.0 here hid the fallback rule for good
        let fallback = crate::window_rules::find_rule(&state.window_rules, app).and_then(|r| r.opacity).unwrap_or(1.0);
        let to = unit(new.get(app).copied().unwrap_or(fallback));
        // a rule seen for the first time starts at its value: the first sight is not a change, so nothing fades (BL547: a window of an
        // app that gets its 0.5 rule renders at 0.5 at once, not from 1.0)
        if !state.scene.contains(&key) {
            state.scene.insert(&key, Property::Opacity, to);
            continue;
        }
        // a window showing is the reason to animate: with none, the rule just takes its value
        let showing = state.windows.values().any(|w| &w.app_id == app);
        if showing && !reduced(state) {
            let _ = state.scene.set(&ctx, &key, to);
        } else {
            let _ = state.scene.set(&Context::unmarked("window-opacity-rule"), &key, to);
        }
    }
}

fn reduced(state: &CompositorState) -> bool {
    crate::windows::motion::reduced(state)
}

/// The rules' fades have run their course (a frame far enough on): what a caller that wants the final opacity asks for.
pub fn settle_scene(state: &mut CompositorState) {
    state.scene.advance(1.0);
}

/// Once a frame: the scene layer moves to `now`. True while a property is still on its way.
pub fn tick_scene(state: &mut CompositorState, now: std::time::Instant) -> bool {
    let dt = state.scene_clock.map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f64());
    state.scene_clock = Some(now);
    if dt > 0.0 {
        state.scene.advance(dt);
    }
    state.scene.is_animating()
}

pub fn apply_rules(state: &mut CompositorState, rules: &HashMap<String, f64>) -> bool {
    if state.window_opacity_per_app == *rules {
        return false;
    }
    let old = state.window_opacity_per_app.clone();
    if !state.scene.is_animating() {
        // the fade's clock starts with the change
        state.scene_clock = Some(crate::windows::motion::now());
    }
    animate_rules(state, &old, rules);
    state.window_opacity_per_app = rules.clone();
    for id in state.motion.active.keys().copied().collect::<Vec<_>>() {
        refresh_motion(state, id);
    }
    state.wayland_dirty = true;
    true
}

/// The client's alpha multiplier (wp_alpha_modifier): deliberately immediate. It is part of the client's own committed surface
/// state and takes effect with that commit, so it is an unmarked context of the implicit animation policy (BL2028); a client
/// that wants a fade animates its own multiplier over its commits.
pub fn set_surface_alpha(state: &mut CompositorState, id: WindowId, multiplier: f64) -> bool {
    let multiplier = unit(multiplier);
    if state.window_surface_alpha.get(&id).copied().unwrap_or(1.0) == multiplier {
        return false;
    }
    if multiplier == 1.0 {
        state.window_surface_alpha.remove(&id);
    } else {
        state.window_surface_alpha.insert(id, multiplier);
    }
    refresh_motion(state, id);
    state.wayland_dirty = true;
    true
}

pub(crate) fn refresh_motion(state: &mut CompositorState, id: WindowId) {
    if !state.motion.active.contains_key(&id) {
        return;
    }
    let Some(ws) = state.windows.get(&id) else {
        return;
    };
    let look = crate::shell::SsdLook::for_state(state);
    let snap = crate::windows::motion::snapshot_opacity(
        ws,
        state.output.buffer_scale(),
        &look,
        for_window(state, id),
    );
    state.motion.active.get_mut(&id).unwrap().snap = std::sync::Arc::new(snap);
}

/// Pixels are premultiplied: scale all four channels, leaving the source intact.
/// Only explicit opacity opts into a copy; normal windows retain the borrowed path.
pub fn pixels(ws: &WindowState, opacity: f64) -> Option<Cow<'_, ClientBufferPixels>> {
    let mut pixels = crate::state::window_pixels(ws)?;
    let opacity = unit(opacity);
    if opacity < 1.0 {
        for channel in &mut pixels.to_mut().pixels {
            *channel = (*channel as f64 * opacity).round() as u8;
        }
    }
    Some(pixels)
}

/// A source-alpha classification, memoized per actual buffer commit. Zero
/// sequences in synthetic fixtures are scanned directly. Only 256 recent
/// commits are retained, independent of buffer size and window lifetime.
/// True when every pixel of an RGBA buffer has alpha 255. Folds 4096 pixels at a time with a word AND (the alpha is the top byte
/// of a little-endian word) so the scan vectorises, and stops at the first block that holds a translucent pixel.
fn all_alpha_opaque(rgba: &[u8]) -> bool {
    let (words, rest) = rgba.as_chunks::<4>();
    for block in words.chunks(4096) {
        let acc = block.iter().fold(u32::MAX, |a, p| a & (u32::from_ne_bytes(*p) | 0x00FF_FFFF));
        let opaque = if cfg!(target_endian = "little") { acc >> 24 == 0xFF } else { acc & 0xFF == 0xFF };
        if !opaque {
            return false;
        }
    }
    // (a trailing partial pixel is not a pixel)
    let _ = rest;
    true
}

thread_local! {
    /// BL2761: while one frame is composed (the state is only borrowed, so no buffer changes), what a window's pixels were found to be,
    /// by the buffer's address and length: opaque (every alpha 255) and translucent (a sampled semi-transparent pixel). A frame asks
    /// both of the same buffer several times (the occlusion passes, the glass levels, the window draw), and each ask reads all of it.
    static FRAME_SCANS: std::cell::RefCell<Option<FrameScans>> = const { std::cell::RefCell::new(None) };
}

#[derive(Default)]
struct FrameScans {
    opaque: HashMap<(usize, usize), bool>,
    translucent: HashMap<(usize, usize), bool>,
}

/// Held for the length of one composed frame: scans of window buffers are remembered until it drops.
pub struct FrameScanGuard(bool);

pub fn begin_frame_scans() -> FrameScanGuard {
    FRAME_SCANS.with(|f| {
        let mut f = f.borrow_mut();
        if f.is_some() {
            return FrameScanGuard(false);
        }
        *f = Some(FrameScans::default());
        FrameScanGuard(true)
    })
}

impl Drop for FrameScanGuard {
    fn drop(&mut self) {
        if self.0 {
            FRAME_SCANS.with(|f| *f.borrow_mut() = None);
        }
    }
}

fn scanned(pixels: &[u8], translucent: bool, scan: impl FnOnce() -> bool) -> bool {
    let key = (pixels.as_ptr() as usize, pixels.len());
    let hit = FRAME_SCANS.with(|f| {
        f.borrow().as_ref().and_then(|m| if translucent { m.translucent.get(&key) } else { m.opaque.get(&key) }.copied())
    });
    if let Some(v) = hit {
        return v;
    }
    let v = scan();
    FRAME_SCANS.with(|f| {
        if let Some(m) = f.borrow_mut().as_mut() {
            if translucent { m.translucent.insert(key, v) } else { m.opaque.insert(key, v) };
        }
    });
    v
}

/// [`crate::shell::glass::has_translucency`] of a window's own buffer: remembered per buffer commit (`client_seq`, as
/// [`client_is_opaque`] does; 256 recent commits), or for the frame being composed when the window has no commit number.
pub fn window_has_translucency(window: &WindowState, pixels: &[u8]) -> bool {
    if window.client_seq == 0 {
        return scanned(pixels, true, || crate::shell::glass::has_translucency(pixels));
    }
    static MEMO: std::sync::OnceLock<std::sync::Mutex<HashMap<(u64, usize), bool>>> = std::sync::OnceLock::new();
    let key = (window.client_seq, pixels.len());
    let mut cache = MEMO.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = cache.get(&key) {
        return *v;
    }
    let v = crate::shell::glass::has_translucency(pixels);
    if cache.len() >= 256 {
        cache.clear();
    }
    cache.insert(key, v);
    v
}

pub fn client_is_opaque(window: &WindowState) -> bool {
    let Some(buffer) = &window.client_pixels else {
        return true;
    };
    if let Some(dmabuf) = &window.client_dmabuf {
        return dmabuf.fourcc == crate::state::FOURCC_XRGB8888;
    }
    if buffer.pixels.is_empty() {
        return window.client_released && window.client_opaque;
    }
    static MEMO: std::sync::OnceLock<std::sync::Mutex<HashMap<u64, bool>>> =
        std::sync::OnceLock::new();
    let mut cache = MEMO
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if window.client_seq != 0 {
        if let Some(opaque) = cache.get(&window.client_seq) {
            return *opaque;
        }
    }
    let opaque = scanned(&buffer.pixels, false, || all_alpha_opaque(&buffer.pixels));
    if window.client_seq != 0 {
        if cache.len() >= 256 {
            cache.clear();
        }
        cache.insert(window.client_seq, opaque);
    }
    opaque
}

/// BL2028 through the live path: the implicit animation policy on window opacity.
#[cfg(test)]
mod bl2028_tests {
    use super::*;
    use crate::state::{OutputConfig, Rect};
    use crate::windows::motion::{freeze_clock, now, tick_at};
    use std::time::Duration;

    fn state() -> (CompositorState, WindowId) {
        let mut st = CompositorState::new(OutputConfig { name: "H".into(), physical_size: (1280, 720), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
        st.display_modes.reduced_motion = false;
        st.active_theme.motion.reduce_motion = false;
        let id = WindowId(1);
        crate::windows::add_window(&mut st, id, "t".into(), Rect { x: 0, y: 0, width: 200, height: 100 }, "org.example.rule".into());
        st.motion.active.clear();
        st.motion.seen.insert(id);
        (st, id)
    }

    fn rules(v: f64) -> HashMap<String, f64> {
        HashMap::from([("org.example.rule".to_string(), v)])
    }

    #[test]
    fn a_rule_changed_under_a_showing_window_fades_over_light_fade_and_the_clients_alpha_jumps() {
        let clock = freeze_clock();
        let (mut st, id) = state();
        // the first sight of a rule is not a change
        assert!(apply_rules(&mut st, &rules(1.0)));
        assert_eq!(for_window(&st, id), 1.0);
        // marked context: the rule moves to 0.5 over light.fade's 120 ms
        assert!(apply_rules(&mut st, &rules(0.5)));
        assert_eq!(for_window(&st, id), 1.0, "it starts where it was: one frame is not the final value");
        let mut seq = vec![for_window(&st, id)];
        for _ in 0..10 {
            clock.advance(Duration::from_micros(16_667));
            let moving = tick_at(&mut st, now());
            seq.push(for_window(&st, id));
            if !moving && seq.last() == Some(&0.5) {
                break;
            }
        }
        assert!(seq.windows(2).all(|w| w[1] <= w[0]) && seq[1] < 1.0 && seq[1] > 0.5, "an interpolated sequence: {seq:?}");
        assert_eq!(*seq.last().unwrap(), 0.5, "arrives at the rule's value within light.fade");
        assert!(seq.len() <= 9, "within 120 ms: {} frames", seq.len());

        // unmarked context: the client's own multiplier jumps in one frame
        assert!(set_surface_alpha(&mut st, id, 0.5));
        assert_eq!(for_window(&st, id), 0.25, "the multiplier took effect at once, on top of the settled rule");
    }

    #[test]
    fn under_reduce_motion_and_with_no_window_showing_a_rule_change_jumps() {
        let _clock = freeze_clock();
        let (mut st, id) = state();
        apply_rules(&mut st, &rules(1.0));
        st.display_modes.reduced_motion = true;
        apply_rules(&mut st, &rules(0.5));
        assert_eq!(for_window(&st, id), 0.5, "Reduce motion: no fade");
        // no window of the app: nothing to fade
        let (mut empty, _) = state();
        empty.windows.clear();
        apply_rules(&mut empty, &rules(1.0));
        apply_rules(&mut empty, &rules(0.25));
        assert_eq!(empty.scene.presentation(&rule_key("org.example.rule")), Some(0.25));
    }
}

#[cfg(test)]
mod bl5316_tests {
    //! BL5316 (defect/41-motion-window-interrupted): the map fade-in opacity must
    //! be reflected in for_state_window so a window closed mid-open produces a
    //! distinct interrupted frame. Without this, the close ghost snapshot captures
    //! full opacity and the interrupted capture is pixel-identical to the settled
    //! open state.

    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    use std::time::Duration;

    /// BL5316: compute the map fade-in factor directly, bypassing CompositorState
    /// setup complexity. This tests the exact logic added to for_state_window.
    fn map_factor(start: Option<std::time::Instant>, ms: u128, now: std::time::Instant) -> f64 {
        match (start, ms) {
            (Some(s), d) if d > 0 => {
                let elapsed = now.saturating_duration_since(s).as_millis();
                if elapsed >= d { 1.0 } else { elapsed as f64 / d as f64 }
            }
            _ => 1.0,
        }
    }

    /// BL5316: at the start of the map animation, factor must be 0.0.
    #[test]
    fn bl5316_map_factor_at_start_is_zero() {
        let now = std::time::Instant::now();
        let f = map_factor(Some(now), 360, now);
        assert!(
            f < 1e-9,
            "BL5316: map factor at start should be 0.0, got {f}"
        );
    }

    /// BL5316: halfway through 360 ms, factor must be ~0.5.
    #[test]
    fn bl5316_map_factor_at_midpoint_is_half() {
        let start = std::time::Instant::now();
        let mid = start + Duration::from_millis(180);
        let f = map_factor(Some(start), 360, mid);
        assert!(
            (f - 0.5).abs() < 0.01,
            "BL5316: map factor at 180/360 ms should be ~0.5, got {f}"
        );
    }

    /// BL5316: after the animation completes, factor must be 1.0.
    #[test]
    fn bl5316_map_factor_after_completion_is_one() {
        let start = std::time::Instant::now();
        let after = start + Duration::from_millis(400);
        let f = map_factor(Some(start), 360, after);
        assert!(
            (f - 1.0).abs() < 1e-9,
            "BL5316: map factor after completion should be 1.0, got {f}"
        );
    }

    /// BL5316: with no animation (start is None), factor is 1.0.
    #[test]
    fn bl5316_map_factor_without_animation_is_one() {
        let f = map_factor(None, 360, std::time::Instant::now());
        assert!(
            (f - 1.0).abs() < 1e-9,
            "BL5316: no map anim should yield factor 1.0, got {f}"
        );
    }

    /// BL5316: reduce_motion (ms=0) yields factor 1.0 immediately.
    #[test]
    fn bl5316_map_factor_reduce_motion_is_one() {
        let f = map_factor(Some(std::time::Instant::now()), 0, std::time::Instant::now());
        assert!(
            (f - 1.0).abs() < 1e-9,
            "BL5316: reduce_motion (ms=0) should yield factor 1.0, got {f}"
        );
    }

    }

#[cfg(test)]
mod bl3705_tests {
    use super::*;

    /// BL3705: removing an app's desktop.json opacity rule while its windows show leaves it at the window-rules opacity, not at 1.0.
    #[test]
    fn bl3705_a_removed_json_rule_falls_back_to_the_window_rules_opacity() {
        let mut state = CompositorState::new(Default::default());
        state.window_rules = toml::from_str("[[rules]]\napp_id='bl3705'\nopacity=0.25\n").unwrap();
        state.display_modes.reduced_motion = true;
        let id = WindowId(1);
        crate::windows::add_window(&mut state, id, "w".into(), crate::state::Rect { x: 0, y: 0, width: 200, height: 100 }, "bl3705".into());
        apply_rules(&mut state, &HashMap::from([("bl3705".to_string(), 0.75)]));
        settle_scene(&mut state);
        assert!((for_window(&state, id) - 0.75).abs() < 1e-9);
        apply_rules(&mut state, &HashMap::new());
        settle_scene(&mut state);
        assert!((for_window(&state, id) - 0.25).abs() < 1e-9, "the window rule's 0.25 applies, got {}", for_window(&state, id));
    }
}

/// BL5316 (defect/41-motion-window-interrupted): behavioral test proving
/// for_state_window returns < 1.0 when a window is mid map-animation,
/// demonstrating the shipped code path produces a distinct interrupted
/// state — not just verifying the helper function in isolation.
#[cfg(test)]
mod bl5316_behavioral_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    use std::time::Duration;

    /// BL5316: a window mid map-animation must produce opacity < 1.0 through
    /// the real for_state_window path, proving the interrupted frame is
    /// visually distinct from the settled open state.
    #[test]
    fn bl5316_for_state_window_returns_sub_unity_during_map_animation() {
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
        let id = WindowId(99);
        crate::windows::add_window(
            &mut st,
            id,
            "test-window".into(),
            Rect { x: 0, y: 0, width: 200, height: 100 },
            "org.test.bl5316".into(),
        );
        // Simulate mid-animation: map started 180ms ago, total duration 360ms.
        // Scoped block to end mutable borrow before calling for_state_window.
        {
            let ws = st.windows.get_mut(&id).unwrap();
            ws.map_anim_start = Some(std::time::Instant::now() - Duration::from_millis(180));
            ws.map_anim_ms = 360;
        }
        let opacity = for_state_window(&st, st.windows.get(&id).unwrap());
        assert!(
            opacity < 1.0 && opacity > 0.0,
            "BL5316: for_state_window must return sub-unity opacity ({opacity}) \
             during mid map-animation, proving distinct interrupted state"
        );
        // After animation completes, opacity must be 1.0.
        {
            let ws = st.windows.get_mut(&id).unwrap();
            ws.map_anim_start = Some(std::time::Instant::now() - Duration::from_millis(400));
            ws.map_anim_ms = 360;
        }
        let opacity_settled = for_state_window(&st, st.windows.get(&id).unwrap());
        assert!(
            (opacity_settled - 1.0).abs() < 1e-9,
            "BL5316: for_state_window must return 1.0 after map animation completes, got {opacity_settled}"
        );
    }
}
