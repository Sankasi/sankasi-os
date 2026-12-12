//! BL1829: the notification centre groups by app: a header with the count and Clear group; an open group shows its newest three.
use crate::popover_data::*;

/// The apps of the daemon's list, newest first: six notifications from two apps, Mail 4 and Chat 2 (interleaved).
fn six() -> Vec<String> {
    ["Mail", "Chat", "Mail", "Mail", "Chat", "Mail"].iter().map(|s| s.to_string()).collect()
}

fn groups(l: &NotifLayout) -> Vec<(String, usize, bool)> {
    l.rows.iter().filter_map(|r| match r { NotifRow::Group { app, count, expanded, .. } => Some((app.clone(), *count, *expanded)), _ => None }).collect()
}

fn items(l: &NotifLayout) -> Vec<usize> {
    l.rows.iter().filter_map(|r| match r { NotifRow::Item { index, .. } => Some(*index), _ => None }).collect()
}

#[test]
fn bl1829_two_group_headers_with_counts_4_and_2_start_closed() {
    let a = six();
    let lay = notif_scroll_layout_x(&a, NOTIF_MAX_H, 0.0, Some(&[]));
    assert_eq!(groups(&lay), vec![("Mail".to_string(), 4, false), ("Chat".to_string(), 2, false)]);
    assert!(items(&lay).is_empty(), "closed groups list no notifications");
}

#[test]
fn bl1829_an_open_group_shows_its_newest_three_in_order() {
    let a = six();
    let lay = notif_scroll_layout_x(&a, NOTIF_MAX_H, 0.0, Some(&["Mail".to_string()]));
    assert_eq!(groups(&lay), vec![("Mail".to_string(), 4, true), ("Chat".to_string(), 2, false)], "the count is all four, three are shown");
    assert_eq!(items(&lay), vec![0, 2, 3], "the newest three of Mail, newest first (the fourth, index 5, is left out)");
    // BL9004: deeper bands (group 32, item 56) fill the 560 px viewport sooner, so the two open groups are laid out in a taller one
    let lay = notif_scroll_layout_x(&a, NOTIF_MAX_H * 2.0, 0.0, Some(&["Mail".to_string(), "Chat".to_string()]));
    assert_eq!(items(&lay), vec![0, 2, 3, 1, 4]);
}

#[test]
fn bl1829_clicks_open_a_group_clear_only_that_group_and_dismiss_an_item() {
    let a = six();
    let w = crate::popup::PopupKind::Notifications.width() as f32;
    let open = vec!["Mail".to_string()];
    let lay = notif_scroll_layout_x(&a, NOTIF_MAX_H, 0.0, Some(&open));
    let tops: Vec<(String, f32)> = lay.rows.iter().filter_map(|r| match r { NotifRow::Group { app, top, .. } => Some((app.clone(), *top)), _ => None }).collect();
    let (mail_top, chat_top) = (tops[0].1, tops[1].1);
    // the header (not the button) toggles that group
    assert_eq!(notif_click(&lay.rows, w, 40.0, mail_top + 10.0), Some(NotifClick::ToggleGroup("Mail".into())));
    assert_eq!(notif_click(&lay.rows, w, 40.0, chat_top + 10.0), Some(NotifClick::ToggleGroup("Chat".into())));
    // BL3987: the inline Clear group button is the group's overflow menu now: every painted pixel of it opens that app's menu, and nothing else does
    for (app, top) in &tops {
        let (x, y, bw, bh) = notif_group_overflow_rect(w, *top);
        for dy in 0..bh as u32 {
            for dx in 0..bw as u32 {
                assert_eq!(notif_click(&lay.rows, w, x + dx as f32 + 0.5, y + dy as f32 + 0.5), Some(NotifClick::OverflowGroup(app.clone())), "{app} at {dx},{dy}");
            }
        }
    }
    // an item's dismiss button still dismisses that notification
    let first = lay.rows.iter().find_map(|r| match r { NotifRow::Item { index, top } => Some((*index, *top)), _ => None }).unwrap();
    assert_eq!(notif_click(&lay.rows, w, w - PAD - 10.0, first.1 + 20.0), Some(NotifClick::Dismiss(first.0)));
    // the overflow button sits clear of the count pill and the dismiss column
    let (cx, _, cw, _) = notif_group_overflow_rect(w, 0.0);
    assert!(cx > 40.0 && cx + cw < w - PAD - 8.0 - NOTIF_COUNT_PILL_W);
}

#[test]
fn bl1829_the_older_layout_still_lists_every_notification() {
    // BL4384: two-line group previews and the always-reserved History footer make the list taller than NOTIF_MAX_H; this test is about the
    // rows' order and shifts, not the cap, so the whole list is laid out in a tall viewport
    const TALL: f32 = 4000.0;
    let lay = notif_scroll_layout(&six(), TALL, 0.0);
    assert_eq!(items(&lay).len(), 6);
    assert!(groups(&lay).iter().all(|g| g.2));
}

#[test]
fn bl1829_keyboard_focus_only_reaches_open_groups() {
    let a = six();
    // Down from nothing: the first item of an open group; with every group closed there is nothing to focus
    let (_, f) = notif_key_scroll_x(108, &a, NOTIF_MAX_H, 0.0, None, Some(&[]));
    assert_eq!(f, None);
    let (_, f) = notif_key_scroll_x(108, &a, NOTIF_MAX_H, 0.0, None, Some(&["Chat".to_string()]));
    assert_eq!(f, Some(1));
}
