//! BL9881 (owner/settings-mac-appearance-pane): the Appearance pane matches macOS System Settings > Appearance.
//!
//! - Sections in the macOS order: Appearance (Light/Dark/Auto), Liquid Glass (slider + live preview),
//!   Theme (Color circles with Multicolor first, Text highlight color, Icon & widget style, Folder color),
//!   Windows (Sidebar icon size), Text size, Fonts.
//! - The legacy Palette dropdown, the floating "Live preview" block, the duplicate Accessibility block and
//!   the empty APP THEME header are gone; the accessibility toggles now live in the Accessibility pane.
//! - The new settings persist in desktop.json with validation and macOS defaults.
use super::*;

/// Draw the Appearance pane into a fresh buffer and return the drawn texts.
fn draw_appearance_texts(theme: &Theme) -> Vec<String> {
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    let mut pane = Renderer::new(900, 1600);
    pane.clear(theme.bg);
    draw_appearance(&mut pane, &theme, &mut FontCache::new(13.0), 272, 16, 596);
    TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect())
}

fn hit_acts() -> Vec<Act> {
    hits::all().into_iter().map(|h| h.act).collect()
}

#[test]
fn bl9881_sections_match_the_macos_order() {
    let texts = draw_appearance_texts(&Theme::dark());
    let pos = |needle: &str| texts.iter().position(|t| t == needle);
    // The macOS group names, in the macOS order.
    let appearance = pos("APPEARANCE").expect("APPEARANCE section");
    let glass = pos("LIQUID GLASS").expect("LIQUID GLASS section");
    let theme_h = pos("THEME").expect("THEME section");
    let windows = pos("WINDOWS").expect("WINDOWS section");
    let text_size = pos("TEXT SIZE").expect("TEXT SIZE section");
    let fonts = pos("FONTS").expect("FONTS section");
    assert!(appearance < glass && glass < theme_h && theme_h < windows && windows < text_size && text_size < fonts,
        "macOS order broken: {texts:?}");
    // The macOS rows inside Theme / Windows.
    for row in ["Color", "Text highlight color", "Icon & widget style", "Folder color", "Sidebar icon size"] {
        assert!(texts.iter().any(|t| t == row), "missing row {row}: {texts:?}");
    }
    // The legacy blocks are gone: the Palette dropdown, the floating "Live preview", the duplicate
    // Accessibility section and the APP THEME header.
    for legacy in ["Palette", "Live preview", "ACCESSIBILITY", "APP THEME", "Accent colour", "ACCENT COLOUR"] {
        assert!(!texts.iter().any(|t| t.eq_ignore_ascii_case(legacy)), "legacy {legacy:?} still in the pane: {texts:?}");
    }
}

#[test]
fn bl9881_new_controls_are_registered_as_hits() {
    hits::clear();
    let theme = Theme::dark();
    let mut pane = Renderer::new(900, 1600);
    pane.clear(theme.bg);
    draw_appearance(&mut pane, &theme, &mut FontCache::new(13.0), 272, 16, 596);
    let acts = hit_acts();
    assert!(acts.contains(&Act::AccentMulticolor), "the Multicolor wheel is a control: {acts:?}");
    assert!(acts.iter().any(|a| matches!(a, Act::LiquidGlassSlider { .. })), "the Liquid Glass slider: {acts:?}");
    assert!(acts.contains(&Act::TextHighlightPopup), "the Text highlight popup row: {acts:?}");
    assert!(acts.contains(&Act::FolderColorPopup), "the Folder color popup row: {acts:?}");
    assert!(acts.contains(&Act::SidebarIconSizePopup), "the Sidebar icon size popup row: {acts:?}");
    for style in ["default", "dark", "clear", "tinted"] {
        assert!(acts.iter().any(|a| matches!(a, Act::IconStyle(s) if s == style)), "Icon & widget style tile {style}: {acts:?}");
    }
}

