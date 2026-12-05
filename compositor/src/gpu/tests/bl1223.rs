//! BL1223: clicking the current floating window must not flatten its e4 shadow
//! or restart an in-flight focus fade. Compare actual CPU and GPU frames.
use super::*;
use crate::state::WindowId;
use std::time::Duration;

#[test]
#[serial_test::serial(gpu)]
fn bl1223_repeated_focus_preserves_floating_elevation_and_the_rendered_fade() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback, 14 px corners); bl1223_repeated_focus_preserves_floating_elevation_and_the_rendered_fade_with_the_acrylic is the shipped default
    crate::window_acrylic::set_enabled_for_test(false);
    bl1223_repeated_focus_preserves_floating_elevation_and_the_rendered_fade_body();
}

/// BL4415: the same with the window acrylic on (the shipped default): 22 px corners (docs/design/window-acrylic/spec.md).
#[test]
#[serial_test::serial(gpu)]
fn bl1223_repeated_focus_preserves_floating_elevation_and_the_rendered_fade_with_the_acrylic() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl1223_repeated_focus_preserves_floating_elevation_and_the_rendered_fade_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl1223_repeated_focus_preserves_floating_elevation_and_the_rendered_fade_body() {
    for dark in [true, false] {
        for scale in [1u32, 2] {
            let (w, h) = (960 * scale, 640 * scale);
            let mut state = CompositorState::new(OutputConfig {
                name: "BL1223-repeat-focus".into(),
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
            for p in state
                .shell_surfaces
                .get_mut(&ShellSurfaceId(1))
                .unwrap()
                .client_pixels
                .as_mut()
                .unwrap()
                .pixels
                .chunks_exact_mut(4)
            {
                p.copy_from_slice(&[200, 200, 200, 255]);
            }
            add_window(&mut state, 71, (100, 100), (300, 220), false);
            add_window(&mut state, 72, (280, 180), (300, 220), true);
            let id = WindowId(72);
            crate::windows::set_focus(&mut state, Some(id));
            assert_eq!(state.focused_window, Some(id));
            let mut gpu = gpu(w, h).expect("BL1223 requires headless EGL to verify GPU decoration");
            let _clock = crate::windows::motion::freeze_clock();
            for elapsed in [None, Some(Duration::from_millis(80))] {
                for ws in state.windows.values_mut() {
                    ws.focus_t = None;
                }
                let ws = state.windows.get_mut(&id).unwrap();
                ws.focus_ms = 220;
                ws.focus_t = elapsed.map(|d| crate::windows::motion::now() - d);
                let stamp = ws.focus_t;
                let duration = ws.focus_ms;
                state.animation_trace.clear();
                let before_cpu = capture_screenshot(&state).unwrap();
                gpu.frame(&state, true, 0).unwrap();
                assert!(
                    gpu.gpu_deco && gpu.scene.has_gpu_decoration(),
                    "use the production GPU decoration path"
                );
                let before_gpu = gpu.read_offscreen().unwrap();
                crate::windows::set_focus(&mut state, Some(id));
                let after_cpu = capture_screenshot(&state).unwrap();
                gpu.frame(&state, true, 0).unwrap();
                let after_gpu = gpu.read_offscreen().unwrap();
                let changed = |a: &[u8], b: &[u8]| {
                    a.chunks_exact(4)
                        .zip(b.chunks_exact(4))
                        .filter(|(a, b)| a != b)
                        .count()
                };
                assert_eq!(changed(&before_cpu, &after_cpu), 0,
                    "dark={dark} scale={scale} elapsed={elapsed:?}: re-focusing the active floating window must preserve its shadow, ring and client pixels");
                assert_eq!(changed(&before_gpu, &after_gpu), 0,
                    "dark={dark} scale={scale} elapsed={elapsed:?}: GPU elevation must also stay unchanged");
                assert_eq!(
                    state.windows[&id].focus_t, stamp,
                    "keep the original fade clock"
                );
                assert_eq!(
                    state.windows[&id].focus_ms, duration,
                    "keep the resolved fade duration"
                );
                assert!(
                    state.animation_trace.is_empty(),
                    "an unchanged focus target must not report a new focus animation"
                );
                assert_eq!(crate::ssd::window_radius(&state.windows[&id]), crate::window_acrylic::default_window_radius());
                assert_eq!(crate::windows::stacking_order(&state).last(), Some(&id));
                let (max, bad) = frame_diff(&after_gpu, &after_cpu, 4);
                assert!(
                    max <= 4 && bad == 0,
                    "CPU/GPU agreement: max={max}, bad={bad}"
                );
            }
        }
    }
}

#[test]
#[serial_test::serial(gpu)]
fn bl1223_reversing_focus_preserves_the_visible_gpu_shadow_profile() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback, 14 px corners); bl1223_reversing_focus_preserves_the_visible_gpu_shadow_profile_with_the_acrylic is the shipped default
    crate::window_acrylic::set_enabled_for_test(false);
    bl1223_reversing_focus_preserves_the_visible_gpu_shadow_profile_body();
}

