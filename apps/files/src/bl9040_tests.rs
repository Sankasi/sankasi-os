//! BL9040 (defect/files-loop66-round2): Files, loop 66 (design-review/2026-12-12-0545 review.md items 13, 14 and 28, macos-review.md 13, 14, 28).
use crate::sidebar::Sidebar;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn draw_sidebar(theme: &Theme, win_w: u32, h: u32) -> (Renderer, u32) {
    crate::layout::set_window_w(win_w);
    let sw = crate::layout::sidebar_w();
    let mut buf = Renderer::new(sw + 8, h);
    buf.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    Sidebar::new().draw(&mut buf, theme, &mut font, &mut icons, 0, sw, None);
    crate::layout::set_window_w(0);
    (buf, sw)
}

/// Rows (y) of `buf` with ink in columns `x0..x1`, as runs of consecutive rows: `(first, last)`.
fn ink_runs(buf: &Renderer, theme: &Theme, x0: u32, x1: u32) -> Vec<(u32, u32)> {
    let (pw, ph) = buf.size_px();
    let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for y in 0..ph {
        let ink = (x0..x1.min(pw)).any(|x| {
            let c = u32_to_rgb(buf.pixels()[(y * pw + x) as usize]);
            let b = u32_to_rgb(bg);
            (0..3).map(|i| (c[i] as i32 - b[i] as i32).abs()).sum::<i32>() > 60
        });
        if ink {
            match runs.last_mut() {
                Some(r) if r.1 + 1 == y => r.1 = y,
                _ => runs.push((y, y)),
            }
        }
    }
    runs
}

/// 1. The collapsed strip (a window under 1000 px, a tiled half) is ICONS ONLY: no truncated label fragments ("Ho...", "Doc...") under the icons.
/// Text is the only thing that follows the font size, so the strip drawn with a 13 px and with a 26 px font is the same picture: nothing in it is text.
#[test]
fn bl9040_the_collapsed_sidebar_is_icons_only() {
    for theme in [Theme::dark(), Theme::light()] {
        let draw_with = |size: f32| {
            crate::layout::set_window_w(960);
            let sw = crate::layout::sidebar_w();
            assert_eq!(sw, crate::layout::COLLAPSED_W);
            let mut buf = Renderer::new(sw + 8, 900);
            buf.clear(theme.bg);
            let mut font = FontCache::new(size);
            let mut icons = IconCache::new();
            Sidebar::new().draw(&mut buf, &theme, &mut font, &mut icons, 0, sw, None);
            crate::layout::set_window_w(0);
            buf.pixels().to_vec()
        };
        let (small, big) = (draw_with(13.0), draw_with(26.0));
        let differing = small.iter().zip(&big).filter(|(a, b)| a != b).count();
        assert_eq!(differing, 0, "dark={}: the collapsed strip has text in it ({differing} px follow the font size)", theme.dark);
        let runs = ink_runs_of(&small, 64, 900, &theme, 0, 56);
        assert!(runs.len() >= 3, "dark={}: the icons are drawn ({} runs)", theme.dark, runs.len());
    }
}

fn ink_runs_of(px: &[u32], pw: u32, ph: u32, theme: &Theme, x0: u32, x1: u32) -> Vec<(u32, u32)> {
    let bg = u32_to_rgb(sankasi_toolkit::render::rgb_to_u32(theme.bg));
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for y in 0..ph {
        if (x0..x1).any(|x| { let c = u32_to_rgb(px[(y * pw + x) as usize]); (0..3).map(|i| (c[i] as i32 - bg[i] as i32).abs()).sum::<i32>() > 60 }) {
            match runs.last_mut() { Some(r) if r.1 + 1 == y => r.1 = y, _ => runs.push((y, y)) }
        }
    }
    runs
}

/// 2. The sidebar's icons are one family: the Favourites icons, drawn as the sidebar draws them (its hue, its glyph, 20 px), have the same optical weight (a
/// flat outline glyph), none a solid filled shape beside outline neighbours (review item 14: "outline icons mix with filled folder artwork").
#[test]
fn bl9040_favourites_icons_have_one_optical_weight() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut icons = IconCache::new();
        let mut cov: Vec<(&str, usize)> = Vec::new();
        for label in ["Home", "Desktop", "Documents", "Downloads", "Music", "Pictures", "Videos", "Recent", "Starred"] {
            let mut buf = Renderer::new(24, 24);
            buf.clear(theme.bg);
            let drawn = sankasi_toolkit::icon_tile::icon_glyph(&mut buf, &theme, &mut icons, crate::sidebar::hue_for_place(label), crate::sidebar::icon_name_for_place(label), 2, 2, 20, false);
            assert!(drawn, "{label} draws a glyph");
            let bg = u32_to_rgb(sankasi_toolkit::render::rgb_to_u32(theme.bg));
            let n = buf.pixels().iter().filter(|p| { let c = u32_to_rgb(**p); (0..3).map(|i| (c[i] as i32 - bg[i] as i32).abs()).sum::<i32>() > 60 }).count();
            cov.push((label, n));
        }
        let mut sorted: Vec<usize> = cov.iter().map(|c| c.1).collect();
        sorted.sort();
        let med = sorted[sorted.len() / 2] as f32;
        for (l, c) in &cov {
            assert!((*c as f32) > med * 0.5 && (*c as f32) < med * 1.7, "dark={}: {l} has ink {c} against a median of {med}: {cov:?}", theme.dark);
        }
    }
}

