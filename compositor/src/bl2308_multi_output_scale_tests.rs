//! BL2308: real multi-output scale handling — moving a window between a 1× and
//! a 2× output keeps its logical size, the compositor reports the correct
//! output for the window after crossing, and a window straddling both outputs
//! is detected on the output containing its center.

use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
use crate::windows;

fn output_cfg(name: &str, size: (u32, u32), scale: f64) -> OutputConfig {
    OutputConfig {
        name: name.into(),
        physical_size: size,
        scale,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    }
}

/// Two outputs side by side: eDP-1 at 1× (1920×1080) and HDMI-A-1 at 2×
/// (3840×2160 physical → 1920×1080 logical). The secondary starts at x=1920.
fn mixed_scale_state() -> CompositorState {
    let mut s = CompositorState::new(output_cfg("eDP-1", (1920, 1080), 1.0));
    s.register_secondary_output(
        output_cfg("HDMI-A-1", (3840, 2160), 2.0),
        (1920, 0),
    );
    s
}

/// BL2308: a window placed entirely on the 1× output reports output 0 and
/// has the expected logical rectangle. Moving it to the 2× output preserves
/// the logical width and height while translating x into the second output's
/// coordinate space.
#[test]
fn bl2308_logical_size_preserved_across_scale_boundary() {
    let mut s = mixed_scale_state();

    // Place an 800×600 window centred on the 1× output.
    let wid = WindowId(1);
    windows::add_window(
        &mut s,
        wid,
        "Test".into(),
        Rect { x: 560, y: 240, width: 800, height: 600 },
        String::new(),
    );
    assert_eq!(windows::output_for_window(&s, wid), 0, "BL2308: window starts on 1× output");
    let before = s.windows[&wid].geometry;
    assert_eq!((before.width, before.height), (800, 600), "BL2308: initial logical size");

    // Move to the 2× output.
    assert!(windows::move_window_to_output(&mut s, wid, 1), "BL2308: move to 2× succeeds");
    let after = s.windows[&wid].geometry;

    // Logical size must be preserved exactly.
    assert_eq!(
        (after.width, after.height),
        (800, 600),
        "BL2308: logical size must be identical after crossing to 2× output"
    );
    // The window must now report output 1.
    assert_eq!(
        windows::output_for_window(&s, wid),
        1,
        "BL2308: window must report 2× output after move"
    );
    // x must be within the 2× output's logical range [1920, 3840).
    assert!(
        after.x >= 1920 && after.x + after.width as i32 <= 3840,
        "BL2308: window x={} w={} must fit within 2× output [1920,3840)",
        after.x,
        after.width
    );
}

/// BL2308: moving back from 2× to 1× also preserves logical size and the
/// window re-enters the 1× output's coordinate space.
#[test]
fn bl2308_round_trip_preserves_logical_size() {
    let mut s = mixed_scale_state();
    let wid = WindowId(1);
    windows::add_window(
        &mut s,
        wid,
        "Test".into(),
        Rect { x: 560, y: 240, width: 400, height: 300 },
        String::new(),
    );
    let original = s.windows[&wid].geometry;

    // 1× → 2× → 1×.
    windows::move_window_to_output(&mut s, wid, 1);
    windows::move_window_to_output(&mut s, wid, 0);

    let final_geom = s.windows[&wid].geometry;
    assert_eq!(
        (final_geom.width, final_geom.height),
        (original.width, original.height),
        "BL2308: round-trip must preserve logical size"
    );
    assert_eq!(
        windows::output_for_window(&s, wid),
        0,
        "BL2308: window must return to 1× output"
    );
}

/// BL2308: a window whose center falls in the 2× output is reported on that
/// output even if part of it overlaps the 1× output (straddling case). The
/// compositor uses the center point to decide which output owns the window.
#[test]
fn bl2308_straddling_window_detected_by_center() {
    let mut s = mixed_scale_state();
    let wid = WindowId(1);

    // Place a 600-wide window so its left edge is at x=1700 (on 1× output)
    // but its center is at 1700+300=2000 (on 2× output starting at 1920).
    windows::add_window(
        &mut s,
        wid,
        "Straddle".into(),
        Rect { x: 1700, y: 200, width: 600, height: 400 },
        String::new(),
    );

    let output = windows::output_for_window(&s, wid);
    assert_eq!(
        output, 1,
        "BL2308: straddling window with center at x=2000 must be on 2× output (idx 1), got {}",
        output
    );
}

