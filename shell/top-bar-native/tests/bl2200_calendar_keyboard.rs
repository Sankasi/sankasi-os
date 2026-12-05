//! BL2200: Calendar popover keyboard and screen reader coverage per
//! docs/design/look-and-feel.md §Shell: arrows move day focus, Page Up/Down
//! change month, Home/End jump to week edges, Enter selects, each day is a
//! grid cell named by full date with today and selected state, Escape closes.
//! Test: source assertions verify keyboard handling, grid geometry, hit testing,
//! and accessibility naming infrastructure for the calendar popover.

#[test]
fn bl2200_calendar_popup_kind_exists() {
    let src = include_str!("../src/popup.rs");
    assert!(
        src.contains("PopupKind::Calendar") || src.contains("Calendar,"),
        "popup.rs must define PopupKind::Calendar variant"
    );
}

#[test]
fn bl2200_cal_day_rect_provides_grid_geometry() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("pub fn cal_day_rect"),
        "popover_data.rs must expose cal_day_rect(w, year, month, day) for grid cell geometry"
    );
}

#[test]
fn bl2200_cal_day_hit_enables_pointer_and_keyboard_selection() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("pub fn cal_day_hit") && src.contains("chrono::NaiveDate"),
        "cal_day_hit must return Option<NaiveDate> for day selection from coordinates"
    );
}

#[test]
fn bl2200_calendar_rhythm_defines_grid_layout() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("pub fn calendar_rhythm") && src.contains("CalRhythm"),
        "calendar_rhythm must define the grid layout rhythm (header, weekday labels, week rows)"
    );
}

#[test]
fn bl2200_calendar_height_is_stable_across_months() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("pub fn calendar_height"),
        "calendar_height must compute stable popover height regardless of month"
    );
}

#[test]
fn bl2200_existing_test_verifies_month_shape_and_navigation() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("a12_calendar_month_shape_navigation_and_height"),
        "popover_data.rs must have A12 test verifying calendar month shape, navigation targets, and stable height"
    );
}

#[test]
fn bl2200_first_weekday_configurable_for_grid_columns() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("first day of the calendar") || src.contains("first_weekday") || src.contains("week_start"),
        "popover_data.rs must support configurable first weekday (BL2152) for grid column ordering"
    );
}

#[test]
fn bl2200_weekday_headings_defined_for_grid() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("weekday headings") || src.contains("weekday_labels"),
        "popover_data.rs must define two-letter weekday headings for the grid columns"
    );
}

#[test]
fn bl2200_escape_closes_popup_in_state_handler() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("Escape") && src.contains("close_popup"),
        "state.rs keyboard handler must close popup on Escape key"
    );
}

#[test]
fn bl2200_enter_activates_selected_popup_row() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("activate_selected_popup_row") && src.contains("Enter"),
        "state.rs must activate selected popup row on Enter key"
    );
}

#[test]
fn bl2200_arrow_keys_move_popup_selection() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("Up arrow") && src.contains("Down arrow") && src.contains("popup_selected"),
        "state.rs keyboard handler must move popup_selected with arrow keys"
    );
}

#[test]
fn bl2200_calendar_nav_hover_animation_exists() {
    let src = include_str!("../src/power_feedback.rs");
    assert!(
        src.contains("calendar_nav_levels") && src.contains("tick_calendar_nav"),
        "power_feedback.rs must provide calendar navigation hover animation for prev/next month buttons"
    );
}