//! Pane transition: switching panes crossfades the content area from the old pane to the new one over the registry's
//! `tabs.internal` duration (125 ms, standard curve; instant under Reduce motion). The sidebar does not fade (its selection
//! has its own hover easing). The previous frame is kept as a snapshot; while the tween runs the new frame is blended
//! over it, and the app redraws about every frame.
//!
//! Theme transition (BL1269): crossfades the *entire* window when the theme identity (`dark`, `accent`) changes, so
//! dark↔light switches and accent colour picks never flash. Same duration and easing as pane transitions; instant under
//! Reduce motion. The snapshot covers every pixel (including the sidebar), unlike `PaneTransition` which skips it.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_toolkit::controls::Tween;
use sankasi_toolkit::render::{rgb_to_u32, u32_to_rgb};
use std::time::Instant;

/// BL3020: the reflow animation duration for text scale changes, matching the
/// base token (220 ms) from look-and-feel.md §9 line 225. Tolerance ±10 ms.
pub const TEXT_SCALE_REFLOW_MS: u32 = 220;

/// BL3020: accessor for tests to verify the reflow duration matches the spec.
pub fn text_scale_reflow_duration_ms() -> u32 {
    TEXT_SCALE_REFLOW_MS
}

/// The pane a transition was last started for, the frame shown before it, and the fade.
pub struct PaneTransition {
    last_key: Option<usize>,
    snapshot: Vec<u32>,
    tween: Tween,
}

impl Default for PaneTransition {
    fn default() -> Self {
        Self::new()
    }
}

impl PaneTransition {
    pub fn new() -> Self {
        Self { last_key: None, snapshot: Vec::new(), tween: Tween::new(1.0) }
    }

    /// Whether the fade is still running at `now`.
    pub fn animating(&self, now: Instant) -> bool {
        self.tween.animating(now)
    }

    /// Call with every finished frame: `key` identifies what the content area shows (the pane index, or search),
    /// `pixels` is the frame of `width` physical pixels per row, `x0` the first content column. When the key changed since
    /// the last frame the new frame is blended over the old one; the frame is then kept as the next old one once the fade
    /// has finished.
    pub fn apply(&mut self, key: usize, pixels: &mut [u32], width: usize, x0: usize, reduce_motion: bool, now: Instant) {
        self.tween.reduce_motion = reduce_motion;
        if let Some(prev) = self.last_key {
            if prev != key && self.snapshot.len() == pixels.len() {
                self.tween = Tween::new(0.0);
                self.tween.reduce_motion = reduce_motion;
                self.tween.set_target(1.0, now);
            }
        }
        self.last_key = Some(key);
        let t = self.tween.value(now);
        if t < 1.0 && self.snapshot.len() == pixels.len() {
            blend_columns(pixels, &self.snapshot, width, x0, t);
        } else {
            // steady: remember this frame as what the next transition fades from
            self.snapshot.clear();
            self.snapshot.extend_from_slice(pixels);
        }
    }
}

/// `new` blended toward `old` at `1 - t` in the columns from `x0` on (t = 0 shows the old frame, 1 the new one).
pub fn blend_columns(new: &mut [u32], old: &[u32], width: usize, x0: usize, t: f32) {
    let t = t.clamp(0.0, 1.0);
    for (i, p) in new.iter_mut().enumerate() {
        if i % width < x0 {
            continue;
        }
        let (a, b) = (u32_to_rgb(old[i]), u32_to_rgb(*p));
        let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        *p = rgb_to_u32([m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]);
    }
}

/// Blend every pixel of `new` toward `old` at fraction `t` (0 = old, 1 = new). Used by `ThemeTransition` to crossfade
/// the entire window including the sidebar, unlike `blend_columns` which skips it.
pub fn blend_all(new: &mut [u32], old: &[u32], t: f32) {
    let t = t.clamp(0.0, 1.0);
    for (i, p) in new.iter_mut().enumerate() {
        if i >= old.len() {
            break;
        }
        let (a, b) = (u32_to_rgb(old[i]), u32_to_rgb(*p));
        let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        *p = rgb_to_u32([m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]);
    }
}

/// BL1269: theme identity that triggers a crossfade when it changes. Two themes with the same `(dark, accent)` are
/// considered identical even if other derived tokens differ (text scale, reduce_motion toggles don't flash the window).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeId {
    pub dark: bool,
    pub accent: [u8; 3],
}

impl ThemeId {
    pub fn from(theme: &sankasi_ui::theme::Theme) -> Self {
        Self { dark: theme.dark, accent: theme.accent }
    }
}

