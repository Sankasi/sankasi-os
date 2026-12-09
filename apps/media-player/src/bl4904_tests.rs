//! BL4904: the media player's shipped start-up path uses the live a11y theme
//! (`sankasi_ui::theme::current_theme()`), so Large text and Increase contrast
//! reach the player window without a restart.

use sankasi_ui::theme::{theme_for_home, A11yPrefs, LARGE_TEXT_SCALE};
use std::path::PathBuf;

fn home(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bl4904-media-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join(".config/sankasi")).unwrap();
    d
}

/// BL4904: large_text raises the resolved theme's text scale to 1.5; with
/// everything off the scale is 1.0.
#[test]
fn bl4904_media_player_startup_theme_honours_large_text() {
    let h = home("large");
    assert_eq!(theme_for_home(Some(&h)).text_scale, 1.0);
    std::fs::write(h.join(".config/sankasi/desktop.json"), r#"{"large_text": true}"#).unwrap();
    let t = theme_for_home(Some(&h));
    assert_eq!(t.text_scale, LARGE_TEXT_SCALE, "Large text must reach the media player theme");
}

/// BL4904: increased_contrast switches to the hc palette and forces opaque surfaces.
#[test]
fn bl4904_media_player_startup_theme_honours_increased_contrast() {
    let h = home("hc");
    std::fs::write(h.join(".config/sankasi/desktop.json"), r#"{"increased_contrast": true}"#).unwrap();
    let t = theme_for_home(Some(&h));
    assert!(t.hc && t.reduce_transparency, "hc palette with solid surfaces for the player");
}
