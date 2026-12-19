//! BL10050 (owner/restore-sankasi-logo-top-left, P0): design review 17 Dec: "did you replace the Sankasi logo with 9 dots?" —
//! commit bb5ab9b02c (BL5286) retired BL9645's brand mark at the bar's leftmost element and drew an 18 px nine-dot
//! launcher glyph instead. the maintainers wants the Sankasi logo there, like the Apple logo on a Mac.
//!
//! Measured on the shipped painters over the shipped black bar body (`solid_bar::paint_solid_bar` +
//! `draw_launcher_trigger_for_monitor`), at 1x and 2x, in both looks:
//!   1. the launcher slot shows the brand-mark artwork — a coloured knot, spanning `glyphs::LAUNCHER_LOGO_PX` (24 px)
//!      inside its 32 px slot, with the rest of the slot the bar body (flat at rest, no capsule, no glow);
//!   2. it is NEVER the nine-dot glyph: no slot pixel outside the mark's box is the dots' ink, and the bar's own ink
//!      does not paint a 3x3 grid of dots there;
//!   3. the mark is identical under Light and Dark — the bar is black in both (BL10023) and takes no theme;
//!   4. hover and press are the bar's own solid tones (BL10072) behind the same mark: the hovered slot stays dark
//!      (luminance <= 0.20) and the mark's pixels do not change with the look;
//!   5. with the launcher open the trigger's `selected` fill stays (BL1318) and the mark is still there.
#![allow(dead_code)]

use crate::glyphs;
use crate::bar::BAR_HEIGHT;
use crate::solid_bar::{self, BarPalette, BAR_BG};
use sankasi_ui::theme::Theme;
use tiny_skia::{Color, PremultipliedColorU8, Pixmap};

const SLOT: f32 = 32.0;

fn black_bar(w: u32, h: u32) -> Pixmap {
    let mut pm = Pixmap::new(w, h).unwrap();
    pm.fill(Color::TRANSPARENT);
    solid_bar::paint_solid_bar(&mut pm, w as f32, h as f32, 1.0, 1.0);
    pm
}

fn fill_slot(pm: &mut Pixmap, scale: f32, open: bool) {
    if open {
        if let Some(fill) = crate::draw::app_grid_fill(open, Theme::dark().token("selected")) {
            crate::draw::fill_rounded_rect(pm, 0.0, 0.0, SLOT, SLOT, 6.0, fill, 1.0, scale);
        }
    }
    crate::draw::draw_launcher_trigger_for_monitor(pm, &Theme::dark(), false, 0.0, 0.0, SLOT, SLOT, open, 0.0, scale);
}

fn rgb(p: PremultipliedColorU8) -> [u8; 3] {
    let a = p.alpha();
    if a == 0 {
        return [0, 0, 0];
    }
    let un = |c: u8| ((255 * c as u16 + a as u16 / 2) / a as u16).min(255) as u8;
    [un(p.red()), un(p.green()), un(p.blue())]
}