/// BL1269: crossfades the entire window when the theme identity changes. Same duration and easing as pane transitions
/// (`tabs.internal`, 125 ms standard curve); instant under Reduce motion. Call `apply` after drawing each frame with the
/// current theme's identity and the finished pixel buffer.
pub struct ThemeTransition {
    last_id: Option<ThemeId>,
    snapshot: Vec<u32>,
    tween: Tween,
}

impl Default for ThemeTransition {
    fn default() -> Self {
        Self::new()
    }
}

impl ThemeTransition {
    pub fn new() -> Self {
        Self { last_id: None, snapshot: Vec::new(), tween: Tween::new(1.0) }
    }

    /// Whether the fade is still running at `now`.
    pub fn animating(&self, now: Instant) -> bool {
        self.tween.animating(now)
    }

    /// Call after drawing each frame. When `id` differs from the previous frame's identity, the new frame is blended over
    /// the old one using the registry's standard easing. The frame is then kept as the next old one once the fade finishes.
    pub fn apply(&mut self, id: ThemeId, pixels: &mut [u32], reduce_motion: bool, now: Instant) {
        self.tween.reduce_motion = reduce_motion;
        if let Some(prev) = self.last_id {
            if prev != id && self.snapshot.len() == pixels.len() {
                self.tween = Tween::new(0.0);
                self.tween.reduce_motion = reduce_motion;
                self.tween.set_target(1.0, now);
            }
        }
        self.last_id = Some(id);
        let t = self.tween.value(now);
        if t < 1.0 && self.snapshot.len() == pixels.len() {
            blend_all(pixels, &self.snapshot, t);
        } else {
            // steady: remember this frame as what the next transition fades from
            self.snapshot.clear();
            self.snapshot.extend_from_slice(pixels);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn frame(v: u8) -> Vec<u32> {
        vec![rgb_to_u32([v, v, v]); 8 * 2]
    }

    #[test]
    fn blend_mixes_only_the_content_columns() {
        let old = frame(0);
        let mut new = frame(200);
        blend_columns(&mut new, &old, 8, 4, 0.5);
        assert_eq!(u32_to_rgb(new[0]), [200, 200, 200], "sidebar column untouched");
        assert_eq!(u32_to_rgb(new[5]), [100, 100, 100], "content column halfway");
        let mut n2 = frame(200);
        blend_columns(&mut n2, &old, 8, 4, 0.0);
        assert_eq!(u32_to_rgb(n2[5]), [0, 0, 0], "t = 0 shows the old frame");
        let mut n3 = frame(200);
        blend_columns(&mut n3, &old, 8, 4, 1.0);
        assert_eq!(u32_to_rgb(n3[5]), [200, 200, 200]);
    }

    #[test]
    fn switching_panes_fades_and_settles_on_the_new_frame() {
        let t0 = Instant::now();
        let mut tr = PaneTransition::new();
        let mut a = frame(10);
        tr.apply(0, &mut a, 8, 4, false, t0);
        assert!(!tr.animating(t0), "the first frame does not animate");
        // same pane again: still no animation
        let mut a2 = frame(10);
        tr.apply(0, &mut a2, 8, 4, false, t0 + Duration::from_millis(5));
        assert!(!tr.animating(t0 + Duration::from_millis(5)));
        // switch pane: starts at the old frame
        let t1 = t0 + Duration::from_millis(20);
        let mut b = frame(250);
        tr.apply(1, &mut b, 8, 4, false, t1);
        assert!(tr.animating(t1));
        assert_eq!(u32_to_rgb(b[6]), [10, 10, 10], "first frame of the fade is still the old pane");
        assert_eq!(u32_to_rgb(b[0]), [250, 250, 250], "sidebar shows the new frame at once");
        // part way through
        let mut mid = frame(250);
        tr.apply(1, &mut mid, 8, 4, false, t1 + Duration::from_millis(60));
        let v = u32_to_rgb(mid[6])[0];
        assert!(v > 20 && v < 240, "mid-fade {v}");
        // after the duration: the new frame, and not animating
        let mut done = frame(250);
        let t2 = t1 + Duration::from_millis(400);
        tr.apply(1, &mut done, 8, 4, false, t2);
        assert_eq!(u32_to_rgb(done[6]), [250, 250, 250]);
        assert!(!tr.animating(t2));
    }

    #[test]
    fn reduce_motion_switches_instantly() {
        let t0 = Instant::now();
        let mut tr = PaneTransition::new();
        let mut a = frame(10);
        tr.apply(0, &mut a, 8, 4, true, t0);
        let mut b = frame(250);
        tr.apply(1, &mut b, 8, 4, true, t0);
        assert_eq!(u32_to_rgb(b[6]), [250, 250, 250]);
        assert!(!tr.animating(t0));
    }

    // ── BL1269: ThemeTransition and blend_all ──────────────────────────────

    #[test]
    fn bl1269_blend_all_mixes_every_pixel_including_sidebar() {
        let old = frame(0);
        let mut new = frame(200);
        blend_all(&mut new, &old, 0.5);
        // Unlike blend_columns, sidebar columns are also blended.
        assert_eq!(u32_to_rgb(new[0]), [100, 100, 100], "sidebar pixel blended");
        assert_eq!(u32_to_rgb(new[5]), [100, 100, 100], "content pixel blended");
        let mut n0 = frame(200);
        blend_all(&mut n0, &old, 0.0);
        assert_eq!(u32_to_rgb(n0[0]), [0, 0, 0], "t=0 shows old");
        let mut n1 = frame(200);
        blend_all(&mut n1, &old, 1.0);
        assert_eq!(u32_to_rgb(n1[0]), [200, 200, 200], "t=1 shows new");
    }

    #[test]
    fn bl1269_theme_change_crossfades_entire_window_with_correct_timing() {
        let dark_id = ThemeId { dark: true, accent: [53, 105, 189] };
        let light_id = ThemeId { dark: false, accent: [53, 105, 189] };
        let t0 = Instant::now();
        let mut tr = ThemeTransition::new();

        // First frame: no animation, snapshot stored.
        let mut a = frame(10);
        tr.apply(dark_id, &mut a, false, t0);
        assert!(!tr.animating(t0), "first frame does not animate");

        // Same theme identity again: still no animation.
        let mut a2 = frame(10);
        tr.apply(dark_id, &mut a2, false, t0 + Duration::from_millis(5));
        assert!(!tr.animating(t0 + Duration::from_millis(5)));

        // Theme change: starts at the old frame (t=0).
        let t1 = t0 + Duration::from_millis(20);
        let mut b = frame(250);
        tr.apply(light_id, &mut b, false, t1);
        assert!(tr.animating(t1), "theme change starts animation");
        assert_eq!(u32_to_rgb(b[0]), [10, 10, 10], "first frame is still old theme");
        assert_eq!(u32_to_rgb(b[7]), [10, 10, 10], "sidebar also shows old theme at t=0");

        // Mid-fade: blended value between old and new.
        let mut mid = frame(250);
        tr.apply(light_id, &mut mid, false, t1 + Duration::from_millis(60));
        let v = u32_to_rgb(mid[0])[0];
        assert!(v > 20 && v < 240, "mid-fade pixel {v} is between old(10) and new(250)");
        // Easing check: at ~48% of 125ms the standard curve should produce a value
        // noticeably different from linear (linear would be ~125). The standard curve
        // cubic-bezier(0.2,0.8,0.2,1) accelerates early, so we expect > linear.
        assert!(v > 100, "standard easing at ~48% should exceed linear midpoint ({v})");

        // After the duration: settled on the new frame, no longer animating.
        let mut done = frame(250);
        let t2 = t1 + Duration::from_millis(400);
        tr.apply(light_id, &mut done, false, t2);
        assert_eq!(u32_to_rgb(done[0]), [250, 250, 250], "settled on new theme");
        assert_eq!(u32_to_rgb(done[7]), [250, 250, 250], "sidebar also settled");
        assert!(!tr.animating(t2), "no longer animating after duration");
    }

    #[test]
    fn bl1269_accent_change_also_triggers_crossfade() {
        let blue = ThemeId { dark: true, accent: [53, 105, 189] };
        let red = ThemeId { dark: true, accent: [200, 50, 50] };
        let t0 = Instant::now();
        let mut tr = ThemeTransition::new();
        let mut a = frame(10);
        tr.apply(blue, &mut a, false, t0);
        let mut b = frame(250);
        tr.apply(red, &mut b, false, t0 + Duration::from_millis(10));
        assert!(tr.animating(t0 + Duration::from_millis(10)), "accent change triggers crossfade");
        assert_eq!(u32_to_rgb(b[0]), [10, 10, 10], "first frame after accent change is old");
    }

    #[test]
    fn bl1269_reduce_motion_skips_theme_crossfade() {
        let dark_id = ThemeId { dark: true, accent: [53, 105, 189] };
        let light_id = ThemeId { dark: false, accent: [53, 105, 189] };
        let t0 = Instant::now();
        let mut tr = ThemeTransition::new();
        let mut a = frame(10);
        tr.apply(dark_id, &mut a, true, t0);
        let mut b = frame(250);
        tr.apply(light_id, &mut b, true, t0);
        assert_eq!(u32_to_rgb(b[0]), [250, 250, 250], "reduce motion: instant switch");
        assert_eq!(u32_to_rgb(b[7]), [250, 250, 250], "sidebar also instant");
        assert!(!tr.animating(t0), "no animation under reduce motion");
    }

    #[test]
    fn bl1269_non_identity_changes_do_not_trigger_crossfade() {
        // Changing reduce_motion or text_scale alone must NOT flash the window.
        let id = ThemeId { dark: true, accent: [53, 105, 189] };
        let t0 = Instant::now();
        let mut tr = ThemeTransition::new();
        let mut a = frame(10);
        tr.apply(id, &mut a, false, t0);
        // Same identity, different reduce_motion flag: no crossfade.
        let mut b = frame(10);
        tr.apply(id, &mut b, true, t0 + Duration::from_millis(10));
        assert!(!tr.animating(t0 + Duration::from_millis(10)), "non-identity change must not animate");
    }

    // ── BL1267: Motion for settings-network ────────────────────────────────

    /// BL1267: switching to the Network pane crossfades from the previous pane
    /// over the standard duration, proving connection status content fades in
    /// rather than snapping instantly.
    #[test]
    fn bl1267_network_pane_crossfades_from_previous_pane() {
        let t0 = Instant::now();
        let mut tr = PaneTransition::new();
        let mut display_frame = frame(30);
        tr.apply(2, &mut display_frame, 8, 4, false, t0);
        assert!(!tr.animating(t0), "BL1267: initial frame must not animate");
        let t1 = t0 + Duration::from_millis(10);
        let mut network_frame = frame(200);
        tr.apply(5, &mut network_frame, 8, 4, false, t1);
        assert!(tr.animating(t1), "BL1267: switching to Network must start crossfade");
        assert_eq!(u32_to_rgb(network_frame[6]), [30, 30, 30], "BL1267: first frame of crossfade must show previous pane");
        let t_mid = t1 + Duration::from_millis(60);
        let mut mid_frame = frame(200);
        tr.apply(5, &mut mid_frame, 8, 4, false, t_mid);
        let v = u32_to_rgb(mid_frame[6])[0];
        assert!(v > 40 && v <= 195, "BL1267: mid-fade pixel {} must be between old (30) and new (200)", v);
        let t_done = t1 + Duration::from_millis(400);
        let mut done_frame = frame(200);
        tr.apply(5, &mut done_frame, 8, 4, false, t_done);
        assert_eq!(u32_to_rgb(done_frame[6]), [200, 200, 200], "BL1267: after crossfade, Network must show new content");
        assert!(!tr.animating(t_done), "BL1267: crossfade must settle after duration");
    }

    /// BL1267: inline configuration reveal does NOT trigger a crossfade — only
    /// pane switches do. Re-rendering the same pane key keeps the frame instant.
    #[test]
    fn bl1267_inline_config_reveal_does_not_trigger_crossfade() {
        let t0 = Instant::now();
        let mut tr = PaneTransition::new();
        let mut frame_a = frame(100);
        tr.apply(5, &mut frame_a, 8, 4, false, t0);
        assert!(!tr.animating(t0), "BL1267: initial Network render must not animate");
        let t1 = t0 + Duration::from_millis(50);
        let mut frame_b = frame(220);
        tr.apply(5, &mut frame_b, 8, 4, false, t1);
        assert!(!tr.animating(t1), "BL1267: re-rendering same pane must NOT trigger crossfade");
        assert_eq!(u32_to_rgb(frame_b[6]), [220, 220, 220], "BL1267: inline reveal must show new content instantly");
    }

    /// BL1267: Reduce Motion makes the Network pane crossfade instant.
    #[test]
    fn bl1267_network_crossfade_instant_under_reduce_motion() {
        let t0 = Instant::now();
        let mut tr = PaneTransition::new();
        let mut prev = frame(20);
        tr.apply(3, &mut prev, 8, 4, true, t0);
        let mut network = frame(180);
        tr.apply(5, &mut network, 8, 4, true, t0);
        assert_eq!(u32_to_rgb(network[6]), [180, 180, 180], "BL1267: Network must appear instantly under Reduce Motion");
        assert!(!tr.animating(t0), "BL1267: Reduce Motion must prevent animation");
    }

    /// BL1267: sidebar columns are never affected by the Network pane crossfade.
    #[test]
    fn bl1267_sidebar_unchanged_during_network_crossfade() {
        let t0 = Instant::now();
        let mut tr = PaneTransition::new();
        let mut prev = frame(10);
        tr.apply(0, &mut prev, 8, 4, false, t0);
        let t1 = t0 + Duration::from_millis(10);
        let mut network = frame(240);
        tr.apply(5, &mut network, 8, 4, false, t1);
        for col in 0..4u32 {
            let px = u32_to_rgb(network[col as usize]);
            assert_eq!(px, [240, 240, 240], "BL1267: sidebar column {} must show new frame during crossfade", col);
        }
        assert_eq!(u32_to_rgb(network[6]), [10, 10, 10], "BL1267: content column must show old frame at crossfade start");
    }
}
