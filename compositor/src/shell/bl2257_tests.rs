//! BL2257 and BL2258 (depth-text-glass.md 4.3): real-capture worst-case validation at 4K. The desktop is the shipped default wallpaper
//! of each theme (3840 x 2160); the top bar (BL2257) and the Power and Calendar popovers (BL2258) are placed over the located brightest
//! and darkest regions of it, the frame is composited by the compositor's own CPU path (blur, saturation, lift, adaptation, tint clamp,
//! grain, tint), and 13 px text in `text_primary` and in `text_link_on_glass` is sampled against the background beside it. Every
//! reading must be 4.5:1 or better; a failure lists material, region, theme and ratio, and the whole table is written to
//! `$SANKASI_ARTEFACT_DIR` (default: the temp dir) as `bl2257-bar-contrast.md` / `bl2258-popover-contrast.md`.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellKind, ShellSurfaceId};
use std::fmt::Write as _;

const W: u32 = 3840;
const H: u32 = 2160;
const INK_H: u32 = 13;

struct Reading {
    material: &'static str,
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

/// The mean luma of `w` x `h` at (`x`, `y`) of the picture.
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

/// The brightest and the darkest `w` x `h` cell of the picture on a grid of `step`, within rows `y0..y1`: ((x, y), mean luma) each.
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

fn ink(dark: bool) -> [(&'static str, [u8; 3]); 2] {
    let t = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
    [("text_primary", t.token("text_primary").unwrap_or(t.fg)), ("text_link_on_glass", t.token("text_link_on_glass").expect("text_link_on_glass token"))]
}

/// A desktop of wallpaper `img` with the glass surface `kind`/`ns` at `rect` whose pixels are its tint at the material's alpha with the
/// opaque ink blocks `inks` (x, y, w, colour) in them (positions relative to the surface).
fn scene(img: &image::RgbaImage, kind: ShellKind, ns: &str, rect: Rect, dark: bool, inks: &[(u32, u32, u32, [u8; 3])]) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL2257".into(), physical_size: (W, H), scale: 1.0, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (-50.0, -50.0);
    s.windows_dark = dark;
    s.active_theme.variant = if dark { "dark".into() } else { "light".into() };
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "spec-plate".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: img.as_raw().clone() });
    let name = glass::material_of(kind, ns).expect("a glass material");
    let a = (glass::material_mode_num(name, "tint_alpha", dark).unwrap() * 255.0).round() as u32;
    let tint: [u32; 3] = if dark { [14, 18, 22] } else { [245, 246, 249] };
    let mut px = Vec::with_capacity((rect.width * rect.height * 4) as usize);
    for y in 0..rect.height {
        for x in 0..rect.width {
            match inks.iter().find(|(ix, iy, iw, _)| x >= *ix && x < ix + iw && y >= *iy && y < iy + INK_H) {
                Some((_, _, _, c)) => px.extend_from_slice(&[c[0], c[1], c[2], 255]),
                None => px.extend_from_slice(&[(tint[0] * a / 255) as u8, (tint[1] * a / 255) as u8, (tint[2] * a / 255) as u8, a as u8]),
            }
        }
    }
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(2), kind, rect, 50, 0, None, ns.into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(2), ClientBufferPixels { width: rect.width, height: rect.height, scale: 1, pixels: px });
    s
}

fn at(f: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * W + x) * 4) as usize;
    [f[i], f[i + 1], f[i + 2]]
}

/// The ink's own colour in the middle of its block, and the mean of the `w` x `INK_H` patch at (`bx`, `y`) beside it.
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

fn artefact(file: &str, title: &str, rows: &[Reading]) {
    let mut t = format!("# {title}\n\n| material | region | theme | text | ink | background | contrast |\n|---|---|---|---|---|---|---|\n");
    for r in rows {
        let _ = writeln!(t, "| {} | {} | {} | {} | {:?} | {:?} | {:.2}:1 |", r.material, r.region, r.theme, r.ink, r.fg, r.bg, r.ratio);
    }
    let dir = std::env::var_os("SANKASI_ARTEFACT_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("sankasi-artefacts"));
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(file), &t);
    eprintln!("{t}");
}

fn failures(rows: &[Reading]) -> Vec<String> {
    rows.iter().filter(|r| r.ratio < 4.5).map(|r| format!("{} over the {} region, {} theme, {}: {:.2}:1 (ink {:?} on {:?})", r.material, r.region, r.theme, r.ink, r.ratio, r.fg, r.bg)).collect()
}

