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
                (r.x + r.w / 2.0, r.y + cc::CIRCLE_DISC_TOP + cc::CIRCLE_D / 2.0, cc::CIRCLE_D / 2.0)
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
        for i in [3usize, 5] {
            let r = l.tiles[i];
            let (cx, cy) = (r.x + r.w / 2.0, r.y + cc::CIRCLE_DISC_TOP + cc::CIRCLE_D / 2.0);
            // edge ink at the circle's cardinal points, none at the cell's rectangle corners
            assert!(lum(px(&pm, cx + cc::CIRCLE_D / 2.0 - 1.0, cy)) > 0, "circle right edge has ink");
            assert!(lum(px(&pm, cx, cy + cc::CIRCLE_D / 2.0 - 1.0)) > 0, "circle bottom edge has ink");
            for (dx, dy) in [(1.0f32, 1.0), (r.w - 1.0, 1.0), (1.0, r.h - 1.0), (r.w - 1.0, r.h - 1.0)] {
                // BL9003: the label's soft text shadow (alpha <= TEXT_SHADOW_MAX_ALPHA) may reach a corner; only ink would show a square cell
                assert!(px(&pm, r.x + dx, r.y + dy)[3] <= sankasi_compositor::shell::glass::TEXT_SHADOW_MAX_ALPHA, "cell corner {} is empty (round, not square)", i);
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
        // BL9936: two square cells side by side under Focus, Displays in the row below
        for i in [3usize, 5] { assert_eq!((l.tiles[i].w, l.tiles[i].h), (cc::CELL, cc::CELL), "tile {i} is one cell"); }
        assert_eq!(l.tiles[3].x + l.tiles[3].w + cc::GAP, l.tiles[5].x, "the square tiles sit side by side");
        assert!(l.tiles[6].y >= l.tiles[5].y + cc::CIRCLE_H + cc::V_GAP, "Displays sits under them");
        for (i, a) in l.tiles.iter().enumerate() {
            assert!(a.x >= cc::PAD && a.x + a.w <= cc::WIDTH - cc::PAD + 0.01, "tile {i} inside the panel");
            for b in &l.tiles[i + 1..] {
                assert!(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y, "tiles overlap");
            }
        }
    }
}

/// BL5250: behavioral render test verifying the shipped tile grid drawing path
/// produces liquid glass pixels — not just source-string assertions. Exercises
/// draw_cc_tile_bg for Off tiles (card_glass_fill) and On tiles (white fill + rim),
/// then verifies rendered pixel properties match liquid glass expectations.
#[test]
fn bl5250_tile_grid_renders_liquid_glass_pixels_via_shipped_path() {
    use tiny_skia::Pixmap;
    let theme = sankasi_ui::theme::Theme::dark();
    let l = cc::layout(false);
    // Render at 1x scale to verify actual pixel output from the shipped path.
    let mut pm = Pixmap::new(cc::WIDTH as u32, l.height as u32).unwrap();
    let data = cc::CcData { dark_mode: true, ..Default::default() };
    // Draw every tile through the real shipped draw_cc_tile_bg path.
    for (i, t) in cc::TILES.iter().enumerate() {
        let r = l.tiles[i];
        let st = data.tile_state(*t);
        crate::draw::draw_cc_tile_bg(&mut pm, &r, st, false, theme.accent, theme.hover, theme.fg, 1.0);
    }
    // Verify Off tiles have translucent glass fill (card_glass_fill produces
    // semi-transparent pixels, not opaque or fully transparent).
    // Tile index 0 (Wifi) is typically On; find an Off tile for glass verification.
    let off_tile_idx = cc::TILES.iter().enumerate()
        .find(|(_, t)| data.tile_state(**t) == TileState::Off)
        .map(|(i, _)| i)
        .unwrap_or(1); // fallback to tile 1
    let off_r = l.tiles[off_tile_idx];
    // Sample centre of the Off tile — must have visible but translucent fill.
    let cx = (off_r.x + off_r.w / 2.0) as u32;
    let cy = (off_r.y + off_r.h / 2.0) as u32;
    let centre_px = pm.pixel(cx, cy).unwrap();
    assert!(centre_px.alpha() > 20,
        "BL5250: Off tile centre must have visible glass fill (alpha={} too low)", centre_px.alpha());
    assert!(centre_px.alpha() < 250,
        "BL5250: Off tile centre must be translucent glass, not opaque (alpha={} too high)", centre_px.alpha());
    // Verify On tiles have white fill with luminous rim.
    let on_tile_idx = cc::TILES.iter().enumerate()
        .find(|(_, t)| data.tile_state(**t) == TileState::On)
        .map(|(i, _)| i)
        .unwrap_or(0); // fallback to tile 0
    let on_r = l.tiles[on_tile_idx];
    let on_cx = (on_r.x + on_r.w / 2.0) as u32;
    let on_cy = (on_r.y + on_r.h / 2.0) as u32;
    let on_px = pm.pixel(on_cx, on_cy).unwrap().demultiply();
    // Active tile centre must be white-filled (high RGB values).
    assert!(on_px.red() > 200 && on_px.green() > 200 && on_px.blue() > 200,
        "BL5250: On tile centre must be white-filled (got [{},{},{}])",
        on_px.red(), on_px.green(), on_px.blue());
    // Verify corner transparency at RADIUS — tile corners must be empty for rounded shape.
    let corner_px = pm.pixel(off_r.x as u32, off_r.y as u32).unwrap();
    assert_eq!(corner_px.alpha(), 0,
        "BL5250: tile top-left corner must be transparent for RADIUS={} rounding", cc::RADIUS);
}

/// BL5250: vibrancy declaration test — the Control Centre popup declares
/// MATERIAL_CARD vibrancy regions so the compositor applies backdrop blur.
/// This verifies the shipped vibrancy path exists in draw.rs (not just tile drawing).
#[test]
fn bl5250_control_centre_declares_vibrancy_for_compositor_backdrop() {
    let src = include_str!("draw.rs");
    // The vibrancy declaration must cover ControlCentre popup kind.
    assert!(src.contains("PopupKind::ControlCentre") && src.contains("vib.add"),
        "BL5250: draw.rs must declare vibrancy regions for ControlCentre popup");
    // Material 4 (MATERIAL_CARD) must be declared for the full popup area.
    assert!(src.contains("vib.add(0, 0, pw as i32, ph as i32, 4)"),
        "BL5250: ControlCentre must declare full-area MATERIAL_CARD vibrancy region");
}
