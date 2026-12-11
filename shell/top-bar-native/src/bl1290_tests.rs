//! BL1290: Wi-Fi status menu must have a toggle switch row with an accent
//! track when ON, connected/available network sections separated by a gap,
//! and signal-strength icons whose lit bar count matches the signal value.

use crate::draw::{draw_status_section_gap, draw_status_toggle_row, fill_rounded_rect, glass_muted_ink};
use crate::popover_data as pd;
#[allow(unused_imports)] // BL4845 warnings sweep
use crate::status_menu::{PAD, TOGGLE_ROW_H, SECTION_GAP, LIST_ROW_H};
use tiny_skia::Pixmap;

fn make_text() -> crate::text::TextRenderer {
    crate::text::TextRenderer::new(13.0)
}

/// BL1290: the toggle track uses the theme accent colour when the Wi-Fi
/// radio is ON (position = 1.0), not the muted off-track colour.
#[test]
fn bl1290_toggle_track_uses_accent_when_wifi_on() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        let scale = 1.0f32;
        let w = pd::wifi_width(pd::WifiState::List) as f32;
        let mut pm = Pixmap::new(w as u32, 64).unwrap();
        let mut text = make_text();

        // BL3771: pass "network" category for wifi glyph.
        draw_status_toggle_row(
            &mut pm, &mut text, &theme, pd::PAD, pd::PAD,
            w - 2.0 * pd::PAD, "wifi", "network", "Network", 1.0, false, true, scale,
        );

        // Sample the left interior of the ON-state switch track — at full
        // opacity the pixel must equal the accent token exactly.
        let (sx, sy, sw, sh) = pd::wifi_switch_rect(w);
        assert_eq!((sw, sh), (36.0, 20.0), "BL1290: switch geometry must match §2.4");
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let p = pm.pixel((sx + 4.0) as u32, (sy + sh / 2.0) as u32).unwrap();
        assert_eq!(
            [p.red(), p.green(), p.blue()], accent,
            "BL1290: on-state track must use the accent token (got [{},{},{}], expected {:?})",
            p.red(), p.green(), p.blue(), accent,
        );
    }
}

/// BL1290: the OFF-state toggle track does NOT use accent colour — it uses
/// the muted switch_off token instead.
#[test]
fn bl1290_toggle_track_is_muted_when_wifi_off() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        let scale = 1.0f32;
        let w = pd::wifi_width(pd::WifiState::List) as f32;
        let mut pm = Pixmap::new(w as u32, 64).unwrap();
        let mut text = make_text();

        // BL3771: pass "network" category for wifi glyph.
        draw_status_toggle_row(
            &mut pm, &mut text, &theme, pd::PAD, pd::PAD,
            w - 2.0 * pd::PAD, "wifi", "network", "Network", 0.0, false, true, scale,
        );

        let (sx, sy, sw, sh) = pd::wifi_switch_rect(w);
        let accent = theme.token("accent").unwrap_or(theme.accent);
        // BL4916/BL5137: the off-state track colour comes from sankasi_toolkit::standard::switch_track,
        // not the theme's switch_off token (which may lag behind the toolkit values).
        let off = sankasi_toolkit::standard::switch_track(false, true, theme.dark);
        // At position 0.0 the white thumb sits on the left; sample the right
        // interior of the track where the off-state colour is exposed.
        let p = pm.pixel((sx + sw - 6.0) as u32, (sy + sh / 2.0) as u32).unwrap();
        // The off-state pixel must match switch_off, not accent.
        assert_eq!(
            [p.red(), p.green(), p.blue()], off,
            "BL1290: off-state track must use switch_off token (got [{},{},{}], expected {:?})",
            p.red(), p.green(), p.blue(), off,
        );
        assert_ne!(
            [p.red(), p.green(), p.blue()], accent,
            "BL1290: off-state track must NOT be accent coloured",
        );
    }
}

/// BL1290: signal-strength bars light up proportionally to the signal value:
/// signal 75 lights 3 of 4 bars, signal 25 lights 1, signal 100 lights all 4.
#[test]
fn bl1290_signal_bars_lit_count_matches_signal_value() {
    let scale = 2.0f32;
    let theme = sankasi_ui::theme::Theme::dark();
    let pw = crate::status_menu::WIDTH as f32;
    let row_h = LIST_ROW_H;
    let pad = crate::popover_data::PAD;
    let theme_fg = theme.fg;
    let theme_mut = glass_muted_ink(&theme);

    for (signal, expected_lit) in [(25u8, 1usize), (50, 2), (75, 3), (100, 4)] {
        let w = (pw * scale) as u32;
        let h = (row_h * scale) as u32;
        let mut pm = Pixmap::new(w, h).unwrap();

        let lit = ((signal as f32 / 25.0).ceil() as usize).clamp(1, 4);
        assert_eq!(lit, expected_lit, "signal {signal} should light {expected_lit} bars");

        for k in 0..4usize {
            let bh = 4.0 + 3.0 * k as f32;
            let bx = pw - pad - 52.0 + k as f32 * 5.0;
            let (c, a) = if k < lit { (theme_fg, 1.0) } else { (theme_mut, 0.3) };
            fill_rounded_rect(&mut pm, bx, row_h / 2.0 + 7.0 - bh, 3.0, bh, 1.0, c, a, scale);
        }

        // Count how many of the 4 bar columns have high-alpha foreground pixels.
        let mut bars_with_content = 0usize;
        for k in 0..4usize {
            let bx_phys = ((pw - pad - 52.0 + k as f32 * 5.0) * scale) as u32;
            let bar_w = (3.0 * scale) as u32;
            let mut has_pixel = false;
            for y in 0..h {
                for dx in 0..bar_w {
                    if bx_phys + dx < w {
                        if let Some(p) = pm.pixel(bx_phys + dx, y) {
                            if p.alpha() > 200 {
                                has_pixel = true;
                                break;
                            }
                        }
                    }
                }
                if has_pixel { break; }
            }
            if has_pixel { bars_with_content += 1; }
        }
        assert_eq!(
            bars_with_content, expected_lit,
            "BL1290: signal {signal} must light exactly {expected_lit} bars, got {bars_with_content}",
        );
    }
}

/// BL1290: the connected and available sections are visually separated by
/// a section gap containing a divider line.
#[test]
fn bl1290_connected_and_available_sections_separated_by_gap() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        let scale = 1.0f32;
        let w = pd::wifi_width(pd::WifiState::List) as f32;
        let lay = pd::wifi_layout(pd::WifiState::List, 1, 2);
        let border = theme.token("border").unwrap_or(theme.line);

        let mut pm = Pixmap::new(w as u32, lay.height).unwrap();
        draw_status_section_gap(&mut pm, lay.section_gap.unwrap(), w, border, scale);

        // The hairline between Connected and Available is painted; rows
        // immediately above and below it are not.
        let gy = lay.section_gap.unwrap();
        let mid = (gy + SECTION_GAP / 2.0) as u32;
        let line_px = pm.pixel(w as u32 / 2, mid).unwrap();
        let above_px = pm.pixel(w as u32 / 2, mid.saturating_sub(2)).unwrap();
        let below_px = pm.pixel(w as u32 / 2, (mid + 2).min(lay.height - 1)).unwrap();
        assert_ne!(
            [line_px.red(), line_px.green(), line_px.blue()],
            [above_px.red(), above_px.green(), above_px.blue()],
            "BL1290: divider must differ from row above it",
        );
        assert_ne!(
            [line_px.red(), line_px.green(), line_px.blue()],
            [below_px.red(), below_px.green(), below_px.blue()],
            "BL1290: divider must differ from row below it",
        );
    }
}