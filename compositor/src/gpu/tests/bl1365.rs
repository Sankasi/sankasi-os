//! §8: inspect actual floating-window elevation on the shipped dark backdrops.
use super::*;
use crate::{ssd, state::WindowId, windows};

fn focus(s: &mut CompositorState, id: WindowId, active: bool) {
    windows::set_focus(s, active.then_some(id));
    for ws in s.windows.values_mut() {
        ws.focus_t = None;
        ws.focus_from = None;
    }
}

fn reference(
    s: &CompositorState,
    id: WindowId,
    backdrop: &[u8],
    active: bool,
    scale: u32,
) -> Vec<u8> {
    // Independent §8 reference: do not ask SsdLook which focus state to use.
    // BL2226 supersedes the BL1686 four-layer stacks: e4 and e3 are a contact and an ambient layer (dark alphas)
    let layers: &[(f64, f64, f64)] = if active {
        // BL4257: e4 dark (y_dark / blur_dark: contact 2/3/0.30, ambient 28/64/0.42) and the inactive e1 (contact 1/2/0.18, ambient 4/12/0.16)
        &[(2.0, 3.0, 0.30), (28.0, 64.0, 0.42)]
    } else {
        &[(1.0, 2.0, 0.18), (4.0, 12.0, 0.16)]
    };
    let mut pixels = backdrop.to_vec();
    let theme = sankasi_ui::theme::Theme::named("obsidian-black");
    windows::motion::draw_shadow(
        &mut pixels,
        960 * scale,
        640 * scale,
        // BL4438: the shadow is cast from the pane when the acrylic rim is the window's perimeter
        crate::window_acrylic::shadow_rect(&s.windows[&id], &crate::window_acrylic::window_look(crate::shell::SsdLook::for_state(s))).into(),
        windows::motion::ShadowStyle {
            layers,
            radius: 14.0,
        },
        theme.token("shadow").unwrap(),
        scale,
        1.0,
    );
    pixels
}

fn deficit(bg: &[u8], frame: &[u8], i: usize) -> f64 {
    (0..3)
        .map(|c| bg[i + c] as f64 - frame[i + c] as f64)
        .sum::<f64>()
        / 3.0
}

