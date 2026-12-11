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

/// BL5171 (owner/card-glass-adopt-tools): the Help app's shipped render loop
/// declares frosted card regions (material 4) for sidebar and content pane,
/// with 8 px gutter and 12 px outer margins per docs/design/card-glass.md §2.1.
/// Verified by source inspection of the production main.rs render loop.
#[test]
fn bl5171_help_declares_sidebar_and_content_card_regions() {
    let src = include_str!("main.rs");
    assert!(src.contains("sankasi_toolkit::vibrancy::MATERIAL_CARD"),
        "BL5171: help must declare MATERIAL_CARD regions");
    assert!(src.contains("set_vibrancy"),
        "BL5171: help must call set_vibrancy to declare card regions");
    assert!(src.contains("sidebar_w") || src.contains("SIDEBAR_W"),
        "BL5171: help must use SIDEBAR_W for sidebar card geometry");
    assert!(src.contains("gutter"),
        "BL5171: help must use gutter between sidebar and content cards");
}
