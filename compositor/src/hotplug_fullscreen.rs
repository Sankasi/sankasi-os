//! BL3238: an output unplugged while a window is fullscreen on it. The compositor must not crash or leave the window orphaned: a fullscreen
//! window on the lost output migrates to an output that remains (the new primary when the primary itself went), keeping its fullscreen state at
//! the new output's size, with a crossfade of the fast token (140 ms, look-and-feel section 9: Reduce motion cuts). If no output can take it, it
//! leaves fullscreen cleanly instead. The migration is recorded so the renderer can blend the old frame into the new over 140 ms.
//! Needs real hardware: the DRM backend losing its primary scan-out connector (the model here promotes the survivor; the kernel side, atomic
//! commit on the new CRTC, is exercised only on a machine with two displays).
use crate::state::{CompositorState, WindowId};
use std::time::{Duration, Instant};

/// The migration crossfade: the fast token.
pub const MIGRATION_MS: u64 = 140;

#[derive(Clone, Debug, PartialEq)]
pub struct Migration {
    pub window: WindowId,
    pub from: String,
    pub to: String,
    pub started: Instant,
    /// false: no output could take it and it left fullscreen
    pub stayed_fullscreen: bool,
}

/// How far the crossfade is at `now` (0..1, the standard ease); Reduce motion is a cut.
pub fn progress(m: &Migration, now: Instant, reduced: bool) -> f32 {
    if reduced {
        return 1.0;
    }
    let t = now.saturating_duration_since(m.started).as_secs_f64() * 1000.0 / MIGRATION_MS as f64;
    crate::windows::motion::standard(t.clamp(0.0, 1.0)) as f32
}

pub fn done(m: &Migration, now: Instant, reduced: bool) -> bool {
    reduced || now.saturating_duration_since(m.started) >= Duration::from_millis(MIGRATION_MS)
}

/// The windows that are fullscreen on output `name`, in window-id order.
pub fn fullscreen_on(state: &CompositorState, name: &str) -> Vec<WindowId> {
    let Some(idx) = state.outputs.iter().position(|o| o.config.name == name) else { return vec![] };
    let mut v: Vec<WindowId> = state.windows.iter().filter(|(id, w)| w.fullscreen && crate::windows::output_for_window(state, **id) == idx).map(|(id, _)| *id).collect();
    v.sort_by_key(|w| w.0);
    v
}

/// Before output `name` goes: the fullscreen windows on it, and the output that will carry them (None when it is the only one).
pub fn survivor(state: &CompositorState, name: &str) -> Option<String> {
    let gone_primary = state.outputs.iter().any(|o| o.config.name == name && o.primary);
    // the output the desktop treats as its primary, else the first other one
    let others: Vec<&crate::state::OutputInfo> = state.outputs.iter().filter(|o| o.active && o.config.name != name).collect();
    if gone_primary {
        others.first().map(|o| o.config.name.clone())
    } else {
        state.outputs.get(state.desktop_primary_index()).filter(|o| o.config.name != name && o.active).map(|o| o.config.name.clone()).or_else(|| others.first().map(|o| o.config.name.clone()))
    }
}

/// Make `survivor` the primary because the primary `name` is going. True when the primary changed.
pub fn promote(state: &mut CompositorState, name: &str, survivor: &str) -> bool {
    let Some(old) = state.outputs.iter().position(|o| o.config.name == name && o.primary) else { return false };
    let Some(new) = state.outputs.iter().position(|o| o.config.name == survivor && o.active) else { return false };
    state.outputs[old].primary = false;
    state.outputs[new].primary = true;
    state.output = state.outputs[new].config.clone();
    if state.desktop_primary.as_deref() == Some(name) {
        state.desktop_primary = Some(survivor.to_string());
    }
    true
}

/// After the output went: record what became of each fullscreen window (it follows its output, or leaves fullscreen when nothing is left to
/// carry it).
pub fn settle(state: &mut CompositorState, before: &[WindowId], from: &str, to: Option<&str>, now: Instant) -> Vec<Migration> {
    let mut out = vec![];
    for &id in before {
        if !state.windows.contains_key(&id) {
            continue;
        }
        let still = state.windows.get(&id).is_some_and(|w| w.fullscreen);
        let mut stayed = still && to.is_some();
        if to.is_none() && still {
            let _ = crate::windows::set_fullscreen(state, id, false);
            stayed = false;
        }
        out.push(Migration { window: id, from: from.to_string(), to: to.unwrap_or("").to_string(), started: now, stayed_fullscreen: stayed });
    }
    state.fullscreen_migrations.extend(out.iter().cloned());
    out
}

