//! BL2441: Page Up/Down, Home and End scroll the notification list when every group is closed (the centre's default: headers, no
//! items). They used to answer "top, nothing focused" because the list had no items, so End did not reach the end and a wheel
//! step after it still moved the list (found by bl1719_live_wheel_and_keys_scroll_the_list_under_a_fixed_header).
use crate::popover_data::*;

fn closed(n: usize) -> (Vec<String>, Vec<String>) {
    // BL3369: an app with one notification has no header, so every closed group here has two (the list keeps at most 50)
    ((0..n).flat_map(|i| [format!("App {i}"), format!("App {i}")]).collect(), Vec::new())
}

#[test]
fn bl2441_scroll_keys_work_with_every_group_closed() {
    let (apps, open) = closed(25);
    let cap = notif_max_h(600);
    let lay = |s: f32| notif_scroll_layout_x(&apps, cap, s, Some(&open));
    let max = lay(0.0).max_scroll;
    assert!(max > 0.0, "twenty-five closed groups of two do not fit a short screen do not fit the cap");
    let key = |k: u32, s: f32| notif_key_scroll_x(k, &apps, cap, s, None, Some(&open));
    let (down, f) = key(109, 0.0);
    assert!(down > 0.0 && f.is_none(), "Page Down scrolls: {down}");
    let (end, _) = key(107, down);
    assert_eq!(end, max, "End reaches the end of the list");
    assert_eq!(lay(end + 120.0).scroll, end, "and a wheel step past it moves nothing");
    let (up, _) = key(104, end);
    assert!(up < end && up > 0.0, "Page Up scrolls back: {up}");
    assert_eq!(key(102, end).0, 0.0, "Home returns to the top");
    assert_eq!(key(108, up).0, up, "Down with no items to focus leaves the scroll where it is");
}
