//! BL1943: Calendar (e2) and notification centre (e3) elevation pixel tests.
//!
//! Per docs/design/depth-text-glass.md §1.1–1.2:
//! - e2 (popovers): contact 1/2/0.36 dark, ambient 6/14/0.26 dark
//! - e3 (notifications): contact 1/2/0.24 dark, ambient 14/28/0.28 dark
//!
//! Tests assert:
//! 1. Falloff at 6 px matches e2 ambient blur (calendar) or is within e3 range (notif)
//! 2. Falloff at 20 px matches e3 ambient blur (notif) or is beyond e2 range (calendar)
//! 3. Right-aligned anchor shadow is not clipped at the screen edge

use sankasi_compositor::{
    layer_shell, shell,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId},
};

fn surface(
    state: &mut CompositorState,
    id: u64,
    namespace: &str,
    rect: Rect,
    kind: ShellKind,
    value: u8,
    layer: u32,
) {
    layer_shell::register_layer_surface(state, ShellSurfaceId(id), kind, rect, layer, 0, None, namespace.into());
    layer_shell::set_layer_buffer(
        state,
        ShellSurfaceId(id),
        ClientBufferPixels {
            width: rect.width,
            height: rect.height,
            scale: 1,
            pixels: [value, value, value, 255].repeat((rect.width * rect.height) as usize),
        },
    );
}

/// Sample luminance at a logical position from an RGBA frame.
fn lum(frame: &[u8], w: u32, scale: f64, x: f64, y: f64) -> i32 {
    let px = (x * scale) as u32;
    let py = (y * scale) as u32;
    let i = ((py * w + px) * 4) as usize;
    if i + 2 >= frame.len() {
        return 0;
    }
    frame[i] as i32
}

/// BL1943: calendar popover (e2) shadow falloff at 6 px and 20 px at 1x and 2x.
/// e2 ambient blur is 14 px → measurable falloff at 6 px, near-zero at 20 px.
#[test]
fn bl1943_calendar_e2_falloff_at_6_and_20_px() {
    for &scale in &[1.0_f64, 2.0] {
        let pw = (800.0 / scale) as u32;
        let ph = (600.0 / scale) as u32;
        let mut state = CompositorState::new(OutputConfig {
            name: "bl1943-cal".into(),
            physical_size: (800, 600),
            scale,
            refresh_hz: 60,
            ..Default::default()
        });
        // Desktop background at luminance 200.
        surface(&mut state, 1, "", Rect { x: 0, y: 0, width: pw, height: ph }, ShellKind::DesktopSurface, 200, 0);
        let baseline = shell::capture_screenshot(&state).unwrap();

        // Calendar popover anchored near right edge to test right-edge shadow visibility.
        let pop_w = 180u32;
        let pop_h = 120u32;
        let pop_x = pw.saturating_sub(pop_w + 4); // 4 px from right edge
        let pop_y = 70u32;
        surface(
            &mut state,
            2,
            "sankasi-calendar",
            Rect { x: pop_x as i32, y: pop_y as i32, width: pop_w, height: pop_h },
            ShellKind::Launcher,
            40,
            shell::ABOVE_WINDOWS,
        );
        let rendered = shell::capture_screenshot(&state).unwrap();

        // Sample below the popover's bottom edge along its right side.
        let sample_x = (pop_x + pop_w - 10) as f64;
        let bottom_y = (pop_y + pop_h) as f64;

        // At 6 px below: e2 ambient (blur 14) should produce measurable falloff.
        let delta_6 = lum(&baseline, 800, scale, sample_x, bottom_y + 6.0)
            - lum(&rendered, 800, scale, sample_x, bottom_y + 6.0);
        assert!(
            delta_6 > 5,
            "BL1943: calendar e2 must have measurable shadow at 6 px (scale={scale}), got delta={delta_6}"
        );

        // At 20 px below: e2 ambient (blur 14) should be near zero (beyond 1.5× blur radius).
        let delta_20 = lum(&baseline, 800, scale, sample_x, bottom_y + 20.0)
            - lum(&rendered, 800, scale, sample_x, bottom_y + 20.0);
        assert!(
            delta_20.abs() <= 3,
            "BL1943: calendar e2 shadow must be near-zero at 20 px (scale={scale}), got delta={delta_20}"
        );

        // Right-edge shadow must not be clipped: sample 2 px outside the right edge of the popover.
        let right_edge_x = (pop_x + pop_w + 2) as f64;
        let mid_y = (pop_y + pop_h / 2) as f64;
        let right_delta = lum(&baseline, 800, scale, right_edge_x, mid_y)
            - lum(&rendered, 800, scale, right_edge_x, mid_y);
        assert!(
            right_delta > 2,
            "BL1943: calendar e2 right-edge shadow must not be clipped (scale={scale}), got delta={right_delta}"
        );
    }
}