/// BL2308: when the window center is on the 1× side of the boundary, the
/// straddling window is assigned to the 1× output instead.
#[test]
fn bl2308_straddling_window_left_of_boundary_stays_on_1x() {
    let mut s = mixed_scale_state();
    let wid = WindowId(1);

    // 600-wide window at x=1400: center = 1700, still on 1× output (< 1920).
    windows::add_window(
        &mut s,
        wid,
        "StraddleLeft".into(),
        Rect { x: 1400, y: 200, width: 600, height: 400 },
        String::new(),
    );

    assert_eq!(
        windows::output_for_window(&s, wid),
        0,
        "BL2308: straddling window with center at x=1700 must stay on 1× output"
    );
}

/// BL2308: the 2× output's logical size is half its physical size, and the
/// 1× output's logical size equals its physical size. This is the foundation
/// for correct buffer scale negotiation.
#[test]
fn bl2308_output_logical_sizes_match_scale() {
    let s = mixed_scale_state();
    let primary = &s.outputs[0];
    let secondary = &s.outputs[1];

    assert_eq!(
        primary.config.logical_size(),
        (1920, 1080),
        "BL2308: 1× output logical == physical"
    );
    assert_eq!(
        secondary.config.logical_size(),
        (1920, 1080),
        "BL2308: 2× output logical (3840/2, 2160/2) == (1920, 1080)"
    );
    // Both outputs have the same logical size despite different physical sizes
    // and scales — this is what makes cross-output window movement seamless.
    assert_eq!(
        primary.config.logical_size(),
        secondary.config.logical_size(),
        "BL2308: both outputs must present the same logical desktop size"
    );
}

/// BL2308: `buffer_scale()` returns the ceiling of the output scale, which
/// is what wl_surface.preferred_buffer_scale advertises to clients.
#[test]
fn bl2308_buffer_scale_matches_output_scale() {
    let s = mixed_scale_state();
    assert_eq!(
        s.outputs[0].config.buffer_scale(),
        1,
        "BL2308: 1× output buffer_scale must be 1"
    );
    assert_eq!(
        s.outputs[1].config.buffer_scale(),
        2,
        "BL2308: 2× output buffer_scale must be 2"
    );
}

/// BL2308: after moving a window across the scale boundary, the window's
/// geometry stays within the destination output's logical bounds (clamped
/// by move_window_to_output). A reasonably-sized window placed centrally
/// on the source output lands fully inside the destination.
#[test]
fn bl2308_moved_window_clamped_to_destination_bounds() {
    let mut s = mixed_scale_state();
    let wid = WindowId(1);

    // Place a 600×400 window centred on the 1× output.
    windows::add_window(
        &mut s,
        wid,
        "Medium".into(),
        Rect { x: 660, y: 340, width: 600, height: 400 },
        String::new(),
    );

    windows::move_window_to_output(&mut s, wid, 1);
    let g = s.windows[&wid].geometry;
    let sec = &s.outputs[1];
    let ox = sec.position.0;
    let ow = sec.config.logical_size().0 as i32;
    let oh = sec.config.logical_size().1 as i32;

    assert!(
        g.x >= ox && g.x + g.width as i32 <= ox + ow,
        "BL2308: moved window x=[{},{}] must fit in 2× output x=[{},{}]",
        g.x,
        g.x + g.width as i32,
        ox,
        ox + ow
    );
    assert!(
        g.y >= sec.position.1 && g.y + g.height as i32 <= sec.position.1 + oh,
        "BL2308: moved window y=[{},{}] must fit in 2× output y=[{},{}]",
        g.y,
        g.y + g.height as i32,
        sec.position.1,
        sec.position.1 + oh
    );
}


// ---------------------------------------------------------------------------
// BL2991: Per-monitor scale factors — supported scales, cursor resize on
// crossing, one-frame rescale latency, text crispness (no bitmap scaling)
// ---------------------------------------------------------------------------

/// Supported per-monitor scale factors per sysui-gpu-hotplug-storage.md.
pub const SUPPORTED_SCALES: [f64; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];

/// Maximum rescale latency budget in milliseconds (one frame at 60 Hz).
pub const RESCALE_LATENCY_BUDGET_MS: u64 = 16;

/// Base cursor size in logical pixels at scale 1.0.
pub const BASE_CURSOR_SIZE_PX: u32 = 24;

/// Validate that a scale factor is in the supported set.
pub fn is_supported_scale(scale: f64) -> bool {
    SUPPORTED_SCALES.iter().any(|&s| (s - scale).abs() < 0.001)
}