#[test]
fn bl2257_the_top_bar_keeps_13px_text_at_4_5_to_1_over_the_brightest_and_darkest_wallpaper_at_4k() {
    const BAR: Rect = Rect { x: 0, y: 0, width: W, height: 28 };
    let mut rows = Vec::new();
    for dark in [true, false] {
        let img = wallpaper(dark);
        // the bar is the top 28 px: its brightest and darkest 160 px stretches of it carry the text
        let regions = located(&img, 160, 28, 160, 0, 28);
        let inks = ink(dark);
        let mut placed = Vec::new();
        for (_, (rx, _), _) in &regions {
            placed.push((rx + 12, 7, 24, inks[0].1));
            placed.push((rx + 60, 7, 24, inks[1].1));
        }
        glass::clear_glass_cache();
        glass::clear_clamps();
        let f = capture_screenshot(&scene(&img, ShellKind::TopBar, "sankasi-top-bar", BAR, dark, &placed)).unwrap();
        for (region, (rx, _), m) in &regions {
            for (k, (ink_name, _)) in inks.iter().enumerate() {
                let ix = rx + if k == 0 { 12 } else { 60 };
                let (fg, bg) = read(&f, ix, 24, 7, ix + 24 + 6, 16);
                rows.push(Reading { material: "chrome (top bar)", region: format!("{region} (x {rx}, wallpaper luma {m:.0})"), theme: if dark { "dark" } else { "light" }, ink: ink_name, fg, bg, ratio: crate::shell::material_tier::contrast_ratio(fg, bg) });
            }
        }
    }
    artefact("bl2257-bar-contrast.md", "BL2257: top bar text contrast over the located brightest and darkest default-wallpaper regions at 3840 x 2160", &rows);
    let bad = failures(&rows);
    assert!(bad.is_empty(), "BL2257: text under 4.5:1:\n{}", bad.join("\n"));
}

#[test]
fn bl2258_the_power_and_calendar_popovers_keep_13px_text_and_link_at_4_5_to_1_over_the_brightest_and_darkest_wallpaper_at_4k() {
    let mut rows = Vec::new();
    for (label, ns, w, h) in [("popover (Power)", "sankasi-battery-menu", 320u32, 240u32), ("popover (Calendar)", "sankasi-calendar", 340, 300)] {
        for dark in [true, false] {
            let img = wallpaper(dark);
            let inks = ink(dark);
            // below the 28 px bar, anywhere on the picture
            for (region, (rx, ry), m) in located(&img, w, h, 80, 28, H) {
                let rect = Rect { x: rx as i32, y: ry as i32, width: w, height: h };
                // a body text line and a link, 13 px high
                let placed = [(16, 16, 120, inks[0].1), (16, 48, 80, inks[1].1)];
                glass::clear_glass_cache();
                glass::clear_clamps();
                let f = capture_screenshot(&scene(&img, ShellKind::Launcher, ns, rect, dark, &placed)).unwrap();
                for (k, (ink_name, _)) in inks.iter().enumerate() {
                    let (ix, iy, iw, _) = placed[k];
                    let (fg, bg) = read(&f, rx + ix, iw, ry + iy, rx + ix + iw + 12, 40);
                    rows.push(Reading { material: label, region: format!("{region} (at {rx},{ry}, wallpaper luma {m:.0})"), theme: if dark { "dark" } else { "light" }, ink: ink_name, fg, bg, ratio: crate::shell::material_tier::contrast_ratio(fg, bg) });
                }
            }
        }
    }
    artefact("bl2258-popover-contrast.md", "BL2258: Power and Calendar popover text and link contrast over the located brightest and darkest default-wallpaper regions at 3840 x 2160", &rows);
    let bad = failures(&rows);
    assert!(bad.is_empty(), "BL2258: text under 4.5:1:\n{}", bad.join("\n"));
}

