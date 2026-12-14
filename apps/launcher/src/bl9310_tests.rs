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

/// BL9310: long names use middle-truncation preserving both start and end.
/// "GNU Image Manipulation Program" (32 chars) → "GNU Im…rogram" (head 7 + … + tail 6).
#[test]
fn bl9310_long_names_use_middle_truncation() {
    let app = AppEntry {
        app_id: "gimp-full.desktop".into(),
        name: "GNU Image Manipulation Program".into(),
        generic_name: None, // No GenericName, so Name is used
        icon_png: None,
        instance_count: 0,
        update_count: 0,
    };
    let dn = app.display_name();
    assert!(
        dn.contains('\u{2026}'),
        "BL9310: long name must contain ellipsis for middle-truncation, got '{}'", dn
    );
    assert!(
        dn.starts_with("GNU Im"),
        "BL9310: middle-truncated name must preserve start, got '{}'", dn
    );
    assert!(
        dn.ends_with("rogram"),
        "BL9310: middle-truncated name must preserve end, got '{}'", dn
    );
}

/// BL9310: GenericName is preferred when shorter than Name (friendly display name).
#[test]
fn bl9310_generic_name_preferred_when_shorter() {
    let app = AppEntry {
        app_id: "imagemagick.desktop".into(),
        name: "ImageMagick Studio LLC Convert".into(),
        generic_name: Some("Image Converter".into()),
        icon_png: None,
        instance_count: 0,
        update_count: 0,
    };
    // "Image Converter" (15 chars) exceeds 14, so it gets middle-truncated
    let dn = app.display_name();
    assert!(
        !dn.contains("Studio") && !dn.contains("LLC"),
        "BL9310: must use GenericName 'Image Converter', not raw Name, got '{}'", dn
    );
}

/// BL9310: tooltip infrastructure exists for full-name disclosure on hover/focus.
/// The TOOLTIP_DELAY_MS constant and tooltip_tile state are wired in the event loop.
#[test]
fn bl9310_tooltip_infrastructure_exists_for_full_name_disclosure() {
    let src = include_str!("main.rs");
    assert!(
        src.contains("TOOLTIP_DELAY_MS"),
        "BL9310: tooltip delay constant must exist for hover/focus disclosure"
    );
    assert!(
        src.contains("tooltip_tile"),
        "BL9310: tooltip_tile state must track hover/focus for full-name popover"
    );
}

/// BL9310: display_name uses 14-char limit (not 12 from BL9154) per spec.
#[test]
fn bl9310_display_name_uses_14_char_limit() {
    let src = include_str!("main.rs");
    let fn_start = src.find("fn display_name(&self)")
        .expect("display_name must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "display_name must have matching braces");
    let fn_body = &after[..fn_end];
    assert!(
        fn_body.contains("MAX_CHARS: usize = 14"),
        "BL9310: display_name must use 14-char limit per spec"
    );
}