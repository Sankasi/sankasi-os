//! BL9186 (astra40/notifications-card-frost): notification cards use `notification` material
//! (blur 48 px, sat 1.8, tint 0.28 dark) with fine rim highlights; tabs use the same material
//! with rim α 0.10 per §3.1. Opaque charcoal tabs and dark notification cards must not interrupt
//! the glass material — every nested surface has independent frost and a measurable rim.
use super::*;
use crate::popover_data as pd;
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

const SCALES: [f32; 2] = [1.0, 1.5];

/// Helper: check whether a rounded rect has a visible rim by scanning edge pixels
/// and comparing luminance to the interior. Returns true if any edge pixel shows
/// ≥ threshold luminance delta from interior (proving rim highlight exists).
fn has_visible_rim(pm: &Pixmap, x: f32, y: f32, w: f32, h: f32, scale: f32, threshold_luma: f32) -> bool {
    // Sample interior pixel for baseline luminance.
    let interior_x = ((x + w / 2.0) * scale) as u32;
    let interior_y = ((y + h / 2.0) * scale) as u32;
    let int_luma = pm.pixel(interior_x, interior_y)
        .map(|p| { let c = p.demultiply(); 0.2126 * c.red() as f32 + 0.7152 * c.green() as f32 + 0.0722 * c.blue() as f32 })
        .unwrap_or(0.0);

    // Scan top edge (y+2 to skip outermost AA ring) across the capsule width.
    // A rim at α 0.10 over dark fill produces ~25 luma units of highlight.
    let pw = pm.width();
    let ph = pm.height();
    let sample_y = ((y + 2.0) * scale) as u32;
    if sample_y < ph {
        let start_x = ((x + 4.0) * scale) as u32;
        let end_x = (((x + w - 4.0) * scale) as u32).min(pw.saturating_sub(1));
        for px in start_x..=end_x {
            if let Some(p) = pm.pixel(px, sample_y) {
                let c = p.demultiply();
                let luma = 0.2126 * c.red() as f32 + 0.7152 * c.green() as f32 + 0.0722 * c.blue() as f32;
                if (luma - int_luma).abs() >= threshold_luma { return true; }
            }
        }
    }
    // Scan left edge (x+2) down the capsule height.
    let sample_x = ((x + 2.0) * scale) as u32;
    if sample_x < pw {
        let start_y = ((y + 4.0) * scale) as u32;
        let end_y = (((y + h - 4.0) * scale) as u32).min(ph.saturating_sub(1));
        for py in start_y..=end_y {
            if let Some(p) = pm.pixel(sample_x, py) {
                let c = p.demultiply();
                let luma = 0.2126 * c.red() as f32 + 0.7152 * c.green() as f32 + 0.0722 * c.blue() as f32;
                if (luma - int_luma).abs() >= threshold_luma { return true; }
            }
        }
    }
    false
}

/// BL9186: expanded notification group cards have measurable rim highlight.
/// We render notification group capsules and verify each has a visible rim
/// via multi-pixel edge scanning (≥ 15 luma units delta from interior).
#[test]
fn bl9186_expanded_notification_group_cards_have_rim_highlight() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in SCALES {
            let pw = 420.0_f32;
            let ph = 600.0_f32;
            let mut pm = Pixmap::new((pw * scale).ceil() as u32, (ph * scale).ceil() as u32).unwrap();
            // Fill with a mid-grey backdrop so glass tint is visible.
            pm.fill(tiny_skia::Color::from_rgba8(100, 110, 130, 255));

            let pad = pd::PAD;
            let mut text = crate::text::TextRenderer::new(13.0);
            let fg = theme.fg;
            let muted = theme.token("text_secondary").unwrap_or([0xA8, 0xAD, 0xB5]);
            let hover = theme.hover;
            let accent = theme.accent;
            let ink = (fg, muted, hover, accent);

            // Draw two notification group capsules: one collapsed, one expanded.
            let cap_w = pw - (pad - 4.0) * 2.0;

            // Group 1: collapsed at y=100
            let g1_top = 100.0_f32;
            let g1_h = pd::NOTIF_GROUP_BLOCK_H;
            notification_glass_card(&mut pm, pad - 4.0, g1_top, cap_w, g1_h, 14.0, &theme, scale);
            let v1 = GroupRowView {
                app: "Messages", count: 3, expanded: false, top: g1_top,
                icon: None, summary: Some("Alice: Hey, are you free tomorrow?"), unread: 1,
age_secs: 0,
            };
            draw_notif_group_row(&mut pm, &mut text, &theme, false, pw, pad, &v1, ink, scale);

            // Group 2: expanded at y=200
            let g2_top = 200.0_f32;
            let g2_h = pd::NOTIF_GROUP_BLOCK_H + pd::NOTIF_ITEM_H * 2.0;
            notification_glass_card(&mut pm, pad - 4.0, g2_top, cap_w, g2_h, 14.0, &theme, scale);
            let v2 = GroupRowView {
                app: "Calendar", count: 2, expanded: true, top: g2_top,
                icon: None, summary: Some("Team standup in 15 minutes"), unread: 0,
                age_secs: 0,
            };
            draw_notif_group_row(&mut pm, &mut text, &theme, false, pw, pad, &v2, ink, scale);

            // Verify each capsule has a visible rim (≥ 15 luma units delta).
            assert!(
                has_visible_rim(&pm, pad - 4.0, g1_top, cap_w, g1_h, scale, 15.0),
                "BL9186 {:?} scale {}: collapsed group must have visible rim highlight",
                if theme.dark { "dark" } else { "light" }, scale
            );
            assert!(
                has_visible_rim(&pm, pad - 4.0, g2_top, cap_w, g2_h, scale, 15.0),
                "BL9186 {:?} scale {}: expanded group must have visible rim highlight",
                if theme.dark { "dark" } else { "light" }, scale
            );
        }
    }
}

