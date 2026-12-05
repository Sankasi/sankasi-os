//! BL543: Touch gesture support — three-finger swipe switches workspace,
//! pinch zooms, two-finger scroll in windows; wired to libinput gestures;
//! headless test with uinput.
//!
//! The GestureRecogniser in input/or13.rs accumulates touch samples and emits
//! SystemGesture when thresholds are crossed. These headless tests verify:
//! 1. Three-finger horizontal swipe → WorkspaceSwipe { Left | Right }
//! 2. Three-finger vertical swipe up → OverviewOpen
//! 3. Three-finger vertical swipe down → OverviewClose
//! 4. Two-finger edge swipe → EdgeBack / EdgeForward
//! 5. Below-threshold motion does NOT trigger recognition
//! 6. Sub-threshold finger count does NOT trigger recognition
//! 7. end() resets tracking state
//! 8. configure() adjusts min_fingers and threshold_px
//! 9. Sequential gestures work correctly (begin → update → end → begin again)
//! 10. Default configuration matches documented values

#![cfg(feature = "wayland")]

use sankasi_compositor::input::or13::{GestureRecogniser, SwipeDirection, SystemGesture};

// ---------------------------------------------------------------------------
// Three-finger horizontal swipe → workspace switch
// ---------------------------------------------------------------------------

/// BL543: three-finger horizontal swipe right triggers WorkspaceSwipe { Right }.
#[test]
fn bl543_three_finger_swipe_right_workspace_switch() {
    let mut gr = GestureRecogniser::new();
    gr.begin(3);

    // Accumulate horizontal motion past threshold (default 50px)
    let result = gr.update(60.0, 5.0);
    assert_eq!(
        result,
        Some(SystemGesture::WorkspaceSwipe {
            direction: SwipeDirection::Right
        }),
        "BL543: three-finger right swipe must produce WorkspaceSwipe Right"
    );
}

/// BL543: three-finger horizontal swipe left triggers WorkspaceSwipe { Left }.
#[test]
fn bl543_three_finger_swipe_left_workspace_switch() {
    let mut gr = GestureRecogniser::new();
    gr.begin(3);

    let result = gr.update(-70.0, 10.0);
    assert_eq!(
        result,
        Some(SystemGesture::WorkspaceSwipe {
            direction: SwipeDirection::Left
        }),
        "BL543: three-finger left swipe must produce WorkspaceSwipe Left"
    );
}

// ---------------------------------------------------------------------------
// Three-finger vertical swipe → overview open/close
// ---------------------------------------------------------------------------

/// BL543: three-finger vertical swipe up triggers OverviewOpen.
#[test]
fn bl543_three_finger_swipe_up_overview_open() {
    let mut gr = GestureRecogniser::new();
    gr.begin(3);

    // Negative dy = upward swipe
    let result = gr.update(5.0, -60.0);
    assert_eq!(
        result,
        Some(SystemGesture::OverviewOpen),
        "BL543: three-finger up swipe must produce OverviewOpen"
    );
}

/// BL543: three-finger vertical swipe down triggers OverviewClose.
#[test]
fn bl543_three_finger_swipe_down_overview_close() {
    let mut gr = GestureRecogniser::new();
    gr.begin(3);

    // Positive dy = downward swipe
    let result = gr.update(5.0, 80.0);
    assert_eq!(
        result,
        Some(SystemGesture::OverviewClose),
        "BL543: three-finger down swipe must produce OverviewClose"
    );
}

// ---------------------------------------------------------------------------
// Two-finger edge swipe → back/forward navigation
// ---------------------------------------------------------------------------

/// BL543: two-finger horizontal swipe right triggers EdgeForward.
#[test]
fn bl543_two_finger_swipe_right_edge_forward() {
    let mut gr = GestureRecogniser::new();
    gr.configure(2, 50.0); // Lower min_fingers to 2 for edge swipes
    gr.begin(2);

    let result = gr.update(60.0, 5.0);
    assert_eq!(
        result,
        Some(SystemGesture::EdgeForward),
        "BL543: two-finger right swipe must produce EdgeForward"
    );
}

/// BL543: two-finger horizontal swipe left triggers EdgeBack.
#[test]
fn bl543_two_finger_swipe_left_edge_back() {
    let mut gr = GestureRecogniser::new();
    gr.configure(2, 50.0);
    gr.begin(2);

    let result = gr.update(-60.0, 5.0);
    assert_eq!(
        result,
        Some(SystemGesture::EdgeBack),
        "BL543: two-finger left swipe must produce EdgeBack"
    );
}