/// BL4415 / BL4435: the same with the window acrylic on (the shipped default): 22 px corners (docs/design/window-acrylic/spec.md), the GPU
/// and CPU frames within 4 levels (the window behind keeps the parts its acrylic blurs painted on both paths, BL4434).
#[test]
#[serial_test::serial(gpu)]
fn bl1223_reversing_focus_preserves_the_visible_gpu_shadow_profile_with_the_acrylic() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl1223_reversing_focus_preserves_the_visible_gpu_shadow_profile_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl1223_reversing_focus_preserves_the_visible_gpu_shadow_profile_body() {
    for dark in [true, false] {
        for scale in [1u32, 2] {
            let clock = crate::windows::motion::freeze_clock();
            let (w, h) = (960 * scale, 640 * scale);
            let mut state = CompositorState::new(OutputConfig {
                name: "BL1223-reverse-focus".into(), physical_size: (w, h),
                scale: scale as f64, ..Default::default()
            });
            state.windows_dark = dark;
            state.cursor_position = (-100.0, -100.0);
            layer(&mut state, 1, ShellKind::DesktopSurface, (0, 0, 960, 640), 1, 255, 0);
            for p in state.shell_surfaces.get_mut(&ShellSurfaceId(1)).unwrap()
                .client_pixels.as_mut().unwrap().pixels.chunks_exact_mut(4) {
                p.copy_from_slice(&[200, 200, 200, 255]);
            }
            // Keep 50 px of real overlap while leaving isolated shadow
            // probes 250 px from the other frame. Intersecting penumbras have
            // order-dependent rounding, distinct from an elevation jump.
            add_window(&mut state, 71, (100, 100), (400, 220), false);
            add_window(&mut state, 72, (450, 180), (400, 220), true);
            crate::windows::set_focus(&mut state, Some(WindowId(72)));
            for ws in state.windows.values_mut() { ws.focus_t = None; }
            crate::windows::set_focus(&mut state, Some(WindowId(71)));
            let duration = state.windows[&WindowId(71)].focus_ms;
            assert!(duration > 0);
            clock.advance(Duration::from_millis(duration as u64 / 3));
            let mut gpu = gpu(w, h).expect("BL1223 reversal requires headless EGL");
            let mut frames = Vec::new();
            let mut cpu_frames = Vec::new();
            for reverse in [false, true] {
                if reverse { crate::windows::set_focus(&mut state, Some(WindowId(72))); }
                let cpu = capture_screenshot(&state).unwrap();
                gpu.frame(&state, true, 0).unwrap();
                assert!(gpu.gpu_deco && gpu.scene.has_gpu_decoration());
                let frame = gpu.read_offscreen().unwrap();
                let (max, bad) = frame_diff(&frame, &cpu, 4);
                assert!(max <= 4 && bad == 0,
                    "dark={dark} scale={scale} reverse={reverse}: CPU/GPU max={max}, bad={bad}");
                frames.push(frame);
                cpu_frames.push(cpu);
            }
            for (phase, frame) in ["before", "after"].into_iter().zip(&frames) {
                image::save_buffer(format!("/tmp/pc1-cx4-bl1223-reversal-{dark}-{scale}-{phase}.png"),
                    frame, w, h, image::ColorType::Rgba8).unwrap();
            }
            let mut measured = 0;
            for (x, bottom) in [(200, 320), (750, 400)] {
                for y in bottom + 4..bottom + 100 {
                    let index = ((y * scale * w + x * scale) * 4) as usize;
                    measured += usize::from(frames[0][index] < 200);
                    for channel in 0..3 {
                        assert!(frames[0][index + channel].abs_diff(frames[1][index + channel]) <= 1,
                            "dark={dark} scale={scale}: interrupted focus changed the GPU shadow at {x},{y}, channel {channel}: {} -> {}; CPU {} -> {}",
                            frames[0][index + channel], frames[1][index + channel],
                            cpu_frames[0][index + channel], cpu_frames[1][index + channel]);
                    }
                }
            }
            assert!(measured > 40, "compare real GPU shadow falloff");
            for ws in state.windows.values() { assert_eq!(crate::ssd::window_radius(ws), crate::window_acrylic::default_window_radius()); }
        }
    }
}

