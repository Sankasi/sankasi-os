//! BL1345: infer focus duration/easing from actual CPU/GPU pixels, and verify
//! stationary client content. No timing fields or animation constants are read.
use super::*;
use crate::{ssd, state::WindowId, windows};
use std::time::Duration;
const A: WindowId = WindowId(13450);
const B: WindowId = WindowId(13451);
pub(super) struct Environment {
    old: Vec<(&'static str, Option<std::ffi::OsString>)>,
    _dir: tempfile::TempDir,
}
impl Environment {
    pub(super) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let old = ["HOME", "XDG_CONFIG_HOME"]
            .into_iter()
            .map(|k| (k, std::env::var_os(k)))
            .collect();
        std::env::set_var("HOME", dir.path());
        std::env::set_var("XDG_CONFIG_HOME", dir.path().join("config"));
        Self { old, _dir: dir }
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        for (k, v) in &self.old {
            if let Some(v) = v {
                std::env::set_var(k, v);
            } else {
                std::env::remove_var(k);
            }
        }
    }
}
fn export_image(dark: bool, gpu: bool, ms: u64, pixels: &[u8]) {
    if let Some(dir) = std::env::var_os("BL1345_EVIDENCE_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        image::save_buffer(
            dir.join(format!(
                "{}-{}-{ms:03}.png",
                if dark { "dark" } else { "light" },
                if gpu { "gpu" } else { "cpu" }
            )),
            pixels,
            640,
            480,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}
pub(super) fn standard(x: f64) -> f64 {
    let cubic = |u: f64, p: f64, q: f64| {
        3.0 * (1.0 - u).powi(2) * u * p + 3.0 * (1.0 - u) * u * u * q + u.powi(3)
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..48 {
        let u = (lo + hi) / 2.0;
        if cubic(u, 0.2, 0.2) < x {
            lo = u
        } else {
            hi = u
        }
    }
    cubic((lo + hi) / 2.0, 0.8, 1.0)
}
pub(super) fn picture(s: &CompositorState, gpu: &mut GpuCompositor, use_gpu: bool) -> Vec<u8> {
    if use_gpu {
        gpu.frame(s, true, 0).unwrap();
        assert!(gpu.deco_mode && gpu.layered_frames > 0 && gpu.scene.has_gpu_decoration());
        gpu.read_offscreen().unwrap()
    } else {
        capture_screenshot(s).unwrap()
    }
}
pub(super) fn settle(s: &mut CompositorState, clock: &windows::motion::FrozenClock, id: WindowId) {
    windows::set_focus(s, Some(id));
    clock.advance(Duration::from_millis(500));
    windows::motion::tick(s);
}
#[test]
#[serial_test::serial(gpu)]
fn bl1345_rendered_palette_fits_140ms_standard_without_scale_or_slide() {
    let _home = crate::home_guard();
    let _environment = Environment::new();
    let mut measured = Vec::new();
    for dark in [true, false] {
        for use_gpu in [false, true] {
            let (w, h) = (640u32, 480u32);
            let mut s = CompositorState::new(OutputConfig {
                physical_size: (w, h),
                ..Default::default()
            });
            s.windows_dark = dark;
            // Keep the pointer away from both windows and the overview hot corner.
            s.cursor_position = (630.0, 470.0);
            // Solid materials isolate the palette from separately animated shadows
            // and changing backdrop luminance. These are production rendered frames.
            s.display_modes.reduced_transparency = true;
            layer(
                &mut s,
                1,
                ShellKind::DesktopSurface,
                (0, 0, w, h),
                1,
                255,
                0,
            );
            let desktop = s.shell_surfaces.get_mut(&ShellSurfaceId(1)).unwrap();
            desktop.client_pixels.as_mut().unwrap().pixels =
                [35, 42, 48, 255].repeat((w * h * 4) as usize);
            // The desktop is already present; its unrelated wall-clock
            // entrance is not part of the focus transition being measured.
            s.retained.entering.clear();
            add_window(&mut s, A.0, (40, 100), (220, 140), true);
            add_window(&mut s, B.0, (350, 260), (220, 140), false);
            // The generic GPU helper writes flags directly; establish a valid
            // exclusive focus state before capturing either rendered endpoint.
            s.focused_window = None;
            for ws in s.windows.values_mut() {
                ws.focused = false;
                ws.focus_t = None;
                ws.focus_from = None;
            }
            for id in [A, B] {
                let ws = s.windows.get_mut(&id).unwrap();
                let (cw, ch) = (ws.geometry.width, ws.geometry.height);
                let pixels = (0..cw * ch)
                    .flat_map(|p| {
                        [
                            50 + (((p % cw) / 8) % 2) as u8 * 18,
                            65 + (((p / cw) / 8) % 2) as u8 * 18,
                            90,
                            255,
                        ]
                    })
                    .collect();
                ws.client_pixels = Some(ClientBufferPixels {
                    width: cw,
                    height: ch,
                    scale: 1,
                    pixels,
                });
                ws.client_seq = crate::state::next_commit();
            }
            s.motion.active.clear();
            s.motion.seen.extend([A, B]);
            let clock = windows::motion::freeze_clock();
            let mut gpu = gpu(w, h).expect("BL1345 requires real headless EGL");
            settle(&mut s, &clock, B);
            let end = picture(&s, &mut gpu, use_gpu);
            settle(&mut s, &clock, A);
            let start = picture(&s, &mut gpu, use_gpu);
            assert!(
                picture(&s, &mut gpu, use_gpu) == start,
                "settled scene must be stable"
            );
            export_image(dark, use_gpu, 0, &start);
            export_image(dark, use_gpu, 140, &end);
            let rects = [A, B].map(|id| s.windows[&id].geometry);
            let mut chrome = Vec::new();
            let mut content = Vec::new();
            for id in [A, B] {
                let tb = ssd::titlebar_rect(&s.windows[&id]);
                for y in tb.y..tb.y + tb.height as i32 {
                    for x in tb.x..tb.x + tb.width as i32 {
                        for c in 0..3 {
                            chrome.push(((y as u32 * w + x as u32) * 4 + c) as usize);
                        }
                    }
                }
                let r = s.windows[&id].geometry;
                for y in r.y + 8..r.y + r.height as i32 - 8 {
                    for x in r.x + 8..r.x + r.width as i32 - 8 {
                        for c in 0..3 {
                            content.push(((y as u32 * w + x as u32) * 4 + c) as usize);
                        }
                    }
                }
            }
            let changing: Vec<_> = chrome
                .iter()
                .copied()
                .filter(|&i| start[i].abs_diff(end[i]) >= 8)
                .collect();
            assert!(
                changing.len() > 200,
                "must measure a meaningful rendered palette"
            );
            windows::set_focus(&mut s, Some(B));
            let first = picture(&s, &mut gpu, use_gpu);
            let differences: Vec<_> = first
                .iter()
                .zip(&start)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .take(4)
                .map(|(i, (a, b))| (i / 4 % w as usize, i / 4 / w as usize, i % 4, *a, *b))
                .collect();
            assert!(first==start,"focus must not jump before its first frame: dark={dark} gpu={use_gpu} differences={differences:?}");
            let mut frames = Vec::new();
            let mut elapsed = 0;
            for ms in [20u64, 40, 60, 80, 100, 120, 139, 140, 180] {
                clock.advance(Duration::from_millis(ms - elapsed));
                elapsed = ms;
                let pixels = picture(&s, &mut gpu, use_gpu);
                if [20, 40, 80, 120].contains(&ms) {
                    export_image(dark, use_gpu, ms, &pixels);
                }
                for &i in &content {
                    assert_eq!(
                        pixels[i], start[i],
                        "client pixel moved or scaled: dark={dark} gpu={use_gpu} ms={ms}"
                    );
                }
                for &i in &chrome {
                    if start[i] == end[i] {
                        assert!(
                            pixels[i].abs_diff(start[i]) <= 1,
                            "unchanged palette geometry moved at {ms}ms: dark={dark} gpu={use_gpu} pixel=({}, {}) channel={} start={} actual={}", i/4%w as usize,i/4/w as usize,i%4,start[i],pixels[i]
                        );
                    }
                }
                assert_eq!([A, B].map(|id| s.windows[&id].geometry), rects);
                if ms >= 140 {
                    assert!(pixels==end,"rendered palette must settle exactly at 140ms: dark={dark} gpu={use_gpu} ms={ms}");
                } else {
                    frames.push((ms, pixels));
                }
            }
            let score = |duration: f64, linear: bool| -> u64 {
                frames
                    .iter()
                    .map(|(ms, p)| {
                        let x = (*ms as f64 / duration).min(1.0);
                        let t = if linear { x } else { standard(x) };
                        changing
                            .iter()
                            .map(|&i| {
                                let expected = (start[i] as f64
                                    + (end[i] as f64 - start[i] as f64) * t)
                                    .round() as i32;
                                let e = p[i] as i32 - expected;
                                (e * e) as u64
                            })
                            .sum::<u64>()
                    })
                    .sum()
            };
            let best = (100u32..=180)
                .min_by_key(|d| score(*d as f64, false))
                .unwrap();
            assert!((139..=141).contains(&best),"rendered duration must fit 140ms, got {best}ms: dark={dark} gpu={use_gpu} score140={} scorebest={}",score(140.0,false),score(best as f64,false));
            assert!(
                score(140.0, false) * 8 < score(140.0, true),
                "rendered easing must fit standard rather than linear"
            );
            assert!(score(140.0,false)<=changing.len() as u64*frames.len() as u64*2,"rendered pixels must cross-fade endpoint palettes, not apply independent colour/opacity fades");
            let weights: Vec<_> = frames
                .iter()
                .map(|(ms, p)| {
                    let numerator: f64 = changing
                        .iter()
                        .map(|&i| {
                            (end[i] as f64 - start[i] as f64) * (p[i] as f64 - start[i] as f64)
                        })
                        .sum();
                    let denominator: f64 = changing
                        .iter()
                        .map(|&i| (end[i] as f64 - start[i] as f64).powi(2))
                        .sum();
                    serde_json::json!({"ms":ms,"measured_weight":numerator/denominator})
                })
                .collect();
            measured.push(serde_json::json!({"dark":dark,"gpu":use_gpu,"fitted_duration_ms":best,"standard_squared_error":score(140.0,false),"linear_squared_error":score(140.0,true),"measured_channels":changing.len(),"samples":weights}));
            // An interrupted focus change must continue from its rendered pose.
            windows::set_focus(&mut s, Some(A));
            clock.advance(Duration::from_millis(40));
            let interrupted = picture(&s, &mut gpu, use_gpu);
            windows::set_focus(&mut s, Some(B));
            assert!(
                picture(&s, &mut gpu, use_gpu) == interrupted,
                "focus reversal jumped"
            );
            clock.advance(Duration::from_millis(140));
            assert!(
                picture(&s, &mut gpu, use_gpu) == end,
                "focus reversal did not settle"
            );
            s.display_modes.reduced_motion = true;
            windows::set_focus(&mut s, Some(A));
            assert!(
                picture(&s, &mut gpu, use_gpu) == start,
                "reduced motion must present the endpoint immediately"
            );
        }
    }
    if let Some(dir) = std::env::var_os("BL1345_EVIDENCE_DIR") {
        std::fs::write(
            std::path::PathBuf::from(dir).join("measured.json"),
            serde_json::to_vec_pretty(&measured).unwrap(),
        )
        .unwrap();
    }
}
