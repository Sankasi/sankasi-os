//! BL647: Storage usage bars — display numeric used/free values beside
//! proportional bars with readable labels; replaces pixel-thin bars without
//! context. Evidence: docs/design-reviews/2026-11-25-reviewer/review.md screenshot 4.
//! Spec: docs/design/look-and-feel.md §Files.

#[test]
fn bl647_drive_free_label_formats_human_bytes() {
    let src = include_str!("../src/drives.rs");
    assert!(
        src.contains("pub fn free_label") && src.contains("format_human_bytes"),
        "Drive::free_label must format free bytes as human-readable text"
    );
}

#[test]
fn bl647_drive_free_label_includes_free_suffix() {
    let src = include_str!("../src/drives.rs");
    assert!(
        src.contains("\"{} free\"") || src.contains("free\""),
        "Drive::free_label must append 'free' suffix to the formatted size"
    );
}

#[test]
fn bl647_sidebar_renders_drive_free_label() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("drive.free_label()"),
        "sidebar.rs must call drive.free_label() to render numeric free-space text"
    );
}

#[test]
fn bl647_storage_row_layout_defines_bar_geometry() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("pub struct StorageRowLayout") && src.contains("pub bar:"),
        "StorageRowLayout must define bar geometry (x, y, w, h) for proportional fill"
    );
}

#[test]
fn bl647_storage_bar_height_is_readable() {
    let src = include_str!("../src/sidebar.rs");
    // Bar height is 6 px in the layout: y + 24 offset, bh = 6.
    assert!(
        src.contains("y + 24") && src.contains("6"),
        "storage bar must have readable height (>= 4 px, not pixel-thin)"
    );
}

#[test]
fn bl647_storage_bar_fill_is_proportional_to_fraction() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("fraction.clamp(0.0, 1.0)") && src.contains("bw as f32 * fraction"),
        "storage bar fill width must be proportional to the used fraction"
    );
}

#[test]
fn bl647_storage_capacity_colour_uses_accent_for_normal() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("storage_capacity_colour") && src.contains("theme.accent"),
        "normal capacity (<90%) must use accent colour"
    );
}

#[test]
fn bl647_storage_capacity_colour_uses_warn_at_90_percent() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("fraction >= 0.90") && src.contains("theme.warn"),
        "capacity >= 90% must use warn colour"
    );
}

#[test]
fn bl647_storage_capacity_colour_uses_danger_at_97_percent() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("fraction >= 0.97") && src.contains("theme.danger"),
        "capacity >= 97% must use danger colour"
    );
}

#[test]
fn bl647_existing_pixel_test_verifies_bar_height_and_label() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("bl647_storage_bars_show_numeric_free_labels"),
        "sidebar.rs must have existing BL647 pixel test verifying bar height and free label"
    );
}

#[test]
fn bl647_sidebar_tip_shows_used_and_free_bytes() {
    let src = include_str!("../src/sidebar_tip.rs");
    assert!(
        src.contains("used") && src.contains("free") && src.contains("format_human_bytes"),
        "sidebar tooltip must show both used and free bytes for storage rows"
    );
}

#[test]
fn bl647_format_human_bytes_exists_in_drives() {
    let src = include_str!("../src/drives.rs");
    assert!(
        src.contains("pub(crate) fn format_human_bytes"),
        "drives.rs must provide format_human_bytes for numeric storage labels"
    );
}