/// BL2265 (depth-text-glass.md §2 and §4.3): a link in a popover opened above the launcher at 4K measures at least 4.5:1 with
/// `text_link_on_glass_stacked` over the brightest and darkest regions in both themes. The scene has three glass layers: the wallpaper,
/// the launcher (single glass), and the popover (stacked glass on top of the launcher). The link ink uses the stacked token; the
/// backdrop is sampled beside it through both tint layers.
#[test]
fn bl2265_link_text_on_stacked_glass_keeps_4_5_to_1_over_the_brightest_and_darkest_wallpaper_at_4k() {
    const LAUNCHER: Rect = Rect { x: 0, y: 0, width: W, height: H };
    const POPOVER_W: u32 = 320;
    const POPOVER_H: u32 = 240;
    let mut rows = Vec::new();
    for dark in [true, false] {
        let img = wallpaper(dark);
        let t = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
        let link_ink = t.token("text_link_on_glass_stacked").expect("text_link_on_glass_stacked token");
        // Locate brightest and darkest regions below the bar where the popover will sit.
        for (region, (rx, ry), m) in located(&img, POPOVER_W, POPOVER_H, 80, 28, H) {
            let pop_rect = Rect { x: rx as i32, y: ry as i32, width: POPOVER_W, height: POPOVER_H };
            // Build launcher glass pixels (full-screen tint at launcher material alpha).
            let l_name = glass::material_of(ShellKind::Launcher, "sankasi-launcher").expect("launcher glass material");
            let l_a = (glass::material_mode_num(l_name, "tint_alpha", dark).unwrap() * 255.0).round() as u32;
            let l_tint: [u32; 3] = if dark { [14, 18, 22] } else { [245, 246, 249] };
            let launcher_px: Vec<u8> = (0..W * H)
                .flat_map(|_| [(l_tint[0] * l_a / 255) as u8, (l_tint[1] * l_a / 255) as u8, (l_tint[2] * l_a / 255) as u8, l_a as u8])
                .collect();
            // Build popover glass pixels with a link ink block at (16, 48) inside the popover rect.
            let p_name = glass::material_of(ShellKind::Launcher, "sankasi-battery-menu").expect("popover glass material");
            let p_a = (glass::material_mode_num(p_name, "tint_alpha", dark).unwrap() * 255.0).round() as u32;
            let p_tint: [u32; 3] = if dark { [14, 18, 22] } else { [245, 246, 249] };
            let link_x: u32 = 16;
            let link_y: u32 = 48;
            let link_w: u32 = 80;
            let mut pop_px = Vec::with_capacity((POPOVER_W * POPOVER_H * 4) as usize);
            for y in 0..POPOVER_H {
                for x in 0..POPOVER_W {
                    if x >= link_x && x < link_x + link_w && y >= link_y && y < link_y + INK_H {
                        pop_px.extend_from_slice(&[link_ink[0], link_ink[1], link_ink[2], 255]);
                    } else {
                        pop_px.extend_from_slice(&[(p_tint[0] * p_a / 255) as u8, (p_tint[1] * p_a / 255) as u8, (p_tint[2] * p_a / 255) as u8, p_a as u8]);
                    }
                }
            }
            // Compose three layers: wallpaper → launcher → popover.
            let mut s = CompositorState::new(OutputConfig { name: "BL2265".into(), physical_size: (W, H), scale: 1.0, ..Default::default() });
            s.display_modes.reduced_motion = true;
            s.cursor_position = (-50.0, -50.0);
            s.windows_dark = dark;
            s.active_theme.variant = if dark { "dark".into() } else { "light".into() };
            crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "spec-plate".into());
            crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: img.as_raw().clone() });
            crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(2), ShellKind::Launcher, LAUNCHER, 50, 0, None, "sankasi-launcher".into());
            crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(2), ClientBufferPixels { width: W, height: H, scale: 1, pixels: launcher_px });
            crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(3), ShellKind::Launcher, pop_rect, 60, 0, None, "sankasi-battery-menu".into());
            crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(3), ClientBufferPixels { width: POPOVER_W, height: POPOVER_H, scale: 1, pixels: pop_px });
            glass::clear_glass_cache();
            glass::clear_clamps();
            let f = capture_screenshot(&s).expect("a frame");
            // Sample the link ink and the backdrop beside it within the popover region.
            let abs_link_x = rx + link_x;
            let abs_link_y = ry + link_y;
            let (fg, bg) = read(&f, abs_link_x, link_w, abs_link_y, abs_link_x + link_w + 12, 40);
            rows.push(Reading {
                material: "popover over launcher (stacked glass)",
                region: format!("{region} (at {rx},{ry}, wallpaper luma {m:.0})"),
                theme: if dark { "dark" } else { "light" },
                ink: "text_link_on_glass_stacked",
                fg,
                bg,
                ratio: crate::shell::material_tier::contrast_ratio(fg, bg),
            });
        }
    }
    artefact("bl2265-stacked-glass-link-contrast.md", "BL2265: link text on stacked glass (popover over launcher) contrast over the located brightest and darkest default-wallpaper regions at 3840 x 2160", &rows);
    let bad = failures(&rows);
    assert!(bad.is_empty(), "BL2265: text_link_on_glass_stacked under 4.5:1:\n{}", bad.join("\n"));
}
