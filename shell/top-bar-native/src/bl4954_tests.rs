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
        let v = GroupRowView { app: "Mail", count: 5, expanded: false, top, icon: None, summary: None, unread };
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
fn bl4954_gear_inside_the_group_opens_the_apps_settings() {
    // the shipped click path: the gear rect beside the overflow button returns OpenSettings
    let pw = crate::popup::PopupKind::Notifications.width() as f32;
    let rows = vec![
        crate::popover_data::NotifRow::Group { app: "Mail".into(), count: 4, top: 40.0, expanded: false },
    ];
    let (gx, gy, gw, gh) = crate::popover_data::notif_group_gear_rect(pw, 40.0);
    let click = crate::popover_data::notif_click(&rows, pw, gx + gw / 2.0, gy + gh / 2.0);
    assert_eq!(click, Some(crate::popover_data::NotifClick::OpenSettings("Mail".into())), "BL4954: the gear inside the group opens that app's notification settings");
    // the overflow button still returns OverflowGroup (the BL4954 snooze toggle)
    let (ox, oy, ow, oh) = crate::popover_data::notif_group_overflow_rect(pw, 40.0);
    let click = crate::popover_data::notif_click(&rows, pw, ox + ow / 2.0, oy + oh / 2.0);
    assert_eq!(click, Some(crate::popover_data::NotifClick::OverflowGroup("Mail".into())), "BL4954: the overflow button stays the snooze toggle");
    // the header row outside both still toggles the group
    let click = crate::popover_data::notif_click(&rows, pw, crate::status_menu::PAD + 30.0, 40.0 + crate::popover_data::NOTIF_GROUP_H / 2.0);
    assert_eq!(click, Some(crate::popover_data::NotifClick::ToggleGroup("Mail".into())), "BL4954: the rest of the header still expands the group");
}
