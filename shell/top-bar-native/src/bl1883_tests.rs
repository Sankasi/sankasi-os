//! BL1883: a notification that arrives while the centre is open and scrolled is inserted above with a scroll anchor: the rows being
//! read keep their screen position, except at the top of the list, where the new row appears and the others shift once.
use crate::popover_data::*;

/// Eight apps A..H, two notifications each, newest first (the list the daemon sends).
fn list() -> Vec<String> {
    "ABCDEFGH".chars().flat_map(|c| [c.to_string(), c.to_string()]).collect()
}

fn open_all() -> Vec<String> {
    "ABCDEFGHZ".chars().map(|c| c.to_string()).collect()
}

/// (key, top) of the first row in view: a group by its app, an item by its app and how many of that app are older.
/// `skip`: rows of that app are passed over (the arriving app's group moves to the top; the anchor is another row).
fn first_visible(apps: &[String], scroll: f32, exp: &[String], skip: &str) -> (String, f32) {
    let lay = notif_scroll_layout_x(apps, NOTIF_MAX_H, scroll, Some(exp));
    let list_top = lay.list_top;
    for r in &lay.rows {
        match r {
            NotifRow::Group { app, top, .. } if top + NOTIF_GROUP_H > list_top && app != skip => return (format!("group {app}"), *top),
            NotifRow::Item { index, top } if top + NOTIF_ITEM_H > list_top && apps[*index] != skip => {
                let older = apps[index + 1..].iter().filter(|a| **a == apps[*index]).count();
                return (format!("item {} older {older}", apps[*index]), *top);
            }
            _ => {}
        }
    }
    panic!("nothing in view");
}

/// The screen top of the row named `key` (as `first_visible` names rows) when the list is scrolled to `scroll`; None when it is out of view.
fn top_of(apps: &[String], scroll: f32, exp: &[String], key: &str) -> Option<f32> {
    let lay = notif_scroll_layout_x(apps, NOTIF_MAX_H, scroll, Some(exp));
    lay.rows.iter().find_map(|r| match r {
        NotifRow::Group { app, top, .. } if format!("group {app}") == key => Some(*top),
        NotifRow::Item { index, top } => {
            let older = apps[index + 1..].iter().filter(|a| **a == apps[*index]).count();
            (format!("item {} older {older}", apps[*index]) == key).then_some(*top)
        }
        _ => None,
    })
}

fn arrive(app: &str, apps: &[String]) -> Vec<String> {
    let mut v = vec![app.to_string()];
    v.extend(apps.iter().cloned());
    v
}

#[test]
fn bl1883_scrolled_three_rows_down_the_first_visible_row_keeps_its_y_whatever_arrives_above_or_below() {
    let (old, exp) = (list(), open_all());
    // three rows down: a group header and two items (the next group header is in view first)
    for scroll in [NOTIF_GROUP_H + 2.0 * NOTIF_ITEM_H, 3.0 * NOTIF_ITEM_H, 3.0 * NOTIF_ITEM_H + 10.0] {
        for app in ["Z", "A", "B", "E", "H"] {
            // the row being read: the first one in view that is not the arriving app's own group
            let before = first_visible(&old, scroll, &exp, app);
            let new = arrive(app, &old);
            let s = notif_anchor_scroll(&old, &new, NOTIF_MAX_H, scroll, Some(&exp));
            // the same row is where it was on screen (other rows may come into view above it: the arriving app's group moves up)
            let after = top_of(&new, s, &exp, &before.0);
            assert_eq!(after, Some(before.1), "scroll {scroll}: a notification from {app} must not move the row being read ({})", before.0);
        }
        // without the anchor the rows would have jumped (the arrival from a new app is a whole group above)
        let before = first_visible(&old, scroll, &exp, "Z");
        let new = arrive("Z", &old);
        assert_ne!(top_of(&new, scroll, &exp, &before.0), Some(before.1), "the test would catch an unanchored list");
    }
}

#[test]
fn bl1883_at_the_top_the_new_row_appears_first_and_every_other_row_shifts_once_by_its_height() {
    // BL4384: two-line group previews and the always-reserved History footer make the list taller than NOTIF_MAX_H; this test is about the
    // rows' order and shifts, not the cap, so the whole list is laid out in a tall viewport
    const TALL: f32 = 4000.0;
    let (old, exp) = (list(), open_all());
    let tops = |apps: &[String]| -> Vec<(String, f32)> {
        notif_scroll_layout_x(apps, TALL, 0.0, Some(&exp)).rows.iter().filter_map(|r| match r {
            NotifRow::Group { app, top, .. } => Some((format!("g{app}"), *top)),
            _ => None,
        }).collect()
    };
    let list_top = notif_list_top();
    // an arrival from a new app (BL3369: one notification stands alone, with no header): it is an item at the top and the
    // groups under it move down by that item and the gap
    let new = arrive("Z", &old);
    let s = notif_anchor_scroll(&old, &new, TALL, 0.0, Some(&exp));
    assert_eq!(s, 0.0, "at the top the list stays at the top");
    let (a, b) = (tops(&old), tops(&new));
    assert_eq!(a.len(), b.len(), "BL3369: a lone notification has no group header");
    let lay = notif_scroll_layout_x(&new, TALL, 0.0, Some(&exp));
    assert!(lay.rows.iter().any(|r| matches!(r, NotifRow::Item { index: 0, top } if *top == list_top)), "the new row is at the top");
    let shift = NOTIF_ITEM_H + SECTION_GAP;
    for (before, after) in a.iter().zip(b.iter()) {
        assert_eq!(before.0, after.0);
        assert_eq!(after.1 - before.1, shift, "{} shifts once, by the height of what was added", before.0);
    }
    // an arrival from an app already first: its group grows by one item and the groups under it shift by that item
    let new = arrive("A", &old);
    let (a, b) = (tops(&old), tops(&new));
    assert_eq!(b[0], a[0], "its header stays");
    for (before, after) in a.iter().zip(b.iter()).skip(1) {
        assert_eq!(after.1 - before.1, NOTIF_ITEM_H, "{} shifts once by the new item", before.0);
    }
}

#[test]
fn bl1883_the_offset_stays_inside_the_new_list_and_a_vanished_anchor_falls_back_to_it() {
    let (old, exp) = (list(), open_all());
    // far down the list, then the arrival: never beyond the end
    let far = 1.0e5;
    let lay = notif_scroll_layout_x(&old, NOTIF_MAX_H, far, Some(&exp));
    let new = arrive("A", &old);
    let s = notif_anchor_scroll(&old, &new, NOTIF_MAX_H, lay.scroll, Some(&exp));
    assert!(s <= notif_scroll_layout_x(&new, NOTIF_MAX_H, far, Some(&exp)).max_scroll + 0.001);
    // a group shows only its newest three: when the anchor item falls off that, the offset is merely kept valid
    let three: Vec<String> = ["A", "A", "A", "B", "B", "B", "C", "C", "C"].iter().map(|s| s.to_string()).collect();
    let exp3 = vec!["A".to_string(), "B".to_string(), "C".to_string()];
    let scroll = NOTIF_GROUP_H + NOTIF_ITEM_H * 2.5;
    let new3 = arrive("A", &three);
    let s = notif_anchor_scroll(&three, &new3, NOTIF_MAX_H, scroll, Some(&exp3));
    assert!(s >= 0.0 && s.is_finite());
    assert_eq!(notif_anchor_scroll(&three, &new3, NOTIF_MAX_H, f32::NAN, Some(&exp3)), 0.0);
}
