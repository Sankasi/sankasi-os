//! BL10088 (design review 17 Dec 10:46 PM: "battery icon is not matching Mac, can you screenshot and make it the same"): the tray
//! battery drawn the way SF Symbols' `battery.*` draws the macOS menu-bar one — an outline, a gap, a fill bar, a terminal —
//! checked at 1x and 2x for 100 / 50 / 10 % against a reference drawing of the symbol written here from the symbol's own
//! description, and against the facts the owner's capture was missing (no solid pill, no knocked-out plug).
use crate::draw::{
    battery_inner, paint_battery_glyph, paint_labelled_battery, BATTERY_ALPHA, BATTERY_BODY, BATTERY_GAP, BATTERY_INK_W,
    BATTERY_LOW, BATTERY_NUB, BATTERY_RADIUS, BATTERY_STROKE,
};
use crate::solid_bar::{BarPalette, BAR_BG, BAR_INK};
use sankasi_ui::theme::Theme;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

/// (charging, on AC) — discharging, charging, on power and not charging.
const STATES: [(bool, bool); 3] = [(false, false), (true, true), (false, true)];
const CHARGES: [u8; 3] = [100, 50, 10];

/// The canvas both drawings land on: the bar's near-black, the glyph's slot at (4, 8.5).
const CANVAS: (f32, f32) = (BATTERY_INK_W + 8.0, 28.0);
const SLOT: (f32, f32) = (4.0, 8.5);

/// The shipped glyph over the bar's near-black, at `scale` — what the owner sees.
fn shipped(theme: &Theme, percent: u8, state: (bool, bool), scale: f32) -> Pixmap {
    let (w, h) = CANVAS;
    let mut pm = Pixmap::new((w * scale) as u32, (h * scale) as u32).unwrap();
    pm.fill(solid(BAR_BG));
    glyph_onto(&mut pm, theme, percent, state, scale);
    pm
}

/// The shipped glyph on a clear canvas: for the scans that measure its ink, where the bar under it must stay transparent.
fn shipped_bare(theme: &Theme, percent: u8, state: (bool, bool), scale: f32) -> Pixmap {
    let (w, h) = CANVAS;
    let mut pm = Pixmap::new((w * scale) as u32, (h * scale) as u32).unwrap();
    glyph_onto(&mut pm, theme, percent, state, scale);
    pm
}

fn glyph_onto(pm: &mut Pixmap, theme: &Theme, percent: u8, state: (bool, bool), scale: f32) {
    paint_battery_glyph(pm, theme, false, SLOT.0, SLOT.1, BATTERY_INK_W, BATTERY_BODY.1, state.0, percent, state.1, scale, 0.0);
}

fn solid(c: [u8; 3]) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], 255)
}

/// The pixel at (`x`, `y`) logical px from the glyph's top left, where the painter's integer blit puts it.
fn px(pm: &Pixmap, x: f32, y: f32, scale: f32) -> tiny_skia::PremultipliedColorU8 {
    let ox = (SLOT.0 * scale).round() / scale;
    let oy = (SLOT.1 * scale).round() / scale;
    pm.pixel(((ox + x) * scale) as u32, ((oy + y) * scale) as u32).unwrap()
}

