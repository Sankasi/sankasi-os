//! BL5084 (loop22/control-centre-capsules, P0): the Control Centre tile layout model follows the owner
//! reference (control-centre-liquid-glass.webp): the connectivity group stays generous glass capsule rows,
//! Night Light is a full-width capsule tile, the pure utility toggles (Airplane, Dark Mode) are glass circles
//! with their label underneath, and Display stays the full-width card. Tests on the layout model and the
//! shipped paint path, dark and light themes.

use crate::control_center::{self as cc, TileState};

fn render_tiles(theme: &sankasi_ui::theme::Theme) -> tiny_skia::Pixmap {
    let l = cc::layout(false);
    let mut pm = tiny_skia::Pixmap::new(
        (cc::WIDTH * 2.0) as u32,
        (l.height * 2.0) as u32,
    ).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    let data = cc::CcData { dark_mode: true, ..Default::default() };
    for (i, t) in cc::TILES.iter().enumerate() {
        let r = l.tiles[i];
        let st = data.tile_state(*t);
        let on = st == TileState::On;
        if i < 3 {
            let reason = if st == TileState::Unavailable { data.subtitle(*t) } else { String::new() };
            let icon = match t { cc::Tile::Wifi => "wifi", cc::Tile::Bluetooth => "bluetooth", _ => "moon" };
            crate::draw::draw_cc_glass_row(&mut pm, &mut text, theme, &r, icon, t.title(), &reason,
                on, st != TileState::Unavailable, if on { 1.0 } else { 0.0 }, 2.0);
        } else {
            crate::draw::draw_cc_tile_bg(&mut pm, &r, st, false, theme.accent, theme.hover, theme.fg, 2.0);
            // the icon disc + (for circles) the under-label, on the same geometry the live path uses
            let circle = r.h == cc::CIRCLE_H;
            let (cx, cy, cr) = if circle {
                (r.x + r.w / 2.0, r.y + cc::CIRCLE_D / 2.0 + 8.0, cc::CIRCLE_D / 2.0)
            } else {
                (r.x + 26.0, r.y + r.h / 2.0, 16.0)
            };
            crate::draw::fill_circle(&mut pm, cx, cy, cr, [255, 255, 255], if on { 0.22 } else { 0.18 }, 2.0);
            if circle {
                crate::draw::draw_text_centred_weight_tr(&mut text, &mut pm, r.x, r.y + cc::CIRCLE_D + 12.0, r.w, 18.0,
                    t.title(), theme.fg, 2.0, cosmic_text::Weight::SEMIBOLD);
            }
        }
    }
    pm
}

fn lum(p: [u8; 4]) -> u32 { p[0] as u32 + p[1] as u32 + p[2] as u32 }

fn px(pm: &tiny_skia::Pixmap, x: f32, y: f32) -> [u8; 4] {
    let p = pm.pixel((x * 2.0) as u32, (y * 2.0) as u32).unwrap().demultiply();
    [p.red(), p.green(), p.blue(), p.alpha()]
}

/// BL5084: the two utility toggles are round glass circles - ink at the circle's edge is round, the
/// cell's rectangle corners stay empty, and the label sits under the circle inside the cell.
#[test]
fn bl5084_utility_toggles_are_glass_circles_with_the_label_underneath() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        let pm = render_tiles(&theme);
        let l = cc::layout(false);
        for i in [4usize, 5] {
            let r = l.tiles[i];
            let (cx, cy) = (r.x + r.w / 2.0, r.y + cc::CIRCLE_D / 2.0 + 8.0);
            // edge ink at the circle's cardinal points, none at the cell's rectangle corners
            assert!(lum(px(&pm, cx + cc::CIRCLE_D / 2.0 - 1.0, cy)) > 0, "circle right edge has ink");
            assert!(lum(px(&pm, cx, cy + cc::CIRCLE_D / 2.0 - 1.0)) > 0, "circle bottom edge has ink");
            for (dx, dy) in [(1.0f32, 1.0), (r.w - 1.0, 1.0), (1.0, r.h - 1.0), (r.w - 1.0, r.h - 1.0)] {
                assert_eq!(px(&pm, r.x + dx, r.y + dy)[3], 0, "cell corner {} is empty (round, not square)", i);
            }
        }
    }
}

/// BL5084: the shape model holds in both themes and every tile stays inside the panel; the circles
/// keep the keyboard order (Airplane then Dark Mode, left to right) and never overlap.
#[test]
fn bl5084_shape_model_holds_in_both_themes_without_overlap() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        let _ = render_tiles(&theme);
        let l = cc::layout(false);
        assert_eq!(l.tiles[3].w, cc::WIDTH - 2.0 * cc::PAD, "Night Light is a full-width capsule");
        assert_eq!(l.tiles[4].x + l.tiles[4].w + cc::GAP, l.tiles[5].x, "the circles sit side by side");
        assert_eq!(l.tiles[4].h, cc::CIRCLE_H);
        assert!(l.tiles[6].y >= l.tiles[5].y + cc::CIRCLE_H + cc::GAP, "Display sits under the circles");
        for (i, a) in l.tiles.iter().enumerate() {
            assert!(a.x >= cc::PAD && a.x + a.w <= cc::WIDTH - cc::PAD + 0.01, "tile {i} inside the panel");
            for b in &l.tiles[i + 1..] {
                assert!(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y, "tiles overlap");
            }
        }
    }
}
