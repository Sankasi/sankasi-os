//! BL4904: the Help app's shipped start-up path uses the live a11y theme
//! (`sankasi_ui::theme::current_theme()`), so Large text and Increase contrast
//! reach Help without a restart.

use sankasi_ui::theme::{theme_for_home, LARGE_TEXT_SCALE};
use std::path::PathBuf;

fn home(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bl4904-help-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join(".config/sankasi")).unwrap();
    d
}

#[test]
fn bl4904_help_startup_theme_honours_large_text() {
    let h = home("large");
    assert_eq!(theme_for_home(Some(&h)).text_scale, 1.0);
    std::fs::write(
        h.join(".config/sankasi/desktop.json"),
        r#"{"large_text": true}"#,
    )
    .unwrap();
    assert_eq!(theme_for_home(Some(&h)).text_scale, LARGE_TEXT_SCALE);
}

#[test]
fn bl4904_help_startup_theme_honours_increased_contrast() {
    let h = home("hc");
    std::fs::write(
        h.join(".config/sankasi/desktop.json"),
        r#"{"increased_contrast": true}"#,
    )
    .unwrap();
    let t = theme_for_home(Some(&h));
    assert!(t.hc && t.reduce_transparency);
}

/// BL5171 (owner/card-glass-adopt-tools): runtime verification of card region
/// geometry via the pure card_regions() function. This replaces the previous
/// source-string test which could not verify effective declarations because
/// present_glass clears vibrancy internally (design review 11 Dec).
#[test]
fn bl5171_help_card_regions_geometry_and_material() {
    // Standard window size: 1120x760 (DEFAULT_WINDOW from ux_tokens).
    let regions = crate::card_regions(1120, 760);
    // BL5559 adds the related-articles card below the content card (8 px vertical gutter).
    assert_eq!(regions.len(), 3, "BL5559: Help declares sidebar + content + related card regions");

    let mat = sankasi_toolkit::vibrancy::MATERIAL_CARD;

    // Sidebar card: starts at margin (12), width = SIDEBAR_W - margin, height = h - 2*margin.
    let sidebar = &regions[0];
    assert_eq!(sidebar.0, 12, "BL5171: sidebar card x must be 12 px margin");
    assert_eq!(sidebar.1, 12, "BL5171: sidebar card y must be 12 px margin");
    assert_eq!(sidebar.2, sankasi_help::SIDEBAR_W as u32 - 12, "BL5171: sidebar card width must be SIDEBAR_W - margin");
    assert_eq!(sidebar.3, 760 - 24, "BL5171: sidebar card height must be h - 2*margin");
    assert_eq!(sidebar.4, mat, "BL5171: sidebar card must use MATERIAL_CARD");

    // Content card: starts at SIDEBAR_W + gutter (8), width fills remaining space.
    let content = &regions[1];
    let expected_x = sankasi_help::SIDEBAR_W as i32 + 8;
    assert_eq!(content.0, expected_x, "BL5171: content card x must be SIDEBAR_W + 8 px gutter");
    assert_eq!(content.1, 12, "BL5171: content card y must be 12 px margin");
    let expected_w = 1120u32 - (sankasi_help::SIDEBAR_W as u32 + 8 + 12);
    assert_eq!(content.2, expected_w, "BL5171: content card width must fill remaining space");
    let related_h = sankasi_help::RELATED_CARD_H;
    assert_eq!(content.3, 760 - 24 - related_h - 8, "BL5559: content card leaves room for the related card + 8 px gutter");
    assert_eq!(content.4, mat, "BL5171: content card must use MATERIAL_CARD");
    let related = &regions[2];
    assert_eq!(related.1, content.1 + content.3 as i32 + 8, "BL5559: related card 8 px below content");
    assert_eq!(related.3, related_h, "BL5559: related card height");
    assert_eq!(related.4, mat, "BL5559: related card uses MATERIAL_CARD");

    // 8 px gutter between sidebar right edge and content left edge.
    let sidebar_right = sidebar.0 + sidebar.2 as i32;
    let gutter = content.0 - sidebar_right;
    assert_eq!(gutter, 8, "BL5171: gutter between sidebar and content must be 8 px");
}

/// BL5171: card_regions returns empty vec for tiny windows (no negative dimensions).
#[test]
fn bl5171_help_card_regions_empty_for_tiny_window() {
    let regions = crate::card_regions(10, 10);
    assert!(regions.is_empty(), "BL5171: tiny window must produce no card regions");
}