/// BL10088: the reference — the macOS menu-bar battery as SF Symbols draws it, written here from the symbol's own
/// description and its own numbers (22 x 11, radius 3, 1 px outline, 1 px gap, 1.5 x 4.5 terminal, 90 % white), not from
/// the painter's constants: a change to the painter's geometry shows up as a difference against this drawing.
fn reference(percent: u8, state: (bool, bool), scale: f32) -> Pixmap {
    let ink = Theme::dark().token("text_primary").unwrap();
    // the symbol's numbers, as the row states them
    const BW: f32 = 22.0;
    const BH: f32 = 11.0;
    const R: f32 = 3.0;
    const LINE: f32 = 1.0;
    const GAP: f32 = 1.0;
    const NUB: (f32, f32) = (1.5, 4.5);
    const WHITE: f32 = 0.9;
    let pal = BarPalette::new();
    let (cw, ch) = CANVAS;
    let mut pm = Pixmap::new((cw * scale) as u32, (ch * scale) as u32).unwrap();
    pm.fill(solid(BAR_BG));
    // the slot, where the painter's own integer blit lands it
    let tr = Transform::from_scale(scale, scale).post_translate((SLOT.0 * scale).round(), (SLOT.1 * scale).round());
    let paint = |c: [u8; 3], a: f32| {
        let mut p = Paint::default();
        p.set_color(Color::from_rgba8(c[0], c[1], c[2], (a * 255.0) as u8));
        p.anti_alias = true;
        p
    };
    let edged = |width: f32| {
        // logical px: the transform above scales the stroke with the drawing
        let mut s = tiny_skia::Stroke { width: width, ..Default::default() };
        s.line_cap = tiny_skia::LineCap::Round;
        s.line_join = tiny_skia::LineJoin::Round;
        s
    };
    // a rounded rectangle: four straight sides and four circular corners, each a cubic of the kappa constant
    let rr = |x: f32, y: f32, w: f32, h: f32, r: f32| {
        let r = r.min(w / 2.0).min(h / 2.0);
        let k = 0.552_284_8 * r;
        let mut pb = PathBuilder::new();
        pb.move_to(x + r, y);
        pb.line_to(x + w - r, y);
        pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
        pb.line_to(x + w, y + h - r);
        pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
        pb.line_to(x + r, y + h);
        pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
        pb.line_to(x, y + r);
        pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
        pb.close();
        pb.finish()
    };
    // the outline: the body's rectangle stroked 1 px with its outer edge on the body's edge
    if let Some(path) = rr(LINE / 2.0, LINE / 2.0, BW - LINE, BH - LINE, R - LINE / 2.0) {
        pm.stroke_path(&path, &paint(ink, WHITE), &edged(LINE), tr, None);
    }
    // the terminal
    if let Some(path) = rr(BW + GAP, (BH - NUB.1) / 2.0, NUB.0, NUB.1, NUB.0 / 2.0) {
        pm.fill_path(&path, &paint(ink, WHITE), FillRule::Winding, tr, None);
    }
    // the fill bar: the inner rectangle (1 px of air inside the 1 px outline), as wide as the charge
    let p = percent.min(100) as f32 / 100.0;
    if p > 0.0 {
        let (ix, iy, iw, ih) = (LINE + GAP, LINE + GAP, BW - 2.0 * (LINE + GAP), BH - 2.0 * (LINE + GAP));
        let w = (iw * p).max(2.0).min(iw);
        if let Some(path) = rr(ix, iy, w, ih, 1.0) {
            let col = if percent <= 10 { pal.danger } else { ink };
            pm.fill_path(&path, &paint(col, WHITE), FillRule::Winding, tr, None);
        }
    }
    // the mark: the bolt over the fill while charging, a small plug on power and not charging
    let k = 0.9; // the mark is drawn in a 7 (bolt) or 8 (plug) wide box, 9 px tall in the body
    let oy = (BH - 9.0) / 2.0;
    if state.0 {
        let ox = (BW - 7.0 * k) / 2.0;
        let mut pb = PathBuilder::new();
        pb.move_to(4.9 * k + ox, oy);
        for (x, y) in [(0.0, 5.7), (3.1, 5.7), (2.1, 10.0), (7.0, 4.2), (3.9, 4.2)] {
            pb.line_to(x * k + ox, y * k + oy);
        }
        pb.close();
        if let Some(path) = pb.finish() {
            pm.fill_path(&path, &paint(ink, WHITE), FillRule::Winding, tr, None);
            pm.stroke_path(&path, &paint(BAR_BG, 1.0), &edged(1.0), tr, None);
        }
    } else if state.1 {
        let ox = (BW - 8.0 * k) / 2.0;
        let mut pb = PathBuilder::new();
        pb.move_to(2.6 * k + ox, 0.4 * k + oy);
        pb.line_to(2.6 * k + ox, 3.0 * k + oy);
        pb.move_to(5.4 * k + ox, 0.4 * k + oy);
        pb.line_to(5.4 * k + ox, 3.0 * k + oy);
        if let Some(head) = rr(1.2 * k + ox, 3.0 * k + oy, 5.6 * k, 3.6 * k, 1.0) {
            pb.push_path(&head);
        }
        pb.move_to(4.0 * k + ox, 6.6 * k + oy);
        pb.line_to(4.0 * k + ox, 9.6 * k + oy);
        if let Some(path) = pb.finish() {
            pm.stroke_path(&path, &paint(BAR_BG, 1.0), &edged(2.6), tr, None);
            pm.stroke_path(&path, &paint(ink, WHITE), &edged(1.1), tr, None);
        }
    }
    pm
}

