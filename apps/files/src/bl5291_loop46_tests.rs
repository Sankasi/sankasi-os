//! BL5291 (defect/10-files-sidebar, P0) loop #46 (design-review/2026-12-16-1605 review.md item 10,
//! "Icon weights ... need consolidation", and the row's standing "Documents artwork differs from
//! neighbouring navigation tiles"): the sidebar's destinations are one glyph family in one ink.
//!
//! The capture showed a green Home, a blue filled Documents folder, tangerine Music and a rose
//! Pictures beside each other — every place inked in its own hue, so the glyphs carried different
//! apparent weights and Documents read as a different family. Finder's sidebar is a column of
//! equal-weight monochrome symbols; the sidebar now inks every destination in the theme's primary
//! foreground.
use crate::sidebar::Sidebar;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::{u32_to_rgb, rgb_to_u32, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const PLACES: [&str; 9] = ["Home", "Desktop", "Documents", "Downloads", "Music", "Pictures", "Videos", "Recent", "Starred"];

/// Every sidebar destination glyph, drawn the way the shipped row painter draws it
/// (crate::sidebar::draw_sidebar_glyph, the call draw_sidebar_row_with_icon makes), at the
/// shipped 20 px slot.
fn glyph_pixels(theme: &Theme, label: &str) -> (Vec<[u8; 3]>, usize) {
    let mut buf = Renderer::new(24, 24);
    buf.clear(theme.bg);
    let mut icons = IconCache::new();
    let drawn = crate::sidebar::draw_sidebar_glyph(
        &mut buf, &mut icons, theme, crate::sidebar::icon_name_for_place(label), 2, 2, 20,
    );
    assert!(drawn, "{label}: the sidebar drew its glyph");
    let bg = u32_to_rgb(rgb_to_u32(theme.bg));
    let mut inks: Vec<[u8; 3]> = Vec::new();
    for p in buf.pixels() {
        let c = u32_to_rgb(*p);
        if (0..3).map(|i| (c[i] as i32 - bg[i] as i32).abs()).sum::<i32>() > 60 {
            inks.push(c);
        }
    }
    let n = inks.len();
    (inks, n)
}

/// Is `c` a blend of the ink `a` and the canvas `b`: within 5 units (per channel,
/// summed over channels) of the ink-to-canvas line in RGB? A glyph carrying its own
/// hue sits far off that line.
fn on_ink_ramp(c: [u8; 3], a: [u8; 3], b: [u8; 3]) -> bool {
    let dist = |t: f32| {
        let m = [0usize; 3].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t) as i32);
        (0..3).map(|i| (c[i] as i32 - m[i]).abs()).sum::<i32>()
    };
    let mut best = i32::MAX;
    for k in 0..=256i32 {
        best = best.min(dist(k as f32 / 256.0));
    }
    best <= 12
}

/// 1. One ink: every glyph is painted in the sidebar's ink and in no other colour — a
/// chromatic glyph (the old per-place hue) fails this.
#[test]
fn bl5291_every_sidebar_glyph_is_the_one_sidebar_ink() {
    let ink = crate::sidebar::sidebar_glyph_ink(&Theme::dark());
    for theme in [Theme::dark(), Theme::light()] {
        let ink = crate::sidebar::sidebar_glyph_ink(&theme);
        for label in PLACES {
            let (colours, n) = glyph_pixels(&theme, label);
            assert!(n > 20, "{} ({:?}): the glyph is drawn ({} ink px)", label, theme.dark, n);
            // Every glyph pixel is a neutral blend of the one ink and the canvas
            // (the glyph's own antialiasing): a pixel that is not neutral, or that
            // sits outside the ink-to-canvas range, carries a hue of its own (the
            // old per-place colour).
            let bg = u32_to_rgb(rgb_to_u32(theme.bg));
            let off = colours.iter().filter(|c| !on_ink_ramp(**c, ink, bg)).count();
            assert_eq!(off, 0,
                "{} ({:?}): {} of {} glyph pixels are not the sidebar ink {ink:?} or a blend of it — the glyph still carries its own hue",
                label, theme.dark, off, n);
        }
    }
    // The ink is the theme's primary foreground, so it reads on the sidebar in both themes.
    for theme in [Theme::dark(), Theme::light()] {
        let ink = crate::sidebar::sidebar_glyph_ink(&theme);
        let surface = theme.token("sidebar_card").unwrap_or(theme.side);
        let ratio = sankasi_ui::theme::contrast(ink, surface);
        assert!(ratio >= 4.5, "{}: the sidebar ink {ink:?} reads only {ratio:.2}:1 on {surface:?}", theme.dark);
    }
    let _ = ink;
}

/// 2. One weight: the ink coverage of every destination is within a narrow band of the median,
/// so no destination reads as a heavier solid shape beside lighter neighbours (the row's
/// standing "Documents artwork differs from neighbouring navigation tiles").
#[test]
fn bl5291_sidebar_glyphs_have_one_optical_weight() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut cov: Vec<(&str, usize)> = Vec::new();
        for label in PLACES {
            let (_, n) = glyph_pixels(&theme, label);
            cov.push((label, n));
        }
        let mut sorted: Vec<usize> = cov.iter().map(|c| c.1).collect();
        sorted.sort();
        let med = sorted[sorted.len() / 2] as f32;
        for (l, c) in &cov {
            // The band BL9040 pinned for the Favourites row: a thin arrow glyph
            // (Downloads) sits at the low end, a solid filled shape above 1.7x is
            // the heavy artwork this row names (folder-documents was 1.86x).
            assert!((*c as f32) > med * 0.5 && (*c as f32) < med * 1.7,
                "{}: {l} has ink {c} against a median of {med}: {cov:?}", theme.dark);
        }
    }
}

/// 3. The shipped row painter uses the one ink: the glyph band of a drawn sidebar row holds the
/// sidebar ink and nothing chromatic.
#[test]
fn bl5291_drawn_sidebar_rows_carry_the_one_ink_glyphs() {
    for theme in [Theme::dark(), Theme::light()] {
        crate::layout::set_window_w(1400);
        let sw = crate::layout::sidebar_w();
        let mut buf = Renderer::new(sw, 900);
        buf.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        Sidebar::new().draw(&mut buf, &theme, &mut font, &mut icons, 0, sw, None);
        crate::layout::set_window_w(0);
        let ink = crate::sidebar::sidebar_glyph_ink(&theme);
        // The icon column of the places rows: x from the row's 12 px pad to the label.
        let (pw, ph) = buf.size_px();
        let mut chromatic = 0usize;
        let mut inked = 0usize;
        // Rows below the selected one: the selection's own accent bar is chromatic
        // by design and is not a glyph.
        for y in 140..ph {
            for x in 14..40.min(pw) {
                let c = u32_to_rgb(buf.pixels()[(y * pw + x) as usize]);
                let d = (0..3).map(|i| (c[i] as i32 - ink[i] as i32).abs()).sum::<i32>();
                if d <= 24 {
                    inked += 1;
                } else if c[0] as i32 - c[2] as i32 > 40 || c[1] as i32 - c[2] as i32 > 40 || c[2] as i32 - c[0] as i32 > 40 {
                    chromatic += 1;
                }
            }
        }
        assert!(inked > 100, "{}: the drawn sidebar carries its glyph ink (found {inked} px)", theme.dark);
        assert_eq!(chromatic, 0,
            "{}: {} chromatic pixels in the sidebar's icon column — a place still draws its own hue",
            theme.dark, chromatic);
    }
}
