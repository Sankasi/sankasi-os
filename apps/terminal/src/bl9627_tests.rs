//! BL9627 (astra58/terminal-ansi-palette-legibility): the review's `11-terminal.png` left ANSI-colour
//! readability unproven — large blurred colour blocks sat behind the prompt and nothing measured what the sixteen
//! foregrounds actually read as on the surface the window paints.
//!
//! The body is a solid slab now (BL9810/BL9984) and BL9948 paints the window opaque, so the FINAL CANVAS is
//! `TerminalState::solid_body_colour`: Obsidian's `window` (#15181D) in the dark look, white in the light look.
//! These tests capture a sixteen-colour fixture over the review's three wallpaper regions — cream, coral and teal —
//! in both looks, measure every foreground that reaches the screen, and pin the resolution's other two promises:
//! the hues stay the palette's, and no two slots collapse onto one colour. The clear gutters (design §2.1, 12 px)
//! are asserted unchanged: the fix resolves ink inside the card, it does not repaint the window's edges.

use super::*;
use crate::colors::{self, resolve_palette, PALETTE_NAMES};
use crate::term::TerminalState;
use sankasi_toolkit::render::u32_to_rgb;
use sankasi_ui::theme::Theme;

/// The review's three wallpaper regions behind the prompt (cream, coral and teal), as the capture showed them.
const REGIONS: [(&str, [u8; 3]); 3] = [
    ("cream", [255, 253, 208]),
    ("coral", [255, 127, 80]),
    ("teal", [0, 128, 128]),
];

/// The capture the row names, at the size the other terminal capture models use (bl9036, bl5292_loop74).
const CAPTURE_W: u32 = 900;
const CAPTURE_H: u32 = 508;

/// The fixture font: 18 px gives an 11 x 25 cell, so all sixteen rows of the fixture fit inside the 508 px
/// capture's card, and a glyph's core is fully covered — a measured pixel IS the ink.
const FIXTURE_FONT: f32 = 18.0;

/// The SGR a program sends for ANSI foreground slot `i` (30-37 for the first eight, 90-97 for the bright ones).
fn sgr_for(i: usize) -> u8 {
    if i < 8 { 30 + i as u8 } else { 90 + (i - 8) as u8 }
}

/// The sixteen-colour fixture: one row per foreground slot, each printed in its own slot.
fn fixture() -> Vec<u8> {
    let mut out = Vec::new();
    for i in 0..16usize {
        out.extend_from_slice(format!("\x1b[{}m{:02} ####################\x1b[0m\n", sgr_for(i), i).as_bytes());
    }
    out
}

/// One captured frame: the pixels, the buffer width, and the (x, y, w, h) band of every fixture slot's row.
struct Capture {
    px: Vec<[u8; 3]>,
    w: usize,
    bands: [(i32, i32, i32, i32); 16],
}

/// The window as the painter leaves it over one wallpaper region: the region shows in the clear gutters, the card
/// carries the final canvas, and the fixture is drawn through the shipped `TerminalState::draw_at`.
fn render_over(theme: &Theme, region: [u8; 3]) -> Capture {
    let mut t = TerminalState::new(60, 20, 64);
    t.set_font_px(FIXTURE_FONT);
    t.palette = resolve_palette("system", theme).colors;
    t.feed_bytes(&fixture());
    let mut buf = Renderer::new(CAPTURE_W, CAPTURE_H);
    // the backdrop the review showed, then the card the painter fills with the canvas (BL9948: an opaque window)
    buf.clear(region);
    let (cx, cy, cw, ch) = crate::terminal_card_rect(CAPTURE_W, CAPTURE_H);
    buf.fill_rect(cx, cy, cw, ch, TerminalState::solid_body_colour(theme));
    let mut font = FontCache::new(FIXTURE_FONT);
    let top = crate::tabs::grid_top() as i32;
    t.draw_at(&mut buf, theme, &mut font, 0, top);
    let (bw, _) = buf.size();
    let bands = std::array::from_fn(|i| {
        let y = top + (i as i32) * t.cell_h as i32;
        (cx, y, cw as i32, t.cell_h as i32)
    });
    Capture { px: buf.pixels().iter().map(|&p| u32_to_rgb(p)).collect(), w: bw as usize, bands }
}

