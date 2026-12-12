//! BL5604-BL5609: the top-bar popovers read as one Liquid Glass family (frosted bodies, one rim, capsule controls). Rendered with the
//! production painters on a mid-grey backdrop, in both themes at 1x and 1.5x (the logical size of a popover is the same at 1920 and 1280;
//! the scales are the two output densities those sessions use).
use super::*;
use crate::control_center as cc;
use sankasi_ui::theme::Theme;

const SCALES: [f32; 2] = [1.0, 1.5];
const BACKDROP: [u8; 3] = [128, 128, 128];

fn backdrop(w: f32, h: f32, scale: f32) -> Pixmap {
    let mut pm = Pixmap::new((w * scale).ceil() as u32, (h * scale).ceil() as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(BACKDROP[0], BACKDROP[1], BACKDROP[2], 255));
    pm
}
fn luma(pm: &Pixmap, x: f32, y: f32, scale: f32) -> f32 {
    let p = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap().demultiply();
    0.2126 * p.red() as f32 + 0.7152 * p.green() as f32 + 0.0722 * p.blue() as f32
}
fn themes() -> [Theme; 2] { [Theme::dark(), Theme::light()] }

/// A glass card is not a near-black slab: over a mid-grey backdrop its body keeps at least half the backdrop's brightness in the dark
/// theme (the old `hover` slabs and the compositor's 40 % black account card did not).
fn assert_not_a_slab(pm: &Pixmap, x: f32, y: f32, scale: f32, what: &str, dark: bool) {
    let l = luma(pm, x, y, scale);
    if dark {
        assert!(l >= 0.5 * 128.0, "{what}: card body luma {l:.0} is a near-black slab over a mid-grey backdrop");
    } else {
        assert!(l >= 128.0, "{what}: light card body luma {l:.0} must stay light");
    }
}

