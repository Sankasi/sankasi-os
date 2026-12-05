//! Desktop sheaf keyboard focus ring (docs/design/desktop-sheaf.md 7.4 and 10.2): the ring is drawn **outside** the card,
//! never inside its 12 pt corner, so it never covers the thumbnail, the filename or the rounded corner.
//!
//! The ring is a band between two continuous-corner outlines: the inner edge sits `FOCUS_GAP` outside the card rectangle,
//! the outer edge `FOCUS_WIDTH` further out. Their corner radii are small (`RING_INNER_CORNER`), small enough that the
//! band stays clear of the whole card rectangle, corners included: a concentric 14 pt corner would cut across the
//! rectangle's corner and put ink where the card's own 12 pt rounding leaves the rectangle empty, which the spec forbids
//! ("never inside its 12pt corner"). Colour comes from the caller (the existing focus token); this module invents no style.

use super::sheaf_tablet::{squircle_pixel_coverage, Canvas, PtRect};

/// Card corner radius, points (section 4.1).
pub const CARD_CORNER: f32 = 12.0;
/// Space between the card edge and the ring, points.
pub const FOCUS_GAP: f32 = 2.0;
/// Ring thickness, points.
pub const FOCUS_WIDTH: f32 = 2.0;
/// Corner radius of the ring's inner edge, points: at most `FOCUS_GAP / 0.195` (about 10 pt) for the ring to clear the
/// card rectangle's corner with a continuous (exponent 3.2) corner; 6 leaves a pixel of margin.
pub const RING_INNER_CORNER: f32 = 6.0;

/// The ring's outer rectangle for `card`, points.
pub fn ring_outer(card: PtRect) -> PtRect {
    card.inset(-(FOCUS_GAP + FOCUS_WIDTH))
}

/// Paint the focus ring around `card` (points) in `rgb`. Nothing is drawn inside `card`.
pub fn paint_focus_ring(canvas: &mut Canvas, card: PtRect, rgb: [u8; 3]) {
    let k = canvas.scale as f32;
    let outer = ring_outer(card);
    let inner = card.inset(-FOCUS_GAP);
    let (ox, oy) = (outer.x * k, outer.y * k);
    let (ix, iy, iw, ih) = ((inner.x - outer.x) * k, (inner.y - outer.y) * k, inner.w * k, inner.h * k);
    let ir = RING_INNER_CORNER * k;
    let _ = (ox, oy);
    canvas.fill_squircle_with(outer, RING_INNER_CORNER + FOCUS_WIDTH, 1.0, |px, py| {
        // `px`, `py` are device pixels relative to the outer rect: remove what the inner rounded rectangle covers.
        let inside = squircle_pixel_coverage(px as f32 - ix, py as f32 - iy, iw, ih, ir);
        (rgb, 1.0 - inside)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const INK: [u8; 3] = [10, 132, 255];

    fn paint(scale: u32) -> (Canvas, PtRect) {
        let mut c = Canvas::transparent(120 * scale, 140 * scale, scale);
        let card = PtRect::new(20.0, 20.0, 78.0, 98.0);
        paint_focus_ring(&mut c, card, INK);
        (c, card)
    }

    #[test]
    fn no_focus_ring_ink_inside_the_card_rect_at_any_scale() {
        for scale in [1u32, 2, 3] {
            let (c, card) = paint(scale);
            let k = scale as f32;
            let (x0, y0, x1, y1) = ((card.x * k) as u32, (card.y * k) as u32, (card.right() * k) as u32, (card.bottom() * k) as u32);
            let mut inside_ink = 0;
            for y in y0..y1 {
                for x in x0..x1 {
                    if c.alpha_at(x, y) > 0 {
                        inside_ink += 1;
                    }
                }
            }
            assert_eq!(inside_ink, 0, "scale {scale}: ring ink inside the card rect (including its 12 pt corners)");
        }
    }

    #[test]
    fn the_ring_is_drawn_outside_the_card_all_the_way_round() {
        for scale in [1u32, 2] {
            let (c, card) = paint(scale);
            let k = scale as f32;
            let mid = |v: f32| (v * k) as u32;
            // one device pixel inside the ring band on each side, mid-edge
            let band = FOCUS_GAP + FOCUS_WIDTH / 2.0;
            assert!(c.alpha_at(mid(card.x + card.w / 2.0), mid(card.y - band)) > 200, "top");
            assert!(c.alpha_at(mid(card.x + card.w / 2.0), mid(card.bottom() + band)) > 200, "bottom");
            assert!(c.alpha_at(mid(card.x - band), mid(card.y + card.h / 2.0)) > 200, "left");
            assert!(c.alpha_at(mid(card.right() + band), mid(card.y + card.h / 2.0)) > 200, "right");
            // the corner: ink in the 4 x 4 pt window outside the card's top-left corner, none at the very outer corner
            // (the outer edge is rounded) and none at the card's own corner pixel
            let outer = ring_outer(card);
            let mut corner_ink = 0;
            for y in (outer.y * k) as u32..(card.y * k) as u32 {
                for x in (outer.x * k) as u32..(card.x * k) as u32 {
                    if c.alpha_at(x, y) > 150 {
                        corner_ink += 1;
                    }
                }
            }
            assert!(corner_ink > 0, "the ring turns the corner");
            assert_eq!(c.alpha_at((outer.x * k) as u32, (outer.y * k) as u32), 0, "the outer corner is rounded");
            assert_eq!(c.alpha_at((card.x * k) as u32, (card.y * k) as u32), 0, "the card's own corner pixel stays clear");
            // the gap between card and ring is clear
            assert_eq!(c.alpha_at(mid(card.x + card.w / 2.0), mid(card.y - FOCUS_GAP / 2.0)), 0, "the gap");
        }
    }
}
