//! Hover/focus transitions and the glass chrome helpers shared by the native apps.
//!
//! **Motion** comes from the platform registry: the `shell.hover` event (140 ms, `standard` curve; under reduced
//! motion it is instant). No duration or curve is written here.
//!
//! **Glass chrome**: a client buffer cannot be frosted by the compositor (only layer surfaces are), so app sidebars
//! get the same material cues the top bar has: a soft top-to-bottom tint, and a hairline edge at 40 % opacity
//! (look-and-feel §1: "bottom edge: 1 px hairline using `border` at 40 % opacity").

use crate::render::Renderer;
use std::time::{Duration, Instant};

/// Corner radii from look-and-feel.md: `md` for tabs, sidebar items and controls, `sm` for small chips.
pub const RADIUS_LG: u32 = 14;
pub const RADIUS_MD: u32 = 10;
pub const RADIUS_SM: u32 = 6;

/// Linear mix of two colours: `t` = 0 gives `a`, 1 gives `b`.
pub fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

/// The hover event's duration and curve from the motion registry (reduced motion: no animation).
fn hover_plan() -> (f64, sankasi_motion::Curve) {
    event_plan("shell.hover")
}

/// A registry event's duration and curve (normal motion); reduced motion is handled by the caller.
pub(crate) fn event_plan(event: &str) -> (f64, sankasi_motion::Curve) {
    let p = sankasi_motion::plan(event, &sankasi_motion::Settings::with_os_reduce(false));
    (p.duration_ms, p.curve)
}

/// Eased hover level of one row/tab/item over time: the element under the pointer rises to 1 and the one left falls
/// back to 0, each over the registry's hover duration, interruptibly (a quick pass never jumps).
#[derive(Debug, Clone)]
pub struct HoverAnim {
    /// (index, level when it started, started at): the element the pointer is on now
    target: Option<(usize, f32, Instant)>,
    /// Every row still falling: crossing another row must not discard a visible fade.
    leaving: std::collections::HashMap<usize, (f32, Instant)>,
    /// Reduce motion: the level jumps to its end value at once
    instant: bool,
    /// The registry event whose duration and curve drive the level (`shell.hover` unless set with `with_event`).
    event: &'static str,
}

impl Default for HoverAnim {
    fn default() -> Self {
        Self::new()
    }
}

impl HoverAnim {
    pub fn new() -> Self {
        Self { target: None, leaving: Default::default(), instant: false, event: "shell.hover" }
    }

    /// BL1620: drive this level from another registry event (e.g. `file.select`).
    pub fn with_event(mut self, event: &'static str) -> Self {
        self.event = event;
        self
    }

    fn progress(&self, from: f32, to: f32, started: Instant, now: Instant) -> f32 {
        let (ms, curve) = event_plan(self.event);
        if ms <= 0.0 || self.instant {
            return to;
        }
        let u = now.saturating_duration_since(started).as_secs_f64() / (ms / 1000.0);
        from + (to - from) * curve.eval(u.clamp(0.0, 1.0)) as f32
    }

    /// Follow the Reduce motion setting (`Theme::reduce_motion`): on, hover changes are instant.
    pub fn set_reduce_motion(&mut self, on: bool) {
        self.instant = on;
        if on {
            self.leaving.clear();
            if let Some((_, from, _)) = &mut self.target { *from = 1.0; }
        }
    }

    /// The hover level (0..1) of element `i` at `now`.
    pub fn level(&self, i: usize, now: Instant) -> f32 {
        let mut l = 0.0f32;
        if let Some((j, from, t0)) = self.target {
            if j == i {
                l = l.max(self.progress(from, 1.0, t0, now));
            }
        }
        if let Some(&(from, t0)) = self.leaving.get(&i) {
            l = l.max(self.progress(from, 0.0, t0, now));
        }
        l
    }

