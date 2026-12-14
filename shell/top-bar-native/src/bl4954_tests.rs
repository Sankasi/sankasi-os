//! BL4954: notification groups — the group header carries the unread count and the
//! per-app settings gear, both hit through the shipped click path.

use super::*;

#[test]
fn bl4954_group_header_shows_the_unread_count_in_accent() {
    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 2.0_f32;
    let pw = crate::popup::PopupKind::Notifications.width() as f32;
    let pad = crate::status_menu::PAD;
    let top = 8.0_f32;
    let paint = |unread: usize| {
        let mut pm = Pixmap::new((pw * scale) as u32, ((top + crate::popover_data::NOTIF_GROUP_H + 4.0) * scale) as u32).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
        let mut t = crate::text::TextRenderer::new(13.0);
        let v = GroupRowView { app: "Mail", count: 5, expanded: false, top, icon: None, summary: None, unread, age_secs: 0 };
        draw_notif_group_row(&mut pm, &mut t, &theme, false, pw, pad, &v, (theme.fg, theme.token("text_secondary").unwrap_or(theme.mut_), theme.hover, theme.accent), scale);
        pm
    };
    let base = paint(0);
    let with_new = paint(2);
    // the "· 2 new" tag paints ink the read-only header does not
    let diff = {
        let mut n = 0u32;
        for y in 0..base.height() { for x in 0..base.width() {
            let a = base.pixel(x, y).unwrap(); let b = with_new.pixel(x, y).unwrap();
            if (a.red() as i32 - b.red() as i32).abs() + (a.green() as i32 - b.green() as i32).abs() + (a.blue() as i32 - b.blue() as i32).abs() > 30 { n += 1; }
        }}
        n
    };
    assert!(diff > 10, "BL4954: the unread tag must paint ({} px differ)", diff);
}

#[test]
fn bl5039_no_inline_group_gear_the_overflow_stays_the_menu() {
    // the shipped click path: BL5039 removed the inline gear — the whole header
    // outside the overflow button is the group toggle again.
    let pw = crate::popup::PopupKind::Notifications.width() as f32;
    let rows = vec![
        crate::popover_data::NotifRow::Group { app: "Mail".into(), count: 4, top: 40.0, expanded: false },
    ];
    let (gx, gy, gw, gh) = crate::popover_data::notif_group_gear_rect(pw, 40.0);
    let click = crate::popover_data::notif_click(&rows, pw, gx + gw / 2.0, gy + gh / 2.0);
    assert_eq!(click, Some(crate::popover_data::NotifClick::ToggleGroup("Mail".into())), "BL5039: the old gear spot toggles the group (no inline gear)");
    let (ox, oy, ow, oh) = crate::popover_data::notif_group_overflow_rect(pw, 40.0);
    let click = crate::popover_data::notif_click(&rows, pw, ox + ow / 2.0, oy + oh / 2.0);
    assert_eq!(click, Some(crate::popover_data::NotifClick::OverflowGroup("Mail".into())), "BL5039: the overflow button stays the group menu");
    let click = crate::popover_data::notif_click(&rows, pw, crate::status_menu::PAD + 30.0, 40.0 + crate::popover_data::NOTIF_GROUP_H / 2.0);
    assert_eq!(click, Some(crate::popover_data::NotifClick::ToggleGroup("Mail".into())), "BL5039: the rest of the header still expands the group");
}

/// BL5039: the painted group header has no inline gear glyph next to the overflow button.
#[test]
fn bl5039_group_header_paints_no_gear_glyph() {
    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 2.0_f32;
    let pw = crate::popup::PopupKind::Notifications.width() as f32;
    let pad = crate::status_menu::PAD;
    let top = 8.0_f32;
    let mut pm = Pixmap::new((pw * scale) as u32, ((top + crate::popover_data::NOTIF_GROUP_H + 4.0) * scale) as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut t = crate::text::TextRenderer::new(13.0);
    let v = GroupRowView { app: "Mail", count: 5, expanded: false, top, icon: None, summary: None, unread: 0, age_secs: 0 };
    draw_notif_group_row(&mut pm, &mut t, &theme, false, pw, pad, &v, (theme.fg, theme.token("text_secondary").unwrap_or(theme.mut_), theme.hover, theme.accent), scale);
    let (gx, gy, gw, gh) = crate::popover_data::notif_group_gear_rect(pw, top);
    let cx = (((gx + gw / 2.0) * scale) as u32, ((gy + gh / 2.0) * scale) as u32);
    let p = pm.pixel(cx.0, cx.1).unwrap();
    let bg = [theme.panel[0], theme.panel[1], theme.panel[2]];
    let dist = (p.red() as i32 - bg[0] as i32).abs() + (p.green() as i32 - bg[1] as i32).abs() + (p.blue() as i32 - bg[2] as i32).abs();
    assert!(dist < 12, "BL5039: no glyph in the old gear slot (centre {} away from panel)", dist);
    let (ox, oy, ow, oh) = crate::popover_data::notif_group_overflow_rect(pw, top);
    let mut any_ink = false;
    for dy in -((4.0 * scale) as i32)..=((4.0 * scale) as i32) { for dx in -((6.0 * scale) as i32)..=((6.0 * scale) as i32) {
        let x = ((ox + ow / 2.0) * scale) as i32 + dx; let y = ((oy + oh / 2.0) * scale) as i32 + dy;
        if x >= 0 && y >= 0 && (x as u32) < pm.width() && (y as u32) < pm.height() {
            let q = pm.pixel(x as u32, y as u32).unwrap();
            let d2 = (q.red() as i32 - bg[0] as i32).abs() + (q.green() as i32 - bg[1] as i32).abs() + (q.blue() as i32 - bg[2] as i32).abs();
            if d2 > 30 { any_ink = true; }
        }
    }}
    assert!(any_ink, "BL5039: the overflow glyph still paints");
}

/// BL5039: capture the shipped group-header paint when SANKASI_DUMP_BL5039 is set
/// (before/after design-review captures are made with this same painter).
#[test]
fn bl5039_capture_group_header() {
    if let Ok(path) = std::env::var("SANKASI_DUMP_BL5039") {
        let theme = sankasi_ui::theme::Theme::dark();
        let scale = 2.0_f32;
        let pw = crate::popup::PopupKind::Notifications.width() as f32;
        let pad = crate::status_menu::PAD;
        let top = 8.0_f32;
        let mut pm = Pixmap::new((pw * scale) as u32, ((top + crate::popover_data::NOTIF_GROUP_H + 8.0) * scale) as u32).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
        let mut t = crate::text::TextRenderer::new(13.0);
        let v = GroupRowView { app: "Mail", count: 5, expanded: false, top, icon: None, summary: Some("Quarterly report is ready for review"), unread: 2, age_secs: 0 };
        draw_notif_group_row(&mut pm, &mut t, &theme, false, pw, pad, &v, (theme.fg, theme.token("text_secondary").unwrap_or(theme.mut_), theme.hover, theme.accent), scale);
        pm.save_png(&path).unwrap();
    }
}
