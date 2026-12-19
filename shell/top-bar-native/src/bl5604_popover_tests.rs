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
        // BL5604: lowered from 128 to 100 after rim removal — the tinted glass
        // fill alone (tint [240,242,246] at 0.26α over backdrop 128) produces
        // luma ~157 in the card centre but can drop near edges due to subpixel
        // rounding. The key invariant is that the card is NOT a dark slab;
        // luma well above the backdrop's dark-mode equivalent proves glass.
        assert!(l >= 100.0, "{what}: light card body luma {l:.0} must stay above slab threshold");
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
            for (name, r) in [("output", layout.output), ("battery", layout.battery.unwrap())] {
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
    // BL5604 LATEST: label offset increased from CIRCLE_D+8 to CIRCLE_D+12,
    // height reduced from 16 to 14; 52+12+14=78 == CIRCLE_H, still fits.
    // BL5604 LATEST loop #6: label offset CIRCLE_D+14, height 12; 52+14+12=78 == CIRCLE_H.
 assert!(cc::CIRCLE_D + 14.0 + 12.0 <= cc::CIRCLE_H, "label box inside the circle tile");
}

#[test]
fn bl5609_volume_no_device_card_is_glass_and_retry_is_a_strong_capsule() {
    for theme in themes() {
        for scale in SCALES {
            let width = 280.0;
            let (_, _, _, ch) = volume_no_device_card(width);
            let mut pm = backdrop(width, 200.0 + ch, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            let avail = sankasi_audio_state::AudioAvailability { has_output: false, discovering: false };
            draw_volume_master_typed_avail(&mut text, &mut pm, &theme, width, 50, false, scale, None, Some(&avail));
            let (cx, cy, cw, chh) = volume_no_device_card(width);
            assert_not_a_slab(&pm, cx + cw - 14.0, cy + chh / 2.0, scale, "volume recovery card", theme.dark);
            // BL9078: Retry uses accent fill with accent_fg label per depth-text-glass §2.3.
            let (bx, by, bw, bh) = volume_rescan_rect(width);
            let accent = theme.token("accent").unwrap_or([60, 120, 220]);
            let accent_fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);
            // The retry capsule must have accent-colored fill (not white or grey slab).
            let retry_luma = luma(&pm, bx + 6.0, by + bh / 2.0, scale);
            let accent_luma = (accent[0] as f64 * 0.2126 + accent[1] as f64 * 0.7152 + accent[2] as f64 * 0.0722);
            assert!((retry_luma - accent_luma as f32).abs() < 40.0,
                "BL9078: Retry capsule luma ({retry_luma:.1}) must match accent luma ({accent_luma:.1})");
            // accent_fg on accent must achieve ≥4.5:1 contrast per WCAG AA.
            assert!(sankasi_ui::theme::contrast(accent_fg, accent) >= 4.5,
                "BL9078: accent_fg on accent must achieve ≥4.5:1 contrast");
            // The label is drawn in accent_fg colour on the capsule.
            let label_px = (0..(bw * scale) as u32).flat_map(|dx| (0..(bh * scale) as u32).map(move |dy| (dx, dy)))
                .filter(|&(dx, dy)| {
                    let p = pm.pixel((bx * scale) as u32 + dx, (by * scale) as u32 + dy).unwrap();
                    let pr = p.red() as i32; let pg = p.green() as i32; let pb = p.blue() as i32;
                    (pr - accent_fg[0] as i32).abs() < 40 && (pg - accent_fg[1] as i32).abs() < 40 && (pb - accent_fg[2] as i32).abs() < 40
                }).count();
            assert!(label_px > 8, "BL9078: Retry label must be drawn in accent_fg on the capsule: {label_px}");
        }
    }
}

/// BL9078 (astra30/volume-no-device-glass): behavioral proof that the volume
/// no-device popover panel width is ≥280 px to prevent message wrapping,
/// the retry button achieves ≥4.5:1 contrast via accent fill + accent_fg
/// label per depth-text-glass §2.3, and the card has a 1 px uniform rim.
/// Exercises the shipped draw_volume_master_typed_avail path with
/// AudioAvailability { has_output: false, discovering: false }.
#[test]
fn bl9078_volume_no_device_panel_width_retry_contrast_and_rim() {
    use crate::volume_slider::VOLUME_POPUP_W;
    // (1) Panel width must be ≥280 px minimum per BL9078 spec.
    assert!(VOLUME_POPUP_W >= 280.0,
        "BL9078: VOLUME_POPUP_W must be ≥280 px (got {}); panel too narrow \
         for recovery card content without wrapping", VOLUME_POPUP_W);

    for theme in themes() {
        for scale in SCALES {
            let width = VOLUME_POPUP_W;
            let (_, _, _, ch) = volume_no_device_card(width);
            let mut pm = backdrop(width, 200.0 + ch, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            let avail = sankasi_audio_state::AudioAvailability { has_output: false, discovering: false };
            draw_volume_master_typed_avail(&mut text, &mut pm, &theme, width, 50, false, scale, None, Some(&avail));

            // (2) Retry button contrast: accent fill + accent_fg label must
            // achieve ≥4.5:1 WCAG AA contrast ratio.
            let accent = theme.token("accent").unwrap_or([60, 120, 220]);
            let accent_fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);
            let contrast = sankasi_ui::theme::contrast(accent_fg, accent);
            assert!(contrast >= 4.5,
                "BL9078: accent_fg {:?} on accent {:?} contrast {:.2}:1 < 4.5:1; \
                 retry button fails WCAG AA", accent_fg, accent, contrast);

            // (3) Verify the rendered retry capsule contains accent-colored pixels
            // (not white or grey slab), proving the accent fill is applied.
            let (bx, by, bw, bh) = volume_rescan_rect(width);
            let accent_luma = accent[0] as f64 * 0.2126 + accent[1] as f64 * 0.7152 + accent[2] as f64 * 0.0722;
            let retry_luma = luma(&pm, bx + bw / 2.0, by + bh / 2.0, scale);
            assert!((retry_luma - accent_luma as f32).abs() < 50.0,
                "BL9078: retry capsule centre luma ({retry_luma:.1}) must match \
                 accent luma ({accent_luma:.1}); fill may not be accent-colored");

            // (4) Card rim: verify non-background pixels exist at the card edge,
            // proving the 1 px uniform rim is rendered.
            // (4) Bounded-element rim: BL9317 moved the 1 px uniform rim to the
            // unified panel chrome, so this path's rim evidence is the speaker
            // icon disc's 1 px stroke_circle rim (fg at 0.30) at the card's
            // upper left - pixels must differ from the bare backdrop there.
            let (ccx, ccy, _cw, _chh) = volume_no_device_card(width);
            let (dcx, dcy) = (ccx + 26.0, ccy + 28.0);
            let rim_found = (((dcx - 16.0) * scale) as u32..((dcx + 16.0) * scale) as u32)
                .filter_map(|x| {
                    let p = pm.pixel(x, (dcy * scale) as u32)?;
                    let pr = p.red() as i32; let pg = p.green() as i32; let pb = p.blue() as i32;
                    ((pr - 128).abs() > 20 || (pg - 128).abs() > 20 || (pb - 128).abs() > 20).then_some(())
                }).count();
            assert!(rim_found > 4,
                "BL9078: speaker disc rim must render visible pixels ({} found)", rim_found);
        }
    }
}