/// Drop the finished migrations (the renderer calls this each frame).
pub fn prune(state: &mut CompositorState, now: Instant, reduced: bool) {
    state.fullscreen_migrations.retain(|m| !done(m, now, reduced));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{OutputConfig, Rect};

    fn two_outputs() -> CompositorState {
        let mut s = CompositorState::new(OutputConfig { name: "DP-1".into(), physical_size: (1920, 1080), ..Default::default() });
        s.register_secondary_output(OutputConfig { name: "HDMI-A-1".into(), physical_size: (1280, 720), ..Default::default() }, (1920, 0));
        s
    }

    fn fullscreen_window(s: &mut CompositorState, id: u64, on: &str) {
        let idx = s.outputs.iter().position(|o| o.config.name == on).unwrap();
        let o = &s.outputs[idx];
        let (w, h) = o.config.logical_size();
        crate::windows::add_window(s, WindowId(id), "Video".into(), Rect { x: o.position.0 + 100, y: o.position.1 + 100, width: 400, height: 300 }, "video".into());
        crate::windows::set_fullscreen(s, WindowId(id), true).unwrap();
        assert_eq!(s.windows[&WindowId(id)].geometry.width, w, "fullscreen fills its output");
        let _ = h;
    }

    #[test]
    fn the_migration_crossfade_is_the_fast_token_with_a_cut_under_reduced_motion() {
        let t = Instant::now();
        let m = Migration { window: WindowId(1), from: "a".into(), to: "b".into(), started: t, stayed_fullscreen: true };
        assert_eq!(progress(&m, t, false), 0.0);
        let mid = progress(&m, t + Duration::from_millis(70), false);
        assert!(mid > 0.5 && mid < 1.0, "the standard ease is past half at half the time: {mid}");
        assert!((progress(&m, t + Duration::from_millis(140), false) - 1.0).abs() < 1e-6);
        assert!(done(&m, t + Duration::from_millis(140), false) && !done(&m, t + Duration::from_millis(100), false));
        assert_eq!(progress(&m, t, true), 1.0);
        assert!(done(&m, t, true));
    }

    #[test]
    fn a_fullscreen_window_on_an_unplugged_secondary_moves_to_the_primary_and_stays_fullscreen() {
        let mut s = two_outputs();
        fullscreen_window(&mut s, 7, "HDMI-A-1");
        let before = fullscreen_on(&s, "HDMI-A-1");
        assert_eq!(before, vec![WindowId(7)]);
        let to = survivor(&s, "HDMI-A-1");
        assert_eq!(to.as_deref(), Some("DP-1"));
        s.remove_output_by_name("HDMI-A-1");
        let now = Instant::now();
        let m = settle(&mut s, &before, "HDMI-A-1", to.as_deref(), now);
        assert_eq!(m.len(), 1);
        assert!(m[0].stayed_fullscreen);
        let w = &s.windows[&WindowId(7)];
        assert!(w.fullscreen, "still fullscreen");
        assert_eq!((w.geometry.x, w.geometry.width), (0, 1920), "on the remaining output, at its size: {:?}", w.geometry);
        assert_eq!(s.fullscreen_migrations.len(), 1);
        prune(&mut s, now + Duration::from_millis(200), false);
        assert!(s.fullscreen_migrations.is_empty(), "the crossfade ended after 140 ms");
    }

    #[test]
    fn unplugging_the_primary_promotes_the_survivor_and_the_video_carries_on_there() {
        let mut s = two_outputs();
        fullscreen_window(&mut s, 3, "DP-1");
        let before = fullscreen_on(&s, "DP-1");
        let to = survivor(&s, "DP-1");
        assert_eq!(to.as_deref(), Some("HDMI-A-1"));
        assert!(promote(&mut s, "DP-1", to.as_deref().unwrap()));
        assert_eq!(s.output.name, "HDMI-A-1");
        s.remove_output_by_name("DP-1");
        let m = settle(&mut s, &before, "DP-1", to.as_deref(), Instant::now());
        assert!(m[0].stayed_fullscreen);
        assert_eq!(s.outputs.len(), 1);
        assert!(s.outputs[0].primary && s.outputs[0].config.name == "HDMI-A-1");
        let w = &s.windows[&WindowId(3)];
        assert!(w.fullscreen);
        let (lw, lh) = s.outputs[0].config.logical_size();
        assert_eq!((w.geometry.width, w.geometry.height), (lw, lh), "fills the remaining output: {:?}", w.geometry);
        // nothing is left outside the one output: no orphan
        assert!(w.geometry.x >= s.outputs[0].position.0 && w.geometry.x < s.outputs[0].position.0 + lw as i32, "{:?} vs {:?}", w.geometry, s.outputs[0].position);
    }

    #[test]
    fn with_nothing_left_to_carry_it_the_window_leaves_fullscreen_cleanly() {
        let mut s = two_outputs();
        fullscreen_window(&mut s, 5, "HDMI-A-1");
        let before = fullscreen_on(&s, "HDMI-A-1");
        // no survivor (as if the other output were gone too): it leaves fullscreen
        let m = settle(&mut s, &before, "HDMI-A-1", None, Instant::now());
        assert!(!m[0].stayed_fullscreen);
        assert!(!s.windows[&WindowId(5)].fullscreen);
    }

    #[test]
    fn a_lone_output_has_no_survivor() {
        let s = CompositorState::new(OutputConfig { name: "DP-1".into(), physical_size: (1920, 1080), ..Default::default() });
        assert_eq!(survivor(&s, "DP-1"), None);
    }
}
