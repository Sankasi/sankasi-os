/// BL1445: the nine-dots icon is registered (design/icons/topbar/nine-dots.svg
/// embedded, "grid" icon in sankasi-ui) and never degrades to a fallback
/// square. Renders the reference SVG and the bar painter and compares them.
use tiny_skia::{Pixmap, Transform};

const SVG: &str = include_str!("../../../design/icons/topbar/nine-dots.svg");

/// Count 4-connected ink blobs (alpha >= 128) and return (count, bbox w, bbox h).
fn blobs(pm: &Pixmap) -> (usize, u32, u32) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let ink = |x: usize, y: usize| pm.pixel(x as u32, y as u32).unwrap().alpha() >= 128;
    let mut seen = vec![false; w * h];
    let (mut n, mut x0, mut y0, mut x1, mut y1) = (0, usize::MAX, usize::MAX, 0, 0);
    for y in 0..h { for x in 0..w {
        if ink(x, y) {
            x0 = x0.min(x); x1 = x1.max(x); y0 = y0.min(y); y1 = y1.max(y);
            if !seen[y * w + x] {
                n += 1;
                let mut st = vec![(x, y)];
                seen[y * w + x] = true;
                while let Some((cx, cy)) = st.pop() {
                    for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                        let (nx, ny) = (cx as i32 + dx, cy as i32 + dy);
                        if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 { continue; }
                        let (nx, ny) = (nx as usize, ny as usize);
                        if ink(nx, ny) && !seen[ny * w + nx] { seen[ny * w + nx] = true; st.push((nx, ny)); }
                    }
                }
            }
        }
    }}
    (n, (x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32)
}

fn reference(scale: f32) -> Pixmap {
    let tree = usvg::Tree::from_data(SVG.replace("currentColor", "#ffffff").as_bytes(), &usvg::Options::default()).unwrap();
    let side = (20.0 * scale).round() as u32;
    let mut pm = Pixmap::new(side, side).unwrap();
    resvg::render(&tree, Transform::from_scale(scale, scale), &mut pm.as_mut());
    pm
}

#[test]
fn bl1445_icon_is_registered_and_not_a_fallback_square() {
    assert!(sankasi_ui::fx::icon_exists("grid"), "BL1445: grid (nine-dots) icon must be registered");
    for scale in [1.0_f32, 2.0] {
        let (n, w, h) = blobs(&reference(scale));
        assert_eq!(n, 9, "BL1445: reference SVG must be nine separate dots at scale {}", scale);
        assert_eq!((w, h), ((16.0 * scale) as u32, (16.0 * scale) as u32));
    }
}

#[test]
fn bl1445_bar_painter_matches_reference_dot_grid() {
    for scale in [1.0_f32, 2.0] {
        let mut pm = Pixmap::new((28.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
        crate::glyphs::draw_launcher_dots(&mut pm, 14.0, 14.0, [255, 255, 255], 1.0, scale);
        let (n, w, h) = blobs(&pm);
        let (_, rw, rh) = blobs(&reference(scale));
        assert_eq!(n, 9, "BL1445: bar glyph must be nine separate dots (no solid square) at scale {}", scale);
        assert!(w.abs_diff(rw) <= (2.0 * scale) as u32 && h.abs_diff(rh) <= (2.0 * scale) as u32,
            "BL1445: bar glyph extent {}x{} must match reference {}x{} at scale {}", w, h, rw, rh, scale);
    }
}