/// The pixels of one fixture row's band, inside the card.
fn band_pixels(cap: &Capture, i: usize) -> Vec<[u8; 3]> {
    let (x0, y0, cw, ch) = cap.bands[i];
    let y0 = y0.max(0) as usize;
    let x0 = x0.max(0) as usize;
    let y1 = (y0 as i32 + ch).min(CAPTURE_H as i32) as usize;
    let x1 = (x0 as i32 + cw).min(CAPTURE_W as i32) as usize;
    let mut out = Vec::with_capacity(y1.saturating_sub(y0) * x1.saturating_sub(x0));
    for y in y0..y1 {
        for x in x0..x1 {
            out.push(cap.px[y * cap.w + x]);
        }
    }
    out
}

/// BL9627: a sixteen-colour fixture captured over cream, coral and teal in both looks — every foreground that
/// reaches the screen holds 4.5:1 on the final canvas, and the ink on the screen is the resolved ink, not the
/// palette's raw value.
#[test]
fn bl9627_sixteen_colours_read_on_the_final_canvas_over_every_region() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let canvas = TerminalState::solid_body_colour(&theme);
        let raw = resolve_palette("system", &theme).colors;
        let inks = colors::ansi_inks_on(&raw, canvas);
        let look = if dark { "dark" } else { "light" };
        let mut measured: Vec<String> = Vec::new();
        for (region_name, region) in REGIONS.iter() {
            let cap = render_over(&theme, *region);
            for i in 0..16usize {
                let ink = inks[i];
                let was_raw = raw[i];
                // the ink the resolution chose, measured on the canvas the window paints
                let k = colors::contrast_ratio(ink, canvas);
                assert!(k >= 4.5, "{look} over {region_name}: slot {i} ink {ink:?} is {k:.2}:1 on the {canvas:?} canvas");
                // and the screen shows that ink: pixels at the resolved value, inside this row's band
                let at_ink = band_pixels(&cap, i).iter().filter(|c| (0..3).all(|ch| ((*c)[ch] as i32 - ink[ch] as i32).abs() <= 6)).count();
                assert!(at_ink > 0, "{look} over {region_name}: slot {i} paints no pixel at its resolved ink {ink:?}");
                // the most contrasting pixel of the row is the ink itself, never something fainter
                let best = band_pixels(&cap, i).iter().map(|c| colors::contrast_ratio(*c, canvas)).fold(0.0f64, f64::max);
                assert!(best >= 4.5, "{look} over {region_name}: slot {i}'s most contrasting pixel is {best:.2}:1 on the {canvas:?} canvas");
                if dark && *region_name == "cream" {
                    let was = colors::contrast_ratio(was_raw, canvas);
                    measured.push(format!("slot {i}: {was_raw:?} -> {ink:?} ({k:.1}:1, the raw {was_raw:?} was {was:.1}:1)"));
                }
            }
        }
        if dark {
            let joined = measured.join("\n");
            println!("BL9627 the dark look on the {canvas:?} canvas:");
            println!("{joined}");
        }
    }
}

/// BL9627: the same fixture over the same three regions paints the same sixteen inks — the resolution is a
/// property of the canvas, not of whatever the wallpaper happens to put behind the window.
#[test]
fn bl9627_the_resolved_ink_is_the_same_in_every_region() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let canvas = TerminalState::solid_body_colour(&theme);
        let inks = colors::ansi_inks_on(&resolve_palette("system", &theme).colors, canvas);
        let look = if dark { "dark" } else { "light" };
        let mut first: Option<Vec<[u8; 3]>> = None;
        for (_, region) in REGIONS.iter() {
            let cap = render_over(&theme, *region);
            let seen: Vec<[u8; 3]> = (0..16usize)
                .map(|i| {
                    let ink = inks[i];
                    let found = band_pixels(&cap, i).iter().copied().find(|c| (0..3).all(|ch| ((*c)[ch] as i32 - ink[ch] as i32).abs() <= 6));
                    assert!(found.is_some(), "{look}: slot {i} paints no pixel at its resolved ink {ink:?}");
                    found.unwrap()
                })
                .collect();
            match &first {
                None => first = Some(seen),
                Some(want) => assert_eq!(want, &seen, "{look}: the ink a slot draws changed with the region behind the window"),
            }
        }
    }
}

