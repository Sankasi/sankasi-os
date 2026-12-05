//! Interrupted focus fades must preserve the rendered elevation at reversal.
//! BL2358: cx8_viewports corner sampling for the BL1550 continuous corner.
use super::*;
use crate::state::WindowId;
use std::time::Duration;

/// BL2358: the overlapping-viewported-clients corner test verifies the
/// BL1550 continuous corner (superellipse exponent 3.2) at fractional
/// pixel offsets. At scale 1 and 2, x+2.5 from the window edge is
/// outside the corner (not client colour), x+5.5 is inside (client
/// colour to within two levels of the fill), and x+10 is solidly
/// inside. The old circular-arc assumption placed the edge at 6.8 px;
/// the continuous corner reaches only ~3.56 px from the corner point.
#[test]
#[serial_test::serial(gpu)]
fn bl2358_cx8_viewports_corner_sampling_at_fractional_offsets() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback, 14 px corners); the acrylic's version follows
    crate::window_acrylic::set_enabled_for_test(false);
    bl2358_cx8_body();
}

/// BL4415 (window acrylic on, the shipped default): the same continuous corner at the acrylic's 22 px (docs/design/window-acrylic/spec.md):
/// the sample positions follow from `window_acrylic::default_window_radius()` and the superellipse, as the 14 px ones did.
#[test]
#[serial_test::serial(gpu)]
fn bl4415_viewports_corner_sampling_at_fractional_offsets_with_the_acrylic() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl2358_cx8_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl2358_cx8_body() {
    use crate::state::WindowId;
    for scale in [1u32, 2] {
        let (w, h) = (960 * scale, 640 * scale);
        let mut s = CompositorState::new(OutputConfig {
            name: "BL2358".into(),
            physical_size: (w, h),
            scale: scale as f64,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        s.cursor_position = (-100.0, -100.0);
        layer(&mut s, 1, ShellKind::DesktopSurface, (0, 0, 960, 640), 1, 255, 0);
        for pixel in s
            .shell_surfaces
            .get_mut(&ShellSurfaceId(1))
            .unwrap()
            .client_pixels
            .as_mut()
            .unwrap()
            .pixels
            .chunks_exact_mut(4)
        {
            pixel.copy_from_slice(&[200, 200, 200, 255]);
        }
        // Window at (100, 100) size (300, 220): bottom-left corner at (100, 320).
        add_window(&mut s, 81, (100, 100), (300, 220), true);
        let ws = s.windows.get_mut(&WindowId(81)).unwrap();
        let r = crate::window_acrylic::default_window_radius();
        assert_eq!(crate::ssd::window_radius(ws), r);
        for pixel in ws.client_pixels.as_mut().unwrap().pixels.chunks_exact_mut(4) {
            pixel.copy_from_slice(&[210, 80, 50, 255]);
        }
        let mut g = gpu(w, h).expect("BL2358 requires native EGL decoration");
        g.frame(&s, true, 0).unwrap();
        assert!(g.gpu_deco && g.scene.has_gpu_decoration());
        let frame = g.read_offscreen().unwrap();

        // Bottom-left corner of window 81 is at logical (100, 320).
        // BL2358: corner center at (114, 306). At y=315 (dy=9), the
        // superellipse |u|^3.2 + |v|^3.2 <= 14^3.2 puts the edge at
        // x≈101.17, so x=101 is outside and x=103 is inside.
        // BL4415: the row 5 px below the corner's centre row, dy = r - 5 from the corner centre (9 at 14 px: y=315), whatever the radius;
        // the edge there is x = 100 + r - (r^e - dy^e)^(1/e) (101.17 at 14 px, 103.61 at 22 px)
        let e = crate::shell::CORNER_EXPONENT as f64;
        let dy = r as f64 - 5.0;
        let edge = 100.0 + r as f64 - ((r as f64).powf(e) - dy.powf(e)).powf(1.0 / e);
        let (x_out, x_in, x_deep) = (edge.floor() as u32, (edge + 4.0).ceil() as u32, (edge + 8.5).ceil() as u32);
        let sample_y: u32 = 315;
        let sample = |lx: u32| -> [u8; 4] {
            let px = lx * scale;
            let py = sample_y * scale;
            let i = ((py * w + px) * 4) as usize;
            [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
        };
        let client_r: i16 = 210;

        // x+2.5 region: at y=315 the superellipse edge is at x≈101.17,
        // so x=101 is outside the continuous corner.
        let outside = sample(x_out);
        assert!(
            (outside[0] as i16 - client_r).unsigned_abs() > 2,
            "BL2358 scale={scale} radius {r}: x+2.5 region ({x_out}) must be outside the corner (not client colour), got {outside:?}"
        );

        // x+5.5 from left edge (106): well inside the continuous corner.
        let edge_inside = sample(x_in);
        assert!(
            (edge_inside[0] as i16 - client_r).unsigned_abs() <= 2,
            "BL2358 scale={scale} radius {r}: x+5.5 ({x_in}) must be inside the corner (client colour ±2), got {edge_inside:?}"
        );

        // x+10 from left edge (110): solidly inside the corner arc.
        let deep_inside = sample(x_deep);
        assert!(
            (deep_inside[0] as i16 - client_r).unsigned_abs() <= 2,
            "BL2358 scale={scale} radius {r}: x+10 ({x_deep}) must be solidly inside (client colour ±2), got {deep_inside:?}"
        );
    }
}

#[test]
#[serial_test::serial(gpu)]
fn bl1223_reversing_focus_keeps_shadow_and_ring_continuous() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback, 14 px corners); bl1223_reversing_focus_keeps_shadow_and_ring_continuous_with_the_acrylic is the shipped default
    crate::window_acrylic::set_enabled_for_test(false);
    bl1223_reversing_focus_keeps_shadow_and_ring_continuous_body();
}

/// BL4415: the same with the window acrylic on (the shipped default): 22 px corners (docs/design/window-acrylic/spec.md).
#[test]
#[serial_test::serial(gpu)]
fn bl1223_reversing_focus_keeps_shadow_and_ring_continuous_with_the_acrylic() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl1223_reversing_focus_keeps_shadow_and_ring_continuous_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl1223_reversing_focus_keeps_shadow_and_ring_continuous_body() {
    for dark in [true, false] {
        for scale in [1, 2] {
            let (w, h) = (960 * scale, 640 * scale);
            let mut state = CompositorState::new(OutputConfig {
                physical_size: (w, h),
                scale: scale as f64,
                ..Default::default()
            });
            state.windows_dark = dark;
            state.cursor_position = (-100.0, -100.0);
            layer(
                &mut state,
                1,
                ShellKind::DesktopSurface,
                (0, 0, 960, 640),
                1,
                255,
                0,
            );
            for pixel in state
                .shell_surfaces
                .get_mut(&ShellSurfaceId(1))
                .unwrap()
                .client_pixels
                .as_mut()
                .unwrap()
                .pixels
                .chunks_exact_mut(4)
            {
                pixel.copy_from_slice(&[200, 200, 200, 255]);
            }
            add_window(&mut state, 71, (100, 100), (300, 220), false);
            add_window(&mut state, 72, (280, 180), (300, 220), true);
            let id = WindowId(72);
            crate::windows::set_focus(&mut state, Some(id));
            for ws in state.windows.values_mut() {
                ws.focus_t = None;
            }
            let mut gpu = gpu(w, h).expect("BL1223 requires native EGL decoration");
            let clock = crate::windows::motion::freeze_clock();
            let frames: Vec<_> = state
                .windows
                .values()
                .map(crate::windows::motion::frame_of)
                .collect();
            let exterior_changes = |before: &[u8], after: &[u8]| {
                before
                    .chunks_exact(4)
                    .zip(after.chunks_exact(4))
                    .enumerate()
                    .filter(|(i, (a, b))| {
                        let x = (*i as u32 % w) as i32 / scale as i32;
                        let y = (*i as u32 / w) as i32 / scale as i32;
                        !frames.iter().any(|f| {
                            x >= f.x
                                && y >= f.y
                                && x < f.x + f.width as i32
                                && y < f.y + f.height as i32
                        }) && a != b
                    })
                    .count()
            };
            crate::windows::set_focus(&mut state, None);
            clock.advance(Duration::from_millis(60));
            for target in [Some(id), None, Some(id)] {
                let mix = crate::windows::motion::shadow_focus_mix(&state.windows[&id]);
                assert!(
                    mix > 0.0 && mix < 1.0,
                    "exercise an interrupted fade: {mix}"
                );
                let cpu_before = capture_screenshot(&state).unwrap();
                gpu.frame(&state, true, 0).unwrap();
                assert!(gpu.gpu_deco && gpu.scene.has_gpu_decoration());
                let gpu_before = gpu.read_offscreen().unwrap();
                crate::windows::set_focus(&mut state, target);
                let cpu_after = capture_screenshot(&state).unwrap();
                gpu.frame(&state, true, 0).unwrap();
                let gpu_after = gpu.read_offscreen().unwrap();
                // The title and controls intentionally change their active styling.
                // Compare every exterior pixel: the shadow and outer ring must stay continuous.
                assert_eq!(
                    exterior_changes(&cpu_before, &cpu_after),
                    0,
                    "dark={dark} scale={scale}: CPU shadow/ring continuity"
                );
                assert_eq!(
                    exterior_changes(&gpu_before, &gpu_after),
                    0,
                    "dark={dark} scale={scale}: GPU shadow/ring continuity"
                );
                assert!(
                    (crate::windows::motion::shadow_focus_mix(&state.windows[&id]) - mix).abs()
                        < 1e-12,
                    "reversal starts at the current elevation"
                );
                let (max, bad) = frame_diff(&gpu_after, &cpu_after, 4);
                assert!(max <= 4 && bad == 0, "CPU/GPU max={max} bad={bad}");
                clock.advance(Duration::from_millis(40));
            }
            clock.advance(Duration::from_millis(1000));
            assert_eq!(
                crate::windows::motion::shadow_focus_mix(&state.windows[&id]),
                1.0
            );
            let active_cpu = capture_screenshot(&state).unwrap();
            gpu.frame(&state, true, 0).unwrap();
            let active_gpu = gpu.read_offscreen().unwrap();
            crate::windows::set_focus(&mut state, None);
            clock.advance(Duration::from_millis(1000));
            assert_eq!(
                crate::windows::motion::shadow_focus_mix(&state.windows[&id]),
                0.0
            );
            let inactive_cpu = capture_screenshot(&state).unwrap();
            gpu.frame(&state, true, 0).unwrap();
            let inactive_gpu = gpu.read_offscreen().unwrap();
            assert!(
                exterior_changes(&active_cpu, &inactive_cpu) > 0,
                "e4 and e3 must have visibly distinct CPU shadows"
            );
            assert!(
                exterior_changes(&active_gpu, &inactive_gpu) > 0,
                "e4 and e3 must have visibly distinct native GPU shadows"
            );
            let (max, bad) = frame_diff(&inactive_gpu, &inactive_cpu, 4);
            assert!(max <= 4 && bad == 0, "settled CPU/GPU max={max} bad={bad}");
            assert_eq!(crate::ssd::window_radius(&state.windows[&id]), crate::window_acrylic::default_window_radius());
        }
    }
}
