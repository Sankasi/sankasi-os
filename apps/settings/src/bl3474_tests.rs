//! BL3474: the preview is the spec's: 120 x 120 with the `md` radius, a miniature window that opens over `base`, holds 600 ms, closes over
//! `base`, pauses 360 ms; static with the "Reduced" label under Reduce Motion; a toggle changes the very next frame.
use super::*;

#[test]
fn bl3474_the_geometry_and_the_cycle_are_the_specs() {
    assert_eq!((SIZE, RADIUS_ROLE, PADDING), (120, "md", 16));
    assert_eq!((WINDOW_W, WINDOW_H, WINDOW_RADIUS_ROLE), (64, 48, "sm"));
    assert_eq!(base_ms(), 220.0, "the shell window-open token");
    assert_eq!(cycle_ms(), 1400.0, "220 + 600 + 220 + 360");
    assert_eq!((HOLD_MS, PAUSE_MS), (600.0, 360.0));
}

#[test]
fn bl3474_with_motion_on_the_window_opens_holds_closes_and_pauses() {
    let f = |t: f64| frame(t, false);
    // the start: scale 0.96, opacity 0
    assert_eq!(f(0.0), Frame { scale: START_SCALE, opacity: 0.0, reduced_label: false });
    // over base: it grows and appears (the standard curve), and is whole at 220 ms
    let mid = f(110.0);
    assert!(mid.scale > START_SCALE && mid.scale < 1.0 && mid.opacity > 0.0 && mid.opacity < 1.0, "{mid:?}");
    assert_eq!(f(220.0), Frame { scale: 1.0, opacity: 1.0, reduced_label: false });
    // the 600 ms hold
    for t in [221.0, 500.0, 819.0] {
        assert_eq!(f(t), Frame { scale: 1.0, opacity: 1.0, reduced_label: false }, "held at {t}");
    }
    // back over base: 820..1040
    let back = f(930.0);
    assert!(back.scale > START_SCALE && back.scale < 1.0 && back.opacity > 0.0 && back.opacity < 1.0, "{back:?}");
    assert!((f(1040.0).opacity - 0.0).abs() < 1e-6 && (f(1040.0).scale - START_SCALE).abs() < 1e-6);
    // the 360 ms pause at the start state
    for t in [1041.0, 1200.0, 1399.0] {
        assert_eq!(f(t), Frame { scale: START_SCALE, opacity: 0.0, reduced_label: false }, "paused at {t}");
    }
    // and it repeats every 1.4 s
    for t in [0.0, 50.0, 300.0, 900.0, 1300.0] {
        assert_eq!(f(t), f(t + 1400.0));
        assert_eq!(f(t), f(t + 7.0 * 1400.0));
    }
    assert!(animating(false));
}

#[test]
fn bl3474_with_reduce_motion_the_window_stands_still_at_its_end_and_says_so() {
    for t in [0.0, 110.0, 500.0, 930.0, 1300.0, 99_999.0] {
        assert_eq!(frame(t, true), Frame { scale: 1.0, opacity: 1.0, reduced_label: true }, "static at {t}");
    }
    assert_eq!(REDUCED_LABEL, "Reduced");
    assert!(!animating(true), "nothing to redraw while it is static");
}

#[test]
fn bl3474_a_toggle_changes_the_very_next_frame_with_no_catching_up() {
    // the same instant, the other setting: a different picture at once, in either direction
    for t in [0.0, 80.0, 400.0, 930.0, 1200.0] {
        let on = frame(t, false);
        let off = frame(t, true);
        if (on.scale, on.opacity) != (1.0, 1.0) {
            assert_ne!(on, off, "t={t}: the preview changes when Reduce Motion is switched on");
        }
        assert!(off.reduced_label && !on.reduced_label);
    }
    // within the instant token: one frame (the setting is read per frame), well inside 80 ms
    let t = std::time::Instant::now();
    let _ = frame(300.0, true);
    assert!(t.elapsed() < std::time::Duration::from_millis(80));
}
