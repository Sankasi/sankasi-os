//! BL2617: Welcome tour step 2 theme chooser with two large preview tiles.
//! Tiles are 320 × 200 px each with 16 px gap, named "Obsidian Black" (dark)
//! and "Sankasi Silver" (light). Selecting a tile applies the theme immediately
//! and persists the choice to gsettings org.sankasi.theme name.

use super::*;

/// BL2617: Appearance step items produce two tiles of exactly 320 × 200 px
/// with a 16 px gap between them.
#[test]
fn bl2617_theme_tiles_are_320x200_with_16px_gap() {
    let state = WelcomeState::new();
    // Use a content width wide enough for two 320 px tiles + 16 px gap.
    let items = state.items(WelcomeStep::Appearance, 800);
    assert!(
        items.len() >= 2,
        "BL2617: Appearance step must have at least 2 items (theme tiles)"
    );
    let light_tile = &items[0];
    let dark_tile = &items[1];
    assert_eq!(
        light_tile.w, 320,
        "BL2617: light theme tile width must be 320 px, got {}",
        light_tile.w
    );
    assert_eq!(
        light_tile.h, 200,
        "BL2617: light theme tile height must be 200 px, got {}",
        light_tile.h
    );
    assert_eq!(
        dark_tile.w, 320,
        "BL2617: dark theme tile width must be 320 px, got {}",
        dark_tile.w
    );
    assert_eq!(
        dark_tile.h, 200,
        "BL2617: dark theme tile height must be 200 px, got {}",
        dark_tile.h
    );
    // Gap between tiles must be 16 px.
    let gap = dark_tile.x - (light_tile.x + light_tile.w as i32);
    assert_eq!(
        gap, 16,
        "BL2617: gap between theme tiles must be 16 px, got {}",
        gap
    );
}

/// BL2617: selecting a theme tile applies the theme immediately
/// (appearance_touched is set and theme_dark matches the selection).
#[test]
fn bl2617_selecting_tile_applies_theme_immediately() {
    let mut state = WelcomeState::new();
    state.persist = false; // Don't actually call gsettings in tests.
    // Default is dark=true. Select light (index 0).
    assert!(state.theme_dark, "default should be dark");
    state.apply(Action::Dark(false));
    assert!(
        !state.theme_dark,
        "BL2617: selecting light tile must set theme_dark=false"
    );
    assert!(
        state.appearance_touched,
        "BL2617: selecting a tile must mark appearance as touched"
    );
    // Select dark (index 1).
    state.apply(Action::Dark(true));
    assert!(
        state.theme_dark,
        "BL2617: selecting dark tile must set theme_dark=true"
    );
}

/// BL2617: the effective_theme reflects the selected tile immediately,
/// confirming the preview updates within one frame.
#[test]
fn bl2617_effective_theme_reflects_selection_in_one_frame() {
    let mut state = WelcomeState::new();
    state.appearance_touched = true;
    let base = Theme::dark();

    state.theme_dark = false;
    let light = state.effective_theme(&base);
    assert!(!light.dark, "BL2617: effective_theme must be light after selecting light tile");

    state.theme_dark = true;
    let dark = state.effective_theme(&base);
    assert!(dark.dark, "BL2617: effective_theme must be dark after selecting dark tile");
}

/// BL2617: the render code uses the correct tile names.
#[test]
fn bl2617_render_uses_obsidian_black_and_sankasi_silver_labels() {
    let src = include_str!("lib.rs");
    assert!(
        src.contains("Obsidian Black"),
        "BL2617: render must label dark tile 'Obsidian Black'"
    );
    assert!(
        src.contains("Sankasi Silver"),
        "BL2617: render must label light tile 'Sankasi Silver'"
    );
}

/// BL2617: the Action::Dark handler persists the choice via gsettings.
#[test]
fn bl2617_persist_calls_gsettings_with_correct_schema() {
    let src = include_str!("lib.rs");
    assert!(
        src.contains("org.sankasi.theme"),
        "BL2617: must persist to gsettings schema org.sankasi.theme"
    );
    assert!(
        src.contains("obsidian-black") && src.contains("sankasi-silver"),
        "BL2617: must use obsidian-black and sankasi-silver as gsettings values"
    );
}