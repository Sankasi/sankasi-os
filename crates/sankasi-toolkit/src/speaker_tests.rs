use super::*;

const ALL: [Speaker; 5] = [Speaker::Muted, Speaker::Waves(0), Speaker::Waves(1), Speaker::Waves(2), Speaker::Waves(3)];
/// (height, scale): the bar and the volume display at 1x and 2x, the popover's slider at 2x.
const SIZES: [(f32, f32); 4] = [(16.0, 1.0), (16.0, 2.0), (15.0, 2.0), (11.0, 2.0)];

fn alpha(pm: &Pixmap, x: u32, y: u32) -> u8 {
    pm.pixel(x, y).map_or(0, |p| p.alpha())
}

/// The separate shapes of ink (alpha >= 96), each as its pixels, left to right.
fn shapes(pm: &Pixmap) -> Vec<Vec<(u32, u32)>> {
    let (w, h) = (pm.width(), pm.height());
    let mut seen = vec![false; (w * h) as usize];
    let mut out = Vec::new();
    for x in 0..w {
        for y in 0..h {
            let mut todo = vec![(x, y)];
            let mut shape = Vec::new();
            while let Some((x, y)) = todo.pop() {
                if x >= w || y >= h || seen[(y * w + x) as usize] || alpha(pm, x, y) < 96 {
                    continue;
                }
                seen[(y * w + x) as usize] = true;
                shape.push((x, y));
                for dx in -1i64..=1 {
                    for dy in -1i64..=1 {
                        todo.push(((x as i64 + dx) as u32, (y as i64 + dy) as u32));
                    }
                }
            }
            if !shape.is_empty() {
                out.push(shape);
            }
        }
    }
    out
}

fn height(shape: &[(u32, u32)]) -> f32 {
    let ys = shape.iter().map(|p| p.1);
    (ys.clone().max().unwrap() - ys.min().unwrap() + 1) as f32
}

#[test]
fn bl9917_the_level_picks_the_arcs() {
    for (level, n) in [(0, 0), (1, 1), (33, 1), (34, 2), (45, 2), (66, 2), (67, 3), (100, 3), (150, 3)] {
        assert_eq!(Speaker::of(level, false), Speaker::Waves(n), "{level} %");
        assert_eq!(Speaker::of(level, true), Speaker::Muted);
    }
}

/// Each arc is one unbroken shape, taller than the one before it, and none touches the body or another arc.
#[test]
fn bl9917_every_arc_is_one_unbroken_line() {
    for (h, scale) in SIZES {
        for n in 0..=3u8 {
            let s = shapes(&render(Speaker::Waves(n), h, [255; 3], scale).unwrap());
            assert_eq!(s.len(), 1 + n as usize, "{n} arcs, {h} px at {scale}x: the body and one shape for each arc");
            for pair in s[1..].windows(2) {
                assert!(height(&pair[1]) > height(&pair[0]), "{h} px at {scale}x: the arcs grow outwards");
            }
            for a in &s[1..] {
                assert!(height(a) >= 0.4 * h * scale, "{h} px at {scale}x: an arc, not a dot: {} px tall", height(a));
            }
        }
    }
}

#[test]
fn bl9917_the_body_is_solid() {
    for (h, scale) in SIZES {
        let pm = render(Speaker::Waves(0), h, [255; 3], scale).unwrap();
        let k = h * scale / BOX.1;
        for y in 0..pm.height() {
            let row: Vec<u8> = (0..pm.width()).map(|x| alpha(&pm, x, y)).collect();
            let (Some(a), Some(b)) = (row.iter().position(|v| *v == 255), row.iter().rposition(|v| *v == 255)) else { continue };
            assert!(row[a..=b].iter().all(|v| *v == 255), "row {y} at {scale}x has a hole: {row:?}");
        }
        assert_eq!(alpha(&pm, (3.0 * k) as u32, (8.0 * k) as u32), 255, "the box is filled");
        assert_eq!(alpha(&pm, (6.5 * k) as u32, (8.0 * k) as u32), 255, "the cone is filled");
    }
}

