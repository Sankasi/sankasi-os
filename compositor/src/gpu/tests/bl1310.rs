//! BL1310 extends the rendered §3.3 check to client-owned header rows and HiDPI.
use super::bl1345::{picture, settle, standard, Environment};
use super::*;
use crate::{ssd, state::WindowId, windows};
use std::time::Duration;

fn export(dark: bool, ms: u64, w: u32, h: u32, pixels: &[u8]) {
    if let Some(dir) = std::env::var_os("BL1310_EVIDENCE_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        let name = format!("{}-2x-gpu-{ms:03}.png", if dark { "dark" } else { "light" });
        image::save_buffer(
            std::path::Path::new(&dir).join(name),
            pixels,
            w,
            h,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}

#[test]
#[serial_test::serial(gpu)]
fn bl1310_unified_focus_pixels_fit_standard_140ms_at_native_and_hidpi_scale() {
    let _home = crate::home_guard();
    let _environment = Environment::new();
    let ids = [WindowId(13100), WindowId(13101)];
    let mut results = Vec::new();
    for scale in [1u32, 2] {
        for dark in [true, false] {
            for use_gpu in [false, true] {
                let (w, h) = (640 * scale, 480 * scale);
                let mut s = CompositorState::new(OutputConfig {
                    physical_size: (w, h),
                    scale: scale as f64,
                    ..Default::default()
                });
                s.windows_dark = dark;
                s.cursor_position = (630.0, 470.0);
                s.display_modes.reduced_transparency = true;
                layer(
                    &mut s,
                    1310,
                    ShellKind::DesktopSurface,
                    (0, 0, 640, 480),
                    1,
                    255,
                    0,
                );
                s.shell_surfaces
                    .get_mut(&ShellSurfaceId(1310))
                    .unwrap()
                    .client_pixels
                    .as_mut()
                    .unwrap()
                    .pixels = [35, 42, 48, 255].repeat(1280 * 960);
                s.retained.entering.clear();
                add_window(&mut s, ids[0].0, (40, 100), (220, 140), false);
                add_window(&mut s, ids[1].0, (350, 260), (220, 140), false);
                s.focused_window = None;
                for ws in s.windows.values_mut() {
                    ws.focused = false;
                    ws.focus_t = None;
                    ws.focus_from = None;
                    ws.chrome = false;
                    ws.unified_title = Some(ssd::UNIFIED_INSET);
                }
                s.motion.active.clear();
                s.motion.seen.extend(ids);
                let clock = windows::motion::freeze_clock();
                let mut g = gpu(w, h).expect("BL1310 requires real headless EGL");
                settle(&mut s, &clock, ids[1]);
                let end = picture(&s, &mut g, use_gpu);
                settle(&mut s, &clock, ids[0]);
                let start = picture(&s, &mut g, use_gpu);
                assert!(
                    picture(&s, &mut g, use_gpu) == start,
                    "fixture must be at rest"
                );
                if use_gpu && scale == 2 {
                    export(dark, 0, w, h, &start);
                    export(dark, 140, w, h, &end);
                }
                let mut controls = Vec::new();
                let mut content = Vec::new();
                for id in ids {
                    let ws = &s.windows[&id];
                    let (zone, _, _, _) = crate::shell::unified_controls_image(
                        ws,
                        scale,
                        &crate::shell::SsdLook::for_state(&s),
                    )
                    .expect("must exercise unified client headers");
                    // Everything except the compositor's reserved control zone
                    // belongs to the client, including the rest of the header.
                    let r = ws.geometry;
                    for y in (r.y + 16) * scale as i32..(r.y + r.height as i32 - 16) * scale as i32
                    {
                        for x in
                            (r.x + 16) * scale as i32..(r.x + r.width as i32 - 16) * scale as i32
                        {
                            let in_controls = x >= zone.x * scale as i32
                                && x < (zone.x + zone.width as i32) * scale as i32
                                && y >= zone.y * scale as i32
                                && y < (zone.y + zone.height as i32) * scale as i32;
                            if !in_controls {
                                for c in 0..3 {
                                    content.push(((y as u32 * w + x as u32) * 4 + c) as usize);
                                }
                            }
                        }
                    }
                    for y in zone.y * scale as i32..(zone.y + zone.height as i32) * scale as i32 {
                        for x in zone.x * scale as i32..(zone.x + zone.width as i32) * scale as i32
                        {
                            for c in 0..3 {
                                controls.push(((y as u32 * w + x as u32) * 4 + c) as usize);
                            }
                        }
                    }
                }
                let changed: Vec<_> = controls
                    .iter()
                    .copied()
                    .filter(|&i| start[i].abs_diff(end[i]) >= 8)
                    .collect();
                assert!(
                    changed.len() > 200,
                    "must measure actual control palette pixels"
                );
                let rects = ids.map(|id| s.windows[&id].geometry);
                windows::set_focus(&mut s, Some(ids[1]));
                assert!(picture(&s, &mut g, use_gpu) == start, "focus jumped at t=0");
                let mut frames = Vec::new();
                let mut elapsed = 0;
                for ms in [10, 25, 45, 70, 100, 125, 139, 140, 180] {
                    clock.advance(Duration::from_millis(ms - elapsed));
                    elapsed = ms;
                    let pixels = picture(&s, &mut g, use_gpu);
                    if use_gpu && scale == 2 && ms == 25 {
                        export(dark, ms, w, h, &pixels);
                    }
                    assert_eq!(ids.map(|id| s.windows[&id].geometry), rects);
                    assert!(content.iter().all(|&i| pixels[i] == start[i]),
                        "client body/header moved or scaled: scale={scale} dark={dark} gpu={use_gpu} ms={ms}");
                    assert!(
                        controls
                            .iter()
                            .all(|&i| start[i] != end[i] || pixels[i].abs_diff(start[i]) <= 1),
                        "stationary control pixels changed"
                    );
                    if ms >= 140 {
                        assert!(pixels == end, "unified focus must settle by 140ms");
                    } else {
                        frames.push((ms, pixels));
                    }
                }
                let score = |duration: u32, linear: bool| -> u64 {
                    frames
                        .iter()
                        .map(|(ms, frame)| {
                            let x = (*ms as f64 / duration as f64).min(1.0);
                            let t = if linear { x } else { standard(x) };
                            changed
                                .iter()
                                .map(|&i| {
                                    let expected =
                                        (start[i] as f64 + (end[i] as f64 - start[i] as f64) * t)
                                            .round() as i32;
                                    let error = frame[i] as i32 - expected;
                                    (error * error) as u64
                                })
                                .sum::<u64>()
                        })
                        .sum()
                };
                let duration = (100..=180).min_by_key(|&d| score(d, false)).unwrap();
                assert!(
                    (139..=141).contains(&duration),
                    "pixel-derived duration={duration} scale={scale} dark={dark} gpu={use_gpu}"
                );
                assert!(
                    score(140, false) * 8 < score(140, true),
                    "must fit standard rather than linear ease"
                );
                assert!(
                    score(140, false) <= changed.len() as u64 * frames.len() as u64 * 2,
                    "unified controls must cross-fade endpoint pixels"
                );
                results.push(serde_json::json!({"scale":scale,"dark":dark,"gpu":use_gpu,
                    "duration_ms":duration,"channels":changed.len(),"standard_squared_error":score(140,false),
                    "linear_squared_error":score(140,true)}));
                windows::set_focus(&mut s, Some(ids[0]));
                clock.advance(Duration::from_millis(45));
                let interrupted = picture(&s, &mut g, use_gpu);
                windows::set_focus(&mut s, Some(ids[1]));
                assert!(
                    picture(&s, &mut g, use_gpu) == interrupted,
                    "unified focus reversal jumped"
                );
                clock.advance(Duration::from_millis(140));
                assert!(
                    picture(&s, &mut g, use_gpu) == end,
                    "reversal did not settle"
                );
                s.display_modes.reduced_motion = true;
                windows::set_focus(&mut s, Some(ids[0]));
                assert!(
                    picture(&s, &mut g, use_gpu) == start,
                    "reduced motion must present endpoint immediately"
                );
            }
        }
    }
    eprintln!(
        "BL1310 rendered measurements: {}",
        serde_json::to_string(&results).unwrap()
    );
    if let Some(dir) = std::env::var_os("BL1310_EVIDENCE_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join("measured.json"),
            serde_json::to_vec_pretty(&results).unwrap(),
        )
        .unwrap();
    }
}
