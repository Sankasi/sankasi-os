//! BL1550: the geometry of depth (docs/design/fluid.md 11.3), headless renders through the engine's painters.
//!
//! * one corner rule: continuous curvature above the small-control radius (the theme's `radius.role.control` step), circular at
//!   or below it;
//! * two-layer shadows, the tight contact layer and the wide ambient layer, exactly as the elevation tokens write them, cast
//!   by an explicit path (a non-rectangular surface does not make its shadow from its own alpha);
//! * exactly one 1 px inner highlight along the top of a raised surface, and no other ink inside its edge (no bevel).

use sankasi_ui::fx::{self, circular, contact_and_ambient_for, corner_path, raised, small_control_radius, squircle};
use sankasi_ui::node::Rect;
use sankasi_ui::theme::{elevation_layers_for, tokens};
use tiny_skia::{FillRule, Mask, Paint, Pixmap, Transform};

fn coverage(path: &tiny_skia::Path, w: u32, h: u32) -> Vec<u8> {
    let mut m = Mask::new(w, h).unwrap();
    m.fill_path(path, FillRule::Winding, true, Transform::identity());
    m.data().to_vec()
}

fn max_diff(a: &[u8], b: &[u8]) -> u8 {
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0)
}

#[test]
fn bl1550_corners_are_circular_up_to_the_small_control_radius_and_continuous_above_it() {
    let t = small_control_radius();
    assert_eq!(t, tokens()["radius"]["md"].as_f64().unwrap() as f32, "the threshold is the theme's own control radius step, not a new number");
    let (w, h) = (120, 90);
    let cov = |p: Option<tiny_skia::Path>| coverage(&p.unwrap(), w, h);
    // at and below the threshold: the circular corner, pixel for pixel
    for r in [4.0, 6.0, 8.0, t] {
        assert_eq!(cov(corner_path(10.0, 10.0, 100.0, 70.0, r)), cov(circular(10.0, 10.0, 100.0, 70.0, r)), "radius {r} is circular");
    }
    // above it: the continuous corner, pixel for pixel
    for r in [t + 1.0, 14.0, 20.0, 28.0] {
        assert_eq!(cov(corner_path(10.0, 10.0, 100.0, 70.0, r)), cov(squircle(10.0, 10.0, 100.0, 70.0, r)), "radius {r} is continuous");
    }
    // and the two really are different curves at a large radius (so the rule is not vacuous): the continuous corner reaches
    // nearer the corner point along the diagonal, and further along each edge
    let r = 28.0;
    let circle = cov(circular(10.0, 10.0, 100.0, 70.0, r));
    let cont = cov(corner_path(10.0, 10.0, 100.0, 70.0, r));
    assert!(max_diff(&circle, &cont) > 40, "circular and continuous corners differ by more than a pixel's coverage");
    // the continuous corner leaves the edge later (1.22 x the radius along it) than the circular one (1 x): on the top edge, one
    // radius in from the corner the circular corner has reached full coverage and the continuous one has not
    let top_edge = |c: &[u8], d: u32| c[(10 * w + 10 + d) as usize];
    assert_eq!(top_edge(&circle, 29), 255, "a circular corner of radius 28 is back on the edge 29 px in");
    assert!(top_edge(&cont, 29) < 255, "a continuous corner of radius 28 is still curving 29 px in ({})", top_edge(&cont, 29));
}

#[test]
fn bl1550_shadow_is_two_layers_contact_and_ambient_from_the_tokens() {
    assert!(contact_and_ambient_for(0, true).is_none(), "a flat surface casts nothing");
    for level in 1..=4 {
        let all = elevation_layers_for(level, true).unwrap();
        let [contact, ambient] = contact_and_ambient_for(level, true).expect("raised level");
        let tightest = all.iter().map(|l| l.blur).fold(f32::MAX, f32::min);
        let widest = all.iter().map(|l| l.blur).fold(0.0, f32::max);
        assert_eq!(contact.blur, tightest, "level {level}: the contact layer is the tightest token layer");
        assert_eq!(ambient.blur, widest, "level {level}: the ambient layer is the widest token layer");
        assert!(all.contains(&contact) && all.contains(&ambient), "level {level}: both layers are token layers, unchanged");
        assert!(contact.blur < ambient.blur, "level {level}: tight contact, wide ambient");
    }
}

const BG: [u8; 4] = [0, 0, 0, 0];

fn px(pm: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    let p = pm.pixel(x, y).unwrap();
    [p.red(), p.green(), p.blue(), p.alpha()]
}

