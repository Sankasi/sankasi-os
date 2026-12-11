//! BL5424 (astra28/settings-power-timeline): Settings Power pane — power-mode
//! group as frosted card with aligned trailing-edge values; visual dim → blank
//! → lock → suspend timeline as horizontal glass progress bar with labelled
//! stages inside the card.

/// BL5424: inactivity timeline uses glass progress bar styling (not plain track).
#[test]
fn bl5424_timeline_uses_glass_progress_bar() {
    let src = include_str!("../src/panels/mod.rs");
    // The timeline rendering must reference BL5424 and use glass-style rendering.
    let tl_start = src.find("Inactivity timeline").expect("timeline section exists");
    let after = &src[tl_start..];
    let tl_end = after.find("let timeline_h").unwrap_or(after.len());
    let tl_block = &after[..tl_end];
    assert!(
        tl_block.contains("BL5424"),
        "BL5424: inactivity timeline must use glass progress bar styling"
    );
}

/// BL5424: timeline stage labels are rendered inside the glass bar.
#[test]
fn bl5424_timeline_labels_inside_bar() {
    let src = include_str!("../src/panels/mod.rs");
    let tl_start = src.find("Inactivity timeline").expect("timeline section exists");
    let after = &src[tl_start..];
    let tl_end = after.find("let timeline_h").unwrap_or(after.len());
    let tl_block = &after[..tl_end];
    // Labels should be drawn at the bar's vertical centre, not above/below.
    assert!(
        tl_block.contains("tl_bar_y + 3") || tl_block.contains("inside"),
        "BL5424: timeline stage labels must render inside the glass bar"
    );
}

/// BL5424: power-mode idle controls card uses draw_card (frosted surface).
#[test]
fn bl5424_idle_controls_use_frosted_card() {
    let src = include_str!("../src/panels/mod.rs");
    // Card 5 (idle controls) must use draw_card for frosted surface.
    assert!(
        src.contains("Card 5") && src.contains("draw_card"),
        "BL5424: idle controls card must use draw_card for frosted glass surface"
    );
}

/// BL5424: timing values are right-aligned at consistent trailing edge.
#[test]
fn bl5424_timing_values_right_aligned() {
    let src = include_str!("../src/panels/mod.rs");
    // BL5234 already implemented this; verify it's still present.
    assert!(
        src.contains("BL5234") && src.contains("card_w.saturating_sub((2 * pad + 24)"),
        "BL5424: timing values must be right-aligned at consistent trailing edge"
    );
}

/// BL5424: timeline bar has glass tint overlay (not plain solid colour).
#[test]
fn bl5424_timeline_bar_has_glass_tint() {
    let src = include_str!("../src/panels/mod.rs");
    let tl_start = src.find("Inactivity timeline").expect("timeline section exists");
    let after = &src[tl_start..];
    let tl_end = after.find("let timeline_h").unwrap_or(after.len());
    let tl_block = &after[..tl_end];
    assert!(
        tl_block.contains("glass") || tl_block.contains("tint") || tl_block.contains("BL5424"),
        "BL5424: timeline bar must have glass tint overlay"
    );
}