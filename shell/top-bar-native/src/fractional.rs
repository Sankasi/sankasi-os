//! SC5: the bar and its popovers at the exact output scale. wp_fractional_scale_v1 tells each surface its exact scale (150/120 = 1.25); the
//! bar draws round(logical x scale) pixels at buffer scale 1 and says its logical size with wp_viewport.set_destination, so
//! the compositor shows its own pixels 1:1 (it composes the glass over the frame at that scale) instead of a ceiling-scale
//! frame scaled down. Without the protocols the bar keeps the whole-number scale of wl_output.

use crate::state::State;
use wayland_client::backend::ObjectId;
use wayland_client::globals::GlobalList;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1::{self, WpFractionalScaleManagerV1},
    wp_fractional_scale_v1::{self, WpFractionalScaleV1},
};
use wayland_protocols::wp::viewporter::client::{
    wp_viewport::{self, WpViewport},
    wp_viewporter::{self, WpViewporter},
};

/// The two globals, when the compositor has them.
#[derive(Debug, Default)]
pub struct FractionalGlobals {
    manager: Option<WpFractionalScaleManagerV1>,
    viewporter: Option<WpViewporter>,
}

impl FractionalGlobals {
    pub fn bind(globals: &GlobalList, qh: &QueueHandle<State>) -> Self {
        Self {
            manager: globals.bind::<WpFractionalScaleManagerV1, _, _>(qh, 1..=1, ()).ok(),
            viewporter: globals.bind::<WpViewporter, _, _>(qh, 1..=1, ()).ok(),
        }
    }

    /// The scale objects of one surface (none when the compositor lacks the protocols).
    pub fn attach(&self, surface: &WlSurface, qh: &QueueHandle<State>) -> SurfaceScale {
        SurfaceScale {
            frac: self.manager.as_ref().map(|m| m.get_fractional_scale(surface, qh, surface.id())),
            viewport: self.viewporter.as_ref().map(|v| v.get_viewport(surface, qh, ())),
            preferred_120: None,
            dest: None,
        }
    }
}

/// One surface's exact scale and viewport.
#[derive(Debug, Default)]
pub struct SurfaceScale {
    frac: Option<WpFractionalScaleV1>,
    viewport: Option<WpViewport>,
    /// The compositor's preferred scale in 120ths (150 = 1.25), None until it says.
    pub preferred_120: Option<u32>,
    /// The viewport destination last set.
    dest: Option<(i32, i32)>,
}

impl SurfaceScale {
    /// The exact scale: the compositor's preferred one, else the whole scale of wl_output.
    pub fn exact(&self, whole: i32) -> f32 {
        self.preferred_120.map(|v| v as f32 / 120.0).unwrap_or(whole as f32).max(1.0)
    }

    /// Declare the plan's destination on the surface (only when it changes).
    pub fn apply(&mut self, dest: Option<(i32, i32)>) {
        if self.dest == dest {
            return;
        }
        if let Some(vp) = self.viewport.as_ref() {
            match dest {
                Some((w, h)) => vp.set_destination(w, h),
                None => vp.set_destination(-1, -1),
            }
            self.dest = dest;
        }
    }

    /// Release per-popup protocol objects before its layer surface is dropped.
    pub fn destroy(&mut self) {
        if let Some(viewport) = self.viewport.take() { viewport.destroy(); }
        if let Some(fractional) = self.frac.take() { fractional.destroy(); }
        self.dest = None;
    }

    /// Whether a viewport exists to carry a fractional buffer.
    pub fn can_fractionally_draw(&self) -> bool {
        self.viewport.is_some() && self.frac.is_some()
    }
}

/// The buffer a bar of `logical` size presents at the exact `scale`: (buffer width, buffer height, wl_surface buffer scale,
/// viewport destination). A whole scale is the declared buffer scale with no destination; a fractional one is
/// round(logical x scale) pixels at buffer scale 1 with the logical size as the destination. `fractional_ok` false (no
/// protocol) rounds the scale up to a whole one.
pub fn buffer_plan(logical: (u32, u32), scale: f32, fractional_ok: bool) -> (u32, u32, i32, Option<(i32, i32)>) {
    let f = if scale.is_finite() { scale.max(1.0) } else { 1.0 };
    if (f - f.round()).abs() < 0.005 || !fractional_ok {
        let k = if fractional_ok { f.round() } else { f.ceil() } as i32;
        return (logical.0 * k as u32, logical.1 * k as u32, k, None);
    }
    ((logical.0 as f32 * f).round() as u32, (logical.1 as f32 * f).round() as u32, 1, Some((logical.0 as i32, logical.1 as i32)))
}

