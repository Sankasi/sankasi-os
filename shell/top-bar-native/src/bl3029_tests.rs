//! BL3029: Notification Centre lists last 50 notifications chronologically; each entry
//! shows app icon (24 px), title, body truncated to 2 lines, timestamp; open animation
//! uses slow token (360 ms). Test fires 60 notifications, asserts exactly 50 visible,
//! scrolls to bottom and asserts oldest entry present, measures open animation = 360 ms.
use crate::motion::{popover_duration_kind, popover_frame_kind};
use crate::notif_draw::ICON_LOGICAL;
use crate::popover_data::*;

/// Helper: generate `n` distinct app names for notification layout tests.
fn apps(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("App{}", i)).collect()
}

/// BL3029: firing 60 notifications retains exactly 50 (NOTIF_RETAINED_MAX);
/// the remaining 10 are reported as hidden ("+N more in the history").
#[test]
fn bl3029_sixty_notifications_retains_exactly_fifty() {
    assert_eq!(NOTIF_RETAINED_MAX, 50, "BL3029: panel must keep exactly 50 entries");
    let a = apps(60);
    let cap = notif_max_h(1080);
    let lay = notif_scroll_layout(&a, cap, 0.0);
    // The layout caps at NOTIF_RETAINED_MAX; the rest is hidden.
    assert_eq!(lay.hidden, 10, "BL3029: 60 notifications must hide 10 beyond the 50 limit");
    // All 50 retained entries are reachable by scrolling.
    let mut seen = std::collections::BTreeSet::new();
    let mut s = 0.0;
    loop {
        for r in &notif_scroll_layout(&a, cap, s).rows {
            if let NotifRow::Item { index, .. } = r {
                seen.insert(*index);
            }
        }
        if s >= lay.max_scroll {
            break;
        }
        s += 40.0;
    }
    assert_eq!(
        seen.len(),
        50,
        "BL3029: scrolling must reach all 50 retained notifications"
    );
}

/// BL3029: scrolling to the bottom of 60 notifications reaches the oldest retained entry.
#[test]
fn bl3029_scroll_to_bottom_reaches_oldest_retained_entry() {
    let a = apps(60);
    let cap = notif_max_h(1080);
    let max_scroll = notif_scroll_layout(&a, cap, f32::MAX).max_scroll;
    let bottom = notif_scroll_layout(&a, cap, max_scroll);
    // The last visible row at max scroll must be an item (the oldest retained).
    let last_item = bottom.rows.iter().rev().find_map(|r| match r {
        NotifRow::Item { index, .. } => Some(*index),
        _ => None,
    });
    assert!(
        last_item.is_some(),
        "BL3029: bottom of scroll must show at least one notification item"
    );
    // The oldest retained entry is index 49 (0-indexed, 50 items kept from 60).
    assert_eq!(
        last_item,
        Some(49),
        "BL3029: oldest retained notification (index 49) must be visible at bottom"
    );
}

/// BL3029: notification centre open animation uses slow token = 360 ms ±15 ms.
#[test]
fn bl3029_notification_centre_open_animation_is_360ms() {
    // control_center=true covers both ControlCentre and Notifications (BL3029).
    let ms = popover_duration_kind(true, true, false);
    assert!(
        (345.0..=375.0).contains(&ms),
        "BL3029: notification centre open must be 360 ms ±15 ms, got {ms}"
    );
    // At t=0 the frame starts invisible and offset -4 px.
    let f0 = popover_frame_kind(true, true, 0.0, false);
    assert_eq!(f0.opacity, 0.0);
    assert_eq!(f0.dy_px, -4.0);
    // At t=360 ms the frame is fully opaque, no offset, and done.
    let end = popover_frame_kind(true, true, 360.0, false);
    assert_eq!(end.opacity, 1.0);
    assert_eq!(end.dy_px, 0.0);
    assert!(end.done, "animation must be complete at 360 ms");
    // Reduced motion: instant (0 ms).
    assert_eq!(
        popover_duration_kind(true, true, true),
        0.0,
        "BL3029: reduced motion must make open instant"
    );
}

/// BL3029: body is truncated to at most 2 lines (NOTIF_BODY_MAX_LINES = 2).
#[test]
fn bl3029_body_truncated_to_two_lines() {
    assert_eq!(
        NOTIF_BODY_MAX_LINES, 2,
        "BL3029: body must be truncated to exactly 2 lines"
    );
    // An item with a long body still reports at most 2 body_lines in its shape.
    let shape = ItemShape {
        body_lines: 10,
        actions: 0,
        reply: false,
    };
    let h = notif_item_h(shape);
    // Height = base 52 + (2-1)*16 = 68 px (clamped to max 2 lines).
    let expected = NOTIF_ITEM_H + (2 - 1) as f32 * NOTIF_BODY_LINE_H;
    assert_eq!(h, expected, "item height must clamp body to 2 lines");
}

/// BL3029: each notification entry's icon is 24 px logical.
#[test]
fn bl3029_entry_icon_is_24px() {
    assert_eq!(
        ICON_LOGICAL, 24.0,
        "BL3029: notification entry app icon must be 24 px"
    );
}