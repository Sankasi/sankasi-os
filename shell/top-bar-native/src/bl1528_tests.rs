//! BL1528: the app row is capped at the width left before the right cluster; the rest sit behind one "+N" item.

use crate::bar::{BarLayout, ClockFormat, Element};

fn app(i: usize, running: bool, active: bool) -> Element {
    Element::AppIcon {
        app_id: format!("app{i}"), label: format!("App {i}"), icon: String::new(),
        running, active, pinned: !running, workspace_count: 0, demands_attention: false, notification_count: 0,
    }
}

/// `n` apps: every third is pinned-not-running, the last one is the active (running) app.
fn apps(n: usize) -> Vec<Element> {
    (0..n).map(|i| app(i, i % 3 != 1 || i + 1 == n, i + 1 == n)).collect()
}

fn layout(logical_w: f32, row: &[Element]) -> BarLayout {
    let mut l = BarLayout::new();
    l.has_app_menu = true; // BL2979 omits the app menu of an app without one; these layouts are of an app with a menu
    let measure = |s: &str| s.chars().count() as f32 * 7.0;
    // BL4395: BAR_HEIGHT changed from 28 to 36; was previously hardcoded as 32.0 here.
    l.compute_with_clock_measure(logical_w, 36.0, row, "Files - Sankasi OS", &measure, &measure, 0, "", &[], ClockFormat::TwentyFour);
    l
}

#[test]
fn bl1528_app_row_is_capped_with_one_plus_n_overflow() {
    for px in [1280.0_f32, 1920.0, 3840.0] {
        for scale in [1.0_f32, 2.0] {
            let w = px / scale;
            for n in [0usize, 5, 40, 150] {
                let row = apps(n);
                let l = layout(w, &row);
                let ctx = format!("{n} apps at {px}px scale {scale}");

                // no element overlaps another, and all stay on the bar
                let mut spans: Vec<(f32, f32, String)> = l.elements.iter()
                    .map(|(e, x, _, ew)| (*x, *x + *ew, BarLayout::kind_name(e).to_string())).collect();
                spans.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                for pair in spans.windows(2) {
                    assert!(pair[0].1 <= pair[1].0 + 0.01, "{ctx}: {} ({:.1}..{:.1}) overlaps {} (from {:.1})",
                        pair[0].2, pair[0].0, pair[0].1, pair[1].2, pair[1].0);
                }
                for (x0, x1, k) in &spans {
                    assert!(*x0 >= 0.0 && *x1 <= w + 0.01, "{ctx}: {k} {x0:.1}..{x1:.1} leaves the {w}px bar");
                }

                let shown: Vec<&Element> = l.elements.iter().map(|(e, ..)| e).filter(|e| matches!(e, Element::AppIcon { .. })).collect();
                let overflow: Vec<u32> = l.elements.iter().filter_map(|(e, ..)| match e { Element::AppOverflow { count } => Some(*count), _ => None }).collect();
                assert_eq!(shown.len() + l.hidden_apps.len(), n, "{ctx}: every app is shown or hidden");
                if l.hidden_apps.is_empty() {
                    assert!(overflow.is_empty(), "{ctx}: no overflow item when everything fits");
                } else {
                    assert_eq!(overflow, vec![l.hidden_apps.len() as u32], "{ctx}: exactly one +N item, N = hidden count");
                }
                // BL4395: BAR_BTN_W grew from 28 to 32; only 4 apps now always fit at 1280px/scale-2.
                if n <= 4 {
                    assert!(l.hidden_apps.is_empty(), "{ctx}: a handful of apps always fits");
                }
                if n == 150 {
                    assert!(!l.hidden_apps.is_empty(), "{ctx}: 150 apps cannot fit");
                    assert!(!shown.is_empty(), "{ctx}: some apps stay visible");
                }
                if n > 0 {
                    assert!(shown.iter().any(|e| matches!(e, Element::AppIcon { active: true, .. })), "{ctx}: the active app is never hidden");
                    // running apps keep priority over pinned-not-running ones
                    let pinned_shown = shown.iter().any(|e| matches!(e, Element::AppIcon { running: false, .. }));
                    let running_hidden = l.hidden_apps.iter().any(|e| matches!(e, Element::AppIcon { running: true, .. }));
                    assert!(!(pinned_shown && running_hidden), "{ctx}: a pinned app is shown while a running one is hidden");
                    // the popover lists running apps before pinned ones
                    let mut seen_pinned = false;
                    for e in &l.hidden_apps {
                        if let Element::AppIcon { running, .. } = e {
                            assert!(!(seen_pinned && *running), "{ctx}: hidden list has a running app after a pinned one");
                            seen_pinned |= !*running;
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn bl1528_plus_n_popover_is_bounded_and_scrolls_with_the_selection() {
    use crate::sni::{app_overflow_first, APP_OVERFLOW_VISIBLE_ROWS as V};
    assert_eq!(app_overflow_first(5, V), 0, "a list that fits never scrolls");
    assert_eq!(app_overflow_first(0, 100), 0);
    assert_eq!(app_overflow_first(V as i32 - 1, 100), 0);
    assert_eq!(app_overflow_first(V as i32, 100), 1, "the window moves down with the cursor");
    assert_eq!(app_overflow_first(99, 100), 100 - V, "the last row is the last visible row");
    for sel in 0..100 {
        let first = app_overflow_first(sel, 100);
        assert!((first..first + V).contains(&(sel as usize)), "selected row {sel} stays visible");
    }
}

#[test]
fn bl1528_wheel_events_move_the_visible_window_of_the_hidden_apps_list() {
    use crate::sni::{app_overflow_first, app_overflow_wheel, APP_OVERFLOW_VISIBLE_ROWS as V};
    let total = 100;
    let (mut sel, mut seen_first) = (0, vec![app_overflow_first(0, total)]);
    for _ in 0..(V + 5) {
        sel = app_overflow_wheel(sel, 15.0, total); // scroll down
        seen_first.push(app_overflow_first(sel, total));
    }
    assert_eq!(seen_first[0], 0);
    assert_eq!(*seen_first.last().unwrap(), 6, "V+5 down events scroll the window by 6 rows");
    assert!(seen_first.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] <= 1), "the window moves one row at a time");
    for _ in 0..(V + 5) { sel = app_overflow_wheel(sel, -4.0, total); } // touchpad-sized events up
    assert_eq!(app_overflow_first(sel, total), 0, "scrolling back up returns to the top");
    assert_eq!(app_overflow_wheel(0, -15.0, total), 0, "no scrolling above the first row");
    assert_eq!(app_overflow_wheel(99, 15.0, total), 99, "no scrolling past the last row");
    assert_eq!(app_overflow_wheel(3, 0.0, total), 3, "a zero event does nothing");
    assert_eq!(app_overflow_wheel(3, 1.0, 0), 3, "an empty list does nothing");
}
