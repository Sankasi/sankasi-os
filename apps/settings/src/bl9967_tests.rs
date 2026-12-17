//! BL9967 (VERIFY FAIL of BL9900 on PC5, dark and light): the Trackpad page's Point & Click card.
//!
//! (1) The row separators were drawn through the slider's end labels ("Slow/Fast", "Light/Medium/Firm"): the
//!     caption line belongs inside its row, above the separator.
//! (2) The card's hairline was a square box with four loose corner nicks instead of a 10 px rounded outline.
//!
//! Both are read off the pixels the page paints (and the text log the page writes), not off source text.

use crate::panels::{hits, trackpad, Panel};
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const X: i32 = 272;
const Y: i32 = 16;
const W: u32 = 976;
/// The card's corner radius (the page's own, 10 px per look-and-feel §7).
const CARD_RADIUS: i32 = 10;

/// Draw the Trackpad page for `theme`; returns the buffer, the hits and the texts.
fn page(theme: &Theme) -> (Renderer, Vec<hits::Hit>, Vec<(String, i32, i32)>) {
    hits::clear();
    trackpad::clear_text_log();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1280, 4000);
    let bg = theme.bg;
    buf.clear(bg);
    trackpad::draw(&mut buf, theme, &mut font, X, Y, W);
    (buf, hits::all(), trackpad::drawn_text())
}

/// The colours the test reads off the pixels: the card body, its hairline and the row separator's ink.
#[derive(Clone, Copy)]
struct Colours {
    body: [u8; 3],
    rim: [u8; 3],
    divider: [u8; 3],
}

fn colours(theme: &Theme) -> Colours {
    let m = sankasi_ui::material::Material::card(theme.dark);
    let hair = m.hairline.expect("the card material has a hairline");
    let a = m.hairline_alpha;
    let over = |c: [u8; 3]| [
        (hair[0] as f32 * a + c[0] as f32 * (1.0 - a)).round() as u8,
        (hair[1] as f32 * a + c[1] as f32 * (1.0 - a)).round() as u8,
        (hair[2] as f32 * a + c[2] as f32 * (1.0 - a)).round() as u8,
    ];
    Colours {
        body: m.body,
        // the hairline drawn over the card body
        rim: over(m.body),
        divider: theme.token("border").unwrap_or([41, 46, 54]),
    }
}

/// The card's box: the rows on which its body runs across (nearly) the whole content width, so the page's other
/// shapes in the same colour (the previews, the tabs) are not taken for the card. Returns the outermost rows and
/// columns of the body, in logical pixels.
fn card_box(theme: &Theme, buf: &Renderer, from_y: i32) -> (i32, i32, i32, i32) {
    let c = colours(theme);
    let (bw, bh) = buf.size();
    let px = buf.pixels();
    let want = (W as usize) * 8 / 10;
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, 0, 0);
    for py in from_y.max(0)..bh as i32 {
        let (mut r0, mut r1) = (i32::MAX, 0);
        for px_x in 0..bw as i32 {
            let i = (py as usize) * bw as usize + px_x as usize;
            if u32_to_rgb(px[i]) != c.body {
                continue;
            }
            r0 = r0.min(px_x);
            r1 = r1.max(px_x);
        }
        if r1 - r0 < want as i32 {
            continue;
        }
        x0 = x0.min(r0);
        y0 = y0.min(py);
        x1 = x1.max(r1);
        y1 = y1.max(py);
    }
    assert!(x1 > x0 && y1 > y0, "BL9967: the page paints no card");
    (x0, y0, x1, y1)
}

/// The pixel at a logical position.
fn at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (bw, _) = buf.size();
    let (sx, sy) = (buf.px(x), buf.px(y));
    u32_to_rgb(buf.pixels()[(sy as usize) * bw as usize + sx as usize])
}

/// The first row in `y0..y1` whose pixels are `colour` across at least 80 % of `x0..x1`: the card's top hairline,
/// or a row separator.
fn full_row(theme: &Theme, buf: &Renderer, colour: [u8; 3], x0: i32, x1: i32, y0: i32, y1: i32) -> Option<i32> {
    let want = ((x1 - x0) as f32 * 0.8) as i32;
    for y in y0..y1 {
        let mut run = 0;
        let mut best = 0;
        for x in x0..x1 {
            if at(buf, x, y) == colour {
                run += 1;
                best = best.max(run);
            } else {
                run = 0;
            }
        }
        if best >= want {
            return Some(y);
        }
    }
    None
}

/// The y of a text the page wrote.
fn text_y(texts: &[(String, i32, i32)], needle: &str) -> i32 {
    texts
        .iter()
        .find(|(t, _, _)| t == needle)
        .map(|(_, _, y)| *y)
        .unwrap_or_else(|| panic!("BL9967: the page never wrote {needle:?}"))
}

