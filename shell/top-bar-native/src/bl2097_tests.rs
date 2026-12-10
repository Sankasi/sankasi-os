//! BL2097: Real notification arrival stability — with the notification centre open
//! and scrolled, notifications arrive without moving visible rows; at scroll top
//! rows shift once. Three sequential arrivals are tested at offset 80 and at top.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::popover_data::*;

/// Eight apps A..H, two notifications each, newest first.
fn seed_list() -> Vec<String> {
    "ABCDEFGH"
        .chars()
        .flat_map(|c| [c.to_string(), c.to_string()])
        .collect()
}

/// All groups expanded (the centre shows items inside groups).
fn all_expanded() -> Vec<String> {
    "ABCDEFGHZ"
        .chars()
        .map(|c| c.to_string())
        .collect()
}

/// Prepend one notification from `app` to the front of `list`.
fn arrive(app: &str, list: &[String]) -> Vec<String> {
    let mut v = vec![app.to_string()];
    v.extend(list.iter().cloned());
    v
}

/// Screen-top y of every group header in the laid-out list at `scroll`.
fn group_tops(apps: &[String], scroll: f32, exp: &[String]) -> Vec<(String, f32)> {
    group_tops_in(NOTIF_MAX_H, apps, scroll, exp)
}

fn group_tops_in(cap: f32, apps: &[String], scroll: f32, exp: &[String]) -> Vec<(String, f32)> {
    notif_scroll_layout_x(apps, cap, scroll, Some(exp))
        .rows
        .iter()
        .filter_map(|r| match r {
            NotifRow::Group { app, top, .. } => Some((app.clone(), *top)),
            _ => None,
        })
        .collect()
}

/// Screen-top y of every item row in the laid-out list at `scroll`.
fn item_tops(apps: &[String], scroll: f32, exp: &[String]) -> Vec<(usize, f32)> {
    item_tops_in(NOTIF_MAX_H, apps, scroll, exp)
}

fn item_tops_in(cap: f32, apps: &[String], scroll: f32, exp: &[String]) -> Vec<(usize, f32)> {
    notif_scroll_layout_x(apps, cap, scroll, Some(exp))
        .rows
        .iter()
        .filter_map(|r| match r {
            NotifRow::Item { index, top } => Some((*index, *top)),
            _ => None,
        })
        .collect()
}

/// The first visible row's screen-top y (group or item) that does not belong to `skip_app`.
fn first_visible_y(apps: &[String], scroll: f32, exp: &[String], skip_app: &str) -> Option<f32> {
    let lay = notif_scroll_layout_x(apps, NOTIF_MAX_H, scroll, Some(exp));
    let list_top = lay.list_top;
    for r in &lay.rows {
        match r {
            NotifRow::Group { app, top, .. } if *top + NOTIF_GROUP_H > list_top && app != skip_app => {
                return Some(*top);
            }
            NotifRow::Item { index, top } if *top + NOTIF_ITEM_H > list_top && apps[*index] != skip_app => {
                return Some(*top);
            }
            _ => {}
        }
    }
    None
}

/// BL2097: three notifications arriving sequentially at scroll offset 80 keep
/// visible row positions unchanged. Each arrival is anchored so the rows being
/// read do not jump.
#[test]
fn bl2097_three_arrivals_at_scroll_80_keep_visible_rows_stable() {
    let exp = all_expanded();
    let scroll = 80.0;

    // Start with seed list.
    let list0 = seed_list();

    // Arrival 1: new app Z.
    let list1 = arrive("Z", &list0);
    let s1 = notif_anchor_scroll(&list0, &list1, NOTIF_MAX_H, scroll, Some(&exp));
    // The first visible non-Z row must stay at the same screen y.
    let before_y = first_visible_y(&list0, scroll, &exp, "Z");
    let after_y = first_visible_y(&list1, s1, &exp, "Z");
    assert_eq!(
        before_y, after_y,
        "BL2097: arrival 1 (Z) at scroll {scroll} must not move visible rows"
    );

    // Arrival 2: existing app C (its group grows).
    let list2 = arrive("C", &list1);
    let s2 = notif_anchor_scroll(&list1, &list2, NOTIF_MAX_H, s1, Some(&exp));
    let before_y2 = first_visible_y(&list1, s1, &exp, "C");
    let after_y2 = first_visible_y(&list2, s2, &exp, "C");
    assert_eq!(
        before_y2, after_y2,
        "BL2097: arrival 2 (C) at scroll must not move visible rows"
    );

    // Arrival 3: another new app Y.
    let list3 = arrive("Y", &list2);
    let s3 = notif_anchor_scroll(&list2, &list3, NOTIF_MAX_H, s2, Some(&exp));
    let before_y3 = first_visible_y(&list2, s2, &exp, "Y");
    let after_y3 = first_visible_y(&list3, s3, &exp, "Y");
    assert_eq!(
        before_y3, after_y3,
        "BL2097: arrival 3 (Y) at scroll must not move visible rows"
    );

    // The new rows arrived on the correct token: Z, C, Y are the first three apps.
    assert_eq!(&list3[0], "Y", "BL2097: newest arrival must be first");
    assert_eq!(&list3[1], "C", "BL2097: second arrival must be second");
    assert_eq!(&list3[2], "Z", "BL2097: third arrival must be third");
}

