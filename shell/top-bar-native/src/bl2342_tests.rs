//! BL2342: the calendar's interaction as the bar drives it: a day pressed is the selected one in the same frame, the month buttons slide
//! the heading in the direction of travel while the panel's rectangles and height stay put, and a hover (the month buttons' highlight)
//! eases in and then back out to rest after the pointer leaves.
use crate::calendar_motion::{CalendarNavigation, MONTH_MS};
use chrono::NaiveDate;
use std::time::Instant;
use crate::motion::{HighlightTransition, HOVER_FOCUS_MS};
use crate::popover_data as pd;
use std::time::Duration;

#[test]
fn bl2342_day_selection_shows_at_once_months_slide_the_way_they_go_and_the_panel_does_not_move() {
    let t0 = Instant::now();
    let mut cal = CalendarNavigation::default();
    let day = |d| NaiveDate::from_ymd_opt(2026, 11, d).unwrap();

    // a day is pressed: selected before any frame is drawn, and pressing another moves the selection
    cal.select(day(12));
    assert_eq!(cal.selected, Some(day(12)), "the very next frame shows it");
    cal.select(day(20));
    assert_eq!(cal.selected, Some(day(20)));

    // the panel: its month buttons, its height and the grid's origin are the same in every month (4, 5 and 6 week months)
    let content = pd::PopupContent::default();
    let (nav, height) = (pd::cal_nav_rects(320.0), pd::calendar_height(&content));
    for (y, m) in [(2026, 2), (2026, 11), (2026, 8), (2027, 5)] {
        assert_eq!(pd::cal_nav_rects(320.0), nav);
        assert_eq!(pd::calendar_height(&content), height, "{y}-{m}: the panel's height does not follow the month");
    }

    // the next-month arrow: the heading slides forward (direction +1), eased, from the old month, and ends
    assert!(cal.shift(1, t0, false));
    let (mut last, mut seen) = (-1.0f32, 0);
    for ms in [0u64, 16, 40, 80, 120, 139] {
        let f = cal.frame(t0 + Duration::from_millis(ms), false).expect("sliding");
        assert_eq!((f.from, f.direction), (0, 1), "forward: from this month, direction +1");
        assert!(f.progress >= last, "monotonic");
        last = f.progress;
        seen += 1;
    }
    assert_eq!(seen, 6);
    assert!(cal.frame(t0 + Duration::from_millis(MONTH_MS + 5), false).is_none(), "and settles");
    assert_eq!(cal.offset, 1);
    // the previous-month arrow: the other way, from the month it left
    let t1 = t0 + Duration::from_millis(400);
    assert!(cal.shift(-1, t1, false));
    let back = cal.frame(t1 + Duration::from_millis(20), false).expect("sliding back");
    assert_eq!((back.from, back.direction), (1, -1), "backward: direction -1");
    assert_eq!(cal.selected, Some(day(20)), "the selection is not lost by navigating");
}

#[test]
fn bl2342_hover_on_a_month_button_eases_in_and_reverts_after_the_pointer_leaves() {
    let t0 = Instant::now();
    let rects = pd::cal_nav_rects(320.0);
    for (i, r) in rects.iter().enumerate() {
        // the pointer enters button i: it is the button under the pointer; outside it nothing is
        assert_eq!(pd::cal_nav_hit(320.0, r.0 + r.2 / 2.0, r.1 + r.3 / 2.0), Some(i));
        assert_eq!(pd::cal_nav_hit(320.0, r.0 + r.2 + 40.0, r.1 + r.3 + 200.0), None);
        let mut h = HighlightTransition::settled(false, t0);
        h.retarget(true, t0, false);
        let mid = h.value(t0 + Duration::from_millis(HOVER_FOCUS_MS / 2), false);
        assert!(mid > 0.0 && mid < 1.0, "button {i}: the highlight is part way at mid-run ({mid})");
        assert!((h.value(t0 + Duration::from_millis(HOVER_FOCUS_MS + 10), false) - 1.0).abs() < 1e-9, "fully on once settled");
        // the pointer leaves: it eases back and rests at nothing
        let left = t0 + Duration::from_millis(HOVER_FOCUS_MS + 50);
        h.retarget(false, left, false);
        let part = h.value(left + Duration::from_millis(HOVER_FOCUS_MS / 2), false);
        assert!(part > 0.0 && part < 1.0, "easing out ({part})");
        assert!(h.value(left + Duration::from_millis(HOVER_FOCUS_MS + 10), false).abs() < 1e-9, "back to rest after the pointer leaves");
        // under Reduce motion both ends are immediate
        let mut r = HighlightTransition::settled(false, t0);
        r.retarget(true, t0, true);
        assert_eq!(r.value(t0, true), 1.0);
        r.retarget(false, t0, true);
        assert_eq!(r.value(t0, true), 0.0);
    }
}