#[test]
fn bl9881_the_accessibility_and_app_theme_controls_left_the_pane() {
    hits::clear();
    let theme = Theme::dark();
    let mut pane = Renderer::new(900, 1600);
    pane.clear(theme.bg);
    draw_appearance(&mut pane, &theme, &mut FontCache::new(13.0), 272, 16, 596);
    let acts = hit_acts();
    for gone in [
        Act::HighContrast,
        Act::ReduceTransparency,
        Act::LargeText,
        Act::ScreenReader,
        Act::ReduceMotion,
        Act::CursorSize,
    ] {
        assert!(!acts.contains(&gone), "the accessibility control {gone:?} no longer sits in the Appearance pane");
    }
    assert!(!acts.iter().any(|a| matches!(a, Act::AppThemeOverride(_))), "APP THEME is gone: {acts:?}");
}

#[test]
fn bl9881_the_accessibility_pane_hosts_the_moved_toggles() {
    hits::clear();
    let theme = Theme::dark();
    let mut pane = Renderer::new(900, 1600);
    pane.clear(theme.bg);
    draw_accessibility_for_test(&mut pane, &theme, &mut FontCache::new(13.0), 272, 16, 596);
    let acts = hit_acts();
    // The toggles the Appearance pane used to duplicate.
    assert!(acts.contains(&Act::LargeText), "Large text moved into the Accessibility pane: {acts:?}");
    assert!(acts.contains(&Act::ReduceTransparency), "Reduce transparency moved into the Accessibility pane: {acts:?}");
    // The ones that were already there stay.
    assert!(acts.contains(&Act::HighContrast) && acts.contains(&Act::ScreenReader) && acts.contains(&Act::ReduceMotion),
        "the existing accessibility controls stay: {acts:?}");
}

#[test]
fn bl9881_liquid_glass_slider_writes_the_percentage() {
    crate::desktop_config::set_liquid_glass(50).unwrap();
    let before = crate::desktop_config::load().liquid_glass;
    assert_eq!(before, 50);
    // Draw the pane so the slider registers its hit, then write through perform_slider at the track
    // position: a quarter along is 25 %.
    hits::clear();
    let theme = Theme::dark();
    let mut pane = Renderer::new(900, 1600);
    pane.clear(theme.bg);
    draw_appearance(&mut pane, &theme, &mut FontCache::new(13.0), 272, 16, 596);
    let hit = hits::all().into_iter().find(|h| matches!(h.act, Act::LiquidGlassSlider { .. })).expect("the slider");
    let (track_x, track_w) = match hit.act {
        Act::LiquidGlassSlider { track_x, track_w } => (track_x, track_w),
        _ => unreachable!(),
    };
    let msg = hits::perform_slider(&hit.act, track_x + track_w / 4).unwrap();
    assert_eq!(msg, "liquid glass 25%");
    let cfg = crate::desktop_config::load();
    assert_eq!(cfg.liquid_glass, 25);
    // And the clamping holds at both ends and beyond.
    crate::desktop_config::set_liquid_glass(150).unwrap();
    assert_eq!(crate::desktop_config::load().liquid_glass, 100, "clamped high");
    crate::desktop_config::set_liquid_glass(0).unwrap();
    assert_eq!(crate::desktop_config::load().liquid_glass, 0, "the left end is legal");
}

#[test]
fn bl9881_theme_rows_validate_and_persist() {
    // Text highlight color: a known id persists; an unknown one is rejected.
    assert!(hits::perform(&Act::TextHighlightPick("graphite".into())).is_ok());
    assert_eq!(crate::desktop_config::load().text_highlight_color, "graphite");
    assert!(hits::perform(&Act::TextHighlightPick("chartreuse".into())).is_err(), "unknown colour rejected");
    assert_eq!(crate::desktop_config::load().text_highlight_color, "graphite", "the rejected pick changed nothing");
    // Icon & widget style: default/dark/clear/tinted only.
    assert!(hits::perform(&Act::IconStyle("tinted".into())).is_ok());
    assert_eq!(crate::desktop_config::load().icon_widget_style, "tinted");
    assert!(hits::perform(&Act::IconStyle("neon".into())).is_err());
    // Folder color likewise.
    assert!(hits::perform(&Act::FolderColorPick("purple".into())).is_ok());
    assert_eq!(crate::desktop_config::load().folder_color, "purple");
    assert!(hits::perform(&Act::FolderColorPick("plaid".into())).is_err());
}