#[test]
#[serial_test::serial(gpu)]
fn bl1223_flush_layouts_drop_elevation_and_restore_floating_corners_and_shadow() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback, 14 px corners); bl1223_flush_layouts_drop_elevation_and_restore_floating_corners_and_shadow_with_the_acrylic is the shipped default
    crate::window_acrylic::set_enabled_for_test(false);
    bl1223_flush_layouts_drop_elevation_and_restore_floating_corners_and_shadow_body();
}

/// BL4415: the same with the window acrylic on (the shipped default): 22 px corners (docs/design/window-acrylic/spec.md).
#[test]
#[serial_test::serial(gpu)]
fn bl1223_flush_layouts_drop_elevation_and_restore_floating_corners_and_shadow_with_the_acrylic() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl1223_flush_layouts_drop_elevation_and_restore_floating_corners_and_shadow_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl1223_flush_layouts_drop_elevation_and_restore_floating_corners_and_shadow_body() {
    use crate::windows::motion::{freeze_clock, now, ShadowStyle};
    let _clock = freeze_clock();
    for scale in [1u32, 2] {
        let (w, h) = (720 * scale, 520 * scale);
        let mut state = CompositorState::new(OutputConfig {
            name: "BL1223-flush-restore".into(), physical_size: (w, h),
            scale: scale as f64, ..Default::default()
        });
        state.cursor_position = (-100.0, -100.0);
        layer(&mut state, 1, ShellKind::DesktopSurface, (0, 0, 720, 520), 1, 255, 0);
        for p in state.shell_surfaces.get_mut(&ShellSurfaceId(1)).unwrap()
            .client_pixels.as_mut().unwrap().pixels.chunks_exact_mut(4) {
            p.copy_from_slice(&[200, 200, 200, 255]);
        }
        add_window(&mut state, 71, (60, 90), (240, 160), false);
        add_window(&mut state, 72, (240, 170), (260, 180), true);
        let id = WindowId(72);
        for ws in state.windows.values_mut() { ws.focus_t = None; }
        let mut gpu = gpu(w, h).expect("BL1223 requires production EGL decoration rendering");
        let pixel = |frame: &[u8], x: u32, y: u32| {
            let i = ((y * scale * w + x * scale) * 4) as usize;
            [frame[i], frame[i + 1], frame[i + 2]]
        };
        // The overlapping back window remains in the scene, including its shadow.
        state.windows.get_mut(&id).unwrap().minimized = true;
        let background = capture_screenshot(&state).unwrap();
        state.windows.get_mut(&id).unwrap().minimized = false;
        let mut floating = None;
        for layout in ["floating", "maximized", "tiled", "fullscreen", "restored"] {
            let ws = state.windows.get_mut(&id).unwrap();
            ws.maximized = layout == "maximized";
            ws.tiled = layout == "tiled";
            ws.fullscreen = layout == "fullscreen";
            // A still-running focus transfer must not keep a flush layout's tail.
            ws.focus_t = Some(now() - Duration::from_millis(80));
            ws.focus_ms = 220;
            let flush = matches!(layout, "maximized" | "tiled" | "fullscreen");
            let look = crate::shell::SsdLook::for_state(&state);
            let ws = &state.windows[&id];
            if flush {
                assert_eq!(crate::ssd::window_radius(ws), 0);
                if ws.fullscreen { assert_eq!(crate::ssd::titlebar_rect(ws).height, 0, "fullscreen has no stale server title bar"); }
                assert!(ShadowStyle::of(ws, &look).layers.is_empty(), "{layout} must not allocate floating elevation");
                if let Some(deco) = crate::gpu::layers::window_deco(ws, scale, &look) {
                    let edge = crate::ssd::edge_rect(ws);
                    assert_eq!(deco.at, (edge.x * scale as i32, edge.y * scale as i32), "flush focus fade must not retain the e4 allocation");
                    assert_eq!(deco.size, (edge.width * scale, edge.height * scale));
                }
            } else {
                assert_eq!(crate::ssd::window_radius(ws), crate::window_acrylic::default_window_radius());
                assert!(!ShadowStyle::of(ws, &look).layers.is_empty());
            }
            let cpu = capture_screenshot(&state).unwrap();
            gpu.force_whole();
            gpu.frame(&state, true, 0).unwrap();
            assert!(gpu.gpu_deco && gpu.scene.has_gpu_decoration());
            let frame = gpu.read_offscreen().unwrap();
            let (max, bad) = frame_diff(&frame, &cpu, 4);
            assert!(max <= 4 && bad == 0, "{layout} scale={scale}: CPU/GPU max={max}, bad={bad}");
            if flush {
                for y in 354..390 {
                    assert_eq!(pixel(&cpu, 440, y), pixel(&background, 440, y), "{layout}: no CPU shadow below a flush frame");
                    assert_eq!(pixel(&frame, 440, y), pixel(&background, 440, y), "{layout}: no GPU shadow below a flush frame");
                }
            } else if layout == "floating" {
                assert!(pixel(&cpu, 440, 360)[0] < pixel(&background, 440, 360)[0] - 3, "the floating window has actual visible elevation");
                floating = Some(frame);
            } else {
                assert!(&frame == floating.as_ref().unwrap(), "restoring floating layout must restore its exact corners and shadow");
            }
        }
    }
}

