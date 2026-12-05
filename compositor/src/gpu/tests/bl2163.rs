//! BL2163: Real GPU versus software parity on hardware.
//!
//! The real GPU backend and the software backend render the same recorded
//! scene of 14 materials over a fixed plate and agree within the stated
//! delta. On failure, both rendered images and a per-pixel diff are written
//! as artefacts so the divergence is inspectable. Skipped where no GPU
//! context exists.
use super::*;
use crate::shell::material_tier::opaque_pair;
use crate::shell::material_tokens::{BlurClass, MATERIALS};
use crate::state::{ClientBufferPixels, Rect};

const W: u32 = 640;
const H: u32 = 360;
const PANEL: Rect = Rect {
    x: 120,
    y: 60,
    width: 400,
    height: 240,
};
const MEAN_MAX: f64 = 3.0;
const PIXEL_MAX: u8 = 12;

/// The fixed plate: vertical stripes of 40 px in two greys with a diagonal
/// ramp, identical for every material.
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

/// A scene with `material` drawn as a panel over the fixed plate.
fn scene(material: &str, dark: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL2163".into(),
        physical_size: (W, H),
        scale: 1.0,
        ..Default::default()
    });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (-100.0, -100.0);
    s.windows_dark = dark;
    crate::layer_shell::register_layer_surface(
        &mut s,
        ShellSurfaceId(1),
        ShellKind::DesktopSurface,
        Rect {
            x: 0,
            y: 0,
            width: W,
            height: H,
        },
        1,
        0,
        None,
        "bl2163-plate".into(),
    );
    crate::layer_shell::set_layer_buffer(
        &mut s,
        ShellSurfaceId(1),
        ClientBufferPixels {
            width: W,
            height: H,
            scale: 1,
            pixels: plate(),
        },
    );
    let pair = opaque_pair(material).expect("an opaque pair");
    let c = if dark { pair.dark } else { pair.light };
    let class = MATERIALS
        .iter()
        .find(|t| t.name == material)
        .unwrap()
        .blur_class();
    let a: u32 = match class {
        BlurClass::None => 255,
        BlurClass::Light => 184,
        BlurClass::Medium => 204,
        BlurClass::Heavy => 224,
    };
    let px: Vec<u8> = (0..PANEL.width * PANEL.height)
        .flat_map(|_| {
            [
                (c[2] as u32 * a / 255) as u8,
                (c[1] as u32 * a / 255) as u8,
                (c[0] as u32 * a / 255) as u8,
                a as u8,
            ]
        })
        .collect();
    crate::layer_shell::register_layer_surface(
        &mut s,
        ShellSurfaceId(2),
        ShellKind::Launcher,
        PANEL,
        50,
        0,
        None,
        "sankasi-launcher".into(),
    );
    crate::layer_shell::set_layer_buffer(
        &mut s,
        ShellSurfaceId(2),
        ClientBufferPixels {
            width: PANEL.width,
            height: PANEL.height,
            scale: 1,
            pixels: px,
        },
    );
    s
}

/// (mean absolute difference, largest difference) over the panel region,
/// across all three colour channels.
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

/// Compute a per-pixel absolute-difference image (BGRA, full frame size).
fn diff_image(a: &[u8], b: &[u8]) -> Vec<u8> {
    a.iter()
        .zip(b.iter())
        .enumerate()
        .map(|(i, (&va, &vb))| {
            // Preserve alpha channel unchanged; diff only RGB.
            if i % 4 == 3 {
                va
            } else {
                va.abs_diff(vb)
            }
        })
        .collect()
}

/// Write raw BGRA pixels to a PPM file (portable, no external deps).
/// PPM uses RGB order, so we swap B↔R during write.
fn write_ppm(path: &std::path::Path, w: u32, h: u32, bgra: &[u8]) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::File::create(path) {
        let _ = writeln!(f, "P6");
        let _ = writeln!(f, "{} {}", w, h);
        let _ = writeln!(f, "255");
        for chunk in bgra.chunks_exact(4) {
            // PPM is RGB; source is BGRA.
            let _ = f.write_all(&[chunk[2], chunk[1], chunk[0]]);
        }
    }
}

#[test]
#[serial_test::serial(gpu)]
fn bl2163_gpu_and_software_parity_writes_artefacts_on_failure() {
    let Some(mut g) = gpu(W, H) else {
        eprintln!("BL2163: SKIPPED, no GPU context (surfaceless EGL) on this host");
        return;
    };
    let mut report = Vec::new();
    let mut worst = (0.0f64, 0u8);
    let artefact_dir = std::env::var("BL2163_ARTEFACT_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("/tmp/bl2163-artefacts"));

    for t in MATERIALS.iter() {
        for dark in [false, true] {
            let label = format!(
                "{}_{}",
                t.name,
                if dark { "dark" } else { "light" }
            );
            let s = scene(t.name, dark);
            g.frame(&s, true, 0).unwrap();
            let gpu_px = g.read_offscreen().unwrap();
            let cpu_px = capture_screenshot(&s).unwrap();
            let (mean, max) = delta(&gpu_px, &cpu_px);
            worst = (worst.0.max(mean), worst.1.max(max));
            if mean > MEAN_MAX || max > PIXEL_MAX {
                // Write artefacts: GPU render, software render, and diff.
                let _ = std::fs::create_dir_all(&artefact_dir);
                write_ppm(&artefact_dir.join(format!("{}_gpu.ppm", label)), W, H, &gpu_px);
                write_ppm(&artefact_dir.join(format!("{}_cpu.ppm", label)), W, H, &cpu_px);
                let diff = diff_image(&gpu_px, &cpu_px);
                write_ppm(&artefact_dir.join(format!("{}_diff.ppm", label)), W, H, &diff);
                report.push(format!(
                    "{}: mean {mean:.2}/255 (limit {MEAN_MAX}), max pixel {max} (limit {PIXEL_MAX}); artefacts in {:?}",
                    label, artefact_dir
                ));
            }
        }
    }
    eprintln!("BL2163: worst mean {:.2}, worst pixel {}", worst.0, worst.1);
    assert!(
        report.is_empty(),
        "the GPU path differs from the software backend:\n{}",
        report.join("\n")
    );
}

#[test]
fn bl2163_delta_metric_is_correct() {
    // Flat difference of 5 on every channel → mean 5, max 5.
    let a = vec![100u8; (W * H * 4) as usize];
    let mut b: Vec<u8> = a.iter().map(|v| v.saturating_add(5)).collect();
    assert_eq!(delta(&a, &b), (5.0, 5));
    // One pixel off by 40 raises max only.
    let i = (((PANEL.y as u32 + 3) * W + PANEL.x as u32 + 3) * 4) as usize;
    b[i] = 140;
    let (mean, max) = delta(&a, &b);
    assert!(mean > 5.0 && mean < 5.01 && max == 40);
}

#[test]
fn bl2163_diff_image_produces_per_pixel_absolute_difference() {
    let a = vec![10u8, 20, 30, 255, 100, 200, 50, 255];
    let b = vec![15u8, 18, 35, 255, 90, 210, 50, 255];
    let d = diff_image(&a, &b);
    // RGB channels are abs-diffed; alpha preserved from a.
    assert_eq!(&d[..8], &[5, 2, 5, 255, 10, 10, 0, 255]);
}