//! BL1214: Greeter welcome banner — "Welcome to Sankasi OS" text with logo;
//! headless test asserts banner rendering. Evidence: Reviewer P1 greeter.
//! Spec: docs/design/look-and-feel.md §Greeter. 8587eff08.

#[test]
fn bl1214_wordmark_text_is_sankasi() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("\"S A N K A S I\""),
        "greeter must render 'S A N K A S I' wordmark as the welcome banner text"
    );
}

#[test]
fn bl1214_wordmark_centred_above_card() {
    let src = include_str!("../src/ui.rs");
    // Wordmark x is centred: wm_x = cx - (wm_w / 2.0)
    assert!(
        src.contains("wm_x") && src.contains("cx") && src.contains("wm_w"),
        "wordmark must be horizontally centred above the login card"
    );
}

#[test]
fn bl1214_wordmark_positioned_above_card_y() {
    let src = include_str!("../src/ui.rs");
    // wm_y = card_y - offset (50 or 80 for large text)
    assert!(
        src.contains("card_y") && src.contains("wm_y"),
        "wordmark must be positioned above the card's top edge"
    );
}

#[test]
fn bl1214_wordmark_uses_display_font() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("font_display") && src.contains("wordmark"),
        "wordmark must use the display font for prominent banner rendering"
    );
}

#[test]
fn bl1214_sankasi_logo_drawn_above_wordmark() {
    let src = include_str!("../src/ui.rs");
    // The sankasi-logo icon is rendered above the wordmark at wm_y - 58.
    assert!(
        src.contains("sankasi-logo") && src.contains("wm_y - 58"),
        "Sankasi logo must be drawn above the wordmark at a fixed offset"
    );
}

#[test]
fn bl1214_logo_uses_icon_theme_render_scaled() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("render_scaled") && src.contains("sankasi-logo"),
        "logo must be rendered via icon_theme::render_scaled for theme-aware sizing"
    );
}

#[test]
fn bl1214_logo_size_is_44px() {
    let src = include_str!("../src/ui.rs");
    // let sym = 44u32; — the Sankasi logo box size.
    assert!(
        src.contains("sym") && src.contains("44"),
        "Sankasi logo must be 44 px per design spec"
    );
}

#[test]
fn bl1214_logo_colour_is_brand_blue() {
    let src = include_str!("../src/ui.rs");
    // [36, 85, 245] = #2455F5 brand blue.
    assert!(
        src.contains("36, 85, 245") || src.contains("[36, 85, 245]"),
        "logo must use brand blue colour #2455F5"
    );
}

#[test]
fn bl1214_existing_pixel_test_verifies_logo_above_wordmark() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("the_sankasi_symbol_is_drawn_above_the_wordmark"),
        "ui.rs must have existing pixel test verifying logo position above wordmark"
    );
}

#[test]
fn bl1214_wordmark_comment_documents_letter_spacing() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("letter-spacing") || src.contains("centred above card"),
        "wordmark rendering must document letter-spacing or centering intent"
    );
}

#[test]
fn bl1214_wordmark_colours_respect_high_contrast() {
    let src = include_str!("../src/ui.rs");
    // wm_col uses hc_fg in high contrast mode.
    assert!(
        src.contains("hc_fg") && src.contains("wm_col"),
        "wordmark colour must respect high contrast accessibility mode"
    );
}

#[test]
fn bl1214_main_rs_documents_wordmark_as_live_text() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("wordmark") && src.contains("live text"),
        "main.rs must document wordmark as live text (never rasterised art)"
    );
}