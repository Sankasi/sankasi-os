//! Closing floating windows must clear their complete rounded-frame elevation.
use super::*;
use crate::state::WindowId;
use std::time::{Duration, Instant};

fn settle(state: &mut CompositorState) {
    let at = Instant::now();
    crate::windows::motion::tick_at(state, at);
    crate::windows::motion::tick_at(state, at + Duration::from_secs(5));
    for window in state.windows.values_mut() {
        window.focus_t = None;
    }
    assert!(
        state.overview.is_none(),
        "the close fixture must remain on the floating desktop"
    );
    assert!(state.motion.active.is_empty());
    assert!(
        state.motion.ghosts.is_empty(),
        "production close snapshots must expire"
    );
}

#[test]
#[serial_test::serial(gpu)]
fn bl1223_closing_overlapping_windows_clears_all_corners_and_shadow_tails() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback, 14 px corners); bl1223_closing_overlapping_windows_clears_all_corners_and_shadow_tails_with_the_acrylic is the shipped default
    crate::window_acrylic::set_enabled_for_test(false);
    bl1223_closing_overlapping_windows_clears_all_corners_and_shadow_tails_body();
}

/// BL4415: the same with the window acrylic on (the shipped default): 22 px corners (docs/design/window-acrylic/spec.md).
#[test]
#[serial_test::serial(gpu)]
fn bl1223_closing_overlapping_windows_clears_all_corners_and_shadow_tails_with_the_acrylic() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl1223_closing_overlapping_windows_clears_all_corners_and_shadow_tails_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl1223_closing_overlapping_windows_clears_all_corners_and_shadow_tails_body() {
    for dark in [true, false] {
        for scale in [1u32, 2] {
            let (w, h) = (960 * scale, 640 * scale);
            let mut state = CompositorState::new(OutputConfig {
                name: "BL1223-close".into(),
                physical_size: (w, h),
                scale: scale as f64,
                ..Default::default()
            });
            state.windows_dark = dark;
            state.cursor_position = (10_000.0, 10_000.0);
            state.shell_surfaces.clear();
            layer(
                &mut state,
                1,
                ShellKind::DesktopSurface,
                (0, 0, 960, 640),
                1,
                255,
                0,
            );
            let bg = if dark { 64 } else { 224 };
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
                pixel.copy_from_slice(&[bg, bg, bg, 255]);
            }
            let mut renderer =
                gpu(w, h).expect("BL1223 close lifecycle requires real headless EGL");
            renderer.frame(&state, true, 0).unwrap();
            let desktop = renderer.read_offscreen().unwrap();
            let back = WindowId(7301);
            let front = WindowId(7302);
            add_window(&mut state, back.0, (100, 100), (300, 220), true);
            crate::windows::set_focus(&mut state, Some(back));
            settle(&mut state);
            renderer.frame(&state, true, 0).unwrap();
            let single = renderer.read_offscreen().unwrap();
            add_window(&mut state, front.0, (280, 180), (300, 220), true);
            crate::windows::set_focus(&mut state, Some(front));
            settle(&mut state);
            for id in [back, front] {
                assert_eq!(crate::ssd::window_radius(&state.windows[&id]), crate::window_acrylic::default_window_radius());
            }
            renderer.frame(&state, true, 0).unwrap();
            assert!(
                renderer.gpu_deco && renderer.scene.has_gpu_decoration(),
                "exercise production GPU window decoration"
            );
            let overlapping = renderer.read_offscreen().unwrap();
            let cpu = capture_screenshot(&state).unwrap();
            let (max, bad) = frame_diff(&overlapping, &cpu, 4);
            if max > 4 || bad != 0 {
                for (name, pixels) in [("gpu", &overlapping), ("cpu", &cpu)] {
                    let path = format!("/tmp/cx14-bl1223-close-{name}.png");
                    image::save_buffer(&path, pixels, w, h, image::ColorType::Rgba8).unwrap();
                    eprintln!("BL1223 mismatch {path}");
                }
            }
            assert!(max <= 4 && bad == 0,
                "dark={dark} scale={scale}: all corner/shadow pixels match CPU, max={max}, bad={bad}");
            let edge = crate::ssd::edge_rect(&state.windows[&front]);
            let x = (edge.x as u32 + edge.width / 2) * scale;
            let y = (edge.y as u32 + edge.height + 8) * scale;
            let p = ((y * w + x) * 4) as usize;
            assert!(
                overlapping[p] + 1 < single[p],
                "the overlap must have a visible elevation tail"
            );
            let changed = overlapping
                .chunks_exact(4)
                .zip(single.chunks_exact(4))
                .filter(|(a, b)| a != b)
                .count();
            assert!(changed > 100, "the front window must actually be drawn");

            // Keep the renderer and its damage/history buffers alive. Ordinary
            // content-change frames and production close/motion ticks must remove
            // every corner and ambient pixel without manually clearing caches.
            crate::windows::remove_window(&mut state, front);
            crate::windows::set_focus(&mut state, Some(back));
            settle(&mut state);
            assert!(!state.windows.contains_key(&front));
            renderer.frame(&state, true, 0).unwrap();
            let closed = renderer.read_offscreen().unwrap();
            let leftovers = closed
                .chunks_exact(4)
                .zip(single.chunks_exact(4))
                .filter(|(a, b)| a != b)
                .count();
            assert_eq!(leftovers, 0, "dark={dark} scale={scale}: closing the front window restores the exact back-window frame");
            crate::windows::remove_window(&mut state, back);
            settle(&mut state);
            assert!(state.windows.is_empty());
            renderer.frame(&state, true, 0).unwrap();
            let empty = renderer.read_offscreen().unwrap();
            let leftovers = empty
                .chunks_exact(4)
                .zip(desktop.chunks_exact(4))
                .filter(|(a, b)| a != b)
                .count();
            assert_eq!(
                leftovers, 0,
                "dark={dark} scale={scale}: closing both windows restores every desktop pixel"
            );
        }
    }
}
