//! Pointer/focus state changes must repaint the actual cached native GPU controls.
use super::*;
use crate::{ssd, state::WindowId, windows};

fn cap(frame: &[u8], width: u32, button: Rect, scale: u32) -> [u8; 3] {
    let (cx, cy) = (
        button.x + button.width as i32 / 2,
        button.y + button.height as i32 / 2,
    );
    let mut channels = [Vec::new(), Vec::new(), Vec::new()];
    // A colored cap above the glyph avoids mistaking a dark hover glyph or
    // cursor hotspot for the button's fill. All coordinates derive from SSD.
    for y in (cy - 5) * scale as i32..(cy - 3) * scale as i32 {
        for x in (cx - 2) * scale as i32..(cx + 3) * scale as i32 {
            let offset = (y as usize * width as usize + x as usize) * 4;
            for c in 0..3 {
                channels[c].push(frame[offset + c]);
            }
        }
    }
    channels.map(|mut values| {
        values.sort_unstable();
        values[values.len() / 2]
    })
}
fn lum(p: [u8; 3]) -> f64 {
    p[0] as f64 * 0.2126 + p[1] as f64 * 0.7152 + p[2] as f64 * 0.0722
}
fn distance(a: [u8; 3], b: [u8; 3]) -> f64 {
    a.into_iter()
        .zip(b)
        .map(|(a, b)| (a as f64 - b as f64).powi(2))
        .sum::<f64>()
        .sqrt()
}

#[test]
#[serial_test::serial(gpu)]
fn bl666_native_controls_brighten_on_pointer_hover_and_mute_after_real_focus_changes() {
    let _home = crate::home_guard();
    for dark in [true, false] {
        for scale in [1, 2] {
            let (width, height) = (960 * scale, 480 * scale);
            let mut state = CompositorState::new(OutputConfig {
                physical_size: (width, height),
                scale: scale as f64,
                ..Default::default()
            });
            state.windows_dark = dark;
            state.display_modes.reduced_motion = true;
            layer(
                &mut state,
                1,
                ShellKind::DesktopSurface,
                (0, 0, 960, 480),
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
            add_window(&mut state, 71, (80, 120), (320, 240), true);
            add_window(&mut state, 72, (520, 120), (320, 240), false);
            let id = WindowId(71);
            windows::set_focus(&mut state, Some(id));
            state.motion.active.clear();
            state.retained.entering.clear();
            let buttons = ssd::button_rects(&state.windows[&id]);
            let mut gpu = gpu(width, height).expect("BL666 requires native surfaceless EGL");
            let mut samples = Vec::new();
            let mut backgrounds = Vec::new();
            for phase in 0..4 {
                let pointer = match phase {
                    1 => (
                        buttons[2].x + buttons[2].width as i32 / 2,
                        buttons[2].y + buttons[2].height as i32 / 2,
                    ),
                    2 => {
                        windows::set_focus(&mut state, Some(WindowId(72)));
                        (600, 200)
                    }
                    _ => {
                        windows::set_focus(&mut state, Some(id));
                        (200, 200)
                    }
                };
                state.cursor_position = (pointer.0 as f64, pointer.1 as f64);
                windows::update_hover(&mut state, pointer.0, pointer.1);
                assert_eq!(state.windows[&id].focused, phase != 2);
                assert_eq!(state.windows[&id].hovered_button, (phase == 1).then_some(2));
                let cpu = capture_screenshot(&state).unwrap();
                gpu.frame(&state, true, 0).unwrap();
                assert!(gpu.gpu_deco && gpu.scene.has_gpu_decoration());
                let native = gpu.read_offscreen().unwrap();
                let colors = buttons.map(|button| {
                    let a = cap(&cpu, width, button, scale);
                    let b = cap(&native, width, button, scale);
                    assert!(a.into_iter().zip(b).all(|(a,b)| a.abs_diff(b) <= 3),
                        "CPU/native control mismatch dark={dark} scale={scale} phase={phase}: {a:?} vs {b:?}");
                    b
                });
                let bar = ssd::titlebar_rect(&state.windows[&id]);
                let x = (bar.x + bar.width as i32 / 2) * scale as i32;
                let y = (bar.y + 8) * scale as i32;
                let offset = (y as usize * width as usize + x as usize) * 4;
                backgrounds.push(native[offset..offset + 3].try_into().unwrap());
                samples.push(colors);
            }
            assert_eq!(
                samples[0], samples[3],
                "restored focus must restore cached active controls"
            );
            for i in 0..3 {
                assert!(lum(samples[1][i]) > lum(samples[0][i]) + 5.0,
                    "native hover must visibly brighten control {i}: dark={dark} scale={scale}, samples={samples:?}");
                assert!(
                    distance(samples[0][i], samples[2][i]) > 12.0,
                    "losing focus must change the actual control pixels"
                );
                if dark {
                    // BL3822: the dark active bar is the chrome's 0.52 glass and the inactive bar stays the 0.88 thin one, so the bars' own backgrounds differ and a
                    // distance to each background no longer compares like with like; the inactive controls are the muted ones: less saturated than the active ones
                    let chroma = |c: [u8; 3]| *c.iter().max().unwrap() as i32 - *c.iter().min().unwrap() as i32;
                    assert!(chroma(samples[2][i]) < chroma(samples[0][i]), "inactive controls must be muted (less saturated) in the dark theme: {samples:?}");
                } else {
                    assert!(
                        distance(samples[2][i], backgrounds[2])
                            < distance(samples[0][i], backgrounds[0]) * 0.9,
                        "inactive controls must have less contrast in both window themes"
                    );
                }
            }
        }
    }
}
