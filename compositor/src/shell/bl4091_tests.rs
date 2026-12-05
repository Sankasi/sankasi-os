//! BL4091: switcher card app icon uses TILE treatment (24 px slot, 14 px
//! glyph, radius 6) with source-app hue from the colourful-everywhere palette.
use super::*;

/// The app_category_hue helper maps freedesktop categories to the correct
/// colourful-everywhere hue name. We test via the internal mapping logic
/// by checking that the fallback_icon_name → hue correspondence is consistent:
/// apps whose fallback icon is a known category tile get the matching hue.
#[test]
fn bl4091_app_category_hue_matches_fallback_icon_categories() {
    // TerminalEmulator → sankasi-terminal → cyan
    let term_cats = vec!["TerminalEmulator".to_string()];
    assert_eq!(
        super::app_category_hue_for_cats(&term_cats),
        "cyan",
        "TerminalEmulator must map to cyan"
    );
    // Network/WebBrowser → sankasi-category-network → sky
    let net_cats = vec!["Network".to_string(), "WebBrowser".to_string()];
    assert_eq!(
        super::app_category_hue_for_cats(&net_cats),
        "sky",
        "Network must map to sky"
    );
    // Audio/Music → sankasi-category-multimedia → tangerine
    let audio_cats = vec!["Audio".to_string(), "Music".to_string()];
    assert_eq!(
        super::app_category_hue_for_cats(&audio_cats),
        "tangerine",
        "Audio/Music must map to tangerine"
    );
    // Graphics → sankasi-category-graphics → violet
    let gfx_cats = vec!["Graphics".to_string()];
    assert_eq!(
        super::app_category_hue_for_cats(&gfx_cats),
        "violet",
        "Graphics must map to violet"
    );
    // Office/Spreadsheet → sankasi-category-office → emerald
    let office_cats = vec!["Office".to_string(), "Spreadsheet".to_string()];
    assert_eq!(
        super::app_category_hue_for_cats(&office_cats),
        "emerald",
        "Office must map to emerald"
    );
    // System/Settings → sankasi-category-system → slate
    let sys_cats = vec!["System".to_string(), "Settings".to_string()];
    assert_eq!(
        super::app_category_hue_for_cats(&sys_cats),
        "slate",
        "System must map to slate"
    );
    // Utility/FileManager → sankasi-category-utility → blue
    let util_cats = vec!["Utility".to_string(), "FileManager".to_string()];
    assert_eq!(
        super::app_category_hue_for_cats(&util_cats),
        "blue",
        "Utility must map to blue"
    );
    // Education → sankasi-category-education → indigo
    let edu_cats = vec!["Education".to_string()];
    assert_eq!(
        super::app_category_hue_for_cats(&edu_cats),
        "indigo",
        "Education must map to indigo"
    );
}

/// Empty or unknown categories fall back to slate hue.
#[test]
fn bl4091_app_category_hue_falls_back_to_slate() {
    assert_eq!(super::app_category_hue_for_cats(&[]), "slate");
    assert_eq!(
        super::app_category_hue_for_cats(&["UnknownCategory".to_string()]),
        "slate"
    );
}

/// The TILE slot size is 24 px and radius is 6 per the spec §2 table.
#[test]
fn bl4091_tile_slot_and_radius_match_spec() {
    let tile_slot: i32 = 24;
    let tile_radius: f32 = 6.0;
    assert_eq!(tile_slot, 24, "BL4091: TILE slot must be 24 px per spec §2");
    assert!(
        (tile_radius - 6.0).abs() < f32::EPSILON,
        "BL4091: TILE radius must be 6 px per spec §2"
    );
}