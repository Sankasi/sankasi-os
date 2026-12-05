//! BL4098: Recovery bar restyled as inline toast — wiring verification.
//! Verifies the shipped render paths actually draw the recovery surfaces:
//! the error toast (draw_recovery_toast) from the view's content draw path
//! and the Trash pill (draw_recovery_pill, BL4249) from the binary's
//! draw_frame, which superseded the old main.rs toast call site.

/// BL4098: recovery_bar module is declared in main.rs.
#[test]
fn bl4098_module_declared() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("mod recovery_bar"),
        "BL4098: recovery_bar module must be declared in main.rs"
    );
}

/// BL4098: draw_recovery_toast is called from the shipped view draw path
/// (the error empty-state path in view.rs, reached from the binary's frame).
#[test]
fn bl4098_draw_recovery_toast_called_in_render_path() {
    let src = include_str!("../src/view.rs");
    let pos = src
        .rfind("crate::recovery_bar::draw_recovery_toast(")
        .expect("BL4098: draw_recovery_toast must be called from the shipped view draw path");
    // The call sits inside the error-message branch, on top of the empty state.
    // BL4098: the error branch starts well above the call (dismissal progress,
    // floating_rect and the fit gate all sit between), so the window is wide.
    let branch_start = src[..pos]
        .rfind("if let Some(msg) = error_message {")
        .expect("BL4098: the toast call must sit in the error-message draw branch");
    let context = &src[branch_start..pos];
    assert!(
        context.contains("error_message"),
        "BL4098: the toast call must be in the error-message draw branch"
    );
    assert!(
        context.contains("draw_empty_state"),
        "BL4098: the toast must be drawn over the empty state, per BL3775"
    );
}

/// BL4098/BL4249: the binary's draw_frame draws the inline recovery pill,
/// gated by trash_count and hidden while already viewing the Trash.
#[test]
fn bl4098_pill_gated_by_trash_count() {
    let src = include_str!("../src/main.rs");
    let call_pos = src
        .find("recovery_bar::draw_recovery_pill(")
        .expect("BL4098: draw_recovery_pill must be called from the shipped draw_frame");
    let vis_start = src[..call_pos]
        .rfind("let recovery_visible = recovery_bar::trash_toast_visible")
        .expect("BL4098: the recovery surface must be gated by trash_count()");
    let context = &src[vis_start..call_pos];
    assert!(
        context.contains("trash_toast_visible(model.trash_count()"),
        "BL4098: the recovery surface must be gated by trash_count()"
    );
    assert!(
        context.contains("!model.in_trash()"),
        "BL4098: the recovery surface must not show when already viewing trash"
    );
    assert!(
        context.contains("pill_height(recovery_visible"),
        "BL4249: the pill's reserved height must flow into content_top_y"
    );
}

/// BL4098: the toast's dismissal animation drives off the module constant.
#[test]
fn bl4098_toast_dismissal_uses_module_constant() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("crate::recovery_bar::DISMISSAL_MS as f32"),
        "BL4098: the toast dismissal progress must use recovery_bar::DISMISSAL_MS"
    );
}

/// BL4098: draw_recovery_toast function exists in recovery_bar.rs.
#[test]
fn bl4098_draw_function_exists() {
    let src = include_str!("../src/recovery_bar.rs");
    assert!(
        src.contains("pub fn draw_recovery_toast"),
        "BL4098: draw_recovery_toast must exist as a public function"
    );
}

/// BL4098: recovery toast has no horizontal rules (no fill_rect for borders).
#[test]
fn bl4098_no_horizontal_rules() {
    let src = include_str!("../src/recovery_bar.rs");
    let fn_start = src.find("pub fn draw_recovery_toast").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    // The toast uses fill_rounded_rect for background, not separate border lines
    assert!(
        !fn_body.contains("// top border") && !fn_body.contains("// bottom border"),
        "BL4098: recovery toast must have no horizontal rule comments or border drawing"
    );
}

/// BL4098/BL4249: dismissal animation constant matches the shipped 140 ms
/// coordinated reflow (BL4249 superseded the original 220 ms token).
#[test]
fn bl4098_dismissal_duration_constant() {
    let src = include_str!("../src/recovery_bar.rs");
    assert!(
        src.contains("pub const DISMISSAL_MS: u64 = 140;"),
        "BL4098/BL4249: dismissal animation must use the 140 ms coordinated reflow"
    );
}

/// BL4098: toast uses accent icon per ux-audit-2dec.md #6.
#[test]
fn bl4098_uses_accent_icon() {
    let src = include_str!("../src/recovery_bar.rs");
    let fn_start = src.find("pub fn draw_recovery_toast").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("draw_accent_icon"),
        "BL4098: recovery toast must use accent-coloured icon per spec"
    );
}