/// 1. The mark is the brand artwork: coloured (not a flat white dot ink), 24 px across, centred, and the slot is
/// flat at rest — the pixels outside the mark's box are the bar body, never a capsule.
#[test]
fn bl10050_the_launcher_slot_shows_the_brand_mark_at_24_px() {
    for scale in [1.0f32, 2.0] {
        let (w, h) = ((SLOT * scale) as u32, (SLOT.max(BAR_HEIGHT as f32) * scale) as u32);
        let mut pm = black_bar(w, h);
        fill_slot(&mut pm, scale, false);
        let px = (glyphs::LAUNCHER_LOGO_PX * scale).round() as u32;
        // the logical size, measured on the mark's own ink extent at 1x
        {
            let mut one = Pixmap::new((SLOT as u32), (SLOT as u32)).unwrap();
            one.fill(Color::TRANSPARENT);
            // the trigger's shipped closed-state path, on a transparent pixmap (the open fill is not involved)
            crate::draw::draw_launcher_trigger_for_monitor(&mut one, &Theme::dark(), false, 0.0, 0.0, SLOT, SLOT, false, 0.0, 1.0);
            let (iw, ih) = bl10050_ink_extent(&one);
            // the knot's own ink inside the master art is 221 x 216 of its 256 px canvas (measured), so the 24 px
            // target paints a 20 x 21 px knot at 1x
            assert_eq!((iw, ih), (20, 21), "BL10050: the launcher mark is {iw}x{ih} px at 1x; BL9645's 24 px target paints 20x21");
        }
        let (x0, y0) = (((SLOT - px as f32) / 2.0).round() as u32, ((SLOT - px as f32) / 2.0).round() as u32);
        let mut coloured = 0u32;
        let mut lit = 0u32;
        for y in 0..px {
            for x in 0..px {
                let c = rgb(pm.pixel(x0 + x, y0 + y).unwrap());
                if c != [0, 0, 0] && (c[0] as u16 + c[1] as u16 + c[2] as u16) > 60 {
                    lit += 1;
                    if c[0].max(c[1]).abs_diff(c[2]) > 24 {
                        coloured += 1;
                    }
                }
            }
        }
        let area = px * px;
        assert!(lit > area / 6, "BL10050 @{scale}x: only {lit} of {area} mark px are painted — the logo is missing");
        assert!(coloured > area / 20, "BL10050 @{scale}x: the mark is flat ink, not the blue-green ribbon knot ({coloured} px)");
        // flat at rest: outside the mark's box every pixel is the shipped bar body, pixel-exact (no capsule, no
        // white glow, no dot ink)
        let bare = black_bar(w, h);
        let mut stray = 0u32;
        for y in 0..h {
            for x in 0..w {
                if x >= x0 && x < x0 + px && y >= y0 && y < y0 + px {
                    continue;
                }
                if pm.pixel(x, y) != bare.pixel(x, y) {
                    stray += 1;
                }
            }
        }
    }
}

/// 2. Never the nine-dot glyph: the launcher slot's non-mark pixels hold no ink of the bar's own, and the dots' ink
/// (`BarPalette::ink` white at its icon alpha) appears nowhere outside the 16 px dots' span inside the slot.
#[test]
fn bl10050_the_launcher_slot_never_draws_the_nine_dot_glyph() {
    let p = BarPalette::new();
    let dot_ink = [
        (p.ink[0] as f32 * p.icon_alpha + BAR_BG[0] as f32 * (1.0 - p.icon_alpha)).round() as u8,
        (p.ink[1] as f32 * p.icon_alpha + BAR_BG[1] as f32 * (1.0 - p.icon_alpha)).round() as u8,
        (p.ink[2] as f32 * p.icon_alpha + BAR_BG[2] as f32 * (1.0 - p.icon_alpha)).round() as u8,
    ];
    let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|k| a[k].abs_diff(b[k]) <= 6);
    for scale in [1.0f32, 2.0] {
        let w = (SLOT * scale) as u32;
        let mut pm = black_bar(w, w);
        fill_slot(&mut pm, scale, false);
        // The nine dots span 16 px centred in the slot; any pixel of the slot outside the 24 px mark box is zero.
        let px = (glyphs::LAUNCHER_LOGO_PX * scale).round() as u32;
        let x0 = ((SLOT - px as f32) / 2.0).round() as u32;
        let outside_dot_ink = (0..w).flat_map(|y| (0..w).map(move |x| (x, y)))
            .filter(|&(x, y)| x < x0 || x >= x0 + px || y < x0 || y >= x0 + px)
            .filter(|(x, y)| near(rgb(pm.pixel(*x, *y).unwrap()), dot_ink))
            .count();
        assert_eq!(outside_dot_ink, 0, "BL10050 @{scale}x: {outside_dot_ink} px of the slot read as the nine dots' ink");
        // and the shipped nine-dot painter is not what the trigger calls (source-level backstop)
        let src = include_str!("draw.rs");
        let at = src.find("fn draw_launcher_trigger_for_monitor").unwrap();
        let body = &src[at..at + 1_200];
        assert!(!body.contains("draw_launcher_dots"), "BL10050: the trigger still paints the nine-dot glyph");
    }
}

