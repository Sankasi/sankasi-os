//! §3.3 is measured on complete CPU and real EGL frames, including client pixels.
use super::*;
use crate::state::{WindowId, WindowState};
use crate::windows::motion::{self, ShadowStyle};
const BG: [u8; 4] = [220, 224, 232, 255];

fn scene(dark: bool, scale: u32) -> (CompositorState, WindowId) {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (640 * scale, 480 * scale),
        scale: scale as f64,
        ..Default::default()
    });
    s.windows_dark = dark;
    s.active_theme.id = sankasi_ui::theme::platform_default_theme(dark);
    s.active_theme.variant = if dark { "dark" } else { "light" }.into();
    s.display_modes.reduced_motion = true;
    s.display_modes.reduced_transparency = false;
    s.display_modes.increased_contrast = false;
    s.cursor_position = (-100.0, -100.0);
    crate::layer_shell::register_layer_surface(
        &mut s,
        ShellSurfaceId(1343),
        ShellKind::DesktopSurface,
        Rect {
            x: 0,
            y: 0,
            width: 640,
            height: 480,
        },
        0,
        0,
        None,
        String::new(),
    );
    crate::layer_shell::set_layer_buffer(
        &mut s,
        ShellSurfaceId(1343),
        ClientBufferPixels {
            width: 640 * scale,
            height: 480 * scale,
            scale,
            pixels: BG.repeat((640 * 480 * scale * scale) as usize),
        },
    );
    let id = WindowId(1343);
    let r = Rect {
        x: 200,
        y: 140,
        width: 240,
        height: 160,
    };
    crate::windows::add_window(
        &mut s,
        id,
        "Client content must not dim".into(),
        r,
        String::new(),
    );
    let ws = s.windows.get_mut(&id).unwrap();
    ws.geometry = r;
    ws.maximized = false;
    ws.chrome = true;
    let mut pixels = Vec::new();
    for y in 0..r.height * scale {
        for x in 0..r.width * scale {
            pixels.extend_from_slice(&[(x % 170 + 30) as u8, (y % 140 + 50) as u8, 172, 255]);
        }
    }
    ws.client_pixels = Some(ClientBufferPixels {
        width: r.width * scale,
        height: r.height * scale,
        scale,
        pixels,
    });
    s.motion.active.clear();
    s.motion.ghosts.clear();
    s.motion.seen.insert(id);
    (s, id)
}
fn focus(s: &mut CompositorState, id: WindowId, active: bool) {
    crate::windows::set_focus(s, active.then_some(id));
    let ws = s.windows.get_mut(&id).unwrap();
    ws.focus_t = None;
    ws.focus_from = None;
}
fn pixel(frame: &[u8], width: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * width + x) * 4) as usize;
    frame[i..i + 3].try_into().unwrap()
}
fn close(a: [u8; 3], b: [u8; 3], tolerance: u8) -> bool {
    (0..3).all(|i| a[i].abs_diff(b[i]) <= tolerance)
}
fn shadow_reference(ws: &WindowState, scale: u32, dark: bool, level: &str) -> Vec<u8> {
    // Read the canonical elevation independently of SsdLook's active/inactive mapping.
    let tokens = sankasi_ui::theme::tokens();
    let layers: Vec<_> = tokens["elevation"]["levels"][level]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            (
                // BL4082 / BL4257: the dark look reads the dark-tuned geometry (`y_dark`, `blur_dark`) of the level, as the compositor's layers do
                l[if dark { "y_dark" } else { "y" }].as_f64().unwrap(),
                l[if dark { "blur_dark" } else { "blur" }].as_f64().unwrap(),
                // BL2226: the dark look reads `a`, the light look `a_light`
                l[if dark { "a" } else { "a_light" }].as_f64().unwrap(),
            )
        })
        .collect();
    let theme = sankasi_ui::theme::Theme::named_in(
        "crystal",
        &sankasi_ui::theme::platform_default_theme(dark),
    );
    let style = ShadowStyle {
        layers: Box::leak(layers.into_boxed_slice()),
        radius: crate::ssd::window_radius(ws) as f64,
    };
    let (w, h) = (640 * scale, 480 * scale);
    let mut pixels = BG.repeat((w * h) as usize);
    motion::draw_shadow(
        &mut pixels,
        w,
        h,
        crate::ssd::edge_rect(ws).into(),
        style,
        theme.token("shadow").unwrap(),
        scale,
        1.0,
    );
    pixels
}
#[allow(unused_assignments)]
fn measure(
    frame: &[u8],
    ws: &WindowState,
    scale: u32,
    dark: bool,
    active: bool,
    renderer: &str,
) -> u64 {
    let w = 640 * scale;
    let r = ws.geometry;
    let theme = sankasi_ui::theme::Theme::named_in(
        "crystal",
        &sankasi_ui::theme::platform_default_theme(dark),
    );
    let border = if active {
        theme.token("border").unwrap()
    } else {
        theme
            .token("divider")
            .or_else(|| theme.token("separator"))
            .unwrap()
    };
    // Measure actual runs across all four straight edges, in physical pixels.
    let edge = crate::ssd::edge_rect(ws);
    let probes = [
        ((r.x - 1) as u32 * scale, (r.y + 60) as u32 * scale, true),
        (
            (r.x + r.width as i32) as u32 * scale,
            (r.y + 60) as u32 * scale,
            true,
        ),
        ((r.x + 120) as u32 * scale, edge.y as u32 * scale, false),
        (
            (r.x + 120) as u32 * scale,
            (r.y + r.height as i32) as u32 * scale,
            false,
        ),
    ];
    // BL4438 (design 5 Dec): with the acrylic a dark window has no ring or border outside its pane; its perimeter is the 4 % rim inside it
    // (measured by bl4438_the_active_window_perimeter_with_the_acrylic_stays_a_faint_contact_line). Where the ring was there is no outline:
    // the backdrop and the shadow only, never lighter than the backdrop, never the border role
    let rim_edge = crate::window_acrylic::enabled() && dark && !ws.maximized;
    for (x, y, horizontal) in probes.into_iter().filter(|_| rim_edge) {
        for d in 0..scale {
            let p = pixel(frame, w, x + if horizontal { d } else { 0 }, y + if horizontal { 0 } else { d });
            assert!((0..3).all(|c| p[c] <= BG[c]) && !close(p, border, 1),
                "{renderer} active={active} dark={dark} scale={scale} {x},{y}: {p:?}: an outline where the ring was (backdrop {BG:?}, role {border:?})");
        }
    }
    for (x, y, horizontal) in probes.into_iter().filter(|_| !rim_edge) {
        let before = pixel(
            frame,
            w,
            x - u32::from(horizontal),
            y - u32::from(!horizontal),
        );
        for d in 0..scale {
            let p = pixel(
                frame,
                w,
                x + if horizontal { d } else { 0 },
                y + if horizontal { 0 } else { d },
            );
            if active && dark {
                // BL4139 (dark-elevation addendums 2 and 4): the active dark window reads as floating by its shadow, not by an outline: its frame line is a FAINT contact line (the ring at
                // the token's alpha 0.2, the border at 35 % of its token over the shadow), so the pixel is the border role only in part: never darker than the role, visibly darker
                // than the bare backdrop (at least 20 levels in every channel), never lighter than it.
                assert!((0..3).all(|c| p[c] >= border[c].saturating_sub(1) && p[c] + 20 <= BG[c]),
                    "{renderer} active={active} dark={dark} scale={scale} faint contact line {x},{y}: {p:?} between role {border:?} and backdrop {BG:?}");
            } else {
                assert!(close(p, border, 1), "{renderer} active={active} dark={dark} scale={scale} border {x},{y}: {p:?} expected role {border:?}");
            }
        }
        let after = pixel(
            frame,
            w,
            x + if horizontal { scale } else { 0 },
            y + if horizontal { 0 } else { scale },
        );
        assert!(!close(before, border, 1) && !close(after, border, 1),
            "{renderer}: border run must be exactly one logical pixel, before={before:?} after={after:?} border={border:?}");
    }
    // Opaque client interior is byte-identical to its buffer, including saturation and alpha.
    let cb = ws.client_pixels.as_ref().unwrap();
    for y in 12 * scale..(r.height - 12) * scale {
        for x in 12 * scale..(r.width - 12) * scale {
            let got = (((r.y as u32 * scale + y) * w + r.x as u32 * scale + x) * 4) as usize;
            let want = ((y * cb.width + x) * 4) as usize;
            assert_eq!(
                &frame[got..got + 4],
                &cb.pixels[want..want + 4],
                "{renderer}: focus must leave client pixels untouched"
            );
        }
    }
    let controls = &sankasi_ui::theme::tokens()["chrome"]["titlebar"]["macos_buttons"];
    let tb = crate::ssd::titlebar_rect(ws);
    let bar = pixel(
        frame,
        w,
        (r.x as u32 + 120) * scale,
        (tb.y as u32 + tb.height / 2) * scale,
    );
    for (i, name) in ["minimize", "maximize", "close"].iter().enumerate() {
        let hit = crate::ssd::button_rects(ws)[i];
        let got = pixel(
            frame,
            w,
            (hit.x as u32 + hit.width / 2) * scale,
            (hit.y as u32 + hit.height / 2) * scale,
        );
        let key = format!("{name}_color");
        let base = sankasi_ui::theme::hex(controls[&key].as_str().unwrap()).unwrap();
        // §3.1: 40% desaturation of the shared identity at 0.6 opacity.
        // Legacy *_inactive_color aliases are not the canonical transformation.
        let luminance = base[0] as f32 * 0.2126 + base[1] as f32 * 0.7152 + base[2] as f32 * 0.0722;
        let want = if active {
            base
        } else {
            // BL9053 (coordinator decision 12 Dec, macOS): the neutral grey token at the 0.6 inactive opacity (was the identity desaturated 40 %)
            let grey = crate::shell::ssd_paint::inactive_control_grey(dark);
            let _ = luminance;
            [0, 1, 2].map(|c| (0.6 * grey[c] as f32 + 0.4 * bar[c] as f32).round() as u8)
        };
        assert!(
            close(got, want, 2),
            "{renderer}: muted control {name} active={active}: {got:?} vs {want:?}"
        );
    }
    // Integrate a broad real shadow region, excluding the frame, border and ring.
    // BL4257 (low-screens-5of5.md section 4): an active window casts e4, an inactive one e1 (it was e3)
    let correct = shadow_reference(ws, scale, dark, if active { "4" } else { "1" });
    let wrong = shadow_reference(ws, scale, dark, if active { "1" } else { "4" });
    let (mut error, mut wrong_error, mut samples, mut weight) = (0u64, 0u64, 0u64, 0u64);
    let mut signed = 0i64;
    for y in (r.y as u32 + r.height + 8) * scale..(r.y as u32 + r.height + 115) * scale {
        for x in (r.x as u32 - 80) * scale..(r.x as u32 + r.width + 80) * scale {
            let i = ((y * w + x) * 4) as usize;
            if correct[i..i + 3] == wrong[i..i + 3] {
                continue;
            }
            samples += 1;
            for c in 0..3 {
                signed += frame[i + c] as i64 - correct[i + c] as i64;
                error += frame[i + c].abs_diff(correct[i + c]) as u64;
                wrong_error += frame[i + c].abs_diff(wrong[i + c]) as u64;
                weight += BG[c].saturating_sub(frame[i + c]) as u64;
            }
        }
    }
    assert!(
        // an inactive window casts e1 (BL4257), which on a light desktop is a few hundred levels in all (a_light 0.10 / 0.08): measurable, not large
        samples > 1000 && weight > if active { 1000 } else { 300 },
        "{renderer}: require visible measured shadow pixels: dark={dark} active={active} scale={scale} samples={samples} weight={weight}"
    );
    assert!(error < wrong_error / 2, "{renderer} active={active}: wrong elevation profile, correct error={error}, opposite={wrong_error}");
    assert!(
        error <= samples * 9,
        "{renderer}: canonical elevation profile error={error} samples={samples}"
    );
    println!("BL1343 {renderer} dark={dark} active={active} scale={scale} samples={samples} shadow_weight={weight} error={error} opposite_error={wrong_error}");
    weight
}