/// How far the shipped glyph is from the reference, over the pixels where EITHER drawing has ink: the mean per channel
/// (0..255), how many of those pixels are more than a sixth of the range off, and how many were compared.
fn against_reference(percent: u8, state: (bool, bool), scale: f32) -> (f64, u32, usize) {
    let theme = Theme::dark();
    let got = shipped(&theme, percent, state, scale);
    let want = reference(percent, state, scale);
    let (gw, gh) = (got.width() as usize, got.height() as usize);
    let (ww, wh) = (want.width() as usize, want.height() as usize);
    let (mut sum, mut off, mut all) = (0.0f64, 0u32, 0usize);
    for y in 0..gh.min(wh) {
        for x in 0..gw.min(ww) {
            let a = got.pixel(x as u32, y as u32).unwrap();
            let b = want.pixel(x as u32, y as u32).unwrap();
            let d = (a.red() as i32 - b.red() as i32).abs() + (a.green() as i32 - b.green() as i32).abs() + (a.blue() as i32 - b.blue() as i32).abs();
            let per = d as f64 / 3.0;
            if !is_bar(a) || !is_bar(b) {
                sum += per;
                all += 1;
                // a pixel more than a sixth of the range off: at 1x an antialiased edge can land either side of the
                // line, so a few of those are the rasteriser's, not a difference in the drawing
                if per > 42.0 { off += 1; }
            }
        }
    }
    (sum / all as f64, off, all)
}

/// The golden: every charge x every power state at 1x and 2x, against the reference drawing of the symbol.
#[test]
fn bl10088_golden_the_glyph_matches_the_sf_symbols_reference_at_1x_and_2x() {
    for scale in [1.0_f32, 2.0] {
        for percent in CHARGES {
            for state in STATES {
                let (mean, off, all) = against_reference(percent, state, scale);
                assert!(all > 50, "{percent} % {state:?} at {scale}x: only {all} pixels were compared");
                assert!(mean <= 6.0, "{percent} % {state:?} at {scale}x: {mean:.2} levels off the reference on average");
                let share = off as f64 / all as f64;
                // a couple of antialiased edge pixels at 1x are the rasteriser's, not a difference in the drawing
                assert!(off <= 4 && share <= 0.02, "{percent} % {state:?} at {scale}x: {off} of {all} pixels are a sixth off the reference");
            }
        }
    }
}