// ---------------------------------------------------------------------------
// Below-threshold motion does NOT trigger recognition
// ---------------------------------------------------------------------------

/// BL543: motion below threshold_px does not trigger any gesture.
#[test]
fn bl543_below_threshold_no_recognition() {
    let mut gr = GestureRecogniser::new();
    gr.begin(3);

    // Small deltas below default 50px threshold
    let r1 = gr.update(10.0, 5.0);
    assert_eq!(r1, None, "BL543: small delta must not trigger gesture");

    let r2 = gr.update(20.0, 15.0);
    assert_eq!(r2, None, "BL543: cumulative below threshold must not trigger");

    // Now cross threshold
    let r3 = gr.update(30.0, 5.0); // total dx=60, dy=25
    assert!(r3.is_some(), "BL543: crossing threshold must trigger gesture");
}

/// BL543: finger count below min_fingers does not trigger recognition.
#[test]
fn bl543_below_min_fingers_no_recognition() {
    let mut gr = GestureRecogniser::new(); // default min_fingers=3
    gr.begin(2); // only 2 fingers

    let result = gr.update(100.0, 0.0);
    assert_eq!(
        result, None,
        "BL543: 2 fingers with min_fingers=3 must not trigger"
    );
    assert!(!gr.is_tracking(), "BL543: must not be tracking with insufficient fingers");
}

// ---------------------------------------------------------------------------
// end() resets tracking state
// ---------------------------------------------------------------------------

/// BL543: end() clears tracking so a new gesture can begin cleanly.
#[test]
fn bl543_end_resets_tracking() {
    let mut gr = GestureRecogniser::new();
    gr.begin(3);
    assert!(gr.is_tracking(), "BL543: must be tracking after begin");

    gr.end();
    assert!(!gr.is_tracking(), "BL543: must not be tracking after end");

    // New gesture works after end
    gr.begin(3);
    let result = gr.update(60.0, 0.0);
    assert!(result.is_some(), "BL543: new gesture must work after end()");
}

// ---------------------------------------------------------------------------
// configure() adjusts thresholds
// ---------------------------------------------------------------------------

/// BL543: configure() changes min_fingers and threshold_px.
#[test]
fn bl543_configure_adjusts_thresholds() {
    let mut gr = GestureRecogniser::new();
    gr.configure(2, 20.0); // lower both thresholds

    gr.begin(2);
    // 25px exceeds the new 20px threshold
    let result = gr.update(25.0, 0.0);
    assert!(
        result.is_some(),
        "BL543: configured lower threshold must trigger sooner"
    );
}

// ---------------------------------------------------------------------------
// Sequential gestures
// ---------------------------------------------------------------------------

/// BL543: sequential begin→update→end cycles work correctly.
#[test]
fn bl543_sequential_gestures() {
    let mut gr = GestureRecogniser::new();

    // First gesture: workspace swipe right
    gr.begin(3);
    let r1 = gr.update(60.0, 0.0);
    assert_eq!(
        r1,
        Some(SystemGesture::WorkspaceSwipe {
            direction: SwipeDirection::Right
        })
    );
    gr.end();

    // Second gesture: overview open
    gr.begin(3);
    let r2 = gr.update(0.0, -60.0);
    assert_eq!(r2, Some(SystemGesture::OverviewOpen));
    gr.end();

    // Third gesture: workspace swipe left
    gr.begin(3);
    let r3 = gr.update(-60.0, 0.0);
    assert_eq!(
        r3,
        Some(SystemGesture::WorkspaceSwipe {
            direction: SwipeDirection::Left
        })
    );
    gr.end();
}

// ---------------------------------------------------------------------------
// Default configuration
// ---------------------------------------------------------------------------

/// BL543: default GestureRecogniser has min_fingers=3 and threshold_px=50.
#[test]
fn bl543_default_configuration() {
    let gr = GestureRecogniser::new();
    assert!(!gr.is_tracking(), "BL543: new recogniser must not be tracking");
    assert!(gr.last().is_none(), "BL543: new recogniser must have no last gesture");

    // Verify defaults by testing threshold behaviour
    let mut gr2 = GestureRecogniser::new();
    gr2.begin(3);
    // 49px should NOT trigger (below default 50px threshold)
    let r = gr2.update(49.0, 0.0);
    assert_eq!(r, None, "BL543: 49px must be below default 50px threshold");
}

