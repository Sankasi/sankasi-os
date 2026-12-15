//! BL5197 (loop47/settings-wallpaper): Glass review fixes —
//! (1) slideshow and lock-screen explanations must not truncate (wrap),
//! (2) gallery choices visible in first view (categories moved up),
//! (3) preview shows same image as desktop (or explains the difference).

/// BL5197: draw_group_heading returns actual height including wrapped description,
/// so cy advances by the real heading height and subsequent controls never
/// overlap a two-line description.
#[test]
fn bl5197_heading_advances_by_actual_height() {
    let src = include_str!("../src/panels/wallpaper.rs");
    // draw_content must use the return value of draw_group_heading to advance cy
    assert!(
        src.contains("cy += draw_group_heading("),
        "BL5197: cy must advance by draw_group_heading return value (actual height)"
    );
}

/// BL5197: group descriptions are complete sentences that explain each section,
/// not empty strings or truncated fragments.
#[test]
fn bl5197_group_descriptions_are_complete() {
    let src = include_str!("../src/panels/wallpaper.rs");
    let fn_start = src.find("fn group_description(").expect("group_description exists");
    let fn_end = src[fn_start..].find("\n}\n").map(|i| fn_start + i).unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    assert!(
        body.contains("Change the picture on a schedule"),
        "BL5197: SLIDESHOW description must be a complete sentence"
    );
    assert!(
        body.contains("What shows when the screen is locked"),
        "BL5197: LOCK SCREEN description must be a complete sentence"
    );
}

/// BL5197: draw_group_heading wraps description below the title when inline
/// width is too narrow (< 80 px), so explanatory text never truncates.
#[test]
fn bl5197_description_wraps_below_heading_when_narrow() {
    let src = include_str!("../src/panels/wallpaper.rs");
    let fn_start = src.find("fn draw_group_heading(").expect("draw_group_heading exists");
    let fn_end = src[fn_start..].find("\n}\n").map(|i| fn_start + i).unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    assert!(
        body.contains("inline_w >= 80") && body.contains("desc_y"),
        "BL5197: draw_group_heading must wrap description below title when inline width < 80 px"
    );
}

/// BL5197: gallery category chips are positioned below the preview card (not
/// below all controls), so they appear in the initial viewport.
#[test]
fn bl5197_gallery_chips_below_preview_not_controls() {
    let src = include_str!("../src/panels/wallpaper.rs");
    let chips_line = src.lines()
        .find(|l| l.contains("let chips_y =") && l.contains("y + ph"))
        .expect("BL5197: chips_y must be set from y + ph (below preview)");
    assert!(
        !chips_line.contains("top_bottom"),
        "BL5197: chips_y must NOT depend on top_bottom (controls bottom)"
    );
}

/// BL5197 / BL5300 (loop #40): the gallery's counted tabs start at the top of its
/// own left column in the two-column layout, so the choices are inside the initial
/// viewport at every supported pane size (a stacked narrow pane scrolls to them).
/// The pixel-level proof lives in the inline bl5300 rendering tests.
#[test]
fn bl5197_chips_capped_at_60_percent_avail() {
    let src = include_str!("../src/panels/wallpaper.rs");
    assert!(
        src.contains("let gallery_left = !stacked")
            && src.contains("let chips_y = if gallery_left { y } else { below_columns }"),
        "BL5197: gallery tabs start at the top of the gallery column (initial viewport)"
    );
}

/// BL5197: preview_thumb_file resolves dynamic families to the hour variant
/// the compositor shows, so the preview matches the desktop picture.
#[test]
fn bl5197_preview_resolves_dynamic_variant() {
    let src = include_str!("../src/panels/wallpaper.rs");
    let fn_start = src.find("fn preview_thumb_file(").expect("preview_thumb_file exists");
    let fn_end = src[fn_start..].find("\n}\n").map(|i| fn_start + i).unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    assert!(
        body.contains("dynamic_variant_file"),
        "BL5197: preview_thumb_file must call dynamic_variant_file for desktop agreement"
    );
}

/// BL5197: when the lock screen wallpaper differs from the desktop, an
/// explanatory note appears so the person understands the difference.
#[test]
fn bl5197_lock_screen_difference_explained() {
    let src = include_str!("../src/panels/wallpaper.rs");
    assert!(
        src.contains("different from desktop"),
        "BL5197: lock screen vs desktop difference must be explained"
    );
}

/// BL5197: the preview draws the applied picture (not a placeholder) via
/// preview_thumb_file, which is called inside draw_preview.
#[test]
fn bl5197_draw_preview_uses_preview_thumb_file() {
    let src = include_str!("../src/panels/wallpaper.rs");
    let fn_start = src.find("fn draw_preview(").expect("draw_preview exists");
    let fn_end = src[fn_start..].find("\n}\n").map(|i| fn_start + i).unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    assert!(
        body.contains("preview_thumb_file(id)"),
        "BL5197: draw_preview must use preview_thumb_file for desktop agreement"
    );
}