/// The four things the owner's PC5 capture was missing, measured off the shipped pixels at both scales.
#[test]
fn bl10088_the_glyph_is_an_outline_with_a_gap_and_a_fill_bar() {
    let theme = Theme::dark();
    let pal = BarPalette::new();
    let ink = theme.token("text_primary").unwrap();
    for scale in [1.0_f32, 2.0] {
        for percent in [10_u8, 50, 100] {
            let pm = shipped(&theme, percent, (false, false), scale);
            let px = |x: f32, y: f32| px(&pm, x, y, scale);
            let mid = BATTERY_BODY.1 / 2.0;
            // the outline's own stroke
            let outline = px(BATTERY_STROKE / 2.0, mid);
            assert!(near(outline, ink, BATTERY_ALPHA), "the outline is the bar's ink at {BATTERY_ALPHA}: {outline:?} at {percent} % {scale}x");
            // the 1 px gap inside the outline is empty, at every charge below a full one
            if percent < 100 {
                let gap = px(BATTERY_STROKE + BATTERY_GAP / 2.0, mid);
                assert!(is_bar(gap), "the gap between the outline and the fill is empty at {percent} % {scale}x: {gap:?}");
            }
            // the fill bar: its colour, and its width follows the charge
            let (ix, _, iw, ih) = battery_inner();
            let want = if percent <= BATTERY_LOW { pal.danger } else { ink };
            let filled = px(ix + 0.5, mid);
            assert!(near(filled, want, BATTERY_ALPHA), "the fill at {percent} % {scale}x is {filled:?}, expected {want:?}");
            let edge = ix + iw * percent as f32 / 100.0;
            let before = px(edge - 0.75, mid);
            assert!(near(before, want, BATTERY_ALPHA), "the fill reaches {edge:.1} at {percent} % {scale}x: {before:?}");
            assert!(ih > 0.0 && edge <= ix + iw + 0.01, "the fill stays inside the body at {percent} % {scale}x");
            // a charge below 100 % leaves the right part of the body empty: no solid pill
            if percent < 100 {
                let tail = px(ix + iw - 0.5, mid);
                assert!(is_bar(tail), "{percent} % at {scale}x: the body is not a solid pill: {tail:?}");
            }
        }
    }
}

/// The terminal: 1.5 x 4.5 px, rounded, right of the body with a gap of its own.
#[test]
fn bl10088_the_terminal_is_a_small_rounded_nub() {
    let (gap, nw, nh) = BATTERY_NUB;
    let theme = Theme::dark();
    for scale in [1.0_f32, 2.0] {
        let pm = shipped_bare(&theme, 60, (false, false), scale);
        let rows = |x: f32| {
            let xs = (((SLOT.0 + x) * scale).round()) as u32;
            (0..pm.height()).filter(|y| pm.pixel(xs, *y).unwrap().alpha() > 0).collect::<Vec<u32>>()
        };
        let nub = rows(BATTERY_BODY.0 + gap + nw / 2.0);
        let h = (nub.last().unwrap() - nub.first().unwrap() + 1) as f32 / scale;
        assert!((h - nh).abs() <= 1.0, "the terminal is {h} px tall at {scale}x, expected {nh}");
        let cols = |y: f32| {
            let ys = (((SLOT.1 + y) * scale).round()) as u32;
            (0..pm.width()).filter(|x| pm.pixel(*x, ys).unwrap().alpha() > 0).collect::<Vec<u32>>()
        };
        let y = BATTERY_BODY.1 / 2.0;
        let across = cols(y);
        let left = *across.iter().find(|&&x| (x as f32 / scale - SLOT.0) >= BATTERY_BODY.0 + gap).unwrap();
        let w = (across.last().unwrap() - left + 1) as f32 / scale;
        assert!((w - nw).abs() <= 1.0, "the terminal is {w} px wide at {scale}x, expected {nw}");
    }
}