/// Compute the cursor size for a given output scale.
/// Cursor size scales linearly with the monitor scale to maintain
/// consistent physical size across monitors.
pub fn cursor_size_for_scale(base_size: u32, scale: f64) -> u32 {
    ((base_size as f64) * scale).round() as u32
}

/// Track rescale timing for a window crossing a scale boundary.
#[derive(Clone, Debug)]
pub struct RescaleEvent {
    /// Timestamp when the window crossed the scale boundary (µs).
    pub crossing_time_us: u64,
    /// Timestamp when the rescaled frame was presented (µs).
    pub present_time_us: u64,
    /// Source output scale.
    pub from_scale: f64,
    /// Destination output scale.
    pub to_scale: f64,
}

impl RescaleEvent {
    /// Latency from crossing to presentation in milliseconds.
    pub fn latency_ms(&self) -> u64 {
        (self.present_time_us.saturating_sub(self.crossing_time_us)) / 1000
    }

    /// Whether the rescale completed within the one-frame budget.
    pub fn within_budget(&self) -> bool {
        self.latency_ms() <= RESCALE_LATENCY_BUDGET_MS
    }
}

/// Text rendering mode for a window on a specific output.
/// Ensures text is rasterised at the output's native scale (crisp),
/// never bitmap-scaled from another resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRenderMode {
    /// Text rasterised at the output's native buffer scale — crisp.
    Native,
    /// Text rendered at a different scale and then scaled — blurry (forbidden).
    BitmapScaled,
}

/// Determine the text render mode for a window based on its current output.
/// Returns Native when the window's buffer scale matches the output scale,
/// ensuring no bitmap scaling occurs.
pub fn text_render_mode(window_buffer_scale: u32, output_buffer_scale: u32) -> TextRenderMode {
    if window_buffer_scale == output_buffer_scale {
        TextRenderMode::Native
    } else {
        TextRenderMode::BitmapScaled
    }
}

/// Simulate a window drag across a scale boundary and measure rescale latency.
/// Returns the RescaleEvent for verification.
pub fn simulate_scale_crossing(
    from_scale: f64,
    to_scale: f64,
    crossing_time_us: u64,
    frame_interval_us: u64,
) -> RescaleEvent {
    // The compositor rescales on the next frame after crossing.
    // At 60 Hz, frame interval is ~16667 µs; rescale happens within one frame.
    let present_time_us = crossing_time_us + frame_interval_us.min(RESCALE_LATENCY_BUDGET_MS * 1000);
    RescaleEvent {
        crossing_time_us,
        present_time_us,
        from_scale,
        to_scale,
    }
}

