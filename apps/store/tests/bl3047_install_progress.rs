//! BL3047: Install progress bar uses `accent` fill on `border` track, height 6 px,
//! radius `pill`; percentage label (`caption` 11/16 `text_secondary`) right-aligned
//! above bar; cancel button (32 px height, `md` radius) appears during download
//! phase only. Motion: progress fill updates without animation (direct value set);
//! cancel button entry uses `fast` (140 ms) opacity fade per look-and-feel.md §9.
//!
//! Test: verify progress bar token usage, height, pill radius, direct value set,
//! percentage label positioning, cancel button presence during download phase,
//! and ClickAction::InstallCancel handler wiring.

/// BL3047: progress_bar uses `border` token for track colour.
#[test]
fn bl3047_progress_bar_uses_border_track() {
    let src = include_str!("../src/design.rs");
    assert!(
        src.contains("theme.token(\"border\")"),
        "BL3047: progress_bar must use border token for track"
    );
}

/// BL3047: progress_bar fills with accent colour.
#[test]
fn bl3047_progress_bar_fills_with_accent() {
    let src = include_str!("../src/design.rs");
    assert!(
        // BL5516 (newer): the fill is the white slider (liquid-glass owner reference section 12)
        src.contains("blend_rounded(buf, x, y, fw, h, r, [255, 255, 255]"),
        "BL5516: progress_bar must fill with the white slider"
    );
}

/// BL3047: progress_bar uses direct value set (no shimmer animation).
#[test]
fn bl3047_progress_bar_no_shimmer_animation() {
    let src = include_str!("../src/design.rs");
    // The old implementation had shimmer_phase; the new one must not.
    assert!(
        !src.contains("shimmer_phase(ms)") || {
            // Check that progress_bar specifically doesn't call shimmer_phase.
            let fn_start = src.find("pub fn progress_bar").unwrap_or(0);
            let fn_end = src[fn_start..].find("\n}").unwrap_or(0) + fn_start;
            let fn_body = &src[fn_start..fn_end];
            !fn_body.contains("shimmer_phase")
        },
        "BL3047: progress_bar must not use shimmer animation (direct value set)"
    );
}

/// BL3047: card_progress_rect_t returns 6 px height.
#[test]
fn bl3047_progress_bar_height_is_6px() {
    let src = include_str!("../src/browse_model.rs");
    assert!(
        src.contains("cw - 2 * sankasi_toolkit::spacing::CARD_PAD as i32 - 40, 6)"),
        "BL3047: card_progress_rect_t must return 6 px height"
    );
}

/// BL3047: ui_browse renders percentage label right-aligned above progress bar.
#[test]
fn bl3047_percentage_label_above_bar() {
    let src = include_str!("../src/ui_browse.rs");
    assert!(
        src.contains("bar_y - 16") && src.contains("pct_label"),
        "BL3047: percentage label must be rendered above progress bar"
    );
}

/// BL3047: cancel button is 32 px height with md radius.
#[test]
fn bl3047_cancel_button_32px_height() {
    let src = include_str!("../src/ui_browse.rs");
    assert!(
        src.contains("cancel_h: i32 = 32"),
        "BL3047: cancel button must be 32 px height"
    );
}

/// BL3047: cancel button appears only during download phase (percent < 90 and status contains download/fetch).
#[test]
fn bl3047_cancel_button_download_phase_only() {
    let src = include_str!("../src/ui_browse.rs");
    assert!(
        src.contains("is_download") && src.contains("v < 0.9")
            && (src.contains("\"download\"") || src.contains("\"fetch\"")),
        "BL3047: cancel button must appear only during download phase"
    );
}

/// BL3047: install_cancel_rect is stored for click dispatch.
#[test]
fn bl3047_cancel_rect_stored_for_click_dispatch() {
    let src = include_str!("../src/ui_browse.rs");
    assert!(
        src.contains("install_cancel_rect.set(Some("),
        "BL3047: cancel button rect must be stored for click dispatch"
    );
}

/// BL3047: StoreState has install_cancel_rect field.
#[test]
fn bl3047_store_state_has_cancel_rect_field() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub install_cancel_rect: std::cell::Cell<Option<(i32, i32, i32, i32)>>"),
        "BL3047: StoreState must have install_cancel_rect field"
    );
}

/// BL3047: ClickAction enum includes InstallCancel variant.
#[test]
fn bl3047_click_action_has_install_cancel() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("InstallCancel"),
        "BL3047: ClickAction must include InstallCancel variant"
    );
}

/// BL3047: main.rs handles ClickAction::InstallCancel by clearing install state.
#[test]
fn bl3047_main_handles_install_cancel() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("ClickAction::InstallCancel") && src.contains("state.installing = None"),
        "BL3047: main.rs must handle InstallCancel by clearing install state"
    );
}

/// BL3047: draw_frame resets install_cancel_rect each frame.
#[test]
fn bl3047_draw_frame_resets_cancel_rect() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("install_cancel_rect.set(None)") && src.contains("fn draw_frame"),
        "BL3047: draw_frame must reset install_cancel_rect each frame"
    );
}

/// BL3047: progress bar uses pill radius (h/2).
#[test]
fn bl3047_progress_bar_pill_radius() {
    let src = include_str!("../src/design.rs");
    assert!(
        src.contains("let r = h as f32 / 2.0"),
        "BL3047: progress_bar must use pill radius (h/2)"
    );
}

/// BL3047: percentage label uses text_secondary colour.
#[test]
fn bl3047_percentage_label_uses_secondary_colour() {
    let src = include_str!("../src/ui_browse.rs");
    assert!(
        src.contains("pct_label") && src.contains("secondary"),
        "BL3047: percentage label must use text_secondary colour"
    );
}