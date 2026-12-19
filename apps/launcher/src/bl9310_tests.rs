//! BL9310 (astra47/launcher-grid-labels): launcher grid labels use friendly
//! display names from .desktop files with two-line middle-truncation at 14 chars;
//! full name revealed on hover/focus via tooltip anchored to tile.

use super::*;

/// BL9310: short names like "GIMP" (4 chars) display untruncated — no ellipsis.
#[test]
fn bl9310_gimp_displays_as_gimp_not_truncated() {
    let app = AppEntry {
        app_id: "gimp.desktop".into(),
        name: "GNU Image Manipulation Program".into(),
        generic_name: Some("GIMP".into()),
        icon_png: None,
        instance_count: 0,
        update_count: 0,
    };
    assert_eq!(
        app.display_name(), "GIMP",
        "BL9310: GIMP must display as 'GIMP' not truncated"
    );
}

/// BL9310: names ≤ 14 chars display untruncated on a single line.
#[test]
fn bl9310_short_names_display_untruncated() {
    for name in &["Files", "Terminal", "Image Editor"] {
        let app = AppEntry {
            app_id: "test.desktop".into(),
            name: name.to_string(),
            generic_name: None,
            icon_png: None,
        instance_count: 0,
        update_count: 0,
        };
        assert_eq!(
            app.display_name(), *name,
            "BL9310: '{}' ({} chars) must display untruncated",
            name, name.chars().count()
        );
    }
}

/// BL5286 (defect/01-desktop, loop #121, review 2026-12-17-2046) retires BL9310's middle-truncation: "GNU Im…rogram"
/// wrapped into orphan fragments that crowded the neighbouring cells on 01-desktop.png. A long name reaches the tile
/// whole — BL9830's word-boundary wrap (tile_label_lines, up to four lines the tile's caption band carries) contains
/// it — and a tile never renders without a caption.
#[test]
fn bl5286_long_names_reach_the_tile_whole_and_are_contained_by_the_wrap() {
    let app = AppEntry {
        app_id: "gimp-full.desktop".into(),
        name: "GNU Image Manipulation Program".into(),
        generic_name: None,
        icon_png: None,
        instance_count: 0,
        update_count: 0,
    };
    let dn = app.display_name();
    assert_eq!(dn, "GNU Image Manipulation Program", "BL5286: the long name reaches the tile whole");
    let font = sankasi_toolkit::text::FontCache::with_weight(11.0, 600);
    let lines = tile_label_lines(&dn, &font, 72.0 - 8.0);
    assert_eq!(lines.join(" "), dn, "BL5286: the wrap keeps every word of the name, in order");
    assert!(lines.len() <= 4, "BL5286: the caption takes {} lines", lines.len());
    assert!(lines.iter().all(|l| font.measure(l) <= 72.0 - 8.0), "BL5286: every line fits the tile's label width");
}

/// BL5286: a Terminal whose discovery handed back an empty Name and an empty GenericName still gets a caption — the
/// app id's own words — so no tile on the grid is ever captionless (the capture's "Terminal has no caption").
#[test]
fn bl5286_blank_names_fall_back_to_the_humanised_app_id() {
    let blank = AppEntry {
        app_id: "sankasi-terminal".into(),
        name: String::new(),
        generic_name: Some(String::new()),
        icon_png: None,
        instance_count: 0,
        update_count: 0,
    };
    assert_eq!(blank.display_name(), "Sankasi Terminal");
}
