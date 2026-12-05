//! WN1: measure actual CPU/EGL colour before and after real pointer events.
use super::bl1345::{picture, Environment};
use super::*;
use crate::{ssd, state::WindowId, windows};
use std::time::Duration;
const ID: WindowId = WindowId(1014);
const BASE: [[u8; 3]; 3] = [[232, 180, 74], [90, 186, 168], [232, 100, 90]];
fn luminance(rgb: [u8; 3]) -> f64 {
    rgb.into_iter()
        .zip([0.2126, 0.7152, 0.0722])
        .map(|(c, w)| {
            let s = c as f64 / 255.;
            w * if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        })
        .sum()
}
fn samples(s: &CompositorState, frame: &[u8], scale: u32) -> [[u8; 3]; 3] {
    ssd::button_rects(&s.windows[&ID]).map(|r| {
        // Fully inside the disc, just below the fitted 8px glyph bounds.
        let x = (r.x + r.width as i32 / 2) as u32 * scale;
        let y = (r.y + r.height as i32 / 2 + 4) as u32 * scale;
        let at = ((y * s.output.physical_size.0 + x) * 4) as usize;
        frame[at..at + 3].try_into().unwrap()
    })
}
fn both(
    s: &CompositorState,
    g: &mut GpuCompositor,
    scale: u32,
) -> ([[u8; 3]; 3], [[u8; 3]; 3], Vec<u8>) {
    let cpu = picture(s, g, false);
    let gpu = picture(s, g, true);
    let a = samples(s, &cpu, scale);
    let b = samples(s, &gpu, scale);
    for i in 0..3 {
        for c in 0..3 {
            assert!(
                a[i][c].abs_diff(b[i][c]) <= 2,
                "real GPU/CPU traffic-light colour parity"
            );
        }
    }
    (a, b, gpu)
}
fn export(
    s: &CompositorState,
    frame: &[u8],
    scale: u32,
    dark: bool,
    unified: bool,
    reduced: bool,
    name: &str,
) {
    if scale != 2 || unified || reduced {
        return;
    }
    let Ok(dir) = std::env::var("BL1014_RENDER_DIR") else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let tb = ssd::titlebar_rect(&s.windows[&ID]);
    let width = s.output.physical_size.0;
    let mut crop = Vec::new();
    for y in tb.y as u32 * scale..(tb.y as u32 + tb.height) * scale {
        let at = ((y * width + tb.x as u32 * scale) * 4) as usize;
        crop.extend_from_slice(&frame[at..at + (96 * scale * 4) as usize]);
    }
    image::save_buffer(
        std::path::Path::new(&dir).join(format!(
            "{}-{name}-2x.png",
            if dark { "dark" } else { "light" }
        )),
        &crop,
        96 * scale,
        tb.height * scale,
        image::ColorType::Rgba8,
    )
    .unwrap();
}
#[test]
#[serial_test::serial(gpu)]
fn bl1014_real_pointer_hover_raises_each_disc_luminance_20_percent_on_cpu_and_gpu() {
    let _home = crate::home_guard();
    let _env = Environment::new();
    struct Side(bool);
    impl Drop for Side {
        fn drop(&mut self) {
            ssd::set_buttons_left(self.0);
        }
    }
    let _side = Side(ssd::buttons_left());
    ssd::set_buttons_left(true);
    let mut records = Vec::new();
    for dark in [true, false] {
        for scale in [1_u32, 2] {
            for unified in [false, true] {
                for reduced in [false, true] {
                    let mut s = CompositorState::new(OutputConfig {
                        physical_size: (640 * scale, 480 * scale),
                        scale: scale as f64,
                        ..Default::default()
                    });
                    s.windows_dark = dark;
                    s.display_modes.reduced_transparency = true;
                    s.display_modes.reduced_motion = reduced;
                    s.cursor_position = (630., 470.);
                    add_window(&mut s, ID.0, (80, 140), (400, 240), true);
                    windows::set_focus(&mut s, Some(ID));
                    let ws = s.windows.get_mut(&ID).unwrap();
                    ws.chrome = !unified;
                    ws.unified_title = unified.then_some(ssd::UNIFIED_INSET);
                    ws.focus_t = None;
                    ws.focus_from = None;
                    ws.hover_t = None;
                    ws.map_anim_start = None;
                    s.motion.active.clear();
                    s.motion.ghosts.clear();
                    s.motion.seen.insert(ID);
                    let clock = windows::motion::freeze_clock();
                    let tb = ssd::titlebar_rect(&s.windows[&ID]);
                    windows::update_hover(&mut s, tb.x + 200, tb.y + 40);
                    let mut g = gpu(640 * scale, 480 * scale)
                        .expect("BL1014 requires actual headless EGL output");
                    let (rest_cpu, rest_gpu, rest) = both(&s, &mut g, scale);
                    for i in 0..3 {
                        for c in 0..3 {
                            assert!(
                                rest_cpu[i][c].abs_diff(BASE[i][c]) <= 1,
                                "probe must measure full identity ink, not background or glyph"
                            );
                        }
                    }
                    export(&s, &rest, scale, dark, unified, reduced, "rest");
                    let r = ssd::button_rects(&s.windows[&ID])[0];
                    windows::update_hover(
                        &mut s,
                        r.x + r.width as i32 / 2,
                        r.y + r.height as i32 / 2,
                    );
                    assert_eq!(s.windows[&ID].hovered_button, Some(0));
                    let (entry, _, _) = both(&s, &mut g, scale);
                    if !reduced {
                        assert_eq!(
                            entry, rest_cpu,
                            "normal pointer entry starts from the displayed resting colour"
                        );
                        clock.advance(Duration::from_millis(140));
                    }
                    let (hover_cpu, hover_gpu, hover) = both(&s, &mut g, scale);
                    for i in 0..3 {
                        let cpu = luminance(hover_cpu[i]) / luminance(rest_cpu[i]);
                        let gpu = luminance(hover_gpu[i]) / luminance(rest_gpu[i]);
                        assert!((cpu-1.2).abs()<0.01,"button {i}, dark={dark}, scale={scale}, unified={unified}, reduced={reduced}: rendered CPU luminance ratio {cpu}, wanted 1.20");
                        assert!(
                            (gpu - 1.2).abs() < 0.01,
                            "rendered GPU luminance ratio {gpu}, wanted 1.20"
                        );
                        records.push(serde_json::json!({"dark":dark,"scale":scale,"unified":unified,"reduced_motion":reduced,"button":i,"rest_rgb":rest_cpu[i],"hover_rgb":hover_cpu[i],"cpu_luminance_ratio":cpu,"gpu_luminance_ratio":gpu}));
                    }
                    export(&s, &hover, scale, dark, unified, reduced, "hover");
                    windows::update_hover(&mut s, tb.x + 200, tb.y + 40);
                    if !reduced {
                        clock.advance(Duration::from_millis(140));
                    }
                    let (left, _, _) = both(&s, &mut g, scale);
                    assert_eq!(
                        left, rest_cpu,
                        "pointer exit must restore identity colours without compounded lift"
                    );
                }
            }
        }
    }
    if let Ok(dir) = std::env::var("BL1014_RENDER_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join("measurements.json"),
            serde_json::to_vec_pretty(&records).unwrap(),
        )
        .unwrap();
    }
}