#[test]
fn bl5604_control_centre_output_and_battery_cards_are_glass_not_slabs() {
    for theme in themes() {
        for scale in SCALES {
            let layout = cc::layout(false);
            let data = cc::CcData { brightness: Some(100), volume: 0, has_output: false, ..Default::default() };
            let mut pm = backdrop(cc::WIDTH, layout.height, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            super::cc_sections::draw_quick_sections(&mut pm, &mut text, &theme, &data, &layout, None, scale);
            for (name, r) in [("output", layout.output), ("battery", layout.battery)] {
                assert_not_a_slab(&pm, r.x + r.w - 40.0, r.y + r.h - 8.0, scale, name, theme.dark);
            }
        }
    }
}

#[test]
fn bl5604_brightness_thumb_stays_clear_of_the_right_endpoint_and_labels_fit_their_tiles() {
    for theme in themes() {
        for scale in SCALES {
            let (x, w, cy) = (20.0f32, 240.0f32, 20.0f32);
            let mut pm = backdrop(300.0, 40.0, scale);
            draw_cc_glass_slider(&mut pm, x, cy, w, 1.0, &theme, scale);
            // the thumb (white disc, 8 px radius) is centred 17 px inside the track's end: its right edge is 9 px inside
            let end = x + w;
            assert!(luma(&pm, end - 17.0, cy, scale) > 240.0, "the thumb sits 17 px inside the end");
            assert!(luma(&pm, end - 4.0, cy, scale) < 235.0, "the white fill and thumb do not run into the track end (a 4 px margin is glass)");
        }
    }
    // the circle tile label box (below the 52 px disc) is inside the 78 px tile, so the Display row cannot clip it
    assert!(cc::CIRCLE_D + 8.0 + 16.0 <= cc::CIRCLE_H, "label box inside the circle tile");
}

#[test]
fn bl5609_volume_no_device_card_is_glass_and_retry_is_a_strong_capsule() {
    for theme in themes() {
        for scale in SCALES {
            let width = 280.0;
            let (_, _, _, ch) = volume_no_device_card(width);
            let mut pm = backdrop(width, 200.0 + ch, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            let avail = sankasi_audio_state::AudioAvailability { has_output: false };
            draw_volume_master_typed_avail(&mut text, &mut pm, &theme, width, 50, false, scale, None, Some(&avail));
            let (cx, cy, cw, chh) = volume_no_device_card(width);
            assert_not_a_slab(&pm, cx + cw - 14.0, cy + chh / 2.0, scale, "volume recovery card", theme.dark);
            // Retry: a white capsule; its dark ink holds at least 4.5:1 on it
            let (bx, by, bw, bh) = volume_rescan_rect(width);
            assert!(luma(&pm, bx + 6.0, by + bh / 2.0, scale) > 235.0, "the Retry capsule is white");
            let ink = [26u8, 30, 40];
            assert!(sankasi_ui::theme::contrast(ink, [255, 255, 255]) >= 4.5);
            // some dark ink is drawn on it (the label)
            let dark_px = (0..(bw * scale) as u32).flat_map(|dx| (0..(bh * scale) as u32).map(move |dy| (dx, dy)))
                .filter(|&(dx, dy)| luma(&pm, bx + dx as f32 / scale, by + dy as f32 / scale, scale) < 120.0).count();
            assert!(dark_px > 8, "the Retry label is drawn dark on the capsule: {dark_px}");
        }
    }
}

#[test]
fn bl5608_user_menu_account_card_is_glass() {
    for theme in themes() {
        for scale in SCALES {
            let pw = 280.0;
            let mut pm = backdrop(pw, 240.0, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            user_menu::draw(&mut pm, &mut text, pw, "ada", "Ada Lovelace", None, None, &theme, "", scale, &[]);
            let (px, py) = (pw - crate::popover_data::PAD - 12.0, crate::popover_data::PAD + crate::popover_data::USER_CARD_H - 8.0);
            assert_not_a_slab(&pm, px, py, scale, "account card", theme.dark);
        }
    }
}

#[test]
fn bl5605_open_calendar_is_a_visible_glass_action_pill() {
    for theme in themes() {
        for scale in SCALES {
            let (pw, h) = (300.0f32, 32.0f32);
            let mut a = backdrop(pw, 120.0, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            let (x, y, w) = (crate::popover_data::PAD, 40.0f32, pw - 2.0 * crate::popover_data::PAD);
            super::calendar_panel::draw_open_calendar(&mut a, &mut text, &theme, (x, y, w, h), false, scale);
            // the pill's wash lifts the backdrop (white wash over mid grey), and its corner is cut by the capsule radius
            let body = luma(&a, x + 20.0, y + h / 2.0, scale);
            assert!((body - 128.0).abs() >= 3.0, "dark={} the Open Calendar pill reads against the glass: {body:.1}", theme.dark);
            assert!((luma(&a, x + 1.0, y + 1.0, scale) - 128.0).abs() <= 2.0, "the corner is outside the capsule");
        }
    }
}

#[test]
fn bl5607_section_headings_read_at_caption_size() {
    for theme in themes() {
        let mut text = crate::text::TextRenderer::new(13.0);
        let mut pm = backdrop(200.0, 40.0, 1.0);
        draw_overline(&mut pm, &mut text, 10.0, 8.0, 180.0, 20.0, "Power", theme.fg, 1.0);
        let (mut y0, mut y1) = (u32::MAX, 0u32);
        for y in 0..40u32 { for x in 0..200u32 {
            let p = pm.pixel(x, y).unwrap();
            if (p.red() as i32 - 128).abs() > 40 { y0 = y0.min(y); y1 = y1.max(y); }
        } }
        assert!(y1 > y0 && y1 - y0 + 1 >= 8, "dark={} the heading's ink is at least 8 px tall (a 12 px caption): {}..{}", theme.dark, y0, y1);
    }
}

/// BL5604 test hook: the Airplane / Dark Mode circle tile: its label sits inside the 78 px tile (nothing is painted under it), the disc is
/// white when on, and a dark glyph is drawn on it.
#[test]
fn bl5604_circle_tile_label_is_inside_the_tile_and_the_on_disc_is_white() {
    for theme in themes() {
        for scale in SCALES {
            let r = cc::Row2 { x: 12.0, y: 10.0, w: 150.0, h: cc::CIRCLE_H };
            for on in [0.0f32, 1.0] {
                let mut pm = backdrop(180.0, 10.0 + cc::CIRCLE_H + 24.0, scale);
                let mut text = crate::text::TextRenderer::new(13.0);
                draw_cc_circle_tile(&mut pm, &mut text, &theme, &r, "moon", "Dark Mode", on, theme.fg, scale);
                let cx = r.x + r.w / 2.0;
                let cy = r.y + cc::CIRCLE_D / 2.0 + 8.0;
                if on > 0.5 {
                    assert!(luma(&pm, cx - cc::CIRCLE_D / 2.0 + 5.0, cy, scale) > 235.0, "the on disc is white");
                }
                // the label's ink: some in the band under the disc, none below the tile's bottom edge
                let ink_in = |y0: f32, y1: f32| (((r.x * scale) as u32)..(((r.x + r.w) * scale) as u32)).flat_map(|x| (((y0 * scale) as u32)..((y1 * scale) as u32)).map(move |y| (x, y)))
                    .filter(|&(x, y)| (pm.pixel(x, y).unwrap().red() as i32 - 128).abs() > 40).count();
                assert!(ink_in(r.y + cc::CIRCLE_D + 8.0, r.y + cc::CIRCLE_H) > 10, "dark={} the label is drawn inside the tile", theme.dark);
                assert_eq!(ink_in(r.y + cc::CIRCLE_H + 1.0, r.y + cc::CIRCLE_H + 24.0), 0, "nothing is painted under the tile (the label no longer escapes it)");
            }
        }
    }
}

/// BL5606 test hook: the notification centre's Clear list (a danger capsule) and History pill do not overlap, both carry their labels, and
/// Clear list reads as destructive (red-dominant) while the History pill stays neutral.
#[test]
fn bl5606_clear_list_is_a_danger_capsule_and_history_is_a_neutral_pill() {
    for theme in themes() {
        for scale in SCALES {
            let (pw, ph) = (360.0f32, 520.0f32);
            let clear = crate::popover_data::notif_clear_all_rect(pw);
            let hist = crate::popover_data::notif_history_rect(pw, ph);
            let overlap = clear.0 < hist.0 + hist.2 && hist.0 < clear.0 + clear.2 && clear.1 < hist.1 + hist.3 && hist.1 < clear.1 + clear.3;
            assert!(!overlap, "the two footer buttons do not overlap: {clear:?} {hist:?}");
            let mut pm = backdrop(pw, ph, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            draw_notif_buttons(&mut pm, &mut text, &theme, Some((clear, false)), (hist, "History"), scale);
            let px = |x: f32, y: f32| { let p = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap().demultiply(); [p.red() as i32, p.green() as i32, p.blue() as i32] };
            let c = px(clear.0 + 10.0, clear.1 + clear.3 / 2.0);
            assert!(c[0] - c[1] >= 8, "dark={} Clear list is danger-tinted: {c:?}", theme.dark);
            let h = px(hist.0 + 10.0, hist.1 + hist.3 / 2.0);
            assert!((h[0] - h[1]).abs() <= 6, "History stays neutral: {h:?}");
            // both labels are drawn
            let ink = |r: (f32, f32, f32, f32)| (((r.0 * scale) as u32)..(((r.0 + r.2) * scale) as u32)).flat_map(|x| (((r.1 * scale) as u32)..(((r.1 + r.3) * scale) as u32)).map(move |y| (x, y)))
                .filter(|&(x, y)| { let p = pm.pixel(x, y).unwrap(); (p.red() as i32 - 128).abs() > 50 || (p.green() as i32 - 128).abs() > 50 }).count();
            assert!(ink(clear) > 10 && ink(hist) > 10, "both labels are drawn");
        }
    }
}