/// BL1943: notification centre (e3) shadow falloff at 6 px and 20 px at 1x and 2x.
/// e3 ambient blur is 28 px → measurable falloff at both 6 px and 20 px.
#[test]
fn bl1943_notifications_e3_falloff_at_6_and_20_px() {
    for &scale in &[1.0_f64, 2.0] {
        let pw = (800.0 / scale) as u32;
        let ph = (600.0 / scale) as u32;
        let mut state = CompositorState::new(OutputConfig {
            name: "bl1943-notif".into(),
            physical_size: (800, 600),
            scale,
            refresh_hz: 60,
            ..Default::default()
        });
        surface(&mut state, 1, "", Rect { x: 0, y: 0, width: pw, height: ph }, ShellKind::DesktopSurface, 200, 0);
        let baseline = shell::capture_screenshot(&state).unwrap();

        // Notification centre anchored near right edge.
        let pop_w = 200u32;
        let pop_h = 140u32;
        let pop_x = pw.saturating_sub(pop_w + 4);
        let pop_y = 60u32;
        surface(
            &mut state,
            2,
            "sankasi-notifications",
            Rect { x: pop_x as i32, y: pop_y as i32, width: pop_w, height: pop_h },
            ShellKind::Launcher,
            40,
            shell::ABOVE_WINDOWS,
        );
        let rendered = shell::capture_screenshot(&state).unwrap();

        let sample_x = (pop_x + pop_w - 10) as f64;
        let bottom_y = (pop_y + pop_h) as f64;

        // At 6 px below: e3 contact + ambient should produce strong falloff.
        let delta_6 = lum(&baseline, 800, scale, sample_x, bottom_y + 6.0)
            - lum(&rendered, 800, scale, sample_x, bottom_y + 6.0);
        assert!(
            delta_6 > 8,
            "BL1943: notifications e3 must have strong shadow at 6 px (scale={scale}), got delta={delta_6}"
        );

        // At 20 px below: e3 ambient (blur 28) should still be measurable.
        let delta_20 = lum(&baseline, 800, scale, sample_x, bottom_y + 20.0)
            - lum(&rendered, 800, scale, sample_x, bottom_y + 20.0);
        assert!(
            delta_20 > 2,
            "BL1943: notifications e3 must have measurable shadow at 20 px (scale={scale}), got delta={delta_20}"
        );

        // Right-edge shadow must not be clipped.
        let right_edge_x = (pop_x + pop_w + 2) as f64;
        let mid_y = (pop_y + pop_h / 2) as f64;
        let right_delta = lum(&baseline, 800, scale, right_edge_x, mid_y)
            - lum(&rendered, 800, scale, right_edge_x, mid_y);
        assert!(
            right_delta > 2,
            "BL1943: notifications e3 right-edge shadow must not be clipped (scale={scale}), got delta={right_delta}"
        );
    }
}

/// BL1943: e2 and e3 produce distinguishable shadow profiles.
/// e3 ambient (blur 28) must extend further than e2 ambient (blur 14).
#[test]
fn bl1943_e2_e3_distinguishable_shadow_profiles() {
    let scale = 1.0_f64;
    let pw = 800u32;
    let ph = 600u32;

    // Calendar (e2) measurement.
    let mut state_cal = CompositorState::new(OutputConfig {
        name: "bl1943-cmp-cal".into(),
        physical_size: (pw, ph),
        scale,
        refresh_hz: 60,
        ..Default::default()
    });
    surface(&mut state_cal, 1, "", Rect { x: 0, y: 0, width: pw, height: ph }, ShellKind::DesktopSurface, 200, 0);
    let base_cal = shell::capture_screenshot(&state_cal).unwrap();
    surface(
        &mut state_cal,
        2,
        "sankasi-calendar",
        Rect { x: 100, y: 70, width: 180, height: 120 },
        ShellKind::Launcher,
        40,
        shell::ABOVE_WINDOWS,
    );
    let rend_cal = shell::capture_screenshot(&state_cal).unwrap();

    // Notifications (e3) measurement.
    let mut state_notif = CompositorState::new(OutputConfig {
        name: "bl1943-cmp-notif".into(),
        physical_size: (pw, ph),
        scale,
        refresh_hz: 60,
        ..Default::default()
    });
    surface(&mut state_notif, 1, "", Rect { x: 0, y: 0, width: pw, height: ph }, ShellKind::DesktopSurface, 200, 0);
    let base_notif = shell::capture_screenshot(&state_notif).unwrap();
    surface(
        &mut state_notif,
        2,
        "sankasi-notifications",
        Rect { x: 100, y: 70, width: 180, height: 120 },
        ShellKind::Launcher,
        40,
        shell::ABOVE_WINDOWS,
    );
    let rend_notif = shell::capture_screenshot(&state_notif).unwrap();

    // At 20 px below bottom edge, e3 should have more shadow than e2.
    let sample_x = 190.0_f64;
    let bottom_y = 190.0_f64; // 70 + 120
    let cal_20 = lum(&base_cal, pw, scale, sample_x, bottom_y + 20.0)
        - lum(&rend_cal, pw, scale, sample_x, bottom_y + 20.0);
    let notif_20 = lum(&base_notif, pw, scale, sample_x, bottom_y + 20.0)
        - lum(&rend_notif, pw, scale, sample_x, bottom_y + 20.0);

    assert!(
        notif_20 > cal_20,
        "BL1943: e3 shadow at 20 px ({notif_20}) must exceed e2 ({cal_20})"
    );
}