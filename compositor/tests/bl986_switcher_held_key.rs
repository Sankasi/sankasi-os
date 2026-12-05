//! BL986: Alt+Tab held-key switcher — holding Alt keeps the switcher open;
//! releasing Alt activates the selected window; headless test simulates
//! key-down/key-up sequence and asserts focus transfer.
//!
//! Evidence: Reviewer P2 switcher finding.
//! Spec: docs/design/look-and-feel.md §Switcher.

use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

/// Build a minimal compositor state with three windows for switcher tests.
fn desk() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "T".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        ..Default::default()
    });
    for id in 1..=3u64 {
        windows::add_window(
            &mut s,
            WindowId(id),
            format!("w{id}"),
            Rect { x: 0, y: 0, width: 800, height: 600 },
            format!("com.example.w{id}"),
        );
    }
    // Activate in order so MRU is [3, 2, 1]
    windows::activate(&mut s, WindowId(1));
    windows::activate(&mut s, WindowId(2));
    windows::activate(&mut s, WindowId(3));
    s
}

/// BL986: holding Alt keeps the switcher open across multiple Tab presses.
/// The switcher must remain active (not dismissed) while Alt is held, and
/// each Tab step advances the selection without committing.
#[test]
fn bl986_held_alt_keeps_switcher_open_across_steps() {
    let mut s = desk();

    // Simulate Alt held + first Tab press: opens switcher at index 1
    windows::switcher_step(&mut s, false, false);
    assert!(
        s.switcher.is_some(),
        "BL986: switcher must open on first Alt+Tab press"
    );
    assert_eq!(
        s.switcher.as_ref().unwrap().index,
        1,
        "BL986: first step selects second window in MRU order"
    );

    // Simulate continued Alt hold + second Tab press: advances to index 2
    windows::switcher_step(&mut s, false, false);
    assert!(
        s.switcher.is_some(),
        "BL986: switcher must stay open while Alt is held (second step)"
    );
    assert_eq!(
        s.switcher.as_ref().unwrap().index,
        2,
        "BL986: second step advances selection to third window"
    );

    // Simulate continued Alt hold + third Tab press: wraps to index 0
    windows::switcher_step(&mut s, false, false);
    assert!(
        s.switcher.is_some(),
        "BL986: switcher must stay open while Alt is held (third step, wrap)"
    );
    assert_eq!(
        s.switcher.as_ref().unwrap().index,
        0,
        "BL986: third step wraps selection back to first window"
    );
}

/// BL986: releasing Alt activates the currently selected window and closes
/// the switcher. Focus must transfer to the selected window ID.
#[test]
fn bl986_release_alt_activates_selected_and_closes_switcher() {
    let mut s = desk();

    // Open switcher and step to index 2 (third window in MRU = WindowId(1))
    windows::switcher_step(&mut s, false, false); // index 1
    windows::switcher_step(&mut s, false, false); // index 2

    let selected_id = s.switcher.as_ref().unwrap().order[2];
    assert_eq!(selected_id, WindowId(1), "precondition: index 2 is WindowId(1)");

    // Simulate Alt release: commit the switcher
    let committed = windows::switcher_commit(&mut s);

    assert_eq!(
        committed,
        Some(WindowId(1)),
        "BL986: releasing Alt must activate the selected window"
    );
    assert!(
        s.switcher.is_none(),
        "BL986: switcher must close after Alt release commits"
    );
}

/// BL986: focus transfer verification — after Alt release, the focused
/// window (most recently activated) must be the one that was selected in
/// the switcher, not the previously focused window.
#[test]
fn bl986_focus_transfers_to_selected_window_on_release() {
    let mut s = desk();

    // Current focus is WindowId(3) (last activated in desk())
    let pre_focus = windows::switcher_order(&s)[0];
    assert_eq!(pre_focus, WindowId(3), "precondition: focus starts on WindowId(3)");

    // Open switcher and step once to select WindowId(2)
    windows::switcher_step(&mut s, false, false);
    let selected = s.switcher.as_ref().unwrap().order[s.switcher.as_ref().unwrap().index];
    assert_eq!(selected, WindowId(2), "precondition: one step selects WindowId(2)");

    // Release Alt
    let committed = windows::switcher_commit(&mut s);
    assert_eq!(committed, Some(WindowId(2)), "BL986: commit returns selected window");

    // After commit, the MRU order must have WindowId(2) first (most recent)
    let post_order = windows::switcher_order(&s);
    assert_eq!(
        post_order[0],
        WindowId(2),
        "BL986: focus must transfer to selected window after Alt release"
    );
    assert_ne!(
        post_order[0], pre_focus,
        "BL986: focus must change from pre-switcher window"
    );
}

/// BL986: Escape during held-Alt cancels the switcher without transferring
/// focus. The previously focused window must remain focused.
#[test]
fn bl986_escape_during_held_alt_preserves_focus() {
    let mut s = desk();

    let pre_focus = windows::switcher_order(&s)[0];

    // Open switcher and step
    windows::switcher_step(&mut s, false, false);
    assert!(s.switcher.is_some(), "precondition: switcher is open");

    // Simulate Escape (cancel) instead of Alt release
    windows::switcher_cancel(&mut s);

    assert!(
        s.switcher.is_none(),
        "BL986: Escape must close the switcher"
    );

    let post_focus = windows::switcher_order(&s)[0];
    assert_eq!(
        post_focus, pre_focus,
        "BL986: focus must remain on original window after Escape"
    );
}