    /// The pointer is now over element `new` (or over none). Returns true if that changed anything.
    pub fn set(&mut self, new: Option<usize>, now: Instant) -> bool {
        let cur = self.target.map(|t| t.0);
        if cur == new {
            return false;
        }
        let duration = Duration::from_secs_f64(event_plan(self.event).0 / 1000.0);
        self.leaving.retain(|_, (from, t)| *from > 0.0 && now.saturating_duration_since(*t) < duration);
        if let Some((j, from, t0)) = self.target.take() {
            let level = self.progress(from, 1.0, t0, now);
            self.leaving.insert(j, (level, now));
        }
        if let Some(i) = new {
            let start = self.leaving.remove(&i)
                .map(|(from, at)| self.progress(from, 0.0, at, now)).unwrap_or(0.0);
            self.target = Some((i, if self.instant { 1.0 } else { start }, now));
        }
        if self.instant { self.leaving.clear(); }
        true
    }

    /// Whether anything is still moving at `now` (the caller keeps redrawing, about every frame, until it is not).
    pub fn animating(&self, now: Instant) -> bool {
        if self.instant {
            return false;
        }
        let (ms, _) = event_plan(self.event);
        let d = Duration::from_secs_f64(ms / 1000.0);
        self.target.is_some_and(|(_, from, t)| from < 1.0 && now.saturating_duration_since(t) < d)
            || self.leaving.values().any(|(from, t)| *from > 0.0 && now.saturating_duration_since(*t) < d)
    }

    /// The element under the pointer, if any.
    pub fn hovered(&self) -> Option<usize> {
        self.target.map(|t| t.0)
    }
}

/// Fill a rectangle with a vertical gradient from `top` to `bottom`.
pub fn fill_vertical_gradient(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, top: [u8; 3], bottom: [u8; 3]) {
    for row in 0..h {
        let t = if h > 1 { row as f32 / (h - 1) as f32 } else { 0.0 };
        buf.fill_rect(x, y + row as i32, w, 1, mix(top, bottom, t));
    }
}

/// Paint `c` over an existing rectangle at `alpha` (read back what is there and mix).
pub fn blend_rect(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, c: [u8; 3], alpha: f32) {
    let (x0, y0) = (buf.px(x), buf.px(y));
    let (x, y, w, h) = (x0, y0, (buf.px(x + w as i32) - x0).max(0) as u32, (buf.px(y + h as i32) - y0).max(0) as u32);
    let (bw, bh) = buf.size_px();
    let px = buf.pixels_mut();
    for yy in y.max(0)..(y + h as i32).min(bh as i32) {
        for xx in x.max(0)..(x + w as i32).min(bw as i32) {
            let i = (yy as u32 * bw + xx as u32) as usize;
            let d = crate::render::u32_to_rgb(px[i]);
            px[i] = crate::render::rgb_to_u32(mix(d, c, alpha));
        }
    }
}

/// The glass sidebar: a soft vertical tint (the surface lightened by 5 % at the top, settling to the plain surface at
/// the bottom) and a 1 px hairline on the right edge in `divider` at 40 % opacity over the surface.
pub fn draw_glass_sidebar(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, surface: [u8; 3], divider: [u8; 3]) {
    // BL4416: in a glass pass the sidebar is on the acrylic: only the hairline edge (the divider at 40%) is drawn
    if crate::window_focus::glass_key().is_some() {
        if w > 0 {
            blend_rect(buf, x + w as i32 - 1, y, 1, h, divider, 0.4);
        }
        return;
    }
    let top = mix(surface, [255, 255, 255], 0.05);
    fill_vertical_gradient(buf, x, y, w, h, top, surface);
    if w > 0 {
        let edge = mix(surface, divider, 0.40);
        buf.fill_rect(x + w as i32 - 1, y, 1, h, edge);
    }
}

