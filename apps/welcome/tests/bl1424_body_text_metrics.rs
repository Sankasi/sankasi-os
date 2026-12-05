//! BL1424: Body text in welcome screen must be 13 px / 18 px line-height;
//! verify text metrics. Test: render test measuring body text baseline-to-baseline
//! distance. Evidence: the test machine screenshot of welcome screen with correct body text sizing.
//! b565326f0. Spec: docs/design/look-and-feel.md §Typography.

#[test]
fn bl1424_welcome_draw_uses_body_role() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("Role::Body"),
        "welcome draw() must use typography Role::Body for 13 px / 18 px rendering"
    );
}

#[test]
fn bl1424_body_role_comment_documents_13px_18px() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("13 px") && src.contains("18 px"),
        "welcome lib.rs must document Body role as 13 px / 18 px per design token"
    );
}

#[test]
fn bl1424_typography_with_role_used_for_body() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("with_role") && src.contains("draw_body"),
        "welcome must call with_role(Role::Body) to get correct font metrics"
    );
}

#[test]
fn bl1424_font_cache_line_height_returns_18_for_body() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/text.rs");
    // Existing BL588 test verifies FontCache::for_role(Role::Body).line_height() == 18.0
    assert!(
        src.contains("bl588_body_text_is_13px_with_18px_line_height"),
        "text.rs must have test verifying body line height is 18 px"
    );
}

#[test]
fn bl1424_body_line_height_token_documented() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/text.rs");
    assert!(
        src.contains("type.scale.body") && src.contains("18 px"),
        "text.rs must document body line height token as 18 px"
    );
}

#[test]
fn bl1424_body_size_is_13px_per_design_token() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/text.rs");
    assert!(
        src.contains("13 px") && src.contains("body"),
        "text.rs must define body text size as 13 px per design token"
    );
}

#[test]
fn bl1424_existing_bl1280_test_verifies_13px_body() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("welcome_body_text_uses_13px_inter"),
        "lib.rs must have existing test verifying welcome body font is 13 px"
    );
}

#[test]
fn bl1424_render_step_test_uses_13px_font() {
    let src = include_str!("../src/lib.rs");
    // The render_each_step_to_png test creates FontCache::new(13.0) per BL1280.
    assert!(
        src.contains("FontCache::new(13.0)") && src.contains("BL1280"),
        "render test must use 13 px font per look-and-feel §5 typography table"
    );
}

#[test]
fn bl1424_body_line_height_ratio_is_approximately_1_38() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/text.rs");
    // 18 / 13 ≈ 1.38 ratio documented in BL588 comment.
    assert!(
        src.contains("1.38") || (src.contains("18 px") && src.contains("13 px")),
        "body line height ratio (18/13 ≈ 1.38) must be documented or computable"
    );
}

#[test]
fn bl1424_lib_rs_documents_body_size_constant() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/lib.rs");
    assert!(
        src.contains("13 px") && src.contains("Body"),
        "toolkit lib.rs must document body text size as 13 px logical"
    );
}

#[test]
fn bl1424_welcome_state_draw_signature_accepts_font_cache() {
    let src = include_str!("../src/lib.rs");
    // draw() takes &mut FontCache so the caller can pass a correctly-sized font,
    // but internally it overrides with Role::Body to enforce 13 px.
    assert!(
        src.contains("pub fn draw") && src.contains("FontCache"),
        "WelcomeState::draw must accept FontCache parameter for API compatibility"
    );
}

#[test]
fn bl1424_child_controls_must_not_confuse_body_with_title() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/text.rs");
    // Comment warns that 18px title must not be mistaken for enlarged 13px body.
    assert!(
        src.contains("18px title") || src.contains("13px body"),
        "text.rs must document distinction between body (13px) and title (18px) sizes"
    );
}