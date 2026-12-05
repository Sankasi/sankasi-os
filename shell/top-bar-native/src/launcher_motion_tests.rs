//! BL3350: the three folder motions are the §9 tokens (fast 140, base 220, instant 80), finish on time and are cut by Reduce Motion.
use super::*;
use std::time::Duration;

fn ids(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_durations_are_the_look_and_feel_tokens() {
    assert_eq!((SETTLE_MS, REFLOW_MS, REMOVE_MS), (140.0, 220.0, 80.0));
    assert_eq!(duration_ms(Kind::Settle), 140.0);
    assert_eq!(duration_ms(Kind::Reflow), 220.0);
    assert_eq!(duration_ms(Kind::Remove), 80.0);
}

#[test]
fn each_motion_is_complete_by_its_token_and_not_before() {
    for k in [Kind::Settle, Kind::Reflow, Kind::Remove] {
        let d = duration_ms(k);
        assert_eq!(progress(k, 0.0, false), 0.0);
        assert!(progress(k, d * 0.5, false) > 0.0 && progress(k, d * 0.5, false) < 1.0, "{k:?} is under way at half time");
        assert_eq!(progress(k, d, false), 1.0, "{k:?} complete at its token");
        assert_eq!(progress(k, d + 500.0, false), 1.0);
        let mut prev = 0.0;
        for i in 0..=20 {
            let p = progress(k, d * i as f32 / 20.0, false);
            assert!(p >= prev, "{k:?} never goes back");
            prev = p;
        }
    }
}

#[test]
fn reduce_motion_cuts_every_motion() {
    for k in [Kind::Settle, Kind::Reflow, Kind::Remove] {
        assert_eq!(progress(k, 0.0, true), 1.0);
    }
    let now = Instant::now();
    assert!(!FolderMotion::settle("a", now).active(now, true));
    assert!(!FolderMotion::reflow(&ids(&["a", "b"]), &ids(&["b"]), now).active(now, true));
    assert!(!Closing::new("F", now).active(now, true));
    assert_eq!(Closing::new("F", now).alpha(now, true), 0.0);
    assert!(MotionView::of(&FolderMotion::settle("a", now), now, true).is_none());
}

#[test]
fn a_motion_is_active_for_its_token_and_then_over() {
    let t0 = Instant::now();
    for (m, d) in [(FolderMotion::settle("a", t0), 140), (FolderMotion::reflow(&ids(&["a", "b"]), &ids(&["b"]), t0), 220)] {
        assert!(m.active(t0, false));
        assert!(m.active(t0 + Duration::from_millis(d - 1), false));
        assert!(!m.active(t0 + Duration::from_millis(d), false));
    }
    let c = Closing::new("F", t0);
    assert!(c.active(t0 + Duration::from_millis(79), false));
    assert!(!c.active(t0 + Duration::from_millis(80), false), "the folder is gone within 80 ms");
    assert_eq!(c.alpha(t0, false), 1.0);
    assert_eq!(c.alpha(t0 + Duration::from_millis(80), false), 0.0);
}

#[test]
fn a_member_dropped_in_settles_from_a_little_small_to_full_size() {
    assert!((settle_scale(0.0) - 0.9).abs() < 1e-6);
    assert_eq!(settle_scale(1.0), 1.0);
}

#[test]
fn after_one_is_dragged_out_the_rest_move_from_their_old_places_to_the_new_ones() {
    let (pw, ph) = (584.0, 480.0);
    // five members become four: the panel loses its second row
    let old = ids(&["a", "b", "c", "d", "e"]);
    let new = ids(&["a", "c", "d", "e"]);
    let m = FolderMotion::reflow(&old, &new, Instant::now());
    assert_eq!(m.from, vec![Some(0), Some(2), Some(3), Some(4)]);
    assert_eq!(m.old_n, 5);
    let at = |p: f32| MotionView { kind: Kind::Reflow, p, added: None, from: m.from.clone(), old_n: 5 };
    // at the start every member is where it was
    for i in 0..4 {
        let was = lg::folder_member_rect(m.from[i].unwrap(), lg::folder_panel_rect(pw, ph, 5));
        assert_eq!(member_rect_at(i, pw, ph, 4, Some(&at(0.0))), was);
        // at the end where it belongs
        assert_eq!(member_rect_at(i, pw, ph, 4, Some(&at(1.0))), lg::folder_member_rect(i, lg::folder_panel_rect(pw, ph, 4)));
        assert_eq!(member_rect_at(i, pw, ph, 4, None), lg::folder_member_rect(i, lg::folder_panel_rect(pw, ph, 4)));
    }
    // the panel itself goes from five members' size to four's
    assert_eq!(panel_at(pw, ph, 4, Some(&at(0.0))), lg::folder_panel_rect(pw, ph, 5));
    assert_eq!(panel_at(pw, ph, 4, Some(&at(1.0))), lg::folder_panel_rect(pw, ph, 4));
    let mid = panel_at(pw, ph, 4, Some(&at(0.5)));
    let (a, b) = (lg::folder_panel_rect(pw, ph, 5), lg::folder_panel_rect(pw, ph, 4));
    assert!(mid.3 < a.3 && mid.3 > b.3, "the panel shrinks gradually");
}

#[test]
fn a_motion_view_exists_only_while_the_motion_runs() {
    let t0 = Instant::now();
    let m = FolderMotion::settle("a", t0);
    let v = MotionView::of(&m, t0 + Duration::from_millis(70), false).unwrap();
    assert_eq!(v.added.as_deref(), Some("a"));
    assert!(v.p > 0.0 && v.p < 1.0);
    assert!(MotionView::of(&m, t0 + Duration::from_millis(140), false).is_none());
}
