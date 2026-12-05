//! Test support for the real-capture worst-case validations of depth-text-glass.md 4.3 (BL2257-BL2260): the shipped default wallpaper
//! pair at 3840 x 2160, the located brightest and darkest regions of it, a frame composited by the compositor's own CPU path with a
//! glass surface of a client's pixels over them, a contrast reading of a text line, and the result table. Used by the compositor's
//! own tests and by the apps' (the launcher's and the notification daemon's) that hand in their real drawn pixels.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellKind, ShellSurfaceId};
use std::fmt::Write as _;

pub const W: u32 = 3840;
pub const H: u32 = 2160;

/// One contrast reading of the table.
pub struct Reading {
    pub surface: String,
    pub region: String,
    pub theme: &'static str,
    pub text: String,
    pub fg: [u8; 3],
    pub bg: [u8; 3],
    pub ratio: f64,
}

/// The shipped default wallpaper of the theme (docs/design/wallpaper-fluid-default.md: the Fluid pair replaced the Obsidian default
/// that depth-text-glass.md 4.3 names), at the 4K output size.
pub fn wallpaper(dark: bool) -> image::RgbaImage {
    let name = if dark { "fluid-default-dark.png" } else { "fluid-default-light.png" };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/wallpapers").join(name);
    image::open(&path).unwrap_or_else(|e| panic!("{path:?}: {e}")).resize_exact(W, H, image::imageops::FilterType::Triangle).to_rgba8()
}

fn luma(p: &[u8]) -> f64 {
    0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64
}

/// The brightest and the darkest `w` x `h` cell of the picture on a grid of `step`, within rows `y0..y1`: (name, (x, y), mean luma).
pub fn located(img: &image::RgbaImage, w: u32, h: u32, step: u32, y0: u32, y1: u32) -> [(&'static str, (u32, u32), f64); 2] {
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

/// The frame of the wallpaper `img` with the glass surface `kind`/`ns` at `rect` showing `rgba` (premultiplied RGBA, `rect` sized).
pub fn composite(img: &image::RgbaImage, kind: ShellKind, ns: &str, rect: Rect, dark: bool, rgba: Vec<u8>) -> Vec<u8> {
    let mut s = CompositorState::new(OutputConfig { name: "GLASS-VALIDATION".into(), physical_size: (W, H), scale: 1.0, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (-50.0, -50.0);
    s.windows_dark = dark;
    s.active_theme.variant = if dark { "dark".into() } else { "light".into() };
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "validation-plate".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: img.as_raw().clone() });
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(2), kind, rect, 50, 0, None, ns.into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(2), ClientBufferPixels { width: rect.width, height: rect.height, scale: 1, pixels: rgba });
    glass::clear_glass_cache();
    glass::clear_clamps();
    capture_screenshot(&s).expect("a frame")
}

/// A text line at `r` (x, y, w, h) of the frame: its background is the per-channel median of the rectangle, its ink the pixel that
/// contrasts most with that (the core of a stem); the WCAG ratio between them.
pub fn read_text(frame: &[u8], r: (u32, u32, u32, u32)) -> ([u8; 3], [u8; 3], f64) {
    let at = |x: u32, y: u32| -> [u8; 3] {
        let i = ((y * W + x) * 4) as usize;
        [frame[i], frame[i + 1], frame[i + 2]]
    };
    let mut ch: [Vec<u8>; 3] = Default::default();
    for y in r.1..r.1 + r.3 {
        for x in r.0..r.0 + r.2 {
            let p = at(x, y);
            for c in 0..3 { ch[c].push(p[c]); }
        }
    }
    let bg: [u8; 3] = std::array::from_fn(|c| { ch[c].sort_unstable(); ch[c][ch[c].len() / 2] });
    let mut best = (bg, 1.0);
    for y in r.1..r.1 + r.3 {
        for x in r.0..r.0 + r.2 {
            let p = at(x, y);
            let k = material_tier::contrast_ratio(p, bg);
            if k > best.1 { best = (p, k); }
        }
    }
    (best.0, bg, best.1)
}

/// The rectangle of the `n`-th text line (counting from 0) in the rows `y0..y1` and columns `x0..x1` of the frame: a line is a run of
/// rows whose pixels are not all alike; returns (x, y, w, h) with the columns `x0..x1`.
pub fn text_line(frame: &[u8], x0: u32, x1: u32, y0: u32, y1: u32, n: usize) -> Option<(u32, u32, u32, u32)> {
    let busy = |y: u32| {
        let at = |x: u32| { let i = ((y * W + x) * 4) as usize; luma(&frame[i..i + 3]) };
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for x in x0..x1 { let v = at(x); lo = lo.min(v); hi = hi.max(v); }
        hi - lo > 40.0
    };
    let mut lines = Vec::new();
    let mut start = None;
    for y in y0..y1 {
        match (busy(y), start) {
            (true, None) => start = Some(y),
            (false, Some(s)) => { lines.push((s, y)); start = None; }
            _ => {}
        }
    }
    let (s, e) = *lines.get(n)?;
    Some((x0, s.saturating_sub(1), x1 - x0, e - s + 2))
}

/// The table, written to `$SANKASI_ARTEFACT_DIR` (default: the temp dir) as `file`, and printed.
pub fn artefact(file: &str, title: &str, rows: &[Reading]) {
    let mut t = format!("# {title}\n\n| surface | region | theme | text | ink | background | contrast |\n|---|---|---|---|---|---|---|\n");
    for r in rows {
        let _ = writeln!(t, "| {} | {} | {} | {} | {:?} | {:?} | {:.2}:1 |", r.surface, r.region, r.theme, r.text, r.fg, r.bg, r.ratio);
    }
    let dir = std::env::var_os("SANKASI_ARTEFACT_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("sankasi-artefacts"));
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(file), &t);
    eprintln!("{t}");
}

/// The readings under 4.5:1, each as a line naming surface, region, theme and ratio.
pub fn failures(rows: &[Reading]) -> Vec<String> {
    rows.iter().filter(|r| r.ratio < 4.5).map(|r| format!("{} over the {} region, {} theme, {}: {:.2}:1 (ink {:?} on {:?})", r.surface, r.region, r.theme, r.text, r.ratio, r.fg, r.bg)).collect()
}
