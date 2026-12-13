//! BL3910: design strict review — featured card differentiation, 4-column grid, app-specific icons.

use crate::browse_model;

/// BL3910 as superseded by BL4459 (responsive columns): at or above DEFAULT_WINDOW_W the grid keeps
/// 4 columns; below it the count drops so no card clips under CARD_MIN_W.
#[test]
fn bl3910_column_count_is_always_four() {
    for w in [1200u32, 1920, 2560, 3840] {
        assert_eq!(browse_model::cols(w), 4, "BL3910/BL4459: wide window must be 4 cols at {w}");
    }
    assert!(browse_model::cols(800) < 4, "BL4459: a narrow window drops columns");
    for w in [800u32, 900] {
        assert!(
            browse_model::card_w(w) >= browse_model::CARD_MIN_W,
            "BL4459: cards stay at or above the minimum at {w}"
        );
    }
}

/// BL3910: rows per page are always 3 (12 cards / 4 columns).
#[test]
fn bl3910_rows_are_three_for_all_widths() {
    assert_eq!(browse_model::rows(1200), 3);
    assert_eq!(browse_model::rows(1920), 3);
    assert_eq!(browse_model::rows(2560), 3);
}

/// BL3910: cards still fill available width at 4 columns without exceeding window bounds.
#[test]
fn bl3910_cards_fill_width_at_four_columns() {
    for w in [1200u32, 1500, 1920, 2560] {
        let c = browse_model::cols(w);
        assert_eq!(c, 4, "BL3910: must be 4 columns at {w}");
        let last = browse_model::card_rect_w(c - 1, w);
        assert!(
            last.0 + last.2 <= w as i32 - 30 + 1,
            "BL3910: last column fits at {w}: {:?}",
            last
        );
        assert!(
            last.2 >= browse_model::CARD_MIN_W,
            "BL3910: no card under minimum at {w}"
        );
    }
}

/// BL3910 as superseded by BL3962 (design spec, design-review/design-store/spec.md section 1): the featured card title is title3
/// (18 / 24, weight 650), not title1.
#[test]
fn bl3910_featured_card_uses_title1_role() {
    // The draw_featured function in ui_browse.rs now uses Role::Title1 instead of
    // draw_title. We verify this by checking the source contains the correct call.
    let source = include_str!("ui_browse.rs");
    assert!(
        source.contains("Role::Title3"),
        "BL3962: draw_featured must use Role::Title3 for featured card title"
    );
    // Verify it's in the featured hero drawing context, not elsewhere.
    let featured_section = &source[source.find("fn draw_featured").unwrap_or(0)..];
    let title1_in_featured = featured_section[..featured_section.find("\nfn ").unwrap_or(featured_section.len())]
        .contains("Role::Title3");
    assert!(
        title1_in_featured,
        "BL3962: Role::Title3 must be used inside draw_featured"
    );
}

/// BL3910: featured card icon uses app-specific icon loader, not generic artwork.
/// The draw_featured function calls icon_loader::first_icon with app-specific candidates.
#[test]
fn bl3910_featured_card_uses_app_specific_icons() {
    // BL5604/BL9008 (newer): the featured card is the v3 hero carousel, which draws the app's own icon through icon_loader
    let source = include_str!("v3_discover.rs");
    let hero_section = &source[source.find("fn draw_hero_carousel").expect("the v3 hero exists")..];
    let end = hero_section.find("\nfn ").unwrap_or(hero_section.len());
    let hero_body = &hero_section[..end];
    assert!(
        hero_body.contains("icon_candidates") && hero_body.contains("first_icon"),
        "BL3910: the hero must use icon_loader for app-specific icons"
    );
    // Verify fallback to identity_tile (not generic "S" artwork).
    assert!(
        hero_body.contains("identity_tile"),
        "BL3910: the hero must fall back to identity_tile, not generic artwork"
    );
}

/// BL3910: PER_PAGE remains 12 (4 cols × 3 rows) after column reduction.
#[test]
fn bl3910_per_page_remains_twelve() {
    assert_eq!(
        browse_model::PER_PAGE, 12,
        "BL3910: PER_PAGE must remain 12 (4×3)"
    );
}

/// BL3910: page count calculation works correctly with 4-column layout.
#[test]
fn bl3910_page_count_with_four_columns() {
    assert_eq!(browse_model::page_count(0), 1);
    assert_eq!(browse_model::page_count(12), 1);
    assert_eq!(browse_model::page_count(13), 2);
    assert_eq!(browse_model::page_count(24), 2);
    assert_eq!(browse_model::page_count(25), 3);
}