/// Charging: the bolt sits OVER the fill, its thin dark outline the only thing that tells it from the white fill it
/// stands on. On power and not charging: the plug, the same way. Discharging: no mark at all.
#[test]
fn bl10088_the_mark_reads_on_the_fill() {
    let pal = BarPalette::new();
    let (ix, iy, iw, ih) = battery_inner();
    for scale in [1.0_f32, 2.0] {
        // the body's inner rectangle, scanned: how much of it is the bar's white, how much the dark outline
        let scan = |state: (bool, bool)| {
            let pm = shipped(&Theme::dark(), 100, state, scale);
            let white = over(Theme::dark().token("text_primary").unwrap(), BATTERY_ALPHA);
            let r_pad = (3.0 * scale) as u32;
            let (mut plain, mut dark) = (0.0f64, 0.0f64);
            // inside the fill bar's own rounded corners, so an edge pixel is never mistaken for the mark
            let (m, n) = (r_pad, r_pad);
            for y in m..(ih * scale) as u32 - m {
                for x in n..(iw * scale) as u32 - n {
                    let c = px(&pm, ix + (x as f32) / scale, iy + (y as f32) / scale, scale);
                    let got = [c.red() as i32, c.green() as i32, c.blue() as i32];
                    let d = (0..3).map(|i| (got[i] - white[i] as i32).abs()).sum::<i32>();
                    if d <= 12 { plain += 1.0; } else if got[0] < 150 && got[1] < 150 { dark += 1.0; }
                }
            }
            (plain, dark)
        };
        let (bolt_white, bolt_edge) = scan((true, true));
        assert!(bolt_edge > 0.5, "the charging bolt has a dark outline at {scale}x: {bolt_edge} px of it");
        assert!(bolt_white > 0.5, "the charging bolt stands on the white fill at {scale}x: {bolt_white} px of fill left");
        let (plug_white, plug_edge) = scan((false, true));
        assert!(plug_edge > 0.5, "the plug has a dark outline at {scale}x: {plug_edge} px of it");
        assert!(plug_white > 0.5, "the plug stands on the white fill at {scale}x: {plug_white} px of fill left");
        let (bare_white, bare_edge) = scan((false, false));
        assert_eq!(bare_edge, 0.0, "discharging draws no mark at {scale}x: {bare_edge} px of dark");
        assert!(bare_white > bolt_white, "the whole fill is there while discharging at {scale}x");
    }
}

/// At or below 10 % the fill is the bar's red; above it, the bar's white.
#[test]
fn bl10088_low_is_red() {
    let pal = BarPalette::new();
    let ink = Theme::dark().token("text_primary").unwrap();
    for scale in [1.0_f32, 2.0] {
        let colour = |percent: u8| {
            let pm = shipped(&Theme::dark(), percent, (false, false), scale);
            let (ix, _, _, _) = battery_inner();
            px(&pm, ix + 0.5, BATTERY_BODY.1 / 2.0, scale)
        };
        for percent in [1_u8, 5, BATTERY_LOW] {
            let c = colour(percent);
            assert!(near(c, pal.danger, BATTERY_ALPHA), "{percent} % at {scale}x is {c:?}, expected the bar's red");
        }
        for percent in [11_u8, 50, 100] {
            let c = colour(percent);
            assert!(near(c, ink, BATTERY_ALPHA), "{percent} % at {scale}x is {c:?}, expected the bar's white");
        }
    }
}

/// The optical size next to the Wi-Fi glyph: the Wi-Fi is 16 px of a narrow-ish mark, the battery 11 px of a wide one.
/// Their optical sizes — the side of the square of the same area — agree, which is what makes them read as one row.
#[test]
fn bl10088_the_optical_size_matches_the_wifi_glyph() {
    let wifi = crate::glyphs::bar_glyph_ink_w_h("wifi", 1.0, crate::glyphs::BAR_ICON_PX).expect("the Wi-Fi glyph");
    let optical = |w: f32, h: f32| (w * h).sqrt();
    let (got, want) = (optical(BATTERY_INK_W, BATTERY_BODY.1), optical(wifi, crate::glyphs::BAR_ICON_PX));
    assert!(((got - want) / want).abs() <= 0.15, "the battery's optical size {got:.1} is off the Wi-Fi's {want:.1}");
}

