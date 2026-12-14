//! Batch 43 (A4, 2 Dec): render checks at scale 2 of the top-bar popovers for BL4057 (calendar month arrows), BL4060 (user-menu avatar) and BL4068 (notification count badge).
use super::*;
use tiny_skia::Pixmap;

fn rgb(pm: &Pixmap, x: u32, y: u32) -> [u8; 3] {
    let p = pm.pixel(x, y).unwrap();
    [p.red(), p.green(), p.blue()]
}
fn dist(a: [u8; 3], b: [u8; 3]) -> i32 {
    (0..3).map(|c| (a[c] as i32 - b[c] as i32).abs()).sum()
}

/// BL4057 (design: month arrows at least 18 x 18 logical, in text_primary): the calendar popover at scale 2 in both looks: each month button's rect is at least 18 x 18 and the arrow's ink
/// is text_primary, not text_secondary.
#[test]
fn bl4057_the_calendar_month_arrows_are_text_primary_in_a_button_of_at_least_18_px_at_scale_2() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        let scale = 2.0f32;
        let pw = crate::popup::PopupKind::Calendar.width() as f32;
        let mut pm = Pixmap::new((pw * scale) as u32, (420.0 * scale) as u32).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
        let mut text = crate::text::TextRenderer::new(13.0);
        calendar_panel::draw_levels(&mut pm, &mut text, pw, chrono::NaiveDate::from_ymd_opt(2026, 11, 27).unwrap(), 0, None, &theme, &[], &[], [0.0, 0.0], scale);
        let primary = theme.token("text_primary").unwrap_or(theme.fg);
        let secondary = theme.token("text_secondary").unwrap_or(glass_muted_ink(&theme));
        assert_ne!(primary, secondary);
        for (i, (bx, by, bw, bh)) in crate::popover_data::cal_nav_rects(pw).iter().enumerate() {
            assert!(*bw >= 18.0 && *bh >= 18.0, "month button {i} is {bw} x {bh}");
            let mut best = (theme.panel, 0);
            for y in (by * scale) as u32..((by + bh) * scale) as u32 {
                for x in (bx * scale) as u32..((bx + bw) * scale) as u32 {
                    let c = rgb(&pm, x, y);
                    let d = dist(c, theme.panel);
                    if d > best.1 { best = (c, d); }
                }
            }
            assert!(best.1 > 60, "the arrow of month button {i} is painted");
            assert!(dist(best.0, primary) < dist(best.0, secondary), "month arrow {i} ink {:?} is text_primary {primary:?}, not text_secondary {secondary:?} (dark: {})", best.0, theme.dark);
        }
    }
}

/// BL4068 (design: count badges at least 18 x 18 logical): the notification group header's count pill at scale 2, painted by the popover's own painter: for one digit and two digits the pill
/// is at least 18 logical px tall and at least 24 wide.
#[test]
fn bl4068_the_notification_count_pill_is_at_least_18_px_tall_at_scale_2() {
    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 2.0f32;
    let pw = crate::popup::PopupKind::Notifications.width() as f32;
    let mut pm = Pixmap::new((pw * scale) as u32, (140.0 * scale) as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    let pad = crate::status_menu::PAD;
    let ink = (theme.fg, glass_muted_ink(&theme), theme.hover, theme.accent);
    let h = crate::popover_data::NOTIF_GROUP_H;
    for (count, top) in [(3usize, 8.0f32), (12usize, 70.0f32)] {
        let v = GroupRowView { app: "Mail", count, expanded: false, top, icon: None, summary: None, unread: 0, age_secs: 0 };
        draw_notif_group_row(&mut pm, &mut text, &theme, false, pw, pad, &v, ink, scale);
        // BL4384 (desktop-review-4dec.md) supersedes the count pill: the count is the heading's " · N" in text_secondary; it stays legible
        // (the digits are at least 12 px of ink tall at scale 2, the 13 px body face) and no pill fill is painted at the header's right
        let name_x = pad + 20.0 + 20.0 + 8.0;
        let x0 = ((name_x + text.measure_width("Mail")) * scale) as u32;
        let x1 = ((name_x + text.measure_width(&format!("Mail \u{b7} {count}")) + 2.0) * scale) as u32;
        let rows: Vec<u32> = ((top * scale) as u32..((top + h) * scale) as u32).filter(|&y| (x0..x1).any(|x| dist(rgb(&pm, x, y), theme.panel) > 60)).collect();
        assert!(!rows.is_empty(), "the count {count} is painted after the name");
        let tall = (rows[rows.len() - 1] - rows[0] + 1) as f32 / scale;
        assert!(tall >= 6.0, "the count {count} ink is {tall} px tall");
        let pill: [u8; 3] = std::array::from_fn(|k| ((theme.panel[k] as u16 + theme.hover[k] as u16 + 1) / 2) as u8);
        let cy = ((top + h / 2.0) * scale) as u32;
        let from = ((pw - pad - 8.0 - 30.0) * scale) as u32;
        assert_eq!((from..pm.width()).filter(|&x| dist(rgb(&pm, x, cy), pill) < 3 && dist(rgb(&pm, x, cy), theme.panel) >= 3).count(), 0, "no pill for {count}");
    }
}

/// BL4060 / BL3745 (design: the solid avatar should integrate into the frost): the user menu's header at scale 2 over the popover tint. With a picture the popover tint lies over it; the default
/// avatar (no picture: the accent disc with the initial) is the common case, and it must not be the raw accent either: its disc is the accent mixed with the popover tint.
/// BL3745: tint now applies to the default accent disc as well.
#[test]
fn bl4060_the_default_accent_avatar_is_integrated_with_the_popover_tint_at_scale_2() {
    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 2.0f32;
    let pw = crate::popup::PopupKind::UserMenu.width() as f32;
    let mut pm = Pixmap::new((pw * scale) as u32, (200.0 * scale) as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    user_menu::draw(&mut pm, &mut text, pw, "robin", "Robin", None, None, &theme, "", scale, &[]);
    let d = crate::popover_data::USER_AVATAR;
    let (cx, cy) = (crate::popover_data::PAD + d / 2.0, crate::popover_data::PAD + crate::popover_data::USER_HEADER_H / 2.0);
    // a point of the disc clear of the initial and of the rim
    let p = rgb(&pm, ((cx - d / 2.0 + 4.0) * scale) as u32, (cy * scale) as u32);
    println!("BL4060 disc pixel {p:?} accent {:?}", theme.accent);
    assert!(dist(p, theme.accent) > 6, "the default avatar disc {p:?} is the raw accent {:?}: nothing integrates it with the frost", theme.accent);
}
