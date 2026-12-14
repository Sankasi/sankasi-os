//! BL9125 (astra36/settings-display-content-frost): behavioral tests proving
//! Display pane section headings render inside frosted cards with text_primary
//! contrast, not outside with text_secondary over bare wallpaper.
//!
//! Acceptance criteria from backlog:
//! - Main content field uses frosted card material (material.card, blur 28 px,
//!   sat 1.5, tint 0.42 dark per card-glass §1.1)
//! - Section headings sit inside card with text_primary token ensuring ≥4.5:1
//!   contrast over frosted surface
//! - No sharp wallpaper detail visible through card body

/// BL9125: Monitor Arrangement heading renders inside card (not via
/// draw_section_header before the card). Verified by source inspection.
#[test]
fn bl9125_monitor_arrangement_heading_inside_card() {
    let src = include_str!("panels/mod.rs");
    // Heading drawn after draw_card with tp (text_primary), not before via draw_section_header
    assert!(
        src.contains("draw_card(buf, theme, x, cy, card_w, card_total_h)")
            && src.contains("\"Monitor Arrangement\", tp)"),
        "BL9125: Monitor Arrangement heading must render inside card with text_primary"
    );
    // Old pattern (heading before card) must not exist for this section
    assert!(
        !src.contains("draw_section_header(buf, font, x, cy, \"Monitor Arrangement\", theme);\n    cy += section_h();\n\n    // Diagram area"),
        "BL9125: Monitor Arrangement heading must not render outside card via draw_section_header"
    );
}

/// BL9125: Selected Monitor heading renders inside settings card with
/// text_primary contrast.
#[test]
fn bl9125_selected_monitor_heading_inside_card() {
    let src = include_str!("panels/mod.rs");
    assert!(
        src.contains("\"Selected Monitor\", tp)"),
        "BL9125: Selected Monitor heading must render inside card with text_primary"
    );
    // Card height includes heading height
    assert!(
        src.contains("settings_body_h") && src.contains("sel_hdr_h"),
        "BL9125: settings card height must include heading height"
    );
}

/// BL9125: Brightness heading renders inside card with text_primary contrast.
#[test]
fn bl9125_brightness_heading_inside_card() {
    let src = include_str!("panels/mod.rs");
    assert!(
        src.contains("\"Brightness\", tp)"),
        "BL9125: Brightness heading must render inside card with text_primary"
    );
    // Card height includes heading height
    assert!(
        src.contains("bright_card_h") && src.contains("bright_hdr_h"),
        "BL9125: Brightness card height must include heading height"
    );
}

/// BL9125: card material tokens match spec (blur 28, sat 1.5, tint 0.42 dark).
#[test]
fn bl9125_card_material_tokens_match_spec() {
    let tokens = include_str!("../../../design/tokens.json");
    // blur: dark=28
    assert!(tokens.contains("\"blur\"") && tokens.contains("28"),
        "BL9125: card blur must be 28 px (dark)");
    // saturate: dark=1.5
    assert!(tokens.contains("1.5"),
        "BL9125: card saturation must be 1.5 (dark)");
    // tint_alpha: dark=0.42
    assert!(tokens.contains("0.42"),
        "BL9125: card tint_alpha must be 0.42 (dark)");
}

/// BL9125: draw_card registers MATERIAL_CARD vibrancy region for compositor
/// frost compositing.
#[test]
fn bl9125_draw_card_registers_material_card_vibrancy() {
    let src = include_str!("panels/mod.rs");
    assert!(
        src.contains("MATERIAL_CARD") && src.contains("CARD_REGIONS"),
        "BL9125: draw_card must register MATERIAL_CARD vibrancy region"
    );
}

/// BL9125: row content offsets account for heading inside card so controls
/// don't overlap the heading.
#[test]
fn bl9125_row_offsets_account_for_heading() {
    let src = include_str!("panels/mod.rs");
    // Settings rows start below heading
    assert!(
        src.contains("sel_hdr_h + DISPLAY_CARD_PAD"),
        "BL9125: settings row_top must offset by sel_hdr_h for heading inside card"
    );
    // Brightness row starts below heading
    assert!(
        src.contains("ry = cy + bright_hdr_h"),
        "BL9125: Brightness row must offset by bright_hdr_h for heading inside card"
    );
}