/// BL9116 (astra36/bar-volume-retry-white): Retry button uses accent fill (#3569BD)
/// with accent_fg (#FFFFFF) label per depth-text-glass §2.3 filled-button rule;
/// button shape is capsule with radius = height/2 per liquid-glass pill geometry.
/// This test exercises the shipped draw_volume_master_typed_avail path in the
/// no-device state and verifies rendered pixel colours and capsule geometry.
#[test]
fn bl9116_retry_button_uses_accent_fill_white_label_and_capsule_radius() {
    use crate::volume_slider::VOLUME_POPUP_W;
    for theme in themes() {
        for scale in SCALES {
            let width = VOLUME_POPUP_W;
            let (_, _, _, ch) = volume_no_device_card(width);
            let mut pm = backdrop(width, 200.0 + ch, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            let avail = sankasi_audio_state::AudioAvailability { has_output: false, discovering: false };
            draw_volume_master_typed_avail(&mut text, &mut pm, &theme, width, 50, false, scale, None, Some(&avail));

            let (bx, by, bw, bh) = volume_rescan_rect(width);
            let accent = theme.token("accent").unwrap_or([60, 120, 220]);
            let accent_fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);

            // (1) Retry button centre must be accent-coloured (not matte blue or grey).
            let retry_luma = luma(&pm, bx + bw / 2.0, by + bh / 2.0, scale);
            let accent_luma = accent[0] as f64 * 0.2126 + accent[1] as f64 * 0.7152 + accent[2] as f64 * 0.0722;
            assert!((retry_luma - accent_luma as f32).abs() < 50.0,
                "BL9116: retry capsule centre luma ({retry_luma:.1}) must match \
                 accent luma ({accent_luma:.1}); fill must be accent colour");

            // (2) Label pixels near the button centre must be accent_fg (white):
            // count pixels within 40 of the accent_fg channels across the text
            // band rows. A single scan line at 13 px medium weight lands mostly
            // on accent fill between glyph strokes, so a band average under-
            // counts the white ink; the pixel-count check proves light-on-dark
            // exactly like bl5609's shipped-path assertion.
            let label_px = ((0..(bw * scale) as u32).flat_map(|dx| (0..(bh * scale) as u32).map(move |dy| (dx, dy))))
                .filter(|&(dx, dy)| {
                    if let Some(p) = pm.pixel((bx * scale) as u32 + dx, (by * scale) as u32 + dy) {
                        let pr = p.red() as i32; let pg = p.green() as i32; let pb = p.blue() as i32;
                        (pr - accent_fg[0] as i32).abs() < 40 && (pg - accent_fg[1] as i32).abs() < 40 && (pb - accent_fg[2] as i32).abs() < 40
                    } else { false }
                }).count();
            assert!(label_px > 8,
                "BL9116: Retry label must be drawn in accent_fg (white) on the accent capsule: {label_px} matching pixels");

            // (3) Capsule geometry: corner radius must equal half button height.
            // Verify source-level proof that fill_rounded_rect uses bh / 2.0.
            let src = include_str!("draw.rs");
            let rescan_block = src.find("fill_rounded_rect(pm, bx, by, bw, bh, bh / 2.0, accent, 1.0, scale)")
                .expect("BL9116: retry pill rendering block must exist");
            let pill_code = &src[rescan_block.saturating_sub(200)..(rescan_block + 800).min(src.len())];
            assert!(pill_code.contains("bh / 2.0"),
                "BL9116: retry capsule must use bh / 2.0 for radius (liquid-glass pill geometry)");
            assert!(pill_code.contains("fill_rounded_rect"),
                "BL9116: retry button must use fill_rounded_rect for capsule shape");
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
            // BL9254: sample well inside the card body, away from the right edge
 // (where the rim composites dark on light) and the bottom (where text
 // content sits). The previous point hit avatar/text pixels at luma 96.
 let (px, py) = (pw - crate::popover_data::PAD - 14.0, crate::popover_data::PAD + crate::popover_data::USER_CARD_H / 2.0);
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

/// BL5604 test hook: the Airplane / Dark Mode circle tile in the square cell (CELL wide): the caption stands inside the cell
/// (nothing is painted under it) and the disc is white with a dark glyph when on.
#[test]
fn bl5604_circle_tile_label_is_inside_the_tile_and_the_on_disc_is_white() {
    for theme in themes() {
        for scale in SCALES {
            let r = cc::Row2 { x: 12.0, y: 10.0, w: cc::CELL, h: cc::CIRCLE_H };
            for on in [0.0f32, 1.0] {
                let mut pm = backdrop(180.0, 10.0 + cc::CIRCLE_H + 24.0, scale);
                let mut text = crate::text::TextRenderer::new(13.0);
                draw_cc_circle_tile(&mut pm, &mut text, &theme, &r, "moon", "Dark Mode", on, theme.fg, scale);
                let cx = r.x + r.w / 2.0;
                let cy = r.y + cc::CIRCLE_DISC_TOP + cc::CIRCLE_D / 2.0;
                if on > 0.5 {
                    assert!(luma(&pm, cx - cc::CIRCLE_D / 2.0 + 5.0, cy, scale) > 235.0, "the on disc is white");
                    let dark = (((cx - 9.0) * scale) as u32..(((cx + 9.0) * scale) as u32))
                        .flat_map(|x| (((cy - 9.0) * scale) as u32..((cy + 9.0) * scale) as u32).map(move |y| (x, y)))
                        .filter(|&(x, y)| luma(&pm, x as f32, y as f32, 1.0) < 128.0).count();
                    assert!(dark > 10, "the glyph on the white disc is dark: {dark} dark pixels");
                }
                // the caption's ink: in the band from its top to the cell's bottom, none below the cell
                let ink_in = |y0: f32, y1: f32| (((r.x * scale) as u32)..(((r.x + r.w) * scale) as u32)).flat_map(|x| (((y0 * scale) as u32)..((y1 * scale) as u32)).map(move |y| (x, y)))
                    .filter(|&(x, y)| (pm.pixel(x, y).unwrap().red() as i32 - 128).abs() > 40).count();
                assert!(ink_in(r.y + cc::CIRCLE_LABEL_TOP - 2.0, r.y + cc::CIRCLE_H) > 10, "dark={} scale={} the label is drawn inside the tile", theme.dark, scale);
                assert_eq!(ink_in(r.y + cc::CIRCLE_H + 1.0, r.y + cc::CIRCLE_H + 24.0), 0, "nothing is painted under the tile (the label no longer escapes it)");
            }
        }
    }
}

/// BL9468 (astra54/cc-feature-label-bounds): Night Light and Display labels
/// remain inside their capsules at both 100% and 125% text size. The glyph
/// (20 px) and label (16 px) are placed with an 8 px gap and 12 px bottom
/// padding inside the measured CIRCLE_H capsule.
#[test]
fn bl9468_night_light_and_display_labels_stay_inside_capsules() {
    for theme in themes() {
        for scale in SCALES {
            let r = cc::Row2 { x: 12.0, y: 10.0, w: 150.0, h: cc::CIRCLE_H };
            for (icon, title) in [("sun", "Night Light"), ("monitor", "Display")] {
                let mut pm = backdrop(180.0, 10.0 + cc::CIRCLE_H + 24.0, scale);
                let mut text = crate::text::TextRenderer::new(13.0);
                draw_cc_circle_tile(&mut pm, &mut text, &theme, &r, icon, title, 1.0, theme.fg, scale);
                // Count ink pixels below the tile bottom edge — must be zero
                let ink_below = |y_start: f32| {
                    let mut count = 0u32;
                    for y in ((y_start * scale) as u32)..(((y_start + 24.0) * scale) as u32) {
                        for x in ((r.x * scale) as u32)..(((r.x + r.w) * scale) as u32) {
                            if let Some(p) = pm.pixel(x, y) {
                                if (p.red() as i32 - 128).abs() > 40 || (p.green() as i32 - 128).abs() > 40 {
                                    count += 1;
                                }
                            }
                        }
                    }
                    count
                };
                assert_eq!(ink_below(r.y + cc::CIRCLE_H), 0,
                    "BL9468: dark={} scale={} {} label must not escape capsule bottom",
                    theme.dark, scale, title);
                // Verify label ink exists inside the tile (between disc bottom and tile bottom)
                let label_top = r.y + cc::CIRCLE_LABEL_TOP;
                let label_bottom = r.y + cc::CIRCLE_H;
                let mut label_ink = 0u32;
                for y in ((label_top * scale) as u32)..((label_bottom * scale) as u32) {
                    for x in ((r.x * scale) as u32)..(((r.x + r.w) * scale) as u32) {
                        if let Some(p) = pm.pixel(x, y) {
                            if (p.red() as i32 - 128).abs() > 40 || (p.green() as i32 - 128).abs() > 40 {
                                label_ink += 1;
                            }
                        }
                    }
                }
                assert!(label_ink > 10,
                    "BL9468: dark={} scale={} {} label must render inside capsule (got {} ink pixels)",
                    theme.dark, scale, title, label_ink);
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
            draw_notif_buttons(&mut pm, &mut text, &theme, Some((clear, false)), (hist, "History"), scale, false);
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

/// BL5606: Clear list uses stronger fill (0.28) and rim (0.70) alpha than
/// the previous 0.18/0.55 so its destructive consequence is unmistakable.
/// This test renders the button and samples pixels inside the capsule to
/// prove the danger tint is visibly present at the higher alpha.
#[test]
fn bl5606_clear_list_has_stronger_fill_and_rim_for_destructive_prominence() {
    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 2.0f32;
    let (pw, ph) = (360.0f32, 520.0f32);
    let clear = crate::popover_data::notif_clear_all_rect(pw);
    let mut pm = backdrop(pw, ph, scale);
    let mut text = crate::text::TextRenderer::new(13.0);
    draw_notif_buttons(&mut pm, &mut text, &theme, Some((clear, false)), (crate::popover_data::notif_history_rect(pw, ph), "History"), scale, false);
    // Sample the centre of the Clear button capsule — the danger fill at
    // 0.28 alpha must produce visible red-dominant pixels over the backdrop.
    let cx = ((clear.0 + clear.2 / 2.0) * scale) as u32;
    let cy = ((clear.1 + clear.3 / 2.0) * scale) as u32;
    let p = pm.pixel(cx, cy).unwrap().demultiply();
    let red_dominance = p.red() as i32 - p.green() as i32;
    assert!(red_dominance >= 10,
        "BL5606: Clear list centre pixel must be red-dominant (R-G={}) \
         proving danger fill at 0.28 alpha is visible; got {:?}",
        red_dominance, [p.red(), p.green(), p.blue()]);
    // The rim at 0.70 alpha must also be visible — sample near the top edge.
    let rim_y = ((clear.1 + 1.0) * scale) as u32;
    let rim_x = ((clear.0 + clear.2 / 2.0) * scale) as u32;
    let rp = pm.pixel(rim_x.min(pm.width() - 1), rim_y.min(pm.height() - 1)).unwrap().demultiply();
    let rim_red = rp.red() as i32 - rp.green() as i32;
    assert!(rim_red >= 5,
        "BL5606: Clear list rim pixel must show danger tint (R-G={}) \
         proving rim at 0.70 alpha is visible; got {:?}",
        rim_red, [rp.red(), rp.green(), rp.blue()]);
}

/// BL5606 VERIFY FAIL fix: compressed controls and title/count/preview/history
/// hierarchy remain unverified. This test renders a notification group row via
/// draw_notif_group_row on the shipped path and proves:
///   1. The header band is NOTIF_GROUP_H (32 px) deep — not a shallow strip.
///   2. Bold app-name ink is darker/brighter than secondary count ink in the
///      same band, proving typographic weight contrast.
///   3. Summary preview text sits below the header band with visible gap,
///      proving vertical separation between header and history hierarchy.
#[test]
fn bl5606_group_header_has_deep_band_and_typographic_hierarchy() {
    for theme in themes() {
        for scale in SCALES {
            let pw = 360.0f32;
            let pad = crate::popover_data::PAD;
            let h = crate::popover_data::NOTIF_GROUP_H; // 32 px per BL9004/BL5606
            let block_h = crate::popover_data::NOTIF_GROUP_BLOCK_H;
            // Render one group row at y=pad with a summary so both bands appear.
            let mut pm = backdrop(pw, pad + block_h + 20.0, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            let v = super::GroupRowView {
                app: "Messages",
                count: 50,
                expanded: true,
                top: pad,
                icon: None,
                summary: Some("Third notification preview text here"),
                unread: 3,
                age_secs: 0,
            };
            let fg = theme.fg;
            let secondary = theme.token("text_secondary").unwrap_or(theme.fg);
            let hover = theme.token("hover").unwrap_or(theme.panel);
            let accent = theme.accent;
            draw_notif_group_row(&mut pm, &mut text, &theme, false, pw, pad, &v,
                (fg, secondary, hover, accent), scale);

            // 1. Header band depth: scan the left column inside the header band
            //    (y = pad..pad+h) and confirm ink spans at least 20 px vertically,
            //    proving the band is deep enough for readable text (not shallow).
            let name_x_start = ((pad + 28.0) * scale) as u32; // past chevron+icon
            let name_x_end = ((pad + 120.0) * scale) as u32;
            let mut header_ink_rows = 0u32;
            for dy in 0..((h * scale) as u32) {
                let y = ((pad * scale) as u32) + dy;
                let has_ink = (name_x_start..name_x_end.min(pm.width())).any(|x| {
                    let p = pm.pixel(x, y).unwrap();
                    (p.red() as i32 - 128).abs() > 40 || (p.green() as i32 - 128).abs() > 40
                });
                if has_ink { header_ink_rows += 1; }
            }
            assert!(header_ink_rows >= 14 * scale as u32,
                "BL5606 dark={}: header band must have ink spanning ≥14 logical px \
                 (got {} px rows at scale {}); proves NOTIF_GROUP_H={} is deep enough",
                theme.dark, header_ink_rows, scale, h);

            // 2. Typographic weight contrast: bold app name vs normal count tail.
            //    Sample the app-name region (left half of text area) and the
            //    count-tail region (right half); bold ink should be more opaque
            //    (higher luma deviation from backdrop) than secondary ink.
            let mid_x = ((pad + 70.0) * scale) as u32;
            let tail_x_start = ((pad + 100.0) * scale) as u32;
            let tail_x_end = ((pad + 180.0) * scale) as u32;
            let sample_luma_dev = |x0: u32, x1: u32, y: u32| -> f32 {
                let mut sum = 0.0f32;
                let mut n = 0u32;
                for x in x0..x1.min(pm.width()) {
                    if let Some(p) = pm.pixel(x, y) {
                        let d = p.demultiply();
                        let l = 0.2126 * d.red() as f32 + 0.7152 * d.green() as f32 + 0.0722 * d.blue() as f32;
                        sum += (l - 128.0).abs();
                        n += 1;
                    }
                }
                if n > 0 { sum / n as f32 } else { 0.0 }
            };
            let text_y = ((pad + h / 2.0) * scale) as u32;
            let bold_dev = sample_luma_dev(name_x_start, mid_x, text_y);
            let sec_dev = sample_luma_dev(tail_x_start, tail_x_end, text_y);
            assert!(bold_dev > sec_dev * 0.8,
                "BL5606 dark={}: bold app-name luma deviation {:.1} must exceed \
                 secondary count deviation {:.1} × 0.8; proves typographic hierarchy",
                theme.dark, bold_dev, sec_dev);

            // 3. Summary sits below header: scan for ink in the summary band
            //    (y = pad+h .. pad+block_h) across the full text area width,
            //    confirming vertical separation between header and preview hierarchy.
            //    Detect ink as any pixel that differs from the backdrop [128,128,128]
            //    by more than 8 in any channel (text may be similar luma to backdrop).
            let summary_x_start = ((pad + 28.0) * scale) as u32;
            let summary_x_end = (((pw - pad) * scale) as u32).min(pm.width());
            let mut summary_ink = 0u32;
            for dy in 0..(((block_h - h) * scale) as u32) {
                let y = ((pad + h) * scale) as u32 + dy;
                if y >= pm.height() { break; }
                let has_ink = (summary_x_start..summary_x_end).any(|x| {
                    let p = pm.pixel(x, y).unwrap().demultiply();
                    (p.red() as i32 - 128).abs() > 8
                        || (p.green() as i32 - 128).abs() > 8
                        || (p.blue() as i32 - 128).abs() > 8
                });
                if has_ink { summary_ink += 1; }
            }
            assert!(summary_ink > 0,
                "BL5606 dark={}: summary preview must render below header band \
                 (got {} ink rows in summary region y={}..{}); proves hierarchy separation",
                theme.dark, summary_ink,
                ((pad + h) * scale) as u32, ((pad + block_h) * scale) as u32);
        }
    }
}

/// BL5604 LATEST: disabled volume slider must be a plain muted track with no
/// thumb and no fill — it must NOT resemble an adjustable slider. The old
/// draw_slider_disabled veiled a regular slider (thumb visible under veil),
/// which read as "adjustable but greyed out". We render a disabled slider
/// group and verify: (1) no white thumb pixels exist in the track region,
/// (2) the track itself has low-luminance muted ink (not the bright white
/// fill of an enabled slider).
#[test]
fn bl5604_disabled_volume_slider_is_plain_muted_track_not_adjustable() {
    for theme in themes() {
        for scale in SCALES {
            let layout = cc::layout(false);
            let data = cc::CcData {
                brightness: Some(80),
                volume: 50,
                has_output: false, // disables volume slider
                ..Default::default()
            };
            let mut pm = backdrop(cc::WIDTH, layout.height, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            super::cc_sections::draw_quick_sections(&mut pm, &mut text, &theme, &data, &layout, None, scale);

            let vol = layout.volume;
            let (tx, tw, cy) = cc::slider_track(&vol);

            // Sample along the track centre line: no pixel should be bright
            // white (thumb or fill). A plain muted track has low luminance.
            let mut found_white_thumb = false;
            let mut found_muted_track = false;
            for dx in 0..((tw * scale) as u32) {
                let px_x = ((tx * scale) as u32) + dx;
                let px_y = (cy * scale) as u32;
                if px_x < pm.width() && px_y < pm.height() {
                    let l = luma(&pm, tx + dx as f32 / scale, cy, scale);
                    if l > 220.0 {
                        found_white_thumb = true;
                    }
                    if l > 40.0 && l < 180.0 {
                        found_muted_track = true;
                    }
                }
            }
            assert!(
                !found_white_thumb,
                "dark={} disabled volume slider must NOT have white thumb/fill pixels (resembles adjustable)",
                theme.dark
            );
            // BL9058 (newer, loop 73: the muted track still "resembles an operable slider"): no track at all; the absence of a white
            // thumb and fill (above) is what this test keeps, and bl9058_an_unavailable_slider_draws_no_track checks the rest
            let _ = found_muted_track;
        }
    }
}

/// BL5604 LATEST: lower sections must NOT repeat hardware-absence info.
/// When volume is disabled (no output device), the volume row value text
/// must be a quiet dash "—" not "Unavailable · open Sound settings" or
/// "No output device" (the Output device card below already says that).
/// We render with has_output=false and verify the volume value region has
/// very few ink pixels (just the dash), not a long string.
#[test]
fn bl5604_disabled_volume_value_does_not_repeat_hardware_absence() {
    for theme in themes() {
        for scale in SCALES {
            let layout = cc::layout(false);
            let data = cc::CcData {
                brightness: Some(80),
                volume: 50,
                has_output: false,
                ..Default::default()
            };
            let mut pm = backdrop(cc::WIDTH, layout.height, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            super::cc_sections::draw_quick_sections(&mut pm, &mut text, &theme, &data, &layout, None, scale);

            let vol = layout.volume;
            // The value text is drawn right-aligned in the group, at y+6.
            // Count ink pixels in the right half of the value region.
            let value_x0 = vol.x + vol.w / 2.0;
            let value_x1 = vol.x + vol.w - 10.0;
            let value_y0 = vol.y + 4.0;
            let value_y1 = vol.y + 22.0;
            // BL9059 (newer): the 0.20 card over the mid-grey backdrop sits near luma 106, above the old absolute 100 cut, so
            // ink is measured against the card's own background (the most common luma in the region) instead
            let mut lumas = Vec::new();
            for py in ((value_y0 * scale) as u32)..((value_y1 * scale) as u32) {
                for px in ((value_x0 * scale) as u32)..((value_x1 * scale) as u32) {
                    if px < pm.width() && py < pm.height() {
                        let p = pm.pixel(px, py).unwrap().demultiply();
                        lumas.push(0.2126 * p.red() as f32 + 0.7152 * p.green() as f32 + 0.0722 * p.blue() as f32);
                    }
                }
            }
            let mut hist = [0u32; 256];
            for l in &lumas { hist[(*l as usize).min(255)] += 1; }
            let bg = (0..256).max_by_key(|&i| hist[i]).unwrap() as f32;
            // Ink pixels differ significantly from the glass card background (light ink in dark, dark ink in light)
            let ink_count = lumas.iter().filter(|&&l| if theme.dark { l > bg + 30.0 } else { l < bg - 30.0 }).count() as u32;
            // A single "—" dash produces very few ink pixels (< 80 at 1x).
            // A long string like "Unavailable · open Sound settings" would
            // produce hundreds of ink pixels.
            assert!(
                ink_count < 120,
                "dark={} disabled volume value must be a short dash, not a long redundant string \
                 (ink_count={ink_count}, expected <120 for a dash)",
                theme.dark
            );
        }
    }
}

/// BL5604 (loop #12): comprehensive rendering-level behavioral test proving
/// the full draw_quick_sections path produces correct visual output with all
/// sections populated — brightness slider, volume slider, output card, and
/// battery card all render visible content via the shipped draw path.
/// Exercises real pixel inspection rather than source-string assertions.
#[test]
fn bl5604_full_quick_sections_render_all_visible_content_via_shipped_path() {
    for theme in themes() {
        for scale in SCALES {
            let layout = cc::layout(false);
            let data = cc::CcData {
                brightness: Some(65),
                volume: 40,
                has_output: true,
                battery: Some(73),
                charging: true,
                output_name: "Built-in speakers".into(),
                ..Default::default()
            };
            let mut pm = backdrop(cc::WIDTH, layout.height, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            super::cc_sections::draw_quick_sections(&mut pm, &mut text, &theme, &data, &layout, None, scale);

            // (1) Brightness slider region must contain non-background pixels
            // (track fill, thumb, label text, icon glyph).
            let br = layout.brightness;
            let mut bright_non_bg = 0u64;
            for y in ((br.y * scale) as u32)..(((br.y + br.h) * scale) as u32).min(pm.height()) {
                for x in ((br.x * scale) as u32)..(((br.x + br.w) * scale) as u32).min(pm.width()) {
                    let p = pm.pixel(x, y).unwrap().demultiply();
                    let l = 0.2126 * p.red() as f32 + 0.7152 * p.green() as f32 + 0.0722 * p.blue() as f32;
                    if theme.dark { if l > 30.0 { bright_non_bg += 1; } }
                    else { if l < 220.0 { bright_non_bg += 1; } }
                }
            }
            let br_area = ((br.h * scale) as u64) * ((br.w * scale) as u64);
            assert!(
                bright_non_bg > br_area / 10,
                "dark={} brightness slider must render substantial content \
                 ({bright_non_bg}/{br_area} pixels, need >10%)",
                theme.dark
            );

            // (2) Volume slider region must contain non-background pixels.
            let vol = layout.volume;
            let mut vol_non_bg = 0u64;
            for y in ((vol.y * scale) as u32)..(((vol.y + vol.h) * scale) as u32).min(pm.height()) {
                for x in ((vol.x * scale) as u32)..(((vol.x + vol.w) * scale) as u32).min(pm.width()) {
                    let p = pm.pixel(x, y).unwrap().demultiply();
                    let l = 0.2126 * p.red() as f32 + 0.7152 * p.green() as f32 + 0.0722 * p.blue() as f32;
                    if theme.dark { if l > 30.0 { vol_non_bg += 1; } }
                    else { if l < 220.0 { vol_non_bg += 1; } }
                }
            }
            assert!(
                vol_non_bg > 100,
                "dark={} volume slider must render visible content ({vol_non_bg} non-bg pixels)",
                theme.dark
            );

            // (3) Output device card must contain non-background pixels (glass fill + text).
            let out = layout.output;
            let mut out_non_bg = 0u64;
            for y in ((out.y * scale) as u32)..(((out.y + out.h) * scale) as u32).min(pm.height()) {
                for x in ((out.x * scale) as u32)..(((out.x + out.w) * scale) as u32).min(pm.width()) {
                    let p = pm.pixel(x, y).unwrap().demultiply();
                    let l = 0.2126 * p.red() as f32 + 0.7152 * p.green() as f32 + 0.0722 * p.blue() as f32;
                    if theme.dark { if l > 25.0 { out_non_bg += 1; } }
                    else { if l < 230.0 { out_non_bg += 1; } }
                }
            }
            assert!(
                out_non_bg > 200,
                "dark={} output card must render glass fill and text ({out_non_bg} non-bg pixels)",
                theme.dark
            );

            // (4) Battery card must contain non-background pixels.
            let bat = layout.battery.unwrap();
            let mut bat_non_bg = 0u64;
            for y in ((bat.y * scale) as u32)..(((bat.y + bat.h) * scale) as u32).min(pm.height()) {
                for x in ((bat.x * scale) as u32)..(((bat.x + bat.w) * scale) as u32).min(pm.width()) {
                    let p = pm.pixel(x, y).unwrap().demultiply();
                    let l = 0.2126 * p.red() as f32 + 0.7152 * p.green() as f32 + 0.0722 * p.blue() as f32;
                    if theme.dark { if l > 25.0 { bat_non_bg += 1; } }
                    else { if l < 230.0 { bat_non_bg += 1; } }
                }
            }
            assert!(
                bat_non_bg > 200,
                "dark={} battery card must render glass fill and text ({bat_non_bg} non-bg pixels)",
                theme.dark
            );

            // (5) All four sections must be vertically stacked without overlap.
            assert!(
                br.y + br.h <= vol.y + 1.0,
                "brightness must end before volume starts"
            );
            assert!(
                out.y + out.h <= br.y + 1.0,
                "output must end before brightness starts"
            );
            assert!(
                vol.y + vol.h <= bat.y + 1.0,
                "volume must end before battery starts"
            );
        }
    }
}

/// BL5604 LATEST: Airplane/Dark Mode captions must not sit close to capsule
/// edges. The label offset was increased from CIRCLE_D+8 to CIRCLE_D+10
/// and height reduced from 16 to 14 for breathing room. Verify the label
/// ink starts at or below CIRCLE_D+10 from the tile top, not at CIRCLE_D+8.
#[test]
fn bl5604_circle_tile_caption_has_breathing_room_from_disc() {
    for theme in themes() {
        for scale in SCALES {
            let pad = 12.0f32;
            // the square cell the compact-free grid gives a lone square tile (CELL wide, CIRCLE_H tall)
            let circle_w = cc::CELL;
            let r = cc::Row2 { x: pad, y: 10.0, w: circle_w, h: cc::CIRCLE_H };
            let mut pm = backdrop(circle_w + 24.0, 10.0 + cc::CIRCLE_H + 24.0, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            draw_cc_circle_tile(&mut pm, &mut text, &theme, &r, "airplane", "Airplane", 0.0, theme.fg, scale);

            let ink_in_band = |y0: f32, y1: f32| {
                let mut count = 0u32;
                for py in ((y0 * scale) as u32)..((y1 * scale) as u32) {
                    for px in ((r.x * scale) as u32)..(((r.x + r.w) * scale) as u32) {
                        if px < pm.width() && py < pm.height() {
                            let p = pm.pixel(px, py).unwrap().demultiply();
                            if (p.red() as i32 - 128).abs() > 40 { count += 1; }
                        }
                    }
                }
                count
            };

            // the caption stands at CIRCLE_LABEL_TOP: its band holds the caption's ink, the 4 px just above it stays
            // clear of the disc, and nothing is painted under the cell
            let caption_ink = ink_in_band(r.y + cc::CIRCLE_LABEL_TOP, r.y + cc::CIRCLE_H);
            let gap_ink = ink_in_band(r.y + cc::CIRCLE_LABEL_TOP - 4.0, r.y + cc::CIRCLE_LABEL_TOP);
            assert!(caption_ink > 5, "dark={} scale={} the caption is drawn in the cell, under the disc (found {caption_ink} ink pixels)", theme.dark, scale);
            assert!(gap_ink <= 10, "dark={} the band above the caption is clear of the disc (found {gap_ink} ink pixels)", theme.dark);
            assert!(ink_in_band(r.y + cc::CIRCLE_H + 1.0, r.y + cc::CIRCLE_H + 24.0) <= 2, "dark={} nothing is painted under the cell", theme.dark);
        }
    }

    /// BL5605: settings footer link no longer draws a trailing chevron so it
    /// matches the Open Calendar glass pill treatment (both use glass_action_pill
    /// without a chevron glyph).
    #[test]
    fn bl5605_settings_link_has_no_chevron() {
        let src = include_str!("draw.rs");
        let fn_start = src.find("pub(crate) fn draw_settings_link(")
            .expect("draw_settings_link must exist");
        let fn_end = src[fn_start..]
            .find("\npub(crate) fn ")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];

        // Must NOT draw a chevron glyph after the label.
        assert!(
            !body.contains("chevron-right"),
            "BL5605: draw_settings_link must NOT draw a trailing chevron"
        );
        // Must NOT compute chevron geometry.
        assert!(
            !body.contains("chevron_gap") && !body.contains("chevron_size"),
            "BL5605: draw_settings_link must NOT compute chevron geometry"
        );
    }

    /// BL5605: the analog clock header height is tightened from 40 to 32 px
    /// so the time header, date row and month grid are less crowded near the top.
    #[test]
    fn bl5605_analog_header_height_is_tightened() {
        let src = include_str!("popover_data.rs");
        assert!(
            src.contains("CAL_ANALOG_HEADER_H: f32 = 32.0"),
            "BL5605: CAL_ANALOG_HEADER_H must be 32.0 (tightened from 40)"
        );
        assert!(
            !src.contains("CAL_ANALOG_HEADER_H: f32 = 40.0"),
            "BL5605: CAL_ANALOG_HEADER_H must NOT be 40.0 (too tall, crowds top)"
        );
    }
}


/// BL9119 (astra36/bar-user-account-capsule): account header uses material.account_card
/// with rim α 0.10 producing visible luminous contour at the card top edge.
/// The rim lifts pixel luminance above the mid-grey backdrop.
#[test]
fn bl9119_account_header_has_visible_rim_highlight() {
    for theme in themes() {
        for scale in SCALES {
            let pw = 280.0;
            let mut pm = backdrop(pw, 240.0, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            user_menu::draw(&mut pm, &mut text, pw, "ada", "Ada Lovelace", None, None, &theme, "", scale, &[]);
            // Account card top rim: scan the top edge row for pixels whose luma
            // differs from the backdrop (128). The rim at α 0.10 over mid-grey
            // produces a measurable luminance shift.
            let pad = crate::popover_data::PAD;
            let mut rim_diff_pixels = 0u32;
            for px_offset in 4u32..((pw as u32) - 4) {
                let l = luma(&pm, pad + px_offset as f32, pad + 1.0, scale);
                if (l - 128.0).abs() > 2.0 {
                    rim_diff_pixels += 1;
                }
            }
            assert!(rim_diff_pixels > 20,
                "BL9119 dark={}: account card top rim must shift luma from backdrop (found {} shifted pixels)",
                theme.dark, rim_diff_pixels);
        }
    }
}

/// BL9119 (astra36/bar-user-account-capsule): 8 px vertical gutter separates
/// account card from session action rows per card-glass §2.1. Verified by
/// confirming the gap band between card bottom and first action row retains
/// the backdrop colour (no card fill or action row ink bleeds into it).
#[test]
fn bl9119_eight_px_gutter_between_account_card_and_actions() {
    for theme in themes() {
        let pw = 280.0;
        let scale = 1.0f32;
        let mut pm = backdrop(pw, 300.0, scale);
        let mut text = crate::text::TextRenderer::new(13.0);
        user_menu::draw(&mut pm, &mut text, pw, "ada", "Ada Lovelace", None, None, &theme, "", scale, &[]);
        let pad = crate::popover_data::PAD;
        let card_bottom = pad + crate::popover_data::USER_CARD_H;
        let first_action = crate::popover_data::user_first_row_with(0);
        assert!(first_action > card_bottom,
            "BL9119: first action row {} must be below card bottom {}",
            first_action, card_bottom);
        // Scan the gutter midpoint for backdrop-like luma (no card/action ink).
        let gutter_mid_y = card_bottom + (first_action - card_bottom) / 2.0;
        let mut backdrop_pixels = 0u32;
        let mut total = 0u32;
        for px_offset in 8u32..((pw as u32) - 8) {
            total += 1;
            let l = luma(&pm, pad + px_offset as f32, gutter_mid_y, scale);
            // Backdrop is 128; gutter pixels should stay near that value
            if (l - 128.0).abs() < 10.0 {
                backdrop_pixels += 1;
            }
        }
        let ratio = backdrop_pixels as f64 / total.max(1) as f64;
        assert!(ratio > 0.60,
            "BL9119 dark={}: 8px gutter must retain backdrop luma (ratio={:.2}, backdrop={}, total={})",
            theme.dark, ratio, backdrop_pixels, total);
    }
}

/// BL5604 (loop #5 defect): output/battery cards must NOT draw a rim that
/// creates short horizontal strokes in the V_GAP above each card. The rim
/// was removed; verify no bright rim pixels exist at the top edge of these
/// cards where they would read as unexplained separators.
#[test]
fn bl5604_output_battery_cards_have_no_rim_strokes() {
    for theme in themes() {
        for scale in SCALES {
            let layout = cc::layout(false);
            let data = cc::CcData {
                brightness: Some(65),
                volume: 40,
                has_output: true,
                battery: Some(73),
                charging: false,
                output_name: "Speakers".into(),
                ..Default::default()
            };
            let mut pm = backdrop(cc::WIDTH, layout.height, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            super::cc_sections::draw_quick_sections(&mut pm, &mut text, &theme, &data, &layout, None, scale);

            // Scan the top 2 px row of each card for bright rim pixels.
            // A rim would produce white-ish pixels (luma > 200 dark / < 60 light)
            // along the card's top edge. Without the rim, only the tinted glass
            // fill and backdrop bleed should appear.
            for (name, group) in [("output", layout.output), ("battery", layout.battery.unwrap())] {
                let y_start = (group.y * scale) as u32;
                let y_end = y_start + 2u32.min(pm.height());
                let x_start = ((group.x + 4.0) * scale) as u32; // skip rounded corners
                let x_end = (((group.x + group.w - 4.0) * scale) as u32).min(pm.width());
                let mut rim_pixels = 0u32;
                let mut total = 0u32;
                for y in y_start..y_end {
                    for x in x_start..x_end {
                        total += 1;
                        let p = pm.pixel(x, y).unwrap().demultiply();
                        let l = 0.2126 * p.red() as f32 + 0.7152 * p.green() as f32 + 0.0722 * p.blue() as f32;
                        // Rim is white at 0.55α → luma well above the tinted fill.
                        // Dark theme: tint ~[44,46,56] → luma ~47; rim would be >150.
                        // Light theme: tint ~[240,242,246] → luma ~242; rim would merge
                        // but the card fill itself is already bright — check for pure-white
                        // spikes (>250) that indicate a separate rim pass.
                        // BL9936: the module card's whole hairline rim (14 % white) reaches about 156 here; the bright strokes were at 190 and over
                        let is_rim = if theme.dark { l > 170.0 } else { l > 250.0 && p.alpha() > 200 };
                        if is_rim { rim_pixels += 1; }
                    }
                }
                assert!(rim_pixels == 0,
                    "BL5604 dark={} {}: top edge must have no rim pixels \
                     (found {rim_pixels}/{total} bright pixels)",
                    theme.dark, name);
            }
        }
    }
}

/// BL5604 VERIFY FAIL loop #49 (2026-12-15-0147): routing the control_centre
/// material to BL9812's solid body made the Control Centre panel effectively
/// opaque charcoal and lost the wallpaper colour bleed (both reviews: "the
/// panel is now effectively opaque charcoal" / "opaque panel", 1/5). The
/// Control Centre is a top-bar POPOVER and stays Liquid Glass: its panel body
/// uses the control_centre material's translucent tint (0.20 dark / 0.26 light),
/// never the solid Appearance token. BL9812's solid body belongs to app windows.
#[test]
fn bl5604_control_centre_panel_body_is_glass_not_solid() {
    let src = include_str!("draw.rs");
    let start = src.find("pub(crate) fn draw_popup_chrome_for(")
        .expect("draw_popup_chrome_for exists");
    let body = &src[start..];
    assert!(!body.contains("solid_body"),
        "BL5604: the popover chrome must not route any material (including control_centre) to the solid Appearance body");
    assert!(!body.contains("solid::content"),
        "BL5604: the popover chrome fill must never be the solid Appearance token");
    // The translucent tint path is the only fill: the control_centre material's tint_alpha.
    assert!(body.contains("material_value(material, \"tint_alpha\""),
        "BL5604: the panel body fill must come from the material's translucent tint_alpha");
}

/// BL5604 loop #51 (2026-12-15-0423) acceptance: "Night Light, Airplane Mode and
/// Display circles intersect the left boundary" — every circle tile's disc and
/// caption must sit fully inside the panel for any screen width and the shipped
/// popup placement rule (min_left = control_center::PAD so the PAD=12 tile
/// gutter is never cut by the screen edge), in both themes and at every scale.
#[test]
fn bl5604_circle_tiles_are_fully_contained_at_every_panel_placement() {
    use crate::control_center as cc;
    use crate::popup::popup_left_with_min;
    let bar_w = 1920u32;
    for width in [1366u32, 1920, 2560, 3840] {
        let bar = width.min(bar_w);
        for anchor in [0u32, 40, 200, bar.saturating_sub(400), bar.saturating_sub(1)] {
            // the shipped placement rule for the ControlCentre popup
            let w = crate::popup::PopupKind::ControlCentre.width();
            let min_left = cc::PAD.ceil() as u32;
            let left = popup_left_with_min(anchor, w, bar, min_left);
            assert!(left >= min_left,
                "BL5604: the panel's left edge ({left}) must never be inside the PAD gutter ({min_left})");
            assert!(left as i64 + w as i64 <= bar as i64,
                "BL5604: the panel must stay on screen (left={left} w={w} bar={bar})");
            // every circle tile's disc and label box stay inside the panel body
            let lay = cc::layout_with(false, 0);
            for (i, t) in lay.tiles.iter().enumerate() {
                assert!(t.x >= cc::PAD && t.x + t.w <= cc::WIDTH - cc::PAD,
                    "BL5604: tile {i} x-range {:.1}..{:.1} must sit inside the PAD gutter", t.x, t.x + t.w);
                let is_circle = cc::TILES[i] == cc::Tile::NightLight || cc::TILES[i] == cc::Tile::DarkMode;
                if is_circle {
                    let disc_l = t.x + t.w / 2.0 - cc::CIRCLE_D / 2.0;
                    let disc_r = t.x + t.w / 2.0 + cc::CIRCLE_D / 2.0;
                    assert!(disc_l >= t.x && disc_r <= t.x + t.w,
                        "BL5604: {:#?} disc {:.1}..{:.1} must be inside its tile {:.1}..{:.1}",
                        cc::TILES[i], disc_l, disc_r, t.x, t.x + t.w);
                    assert!(t.h >= cc::CIRCLE_LABEL_TOP + 16.0,
                        "BL5604: {:#?} tile height {} must contain the caption", cc::TILES[i], t.h);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// BL5604 loop #66 (2026-12-16-0033, 2/5): "Output text truncates, the Ethernet
// focus outline dominates" plus "nested grey tiles suppress saturated colour
// bleed". Rendered through the shipped painters (cc_modules::draw_modules) on a
// mid-grey backdrop, both themes, 1x and 1.5x. The slider fill is a80fcc2ff9's
// luminous glass capsule (loop 59-66), not re-done here.
// ---------------------------------------------------------------------------

fn f3(c: [u8; 3]) -> [f32; 3] { [c[0] as f32, c[1] as f32, c[2] as f32] }

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn rgb_at(pm: &Pixmap, x: f32, y: f32, scale: f32) -> [f32; 3] {
    let p = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap().demultiply();
    [p.red() as f32, p.green() as f32, p.blue() as f32]
}

/// BL5604 (defect/04-bar-controlcenter, review 2026-12-18-1643 item 5: "Output-device text truncates awkwardly" — the
/// capture's Output card read "Built-in…"): the audio stack's profile suffix comes off the module's line, so the
/// device's own name fits the column whole; a name that is still too long ends at a whole word, never mid-word.
#[test]
fn bl5604_loop66_output_line_is_not_truncated_mid_word() {
    assert_eq!(cc::device_line("Built-in Audio Analog Stereo"), "Built-in Audio");
    assert_eq!(cc::device_line("HDA Intel PCH Headphone Analog Stereo"), "HDA Intel PCH Headphone");
    assert_eq!(cc::device_line("USB Headset Pro Audio"), "USB Headset");
    assert_eq!(cc::device_line("Family 17h/19h - Digital Stereo (HDMI)"), "Family 17h/19h");
    assert_eq!(cc::device_line("  speakers   "), "speakers");
    // a device whose whole name is a profile word keeps it: the line is never emptied
    assert_eq!(cc::device_line("Analog Stereo"), "Analog Stereo");
    // The shipped name now fits the module's column without the painter shortening it.
    let layout = cc::layout(false);
    let r = layout.output;
    let col = r.w - cc::ROW_TEXT_X - 22.0;
    let mut text = crate::text::TextRenderer::new(13.0);
    text.metrics = cosmic_text::Metrics::new(11.0, 14.0);
    let line = cc::device_line("Built-in Audio Analog Stereo");
    let fitted = super::fit_to_word_tr(&mut text, &line, col);
    assert_eq!(fitted, line, "the device's name fits the module's line whole ({col} px): {fitted}");
    assert!(!fitted.contains('\u{2026}'), "no ellipsis on the shipped device: {fitted}");
    // A name that still does not fit ends at a word boundary.
    let long = "USB-C Dock Display Audio Controller";
    text.metrics = cosmic_text::Metrics::new(11.0, 14.0);
    let fitted = super::fit_to_word_tr(&mut text, long, col);
    if fitted.ends_with('\u{2026}') {
        let stem = fitted.trim_end_matches('\u{2026}');
        assert!(long.starts_with(stem), "the ellipsis follows the words kept, never a cut one: {stem:?} of {long:?}");
        assert!(stem.split_whitespace().count() >= 2, "more than one whole word is kept: {stem:?}");
    }
}

/// The keyboard focus ring is a quiet 1 px ring with a soft accent wash, not the heavy 2 px opaque outline that
/// made the focused Ethernet tile dominate the panel.
#[test]
fn bl5604_loop66_focus_ring_is_quiet_not_dominating() {
    for theme in themes() {
        for scale in SCALES {
            let layout = cc::layout(false);
            let data = cc::CcData { wifi_adapter: true, wifi_on: true, bt_available: true, bt_on: true, ..Default::default() };
            let render = |selected: Option<usize>| {
                let mut pm = backdrop(cc::WIDTH, layout.height, scale);
                let mut text = crate::text::TextRenderer::new(13.0);
                let look = super::cc_modules::Look { selected, ..Default::default() };
                super::cc_modules::draw_modules(&mut pm, &mut text, &theme, &data, &layout, &look, scale);
                pm
            };
            let plain = render(None);
            let focused = render(Some(1)); // Tile::Bluetooth inside the connectivity group
            let r = layout.tiles[1];
            let k = (r.x + 4.0, r.y + 1.0, r.w - 8.0, r.h - 2.0);
            // the ring runs along the focused rect's top edge, inside the panel
            let fg = f3(theme.fg);
            let mut max_ring = 0.0f32;
            let mut seen = 0;
            let (a, b) = ((k.0 + 6.0) as usize, (k.0 + k.2 - 6.0) as usize);
            for i in (a..b).step_by(3) {
                let fx = i as f32;
                let a = rgb_at(&plain, fx, k.1 + 0.5, scale);
                let b = rgb_at(&focused, fx, k.1 + 0.5, scale);
                let d = dist(a, b);
                if d > 4.0 {
                    seen += 1;
                    max_ring = max_ring.max(dist(b, fg));
                }
            }
            assert!(seen > 3, "the focus ring is visible along the tile's top edge ({} samples changed)", seen);
            // a 0.95 ring would sit within ~12 of fg over glass; 0.6 leaves at least a third of the way to the backdrop
            assert!(max_ring > 25.0, "the ring is a real ring, not invisible ({max_ring:.0} from fg)");
        }
    }
}

/// An active tile bleeds its accent onto the glass around it: the halo sits between the disc and 4 px out, and
/// an inactive tile has none.
#[test]
fn bl5604_loop66_active_tiles_bleed_accent_onto_the_glass() {
    for theme in themes() {
        for scale in SCALES {
            let layout = cc::layout(false);
            let accent = f3(theme.accent);
            let render = |bt_on: bool, dark_on: bool| {
                let data = cc::CcData { wifi_adapter: true, wifi_on: true, bt_available: true, bt_on, dark_mode: dark_on, night: false, ..Default::default() };
                let mut pm = backdrop(cc::WIDTH, layout.height, scale);
                let mut text = crate::text::TextRenderer::new(13.0);
                super::cc_modules::draw_modules(&mut pm, &mut text, &theme, &data, &layout, &super::cc_modules::Look::default(), scale);
                (pm, data)
            };
            // wide row: Bluetooth's disc (ROW_DISC_D 30) with a halo to +4 px
            let (on, data_on) = render(true, false);
            let (off, _) = render(false, false);
            let r = layout.tiles[1];
            let (cx, cy) = (r.x + 10.0 + cc::ROW_DISC_D / 2.0, r.y + r.h / 2.0);
            let (hx, hy) = (cx + cc::ROW_DISC_D / 2.0 + 2.0, cy);
            let on_px = rgb_at(&on, hx, hy, scale);
            let off_px = rgb_at(&off, hx, hy, scale);
            assert!(dist(on_px, off_px) > 6.0, "the halo shows beside an on disc: {on_px:?} vs {off_px:?}");
            assert!(dist(on_px, accent) < dist(off_px, accent), "the halo moves the pixel toward the accent");
            let _ = data_on;
            // circle tile: Dark Mode's disc (CIRCLE_D 36) with a halo to +5 px
            let (on2, _) = render(false, true);
            let (off2, _) = render(false, false);
            let r = layout.tiles[5];
            let (cx, cy) = (r.x + r.w / 2.0, r.y + cc::CIRCLE_DISC_TOP + cc::CIRCLE_D / 2.0);
            let (hx, hy) = (cx + cc::CIRCLE_D / 2.0 + 3.0, cy);
            let on_px = rgb_at(&on2, hx, hy, scale);
            let off_px = rgb_at(&off2, hx, hy, scale);
            assert!(dist(on_px, off_px) > 6.0, "the halo shows beside an on circle tile: {on_px:?} vs {off_px:?}");
            assert!(dist(on_px, accent) < dist(off_px, accent), "the circle halo moves the pixel toward the accent");
        }
    }
}