/// BL9627: the resolution holds the bar for every built-in palette in both looks, keeps the hue and the saturation
/// of every colour it moves, and never puts two slots closer together than the palette itself keeps them.
#[test]
fn bl9627_every_builtin_palette_resolves_readably_and_keeps_its_hues() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let canvas = TerminalState::solid_body_colour(&theme);
        let look = if dark { "dark" } else { "light" };
        for name in PALETTE_NAMES.iter() {
            let pal = resolve_palette(name, &theme);
            let inks = colors::ansi_inks_on(&pal.colors, canvas);
            // the closest pair the palette itself keeps: the resolved set is never made less distinct than it
            let mut src_min = f64::MAX;
            for i in 0..16 {
                for j in (i + 1)..16 {
                    src_min = src_min.min(colors::delta_e(pal.colors[i], pal.colors[j]));
                }
            }
            let sep = src_min.min(colors::ANSI_DISTINCT_FLOOR);
            for i in 0..16 {
                let src = pal.colors[i];
                let ink = inks[i];
                let k = colors::contrast_on(ink, canvas);
                assert!(k >= 4.5, "{name} {look}: slot {i} ink {ink:?} is {k:.2}:1 on the {canvas:?} canvas");
                if ink == src {
                    continue; // untouched: the palette's own colour is what the screen shows
                }
                // a colour that moved kept its hue: it was moved along its value axis, or mixed toward the
                // extreme when the axis could not reach the bar, and both keep the hue exactly. Chroma is the
                // one thing given up, and only where a hue cannot reach the bar on its value axis alone.
                // A near-grey has no hue to keep - its channels differ by a rounding's width, so its hue angle
                // is noise - and is not held to it.
                let (h0, s0, _) = hsv_of(src);
                if s0 >= 0.05 {
                    let (h1, _, _) = hsv_of(ink);
                    let dh = (h0 - h1).abs().min(360.0 - (h0 - h1).abs());
                    assert!(dh <= 2.0, "{name} {look}: slot {i} moved from {src:?} to {ink:?} and lost its hue ({h0:.1} -> {h1:.1})");
                }
                assert_ne!(ink, [255, 255, 255], "{name} {look}: slot {i} {src:?} became plain white instead of keeping a hue");
                assert_ne!(ink, [0, 0, 0], "{name} {look}: slot {i} {src:?} became plain black instead of keeping a hue");
            }
            for i in 0..16 {
                for j in (i + 1)..16 {
                    let d = colors::delta_e(inks[i], inks[j]);
                    let a = inks[i];
                    let b = inks[j];
                    assert!(d >= sep - 0.5, "{name} {look}: slots {i} and {j} collapsed to {a:?} and {b:?} ({d:.1} apart, the palette keeps {sep:.1})");
                }
            }
        }
    }
}

/// Hue, saturation and value of an sRGB colour — the resolution's own frame (colors.rs keeps its copy private).
fn hsv_of(rgb: [u8; 3]) -> (f64, f64, f64) {
    let (r, g, b) = (rgb[0] as f64 / 255.0, rgb[1] as f64 / 255.0, rgb[2] as f64 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let d = mx - mn;
    let h = if d <= 0.0 {
        0.0
    } else if mx == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if mx == g {
        60.0 * (((b - r) / d) + 2.0)
    } else {
        60.0 * (((r - g) / d) + 4.0)
    };
    ((h + 360.0) % 360.0, if mx <= 0.0 { 0.0 } else { d / mx }, mx)
}

/// BL9627: the clear gutters are unchanged. The card still leaves the design §2.1 12 px on the sides and the
/// bottom, and the region behind the window still shows in them: the fix resolves ink inside the card, it does
/// not paint over the owner's clear gutters.
#[test]
fn bl9627_the_clear_gutters_are_unchanged() {
    let (x, y, w, h) = crate::terminal_card_rect(CAPTURE_W, CAPTURE_H);
    let (left, right, bottom) = (x, CAPTURE_W as i32 - (x + w as i32), CAPTURE_H as i32 - (y + h as i32));
    assert!(left == 12 && left == right && right == bottom, "the clear gutters on the sides and the bottom are the design §2.1 12 px: {left}/{right}/{bottom}");
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let (region_name, region) = REGIONS[0];
        let cap = render_over(&theme, region);
        let x_edge = x.max(0) as usize;
        let mut gutters = 0usize;
        for yy in 0..CAPTURE_H as usize {
            for xx in 0..x_edge {
                if cap.px[yy * cap.w + xx] == region {
                    gutters += 1;
                }
            }
        }
        assert!(gutters > 0, "dark look {dark}: the {region_name} gutter is gone — the fix painted over the clear gutters");
    }
}