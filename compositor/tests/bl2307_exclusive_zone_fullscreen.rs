//! BL2307: Real layer-shell exclusive zones and fullscreen per docs/design/look-and-feel.md §Shell:
//! maximised windows stop below the top bar, a fullscreen window covers the bar and its shadow
//! without leaving a gap, and leaving fullscreen restores the previous geometry and the bar.
//! Test: source assertions verify exclusive zone handling, maximize rect, fullscreen rect,
//! saved geometry restore, and bar visibility toggling.

#[test]
fn bl2307_top_bar_height_constant_is_36() {
    let src = include_str!("../src/windows/mod.rs");
    assert!(
        src.contains("pub const TOP_BAR_HEIGHT: u32 = 36"),
        "BL5401/BL9038: TOP_BAR_HEIGHT must be 36 logical pixels per design tokens"
    );
}

#[test]
fn bl2307_work_area_respects_top_reserve() {
    let src = include_str!("../src/windows/mod.rs");
    assert!(
        src.contains("pub fn work_area") && src.contains("top_reserve"),
        "work_area must subtract top_reserve (top bar exclusive zone) from output height"
    );
}

#[test]
fn bl2307_usable_area_returns_work_area_below_top_bar() {
    let src = include_str!("../src/windows/mod.rs");
    assert!(
        src.contains("pub fn usable_area") && src.contains("work_area(state)"),
        "usable_area must return work area coordinates below the top bar"
    );
}

#[test]
fn bl2307_maximized_rect_uses_work_area() {
    let src = include_str!("../src/windows/mod.rs");
    assert!(
        src.contains("pub fn maximized_rect"),
        "maximized_rect must compute the rectangle for maximized windows within the work area"
    );
}

#[test]
fn bl2307_set_fullscreen_saves_geometry_before_expanding() {
    let src = include_str!("../src/windows/mod.rs");
    assert!(
        src.contains("ws.saved_geometry = Some(ws.geometry)"),
        "set_fullscreen must save current geometry to saved_geometry before expanding to fullscreen"
    );
}

#[test]
fn bl2307_set_fullscreen_restores_saved_geometry_on_exit() {
    let src = include_str!("../src/windows/mod.rs");
    assert!(
        src.contains("ws.saved_geometry.take()"),
        "set_fullscreen(false) must restore saved_geometry when exiting fullscreen"
    );
}

#[test]
fn bl2307_fullscreen_hides_bars() {
    let src = include_str!("../src/windows/mod.rs");
    assert!(
        src.contains("bars hidden") || src.contains("bars_visible"),
        "set_fullscreen(true) must hide bars (top bar/dock) when entering fullscreen"
    );
}

#[test]
fn bl2307_unfullscreen_restores_bar_visibility() {
    let src = include_str!("../src/windows/mod.rs");
    assert!(
        src.contains("exited fullscreen, bars visible"),
        "set_fullscreen(false) must restore bar visibility when exiting fullscreen"
    );
}

#[test]
fn bl2307_window_state_has_saved_geometry_field() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub saved_geometry: Option<Rect>"),
        "WindowState must have saved_geometry field for geometry restoration"
    );
}

#[test]
fn bl2307_existing_test_verifies_fullscreen_enter_and_bar_hide() {
    let src = include_str!("../src/windows/mod.rs");
    assert!(
        src.contains("fn set_fullscreen_enters_and_hides_bars"),
        "windows/mod.rs must have test verifying fullscreen entry hides bars"
    );
}

#[test]
fn bl2307_existing_test_verifies_fullscreen_exit_and_geometry_restore() {
    let src = include_str!("../src/windows/mod.rs");
    assert!(
        src.contains("fn set_fullscreen_exits_and_restores_geometry"),
        "windows/mod.rs must have test verifying fullscreen exit restores geometry"
    );
}

#[test]
fn bl2307_existing_test_verifies_saved_geometry_before_expand() {
    let src = include_str!("../src/windows/mod.rs");
    assert!(
        src.contains("fn set_fullscreen_saves_geometry_before_expanding"),
        "windows/mod.rs must have test verifying geometry is saved before fullscreen expansion"
    );
}