#[test]
fn bl9881_sidebar_icon_size_row_validates() {
    assert!(hits::perform(&Act::SidebarIconSizePick("large".into())).is_ok());
    assert_eq!(crate::desktop_config::load().sidebar_icon_size, "large");
    assert!(hits::perform(&Act::SidebarIconSizePick("huge".into())).is_err());
    assert_eq!(crate::desktop_config::load().sidebar_icon_size, "large", "the rejected pick changed nothing");
}

#[test]
fn bl9881_multicolor_and_the_colour_circles_are_exclusive() {
    let swatch = crate::desktop_config::available_accent_colours()[0].0.to_string();
    // Picking a colour circle turns the Multicolor wheel off...
    crate::desktop_config::set_accent_multicolor(true).unwrap();
    assert!(hits::perform(&Act::Accent(swatch.clone())).is_ok());
    assert!(!crate::desktop_config::load().accent_multicolor, "the colour circle turns Multicolor off");
    assert_eq!(crate::desktop_config::load().accent_colour, swatch);
    // ...and picking the wheel leaves the last circle selected but unmarked.
    assert!(hits::perform(&Act::AccentMulticolor).is_ok());
    let cfg = crate::desktop_config::load();
    assert!(cfg.accent_multicolor, "the wheel is the selection now");
    assert_eq!(cfg.accent_colour, swatch, "the circle selection is kept underneath");
}

#[test]
fn bl9881_popups_open_one_at_a_time_and_close_after_a_pick() {
    // Opening a popup: the option rows appear in the frame drawn while it is open.
    assert!(super::appearance_popup_toggle("text-highlight"));
    assert!(!super::appearance_popup_toggle("text-highlight"), "the same row again closes it");
    assert!(super::appearance_popup_toggle("text-highlight"));
    assert!(super::appearance_popup_toggle("folder-color"));
    assert_eq!(super::appearance_popup_open(), Some("folder-color"), "opening another closes this one");
    super::appearance_popup_close();
    // Picking an option closes the popup (macOS behaviour).
    hits::perform(&Act::TextHighlightPopup).unwrap();
    assert!(super::appearance_popup_open().is_some(), "the popup is open for the pick");
    hits::perform(&Act::TextHighlightPick("green".into())).unwrap();
    assert_eq!(super::appearance_popup_open(), None, "the pick closed the popup");
    assert_eq!(crate::desktop_config::load().text_highlight_color, "green");
    super::appearance_popup_close();
}

#[test]
fn bl9881_the_new_settings_default_like_macos_and_roundtrip() {
    let cfg = crate::desktop_config::DesktopConfig::default();
    assert_eq!(cfg.liquid_glass, 50, "the macOS Liquid Glass default");
    assert!(!cfg.accent_multicolor);
    assert_eq!(cfg.text_highlight_color, "automatic");
    assert_eq!(cfg.icon_widget_style, "default");
    assert_eq!(cfg.folder_color, "automatic");
    assert_eq!(cfg.sidebar_icon_size, "medium");
    // The fields survive a save/load roundtrip through desktop.json.
    let mut saved = cfg;
    saved.liquid_glass = 80;
    saved.icon_widget_style = "dark".into();
    saved.sidebar_icon_size = "small".into();
    crate::desktop_config::save(&saved).unwrap();
    let back = crate::desktop_config::load();
    assert_eq!(back.liquid_glass, 80);
    assert_eq!(back.icon_widget_style, "dark");
    assert_eq!(back.sidebar_icon_size, "small");
}

#[test]
fn bl9881_the_search_vocabulary_names_the_macos_sections() {
    let names: Vec<String> = {
        let raw = include_str!("../../data/vocab/appearance.toml");
        let mut names = Vec::new();
        for line in raw.lines() {
            if let Some(rest) = line.strip_prefix("name = ") {
                names.push(rest.trim_matches('"').to_string());
            }
        }
        names
    };
    for section in ["Appearance", "Liquid Glass", "Color", "Text highlight color", "Icon & widget style", "Folder color", "Windows"] {
        assert!(names.iter().any(|n| n == section), "vocab section {section:?} missing: {names:?}");
    }
    // The legacy sections and the accessibility duplicates are out of the Appearance vocabulary.
    for legacy in ["Palette", "Accent Colour", "Reduced motion", "High contrast", "Reduce transparency", "Large text", "Cursor size"] {
        assert!(!names.iter().any(|n| n == legacy), "vocab still names {legacy:?}: {names:?}");
    }
}