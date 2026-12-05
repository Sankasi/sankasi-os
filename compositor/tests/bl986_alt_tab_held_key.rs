//! BL986: Alt+Tab held-key switcher — holding Alt keeps the switcher open;
//! releasing Alt activates the selected window. Headless test simulates
//! key-down/key-up sequence and asserts focus transfer.
//!
//! Evidence: Reviewer P2 switcher finding.
//! Spec: docs/design/look-and-feel.md §Switcher.

use sankasi_compositor::state::{CompositorState, OutputConfig, WindowId};
use sankasi_compositor::windows;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL986-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Create a mapped window with the given app_id and title, returning its WindowId.
fn make_window(state: &mut CompositorState, app_id: &str, title: &str) -> WindowId {
    let id = WindowId(state.windows.len() as u64 + 1);
    let geom = sankasi_compositor::state::Rect {
        x: 0,
        y: 0,
        width: 800,
        height: 600,
    };
    sankasi_compositor::windows::add_window(
        state,
        id,
        title.to_string(),
        geom,
        app_id.to_string(),
    );
    id
}

/// BL986: pressing Alt+Tab opens the switcher and advances to the next window.
/// The switcher remains open (state.switcher is Some) while Alt is held.
#[test]
fn bl986_alt_tab_opens_switcher_and_stays_open() {
    let mut state = headless_state();
    let _w1 = make_window(&mut state, "app.a", "Window A");
    let _w2 = make_window(&mut state, "app.b", "Window B");
    let _w3 = make_window(&mut state, "app.c", "Window C");

    // Simulate Alt+Tab press (key-down): opens switcher and steps forward.
    windows::switcher_step(&mut state, false, false);

    assert!(
        state.switcher.is_some(),
        "BL986: switcher must be open after Alt+Tab key-down"
    );
    let sw = state.switcher.as_ref().unwrap();
    assert!(
        !sw.order.is_empty(),
        "BL986: switcher order must not be empty"
    );
    assert!(
        sw.index < sw.order.len(),
        "BL986: switcher index must be within bounds"
    );
}

/// BL986: pressing Tab again while Alt is held advances the selection
/// without closing the switcher.
#[test]
fn bl986_tab_while_alt_held_advances_selection() {
    let mut state = headless_state();
    let _w1 = make_window(&mut state, "app.a", "Window A");
    let _w2 = make_window(&mut state, "app.b", "Window B");
    let _w3 = make_window(&mut state, "app.c", "Window C");

    // First Alt+Tab: open switcher, select second window.
    windows::switcher_step(&mut state, false, false);
    let first_index = state.switcher.as_ref().unwrap().index;

    // Second Tab while Alt held: advance selection.
    windows::switcher_step(&mut state, false, false);

    assert!(
        state.switcher.is_some(),
        "BL986: switcher must remain open while Alt is held"
    );
    let second_index = state.switcher.as_ref().unwrap().index;
    assert_ne!(
        first_index, second_index,
        "BL986: Tab while Alt held must advance the selection index"
    );
}

/// BL986: releasing Alt (commit) activates the selected window and closes
/// the switcher. Focus must transfer to the window at the current index.
#[test]
fn bl986_alt_release_commits_and_transfers_focus() {
    let mut state = headless_state();
    let w1 = make_window(&mut state, "app.a", "Window A");
    let _w2 = make_window(&mut state, "app.b", "Window B");
    let _w3 = make_window(&mut state, "app.c", "Window C");

    // Focus starts on w1.
    state.focused_window = Some(w1);

    // Alt+Tab: open switcher, select next window.
    windows::switcher_step(&mut state, false, false);
    assert!(state.switcher.is_some());

    // Record which window is currently selected in the switcher.
    let selected_id = state.switcher.as_ref().unwrap().order
        [state.switcher.as_ref().unwrap().index];

    // Alt release: commit the switcher.
    let committed = windows::switcher_commit(&mut state);

    assert!(
        state.switcher.is_none(),
        "BL986: switcher must be closed after Alt release (commit)"
    );
    assert_eq!(
        committed,
        Some(selected_id),
        "BL986: commit must return the selected window id"
    );
    assert_eq!(
        state.focused_window,
        Some(selected_id),
        "BL986: focus must transfer to the selected window after Alt release"
    );
    // The focused window should NOT be the original one (unless there's only 1 window).
    assert_ne!(
        state.focused_window,
        Some(w1),
        "BL986: focus must have moved away from the original window"
    );
}

/// BL986: Escape while Alt is held cancels the switcher without changing focus.
#[test]
fn bl986_escape_cancels_without_focus_change() {
    let mut state = headless_state();
    let w1 = make_window(&mut state, "app.a", "Window A");
    let _w2 = make_window(&mut state, "app.b", "Window B");

    state.focused_window = Some(w1);

    // Alt+Tab: open switcher.
    windows::switcher_step(&mut state, false, false);
    assert!(state.switcher.is_some());

    // Escape: cancel.
    windows::switcher_cancel(&mut state);

    assert!(
        state.switcher.is_none(),
        "BL986: switcher must be closed after Escape"
    );
    assert_eq!(
        state.focused_window,
        Some(w1),
        "BL986: focus must remain on the original window after cancel"
    );
}

/// BL986: full key sequence simulation — Alt down, Tab, Tab, Alt up — walks
/// through multiple windows and lands on the correct one.
#[test]
fn bl986_full_key_sequence_transfers_focus_correctly() {
    let mut state = headless_state();
    let w1 = make_window(&mut state, "app.a", "Window A");
    let _w2 = make_window(&mut state, "app.b", "Window B");
    let _w3 = make_window(&mut state, "app.c", "Window C");

    state.focused_window = Some(w1);

    // Alt down + Tab: open switcher, select w2 (index 1 in MRU order).
    windows::switcher_step(&mut state, false, false);
    assert!(state.switcher.is_some(), "switcher must be open after first Tab");

    // Tab again while Alt held: advance to w3.
    windows::switcher_step(&mut state, false, false);
    assert!(state.switcher.is_some(), "switcher must stay open after second Tab");

    let selected_after_two_tabs = state.switcher.as_ref().unwrap().order
        [state.switcher.as_ref().unwrap().index];

    // Alt up: commit.
    let committed = windows::switcher_commit(&mut state);

    assert!(
        state.switcher.is_none(),
        "BL986: switcher must close on Alt release"
    );
    assert_eq!(
        committed,
        Some(selected_after_two_tabs),
        "BL986: committed window must match the selection after two Tabs"
    );
    assert_eq!(
        state.focused_window,
        Some(selected_after_two_tabs),
        "BL986: focus must land on the window selected after two Tabs"
    );
}

/// BL986: Shift+Tab while Alt is held moves selection backwards.
#[test]
fn bl986_shift_tab_while_alt_held_moves_backwards() {
    let mut state = headless_state();
    let _w1 = make_window(&mut state, "app.a", "Window A");
    let _w2 = make_window(&mut state, "app.b", "Window B");
    let _w3 = make_window(&mut state, "app.c", "Window C");

    // Alt+Tab forward twice to get to index 2.
    windows::switcher_step(&mut state, false, false);
    windows::switcher_step(&mut state, false, false);
    let forward_index = state.switcher.as_ref().unwrap().index;

    // Shift+Tab (back=true): move backwards.
    windows::switcher_step(&mut state, true, false);
    let backward_index = state.switcher.as_ref().unwrap().index;

    assert_ne!(
        forward_index, backward_index,
        "BL986: Shift+Tab must move selection backwards"
    );
    assert!(
        state.switcher.is_some(),
        "BL986: switcher must remain open during Shift+Tab"
    );
}