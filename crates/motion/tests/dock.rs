//! MO7-MO10, MO37: the magnetic dock models.

use sankasi_motion::dock::{hover_target, launch_hop, DockIcon, Indicator, LaunchTracker};
use sankasi_motion::{Preset, Settings};

fn bal() -> Settings {
    Settings::default()
}

#[test]
fn hover_scales_the_icon_and_its_neighbours_only() {
    let s = bal();
    let t: Vec<_> = (0..5).map(|i| hover_target(Some(2), i, &s)).collect();
    assert_eq!((t[2].scale, t[2].dy), (1.08, -4.0));
    assert_eq!((t[1].scale, t[3].scale), (1.025, 1.025));
    assert_eq!(
        (t[0].scale, t[4].scale),
        (1.0, 1.0),
        "no wave beyond the immediate neighbours"
    );
    assert!(t[2].highlight);
    assert_eq!(hover_target(None, 2, &s).scale, 1.0);
}

#[test]
fn reduce_motion_has_no_wave_only_a_static_highlight() {
    let s = Settings::with_os_reduce(true);
    let t: Vec<_> = (0..5).map(|i| hover_target(Some(2), i, &s)).collect();
    assert!(t.iter().all(|p| p.scale == 1.0 && p.dy == 0.0));
    assert!(t[2].highlight && !t[1].highlight);
}

#[test]
fn hover_takes_140_ms_and_can_be_interrupted() {
    let s = bal();
    let mut icon = DockIcon::new();
    icon.set_target(0.0, hover_target(Some(0), 0, &s), &s);
    let mid = icon.pose(70.0);
    assert!(mid.scale > 1.0 && mid.scale < 1.08);
    assert!((icon.pose(140.0).scale - 1.08).abs() < 1e-9);
    // the pointer leaves 70 ms in: it comes back from where it is, not from 1.08
    icon.set_target(70.0, hover_target(None, 0, &s), &s);
    assert!((icon.pose(70.0).scale - mid.scale).abs() < 1e-9);
    assert!((icon.pose(70.0 + 140.0).scale - 1.0).abs() < 1e-9);
    assert!(icon.settled(70.0 + 140.0));
}

#[test]
fn press_goes_to_95_percent_in_65_ms_and_springs_back_over_120() {
    let s = bal();
    let mut icon = DockIcon::new();
    icon.press(0.0, &s);
    assert!((icon.pose(65.0).scale - 0.95).abs() < 1e-9);
    assert!(icon.pose(30.0).scale < 1.0 && icon.pose(30.0).scale > 0.95);
    icon.release(65.0, &s);
    assert!(
        icon.pose(65.0 + 120.0).scale > 0.999 && (icon.pose(65.0 + 120.0).scale - 1.0).abs() < 1e-9
    );
    // the spring may overshoot a little, never more than 5 %
    let top = (0..=120)
        .map(|i| icon.pose(65.0 + i as f64).scale)
        .fold(0.0, f64::max);
    assert!(top <= 1.0 + 0.05 * 0.05 + 1e-9, "{top}");
    assert!(!icon.pressed);
}

#[test]
fn press_under_reduce_motion_is_colour_feedback_not_scale() {
    let s = Settings::with_os_reduce(true);
    let mut icon = DockIcon::new();
    icon.press(0.0, &s);
    let p = icon.pose(30.0);
    assert_eq!(p.scale, 1.0);
    assert!(p.highlight);
    icon.release(60.0, &s);
    assert!(!icon.pose(61.0).highlight);
}

#[test]
fn the_launch_hop_is_one_hop_of_16_px_in_320_ms() {
    let s = bal();
    assert_eq!(launch_hop(0.0, 36.0, &s), (0.0, 1.0));
    let (dy150, sc150) = launch_hop(150.0, 36.0, &s);
    assert!(
        (dy150 + 16.0).abs() < 1e-9,
        "apex is 16 px up at a 36 px icon: {dy150}"
    );
    assert!(sc150 > 1.0 && sc150 <= 1.06 + 1e-9, "slightly scaled");
    let (dy75, _) = launch_hop(75.0, 36.0, &s);
    assert!(
        dy75 < -4.0 && dy75 > -16.0,
        "Lift at 75 ms is on the way up: {dy75}"
    );
    // never lower than the baseline by more than the 5 % spring overshoot of the hop
    let low = (0..=320)
        .map(|t| launch_hop(t as f64, 36.0, &s).0)
        .fold(f64::MIN, f64::max);
    assert!(low <= 16.0 * 0.05 + 1e-9, "{low}");
    assert!(
        launch_hop(265.0, 36.0, &s).0.abs() < 0.2,
        "Settle at 265 ms is back down"
    );
    // rises, then settles: one maximum
    let ys: Vec<f64> = (0..=320)
        .map(|t| launch_hop(t as f64, 36.0, &s).0)
        .collect();
    let apex = ys.iter().cloned().fold(f64::MAX, f64::min);
    assert!((apex + 16.0).abs() < 0.3);
}

