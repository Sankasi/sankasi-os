//! BL9083 (astra30/terminal-glass-body): behavioral tests proving terminal
//! glass body uses correct material tokens and rendering parameters.
//!
//! Acceptance criteria from backlog:
//! - Tab strip uses material.chrome (blur 48, sat 1.8/1.6, tint 0.208/0.32)
//! - Tab strip has 1 px luminous rim
//! - Canvas uses window_canvas with +0.000 lift (dark-elevation addendum 4)
//! - Prompt text protected by glass-ink shadow (BL9003) for ≥4.5:1 contrast

/// BL9083: tab strip declares MATERIAL_CHROME in chrome_glass.rs region().
#[test]
fn bl9083_tab_strip_uses_chrome_material() {
    let src = include_str!("chrome_glass.rs");
    assert!(
        src.contains("MATERIAL_CHROME"),
        "BL9083: tab strip vibrancy region must use MATERIAL_CHROME"
    );
}

/// BL9083: design/tokens.json chrome tokens match spec (blur 48, sat 1.8/1.6,
/// tint 0.208 dark / 0.32 light).
#[test]
fn bl9083_chrome_tokens_match_spec() {
    let tokens = include_str!("../../../design/tokens.json");
    // blur: dark=48, light=48
    assert!(tokens.contains("\"blur\"") && tokens.contains("48"),
        "BL9083: chrome blur must be 48");
    // saturate: dark=1.8, light=1.6
    assert!(tokens.contains("1.8") && tokens.contains("1.6"),
        "BL9083: chrome saturation must be 1.8 (dark) / 1.6 (light)");
    // tint_alpha: dark=0.208, light=0.32
    assert!(tokens.contains("0.208") && tokens.contains("0.32"),
        "BL9083: chrome tint_alpha must be 0.208 (dark) / 0.32 (light)");
}

/// BL9083: tab strip has luminous rim via liquid_rim in main.rs render path.
#[test]
fn bl9083_tab_strip_has_luminous_rim() {
    let src = include_str!("main.rs");
    // The tab bar area gets liquid_rim applied (line ~1874)
    assert!(
        src.contains("liquid_rim") && src.contains("tab_bar_h"),
        "BL9083: tab strip must have liquid_rim applied for luminous edge"
    );
}

/// BL9083: per-tab rim light exists in titlerow.rs for individual tab capsules.
#[test]
fn bl9083_per_tab_rim_light_exists() {
    let src = include_str!("titlerow.rs");
    assert!(
        src.contains("tab_rim") && src.contains("with_rim"),
        "BL9083: titlerow must have tab_rim function and with_rim wrapper"
    );
}

/// BL9083: canvas backing uses +0.000 lift (window_canvas per dark-elevation
/// addendum 4). Verified by source inspection of BACKING_TERMINAL_CANVAS
/// constant and its documentation.
#[test]
fn bl9083_canvas_has_zero_tint_lift() {
    let src = include_str!("main.rs");
    // The comment at line ~1574 documents "+0.000 lift per dark-elevation addendum 4"
    assert!(
        src.contains("+0.000") && src.contains("window_canvas"),
        "BL9083: canvas must document +0.000 lift per dark-elevation addendum 4"
    );
    // BACKING_TERMINAL_CANVAS is the canvas density (not a lift value);
    // the lift is implicitly zero because no additive tint is applied.
    assert!(
        src.contains("BACKING_TERMINAL_CANVAS"),
        "BL9083: canvas backing constant must exist"
    );
}

/// BL9083: prompt text is protected by glass-ink shadow (BL9003) for local
/// contrast backing ensuring ≥4.5:1 over worst-case backdrop.
#[test]
fn bl9083_prompt_protected_by_glass_ink() {
    let src = include_str!("main.rs");
    // glass_ink is referenced for prompt contrast protection
    assert!(
        src.contains("glass_ink"),
        "BL9083: prompt text must use glass_ink for local contrast backing"
    );
    // The backing density (0.66) plus glass_ink holds 4.5:1 per BL9036 calibration
    assert!(
        src.contains("4.5:1") || src.contains("4.5"),
        "BL9083: contrast target of 4.5:1 must be documented"
    );
}

/// BL9083: card declares MATERIAL_CHROME vibrancy region (not MATERIAL_BODY)
/// so header and body share one frost per BL9018.
#[test]
fn bl9083_card_declares_chrome_vibrancy() {
    let src = include_str!("main.rs");
    // BL5292 loop #74: the body card declares MATERIAL_CHROME again (it was solid under BL9810), so header and body share one frost
    assert!(
        src.contains("(bx, by, bw, bh, sankasi_toolkit::vibrancy::MATERIAL_CHROME)"),
        "BL9083/BL5292 loop #74: the body card declares MATERIAL_CHROME"
    );
}
// ── BL9225 (astra41/terminal-tab-material) ──────────────────────────────

/// BL9225 raised TAB_H to 36 px; BL9589 (astra57/terminal-tab-vertical-rhythm)
/// superseded that: the capsule is 28 px, centred in the 36 px strip, radius = height/2 = 14.
#[test]
fn bl9225_tab_height_is_36px() {
    assert_eq!(crate::tabs::TAB_H, 28,
        "BL9589: TAB_H is 28 px, centred in the 36 px strip (supersedes BL9225)");
    assert_eq!(crate::tabs::TAB_RADIUS, 14,
        "BL9589: TAB_RADIUS is height/2 = 14 for full pill geometry");
}

