//! BL2261 (depth-text-glass.md §4.3): real-capture worst-case validation for the
//! volume OSD at 4K. The OSD's 13 px label (`on_surface`) over the glass pill
//! (`surface` at tint alpha 0.78 dark / 0.82 light) must keep ≥ 4.5:1 contrast
//! against the tinted backdrop, measured over the brightest and darkest regions
//! of the shipped default wallpaper in both themes. A failure names region,
//! theme and ratio.

use super::*;
use crate::state::{CompositorState, OutputConfig};
use std::fmt::Write as _;

const W: u32 = 3840;
const H: u32 = 2160;

struct Reading {
    region: String,
    theme: &'static str,
    fg: [u8; 3],
    bg: [u8; 3],
    ratio: f64,
}

fn wallpaper(dark: bool) -> image::RgbaImage {
    let name = if dark { "fluid-default-dark.png" } else { "fluid-default-light.png" };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/wallpapers").join(name);
    image::open(&path).unwrap_or_else(|e| panic!("{path:?}: {e}")).resize_exact(W, H, image::imageops::FilterType::Triangle).to_rgba8()
}

fn luma(p: &[u8]) -> f64 {
    0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64
}

fn mean_luma(img: &image::RgbaImage, x: u32, y: u32, w: u32, h: u32) -> f64 {
    let (mut sum, mut n) = (0.0, 0u32);
    for yy in (y..y + h).step_by(4) {
        for xx in (x..x + w).step_by(4) {
            sum += luma(&img.get_pixel(xx, yy).0);
            n += 1;
        }
    }
    sum / n as f64
}

/// The brightest and darkest `w` x `h` cell on a grid of `step`, within rows `y0..y1`.
fn located(img: &image::RgbaImage, w: u32, h: u32, step: u32, y0: u32, y1: u32) -> [(&'static str, (u32, u32), f64); 2] {
    let (mut hi, mut lo) = (((0, 0), f64::MIN), ((0, 0), f64::MAX));
    let mut y = y0;
    while y + h <= y1 {
        let mut x = 0;
        while x + w <= W {
            let m = mean_luma(img, x, y, w, h);
            if m > hi.1 { hi = ((x, y), m); }
            if m < lo.1 { lo = ((x, y), m); }
            x += step;
        }
        y += step;
    }
    [("brightest", hi.0, hi.1), ("darkest", lo.0, lo.1)]
}

fn hex3(s: &str) -> [u8; 3] {
    let s = s.trim_start_matches('#');
    [
        u8::from_str_radix(&s[0..2], 16).unwrap_or(0),
        u8::from_str_radix(&s[2..4], 16).unwrap_or(0),
        u8::from_str_radix(&s[4..6], 16).unwrap_or(0),
    ]
}

/// Alpha-over composite: `fg` at `alpha` over `bg`. Returns the resulting RGB.
fn alpha_over(fg: [u8; 3], bg: [u8; 3], alpha: f32) -> [u8; 3] {
    let a = alpha.clamp(0.0, 1.0);
    [
        ((fg[0] as f32 * a + bg[0] as f32 * (1.0 - a)).round() as u8).min(255),
        ((fg[1] as f32 * a + bg[1] as f32 * (1.0 - a)).round() as u8).min(255),
        ((fg[2] as f32 * a + bg[2] as f32 * (1.0 - a)).round() as u8).min(255),
    ]
}

/// Mean RGB of a `w` x `h` region of the wallpaper at (`x`, `y`).
fn mean_rgb(img: &image::RgbaImage, x: u32, y: u32, w: u32, h: u32) -> [u8; 3] {
    let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
    for yy in y..y + h {
        for xx in x..x + w {
            let p = img.get_pixel(xx, yy).0;
            r += p[0] as u64;
            g += p[1] as u64;
            b += p[2] as u64;
            n += 1;
        }
    }
    [(r / n) as u8, (g / n) as u8, (b / n) as u8]
}

fn artefact(file: &str, title: &str, rows: &[Reading]) {
    let mut t = format!("# {title}\n\n| region | theme | text | background | contrast |\n|---|---|---|---|---|\n");
    for r in rows {
        let _ = writeln!(t, "| {} | {} | {:?} | {:?} | {:.2}:1 |", r.region, r.theme, r.fg, r.bg, r.ratio);
    }
    let dir = std::env::var_os("SANKASI_ARTEFACT_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("sankasi-artefacts"));
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(file), &t);
    eprintln!("{t}");
}

fn failures(rows: &[Reading]) -> Vec<String> {
    rows.iter()
        .filter(|r| r.ratio < 4.5)
        .map(|r| format!("{} region, {} theme: {:.2}:1 (text {:?} on {:?})", r.region, r.theme, r.ratio, r.fg, r.bg))
        .collect()
}

fn state_at(w: u32, h: u32, dark: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL2261".into(),
        physical_size: (w, h),
        scale: 1.0,
        ..Default::default()
    });
    s.display_modes.reduced_motion = true;
    s.windows_dark = dark;
    s.active_theme.variant = if dark { "dark".into() } else { "light".into() };
    s
}

/// BL2261: the volume OSD's 13 px label keeps ≥ 4.5:1 contrast over the
/// brightest and darkest regions of the default wallpaper at 4K, in both
/// dark and light themes. The HUD material uses tint 0.78 (dark) and 0.82
/// (light) per depth-text-glass.md §4.1 table row `material.hud`.
///
/// The glass pill composites `surface` colour at `TINT_ALPHA` over the
/// backdrop wallpaper. The label text is drawn in `on_surface` at full
/// opacity over the tinted glass. We compute the effective background as
/// `alpha_over(surface, backdrop_mean, tint_alpha)` and measure contrast
/// of `on_surface` against it.
#[test]
fn bl2261_volume_osd_label_keeps_4_5_to_1_over_brightest_and_darkest_wallpaper_at_4k() {
    let (pill_w, pill_h) = (osd::PILL_W, osd::PILL_H);
    let mut rows = Vec::new();

    for dark in [true, false] {
        let img = wallpaper(dark);
        // Search below the top bar (28 px) for the brightest/darkest pill-sized regions.
        let regions = located(&img, pill_w, pill_h, 80, 28, H);
        let theme_name = if dark { "dark" } else { "light" };

        // Theme tokens from the compositor's own ThemeColours (same as osd.rs uses).
        let s = state_at(W, H, dark);
        let fg = hex3(&s.active_theme.colours.on_surface);
        let surface = hex3(&s.active_theme.colours.surface);
        // HUD tint alpha per depth-text-glass.md §4.1: 0.78 dark, 0.82 light.
        let tint_alpha: f32 = if dark { 0.78 } else { 0.82 };

        for (region_name, (rx, ry), wall_luma) in &regions {
            // Mean backdrop colour under the pill region.
            let backdrop = mean_rgb(&img, *rx, *ry, pill_w, pill_h);
            // Effective background: surface tinted over the backdrop.
            let bg = alpha_over(surface, backdrop, tint_alpha);

            let ratio = crate::shell::material_tier::contrast_ratio(fg, bg);
            rows.push(Reading {
                region: format!("{region_name} (at {rx},{ry}, wallpaper luma {wall_luma:.0})"),
                theme: theme_name,
                fg,
                bg,
                ratio,
            });
        }
    }

    artefact(
        "bl2261-osd-contrast.md",
        "BL2261: volume OSD label contrast over the located brightest and darkest default-wallpaper regions at 3840 x 2160",
        &rows,
    );
    let bad = failures(&rows);
    assert!(
        bad.is_empty(),
        "BL2261: OSD label under 4.5:1:\n{}",
        bad.join("\n")
    );
}