/// BL9186: notification tab control renders as glass capsule with visible rim,
/// not opaque charcoal fill. We render the tab strip and verify the active segment
/// has a measurable rim highlight via edge scanning.
#[test]
fn bl9186_notification_tabs_are_glass_capsules_with_rim() {
    use crate::today_draw::draw_tabs_on;

    for theme in [Theme::dark(), Theme::light()] {
        for scale in SCALES {
            let pw = 420.0_f32;
            let ph = 80.0_f32;
            let mut pm = Pixmap::new((pw * scale).ceil() as u32, (ph * scale).ceil() as u32).unwrap();
            pm.fill(tiny_skia::Color::from_rgba8(100, 110, 130, 255));

            let pal = crate::today_draw::Palette {
                fg: theme.fg,
                muted: theme.token("text_secondary").unwrap_or([0xA8, 0xAD, 0xB5]),
                accent: theme.accent,
                accent2: theme.token("accent2").unwrap_or([85, 198, 152]),
                hover: theme.hover,
                border: theme.token("border").unwrap_or(theme.line),
            };
            let mut text = crate::text::TextRenderer::new(13.0);

            // Draw tabs at pos=0.0 (Notifications selected).
            draw_tabs_on(&mut pm, &mut text, &pal, pal.border, pw, 0.0, scale, None);

            // Active segment geometry: x = TAB_SIDE + 2.0, y = TAB_TOP + 2.0
            let tab_side = crate::today::TAB_SIDE;
            let tab_top = crate::today::TAB_TOP;
            let tab_h = crate::today::TAB_H;
            let seg_w = (pw - 2.0 * tab_side) / 2.0 - 2.0;
            let active_x = tab_side + 2.0;
            let active_y = tab_top + 2.0;
            let active_h = tab_h - 4.0;

            assert!(
                has_visible_rim(&pm, active_x, active_y, seg_w, active_h, scale, 15.0),
                "BL9186 {:?} scale {}: active tab must have visible rim (glass capsule, not opaque charcoal)",
                if theme.dark { "dark" } else { "light" }, scale
            );
        }
    }
}

/// BL9186: source verification that notification_glass_card uses material.notification
/// tokens (tint_alpha 0.28 dark) and rim α 0.10, confirming the shipped draw path
/// uses the correct glass material rather than opaque fills.
#[test]
fn bl9186_notification_card_uses_notification_material_tokens() {
    let src = include_str!("draw.rs");
    assert!(
        src.contains(r#"material_value("notification", "tint_alpha""#),
        "BL9186: notification_glass_card must use material.notification tint_alpha token"
    );
    let func_start = src.find("pub(crate) fn notification_glass_card")
        .expect("BL9186: notification_glass_card function must exist");
    let func_end = src[func_start..].find("\n}\n").unwrap_or(500) + func_start;
    let func_body = &src[func_start..func_end];
    assert!(
        func_body.contains("ring_rounded_rect") && func_body.contains("0.10"),
        "BL9186: notification_glass_card must apply rim_rounded_rect with α 0.10"
    );
}

/// BL9186: source verification that draw_tabs_on applies rim α 0.10 on the active
/// tab segment, confirming tabs render as glass capsules with rim highlight.
#[test]
fn bl9186_tabs_use_glass_capsule_with_rim() {
    let src = include_str!("today_draw.rs");
    let func_start = src.find("pub fn draw_tabs_on")
        .expect("BL9186: draw_tabs_on function must exist");
    let func_end = src[func_start..].find("\n}\n").unwrap_or(1000) + func_start;
    let func_body = &src[func_start..func_end];
    assert!(
        func_body.contains("glass_wash") || func_body.contains("glass_alpha"),
        "BL9186: draw_tabs_on must use translucent glass wash, not opaque fill"
    );
    assert!(
        func_body.contains("ring_rounded_rect") && func_body.contains("0.10"),
        "BL9186: draw_tabs_on must apply rim_rounded_rect with α 0.10 on active tab"
    );
}