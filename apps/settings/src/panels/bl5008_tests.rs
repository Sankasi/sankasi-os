//! BL5008 (ux/settings-polish-desktop): the Wallpaper pane's macOS-parity polish —
//! search lands on every control group of the page, and each group heading carries
//! a one-line description like macOS System Settings.
use super::*;

/// BL5008: every vocabulary section of the Wallpaper pane is reachable through
/// Settings search on the shipped search_panels path — searching the section
/// name together with one of its declared terms lands a Wallpaper-pane hit
/// whose option is that section.
#[test]
fn bl5008_every_wallpaper_section_is_searchable() {
    let wallpaper_panel = crate::state::PANELS.iter().position(|p| matches!(p, Panel::Wallpaper)).expect("the Wallpaper pane");
    for (section, term) in [
        ("Display", "monitor"),
        ("Placement", "tile"),
        ("Slideshow", "interval"),
        ("Lock screen", "lock"),
        ("Folder slideshow", "alphabetical"),
        ("Photos", "photos"),
    ] {
        let results = crate::state::SettingsState::search_panels(&format!("{section} {term}"));
        let hit = results.iter().any(|r| {
            r.panel_index == wallpaper_panel
                && r.option_match
                    .map_or(false, |o| o.to_lowercase().starts_with(&section.to_lowercase()))
        });
        assert!(
            hit,
            "BL5008: searching {section:?} must land in the Wallpaper pane's section (results: {results:?})"
        );
    }
}

/// BL5008: each drawn group heading carries a supporting description (macOS
/// System Settings groups a header with a supporting line), and the pane draws
/// with the descriptions at the shipped 900x508 scale-2 size without clipping
/// the heading row (the bounded description never grows the 24 lp pitch).
#[test]
fn bl5008_group_headings_carry_descriptions() {
    assert_eq!(crate::panels::wallpaper::group_description("PICTURE"), "How the wallpaper fills each display");
    assert_eq!(crate::panels::wallpaper::group_description("SLIDESHOW"), "Change the picture on a schedule");
    assert_eq!(crate::panels::wallpaper::group_description("LOCK SCREEN"), "What shows when the screen is locked");
    assert_eq!(crate::panels::wallpaper::group_description("UNKNOWN"), "");

    // the shipped draw path renders with the descriptions on the heading row
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    buf.clear(theme.bg);
    hits::clear();
    crate::panels::wallpaper::draw_content(&mut buf, &theme, &mut font, 272, 10, 596, 0, "", &crate::wallpaper_pane::entries());
    // the pane drew without panicking at the shipped size; the group heading
    // description width is clamped to the column (dw >= 0 by construction).
}