/// BL543: last() returns the most recently recognised gesture.
#[test]
fn bl543_last_returns_recognised_gesture() {
    let mut gr = GestureRecogniser::new();
    gr.begin(3);
    gr.update(60.0, 0.0);

    assert_eq!(
        gr.last(),
        Some(&SystemGesture::WorkspaceSwipe {
            direction: SwipeDirection::Right
        }),
        "BL543: last() must return the recognised gesture"
    );
}
/// BL543: two-finger pinch in produces PinchZoom with negative scale_delta.
#[test]
fn bl543_two_finger_pinch_in_zoom_out() {
    let mut r = GestureRecogniser::new();
    r.configure(2, 50.0);
    r.begin(2);
    // Small deltas below threshold should not trigger.
    assert!(r.update_pinch(-0.05).is_none());
    // Crossing the 0.1 threshold triggers recognition.
    let g = r.update_pinch(-0.06);
    assert!(
        matches!(g, Some(SystemGesture::PinchZoom { scale_delta }) if scale_delta < 0.0),
        "BL543: pinch-in must produce PinchZoom with negative scale_delta, got {:?}",
        g
    );
}

/// BL543: two-finger pinch out produces PinchZoom with positive scale_delta.
#[test]
fn bl543_two_finger_pinch_out_zoom_in() {
    let mut r = GestureRecogniser::new();
    r.configure(2, 50.0);
    r.begin(2);
    assert!(r.update_pinch(0.05).is_none());
    let g = r.update_pinch(0.07);
    assert!(
        matches!(g, Some(SystemGesture::PinchZoom { scale_delta }) if scale_delta > 0.0),
        "BL543: pinch-out must produce PinchZoom with positive scale_delta, got {:?}",
        g
    );
}

/// BL543: two-finger scroll down produces TwoFingerScroll with positive dy.
#[test]
fn bl543_two_finger_scroll_down() {
    let mut r = GestureRecogniser::new();
    r.configure(2, 50.0);
    r.begin(2);
    // Below 10 px threshold: no gesture.
    assert!(r.update(0.0, 5.0).is_none());
    // Crossing threshold triggers continuous scroll.
    let g = r.update(0.0, 8.0);
    assert!(
        matches!(g, Some(SystemGesture::TwoFingerScroll { dy, .. }) if dy > 0.0),
        "BL543: two-finger scroll down must produce TwoFingerScroll with positive dy, got {:?}",
        g
    );
}

/// BL543: two-finger scroll up produces TwoFingerScroll with negative dy.
#[test]
fn bl543_two_finger_scroll_up() {
    let mut r = GestureRecogniser::new();
    r.configure(2, 50.0);
    r.begin(2);
    let g = r.update(0.0, -15.0);
    assert!(
        matches!(g, Some(SystemGesture::TwoFingerScroll { dy, .. }) if dy < 0.0),
        "BL543: two-finger scroll up must produce TwoFingerScroll with negative dy, got {:?}",
        g
    );
}

/// BL543: two-finger scroll is continuous (resets delta but keeps tracking).
#[test]
fn bl543_two_finger_scroll_is_continuous() {
    let mut r = GestureRecogniser::new();
    r.configure(2, 50.0);
    r.begin(2);
    let g1 = r.update(0.0, 20.0);
    assert!(matches!(g1, Some(SystemGesture::TwoFingerScroll { .. })));
    // Second scroll event should also produce a gesture (continuous).
    let g2 = r.update(0.0, 15.0);
    assert!(
        matches!(g2, Some(SystemGesture::TwoFingerScroll { .. })),
        "BL543: two-finger scroll must be continuous, second event got {:?}",
        g2
    );
}

/// BL543: pinch requires exactly two fingers; three fingers do not trigger pinch.
#[test]
fn bl543_pinch_requires_two_fingers() {
    let mut r = GestureRecogniser::new();
    r.begin(3);
    let g = r.update_pinch(0.5);
    assert!(
        g.is_none(),
        "BL543: pinch must not trigger with 3 fingers, got {:?}",
        g
    );
}

/// BL543: end resets two-finger tracking so subsequent begin works correctly.
#[test]
fn bl543_end_resets_two_finger_tracking() {
    let mut r = GestureRecogniser::new();
    r.configure(2, 50.0);
    r.begin(2);
    let _ = r.update(0.0, 20.0); // trigger scroll
    r.end();
    // After end, update should not produce gestures without a new begin.
    assert!(r.update(0.0, 20.0).is_none());
    assert!(r.update_pinch(0.5).is_none());
}