/// The same box at every level, the ink inside it, the body's pixels the same: nothing moves. Centred on the cone.
#[test]
fn bl9917_the_box_and_the_body_never_move() {
    for (h, scale) in SIZES {
        let k = h * scale / BOX.1;
        let zero = render(Speaker::Waves(0), h, [255; 3], scale).unwrap();
        for s in ALL {
            let pm = render(s, h, [255; 3], scale).unwrap();
            assert_eq!((pm.width(), pm.height()), (zero.width(), zero.height()), "{s:?}");
            if s != Speaker::Muted {
                assert!((0..pm.height()).all(|y| (0..(8.0 * k) as u32).all(|x| alpha(&pm, x, y) == alpha(&zero, x, y))), "{s:?}: the body");
            }
        }
        let full = render(Speaker::Waves(3), h, [255; 3], scale).unwrap();
        let cols: Vec<u32> = (0..full.width()).filter(|&x| (0..full.height()).any(|y| alpha(&full, x, y) >= 64)).collect();
        assert!(cols[0] <= 1 && full.width() - cols.last().unwrap() <= 2, "three arcs fill the box");
        if h.fract() == 0.0 && (h * scale) as u32 % 2 == 0 {
            let n = full.height();
            assert!((0..n).all(|y| (0..full.width()).all(|x| alpha(&full, x, y).abs_diff(alpha(&full, x, n - 1 - y)) <= 24)), "the same above and below the middle");
        }
    }
}

#[test]
fn bl9917_muted_is_the_body_cut_by_a_slash() {
    for (h, scale) in SIZES {
        let k = h * scale / BOX.1;
        let pm = render(Speaker::Muted, h, [255; 3], scale).unwrap();
        let p = |x: f32, y: f32| alpha(&pm, (x * k) as u32, (y * k) as u32);
        for i in 0..12 {
            let v = 2.0 + i as f32;
            assert!(p(v + 1.4, v) >= 190, "the slash is unbroken at {v}, {h} px at {scale}x");
        }
        let zero = render(Speaker::Waves(0), h, [255; 3], scale).unwrap();
        assert!((0..pm.height()).any(|y| (0..pm.width()).any(|x| alpha(&zero, x, y) == 255 && alpha(&pm, x, y) <= 96)), "a margin beside it, cut out of the body");
        assert!(p(2.0, 8.5) >= 200, "the body is still there");
        assert_ne!(pm.data(), zero.data());
    }
}

/// SANKASI_BL9917_SHEET=<file.png>: every level at 1x and 2x (shown 4 times larger), on a dark and a light bar.
#[test]
fn bl9917_sheet() {
    let Ok(path) = std::env::var("SANKASI_BL9917_SHEET") else { return };
    let mut sheet = Pixmap::new(5 * 190, 4 * 150).unwrap();
    for (row, (scale, zoom, bg, ink)) in [(2.0, 4.0, 40u8, 245u8), (1.0, 8.0, 40, 245), (2.0, 4.0, 230, 35), (1.0, 8.0, 230, 35)].into_iter().enumerate() {
        let mut p = Paint::default();
        p.set_color_rgba8(bg, bg, bg, 255);
        sheet.fill_rect(tiny_skia::Rect::from_xywh(0.0, row as f32 * 150.0, 950.0, 150.0).unwrap(), &p, Transform::identity(), None);
        for (i, s) in ALL.into_iter().enumerate() {
            let art = render(s, 16.0, [ink; 3], scale).unwrap();
            sheet.draw_pixmap(0, 0, art.as_ref(), &PixmapPaint::default(), Transform::from_row(zoom, 0.0, 0.0, zoom, 10.0 + i as f32 * 190.0, 10.0 + row as f32 * 150.0), None);
        }
    }
    sheet.save_png(path).unwrap();
}