#[test]
#[serial_test::serial(gpu)]
fn bl1365_inactive_e3_is_visible_and_smaller_than_active_e4_on_dark_wallpapers() {
    let _home = crate::home_guard();
    let _clock = windows::motion::freeze_clock();
    let output = std::env::temp_dir().join(format!("sankasi-bl1365-{}", std::process::id()));
    std::fs::create_dir_all(&output).unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut records = Vec::new();
    for (name, path) in [
        (
            "obsidian-dark-01",
            root.join("../design/wallpapers/obsidian-dark-01.png"),
        ),
        ("aurora", root.join("assets/wallpapers/aurora.png")),
    ] {
        for scale in [1u32, 2] {
            let (w, h) = (960 * scale, 640 * scale);
            // Default wallpaper mode is Fill: preserve aspect ratio and crop
            // centrally instead of stretching the source artwork.
            let backdrop = image::open(&path)
                .unwrap()
                .resize_to_fill(w, h, image::imageops::FilterType::Lanczos3)
                .to_rgba8()
                .into_raw();
            let mut s = CompositorState::new(OutputConfig {
                physical_size: (w, h),
                scale: scale as f64,
                ..Default::default()
            });
            s.windows_dark = true;
            s.active_theme.id = "obsidian-black".into();
            s.active_theme.variant = "dark".into();
            s.display_modes.reduced_motion = true;
            s.display_modes.reduced_transparency = false;
            s.display_modes.increased_contrast = false;
            s.cursor_position = (-100.0, -100.0);
            s.shell_surfaces.clear();
            layer(
                &mut s,
                1365,
                ShellKind::DesktopSurface,
                (0, 0, 960, 640),
                0,
                255,
                0,
            );
            crate::layer_shell::set_layer_buffer(
                &mut s,
                ShellSurfaceId(1365),
                ClientBufferPixels {
                    width: w,
                    height: h,
                    scale,
                    pixels: backdrop,
                },
            );
            // Wallpaper entrance is unrelated to window elevation; use its settled pixels.
            s.retained.entering.clear();
            let mut renderer = gpu(w, h).expect("BL1365 requires real surfaceless EGL");
            let cpu_bg = capture_screenshot(&s).unwrap();
            renderer.frame(&s, true, 0).unwrap();
            let gpu_bg = renderer.read_offscreen().unwrap();
            let id = WindowId(1365);
            add_window(&mut s, id.0, (350, 220), (260, 180), true);
            // The shared helper sets a window flag directly; establish consistent
            // exclusive focus before using the production focus API.
            s.focused_window = None;
            s.windows.get_mut(&id).unwrap().focused = false;
            s.motion.active.clear();
            s.motion.ghosts.clear();
            s.motion.seen.insert(id);
            let edge = ssd::edge_rect(&s.windows[&id]);
            let mut frames = Vec::new();
            // A real focus round trip also exercises cached GPU decorations.
            for active in [false, true, false] {
                focus(&mut s, id, active);
                let cpu = capture_screenshot(&s).unwrap();
                renderer.frame(&s, true, 0).unwrap();
                assert!(renderer.gpu_deco && renderer.scene.has_gpu_decoration());
                let gpu = renderer.read_offscreen().unwrap();
                for (backend, bg, frame) in [("cpu", &cpu_bg, &cpu), ("gpu", &gpu_bg, &gpu)] {
                    let expected = reference(&s, id, bg, active, scale);
                    let opposite = reference(&s, id, bg, !active, scale);
                    let mut opposite_error = 0u64;
                    let (mut error, mut count, mut max_error) = (0u64, 0u64, 0u8);
                    let (mut visible, mut total, mut near, mut near_count) = (0u64, 0.0, 0.0, 0u64);
                    for y in 0..h {
                        for x in 0..w {
                            let (lx, ly) = (
                                (x as f64 + 0.5) / scale as f64,
                                (y as f64 + 0.5) / scale as f64,
                            );
                            // Exclude the window and its perimeter ring, not ambient tails.
                            if lx >= edge.x as f64 - 4.0
                                && lx <= (edge.x + edge.width as i32) as f64 + 4.0
                                && ly >= edge.y as f64 - 4.0
                                && ly <= (edge.y + edge.height as i32) as f64 + 4.0
                            {
                                continue;
                            }
                            let i = ((y * w + x) * 4) as usize;
                            for c in 0..3 {
                                let e = frame[i + c].abs_diff(expected[i + c]);
                                error += e as u64;
                                opposite_error += frame[i + c].abs_diff(opposite[i + c]) as u64;
                                max_error = max_error.max(e);
                                count += 1;
                            }
                            let d = deficit(bg, frame, i);
                            assert!(d >= -1.0, "{name} {backend}: shadows cannot glow");
                            total += d;
                            visible += u64::from(d >= 1.0);
                            if lx > edge.x as f64 + 30.0
                                && lx < (edge.x + edge.width as i32) as f64 - 30.0
                                && ly > (edge.y + edge.height as i32) as f64 + 5.0
                                && ly < (edge.y + edge.height as i32) as f64 + 35.0
                            {
                                near += d;
                                near_count += 1;
                            }
                        }
                    }
                    let mean_error = error as f64 / count as f64;
                    let near_mean = near / near_count as f64;
                    assert!(error * 3 < opposite_error,
                        "{name} {backend} {scale}x active={active}: pixels must identify the correct elevation; expected error={error}, opposite error={opposite_error}");
                    assert!(max_error <= 3 && mean_error <= 0.15,
                        "{name} {backend} {scale}x active={active}: actual shadow must match independent §8 reference, max={max_error} mean={mean_error}");
                    assert!(visible > 1500 * (scale * scale) as u64 && near_mean >= if active { 1.0 } else { 0.15 }, // BL4257: the inactive e1 shadow is the subtle one (contact 0.18, ambient 0.16)
                        "{name} {backend}: shadow must read on actual wallpaper, visible={visible}, near={near_mean}");
                    records.push(serde_json::json!({"wallpaper":name,"scale":scale,"backend":backend,"active":active,
                        "visible_area_logical":visible as f64/(scale*scale) as f64,"total_deficit":total/(scale*scale) as f64,
                        "near_mean_byte_deficit":near_mean,"max_reference_error":max_error,"mean_reference_error":mean_error,"opposite_elevation_error":opposite_error}));
                }
                if scale == 1 && frames.len() < 2 {
                    image::save_buffer(
                        output.join(format!(
                            "{name}-{}-gpu.png",
                            if active { "active-e4" } else { "inactive-e3" }
                        )),
                        &gpu,
                        w,
                        h,
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                }
                frames.push((cpu, gpu));
            }
            for (backend, bg, inactive, active, again) in [
                ("cpu", &cpu_bg, &frames[0].0, &frames[1].0, &frames[2].0),
                ("gpu", &gpu_bg, &frames[0].1, &frames[1].1, &frames[2].1),
            ] {
                let changed: Vec<_> = inactive
                    .chunks_exact(4)
                    .zip(again.chunks_exact(4))
                    .enumerate()
                    .filter(|(_, (a, b))| a != b)
                    .map(|(i, _)| (i as u32 % w, i as u32 / w))
                    .collect();
                if !changed.is_empty() {
                    for (label, frame) in [("first", inactive), ("again", again)] {
                        image::save_buffer(
                            output.join(format!("{name}-{backend}-{label}.png")),
                            frame,
                            w,
                            h,
                            image::ColorType::Rgba8,
                        )
                        .unwrap();
                    }
                }
                assert!(changed.is_empty(),
                    "focus round trip restores exact e3 {backend} pixels; count={} bounds={:?}, evidence={}", changed.len(),
                    changed.iter().fold((w,h,0,0), |(x0,y0,x1,y1),&(x,y)| (x0.min(x),y0.min(y),x1.max(x),y1.max(y))), output.display());
                let mut mass = [0.0; 2];
                let mut area = [0u64; 2];
                for y in 0..h {
                    for x in 0..w {
                        let (lx, ly) = (x as f64 / scale as f64, y as f64 / scale as f64);
                        if lx >= edge.x as f64 - 4.0
                            && lx <= (edge.x + edge.width as i32) as f64 + 4.0
                            && ly >= edge.y as f64 - 4.0
                            && ly <= (edge.y + edge.height as i32) as f64 + 4.0
                        {
                            continue;
                        }
                        let i = ((y * w + x) * 4) as usize;
                        for (k, frame) in [inactive, active].into_iter().enumerate() {
                            let d = deficit(bg, frame, i);
                            mass[k] += d;
                            area[k] += u64::from(d >= 1.0);
                        }
                    }
                }
                assert!(mass[1]>mass[0]*1.10 && area[1] as f64>area[0] as f64*1.10,
                    "{name} {backend} {scale}x: inactive e3 must be visibly smaller/softer; mass={mass:?}, visible area={area:?}");
            }
        }
    }
    std::fs::write(
        output.join("measurements.json"),
        serde_json::to_vec_pretty(&records).unwrap(),
    )
    .unwrap();
    eprintln!("BL1365 rendered evidence: {}", output.display());
}
