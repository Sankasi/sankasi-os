//! BL2262 (depth-text-glass.md §4.3): real-capture worst-case validation for window title bars at 4K. A floating window's title bar is
//! placed over the located brightest and darkest regions of the shipped default wallpaper pair; the compositor's own CPU path renders
//! the frame (blur, tint, grain, clamp), and the title text in `text_primary` and `text_link_on_glass` at 13 px is sampled against the
//! bar background beside it. Every reading must be ≥ 4.5:1; a failure names region, theme and ratio. The full table is written to
//! `$SANKASI_ARTEFACT_DIR` as `bl2262-titlebar-contrast.md`.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellKind, ShellSurfaceId};
use std::fmt::Write as _;

const W: u32 = 3840;
const H: u32 = 2160;
const INK_H: u32 = 13;

struct Reading {
    region: String,
    theme: &'static str,
    ink: &'static str,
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

/// The brightest and darkest `w` x `h` cell on a grid of `step`, within rows `y0..y1`: (name, (x, y), mean luma).
fn located(img: &image::RgbaImage, w: u32, h: u32, step: u32, y0: u32, y1: u32) -> [(&'static str, (u32, u32), f64); 2] {
    let (mut hi, mut lo) = (((0, 0), f64::MIN), ((0, 0), f64::MAX));
    let mut y = y0;
    while y + h <= y1 {
        let mut x = 0;
        while x + w <= W {
            let (mut sum, mut n) = (0.0, 0u32);
            for yy in (y..y + h).step_by(4) {
                for xx in (x..x + w).step_by(4) {
                    sum += luma(&img.get_pixel(xx, yy).0);
                    n += 1;
                }
            }
            let m = sum / n as f64;
            if m > hi.1 { hi = ((x, y), m); }
            if m < lo.1 { lo = ((x, y), m); }
            x += step;
        }
        y += step;
    }
    [("brightest", hi.0, hi.1), ("darkest", lo.0, lo.1)]
}

fn ink(dark: bool) -> [(&'static str, [u8; 3]); 2] {
    let t = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
    [("text_primary", t.token("text_primary").unwrap_or(t.fg)), ("text_link_on_glass", t.token("text_link_on_glass").expect("text_link_on_glass token"))]
}

/// A desktop of wallpaper `img` with a window title bar glass surface at `rect` whose pixels are its tint at the chrome material's alpha
/// with opaque ink blocks `inks` (x, y, w, colour) in them (positions relative to the surface). Uses a TopBar-kind layer surface so the
/// compositor applies the same chrome glass path as a real window title bar.
fn scene(img: &image::RgbaImage, rect: Rect, dark: bool, inks: &[(u32, u32, u32, [u8; 3])]) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL2262".into(), physical_size: (W, H), scale: 1.0, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (-50.0, -50.0);
    s.windows_dark = dark;
    s.active_theme.variant = if dark { "dark".into() } else { "light".into() };
    // wallpaper layer
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "spec-plate".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: img.as_raw().clone() });
    // title bar glass surface: chrome material via TopBar kind, namespace matches what draw_ssd uses for window title bars
    let tint_a = (glass::material_mode_num("chrome", "tint_alpha", dark).unwrap() * 255.0).round() as u32;
    let tint: [u32; 3] = if dark { [14, 18, 22] } else { [245, 246, 249] };
    let mut bar_px = Vec::with_capacity((rect.width * rect.height * 4) as usize);
    for y in 0..rect.height {
        for x in 0..rect.width {
            match inks.iter().find(|(ix, iy, iw, _)| x >= *ix && x < ix + iw && y >= *iy && y < iy + INK_H) {
                Some((_, _, _, c)) => bar_px.extend_from_slice(&[c[0], c[1], c[2], 255]),
                None => bar_px.extend_from_slice(&[(tint[0] * tint_a / 255) as u8, (tint[1] * tint_a / 255) as u8, (tint[2] * tint_a / 255) as u8, tint_a as u8]),
            }
        }
    }
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(2), ShellKind::TopBar, rect, 50, 0, None, "sankasi-window-titlebar".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(2), ClientBufferPixels { width: rect.width, height: rect.height, scale: 1, pixels: bar_px });
    s
}