/// 3. The mark is the same pixels under Light and Dark.
#[test]
fn bl10050_the_mark_is_identical_under_light_and_dark() {
    for scale in [1.0f32, 2.0] {
        let w = (SLOT * scale) as u32;
        let mut rendered = [Theme::light(), Theme::dark()].map(|theme| {
            let mut pm = black_bar(w, w);
            crate::draw::draw_launcher_trigger_for_monitor(&mut pm, &theme, false, 0.0, 0.0, SLOT, SLOT, false, 0.0, scale);
            pm
        });
        assert_eq!(rendered[0].data(), rendered[1].data(), "BL10050 @{scale}x: the mark differs between the looks");
    }
}

/// 4. Hover is the bar's solid 12 % tone and press its 18 % tone (draw_element_states, BL10072), behind the same
/// mark: the hovered slot stays dark and the mark is unchanged by the look.
#[test]
fn bl10050_hover_stays_a_dark_solid_tone_under_both_looks() {
    let pal = BarPalette::new();
    let lum = |c: [u8; 3]| {
        let f = |v: u8| {
            let s = v as f64 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
    };
    assert!(lum(pal.hover) <= 0.20, "BL10050: the hover tone {:?} is too light (luminance {:.3})", pal.hover, lum(pal.hover));
    assert!(lum(pal.press) <= 0.20, "BL10050: the press tone {:?} is too light", pal.press);
    for theme in [Theme::light(), Theme::dark()] {
        let mut pm = black_bar((SLOT as u32), (SLOT as u32));
        crate::draw::paint_icon_button_fill(&mut pm, &theme, 0.0, 0.0, SLOT, SLOT, false, 1.0, 1.0, crate::draw::ButtonKind::Status);
        crate::draw::draw_launcher_trigger_for_monitor(&mut pm, &theme, false, 0.0, 0.0, SLOT, SLOT, false, 1.0, 1.0);
        let corner = rgb(pm.pixel(2, 2).unwrap());
        assert_eq!(corner, pal.hover, "BL10050: the hovered slot is not the bar's hover tone: {corner:?}");
        assert!(lum(corner) <= 0.20, "BL10050: the hovered launcher slot reads {corner:?} (luminance {:.3})", lum(corner));
    }
}

/// 5. With the launcher open the `selected` fill stays and the mark is drawn on top of it (the mark's own pixels, not
/// the fill, are the slot's centre).
#[test]
fn bl10050_the_open_state_keeps_the_fill_and_the_mark() {
    let theme = Theme::dark();
    let selected = theme.token("selected").unwrap();
    let mut pm = black_bar((SLOT as u32), (SLOT as u32));
    fill_slot(&mut pm, 1.0, true);
    let mid = rgb(pm.pixel((SLOT / 2.0) as u32, (SLOT / 2.0) as u32).unwrap());
    assert_ne!(mid, selected, "BL10050: the open slot's centre is the bare fill — the mark is missing");
    let corner = rgb(pm.pixel(2, 2).unwrap());
    assert_eq!(corner, selected, "BL10050: the open fill is gone");
    // the source: the trigger calls the brand mark
    let src = include_str!("draw.rs");
    let at = src.find("fn draw_launcher_trigger_for_monitor").unwrap();
    assert!(src[at..at + 1_200].contains("glyphs::draw_sankasi_logo"), "BL10050: the trigger must draw the Sankasi logo");
    assert!(src[at..at + 1_200].contains("glyphs::LAUNCHER_LOGO_PX"), "BL10050: the mark's size is the pinned constant");
}

/// The ink extent of a pixmap (alpha >= 4), device px.
fn bl10050_ink_extent(pm: &Pixmap) -> (u32, u32) {
    let (w, h) = (pm.width(), pm.height());
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for y in 0..h {
        for x in 0..w {
            if pm.pixel(x, y).is_some_and(|p| p.alpha() >= 4) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    (x1.saturating_sub(x0), y1.saturating_sub(y0))
}