#[test]
#[serial_test::serial(gpu)]
fn bl1223_reversing_focus_preserves_gpu_shadow_depth_and_cpu_parity() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback, 14 px corners); bl1223_reversing_focus_preserves_gpu_shadow_depth_and_cpu_parity_with_the_acrylic is the shipped default
    crate::window_acrylic::set_enabled_for_test(false);
    bl1223_reversing_focus_preserves_gpu_shadow_depth_and_cpu_parity_body();
}

/// BL4415 / BL4435: the same with the window acrylic on (the shipped default): 22 px corners (docs/design/window-acrylic/spec.md), the GPU
/// and CPU frames within 4 levels (the window behind keeps the parts its acrylic blurs painted on both paths, BL4434).
#[test]
#[serial_test::serial(gpu)]
fn bl1223_reversing_focus_preserves_gpu_shadow_depth_and_cpu_parity_with_the_acrylic() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl1223_reversing_focus_preserves_gpu_shadow_depth_and_cpu_parity_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl1223_reversing_focus_preserves_gpu_shadow_depth_and_cpu_parity_body() {
    for dark in [true, false] {
        for scale in [1u32, 2] {
            let (w, h) = (960 * scale, 640 * scale);
            let mut state = CompositorState::new(OutputConfig {
                name: "BL1223-reverse-focus".into(), physical_size: (w, h),
                scale: scale as f64, ..Default::default()
            });
            state.windows_dark = dark;
            state.cursor_position = (-100.0, -100.0);
            layer(&mut state, 1, ShellKind::DesktopSurface, (0, 0, 960, 640), 1, 255, 0);
            for p in state.shell_surfaces.get_mut(&ShellSurfaceId(1)).unwrap()
                .client_pixels.as_mut().unwrap().pixels.chunks_exact_mut(4) {
                p.copy_from_slice(&[240, 240, 240, 255]);
            }
            add_window(&mut state, 71, (100, 100), (300, 220), false);
            add_window(&mut state, 72, (280, 180), (300, 220), false);
            let mut gpu = gpu(w, h).expect("BL1223 requires headless EGL to verify focus reversal");
            let clock = crate::windows::motion::freeze_clock();
            crate::windows::set_focus(&mut state, Some(WindowId(71)));
            for ws in state.windows.values_mut() { ws.focus_t = None; }
            crate::windows::set_focus(&mut state, Some(WindowId(72)));
            let duration = state.windows[&WindowId(72)].focus_ms;
            assert!(duration > 1, "the focus policy must supply an animated fade");
            clock.advance(Duration::from_millis((duration / 3) as u64));
            let render = |gpu: &mut GpuCompositor, state: &CompositorState| {
                let cpu = capture_screenshot(state).unwrap();
                gpu.frame(state, true, 0).unwrap();
                assert!(gpu.gpu_deco && gpu.scene.has_gpu_decoration());
                let frame = gpu.read_offscreen().unwrap();
                let (max, bad) = frame_diff(&frame, &cpu, 4);
                if bad > 0 {
                    for (i, (g, c)) in frame.chunks_exact(4).zip(cpu.chunks_exact(4)).enumerate()
                        .filter(|(_, (g, c))| (0..3).any(|channel| g[channel].abs_diff(c[channel]) > 4)).take(12) {
                        eprintln!("parity pixel ({}, {}): gpu={g:?} cpu={c:?}", i as u32 % w, i as u32 / w);
                    }
                }
                assert!(max <= 4 && bad == 0,
                    "dark={dark} scale={scale}: CPU/GPU max={max}, bad={bad}");
                frame
            };
            let before = render(&mut gpu, &state);
            let depths = [71, 72].map(|id| crate::windows::motion::shadow_focus_mix(&state.windows[&WindowId(id)]));
            assert!(depths.iter().all(|t| *t > 0.0 && *t < 1.0), "reverse real in-flight fades: duration={duration}, depths={depths:?}");
            crate::windows::set_focus(&mut state, Some(WindowId(71)));
            let after = render(&mut gpu, &state);
            if scale == 1 {
                for (phase, frame) in [("before", &before), ("after", &after)] {
                    image::save_buffer(format!("/tmp/pc1-cx11-bl1223-reverse-{}-{dark}-{phase}.png", std::process::id()),
                        frame, w, h, image::ColorType::Rgba8).unwrap();
                }
            }
            for (index, id, x) in [(0, 71, 140u32), (1, 72, 540u32)] {
                let ws = &state.windows[&WindowId(id)];
                assert!((crate::windows::motion::shadow_focus_mix(ws) - depths[index]).abs() < 1e-6);
                let edge = crate::ssd::edge_rect(ws);
                let bottom = (edge.y + edge.height as i32) as u32;
                let mut visible = 0;
                for distance in 4..70 {
                    let i = ((((bottom + distance) * scale) * w + x * scale) * 4) as usize;
                    visible += usize::from(before[i] < 238);
                    assert!((0..3).all(|c| before[i + c].abs_diff(after[i + c]) <= 1),
                        "dark={dark} scale={scale} window={id} distance={distance}: GPU elevation jumped");
                }
                assert!(visible > 20, "compare visible shadows, not untouched wallpaper");
                assert_eq!(crate::ssd::window_radius(ws), crate::window_acrylic::default_window_radius());
            }
            // The exposed side border belongs to the same window before and
            // after a focus/stacking reversal. Its colour must remain continuous.
            for id in [71, 72] {
                let ws = &state.windows[&WindowId(id)];
                let edge = crate::ssd::edge_rect(ws);
                let x = if id == 71 { edge.x } else { edge.x + edge.width as i32 - 1 };
                for dy in 40..140 {
                    let i = ((((ws.geometry.y + dy) as u32 * scale) * w + x as u32 * scale) * 4) as usize;
                    assert!((0..3).all(|c| before[i + c].abs_diff(after[i + c]) <= 1),
                        "dark={dark} scale={scale} window={id} border y={dy}: reversing focus changed {:?} to {:?}",
                        &before[i..i+3], &after[i..i+3]);
                }
            }
            // Reuse the renderer across another rapid reversal, exercising its
            // decoration caches with a different starting depth.
            clock.advance(Duration::from_millis((duration / 5).max(1) as u64));
            crate::windows::set_focus(&mut state, Some(WindowId(72)));
            crate::windows::set_focus(&mut state, Some(WindowId(71)));
            let _ = render(&mut gpu, &state);
            clock.advance(Duration::from_millis(duration as u64 + 1));
            let _ = render(&mut gpu, &state);
            assert_eq!(crate::windows::motion::shadow_focus_mix(&state.windows[&WindowId(71)]), 1.0);
            assert_eq!(crate::windows::motion::shadow_focus_mix(&state.windows[&WindowId(72)]), 0.0);
        }
    }
}