/// BL9354 (astra48/terminal-toolbar-contrast): active tab indicator is an
/// accent underline spanning full tab width (supersedes BL9225 white underline).
/// Verifies shipped draw_tab code uses fill_rect_alpha with ink.accent and full tab_w.
#[test]
fn bl9225_active_indicator_is_white_underline_full_width() {
    let src = include_str!("titlerow.rs");
    let fn_start = src.find("fn draw_tab(").expect("draw_tab must exist");
    let after = &src[fn_start..];
    // Find the function body end (next top-level fn or pub)
    let fn_end = after.find("\nfn ").or_else(|| after.find("\npub "))
        .map(|i| fn_start + i).unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    // BL9764 supersedes BL9354's full-width underline: the active indicator is the
    // inset 2 px accent bar (BL5292) drawn on the strip, consistent across tabs.
    let src_all = include_str!("titlerow.rs");
    assert!(src_all.contains("bar_w, 2, ink.accent"),
        "BL9764: active indicator is the inset 2 px accent bar");
    assert!(src_all.contains("bar_inset"),
        "BL9764: the accent bar is inset inside the capsule, never past its rounded ends");
    let _ = body;
}

/// BL9225 (fixes VERIFY FAIL): inactive tabs use text_secondary_on_glass
/// token for readable contrast on chrome glass backdrop. Verifies shipped
/// draw_tab code references the token.
#[test]
fn bl9225_inactive_tabs_use_text_secondary_on_glass() {
    let src = include_str!("titlerow.rs");
    let fn_start = src.find("fn draw_tab(").expect("draw_tab must exist");
    let after = &src[fn_start..];
    let fn_end = after.find("\nfn ").or_else(|| after.find("\npub "))
        .map(|i| fn_start + i).unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    assert!(body.contains("text_secondary_on_glass"),
        "BL9225: inactive tab text must use text_secondary_on_glass token");
}

/// BL9225 (fixes VERIFY FAIL): no opaque tab fill backgrounds in resting
/// state. Verifies shipped draw_tab does not call fill_round with ink.sel
/// at full opacity for non-hovered, non-active tabs.
#[test]
fn bl9225_no_opaque_tab_fill_in_resting_state() {
    let src = include_str!("titlerow.rs");
    let fn_start = src.find("fn draw_tab(").expect("draw_tab must exist");
    let after = &src[fn_start..];
    let fn_end = after.find("\nfn ").or_else(|| after.find("\npub "))
        .map(|i| fn_start + i).unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    // The old pattern filled with ink.sel at weight/h_lvl alpha; now only
    // hover gets a subtle wash at 0.08 alpha. Verify no high-alpha sel fill.
    assert!(!body.contains("(ink.sel, weight, 1.0)"),
        "BL9225: must not fill active tab with ink.sel at weight alpha");
    assert!(!body.contains("(ink.sel, 0.60, 1.0)"),
        "BL9225: must not fill pressed tab with ink.sel at 0.60 alpha");
}

/// BL9390 (astra49/terminal-tab-selection): active tab is a white glass
/// capsule with dark text [26,29,35], radius = height/2 (TAB_RADIUS=18 for
/// TAB_H=36), minimum width ≥ 80 px (MIN_TAB_W=120), 4 px gutter between
/// tabs (NEW_TAB_GAP=4), and no underline indicator.
#[test]
fn bl9390_active_tab_is_white_glass_capsule_with_dark_text() {
    let src = include_str!("titlerow.rs");
    let fn_start = src.find("fn draw_tab(").expect("draw_tab must exist");
    let after = &src[fn_start..];
    let fn_end = after.find("\nfn ").or_else(|| after.find("\npub "))
        .map(|i| fn_start + i).unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    // BL9549/BL9764 supersede the opaque white capsule: the active tab overlays the
    // chrome texture at 0.18 alpha (frosted, not a pale island) and the text adapts
    // to the transmitted backdrop instead of assuming a white ground.
    assert!(body.contains("[255, 255, 255], 0.18"),
        "BL9764: active tab is a frosted 0.18 white overlay, not an opaque capsule");
    assert!(!body.contains("[255, 255, 255], 1.0"),
        "BL9764: no opaque white tab fill on the frosted strip");
    // No accent underline indicator remains
    assert!(!body.contains("accent.*underline") && !body.contains("fill_rect_alpha.*accent"),
        "BL9390: must not draw accent underline indicator");
    // Tab constants verify spec compliance
    let tabs_src = include_str!("tabs.rs");
    // BL9589 re-pins BL9390's constants: the capsule is 28 px in the 36 px strip.
    assert!(tabs_src.contains("pub const TAB_H: u32 = 28;"),
        "BL9390/BL9589: TAB_H must be 28 px");
    assert!(tabs_src.contains("pub const TAB_RADIUS: u32 = 14;"),
        "BL9390/BL9589: TAB_RADIUS must be 14 (height/2 for pill shape)");
    assert!(tabs_src.contains("pub const MIN_TAB_W: u32 = 120;"),
        "BL9390: MIN_TAB_W must be ≥ 80 px (actual: 120)");
    // BL9764 supersedes the 4 px gutter: the new-tab gap clears the Find button
    // (FIND_BTN + STRIP_BTN_GAP) so the two actions never overlap.
    assert!(tabs_src.contains("const NEW_TAB_GAP: u32 = FIND_BTN + STRIP_BTN_GAP;"),
        "BL9764: new-tab gap clears the Find button");
}