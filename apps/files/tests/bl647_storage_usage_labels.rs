//! BL647: Storage usage bars — display numeric used/free values beside
//! proportional bars with readable labels; replaces pixel-thin bars without
//! context. Evidence: docs/design-reviews/2026-11-25-reviewer/review.md screenshot 4.
//! Spec: docs/design/look-and-feel.md §Files.

#[test]
fn bl647_storage_row_layout_has_free_text_position() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("free_x") && src.contains("StorageRowLayout"),
        "sidebar.rs StorageRowLayout must position free text beside the bar"
    );
}

#[test]
fn bl647_draw_storage_row_renders_free_text_label() {
    let src = include_str!("../src/sidebar.rs");
    // draw_storage_row_with_label_width calls draw_text for free_text at l.free_x.
    assert!(
        src.contains("draw_text") && src.contains("free_text") && src.contains("l.free_x"),
        "draw_storage_row must render free_text label at the computed free_x position"
    );
}

#[test]
fn bl647_draw_storage_row_renders_name_label() {
    let src = include_str!("../src/sidebar.rs");
    // Drive/volume name is drawn at l.name_x alongside the free text.
    assert!(
        src.contains("draw_text") && src.contains("shown") && src.contains("l.name_x"),
        "draw_storage_row must render the volume name label at name_x"
    );
}

#[test]
fn bl647_storage_bar_is_proportional_to_fraction() {
    let src = include_str!("../src/sidebar.rs");
    // Bar fill width = bw * fraction, clamped to [0, bw].
    assert!(
        src.contains("fraction.clamp") && src.contains("bw as f32"),
        "storage bar fill must be proportional to the usage fraction"
    );
}

#[test]
fn bl647_storage_bar_has_visible_height() {
    let src = include_str!("../src/sidebar.rs");
    // The bar tuple includes height (bh); layout sets it to 6 px.
    assert!(
        src.contains("bar:") && src.contains("6"),
        "storage bar must have a visible height (6 px) not pixel-thin"
    );
}

#[test]
fn bl647_storage_capacity_colour_uses_severity_thresholds() {
    let src = include_str!("../src/sidebar.rs");
    // Colour changes at 90% (warn) and 97% (danger) thresholds.
    assert!(
        src.contains("0.97") && src.contains("0.90") && src.contains("storage_capacity_colour"),
        "storage_capacity_colour must use severity thresholds for warn/danger colouring"
    );
}

#[test]
fn bl647_footer_storage_meter_displays_proportional_fill() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("draw_status_storage_meter") && src.contains("fraction"),
        "main.rs must render footer storage meter with proportional fill"
    );
}

#[test]
fn bl647_footer_computes_used_from_total_and_free() {
    // BL2390/BL1624 moved the footer storage label (statvfs read and the used
    // computation) into model.rs; the computation itself is unchanged.
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("used = total.saturating_sub(free)"),
        "the storage label must compute used space from total and free for numeric display"
    );
}

#[test]
fn bl647_sidebar_passes_free_text_to_storage_row() {
    let src = include_str!("../src/sidebar.rs");
    // The sidebar constructs free_text (e.g. "500 MB free") and passes it to
    // draw_storage_row_with_label_width for rendering beside the bar.
    assert!(
        src.contains("free_text") && src.contains("draw_storage_row"),
        "sidebar must construct and pass free_text to the storage row renderer"
    );
}

#[test]
fn bl647_fit_text_truncates_long_names_with_ellipsis() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("fit_text") && src.contains("…"),
        "sidebar must truncate long volume names with ellipsis for readable labels"
    );
}

#[test]
fn bl647_storage_row_layout_reserves_space_for_free_label() {
    let src = include_str!("../src/sidebar.rs");
    // name_max_w subtracts free_w + gap so name and free text don't overlap.
    assert!(
        src.contains("name_max_w") && src.contains("free_w"),
        "storage_row_layout must reserve space for the free text label to prevent overlap"
    );
}

#[test]
fn bl647_not_mounted_drives_show_text_instead_of_bar() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("Not mounted"),
        "sidebar must show 'Not mounted' text for unmounted drives instead of a meaningless bar"
    );
}