fn at(f: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * W + x) * 4) as usize;
    [f[i], f[i + 1], f[i + 2]]
}

/// The ink's own colour in the middle of its block, and the mean of the `w` x `INK_H` patch beside it.
fn read(f: &[u8], ink_x: u32, ink_w: u32, y: u32, bx: u32, bw: u32) -> ([u8; 3], [u8; 3]) {
    let fg = at(f, ink_x + ink_w / 2, y + INK_H / 2);
    let mut sum = [0u32; 3];
    for dy in 0..INK_H {
        for dx in 0..bw {
            let p = at(f, bx + dx, y + dy);
            for c in 0..3 { sum[c] += p[c] as u32; }
        }
    }
    (fg, std::array::from_fn(|c| (sum[c] / (INK_H * bw)) as u8))
}

fn artefact(rows: &[Reading]) {
    let mut t = format!("# BL2262: window title bar text contrast\n\n| region | theme | text | ink | background | contrast |\n|---|---|---|---|---|---|\n");
    for r in rows {
        let _ = writeln!(t, "| {} | {} | {} | {:?} | {:?} | {:.2}:1 |", r.region, r.theme, r.ink, r.fg, r.bg, r.ratio);
    }
    let dir = std::env::var_os("SANKASI_ARTEFACT_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("sankasi-artefacts"));
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("bl2262-titlebar-contrast.md"), &t);
    eprintln!("{t}");
}

fn failures(rows: &[Reading]) -> Vec<String> {
    rows.iter().filter(|r| r.ratio < 4.5).map(|r| format!("{} region, {} theme, {}: {:.2}:1 (ink {:?} on {:?})", r.region, r.theme, r.ink, r.ratio, r.fg, r.bg)).collect()
}

#[test]
fn bl2262_the_window_title_bar_keeps_13px_text_at_4_5_to_1_over_the_brightest_and_darkest_wallpaper_at_4k() {
    const BAR_W: u32 = 400;
    const BAR_H: u32 = 28;
    let mut rows = Vec::new();
    for dark in [true, false] {
        let img = wallpaper(dark);
        // search below the top bar area (y=28) for the brightest and darkest 400x28 regions where a floating window's title bar could sit
        let regions = located(&img, BAR_W, BAR_H, 80, 28, H - BAR_H);
        let inks = ink(dark);
        for (region, (rx, ry), m) in &regions {
            let title_rect = Rect { x: *rx as i32, y: *ry as i32, width: BAR_W, height: BAR_H };
            // two ink blocks: text_primary and text_link_on_glass, 13 px high, placed inside the title bar
            let placed = [(12u32, 7u32, 24u32, inks[0].1), (60, 7, 24, inks[1].1)];
            glass::clear_glass_cache();
            glass::clear_clamps();
            let f = capture_screenshot(&scene(&img, title_rect, dark, &placed)).unwrap();
            for (k, (ink_name, _)) in inks.iter().enumerate() {
                let (ix, iy, iw, _) = placed[k];
                let abs_x = *rx + ix;
                let abs_y = *ry + iy;
                let (fg, bg) = read(&f, abs_x, iw, abs_y, abs_x + iw + 6, 16);
                rows.push(Reading {
                    region: format!("{region} (at {rx},{ry}, wallpaper luma {m:.0})"),
                    theme: if dark { "dark" } else { "light" },
                    ink: ink_name,
                    fg, bg,
                    ratio: crate::shell::material_tier::contrast_ratio(fg, bg),
                });
            }
        }
    }
    artefact(&rows);
    let bad = failures(&rows);
    assert!(bad.is_empty(), "BL2262: title bar text under 4.5:1:\n{}", bad.join("\n"));
}