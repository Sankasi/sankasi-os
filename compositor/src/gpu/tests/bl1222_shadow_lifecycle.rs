use super::*;

/// Exercise the actual layer compositor, including shadow allocation and damage
/// after close. Native-client pixel tests cover the matching perimeter/row paint.
#[test]
#[serial_test::serial(gpu)]
fn bl1222_all_six_popover_shadows_match_cpu_and_clear_after_close() {
    let cases = [
        ("sankasi-calendar", 320, 670),
        ("sankasi-notifications", 360, 500),
        ("sankasi-battery-menu", 280, 520),
        ("sankasi-user-menu", 280, 336),
        ("sankasi-volume-menu", 240, 384),
        ("sankasi-wifi-menu", 400, 220),
    ];
    for dark in [true, false] {
        let theme = if dark {
            sankasi_ui::theme::Theme::dark()
        } else {
            sankasi_ui::theme::Theme::light()
        };
        let bg = if dark { 24u8 } else { 224 };
        for scale in [1u32, 2] {
            let (w, h) = (960 * scale, 900 * scale);
            let mut renderer =
                gpu(w, h).expect("BL1222 requires headless EGL for shadow lifecycle coverage");
            for (namespace, pw, ph) in cases {
                let mut state = CompositorState::new(OutputConfig {
                    name: "BL1222-shadow".into(),
                    physical_size: (w, h),
                    scale: scale as f64,
                    ..Default::default()
                });
                state.shell_surfaces.clear();
                state.cursor_position = (10_000.0, 10_000.0);
                state.windows_dark = dark;
                state.display_modes.reduced_motion = true;
                state.active_theme.motion.reduce_motion = true;
                state.active_theme.colours.surface = format!(
                    "#{:02x}{:02x}{:02x}",
                    theme.panel[0], theme.panel[1], theme.panel[2]
                );
                crate::layer_shell::register_layer_surface(
                    &mut state,
                    ShellSurfaceId(1),
                    ShellKind::DesktopSurface,
                    Rect {
                        x: 0,
                        y: 0,
                        width: 960,
                        height: 900,
                    },
                    1,
                    0,
                    None,
                    "sankasi-desktop".into(),
                );
                crate::layer_shell::set_layer_buffer(
                    &mut state,
                    ShellSurfaceId(1),
                    ClientBufferPixels {
                        width: w,
                        height: h,
                        scale,
                        pixels: [bg, bg, bg, 255].repeat((w * h) as usize),
                    },
                );
                renderer.frame(&state, true, 0).unwrap();
                let baseline = renderer.read_offscreen().unwrap();
                assert!(crate::state::is_bar_popover_namespace(namespace));
                let rect = Rect {
                    x: 200,
                    y: 80,
                    width: pw,
                    height: ph,
                };
                let tint = theme.token("overlay").unwrap_or(theme.panel);
                let alpha =
                    crate::shell::glass::material_mode_num("popover", "tint_alpha", dark).unwrap();
                let mut panel = tiny_skia::Pixmap::new(pw * scale, ph * scale).unwrap();
                sankasi_toolkit::controls_skia::fill_round_rect(
                    &mut panel,
                    scale as f32,
                    0.0,
                    0.0,
                    pw as f32,
                    ph as f32,
                    10.0,
                    tint,
                    alpha,
                );
                crate::layer_shell::register_layer_surface(
                    &mut state,
                    ShellSurfaceId(2),
                    ShellKind::Launcher,
                    rect,
                    50,
                    0,
                    None,
                    namespace.into(),
                );
                crate::layer_shell::set_layer_buffer(
                    &mut state,
                    ShellSurfaceId(2),
                    ClientBufferPixels {
                        width: panel.width(),
                        height: panel.height(),
                        scale,
                        pixels: panel.data().to_vec(),
                    },
                );
                let layered_before = renderer.layered_frames;
                renderer.frame(&state, true, 0).unwrap();
                assert!(
                    renderer.layered_frames > layered_before,
                    "{namespace}: actual GPU layers must be exercised"
                );
                let actual = renderer.read_offscreen().unwrap();
                let expected = capture_screenshot(&state).unwrap();
                let (left, top) = (rect.x * scale as i32, rect.y * scale as i32);
                let (right, bottom) = (left + (pw * scale) as i32, top + (ph * scale) as i32);
                let mut shadow_pixels = 0;
                // Do not bound the reference comparison by shadow_reach: a bug
                // in that allocation must not hide a cropped tail from this test.
                for y in 0..h as i32 {
                    for x in 0..w as i32 {
                        let in_panel = x >= left && x < right && y >= top && y < bottom;
                        if in_panel
                            && panel
                                .pixel((x - left) as u32, (y - top) as u32)
                                .unwrap()
                                .alpha()
                                != 0
                        {
                            continue;
                        }
                        let p = ((y as u32 * w + x as u32) * 4) as usize;
                        for c in 0..3 {
                            assert!(actual[p + c].abs_diff(expected[p + c]) <= 3,
                                "{namespace} dark={dark} {scale}x: shadow differs from CPU at {x},{y}");
                        }
                        shadow_pixels += usize::from(expected[p..p + 3] != baseline[p..p + 3]);
                    }
                }
                assert!(
                    shadow_pixels > 100,
                    "{namespace}: shadow comparison must not be vacuous"
                );
                let background = actual[((4 * scale * w + 4 * scale) * 4) as usize] as i32;
                let delta = |dy: u32| {
                    let p = (((bottom as u32 + dy * scale) * w + left as u32 + pw * scale / 2) * 4)
                        as usize;
                    background - actual[p] as i32
                };
                assert!(delta(1) > delta(12) && delta(12) >= 1,
                    "{namespace} dark={dark} {scale}x: contact={} ambient={} must both remain distinct", delta(1), delta(12));
                crate::layer_shell::remove_layer_surface(&mut state, ShellSurfaceId(2));
                renderer.frame(&state, true, 0).unwrap();
                let closed = renderer.read_offscreen().unwrap();
                let leftovers = closed
                    .chunks_exact(4)
                    .zip(baseline.chunks_exact(4))
                    .filter(|(a, b)| a != b)
                    .count();
                assert_eq!(leftovers, 0, "{namespace} dark={dark} {scale}x: closing must clear the full ambient tail and corners");
            }
        }
    }
}
