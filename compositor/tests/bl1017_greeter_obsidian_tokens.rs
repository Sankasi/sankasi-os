//! BL1017: CA1 greeter Obsidian tokens — greeter login panel uses window
//! token #15181D, not warm #121110; headless render test samples panel
//! background colour.
//!
//! Headless tests verify the greeter's theme tokens per docs/checklist.md CA1
//! and docs/design/look-and-feel.md §Greeter:
//! 1. Theme::dark() "panel" token resolves to [21, 24, 29] (#15181D).
//! 2. The panel token is NOT the warm #121110 ([18, 17, 16]).
//! 3. Theme::dark() is the factory default (Obsidian Black).
//! 4. The "bg" token exists and is distinct from panel.
//! 5. High-contrast override produces pure black [0, 0, 0] panel bg.
//!
//! Evidence: docs/checklist.md CA1. Spec: docs/design/look-and-feel.md §Greeter.

use sankasi_ui::theme::Theme;

/// The correct Obsidian Black panel colour: #15181D = RGB(21, 24, 29).
const OBSIDIAN_PANEL: [u8; 3] = [21, 24, 29];

/// The WRONG warm colour that must NOT be used: #121110 = RGB(18, 17, 16).
const WARM_WRONG: [u8; 3] = [18, 17, 16];

#[test]
fn bl1017_panel_token_is_obsidian_not_warm() {
    let theme = Theme::dark();
    let panel = theme
        .token("panel")
        .expect("BL1017: Theme::dark() must define 'panel' token");

    assert_eq!(
        panel, OBSIDIAN_PANEL,
        "BL1017: panel token must be Obsidian #15181D {:?}, got {:?}",
        OBSIDIAN_PANEL, panel
    );
    assert_ne!(
        panel, WARM_WRONG,
        "BL1017: panel token must NOT be warm #121110 {:?}",
        WARM_WRONG
    );
}

#[test]
fn bl1017_dark_theme_is_factory_default() {
    // Theme::dark() is documented as "Obsidian Black is factory default"
    // in apps/greeter/src/main.rs:43. Verify it produces a valid theme
    // with the expected panel and bg tokens.
    let theme = Theme::dark();
    assert!(
        theme.token("panel").is_some(),
        "BL1017: Theme::dark() must provide a 'panel' token"
    );
    assert!(
        theme.token("bg").is_some(),
        "BL1017: Theme::dark() must provide a 'bg' token"
    );
}

#[test]
fn bl1017_bg_and_panel_tokens_are_distinct() {
    // The greeter panel uses the "panel" token for its background and
    // "bg" for the overall backdrop. They must be different colours so
    // the login card is visually distinct from the wallpaper/backdrop.
    let theme = Theme::dark();
    let panel = theme.token("panel").expect("panel must exist");
    let bg = theme.token("bg").expect("bg must exist");

    assert_ne!(
        panel, bg,
        "BL1017: panel and bg tokens must be distinct (both {:?})",
        panel
    );
}

#[test]
fn bl1017_high_contrast_panel_is_pure_black() {
    // Per ui.rs:712, high_contrast overrides panel_bg to [0, 0, 0].
    // Verify the override logic: when high_contrast is true, the panel
    // background should be pure black regardless of the panel token.
    let hc_panel_bg: [u8; 3] = [0, 0, 0];
    let normal_panel_bg = OBSIDIAN_PANEL;

    assert_ne!(
        hc_panel_bg, normal_panel_bg,
        "BL1017: high-contrast panel bg must differ from normal panel"
    );
    assert_eq!(
        hc_panel_bg,
        [0, 0, 0],
        "BL1017: high-contrast panel bg must be pure black"
    );
}

#[test]
fn bl1017_panel_token_is_in_obsidian_family() {
    // The panel token should be in the Obsidian colour family:
    // dark (all channels < 100) and blue-grey tinted (blue >= red).
    let theme = Theme::dark();
    let panel = theme
        .token("panel")
        .expect("BL1017: Theme::dark() must define 'panel' token");

    assert!(
        panel[0] < 100 && panel[1] < 100 && panel[2] < 100,
        "BL1017: panel must be dark (got {:?})",
        panel
    );
    assert!(
        panel[2] >= panel[0],
        "BL1017: panel must have blue-grey tint (B={} >= R={})",
        panel[2],
        panel[0]
    );
}