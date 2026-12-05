//! BL3530: Calendar Preferences sheet — Ctrl+, opens a preferences surface with 360 ms slow slide
//! animation per look-and-feel.md §9. The sheet is a placeholder until design designs what it holds.

/// BL3530: CalendarUi has prefs_open field for tracking preferences sheet state.
#[test]
fn bl3530_calendar_prefs_open_field() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub prefs_open: bool"),
        "BL3530: CalendarUi must have prefs_open field"
    );
}

/// BL3530: CalendarUi has prefs_anim_start field for slide animation timing.
#[test]
fn bl3530_calendar_prefs_anim_start_field() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub prefs_anim_start: Option<u64>"),
        "BL3530: CalendarUi must have prefs_anim_start field"
    );
}

/// BL3530: PREFS_SHEET_MS constant is 360 (slow token per look-and-feel.md §9).
#[test]
fn bl3530_calendar_prefs_sheet_ms_constant() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub const PREFS_SHEET_MS: u64 = 360"),
        "BL3530: PREFS_SHEET_MS must be 360 ms (slow token)"
    );
}

/// BL3530: prefs_sheet_progress function exists for animation easing.
#[test]
fn bl3530_calendar_prefs_sheet_progress_fn() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub fn prefs_sheet_progress(elapsed_ms: u64, reduce_motion: bool) -> f32"),
        "BL3530: prefs_sheet_progress function must exist"
    );
}

/// BL3530: Ctrl+, (keycode 57) toggles the preferences sheet in chord handler.
#[test]
fn bl3530_calendar_ctrl_comma_toggles_prefs() {
    let src = include_str!("../src/ui.rs");
    // Find the chord function and verify keycode 57 maps to prefs_open toggle
    let chord_idx = src.find("pub fn chord(").expect("chord function must exist");
    let chord_end = src[chord_idx..].find("\n    }").unwrap_or(800);
    let body = &src[chord_idx..chord_idx + chord_end];
    assert!(
        body.contains("57") && body.contains("prefs_open"),
        "BL3530: Ctrl+, (keycode 57) must toggle prefs_open in chord handler"
    );
}

/// BL3530: Escape closes the preferences sheet before other ESC handlers.
#[test]
fn bl3530_calendar_escape_closes_prefs() {
    let src = include_str!("../src/ui.rs");
    let esc_idx = src.find("pub fn escape(&mut self)").expect("escape function must exist");
    let context_end = (esc_idx + 400).min(src.len());
    let context = &src[esc_idx..context_end];
    assert!(
        context.contains("prefs_open"),
        "BL3530: Escape must close prefs sheet before other ESC handlers"
    );
}

/// BL3530: draw function renders the Calendar Preferences sheet overlay when prefs_open.
#[test]
fn bl3530_calendar_draws_prefs_sheet() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("Calendar Preferences") && src.contains("prefs_open"),
        "BL3530: draw must render Calendar Preferences sheet when prefs_open"
    );
}

/// BL3530: prefs sheet uses slide-up animation from bottom.
#[test]
fn bl3530_calendar_prefs_slide_animation() {
    let src = include_str!("../src/ui.rs");
    let idx = src.find("BL3530: draw the Preferences sheet").expect("prefs draw block must exist");
    let context_end = (idx + 800).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("prefs_sheet_progress") && context.contains("from_y"),
        "BL3530: prefs sheet must use slide-up animation"
    );
}

/// BL3530: prefs sheet uses surface.popover token for panel background.
#[test]
fn bl3530_calendar_prefs_panel_material() {
    let src = include_str!("../src/ui.rs");
    let idx = src.find("BL3530: draw the Preferences sheet").expect("prefs draw block must exist");
    let context_end = (idx + 1200).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("surface.popover"),
        "BL3530: prefs sheet must use material.sheet (surface.popover)"
    );
}

/// BL3530: prefs sheet constructor initializes prefs_open to false.
#[test]
fn bl3530_calendar_new_initializes_prefs_false() {
    let src = include_str!("../src/ui.rs");
    let new_idx = src.find("pub fn new(store:").expect("new constructor must exist");
    let new_end = src[new_idx..].find("\n    }").unwrap_or(1000);
    let body = &src[new_idx..new_idx + new_end];
    assert!(
        body.contains("prefs_open: false"),
        "BL3530: CalendarUi::new must initialize prefs_open to false"
    );
}

/// BL3530: prefs sheet comment references BL3530.
#[test]
fn bl3530_calendar_documented() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.matches("BL3530").count() >= 5,
        "BL3530: ui.rs must document BL3530 in prefs sheet code (found {} references)",
        src.matches("BL3530").count()
    );
}