// ---------------------------------------------------------------------------
// BL3404: shared empty-state layout constants used by Files, Music and Photos.
// All three apps centre an icon, headline, body text and optional action button
// with identical spacing so their empty states are pixel-aligned within 2 px.
// Motion: the fade-in uses the slow token (360 ms) per look-and-feel.md §9.
// ---------------------------------------------------------------------------

/// BL3404: empty-state icon size in logical pixels (64×64 square).
pub const EMPTY_ICON_PX: u32 = 64;

/// BL3404: gap between the icon bottom and the headline baseline region (16 px).
pub const EMPTY_ICON_TO_HEADLINE: i32 = 16;

/// BL3404: headline font size in logical pixels (20 px, weight 600 / w600).
pub const EMPTY_HEADLINE_PX: i32 = 20;

/// BL3404: gap between the headline bottom and the body text top (8 px).
pub const EMPTY_HEADLINE_TO_BODY: i32 = 8;

/// BL3404: body text font size in logical pixels (13 px, `text_secondary`).
pub const EMPTY_BODY_PX: i32 = 13;

/// BL3404: gap between the body text bottom and the action button top (24 px).
pub const EMPTY_BODY_TO_BUTTON: i32 = 24;

/// BL3404: action button height in logical pixels (36 px tall).
pub const EMPTY_BUTTON_H: i32 = 36;

/// BL3404: slow motion token for empty-state fade-in (360 ms per look-and-feel.md §9).
pub const EMPTY_FADE_MS: u128 = 360;

#[cfg(test)]
mod tests {
    use super::*;

    fn px(b: &Renderer, x: u32, y: u32) -> [u8; 3] {
        crate::render::u32_to_rgb(b.pixels()[(y * b.size().0 + x) as usize])
    }

    #[test]
    fn mix_endpoints_and_midpoint() {
        assert_eq!(mix([0, 0, 0], [200, 100, 50], 0.0), [0, 0, 0]);
        assert_eq!(mix([0, 0, 0], [200, 100, 50], 1.0), [200, 100, 50]);
        assert_eq!(mix([0, 0, 0], [200, 100, 50], 0.5), [100, 50, 25]);
        assert_eq!(mix([10, 10, 10], [20, 20, 20], 2.0), [20, 20, 20], "clamped");
    }

    /// The hover level rises over the registry's 140 ms, eased, and reaches 1.
    #[test]
    fn hover_rises_over_the_registry_duration() {
        let (ms, curve) = hover_plan();
        assert_eq!(ms, 140.0, "shell.hover is 140 ms in the motion registry");
        let t0 = Instant::now();
        let mut h = HoverAnim::new();
        assert!(h.set(Some(2), t0));
        assert_eq!(h.level(2, t0), 0.0);
        assert_eq!(h.level(1, t0), 0.0, "other rows are not hovered");
        let mid = h.level(2, t0 + Duration::from_millis(70));
        assert!((mid - curve.eval(0.5) as f32).abs() < 1e-3, "half way follows the registry curve: {mid}");
        assert!(mid > 0.0 && mid < 1.0);
        assert!((h.level(2, t0 + Duration::from_millis(140)) - 1.0).abs() < 1e-6);
        assert!(h.animating(t0 + Duration::from_millis(100)));
        assert!(!h.animating(t0 + Duration::from_millis(141)));
    }