#[test]
fn bl9967_no_separator_crosses_the_slider_end_labels() {
    for theme in [Theme::dark(), Theme::light()] {
        let name = if theme.dark { "dark" } else { "light" };
        let (buf, _, texts) = page(&theme);
        let c = colours(&theme);
        // the card that holds the Point & Click rows: the one under the page's first row label
        let anchor = text_y(&texts, "Tracking speed") - 60;
        let (x0, y0, x1, y1) = card_box(&theme, &buf, anchor);
        // every row separator of the card: a row of the divider's ink across the card's content width
        let mut seps = Vec::new();
        let mut y = y0;
        while let Some(row) = full_row(&theme, &buf, c.divider, x0 + 4, x1 - 4, y, y1) {
            seps.push(row);
            y = row + 3;
        }
        assert!(seps.len() >= 4, "BL9967 ({name}): the card's row separators are drawn; found {seps:?}");
        let cap_h = FontCache::new(crate::panels::caption_size()).line_height().ceil() as i32;
        for cap in ["Slow", "Fast", "Light", "Medium", "Firm"] {
            let ty = text_y(&texts, cap);
            let bottom = ty + cap_h;
            assert!(
                seps.iter().all(|s| *s < ty || *s > bottom),
                "BL9967 ({name}): the {cap:?} label's line (y {ty}..{bottom}) is crossed by a separator at {seps:?}"
            );
        }
        // and the first slider row's captions sit above the separator that ends the row
        let slow = text_y(&texts, "Slow");
        let first = seps.iter().copied().find(|s| *s > slow).expect("BL9967: a separator under the first slider row");
        assert!(slow + cap_h <= first, "BL9967 ({name}): the separator at {first} is inside the caption line");
    }
}

#[test]
fn bl9967_the_card_is_a_rounded_outline_not_a_box_with_nicks() {
    for theme in [Theme::dark(), Theme::light()] {
        let name = if theme.dark { "dark" } else { "light" };
        let (buf, _, texts) = page(&theme);
        let bg = theme.bg;
        let anchor = text_y(&texts, "Tracking speed") - 60;
        let (x0, y0, x1, y1) = card_box(&theme, &buf, anchor);
        let mid = (x0 + x1) / 2;
        // The outline's top edge: the first row above the card body that is painted over the page.
        let top = (y0 - 4..=y0 + 1)
            .find(|y| at(&buf, mid, *y) != bg)
            .unwrap_or_else(|| panic!("BL9967 ({name}): the card has no top outline"));
        // It runs along the middle of the top edge ...
        assert_ne!(at(&buf, mid, top), bg, "BL9967 ({name}): the top outline stops short of the middle");
        // ... and along the sides, well inside the corners.
        let mid_y = (top + y1) / 2;
        assert_ne!(at(&buf, x0, mid_y), bg, "BL9967 ({name}): the card has no left outline");
        assert_ne!(at(&buf, x1, mid_y), bg, "BL9967 ({name}): the card has no right outline");
        // A rounded outline leaves the corners of the box empty (the page shows through); the old square hairline
        // painted them, which is what design saw as "a square box with 4 loose corner nicks".
        for (cx, cy) in [(x0, top), (x1, top)] {
            assert_eq!(
                at(&buf, cx, cy),
                bg,
                "BL9967 ({name}): the card's corner at ({cx},{cy}) is painted square, not rounded"
            );
        }
        // and a radius in from the corner the outline is back on the edge
        assert_ne!(
            at(&buf, x0 + CARD_RADIUS, top),
            bg,
            "BL9967 ({name}): the top edge stops short of the corner curve"
        );
    }
}

#[test]
fn bl9967_the_card_is_solid_and_the_trackpad_pane_draws_it() {
    let theme = Theme::dark();
    let m = sankasi_ui::material::Material::card(theme.dark);
    assert!(!m.is_glass(), "BL9967: a Settings card is solid (owner rule 15 Dec)");
    // the shipped path: the Trackpad pane's draw registers its controls
    let (_, hits_list, texts) = page(&theme);
    assert!(
        hits_list.iter().any(|h| matches!(h.act, crate::panels::hits::Act::TrackpadTrackingSpeedPct(_))),
        "BL9967: the pane draws the tracking slider; hits {:?}",
        hits_list.iter().take(12).map(|h| format!("{:?}", h.act)).collect::<Vec<_>>()
    );
    assert!(texts.iter().any(|(t, _, _)| t == "Tracking speed"), "BL9967: the pane writes its row labels");
    assert_eq!(Panel::Trackpad.label(), "Trackpad");
}