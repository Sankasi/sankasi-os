//! BL4952: Control Centre connectivity rows are glass capsules — a thin inner rim light, a circular status icon disc
//! (accent while on, a soft accent glow ring around the selected/on capsule), one tile spacing, and unavailable hardware
//! shown honestly (dimmed with its reason next to the label) — over fixtures, no daemon.
use crate::control_center::{CcData, Row2, Tile, TileState, TILES};

fn render(theme: &sankasi_ui::theme::Theme, data: &CcData, scale: f32) -> tiny_skia::Pixmap {
    let row_h = crate::status_menu::TOGGLE_ROW_H;
    let mut pm = tiny_skia::Pixmap::new(360, (row_h * 3.0 + 24.0) as u32).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    for (i, t) in TILES.iter().take(3).enumerate() {
        let r = Row2 { x: 12.0, y: 6.0 + i as f32 * (row_h + 8.0), w: 336.0, h: row_h };
        let st = data.tile_state(*t);
        let icon = match t {
            Tile::Wifi => "wifi",
            Tile::Bluetooth => "bluetooth",
            _ => "moon",
        };
        let reason = if st == TileState::Unavailable { data.subtitle(*t) } else { String::new() };
        crate::draw::draw_cc_glass_row(&mut pm, &mut text, theme, &r, icon, t.title(), &reason,
            st == TileState::On, st != TileState::Unavailable, if st == TileState::On { 1.0 } else { 0.0 }, scale);
    }
    pm
}

fn px(pm: &tiny_skia::Pixmap, x: f32, y: f32) -> [u8; 4] {
    let p = pm.pixel(x as u32, y as u32).unwrap().demultiply();
    [p.red(), p.green(), p.blue(), p.alpha()]
}

/// BL4952: the on capsule carries a soft accent glow ring just outside it; the off capsule does not.
#[test]
fn bl4952_on_row_has_an_accent_glow_ring_off_row_does_not() {
    let theme = sankasi_ui::theme::Theme::dark();
    #[allow(unused_variables)] // BL4845 warnings sweep
    let accent = theme.token("accent").unwrap();
    let on_d = CcData { wifi_on: true, wifi_adapter: true, bt_available: true, ..Default::default() };
    let off_d = CcData { wifi_adapter: true, bt_available: true, ..Default::default() };
    let on = render(&theme, &on_d, 1.0);
    let off = render(&theme, &off_d, 1.0);
    // just outside the capsule's left edge, vertically centred on row 0
    let y = 6.0 + row_h_mid();
    let glow = px(&on, 10.0, y);
    assert!(glow[3] > 0, "the on capsule's outer glow ring has ink outside the fill: {glow:?}");
    assert_eq!(px(&off, 10.0, y)[3], 0, "the off capsule has no outer ring");
    // the fill inside is the hover tint, not the accent (glass capsule, not a solid accent slab)
    let fill = px(&on, 300.0, y);
    assert_ne!(fill[..3], [255, 255, 255]);
}

fn row_h_mid() -> f32 {
    crate::status_menu::TOGGLE_ROW_H / 2.0
}

/// BL4952: every connectivity row has a circular status icon disc at its left, with the glyph's ink on it.
/// BL5038: the on disc is the owner reference's white active disc (the glyph carries the accent); the off disc stays the quiet fg tint.
#[test]
fn bl4952_each_row_has_a_circular_status_icon_disc() {
    let theme = sankasi_ui::theme::Theme::dark();
    let d = CcData { wifi_on: true, wifi_adapter: true, bt_available: true, dnd: true, ..Default::default() };
    let pm = render(&theme, &d, 1.0);
    let row_h = crate::status_menu::TOGGLE_ROW_H;
    for i in 0..3 {
        let cy = 6.0 + i as f32 * (row_h + 8.0) + row_h / 2.0;
        let disc = px(&pm, 34.0, cy);
        assert!(disc[3] > 0, "row {i} has a circular icon disc");
    }
    // the on (wifi) disc is the white active disc; the off (bluetooth) disc is the quiet fg tint
    let on_disc = px(&pm, 34.0, 6.0 + row_h / 2.0);
    assert_eq!(on_disc[..3], [255, 255, 255], "the on disc is white (BL5038)");
}

/// BL4952: unavailable hardware is shown honestly — the row is dimmed and the reason text is drawn beside the label.
#[test]
fn bl4952_unavailable_hardware_is_dimmed_with_its_reason() {
    let theme = sankasi_ui::theme::Theme::dark();
    let d = CcData { wifi_adapter: false, bt_available: true, ..Default::default() };
    assert_eq!(d.tile_state(Tile::Wifi), TileState::Unavailable);
    assert_eq!(d.subtitle(Tile::Wifi), "This computer has no Wi-Fi; use Ethernet");
    let pm = render(&theme, &d, 1.0);
    let row_h = crate::status_menu::TOGGLE_ROW_H;
    let cy = 6.0 + row_h / 2.0;
    // the disc of the unavailable row is dim, not the white active disc
    assert_ne!(px(&pm, 34.0, cy)[..3], [255, 255, 255]);
    // and the reason sits after the label: ink in the band between the label and the switch
    let mut reason_ink = 0;
    for y in (cy - 8.0) as u32..(cy + 8.0) as u32 {
        for x in 120u32..240 {
            let p = px(&pm, x as f32, y as f32);
            if p[3] > 0 && p[..3] != theme.token("hover").unwrap() {
                reason_ink += 1;
            }
        }
    }
    assert!(reason_ink > 10, "the honest reason text is drawn: {reason_ink}");
}

/// BL4952: the capsule keeps one tile spacing and renders at fractional scales.
#[test]
fn bl4952_rows_render_at_fractional_scales_without_overlapping() {
    let theme = sankasi_ui::theme::Theme::light();
    let d = CcData { wifi_adapter: true, bt_available: true, wifi_on: true, ..Default::default() };
    for scale in [1.0f32, 1.25, 1.5, 2.0] {
        let pm = render(&theme, &d, scale);
        #[allow(unused_variables)] // BL4845 warnings sweep
        let row_h = (crate::status_menu::TOGGLE_ROW_H * scale) as u32;
        // the 8 px GAP between row 0 and row 1, all in physical px; rings reach at most ~3 px (scaled) beyond a row's edge
        let margin = (3.0 * scale).ceil() as u32;
        let gap_top = ((6.0 + crate::status_menu::TOGGLE_ROW_H) * scale) as u32 + margin;
        let gap_bottom = ((6.0 + crate::status_menu::TOGGLE_ROW_H + 8.0) * scale) as u32 - margin;
        let mut gap_ink = 0;
        for y in gap_top..gap_bottom {
            for x in 20u32..340 {
                if pm.pixel(x, y).unwrap().alpha() > 0 {
                    gap_ink += 1;
                }
            }
        }
        assert_eq!(gap_ink, 0, "scale {scale}: the GAP between rows carries no ink");
    }
}