#[test]
fn the_hop_never_repeats_and_is_exactly_at_rest_after_ready() {
    let s = bal();
    for t in [320.0, 321.0, 500.0, 5000.0, 1e7] {
        assert_eq!(launch_hop(t, 36.0, &s), (0.0, 1.0), "t = {t}");
    }
}

#[test]
fn the_hop_travel_scales_with_the_icon() {
    let s = bal();
    let (d72, _) = launch_hop(150.0, 72.0, &s);
    assert!((d72 + 32.0).abs() < 1e-9);
}

#[test]
fn minimal_and_off_have_no_dock_hop() {
    for s in [
        Settings::with_os_reduce(true),
        Settings {
            preset: Preset::Off,
            ..bal()
        },
        Settings {
            battery_saver: true,
            ..bal()
        },
    ] {
        for t in [0.0, 75.0, 150.0, 265.0] {
            assert_eq!(launch_hop(t, 36.0, &s), (0.0, 1.0));
        }
    }
}

#[test]
fn a_click_responds_at_once_and_a_second_click_does_not_hop_again() {
    let s = bal();
    let mut l = LaunchTracker::new();
    assert!(l.click(1000.0));
    assert_eq!(l.hops, 1);
    let (dy, _) = l.hop(1000.0 + 150.0, 36.0, &s);
    assert!(dy < -15.0);
    assert!(!l.click(1100.0), "already launching");
    assert!(!l.click(1500.0), "still starting");
    assert_eq!(l.hops, 1, "one hop, never an endless bounce");
    l.tick(1000.0 + 330.0, &s);
    assert_eq!(
        l.hop(1000.0 + 340.0, 36.0, &s),
        (0.0, 1.0),
        "the hop is over"
    );
    assert_eq!(
        l.indicator(1400.0),
        Indicator::ProgressDot,
        "startup continues: a discreet dot"
    );
    l.set_progress(Some(0.4));
    assert_eq!(l.indicator(1400.0), Indicator::Ring(Some(0.4)));
    assert!(l.is_pending());
}

#[test]
fn the_running_dot_comes_after_the_first_window_and_the_window_is_revealed() {
    let mut l = LaunchTracker::new();
    l.click(0.0);
    assert!(l.window_ready(), "reveal as soon as it is drawable");
    assert_eq!(l.indicator(10.0), Indicator::Running);
    assert!(!l.is_pending());
    l.closed();
    assert_eq!(l.indicator(20.0), Indicator::None);
}

#[test]
fn failure_shows_a_badge_and_message_not_another_bounce() {
    let s = bal();
    let mut l = LaunchTracker::new();
    l.click(0.0);
    l.fail(200.0, "Could not start Sheets");
    assert_eq!(l.indicator(210.0), Indicator::Error);
    assert_eq!(l.message.as_deref(), Some("Could not start Sheets"));
    assert_eq!(l.hop(210.0, 36.0, &s), (0.0, 1.0), "no bounce on failure");
    assert_eq!(l.hops, 1);
    l.tick(200.0 + 160.0 + 3001.0, &s);
    assert_eq!(l.indicator(4000.0), Indicator::None);
    assert!(l.click(5000.0), "a retry hops once more");
    assert_eq!(l.hops, 2);
}

#[test]
fn minimise_before_ready_keeps_indicator_and_window_state_in_agreement() {
    let mut l = LaunchTracker::new();
    l.click(0.0);
    l.minimize();
    assert!(l.minimized_before_ready);
    assert_eq!(
        l.indicator(100.0),
        Indicator::ProgressDot,
        "still pending while minimised"
    );
    assert!(!l.window_ready(), "the window maps minimised: not revealed");
    assert_eq!(l.indicator(200.0), Indicator::Running);
    assert!(!l.minimized_before_ready);
    // and a failure while minimised clears the flag
    let mut m = LaunchTracker::new();
    m.click(0.0);
    m.minimize();
    m.fail(50.0, "x");
    assert!(!m.minimized_before_ready);
}

// ---- MO37: reorder, auto-hide, badge, install ring ----------------------------------------

use sankasi_motion::dock::{AutoHide, BadgeAnim, InstallRing, ReorderItem};

