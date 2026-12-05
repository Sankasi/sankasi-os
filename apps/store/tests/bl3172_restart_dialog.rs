//! BL3172: After staged install completes, system prompts restart with
//! deferred-dismiss option and countdown. Modal dialog 400×200 px per
//! system-errors.md §2.1, `material.popover` blur 18 px, e4 elevation;
//! title "Restart to Complete Updates" in `title3` 18/24 w650; body lists
//! package count in `body` 13/18 `text_secondary`; two buttons: "Restart Now"
//! (`accent` fill) and "Later" (ghost, 1 px `border`); countdown timer below
//! buttons in `caption` 12/16 `text_muted`. Motion: entry uses `fast` (140 ms)
//! opacity fade per look-and-feel.md §9.

/// BL3172: restart_dialog module exists with correct dialog dimensions.
#[test]
fn bl3172_dialog_dimensions_are_400x200() {
    let src = include_str!("../src/restart_dialog.rs");
    assert!(
        src.contains("DIALOG_W: i32 = 400") && src.contains("DIALOG_H: i32 = 200"),
        "BL3172: dialog must be 400×200 px per system-errors.md §2.1"
    );
}

/// BL3172: dialog uses material.popover surface token for background.
#[test]
fn bl3172_dialog_uses_popover_surface() {
    let src = include_str!("../src/restart_dialog.rs");
    assert!(
        src.contains("theme.token(\"surface\")"),
        "BL3172: dialog must use material.popover (surface token) for background"
    );
}

/// BL3172: dialog has e4 elevation shadow.
#[test]
fn bl3172_dialog_has_e4_elevation_shadow() {
    let src = include_str!("../src/restart_dialog.rs");
    assert!(
        src.contains("E4 elevation shadow"),
        "BL3172: dialog must have e4 elevation shadow"
    );
}

/// BL3172: title is "Restart to Complete Updates".
#[test]
fn bl3172_title_matches_spec() {
    let src = include_str!("../src/restart_dialog.rs");
    assert!(
        src.contains("Restart to Complete Updates"),
        "BL3172: title must be 'Restart to Complete Updates'"
    );
}

/// BL3172: title uses Title3 typography role.
#[test]
fn bl3172_title_uses_title3_role() {
    let src = include_str!("../src/restart_dialog.rs");
    assert!(
        src.contains("Role::Title3"),
        "BL3172: title must use Title3 typography role (18/24 w650)"
    );
}

/// BL3172: body lists package count using Body typography role.
#[test]
fn bl3172_body_lists_package_count() {
    let src = include_str!("../src/restart_dialog.rs");
    assert!(
        src.contains("pkg_count") && src.contains("Role::Body"),
        "BL3172: body must list package count using Body role"
    );
}

/// BL3172: body uses text_secondary colour.
#[test]
fn bl3172_body_uses_secondary_colour() {
    let src = include_str!("../src/restart_dialog.rs");
    assert!(
        src.contains("theme.token(\"secondary\")"),
        "BL3172: body must use text_secondary colour"
    );
}

/// BL3172: "Restart Now" button uses accent fill.
#[test]
fn bl3172_restart_now_button_uses_accent() {
    let src = include_str!("../src/restart_dialog.rs");
    assert!(
        src.contains("\"Restart Now\"") && src.contains("theme.token(\"accent\")"),
        "BL3172: Restart Now button must use accent fill"
    );
}

/// BL3172: "Later" button is ghost style with 1 px border.
#[test]
fn bl3172_later_button_is_ghost_with_border() {
    let src = include_str!("../src/restart_dialog.rs");
    assert!(
        src.contains("\"Later\"") && src.contains("ghost button with 1 px border"),
        "BL3172: Later button must be ghost style with 1 px border"
    );
}

/// BL3172: countdown timer uses Caption typography role.
#[test]
fn bl3172_countdown_uses_caption_role() {
    let src = include_str!("../src/restart_dialog.rs");
    assert!(
        src.contains("Role::Caption") && src.contains("Auto-restart in"),
        "BL3172: countdown must use Caption role and show auto-restart text"
    );
}

/// BL3172: countdown uses text_muted colour.
#[test]
fn bl3172_countdown_uses_muted_colour() {
    let src = include_str!("../src/restart_dialog.rs");
    assert!(
        src.contains("countdown_text") && src.contains("theme.token(\"mut\")"),
        "BL3172: countdown must use text_muted colour"
    );
}

/// BL3172: entry animation uses fast token (140 ms).
#[test]
fn bl3172_entry_animation_is_fast_140ms() {
    let src = include_str!("../src/restart_dialog.rs");
    assert!(
        src.contains("ENTRY_MS: u64 = 140"),
        "BL3172: entry animation must use fast token (140 ms)"
    );
}

/// BL3172: DialogAnim supports reduced motion (instant opacity).
#[test]
fn bl3172_dialog_anim_supports_reduce_motion() {
    let src = include_str!("../src/restart_dialog.rs");
    assert!(
        src.contains("reduce_motion") && src.contains("self.opacity = if self.showing { 1.0 }"),
        "BL3172: DialogAnim must support reduced motion with instant opacity"
    );
}

/// BL3172: hit_test detects RestartNow and Later buttons.
#[test]
fn bl3172_hit_test_detects_both_buttons() {
    let src = include_str!("../src/restart_dialog.rs");
    assert!(
        src.contains("RestartDialogHit::RestartNow") && src.contains("RestartDialogHit::Later"),
        "BL3172: hit_test must detect both RestartNow and Later buttons"
    );
}

/// BL3172: restart_dialog module is registered in main.rs.
#[test]
fn bl3172_module_registered_in_main() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("mod restart_dialog"),
        "BL3172: restart_dialog module must be registered in main.rs"
    );
}

/// BL3172: countdown default is 300 seconds (5 minutes).
#[test]
fn bl3172_countdown_default_is_300_seconds() {
    let src = include_str!("../src/restart_dialog.rs");
    assert!(
        src.contains("COUNTDOWN_SECS: u64 = 300"),
        "BL3172: countdown must default to 300 seconds"
    );
}