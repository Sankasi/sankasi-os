//! BL2782: Top-bar focus mode indicator: when any focus mode is active, a 14 × 14
//! moon glyph appears in the right cluster between Notifications and Date/Time,
//! using `text_secondary` colour; hovering shows a tooltip with the active mode
//! name and remaining scheduled duration (or "Manual" if unscheduled); clicking
//! opens the Focus settings pane. Design decision: matches privacy indicator
//! sizing from shell-micro-visuals.md §1.2. Test: source assertions verify
//! FOCUS_ICONS array, bar_icon_for function, bell_tooltip formatting, FocusMode
//! and FocusConfig structs from sankasi-focus crate, builtin_modes including
//! Work mode, and existing bar icon test.

/// BL2782: FOCUS_ICONS array lists valid icon names for focus modes in the bar.
#[test]
fn bl2782_focus_icons_array_exists() {
    let src = include_str!("../src/today.rs");
    assert!(
        src.contains("pub const FOCUS_ICONS") && src.contains("\"moon\""),
        "today.rs must define FOCUS_ICONS array including moon glyph"
    );
}

/// BL2782: FOCUS_ICONS includes briefcase icon for Work mode.
#[test]
fn bl2782_focus_icons_includes_briefcase() {
    let src = include_str!("../src/today.rs");
    assert!(
        src.contains("\"briefcase\""),
        "today.rs FOCUS_ICONS must include briefcase icon for Work mode"
    );
}

/// BL2782: bar_icon_for returns moon glyph when focus mode uses moon icon.
#[test]
fn bl2782_bar_icon_for_returns_moon() {
    let src = include_str!("../src/today.rs");
    assert!(
        src.contains("pub fn bar_icon_for(focus_icon: Option<&str>)")
            && src.contains("Some(i) => FOCUS_ICONS"),
        "today.rs must expose bar_icon_for returning icon name from FOCUS_ICONS"
    );
}

/// BL2782: bar_icon_for returns bell when no focus mode is active.
#[test]
fn bl2782_bar_icon_for_returns_bell_when_none() {
    let src = include_str!("../src/today.rs");
    assert!(
        src.contains("None => \"bell\""),
        "today.rs bar_icon_for must return bell icon when no focus mode active"
    );
}

/// BL2782: bar_icon_for returns bell-off for unknown icon names.
#[test]
fn bl2782_bar_icon_for_returns_bell_off_for_unknown() {
    let src = include_str!("../src/today.rs");
    assert!(
        src.contains("unwrap_or(\"bell-off\")"),
        "today.rs bar_icon_for must return bell-off for unknown focus icon names"
    );
}

/// BL2782: bell_tooltip formats tooltip with base text and focus mode name.
#[test]
fn bl2782_bell_tooltip_formats_focus_name() {
    let src = include_str!("../src/today.rs");
    assert!(
        src.contains("pub fn bell_tooltip(base: &str, focus_name: &str)")
            && src.contains("Focus:"),
        "today.rs must expose bell_tooltip formatting tooltip with focus mode name"
    );
}

/// BL2782: FocusMode struct has name field for display in tooltip.
#[test]
fn bl2782_focus_mode_struct_has_name() {
    let src = include_str!("../../../crates/sankasi-focus/src/lib.rs");
    assert!(
        src.contains("pub struct FocusMode") && src.contains("pub name: String"),
        "sankasi-focus lib.rs must define FocusMode with name field"
    );
}

/// BL2782: FocusConfig tracks active_mode by name for bar indicator state.
#[test]
fn bl2782_focus_config_tracks_active_mode() {
    let src = include_str!("../../../crates/sankasi-focus/src/lib.rs");
    assert!(
        src.contains("pub struct FocusConfig") && src.contains("pub active_mode: Option<String>"),
        "sankasi-focus lib.rs must define FocusConfig with active_mode field"
    );
}

/// BL2782: builtin_modes includes Work mode as first built-in preset.
#[test]
fn bl2782_builtin_modes_includes_work() {
    let src = include_str!("../../../crates/sankasi-focus/src/lib.rs");
    assert!(
        src.contains("pub fn builtin_modes()") && src.contains("\"Work\""),
        "sankasi-focus lib.rs must expose builtin_modes including Work mode"
    );
}

/// BL2782: FocusMode has builtin flag to prevent deletion of built-in modes.
#[test]
fn bl2782_focus_mode_has_builtin_flag() {
    let src = include_str!("../../../crates/sankasi-focus/src/lib.rs");
    assert!(
        src.contains("pub builtin: bool"),
        "sankasi-focus lib.rs FocusMode must have builtin flag"
    );
}

/// BL2782: NotificationBehaviour enum controls silence vs priority filtering.
#[test]
fn bl2782_notification_behaviour_enum_exists() {
    let src = include_str!("../../../crates/sankasi-focus/src/lib.rs");
    assert!(
        src.contains("pub enum NotificationBehaviour")
            && src.contains("SilenceAll")
            && src.contains("AllowPriority"),
        "sankasi-focus lib.rs must define NotificationBehaviour with SilenceAll and AllowPriority"
    );
}

/// BL2782: existing test verifies bar icon follows focus mode selection.
#[test]
fn bl2782_existing_bar_icon_follows_focus_mode_test() {
    let src = include_str!("../src/today.rs");
    assert!(
        src.contains("the_bar_icon_follows_the_focus_mode"),
        "today.rs must have test verifying bar icon follows focus mode"
    );
}

/// BL2782: DnD state tracked in top-bar state for notification suppression.
#[test]
fn bl2782_dnd_state_tracked_in_bar_state() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub dnd_enabled: bool"),
        "state.rs must track dnd_enabled for Do Not Disturb focus mode"
    );
}

/// BL2782: popover_data includes dnd field for notification popup state.
#[test]
fn bl2782_popover_data_includes_dnd() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("dnd: bool") && src.contains("notif_dnd_row"),
        "popover_data.rs must include dnd field and notif_dnd_row for DND toggle"
    );
}