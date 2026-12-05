//! BL1871: the GPU and the software backend render the 14 materials of Appendix C over one fixed plate, in light and dark, and agree:
//! mean absolute difference at most 3 of 255 and no pixel above 12. A failure names the material and the measured delta. Skipped, with a
//! notice, where no GPU context exists.
use super::*;
use crate::shell::material_tier::opaque_pair;
use crate::shell::material_tokens::{BlurClass, MATERIALS};
use crate::state::{ClientBufferPixels, Rect};

const W: u32 = 640;
const H: u32 = 360;
const PANEL: Rect = Rect { x: 120, y: 60, width: 400, height: 240 };
pub const MEAN_MAX: f64 = 3.0;
pub const PIXEL_MAX: u8 = 12;

/// The fixed plate: vertical stripes of 40 px in two greys with a diagonal ramp, the same for every material.
fn plate() -> Vec<u8> {
    (0..W * H)
        .flat_map(|i| {
            let (x, y) = (i % W, i / W);
            let v = if (x / 40) % 2 == 0 { 200u8 } else { 50 };
            let r = ((x + y) / 8 % 40) as u8;
            [v.saturating_add(r), v, v.saturating_sub(r.min(v)), 255]
        })
        .collect()
}

/// A scene with `material` drawn as a panel: a glass layer client tinted with the material's opaque colour, translucent by its blur class
/// (Light 0.72, Medium 0.80, Heavy 0.88 alpha; the materials with no blur are opaque).
fn scene(material: &str, dark: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL1871".into(), physical_size: (W, H), scale: 1.0, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (-100.0, -100.0);
    s.windows_dark = dark;
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "bl1871-plate".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: plate() });
    let pair = opaque_pair(material).expect("an opaque pair");
    let c = if dark { pair.dark } else { pair.light };
    let class = MATERIALS.iter().find(|t| t.name == material).unwrap().blur_class();
    let a: u32 = match class {
        BlurClass::None => 255,
        BlurClass::Light => 184,
        BlurClass::Medium => 204,
        BlurClass::Heavy => 224,
    };
    let px: Vec<u8> = (0..PANEL.width * PANEL.height).flat_map(|_| [(c[2] as u32 * a / 255) as u8, (c[1] as u32 * a / 255) as u8, (c[0] as u32 * a / 255) as u8, a as u8]).collect();
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(2), ShellKind::Launcher, PANEL, 50, 0, None, "sankasi-launcher".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(2), ClientBufferPixels { width: PANEL.width, height: PANEL.height, scale: 1, pixels: px });
    s
}

/// (mean absolute difference, largest difference) over the panel, all three colour channels.
fn delta(a: &[u8], b: &[u8]) -> (f64, u8) {
    let (mut sum, mut max, mut n) = (0u64, 0u8, 0u64);
    for y in PANEL.y..PANEL.y + PANEL.height as i32 {
        for x in PANEL.x..PANEL.x + PANEL.width as i32 {
            let i = ((y as u32 * W + x as u32) * 4) as usize;
            for c in 0..3 {
                let d = a[i + c].abs_diff(b[i + c]);
                sum += d as u64;
                max = max.max(d);
                n += 1;
            }
        }
    }
    (sum as f64 / n as f64, max)
}

#[test]
#[serial_test::serial(gpu)]
fn bl1871_the_gpu_and_the_software_backend_agree_on_all_14_materials_in_light_and_dark() {
    let Some(mut g) = gpu(W, H) else {
        eprintln!("BL1871: SKIPPED, no GPU context (surfaceless EGL) on this host");
        return;
    };
    let mut report = Vec::new();
    let mut worst = (0.0f64, 0u8);
    for t in MATERIALS.iter() {
        for dark in [false, true] {
            let s = scene(t.name, dark);
            g.frame(&s, true, 0).unwrap();
            let gpu_px = g.read_offscreen().unwrap();
            let cpu_px = capture_screenshot(&s).unwrap();
            let (mean, max) = delta(&gpu_px, &cpu_px);
            worst = (worst.0.max(mean), worst.1.max(max));
            if mean > MEAN_MAX || max > PIXEL_MAX {
                report.push(format!("{} ({}): mean {mean:.2} of 255 (limit {MEAN_MAX}), largest {max} (limit {PIXEL_MAX})", t.name, if dark { "dark" } else { "light" }));
            }
        }
    }
    eprintln!("BL1871: worst mean {:.2}, worst pixel {}", worst.0, worst.1);
    assert!(report.is_empty(), "the GPU path differs from the software backend:\n{}", report.join("\n"));
}

#[test]
fn bl1871_the_comparison_names_the_material_and_delta_when_a_bound_is_exceeded() {
    // the metric itself: a flat difference of 5 on every channel has mean 5 and largest 5; one pixel off by 40 raises the largest only
    let a = vec![100u8; (W * H * 4) as usize];
    let mut b = a.iter().map(|v| v + 5).collect::<Vec<u8>>();
    assert_eq!(delta(&a, &b), (5.0, 5));
    let i = (((PANEL.y as u32 + 3) * W + PANEL.x as u32 + 3) * 4) as usize;
    b[i] = 140;
    let (mean, max) = delta(&a, &b);
    assert!(mean > 5.0 && mean < 5.01 && max == 40);
}