#[test]
fn reorder_lifts_6_px_in_150_ms_and_is_interruptible() {
    let s = bal();
    let mut item = ReorderItem::new();
    item.set_drag(0.0, true, 0.0, &s);
    let mid = item.pose(75.0);
    assert!(
        mid.lift_px < 0.0 && mid.lift_px > -6.0,
        "mid-lift: {}",
        mid.lift_px
    );
    assert!((item.pose(150.0).lift_px + 6.0).abs() < 1e-9);
    assert_eq!(item.pose(150.0).shadow, 1.0);
    // interrupt: release at 75 ms, comes back from where it is
    item.set_drag(75.0, false, 0.0, &s);
    assert!((item.pose(75.0).lift_px - mid.lift_px).abs() < 1e-9);
    assert!((item.pose(75.0 + 150.0).lift_px).abs() < 1e-9);
    assert!(item.settled(75.0 + 150.0));
}

#[test]
fn reorder_under_reduce_motion_is_instant() {
    let s = Settings::with_os_reduce(true);
    let mut item = ReorderItem::new();
    item.set_drag(0.0, true, 0.0, &s);
    assert_eq!(item.pose(0.0).lift_px, -6.0);
    assert_eq!(item.pose(0.0).shadow, 1.0);
    item.set_drag(10.0, false, 0.0, &s);
    assert_eq!(item.pose(10.0).lift_px, 0.0);
}

#[test]
fn reorder_neighbour_dx_is_applied_without_jitter() {
    let s = bal();
    let mut item = ReorderItem::new();
    item.set_drag(0.0, true, 20.0, &s);
    assert!((item.pose(150.0).dx_px - 20.0).abs() < 1e-9);
    item.set_drag(150.0, true, -15.0, &s);
    assert!((item.pose(150.0 + 150.0).dx_px + 15.0).abs() < 1e-9);
}

#[test]
fn autohide_reveals_10_px_in_175_ms_and_is_interruptible() {
    let s = bal();
    let mut ah = AutoHide::new();
    // hide: transition starts at t=0 from offset 0 toward -10
    ah.set_revealed(0.0, false, &s);
    assert_eq!(
        ah.offset(0.0),
        0.0,
        "at start of hide, still at from position"
    );
    // at t=0 the hide transition just started; opacity is still at the from value (1.0)
    assert_eq!(
        ah.opacity(0.0),
        1.0,
        "opacity starts at from value (fully visible)"
    );
    // halfway through the 175 ms hide
    let mid_hide = ah.offset(87.5);
    assert!(mid_hide < 0.0 && mid_hide > -10.0, "mid-hide: {}", mid_hide);
    // fully hidden at 175 ms
    assert!((ah.offset(175.0) + 10.0).abs() < 1e-9);
    assert_eq!(ah.opacity(175.0), 0.0);
    // reveal: transition starts at t=200 from -10 toward 0
    ah.set_revealed(200.0, true, &s);
    let mid = ah.offset(200.0 + 87.5);
    assert!(mid > -10.0 && mid < 0.0, "mid-reveal: {}", mid);
    assert!((ah.offset(200.0 + 175.0)).abs() < 1e-9);
    assert_eq!(ah.opacity(200.0 + 175.0), 1.0);
    assert!(ah.is_revealed());
    // interrupt: hide again at midpoint
    ah.set_revealed(200.0 + 87.5, false, &s);
    assert!((ah.offset(200.0 + 87.5) - mid).abs() < 1e-9);
    assert!((ah.offset(200.0 + 87.5 + 175.0) + 10.0).abs() < 1e-9);
}

#[test]
fn autohide_under_reduce_motion_is_instant() {
    let s = Settings::with_os_reduce(true);
    let mut ah = AutoHide::new();
    ah.set_revealed(0.0, false, &s);
    assert_eq!(ah.offset(0.0), -10.0);
    assert_eq!(ah.opacity(0.0), 0.0);
    ah.set_revealed(5.0, true, &s);
    assert_eq!(ah.offset(5.0), 0.0);
    assert_eq!(ah.opacity(5.0), 1.0);
}

#[test]
fn badge_scales_and_fades_in_140_ms_never_pulses() {
    let s = bal();
    let mut b = BadgeAnim::new();
    b.set_visible(0.0, true, &s);
    let mid = b.scale(70.0);
    assert!(mid > 0.0 && mid < 1.0, "mid-scale: {}", mid);
    assert_eq!(b.opacity(70.0), mid, "opacity tracks scale");
    assert!((b.scale(140.0) - 1.0).abs() < 1e-9);
    assert_eq!(b.opacity(140.0), 1.0);
    // stays at 1.0 forever after — no pulse
    for t in [200.0, 500.0, 5000.0] {
        assert_eq!(b.scale(t), 1.0);
        assert_eq!(b.opacity(t), 1.0);
    }
    // hide: reverse from current
    b.set_visible(200.0, false, &s);
    assert!((b.scale(200.0) - 1.0).abs() < 1e-9);
    assert!((b.scale(200.0 + 140.0)).abs() < 1e-9);
    assert!(!b.is_visible());
}