/// The percentage left of the battery is the menu bar's 12 pt (BL9873 had 13), on the battery's middle.
#[test]
fn bl10088_the_percentage_is_12_pt_left_of_the_battery() {
    for scale in [1.0_f32, 2.0] {
        let theme = Theme::dark();
        let mut pm = Pixmap::new((100.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
        paint_labelled_battery(&mut pm, &theme, false, 0.0, 0.0, 100.0, 28.0, false, 82, false, scale, 0.0);
        let ys: Vec<u32> = (0..pm.height()).filter(|y| (0..pm.width()).any(|x| pm.pixel(x, *y).unwrap().alpha() > 96)).collect();
        let h = (ys.last().unwrap() - ys.first().unwrap() + 1) as f32 / scale;
        // "82%" is a digit run plus a per-cent sign: the digits are 12 pt, the sign a little taller
        assert!((h - 12.0 * 0.727 - 1.5).abs() <= 1.5, "{scale}x: the label is {h:.1} px tall, 12 pt is {}", 12.0 * 0.727);
        assert!(((ys.first().unwrap() + ys.last().unwrap()) as f32 / 2.0 / scale - 14.0).abs() <= 1.5, "{scale}x: the label sits on the tray's middle");
    }
}

/// A pixel is `col` at `alpha` over the bar's near-black, within a couple of levels.
/// The pixel is the bar's own surface: nothing of the glyph is there.
fn is_bar(c: tiny_skia::PremultipliedColorU8) -> bool {
    let got = [c.red() as i32, c.green() as i32, c.blue() as i32];
    (0..3).all(|i| (got[i] - BAR_BG[i] as i32).abs() <= 3)
}

/// `col` at `alpha` over the bar's near-black.
fn over(col: [u8; 3], alpha: f32) -> [u8; 3] {
    (0..3).map(|i| (col[i] as f32 * alpha + BAR_BG[i] as f32 * (1.0 - alpha)).round() as u8).collect::<Vec<u8>>()
        .try_into().unwrap()
}

fn near(c: tiny_skia::PremultipliedColorU8, col: [u8; 3], alpha: f32) -> bool {
    let want = over(col, alpha);
    let got = [c.red(), c.green(), c.blue()];
    (0..3).all(|i| (got[i] as i32 - want[i] as i32).abs() <= 3)
}

/// SANKASI_BL10088_SHEET=<file.png>: the golden at 2x — three charges x three power states, the reference under the
/// shipped glyph, over the bar's own black.
#[test]
fn bl10088_sheet() {
    let Ok(path) = std::env::var("SANKASI_BL10088_SHEET") else { return };
    let (cell, scale) = (120.0f32, 2.0f32);
    let mut sheet = Pixmap::new((3.0 * cell) as u32, (6.0 * cell) as u32).unwrap();
    for (r, (percent, state)) in CHARGES.iter().flat_map(|p| STATES.iter().map(move |s| (*p, *s))).enumerate() {
        for (row, pm) in [(0usize, shipped(&Theme::dark(), percent, state, scale)), (1, reference(percent, state, scale))] {
            let (w, h) = (pm.width() as i32, pm.height() as i32);
            let x = (r % 3) as i32 * cell as i32 + (cell as i32 - w) / 2;
            let y = (r / 3) as i32 * cell as i32 + row as i32 * (cell as i32 / 2) + (cell as i32 / 2 - h) / 2;
            sheet.draw_pixmap(x, y, pm.as_ref(), &Default::default(), Default::default(), None);
        }
    }
    sheet.save_png(path).unwrap();
}

/// The bar's own palette is what the glyph is measured against: a black bar with white ink.
#[test]
fn bl10088_the_bar_under_the_glyph_is_the_black_bar() {
    let pal = BarPalette::new();
    assert_eq!(pal.body.0, BAR_BG);
    assert_eq!(pal.ink, BAR_INK);
    assert_eq!(BATTERY_BODY, (22.0, 11.0));
    assert_eq!(BATTERY_RADIUS, 3.0);
    assert_eq!(BATTERY_STROKE, 1.0);
    assert_eq!(BATTERY_GAP, 1.0);
    assert_eq!(BATTERY_INK_W, 24.5);
}

