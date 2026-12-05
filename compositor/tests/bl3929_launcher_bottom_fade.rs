//! BL3929: Launcher panel bottom gradient fade — source assertions verifying
//! that a 4 logical px gradient fade is drawn from the search bar (launcher
//! panel) bottom edge to transparent, softening the lower contact seam.

/// BL3929: overview.rs contains the gradient fade implementation.
#[test]
fn bl3929_gradient_fade_in_overview() {
    let src = include_str!("../src/shell/overview.rs");
    assert!(
        src.contains("BL3929") && src.contains("gradient fade"),
        "overview.rs must have BL3929 comment documenting gradient fade"
    );
}

/// BL3929: fade height is 4 logical px scaled by sf.
#[test]
fn bl3929_fade_height_is_4px() {
    let src = include_str!("../src/shell/overview.rs");
    assert!(
        src.contains("fade_h") && src.contains("4.0 * sf"),
        "Gradient fade height must be 4 logical px scaled by sf"
    );
}

/// BL3929: start alpha is 0.12.
#[test]
fn bl3929_start_alpha_is_0_12() {
    let src = include_str!("../src/shell/overview.rs");
    assert!(
        src.contains("0.12") && src.contains("start_alpha"),
        "Gradient fade must start at alpha 0.12"
    );
}

/// BL3929: alpha fades linearly to 0 using (1.0 - t).
#[test]
fn bl3929_alpha_fades_linearly() {
    let src = include_str!("../src/shell/overview.rs");
    assert!(
        src.contains("1.0 - t") && src.contains("clamp(0.0, 1.0)"),
        "Alpha must fade linearly from start to 0 using (1.0 - t)"
    );
}

/// BL3929: fade starts at search bar bottom (sr.y + sr.height).
#[test]
fn bl3929_fade_starts_at_search_bottom() {
    let src = include_str!("../src/shell/overview.rs");
    assert!(
        src.contains("fade_top = sr.y + sr.height"),
        "Gradient fade must start at search bar bottom edge"
    );
}

/// BL3929: blend_px is called for each pixel in the fade region.
#[test]
fn bl3929_blend_px_called_in_fade() {
    let src = include_str!("../src/shell/overview.rs");
    // Find the BL3929 section
    let section_start = src.find("BL3929").unwrap_or(0);
    let section_end = src[section_start..].find("if all && l.thumbs.is_empty()").unwrap_or(500) + section_start;
    let section = &src[section_start..section_end];
    assert!(
        section.contains("blend_px"),
        "Gradient fade must call blend_px for each pixel"
    );
}

/// BL3929: fade uses surface colour for blending.
#[test]
fn bl3929_fade_uses_surface_colour() {
    let src = include_str!("../src/shell/overview.rs");
    let section_start = src.find("BL3929").unwrap_or(0);
    let section_end = src[section_start..].find("if all && l.thumbs.is_empty()").unwrap_or(500) + section_start;
    let section = &src[section_start..section_end];
    assert!(
        section.contains("surface"),
        "Gradient fade must use surface colour for blending"
    );
}

/// BL3929: fade respects pose.alpha for overall transparency.
#[test]
fn bl3929_fade_respects_pose_alpha() {
    let src = include_str!("../src/shell/overview.rs");
    assert!(
        src.contains("pose.alpha") && src.contains("start_alpha"),
        "Gradient fade must respect pose.alpha for overall transparency"
    );
}

/// BL3929: fade is bounded within buffer dimensions.
#[test]
fn bl3929_fade_bounded_by_buffer() {
    let src = include_str!("../src/shell/overview.rs");
    let section_start = src.find("BL3929").unwrap_or(0);
    let section_end = src[section_start..].find("if all && l.thumbs.is_empty()").unwrap_or(500) + section_start;
    let section = &src[section_start..section_end];
    assert!(
        section.contains("saturating_sub") || section.contains(".min("),
        "Gradient fade must be bounded within buffer dimensions"
    );
}

/// BL3929: fade iterates over horizontal span of search bar.
#[test]
fn bl3929_fade_spans_search_width() {
    let src = include_str!("../src/shell/overview.rs");
    let section_start = src.find("BL3929").unwrap_or(0);
    let section_end = src[section_start..].find("if all && l.thumbs.is_empty()").unwrap_or(500) + section_start;
    let section = &src[section_start..section_end];
    assert!(
        section.contains("sr.x") && section.contains("sr.width"),
        "Gradient fade must span the search bar width"
    );
}

/// BL3929: comment references contact seam softening.
#[test]
fn bl3929_comment_references_contact_seam() {
    let src = include_str!("../src/shell/overview.rs");
    assert!(
        src.contains("BL3929") && src.contains("contact seam"),
        "BL3929 comment must reference contact seam softening"
    );
}

/// BL3929: comment references e3 shadow comparison.
#[test]
fn bl3929_comment_references_e3_shadow() {
    let src = include_str!("../src/shell/overview.rs");
    assert!(
        src.contains("BL3929") && src.contains("e3 shadow"),
        "BL3929 comment must reference e3 shadow comparison"
    );
}

/// BL3929: fade is inside the Part::Search rendering block.
#[test]
fn bl3929_fade_inside_search_part() {
    let src = include_str!("../src/shell/overview.rs");
    // The fade should appear after the search bar text drawing and before the closing brace
    let search_start = src.find("Part::Search").unwrap_or(0);
    let fade_pos = src.find("BL3929").unwrap_or(0);
    assert!(
        fade_pos > search_start,
        "BL3929 fade must be inside the Part::Search rendering block"
    );
}

/// BL3929: look-and-feel.md defines elevation e3 shadow layers.
#[test]
fn bl3929_look_and_feel_has_e3_shadow() {
    let src = include_str!("../../docs/design/look-and-feel.md");
    assert!(
        src.contains("e3") && src.contains("shadow"),
        "look-and-feel.md §8 must define e3 elevation shadow layers"
    );
}

/// BL3929: blend_px function exists in switcher module (imported by overview).
#[test]
fn bl3929_blend_px_available() {
    let src = include_str!("../src/shell/overview.rs");
    assert!(
        src.contains("use super::switcher") && src.contains("blend_px"),
        "overview.rs must import blend_px from switcher module"
    );
}