impl Dispatch<WpFractionalScaleManagerV1, ()> for State {
    fn event(_: &mut Self, _: &WpFractionalScaleManagerV1, _: wp_fractional_scale_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<WpViewporter, ()> for State {
    fn event(_: &mut Self, _: &WpViewporter, _: wp_viewporter::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<WpViewport, ()> for State {
    fn event(_: &mut Self, _: &WpViewport, _: wp_viewport::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<WpFractionalScaleV1, ObjectId> for State {
    fn event(state: &mut Self, _: &WpFractionalScaleV1, event: wp_fractional_scale_v1::Event, surface: &ObjectId, _: &Connection, _: &QueueHandle<Self>) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            state.set_preferred_scale(surface, scale);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_buffer_is_exact_at_a_fractional_scale_and_declared_at_a_whole_one() {
        assert_eq!(buffer_plan((1536, 28), 1.25, true), (1920, 35, 1, Some((1536, 28))));
        assert_eq!(buffer_plan((1280, 28), 1.5, true), (1920, 42, 1, Some((1280, 28))));
        assert_eq!(buffer_plan((1920, 28), 2.0, true), (3840, 56, 2, None));
        assert_eq!(buffer_plan((1920, 28), 1.0, true), (1920, 28, 1, None));
        // without the protocols a fractional scale draws at the next whole one
        assert_eq!(buffer_plan((1536, 28), 1.25, false), (3072, 56, 2, None));
    }

    #[test]
    fn the_exact_scale_is_the_preferred_one_else_the_whole_scale() {
        let mut s = SurfaceScale::default();
        assert_eq!(s.exact(2), 2.0);
        s.preferred_120 = Some(150);
        assert_eq!(s.exact(2), 1.25);
        s.preferred_120 = Some(120);
        assert_eq!(s.exact(2), 1.0);
    }

    // ── BL1009: SC5 multi-monitor scale — bar height and buffer correctness ──

    /// BL1009: top bar logical height is always 28 px regardless of output scale.
    /// The physical buffer height must be round(28 × scale) at each SC5 scale.
    #[test]
    fn bl1009_bar_height_is_28_logical_at_all_sc5_scales() {
        let logical_h: u32 = 28;
        for &(scale, expected_buf_h, buf_scale, viewport) in &[
            (1.0_f32, 28_u32, 1_i32, None),
            (1.25, 35, 1, Some((1920_i32, 28_i32))),
            (1.5, 42, 1, Some((1920, 28))),
            (2.0, 56, 2, None),
        ] {
            let (bw, bh, bs, vp) = buffer_plan((1920, logical_h), scale, true);
            assert_eq!(bh, expected_buf_h,
                "BL1009: buffer height at {scale}x must be {expected_buf_h}, got {bh}");
            assert_eq!(bs, buf_scale,
                "BL1009: wl_surface buffer scale at {scale}x must be {buf_scale}");
            assert_eq!(vp, viewport,
                "BL1009: viewport destination at {scale}x must be {viewport:?}");
            // Width must also scale correctly
            assert_eq!(bw, (1920.0 * scale).round() as u32,
                "BL1009: buffer width at {scale}x");
        }
    }

    /// BL1009: dual-output configuration produces distinct buffer sizes when
    /// outputs have different scales. Each output's bar is drawn at its own
    /// exact scale, not the other output's scale.
    #[test]
    fn bl1009_dual_output_bars_have_independent_buffer_sizes() {
        // Output A at 1.0x, Output B at 1.5x — same logical width
        let (bw_a, bh_a, _, _) = buffer_plan((1920, 28), 1.0, true);
        let (bw_b, bh_b, _, _) = buffer_plan((1920, 28), 1.5, true);
        assert_ne!(bh_a, bh_b,
            "BL1009: dual outputs at different scales must have different buffer heights");
        assert_eq!(bh_a, 28, "BL1009: 1.0x output buffer height");
        assert_eq!(bh_b, 42, "BL1009: 1.5x output buffer height");
        // Same logical width but different physical widths
        assert_eq!(bw_a, 1920);
        assert_eq!(bw_b, 2880);
    }

    /// BL1009: glyph sharpness — fractional scales use viewport scaling
    /// (buffer_scale=1 + destination) so glyphs render at native resolution
    /// without integer rounding artefacts. Whole scales use buffer_scale=k.
    #[test]
    fn bl1009_fractional_scales_use_viewport_for_glyph_sharpness() {
        // Fractional scales must use viewport (buffer_scale=1) for sharp rendering
        let (_, _, bs, vp) = buffer_plan((1920, 28), 1.25, true);
        assert_eq!(bs, 1, "BL1009: 1.25x must use buffer_scale=1 for sharp glyphs");
        assert!(vp.is_some(), "BL1009: 1.25x must set viewport destination");

        let (_, _, bs, vp) = buffer_plan((1920, 28), 1.5, true);
        assert_eq!(bs, 1, "BL1009: 1.5x must use buffer_scale=1 for sharp glyphs");
        assert!(vp.is_some(), "BL1009: 1.5x must set viewport destination");

        // Whole scales use buffer_scale=k with no viewport
        let (_, _, bs, vp) = buffer_plan((1920, 28), 2.0, true);
        assert_eq!(bs, 2, "BL1009: 2.0x must use buffer_scale=2");
        assert!(vp.is_none(), "BL1009: 2.0x must not set viewport");

        let (_, _, bs, vp) = buffer_plan((1920, 28), 1.0, true);
        assert_eq!(bs, 1, "BL1009: 1.0x must use buffer_scale=1");
        assert!(vp.is_none(), "BL1009: 1.0x must not set viewport");
    }

    /// BL1009: without fractional scale protocol, fractional scales fall back
    /// to the next whole buffer scale to avoid blurry upscaling.
    #[test]
    fn bl1009_no_fractional_protocol_falls_back_to_whole_scale() {
        // 1.25x without protocol → ceil to 2x
        let (_, bh, bs, vp) = buffer_plan((1920, 28), 1.25, false);
        assert_eq!(bs, 2, "BL1009: 1.25x without protocol must use buffer_scale=2");
        assert_eq!(bh, 56, "BL1009: 1.25x fallback buffer height");
        assert!(vp.is_none(), "BL1009: fallback must not use viewport");

        // 1.5x without protocol → ceil to 2x
        let (_, bh, bs, _) = buffer_plan((1920, 28), 1.5, false);
        assert_eq!(bs, 2);
        assert_eq!(bh, 56);
    }
}
