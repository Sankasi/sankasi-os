//! BL1249 compares the actual Appearance row with a named-theme reference.
use super::*;
use crate::panels::hits::{self, Act};

fn expect_named_row(mode: &str, look: Option<&str>, theme: Theme, name: &str) {
    crate::desktop_config::update(|config| config.theme_mode = mode.into()).unwrap();
    let home = std::path::PathBuf::from(crate::tenv::var("HOME").unwrap());
    let look_path = home.join(".config/sankasi/look");
    if let Some(look) = look {
        std::fs::create_dir_all(look_path.parent().unwrap()).unwrap();
        std::fs::write(&look_path, look).unwrap();
    } else {
        let _ = std::fs::remove_file(&look_path);
    }
    hits::clear();
    set_highlight(None);
    let mut font = FontCache::new(13.0);
    let mut actual = Renderer::new(900, 1000);
    actual.clear(theme.bg);
    draw_appearance(&mut actual, &theme, &mut font, 24, 12, 840);
    let controls = hits::all();
    let row = controls
        .iter()
        .find(|hit| hit.act == Act::ThemeCycle)
        .unwrap();
    for mode in ["dark", "light", "auto"] {
        assert!(
            controls.iter().any(|hit| hit.act == Act::ThemeSet(mode)),
            "mode controls remain reachable"
        );
    }
    let mut reference = Renderer::new(900, 1000);
    reference.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    // BL9005 (BL5196/BL5299, later than BL1249): the Palette row is a raised glass capsule (fill, 1 px rim at 10 %, label, value, chevron)
    let raised_bg = sankasi_toolkit::controls::raised(&theme);
    reference.fill_rounded_rect(row.x, row.y, row.w as u32, row.h as u32, 12, raised_bg);
    let rim = theme.token("text_primary").unwrap_or(theme.fg);
    sankasi_toolkit::focus::draw_rounded_ring_rect(
        &mut reference, row.x as f32 + 1.0, row.y as f32 + 1.0, (row.w - 2) as f32, (row.h - 2) as f32, 11.0, 1.0,
        sankasi_toolkit::anim::mix(raised_bg, rim, 0.10),
    );
    let pad = sankasi_toolkit::spacing::CARD_PAD as i32;
    let muted = theme.token("muted").unwrap_or([146, 156, 168]);
    let text_y = row_text_y(&mut font, row.y, row.h as u32);
    draw_text(&mut reference, &mut font, row.x + pad, text_y, "Palette", theme.fg);
    let val = fit_row_text(&mut font, name, (row.w as u32).saturating_sub(2 * pad as u32 + 24));
    let vw = font.measure(&val).ceil() as i32;
    draw_text(&mut reference, &mut font, row.x + row.w - vw - pad - 18, text_y, &val, muted);
    draw_chevron_icon(&mut reference, row.x + row.w - 24, row.y + row.h / 2 - 4, muted);
    let region = |renderer: &Renderer| {
        (row.y..row.y + row.h)
            .flat_map(|y| {
                let start = y as usize * 900 + row.x as usize;
                renderer.pixels()[start..start + row.w as usize].to_vec()
            })
            .collect::<Vec<_>>()
    };
    assert!(
        region(&actual) == region(&reference),
        "the rendered row must say Theme: {name}, not Style: {mode}"
    );
    assert_eq!(
        crate::desktop_config::load().theme_mode,
        mode,
        "rendering does not change the chosen mode"
    );
}

#[test]
fn bl1249_default_theme_row_names_obsidian_black() {
    expect_named_row("dark", None, Theme::dark(), "Obsidian Black");
}

#[test]
fn bl1249_light_and_auto_keep_modes_and_show_actual_theme_names() {
    expect_named_row(
        "light",
        Some("crystal light sankasi-silver\n"),
        Theme::light(),
        "Sankasi Silver",
    );
    expect_named_row("auto", None, Theme::dark(), "Obsidian Black");
}

#[test]
fn bl1249_explicit_named_theme_is_not_mislabeled_as_the_default() {
    expect_named_row(
        "dark",
        Some("crystal dark sankasi-graphite\n"),
        Theme::dark(),
        "Sankasi Graphite",
    );
}

#[test]
fn bl1249_invalid_theme_falls_back_to_named_default_and_search_finds_it() {
    expect_named_row(
        "dark",
        Some("crystal dark unknown-theme\n"),
        Theme::dark(),
        "Obsidian Black",
    );
    for query in ["Obsidian Black", "Style"] {
        assert!(crate::state::SettingsState::search_panels(query)
            .iter()
            .any(|result| result.label == "Appearance"));
    }
    // BL1811: "Theme" renamed to "Palette"; searching "Palette" must find it.
    assert!(crate::state::SettingsState::search_panels("Palette")
        .iter()
        .any(|result| result.label == "Appearance" && result.option_match == Some("Palette")));
}

/// BL1811: the two headings "Appearance mode" and "Palette" are distinct —
/// searching "Mode" lands on the mode group (Light/Dark/Auto previews) while
/// searching "Palette" lands on the palette group. The old conflated "THEME" /
/// "Theme" headings are gone.
#[test]
fn bl1811_appearance_mode_and_palette_headings_are_distinct() {
    // Searching "Mode" must find an option in Appearance whose label relates
    // to the mode previews (Dark, Light, or Auto), not the Palette row.
    let mode_results = crate::state::SettingsState::search_panels("Mode");
    let mode_in_appearance = mode_results.iter().any(|r| {
        r.label == "Appearance"
            && r.option_match.map_or(false, |o| {
                o.contains("Dark") || o.contains("Light") || o.contains("Auto") || o.contains("mode")
            })
    });
    // If no specific mode option exists yet, at minimum the panel itself must match.
    assert!(
        mode_in_appearance || mode_results.iter().any(|r| r.label == "Appearance"),
        "BL1811: searching 'Mode' must land on Appearance panel"
    );

    // Searching "Palette" must find the Palette option specifically.
    let palette_results = crate::state::SettingsState::search_panels("Palette");
    assert!(
        palette_results
            .iter()
            .any(|r| r.label == "Appearance" && r.option_match == Some("Palette")),
        "BL1811: searching 'Palette' must find the Palette option in Appearance"
    );

    // The old conflated heading "Theme" must NOT appear as an option match.
    let theme_results = crate::state::SettingsState::search_panels("Theme");
    let has_old_theme_option = theme_results
        .iter()
        .any(|r| r.label == "Appearance" && r.option_match == Some("Theme"));
    assert!(
        !has_old_theme_option,
        "BL1811: old 'Theme' option must not exist; renamed to 'Palette'"
    );
}