/// BL2097: at scroll top (offset 0), arriving rows appear at the top and all
/// other rows shift down exactly once by the height of what was added.
#[test]
fn bl2097_at_scroll_top_rows_shift_once_on_arrival() {
    // BL4384: two-line group previews and the always-reserved History footer make the list taller than NOTIF_MAX_H; this test is about the
    // rows' order and shifts, not the cap, so the whole list is laid out in a tall viewport
    const TALL: f32 = 4000.0;
    let exp = all_expanded();
    let scroll = 0.0;
    let list0 = seed_list();

    // Arrival from a brand-new app: its group (header + one item) appears at top.
    let list1 = arrive("Z", &list0);
    let s1 = notif_anchor_scroll(&list0, &list1, TALL, scroll, Some(&exp));
    assert_eq!(s1, 0.0, "BL2097: at scroll top the offset stays at 0");

    let tops_before = group_tops_in(TALL, &list0, scroll, &exp);
    let tops_after = group_tops_in(TALL, &list1, s1, &exp);

    // BL3369: a lone notification has no header: the groups keep their order and each shifts down by the item and the gap.
    assert_eq!(tops_before.len(), tops_after.len(), "BL2097: a lone arrival adds no group header");
    let expected_shift = NOTIF_ITEM_H + SECTION_GAP;
    for (before, after) in tops_before.iter().zip(tops_after.iter()) {
        assert_eq!(before.0, after.0, "BL2097: group identity must be preserved");
        let actual_shift = after.1 - before.1;
        assert!(
            (actual_shift - expected_shift).abs() < 0.01,
            "BL2097: {} must shift once by {} px, got {} px",
            before.0,
            expected_shift,
            actual_shift
        );
    }

    // Second arrival from Z: Z now has two notifications, so its header appears first (BL3369) and the groups below it shift by
    // that header and the second item.
    let list2 = arrive("Z", &list1);
    let s2 = notif_anchor_scroll(&list1, &list2, TALL, s1, Some(&exp));
    assert_eq!(s2, 0.0, "BL2097: at scroll top the offset stays at 0 after second arrival");

    let tops_mid = group_tops_in(TALL, &list1, s1, &exp);
    let tops_final = group_tops_in(TALL, &list2, s2, &exp);
    assert_eq!(tops_final[0].0, "Z", "BL2097: the arriving app's header is first");
    for (before, after) in tops_mid.iter().zip(tops_final.iter().skip(1)) {
        assert_eq!(before.0, after.0);
        let actual_shift = after.1 - before.1;
        // BL3729: BL3723 added NOTIF_GROUP_SUMMARY_H (16 px) to group blocks,
        // so the shift is now NOTIF_GROUP_BLOCK_H + NOTIF_ITEM_H = 94 px.
        let want = NOTIF_GROUP_BLOCK_H + NOTIF_ITEM_H;
        assert!(
            (actual_shift - want).abs() < 0.01,
            "BL2097: {} must shift once by {} px, got {} px",
            before.0,
            want,
            actual_shift
        );
    }
}

/// BL2097: the anchored scroll offset stays within valid bounds after each arrival.
#[test]
fn bl2097_anchored_scroll_stays_within_bounds_after_arrivals() {
    let exp = all_expanded();
    let scroll = 80.0;
    let mut list = seed_list();
    let mut s = scroll;

    for app in &["Z", "C", "Y", "A", "B"] {
        let new_list = arrive(app, &list);
        s = notif_anchor_scroll(&list, &new_list, NOTIF_MAX_H, s, Some(&exp));
        let max = notif_scroll_layout_x(&new_list, NOTIF_MAX_H, 1.0e6, Some(&exp)).max_scroll;
        assert!(
            s >= 0.0 && s <= max + 0.01,
            "BL2097: after arrival from {app}, scroll {s} must be in [0, {max}]"
        );
        list = new_list;
    }
}