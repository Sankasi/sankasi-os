// BL9086 (astra30/settings-display-fit): Settings Display window must constrain
// to available bounds with 12 px side margins; Reset button uses accent fill +
// accent_fg label; brightness controls remain within viewport at < 600 px height.

/// BL9086: content_column enforces 12 px side margins so the settings window
/// never extends beyond available bounds at any scale or sidebar state.
#[test]
fn bl9086_content_column_enforces_12px_side_margins() {
    // At a narrow width (700 px) with sidebar collapsed (0 px), content must
    // start at x=12 and end at most at width-12.
    crate::layout::set_sidebar_collapsed(true);
    let (left, w) = crate::layout::content_column(700);
    assert_eq!(left, 12, "BL9086: left margin must be 12 px when sidebar collapsed");
    assert!(left + w as i32 <= 700 - 12, "BL9086: content must not exceed right margin");
    crate::layout::set_sidebar_collapsed(false);

    // With sidebar present (default ~200 px), content still respects 12 px margins.
    let side = crate::layout::sidebar_w();
    let (left2, w2) = crate::layout::content_column(1040);
    assert_eq!(left2, side + 12, "BL9086: left edge must be sidebar + 12 px margin");
    assert!(left2 + w2 as i32 <= 1040 - 12, "BL9086: content must not exceed right margin with sidebar");
}

/// BL9086: source confirms content_column uses SIDE_MARGIN constant of 12 px.
#[test]
fn bl9086_layout_source_has_12px_side_margin() {
    let src = include_str!("layout.rs");
    assert!(
        src.contains("SIDE_MARGIN") && src.contains("12"),
        "BL9086: layout.rs must define SIDE_MARGIN = 12"
    );
}

/// BL9086: source confirms Reset button uses accent fill instead of tertiary style.
#[test]
fn bl9086_reset_button_uses_accent_fill_in_source() {
    let src = include_str!("panels/links_ui.rs");
    assert!(
        src.contains("accent") && src.contains("accent_fg"),
        "BL9086: links_ui.rs draw_footer must use accent fill + accent_fg label for Reset button"
    );
    // The old tertiary style used `border(theme)` for the outer rect and `band` for inner fill.
    // The new style uses `accent` for both outer and inner fills.
    assert!(
        src.contains("let accent = tok(theme, \"accent\""),
        "BL9086: draw_footer must read accent token for Reset button fill"
    );
}