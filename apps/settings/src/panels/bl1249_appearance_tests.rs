//! BL1249 compared the actual Appearance row with a named-theme reference row.
//! BL9881 (owner/settings-mac-appearance-pane) removed that Palette row — the pane now follows the macOS
//! Appearance structure (Light/Dark/Auto thumbnails, Liquid Glass, Theme, Windows, Text size, Fonts). What
//! remains of BL1249: the mode controls stay reachable, rendering does not change the chosen mode, and the
//! search vocabulary still lands on the pane.
use super::*;
use crate::panels::hits::{self, Act};

fn modes_reachable(theme: Theme) {
    hits::clear();
    set_highlight(None);
    let mut font = FontCache::new(13.0);
    let mut pane = Renderer::new(900, 1000);
    pane.clear(theme.bg);
    let mode_before = crate::desktop_config::load().theme_mode;
    draw_appearance(&mut pane, &theme, &mut font, 24, 12, 840);
    let controls = hits::all();
    for mode in ["dark", "light", "auto"] {
        assert!(
            controls.iter().any(|hit| hit.act == Act::ThemeSet(mode)),
            "mode controls remain reachable"
        );
    }
    assert_eq!(
        crate::desktop_config::load().theme_mode,
        mode_before,
        "rendering does not change the chosen mode"
    );
}

#[test]
fn bl1249_mode_previews_remain_reachable_and_rendering_is_read_only() {
    modes_reachable(Theme::dark());
    modes_reachable(Theme::light());
}

#[test]
fn bl1249_search_still_finds_the_appearance_pane() {
    // The pane-level terms (obsidian/black/style) still land on Appearance.
    for query in ["Obsidian Black", "Style"] {
        assert!(crate::state::SettingsState::search_panels(query)
            .iter()
            .any(|result| result.label == "Appearance"));
    }
    // BL9881: the macOS section names are searchable — "Multicolor" lands on Theme > Color and
    // "Liquid glass" on the Liquid Glass section, and the removed Palette option is gone from search.
    let multicolor = crate::state::SettingsState::search_panels("Multicolor");
    assert!(
        multicolor
            .iter()
            .any(|r| r.label == "Appearance" && r.option_match == Some("Color")),
        "BL9881: searching 'Multicolor' must find Theme > Color: {multicolor:?}"
    );
    let glass = crate::state::SettingsState::search_panels("Liquid glass");
    assert!(
        glass
            .iter()
            .any(|r| r.label == "Appearance" && r.option_match == Some("Liquid Glass")),
        "BL9881: searching 'Liquid glass' must find the Liquid Glass section: {glass:?}"
    );
    let palette = crate::state::SettingsState::search_panels("Palette");
    assert!(
        !palette
            .iter()
            .any(|r| r.label == "Appearance" && r.option_match.is_some()),
        "BL9881: the Palette option is gone from the vocabulary"
    );
}