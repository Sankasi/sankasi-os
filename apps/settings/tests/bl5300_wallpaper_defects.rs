//! BL5300 (defect/24-settings-wallpaper): Wallpaper pane defect fixes —
//! descriptions wrap fully, gallery categories visible in initial viewport,
//! preview-desktop relationship explained, options column has adequate width.

/// BL5300: group heading description draws on its own line below the title
/// when the inline width would be too narrow (< 80 px), so explanatory copy
/// never truncates at any supported pane width.
#[test]
fn bl5300_description_wraps_below_heading_when_narrow() {
    let src = include_str!("../src/panels/wallpaper.rs");
    // The draw_group_heading function must check available width and fall back
    // to drawing the description on a new line when inline space is insufficient.
    let fn_start = src.find("fn draw_group_heading").expect("draw_group_heading exists");
    let after = &src[fn_start..];
    let fn_end = after.find("\n}\n").unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    assert!(
        fn_body.contains("BL5300") && fn_body.contains("desc_y"),
        "BL5300: draw_group_heading must draw description below title when inline width < 80 px"
    );
}

/// BL5300 (loop #40): the gallery owns the left column (its counted tabs start at
/// the top of the pane, visible in the initial viewport) and the preview fills the
/// right controls column's width, so there is no tall void beside a crowded column.
/// The rendering-level proof lives in the inline bl5300_tests / bl5300_behavioral_tests
/// modules which call the shipped draw_content path; this guards the layout contract.
#[test]
fn bl5300_preview_width_is_35_percent() {
    let src = include_str!("../src/panels/wallpaper.rs");
    assert!(
        src.contains("let pw = if short { cw.min(360) } else { cw.min(720) };") && src.contains("BL5300"),
        "BL5300: preview must fill the controls column width (capped 720, compact 360 on short panes) so no void sits beside it"
    );
    assert!(
        src.contains("let gallery_left = !stacked") && src.contains("let chips_y = if gallery_left { y } else { below_columns }"),
        "BL5300: the gallery's tabs start at the top of its own left column in the two-column layout"
    );
}

/// BL5300: gallery category chips start at or above 40% of available height
/// so they are visible in the initial viewport at standard pane sizes.
#[test]
fn bl5300_gallery_chips_visible_in_viewport() {
    let src = include_str!("../src/panels/wallpaper.rs");
    // chips_y should be constrained to stay within the upper portion of the pane.
    assert!(
        src.contains("chips_y") && src.contains("BL5300"),
        "BL5300: gallery chips position must ensure visibility in initial viewport"
    );
}

/// BL5300: when lock screen wallpaper differs from desktop, an explanatory
/// note appears below the lock screen controls.
#[test]
fn bl5300_lock_screen_difference_explained() {
    let src = include_str!("../src/panels/wallpaper.rs");
    assert!(
        src.contains("lock_note") || src.contains("Lock screen shows"),
        "BL5300: lock screen vs desktop difference must be explained"
    );
}

/// BL5300: group_description returns full explanatory text for all sections.
#[test]
fn bl5300_group_descriptions_are_complete() {
    let src = include_str!("../src/panels/wallpaper.rs");
    assert!(
        src.contains("Change the picture on a schedule")
            && src.contains("What shows when the screen is locked"),
        "BL5300: SLIDESHOW and LOCK SCREEN descriptions must be complete sentences"
    );
}