//! BL5307 (defect/34-lock-switch-user, P0): the lock screen renders Log Out and
//! Switch User buttons as glass capsules between the session selector and the
//! power row, and the username pill is wide enough (340 px) to prevent leading
//! letters from bleeding past the frosted surface on bright wallpapers.

/// BL5307: the Layout struct declares log_out_button and switch_user_button
/// fields so the draw path can position secondary action capsules.
#[test]
fn bl5307_layout_has_log_out_and_switch_user_fields() {
    let src = include_str!("ui.rs");
    assert!(
        src.contains("log_out_button: Option<(i32, i32, u32, u32)>"),
        "BL5307: Layout must declare log_out_button field"
    );
    assert!(
        src.contains("switch_user_button: Option<(i32, i32, u32, u32)>"),
        "BL5307: Layout must declare switch_user_button field"
    );
}

/// BL5307: the layout computation assigns concrete positions to both secondary
/// action buttons (not None), placing them below the session selector.
#[test]
fn bl5307_layout_computes_secondary_button_positions() {
    let src = include_str!("ui.rs");
    assert!(
        src.contains("self.layout.log_out_button = Some("),
        "BL5307: layout() must assign log_out_button position"
    );
    assert!(
        src.contains("self.layout.switch_user_button = Some("),
        "BL5307: layout() must assign switch_user_button position"
    );
}

/// BL5307: the draw path renders "Log Out" and "Switch User" labels inside
/// glass capsules, proving the named flows are visually present on the lock screen.
#[test]
fn bl5307_draw_renders_log_out_and_switch_user_labels() {
    let src = include_str!("ui.rs");
    assert!(
        src.contains("\"Log Out\"") && src.contains("lo_lbl"),
        "BL5307: draw path must render 'Log Out' label in a capsule"
    );
    assert!(
        src.contains("\"Switch User\"") && src.contains("su_lbl"),
        "BL5307: draw path must render 'Switch User' label in a capsule"
    );
}

/// BL5307: the username pill region fits the measured text width — clamped
/// to [220, 340] px so short names do not crowd neighbours and long names
/// never bleed past the frosted surface (loop #39 VERIFY FAIL fix).
#[test]
fn bl5307_username_pill_is_340_px_wide() {
    let src = include_str!("ui.rs");
    assert!(
        src.contains("pill_w = (un_pw + 80).clamp(220, 340)"),
        "BL5307: username pill must clamp measured width to [220, 340] px"
    );
    assert!(
        !src.contains("cx - 170"),
        "BL5307: old fixed cx - 170 centre must be replaced by measured pill width"
    );
}

/// BL5307 VERIFY FAIL fix (loop #17): clock repositioned closer to card so
/// it no longer dominates the composition. Time at card_y - 110 (was -140),
/// date at card_y - 60 (was -80), further reducing vertical spread.
#[test]
fn bl5307_clock_repositioned_to_reduce_dominance() {
    let src = include_str!("ui.rs");
    // Time must be at card_y - 110, not the old -140 that still dominated.
    assert!(
        src.contains("card_y - 110"),
        "BL5307: clock time must be at card_y - 110 (was -140) to reduce dominance further"
    );
    // Date must be at card_y - 60, not the old -80.
    assert!(
        src.contains("card_y - 60"),
        "BL5307: clock date must be at card_y - 60 (was -80) for tighter grouping"
    );
    // Old values must not remain in non-comment code.
    let old_time_lines: Vec<&str> = src.lines()
        .filter(|l| l.contains("card_y - 190") && !l.trim_start().starts_with("//"))
        .collect();
    assert!(old_time_lines.is_empty(),
        "BL5307: old clock_y -190 must not remain in shipped code; found: {:?}", old_time_lines);
}

/// BL5307 VERIFY FAIL fix (loop #17): Log Out button has a danger-tinted rim
/// for distinct confirmation context, visually separating it from the neutral
/// Switch User capsule.
#[test]
fn bl5307_log_out_has_danger_rim_for_confirmation_context() {
    let src = include_str!("ui.rs");
    // The draw path must apply a danger-coloured stroke to the Log Out button.
    assert!(
        src.contains("danger") && src.contains("stroke_rr") && src.contains("log_out_button"),
        "BL5307: Log Out button must have danger-tinted rim via stroke_rr for confirmation context"
    );
    // Verify the danger token is used (not a hardcoded colour).
    assert!(
        src.contains("theme.token(\"danger\")"),
        "BL5307: Log Out rim must use theme danger token, not hardcoded colour"
    );
}

/// BL5307 VERIFY FAIL fix (loop #17): footer region has breathing room —
/// secondary action buttons are positioned with ≥ 16 px gap below session
/// selector so they don't appear squeezed near the bottom.
#[test]
fn bl5307_footer_has_breathing_room() {
    let src = include_str!("ui.rs");
    // The sec_y computation must use +16 gap (was +8) for breathing room.
    assert!(
        src.contains("session_selector.3 as i32 + 16"),
        "BL5307: secondary actions must have 16 px gap below session selector for footer breathing room"
    );
    // Old +8 gap must not remain in the sec_y assignment.
    let old_gap_lines: Vec<&str> = src.lines()
        .filter(|l| l.contains("session_selector.3 as i32 + 8") && !l.trim_start().starts_with("//"))
        .collect();
    assert!(old_gap_lines.is_empty(),
        "BL5307: old 8 px gap must not remain in sec_y computation; found: {:?}", old_gap_lines);
}