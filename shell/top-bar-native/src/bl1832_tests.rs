//! BL1832 (docs/design/shell-micro-visuals.md section 1): the privacy glyphs are 14 x 14 logical, centred in the 28 x 28
//! target, each in its identity colour (dark and light), at scale 1 and 2.
use super::*;
use crate::privacy::Kind;

fn ink_box(pm: &Pixmap) -> (u32, u32, u32, u32) {
    crate::app_icons::art_bounds(pm).expect("something is drawn")
}

fn close(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 3)
}

#[test]
fn bl1832_each_glyph_is_18px_centred_in_its_28px_target_in_its_identity_colour() {
    let want = [
        (Kind::Mic, [0xF2, 0x8B, 0x82], [0xC5, 0x3D, 0x34]),
        (Kind::Camera, [0xFD, 0xD6, 0x63], [0xB0, 0x7A, 0x1E]),
        (Kind::Screen, [0x8A, 0xB4, 0xF8], [0x1A, 0x5F, 0xB4]),
        (Kind::Location, [0xA8, 0xDA, 0xB5], [0x2D, 0x7A, 0x4F]),
    ];
    for scale in [1.0f32, 2.0] {
        for (kind, dark, light) in want {
            for (is_dark, colour) in [(true, dark), (false, light)] {
                assert_eq!(privacy_colour(kind, is_dark), colour, "{kind:?} token, dark={is_dark}");
                let mut pm = Pixmap::new((28.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
                paint_privacy_glyph(&mut pm, is_dark, kind, 0.0, 0.0, 28.0, 28.0, scale);
                let rgb = |p: &tiny_skia::PremultipliedColorU8| { let c = p.demultiply(); [c.red(), c.green(), c.blue()] };
                let coloured = pm.pixels().iter().filter(|p| p.alpha() == 255 && close(rgb(p), colour)).count();
                assert!(coloured > (8.0 * scale * scale) as usize, "{kind:?} dark={is_dark} @{scale}x: {coloured} identity-colour pixels");
                let off = pm.pixels().iter().filter(|p| p.alpha() > 200 && !close(rgb(p), colour)).count();
                assert_eq!(off, 0, "{kind:?}: only the identity colour is drawn (nothing else opaque)");
                let (l, t, r, b) = ink_box(&pm);
                let side = ((r - l).max(b - t)) as f32 / scale;
                assert!((side - 18.0).abs() <= 1.5, "{kind:?} @{scale}x: glyph is {side} px, want 18 (BL9792 uniform tray box)");
                let (cx, cy) = ((l + r) as f32 / 2.0 / scale, (t + b) as f32 / 2.0 / scale);
                                let slack = 1.0;
                assert!((cx - 14.0).abs() <= slack && (cy - 14.0).abs() <= slack, "{kind:?} @{scale}x centred at ({cx}, {cy})");
            }
        }
    }
}

#[test]
fn bl1832_the_four_glyphs_are_distinct_shapes() {
    let mut seen: Vec<Vec<u8>> = vec![];
    for kind in Kind::ALL {
        let mut pm = Pixmap::new(28, 28).unwrap();
        paint_privacy_glyph(&mut pm, true, kind, 0.0, 0.0, 28.0, 28.0, 1.0);
        let alpha: Vec<u8> = pm.data().chunks_exact(4).map(|p| p[3]).collect();
        assert!(!seen.contains(&alpha), "{kind:?} must not look like another indicator");
        seen.push(alpha);
    }
}