#[test]
fn bl1550_a_raised_surface_has_one_1px_highlight_row_on_top_and_no_other_inner_edge_ink() {
    let (w, h) = (240u32, 180u32);
    let mut pm = Pixmap::new(w, h).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(BG[0], BG[1], BG[2], BG[3]));
    let r = Rect { x: 60.0, y: 50.0, w: 120.0, h: 70.0 };
    let fill = [120u8, 130, 150];
    raised(&mut pm, r, 20.0, fill, 1.0, ([255, 255, 255], 0.4), 2, [0, 0, 0], None);
    let want_fill = [120u8, 130, 150, 255];
    // the flat part of every edge: inside by more than the corner reach (1.22 x radius)
    let reach = (20.0f32 * fx::SQUIRCLE_EXTENT).ceil() as u32 + 2;
    let (x0, x1) = (60 + reach, 180 - reach);
    let (top, bottom) = (50u32, 119u32);
    // the top row carries the highlight: white at 40 % over the fill
    let hi = [(120.0 * 0.6 + 255.0 * 0.4f32).round() as u8, (130.0 * 0.6 + 255.0 * 0.4f32).round() as u8, (150.0 * 0.6 + 255.0 * 0.4f32).round() as u8, 255];
    for x in x0..x1 {
        let p = px(&pm, x, top);
        assert!(p.iter().zip(&hi).all(|(a, b)| a.abs_diff(*b) <= 1), "top row at x={x}: {p:?}, expected the highlight {hi:?}");
    }
    // every row below it, down to the bottom edge, is exactly the fill along the flat span: the highlight is ONE row
    let mut ink_rows = vec![];
    for y in top..=bottom {
        if (x0..x1).any(|x| px(&pm, x, y) != want_fill) {
            ink_rows.push(y);
        }
    }
    assert_eq!(ink_rows, vec![top], "exactly one row differs from the plain fill: {ink_rows:?}");
    // no ink down the left and right edges, nor on the bottom edge (no bevel, no inner rim)
    let (y0, y1) = (50 + reach, 120 - reach);
    for y in y0..y1 {
        for x in [60u32, 61, 178, 179] {
            assert_eq!(px(&pm, x, y), want_fill, "inner side edge at ({x},{y})");
        }
    }
    for x in x0..x1 {
        assert_eq!(px(&pm, x, bottom), want_fill, "bottom edge at x={x}");
        assert_eq!(px(&pm, x, bottom - 1), want_fill);
    }
    // the highlight is the 1 px the tokens name (chrome.window.inner_highlight_px)
    assert_eq!(tokens()["chrome"]["window"]["inner_highlight_px"].as_f64(), Some(1.0));
    // and the surface casts a shadow below it (it is raised): ink under the bottom edge, beyond the surface
    assert!(px(&pm, 120, 124)[3] > 0, "the shadow reaches below the surface");
}

#[test]
fn bl1550_a_shadow_path_makes_the_shadow_outside_it_equal_to_a_rect_path_control() {
    let (w, h) = (260u32, 200u32);
    let r = Rect { x: 70.0, y: 50.0, w: 120.0, h: 80.0 };
    let rect_path = {
        let mut pb = tiny_skia::PathBuilder::new();
        pb.push_rect(tiny_skia::Rect::from_xywh(r.x, r.y, r.w, r.h).unwrap());
        pb.finish().unwrap()
    };
    let render = |radius: f32, shape: Option<&tiny_skia::Path>| {
        let mut pm = Pixmap::new(w, h).unwrap();
        raised(&mut pm, r, radius, [200, 200, 200], 1.0, ([255, 255, 255], 0.3), 3, [0, 0, 0], shape);
        pm
    };
    // the squircle-clipped surface (continuous corners, radius 28) with the rect as its shadow path, against the rect-path control
    // (a square-cornered surface with the same shadow path)
    let squircled = render(28.0, Some(&rect_path));
    let control = render(0.0, Some(&rect_path));
    let outside = |x: u32, y: u32| (x as f32) < r.x || (x as f32) >= r.x + r.w || (y as f32) < r.y || (y as f32) >= r.y + r.h;
    let mut compared = 0;
    let mut shadowed = 0;
    for y in 0..h {
        for x in 0..w {
            if outside(x, y) {
                assert_eq!(px(&squircled, x, y), px(&control, x, y), "shadow alpha outside the path differs at ({x},{y})");
                compared += 1;
                shadowed += (px(&squircled, x, y)[3] > 0) as u32;
            }
        }
    }
    assert!(compared > 20_000 && shadowed > 4_000, "the comparison covers a real shadow ({shadowed} shadowed of {compared})");
    // the control can tell: if the shadow were made from the surface's own shape instead, it would differ near the corners
    let own = render(28.0, None);
    let mut differs = 0;
    for y in 0..h {
        for x in 0..w {
            if outside(x, y) && px(&own, x, y).iter().zip(px(&control, x, y)).any(|(a, b)| a.abs_diff(b) > 2) {
                differs += 1;
            }
        }
    }
    assert!(differs > 30, "a shadow from the surface's own corner shape differs from the rect path's ({differs} pixels)");
    // and the surface itself does differ from the control inside the rect: its corners are squircled away
    assert_ne!(px(&squircled, 71, 51), px(&control, 71, 51), "the surface's corner is cut");
    let _ = Paint::default();
}