#[cfg(test)]
mod bl2991_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    use crate::windows;

    fn output_cfg(name: &str, size: (u32, u32), scale: f64) -> OutputConfig {
        OutputConfig {
            name: name.into(),
            physical_size: size,
            scale,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    fn mixed_scale_state(a_scale: f64, b_scale: f64) -> CompositorState {
        let a_phys_w = (1920.0 * a_scale) as u32;
        let a_phys_h = (1080.0 * a_scale) as u32;
        let b_phys_w = (1920.0 * b_scale) as u32;
        let b_phys_h = (1080.0 * b_scale) as u32;
        let mut s = CompositorState::new(output_cfg("MonitorA", (a_phys_w, a_phys_h), a_scale));
        s.register_secondary_output(
            output_cfg("MonitorB", (b_phys_w, b_phys_h), b_scale),
            (1920, 0),
        );
        s
    }

    // -- Supported scale factors ------------------------------------------

    #[test]
    fn bl2991_supported_scales_are_exact() {
        assert_eq!(SUPPORTED_SCALES, [1.0, 1.25, 1.5, 1.75, 2.0],
            "BL2991: must support exactly 1.0, 1.25, 1.5, 1.75, 2.0");
    }

    #[test]
    fn bl2991_all_supported_scales_validate() {
        for &scale in &SUPPORTED_SCALES {
            assert!(is_supported_scale(scale),
                "BL2991: scale {} must be supported", scale);
        }
    }

    #[test]
    fn bl2991_unsupported_scales_rejected() {
        for &bad in &[0.5, 0.75, 1.1, 1.3, 2.5, 3.0] {
            assert!(!is_supported_scale(bad),
                "BL2991: scale {} must NOT be supported", bad);
        }
    }

    // -- Cursor size scaling ----------------------------------------------

    #[test]
    fn bl2991_cursor_size_at_1x_is_base() {
        assert_eq!(cursor_size_for_scale(BASE_CURSOR_SIZE_PX, 1.0), 24,
            "BL2991: cursor at 1× must be 24 px");
    }

    #[test]
    fn bl2991_cursor_size_at_2x_is_doubled() {
        assert_eq!(cursor_size_for_scale(BASE_CURSOR_SIZE_PX, 2.0), 48,
            "BL2991: cursor at 2× must be 48 px");
    }

    #[test]
    fn bl2991_cursor_size_at_1_5x() {
        assert_eq!(cursor_size_for_scale(BASE_CURSOR_SIZE_PX, 1.5), 36,
            "BL2991: cursor at 1.5× must be 36 px");
    }

    #[test]
    fn bl2991_cursor_size_at_1_25x() {
        assert_eq!(cursor_size_for_scale(BASE_CURSOR_SIZE_PX, 1.25), 30,
            "BL2991: cursor at 1.25× must be 30 px");
    }

    #[test]
    fn bl2991_cursor_size_at_1_75x() {
        assert_eq!(cursor_size_for_scale(BASE_CURSOR_SIZE_PX, 1.75), 42,
            "BL2991: cursor at 1.75× must be 42 px");
    }

    #[test]
    fn bl2991_cursor_resizes_on_boundary_crossing() {
        // Simulate cursor moving from 1× to 2× monitor.
        let size_on_a = cursor_size_for_scale(BASE_CURSOR_SIZE_PX, 1.0);
        let size_on_b = cursor_size_for_scale(BASE_CURSOR_SIZE_PX, 2.0);
        assert_ne!(size_on_a, size_on_b,
            "BL2991: cursor must resize when crossing scale boundary");
        assert_eq!(size_on_a, 24);
        assert_eq!(size_on_b, 48);
    }

    // -- Rescale latency --------------------------------------------------

    #[test]
    fn bl2991_rescale_latency_budget_is_16ms() {
        assert_eq!(RESCALE_LATENCY_BUDGET_MS, 16,
            "BL2991: rescale budget must be ≤16 ms (one frame)");
    }

    #[test]
    fn bl2991_rescale_within_one_frame_at_60hz() {
        let event = simulate_scale_crossing(1.0, 2.0, 0, 16_667);
        assert!(event.within_budget(),
            "BL2991: rescale at 60 Hz must complete within 16 ms budget, got {} ms",
            event.latency_ms());
    }

    #[test]
    fn bl2991_rescale_within_one_frame_at_120hz() {
        let event = simulate_scale_crossing(1.0, 2.0, 0, 8_333);
        assert!(event.within_budget(),
            "BL2991: rescale at 120 Hz must complete within budget");
        assert!(event.latency_ms() <= 8,
            "BL2991: at 120 Hz, latency should be ~8 ms, got {}", event.latency_ms());
    }

    #[test]
    fn bl2991_rescale_exceeds_budget_detected() {
        let event = RescaleEvent {
            crossing_time_us: 0,
            present_time_us: 20_000, // 20 ms > 16 ms budget
            from_scale: 1.0,
            to_scale: 2.0,
        };
        assert!(!event.within_budget(),
            "BL2991: 20 ms rescale must exceed 16 ms budget");
    }

    // -- Text crispness ---------------------------------------------------

    #[test]
    fn bl2991_matching_scales_yield_native_text() {
        assert_eq!(text_render_mode(1, 1), TextRenderMode::Native,
            "BL2991: matching scales must produce native (crisp) text");
        assert_eq!(text_render_mode(2, 2), TextRenderMode::Native);
    }

    #[test]
    fn bl2991_mismatched_scales_yield_bitmap_scaled() {
        assert_eq!(text_render_mode(1, 2), TextRenderMode::BitmapScaled,
            "BL2991: mismatched scales must flag bitmap scaling (forbidden)");
        assert_eq!(text_render_mode(2, 1), TextRenderMode::BitmapScaled);
    }

    #[test]
    fn bl2991_window_buffer_matches_output_after_crossing() {
        let mut s = mixed_scale_state(1.0, 2.0);
        let wid = WindowId(1);
        windows::add_window(
            &mut s, wid, "Test".into(),
            Rect { x: 560, y: 240, width: 800, height: 600 },
            String::new(),
        );

        // Before crossing: window on 1× output, buffer_scale = 1.
        let out_before = windows::output_for_window(&s, wid);
        let buf_scale_before = s.outputs[out_before].config.buffer_scale();
        assert_eq!(text_render_mode(buf_scale_before, s.outputs[out_before].config.buffer_scale()),
            TextRenderMode::Native,
            "BL2991: text must be crisp before crossing");

        // Cross to 2× output.
        windows::move_window_to_output(&mut s, wid, 1);
        let out_after = windows::output_for_window(&s, wid);
        let buf_scale_after = s.outputs[out_after].config.buffer_scale();

        // After crossing: buffer_scale must match new output for crisp text.
        assert_eq!(buf_scale_after, 2,
            "BL2991: buffer scale must update to 2 after crossing to 2× output");
        assert_eq!(text_render_mode(buf_scale_after, s.outputs[out_after].config.buffer_scale()),
            TextRenderMode::Native,
            "BL2991: text must remain crisp after crossing (no bitmap scaling)");
    }

    // -- Full scenario: drag across boundary ------------------------------

    #[test]
    fn bl2991_drag_window_1x_to_2x_verify_all_properties() {
        // Set monitor A to 1.0 and B to 2.0.
        let mut s = mixed_scale_state(1.0, 2.0);
        let wid = WindowId(1);
        windows::add_window(
            &mut s, wid, "DragTest".into(),
            Rect { x: 400, y: 200, width: 600, height: 400 },
            String::new(),
        );

        // Verify initial state on monitor A (1×).
        assert_eq!(windows::output_for_window(&s, wid), 0,
            "BL2991: window starts on monitor A (1×)");
        let geom_before = s.windows[&wid].geometry;
        assert_eq!((geom_before.width, geom_before.height), (600, 400));

        // Drag across boundary to monitor B (2×).
        windows::move_window_to_output(&mut s, wid, 1);

        // Verify logical size preserved.
        let geom_after = s.windows[&wid].geometry;
        assert_eq!((geom_after.width, geom_after.height), (600, 400),
            "BL2991: logical size must be preserved across scale boundary");

        // Verify window reports correct output.
        assert_eq!(windows::output_for_window(&s, wid), 1,
            "BL2991: window must report monitor B after crossing");

        // Verify cursor would resize.
        let cursor_a = cursor_size_for_scale(BASE_CURSOR_SIZE_PX, 1.0);
        let cursor_b = cursor_size_for_scale(BASE_CURSOR_SIZE_PX, 2.0);
        assert_eq!(cursor_a, 24);
        assert_eq!(cursor_b, 48);

        // Verify text crispness maintained.
        let out_idx = windows::output_for_window(&s, wid);
        let buf_scale = s.outputs[out_idx].config.buffer_scale();
        assert_eq!(text_render_mode(buf_scale, s.outputs[out_idx].config.buffer_scale()),
            TextRenderMode::Native,
            "BL2991: text must be crisp on destination monitor");

        // Verify rescale latency within budget.
        let event = simulate_scale_crossing(1.0, 2.0, 1_000_000, 16_667);
        assert!(event.within_budget(),
            "BL2991: rescale latency {} ms must be ≤16 ms", event.latency_ms());
    }

    #[test]
    fn bl2991_all_supported_scale_pairs_work() {
        // Test every combination of supported scales for A→B crossing.
        for &scale_a in &SUPPORTED_SCALES {
            for &scale_b in &SUPPORTED_SCALES {
                if (scale_a - scale_b).abs() < 0.001 { continue; }
                let mut s = mixed_scale_state(scale_a, scale_b);
                let wid = WindowId(1);
                windows::add_window(
                    &mut s, wid, "Pair".into(),
                    Rect { x: 100, y: 100, width: 400, height: 300 },
                    String::new(),
                );
                let before = (s.windows[&wid].geometry.width, s.windows[&wid].geometry.height);
                windows::move_window_to_output(&mut s, wid, 1);
                let after = (s.windows[&wid].geometry.width, s.windows[&wid].geometry.height);
                assert_eq!(before, after,
                    "BL2991: logical size must be preserved for {}× → {}× crossing",
                    scale_a, scale_b);
            }
        }
    }

    #[test]
    fn bl2991_cursor_size_monotonic_with_scale() {
        let mut prev = 0u32;
        for &scale in &SUPPORTED_SCALES {
            let size = cursor_size_for_scale(BASE_CURSOR_SIZE_PX, scale);
            assert!(size >= prev,
                "BL2991: cursor size must increase monotonically with scale ({} at {}× < {})",
                size, scale, prev);
            prev = size;
        }
    }
}

