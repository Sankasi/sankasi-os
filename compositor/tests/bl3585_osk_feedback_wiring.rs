//! BL3585: OSK feedback key press and preview/menu drawing are wired in shipped code.
//! BL3561 implemented osk_feedback_key_down, osk_feedback_menu, and osk_feedback::draw but
//! A4's verification claimed they had no callers. This test verifies the wiring exists:
//! input/mod.rs calls state.osk_feedback.down() on TouchDown when OSK is visible,
//! wayland_socket.rs calls it for IME popup touches, and shell/mod.rs calls
//! osk_feedback::draw() in compose_cached to render the preview and accent menu overlay.

/// BL3585: input/mod.rs wires TouchDown to osk_feedback.down() when OSK is visible.
#[test]
fn bl3585_input_touchdown_wires_osk_feedback_down() {
    let src = include_str!("../src/input/mod.rs");
    // Search around the osk_feedback.down call site to verify it's gated by osk.visible()
    let idx = src.find("state.osk_feedback.down").expect("osk_feedback.down call must exist in input/mod.rs");
    let context_start = idx.saturating_sub(1200);
    let context_end = (idx + 200).min(src.len());
    let context = &src[context_start..context_end];
    assert!(
        context.contains("osk.visible()"),
        "BL3585: osk_feedback.down must be gated by osk.visible()"
    );
}

/// BL3585: input/mod.rs uses key_at to determine which key was pressed.
#[test]
fn bl3585_input_uses_key_at_for_hit_test() {
    let src = include_str!("../src/input/mod.rs");
    // Search around the osk_feedback.down call site to verify key_at is used nearby
    let idx = src.find("state.osk_feedback.down").expect("osk_feedback.down call must exist in input/mod.rs");
    let context_start = idx.saturating_sub(1200);
    let context_end = (idx + 200).min(src.len());
    let context = &src[context_start..context_end];
    assert!(
        context.contains("key_at"),
        "BL3585: key_at must be used near osk_feedback.down for key hit testing"
    );
}

/// BL3585: wayland_socket.rs wires IME popup touch to osk_feedback_key_down().
#[test]
fn bl3585_wayland_socket_wires_ime_touch_to_feedback() {
    let src = include_str!("../src/wayland_socket.rs");
    assert!(
        src.contains("osk_feedback_key_down") && src.contains("ime_popup"),
        "BL3585: wayland_socket must wire IME popup touches to osk_feedback_key_down"
    );
}

/// BL3585: wayland_socket.rs uses key_at for IME popup key hit testing.
#[test]
fn bl3585_wayland_socket_uses_key_at() {
    let src = include_str!("../src/wayland_socket.rs");
    let idx = src.find("osk_feedback_key_down").expect("osk_feedback_key_down call must exist");
    let context_start = idx.saturating_sub(500);
    let context = &src[context_start..idx + 200];
    assert!(
        context.contains("key_at"),
        "BL3585: wayland_socket must use key_at for IME popup key hit testing"
    );
}

/// BL3585: shell/mod.rs calls osk_feedback::draw in compose_cached.
#[test]
fn bl3585_shell_compose_draws_osk_feedback() {
    let src = include_str!("../src/shell/mod.rs");
    assert!(
        src.contains("osk_feedback::draw"),
        "BL3585: shell/mod.rs must call osk_feedback::draw in compose_cached"
    );
}

/// BL3585: osk_feedback::draw is called with ime_popup rect as origin.
#[test]
fn bl3585_shell_draw_uses_ime_popup_origin() {
    let src = include_str!("../src/shell/mod.rs");
    let idx = src.find("osk_feedback::draw").expect("osk_feedback::draw call must exist");
    let context_start = idx.saturating_sub(300);
    let context_end = (idx + 300).min(src.len());
    let context = &src[context_start..context_end];
    assert!(
        context.contains("ime_popup"),
        "BL3585: osk_feedback::draw must use ime_popup rect as origin"
    );
}

/// BL3585: osk_feedback::draw function renders preview when no menu is open.
#[test]
fn bl3585_osk_feedback_draw_renders_preview() {
    let src = include_str!("../src/osk_feedback.rs");
    let idx = src.find("pub fn draw").expect("draw function must exist");
    let end = src[idx..].find("\n}\n").unwrap_or(1500);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("preview_rect") && body.contains("fill_rect"),
        "BL3585: osk_feedback::draw must render preview using preview_rect and fill_rect"
    );
}

/// BL3585: osk_feedback::draw function renders accent menu when open.
#[test]
fn bl3585_osk_feedback_draw_renders_menu() {
    let src = include_str!("../src/osk_feedback.rs");
    let idx = src.find("pub fn draw").expect("draw function must exist");
    let end = src[idx..].find("\n}\n").unwrap_or(1500);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("press.menu") && body.contains("menu.forms"),
        "BL3585: osk_feedback::draw must render accent menu cells when menu is open"
    );
}

/// BL3585: osk_feedback::draw prioritizes menu over preview.
#[test]
fn bl3585_osk_feedback_draw_menu_takes_priority() {
    let src = include_str!("../src/osk_feedback.rs");
    let idx = src.find("pub fn draw").expect("draw function must exist");
    let end = src[idx..].find("\n}\n").unwrap_or(1500);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("Accent menu takes priority"),
        "BL3585: osk_feedback::draw must document that menu takes priority over preview"
    );
}

/// BL3585: osk_autoshow.rs exposes osk_feedback_key_down public API.
#[test]
fn bl3585_osk_feedback_key_down_api_exists() {
    let src = include_str!("../src/osk_autoshow.rs");
    assert!(
        src.contains("pub fn osk_feedback_key_down"),
        "BL3585: osk_feedback_key_down public API must exist"
    );
}

/// BL3585: osk_autoshow.rs exposes osk_feedback_menu public API.
#[test]
fn bl3585_osk_feedback_menu_api_exists() {
    let src = include_str!("../src/osk_autoshow.rs");
    assert!(
        src.contains("pub fn osk_feedback_menu"),
        "BL3585: osk_feedback_menu public API must exist"
    );
}

/// BL3585: osk_autoshow.rs exposes osk_feedback_preview public API.
#[test]
fn bl3585_osk_feedback_preview_api_exists() {
    let src = include_str!("../src/osk_autoshow.rs");
    assert!(
        src.contains("pub fn osk_feedback_preview"),
        "BL3585: osk_feedback_preview public API must exist"
    );
}

/// BL3585: osk_autoshow.rs TouchUp clears osk_feedback via up().
#[test]
fn bl3585_touchup_clears_osk_feedback() {
    let src = include_str!("../src/osk_autoshow.rs");
    let idx = src.find("TouchUp").expect("TouchUp handler must exist");
    let context_end = (idx + 300).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("osk_feedback.up"),
        "BL3585: TouchUp must clear osk_feedback via up()"
    );
}

/// BL3585: osk_feedback module documents BL2694 (the original spec row).
#[test]
fn bl3585_osk_feedback_documents_bl2694() {
    let src = include_str!("../src/osk_feedback.rs");
    assert!(
        src.contains("BL2694"),
        "BL3585: osk_feedback.rs must document BL2694 origin"
    );
}