    /// Leaving falls back to 0 over the same time; passing quickly never jumps.
    #[test]
    fn leaving_falls_and_a_quick_pass_is_continuous() {
        let t0 = Instant::now();
        let mut h = HoverAnim::new();
        h.set(Some(1), t0);
        let t1 = t0 + Duration::from_millis(50);
        let at_leave = h.level(1, t1);
        assert!(h.set(Some(2), t1), "moved to another row");
        assert!((h.level(1, t1) - at_leave).abs() < 1e-3, "no jump when the pointer leaves");
        assert!(h.level(1, t1 + Duration::from_millis(60)) < at_leave, "falling");
        assert!((h.level(1, t1 + Duration::from_millis(141))).abs() < 1e-6);
        assert!(h.level(2, t1 + Duration::from_millis(141)) > 0.99, "the new row rose");
        // back to the falling row resumes from its level
        let mut h2 = HoverAnim::new();
        h2.set(Some(1), t0);
        h2.set(None, t0 + Duration::from_millis(100));
        let l = h2.level(1, t0 + Duration::from_millis(110));
        h2.set(Some(1), t0 + Duration::from_millis(110));
        assert!((h2.level(1, t0 + Duration::from_millis(110)) - l).abs() < 1e-3, "resumes where it was");
        assert!(!h2.set(Some(1), t0 + Duration::from_millis(120)), "same row again changes nothing");
        assert_eq!(h2.hovered(), Some(1));
    }

    #[test]
    fn the_gradient_runs_top_to_bottom() {
        let mut b = Renderer::new(10, 11);
        fill_vertical_gradient(&mut b, 0, 0, 10, 11, [100, 100, 100], [0, 0, 0]);
        assert_eq!(px(&b, 3, 0), [100, 100, 100]);
        assert_eq!(px(&b, 3, 10), [0, 0, 0]);
        assert_eq!(px(&b, 3, 5), [50, 50, 50]);
    }

    #[test]
    fn blend_rect_mixes_over_what_is_there_and_clips() {
        let mut b = Renderer::new(4, 4);
        b.clear([100, 100, 100]);
        blend_rect(&mut b, 1, 1, 2, 2, [0, 0, 0], 0.5);
        assert_eq!(px(&b, 1, 1), [50, 50, 50]);
        assert_eq!(px(&b, 0, 0), [100, 100, 100]);
        blend_rect(&mut b, -5, -5, 100, 100, [255, 255, 255], 0.0); // clipped, alpha 0: unchanged
        assert_eq!(px(&b, 2, 2), [50, 50, 50]);
    }

    /// The glass sidebar: lighter at the top than the bottom, a hairline on the right that is a 40 % mix of the divider.
    #[test]
    fn the_glass_sidebar_has_a_tint_and_a_soft_hairline() {
        let mut b = Renderer::new(60, 100);
        b.clear([0, 0, 0]);
        let surface = [30, 34, 40];
        let divider = [90, 100, 120];
        draw_glass_sidebar(&mut b, 0, 0, 40, 100, surface, divider);
        let top = px(&b, 10, 0);
        let bottom = px(&b, 10, 99);
        assert_eq!(bottom, surface, "settles to the plain surface");
        assert!(top[0] > surface[0] && top[1] > surface[1] && top[2] > surface[2], "tinted lighter at the top: {top:?}");
        assert_eq!(top, mix(surface, [255, 255, 255], 0.05));
        let edge = px(&b, 39, 50);
        // the hairline is the divider at 40 % over the surface the row would have had there (surface lightened by the gradient at that row)
        let body_at_50 = mix(mix(surface, [255, 255, 255], 0.05), surface, 50.0 / 99.0);
        let _ = body_at_50;
        assert_eq!(edge, mix(surface, divider, 0.40), "hairline colour");
        assert_ne!(edge, px(&b, 38, 50), "the edge differs from the body");
        assert_eq!(px(&b, 41, 50), [0, 0, 0], "nothing outside");
    }

    /// Reduce motion: a hover change reaches its end level at once and nothing keeps animating.
    #[test]
    fn reduce_motion_makes_hover_instant() {
        let now = Instant::now();
        let mut h = HoverAnim::new();
        h.set(Some(2), now);
        assert!(h.level(2, now) < 1.0, "animated by default");
        assert!(h.animating(now));
        h.set_reduce_motion(true);
        assert_eq!(h.level(2, now), 1.0);
        assert!(!h.animating(now));
        h.set(Some(3), now);
        assert_eq!(h.level(2, now), 0.0, "the one left is gone at once");
        assert_eq!(h.level(3, now), 1.0);
    }
}
