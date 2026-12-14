//! BL9344 (astra48/notif-card-elevation): notification group cards are independent glass: each on its own e1 shadow, with its own
//! bright rim, 8 px of clear gutter between adjacent cards (card-glass.md 2.1) and no hairline across that gutter.

use super::*;
use crate::popover_data::{self as pd, NotifRow};
use tiny_skia::{Color, Pixmap};

const GREY: u8 = 128;

/// The group cards of a two-app layout as the popover paints them: (top, height), logical.
fn group_cards() -> Vec<(f32, f32)> {
    let apps: Vec<String> = ["Mail", "Mail", "Chat", "Chat"].iter().map(|s| s.to_string()).collect();
    let lay = pd::notif_layout(&apps);
    let bleed = pd::NOTIF_GROUP_CARD_BLEED;
    lay.rows
        .iter()
        .filter_map(|r| match r {
            NotifRow::Group { top, .. } => Some((*top - bleed, group_capsule_bottom(&lay.rows, *top) + bleed - (*top - bleed))),
            _ => None,
        })
        .collect()
}

fn lum(pm: &Pixmap, x: f32, y: f32, scale: f32) -> u8 {
    pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap().demultiply().green()
}

#[test]
fn bl9344_adjacent_group_cards_have_an_8px_gutter_their_own_rims_and_shadows() {
    let cards = group_cards();
    assert_eq!(cards.len(), 2, "two group cards");
    let ((t0, h0), (t1, _)) = (cards[0], cards[1]);
    let gutter = t1 - (t0 + h0);
    assert!((gutter - 8.0).abs() < 0.01, "BL9344: 8 px gutter between group cards, got {gutter}");
    let pw = 360.0_f32;
    let x = pd::PAD - 4.0;
    let w = pw - x * 2.0;
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let bottom = cards.iter().map(|(t, h)| t + h).fold(0.0, f32::max) + 40.0;
            let mut pm = Pixmap::new((pw * scale) as u32, (bottom * scale) as u32).unwrap();
            pm.fill(Color::from_rgba8(GREY, GREY, GREY, 255));
            for &(t, h) in &cards {
                notification_glass_card(&mut pm, x, t, w, h, 14.0, &theme, scale);
            }
            let cx = pw / 2.0;
            let tag = format!("dark={} {scale}x", theme.dark);
            // card 0's own e1 shadow falls into the gutter just under it
            let under0 = lum(&pm, cx, t0 + h0 + 1.5, scale);
            assert!(under0 + 3 <= GREY, "{tag}: card 0 casts its own shadow into the gutter ({under0})");
            // card 1 casts its own shadow below itself, onto the bare backdrop
            let (t_last, h_last) = cards[1];
            let under1 = lum(&pm, cx, t_last + h_last + 1.5, scale);
            assert!(under1 + 3 <= GREY, "{tag}: card 1 casts its own shadow ({under1})");
            // each card has its own bright top rim (the first rows of each card, mid-way along)
            for (i, &(t, _)) in cards.iter().enumerate() {
                let rim = (0..3).map(|d| lum(&pm, cx, t + d as f32 / scale.max(1.0), scale)).max().unwrap();
                let body = lum(&pm, cx, t + 8.0, scale);
                let a = (rim as f32 - body as f32) / (255.0 - body as f32);
                assert!(a >= 0.50, "{tag}: card {i} top rim reads {a:.2} of white over its body (want >= 0.50)");
            }
            // no hairline across the gutter: no row in it is brighter than the backdrop
            let brightest = (1..(gutter as u32 - 1)).map(|d| lum(&pm, cx, t0 + h0 + d as f32, scale)).max().unwrap();
            assert!(brightest <= GREY, "{tag}: nothing bright across the gutter ({brightest})");
        }
    }
}

#[test]
fn bl9344_group_card_tint_and_rim_come_from_the_notification_material() {
    let src = include_str!("draw.rs");
    let f = src.find("pub(crate) fn notification_glass_card(").unwrap();
    let body = &src[f..f + src[f..].find("\n}\n").unwrap()];
    assert!(body.contains("material_value(\"notification\", \"tint_alpha\""));
    assert!(body.contains("material_value(\"notification\", \"rim_light\""));
    assert!(body.contains("draw_e1_shadow("));
    for dark in [true, false] {
        let rim = material_value("notification", "rim_light", dark, 0.0);
        assert!(rim >= 0.50, "BL9344: notification rim_light {rim} (dark={dark}) >= 0.50");
    }
    assert!((material_value("notification", "tint_alpha", true, 0.0) - 0.25).abs() < 1e-6);
    assert!((material_value("notification", "tint_alpha", false, 0.0) - 0.28).abs() < 1e-6);
}