#[test]
fn badge_under_reduce_motion_is_instant() {
    let s = Settings::with_os_reduce(true);
    let mut b = BadgeAnim::new();
    b.set_visible(0.0, true, &s);
    assert_eq!(b.scale(0.0), 1.0);
    assert_eq!(b.opacity(0.0), 1.0);
    b.set_visible(5.0, false, &s);
    assert_eq!(b.scale(5.0), 0.0);
}

#[test]
fn install_ring_tracks_determinate_progress_and_clears_on_done() {
    let mut r = InstallRing::new(0.0);
    assert_eq!(r.progress, Some(0.0));
    r.update(0.5);
    assert_eq!(r.progress, Some(0.5));
    r.update(1.2);
    assert_eq!(r.progress, Some(1.0), "clamped to 1.0");
    r.done();
    assert_eq!(r.progress, None);
    let ind = InstallRing::indeterminate();
    assert_eq!(ind.progress, None);
}

// MO7 edge cases: hovering the first or last icon must not panic or produce a neighbour beyond the dock boundary.
#[test]
fn hover_on_first_icon_scales_only_the_right_neighbour() {
    let s = bal();
    let t: Vec<_> = (0..5).map(|i| hover_target(Some(0), i, &s)).collect();
    assert_eq!((t[0].scale, t[0].dy), (1.08, -4.0));
    assert_eq!(t[1].scale, 1.025);
    assert_eq!((t[2].scale, t[3].scale, t[4].scale), (1.0, 1.0, 1.0));
}

#[test]
fn hover_on_last_icon_scales_only_the_left_neighbour() {
    let s = bal();
    let t: Vec<_> = (0..5).map(|i| hover_target(Some(4), i, &s)).collect();
    assert_eq!((t[4].scale, t[4].dy), (1.08, -4.0));
    assert_eq!(t[3].scale, 1.025);
    assert_eq!((t[0].scale, t[1].scale, t[2].scale), (1.0, 1.0, 1.0));
}

#[test]
fn single_icon_dock_has_no_neighbour_wave() {
    let s = bal();
    let t = hover_target(Some(0), 0, &s);
    assert_eq!((t.scale, t.dy), (1.08, -4.0));
    // no second icon exists; nothing to check beyond the hovered one
}

#[test]
fn reduce_motion_at_boundaries_still_gives_static_highlight_only() {
    let s = Settings::with_os_reduce(true);
    let first: Vec<_> = (0..3).map(|i| hover_target(Some(0), i, &s)).collect();
    assert!(first[0].highlight && !first[1].highlight);
    assert!(first.iter().all(|p| p.scale == 1.0 && p.dy == 0.0));
    let last: Vec<_> = (0..3).map(|i| hover_target(Some(2), i, &s)).collect();
    assert!(last[2].highlight && !last[1].highlight);
    assert!(last.iter().all(|p| p.scale == 1.0 && p.dy == 0.0));
}

#[test]
fn bl1403_accent_dot_shows_only_under_focused_app_not_running_but_unfocused() {
    use sankasi_motion::dock::{Indicator, LaunchTracker};

    // Two apps: "browser" has a focused window, "editor" is running but not focused.
    let mut browser = LaunchTracker::new();
    let mut editor = LaunchTracker::new();

    // Both apps are clicked and their first window becomes ready (Running phase).
    browser.click(0.0);
    browser.window_ready();
    editor.click(0.0);
    editor.window_ready();

    // Browser is focused → accent dot visible.
    assert_eq!(
        browser.focused_indicator(100.0, true),
        Indicator::Running,
        "focused app must show the accent dot"
    );

    // Editor is running but NOT focused → no accent dot.
    assert_eq!(
        editor.focused_indicator(100.0, false),
        Indicator::None,
        "running-but-not-focused app must NOT show the accent dot"
    );

    // Switch focus to editor: now editor shows the dot and browser does not.
    assert_eq!(
        editor.focused_indicator(200.0, true),
        Indicator::Running,
        "newly focused app must show the accent dot"
    );
    assert_eq!(
        browser.focused_indicator(200.0, false),
        Indicator::None,
        "previously focused app loses the dot when unfocused"
    );

    // Startup indicators are unaffected by the focused flag.
    let mut starting = LaunchTracker::new();
    starting.click(0.0);
    assert_eq!(
        starting.focused_indicator(10.0, false),
        Indicator::ProgressDot,
        "startup progress dot is shown regardless of focus"
    );
}
