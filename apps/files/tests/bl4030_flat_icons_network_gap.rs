//! BL4030: Flat sidebar icons and Network section gap fix — source assertions
//! verifying that sidebar icons use flat single-tone glyphs (BL3982) and the
//! Network section gap closes to standard spacing when storage is hidden.

/// BL4030: sidebar.rs has BL4030 comment documenting the Network gap fix.
#[test]
fn bl4030_comment_present() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("BL4030") && src.contains("Network"),
        "sidebar.rs must have BL4030 comment referencing Network section gap"
    );
}

/// BL4030: net_header_y uses conditional on show_storage to skip empty storage block.
#[test]
fn bl4030_net_header_conditional_on_show_storage() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("if show_storage") && src.contains("net_header_y"),
        "net_header_y must conditionally skip storage block when show_storage is false"
    );
}

/// BL4030: when storage hidden, Network header positioned after collections/places with +12.
#[test]
fn bl4030_network_uses_standard_spacing_when_storage_hidden() {
    let src = include_str!("../src/sidebar.rs");
    // BL9045 (re-derived): the rule now lives in `network_header_y`: with storage hidden the header follows the places card and the collections block.
    let at = src.find("fn network_header_y").expect("network_header_y exists");
    let block = &src[at..src.len().min(at + 600)];
    assert!(
        block.contains("if show_storage") && block.contains("places_card_y") && block.contains("collections_extra"),
        "when storage hidden, Network header must use places+collections bottom with standard spacing"
    );
}

/// BL4030: draw_sidebar_row_with_icon uses flat single-tone glyphs (BL3982).
#[test]
fn bl4030_icons_are_flat_single_tone() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("single-tone glyph") && src.contains("no gloss"), // BL9045: the comment now reads "single-tone glyph, no colourful tile background"
        "draw_sidebar_row_with_icon must document flat single-tone glyphs with no gloss"
    );
}

/// BL4030: places rows call draw_sidebar_row_with_icon (not text-only draw_sidebar_row).
#[test]
fn bl4030_places_use_icon_drawing_function() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("draw_sidebar_row_with_icon(buf, font, icons, theme, card_x, ry, card_w, &place.label"),
        "places rows must call draw_sidebar_row_with_icon for flat glyph rendering"
    );
}

/// BL4030: icon_name_for_place maps place labels to flat glyph names.
#[test]
fn bl4030_icon_name_mapping_exists() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("fn icon_name_for_place") && src.contains("\"document-symbolic\"") && src.contains("\"home-symbolic\""), // BL9045: the names carry the -symbolic suffix since BL5291
        "icon_name_for_place must map place labels to flat glyph icon names"
    );
}

/// BL4030: network rows use draw_sidebar_row_with_icon via net_row helper.
#[test]
fn bl4030_network_rows_use_flat_icons() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("fn net_row") && src.contains("draw_sidebar_row_with_icon"),
        "network rows must use flat icon drawing via net_row helper"
    );
}

/// BL4030: storage block comment references BL4030 gap closure.
#[test]
fn bl4030_storage_comment_updated() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("BL3948 / BL4030"),
        "storage block comment must reference both BL3948 and BL4030"
    );
}