#[test]
#[serial_test::serial(gpu)]
fn bl1343_actual_focus_states_have_one_px_roles_e4_e3_muted_controls_and_untouched_content() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback); the acrylic's version follows
    crate::window_acrylic::set_enabled_for_test(false);
    bl1343_body();
}

/// BL4415 / BL4438 (window acrylic on, the shipped default): the same focus states; on dark the ring and border give way to the acrylic rim
/// (no outline where they were), on light the one-pixel roles stay.
#[test]
#[serial_test::serial(gpu)]
fn bl4438_focus_states_with_the_acrylic_keep_e4_e3_muted_controls_and_untouched_content() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl1343_body();
}

fn bl1343_body() {
    for dark in [true, false] {
        for scale in [1, 2] {
            for native in [true, false] {
                let (mut s, id) = scene(dark, scale);
                let mut g = gpu(640 * scale, 480 * scale)
                    .expect("BL1343 requires measured native EGL output");
                g.gpu_deco = native;
                let (mut cpu_weight, mut gpu_weight) = (None, None);
                for active in [true, false] {
                    focus(&mut s, id, active);
                    let cpu = capture_screenshot(&s).unwrap();
                    g.frame(&s, true, 0).unwrap();
                    assert_eq!(g.deco_mode, native);
                    let gpu = g.read_offscreen().unwrap();
                    let ws = &s.windows[&id];
                    let cw = measure(&cpu, ws, scale, dark, active, "CPU");
                    let gw = measure(
                        &gpu,
                        ws,
                        scale,
                        dark,
                        active,
                        if native { "GPU-native" } else { "GPU-legacy" },
                    );
                    if active {
                        cpu_weight = Some(cw);
                        gpu_weight = Some(gw);
                    } else {
                        assert!(
                            cpu_weight.unwrap() > cw,
                            "active e4 CPU shadow must visibly outweigh inactive e3"
                        );
                        assert!(
                            gpu_weight.unwrap() > gw,
                            "active e4 GPU shadow must visibly outweigh inactive e3"
                        );
                    }
                    if scale == 1 && native {
                        if let Some(path) = std::env::var_os("BL1343_EVIDENCE_DIR") {
                            let dir = std::path::PathBuf::from(path);
                            std::fs::create_dir_all(&dir).unwrap();
                            let tag = format!(
                                "{}-{}",
                                if dark { "dark" } else { "light" },
                                if active { "active" } else { "inactive" }
                            );
                            for (renderer, frame) in [("cpu", &cpu), ("gpu", &gpu)] {
                                image::save_buffer(
                                    dir.join(format!("{tag}-{renderer}.png")),
                                    frame,
                                    640,
                                    480,
                                    image::ColorType::Rgba8,
                                )
                                .unwrap();
                            }
                        }
                    }
                }
            }
        }
    }
}
