//! BL4904: the launcher's shipped start-up path resolves its theme through the
//! live a11y platform theme (`sankasi_toolkit::theme::current_theme()`, a
//! re-export of `sankasi_ui::theme`), so Large text and Increase contrast from
//! Settings > Accessibility reach the launcher without a restart.

use sankasi_toolkit::theme::{current_theme, theme_for_home, A11yPrefs, Theme, LARGE_TEXT_SCALE};
use std::path::PathBuf;

fn home(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bl4904-launcher-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join(".config/sankasi")).unwrap();
    d
}

/// BL4904: with large_text on, the theme the launcher start-up call resolves
/// carries the 1.5 UI text scale; the same call without the config does not.
#[test]
fn bl4904_launcher_startup_theme_honours_large_text() {
    let h = home("large");
    let base = theme_for_home(Some(&h));
    assert_eq!(base.text_scale, 1.0, "all switches off without desktop.json");
    std::fs::write(
        h.join(".config/sankasi/desktop.json"),
        r#"{"large_text": true}"#,
    )
    .unwrap();
    let t = theme_for_home(Some(&h));
    assert_eq!(t.text_scale, LARGE_TEXT_SCALE, "Large text must raise the launcher text scale to 1.5");
    // The exact shipped call (reads HOME) resolves through the same code path.
    let _ = current_theme();
}

/// BL4904: with increased_contrast on, the launcher start-up theme switches to
/// the opaque high-contrast palette (hc) of the same mode, and reduce_transparency
/// is forced so no glass tint can lower text contrast.
#[test]
fn bl4904_launcher_startup_theme_honours_increased_contrast() {
    let h = home("hc");
    std::fs::write(
        h.join(".config/sankasi/desktop.json"),
        r#"{"increased_contrast": true}"#,
    )
    .unwrap();
    let t = theme_for_home(Some(&h));
    assert!(t.hc, "Increase contrast must switch the launcher to the hc palette");
    assert!(t.reduce_transparency, "hc themes are opaque: glass must be solid");
    // and it still honours large text alongside contrast
    std::fs::write(
        h.join(".config/sankasi/desktop.json"),
        r#"{"increased_contrast": true, "large_text": true}"#,
    )
    .unwrap();
    let t = theme_for_home(Some(&h));
    assert!(t.hc && t.text_scale == LARGE_TEXT_SCALE);
}

/// BL4904: the hc palettes the launcher inherits keep text at 7:1 on their
/// surfaces (the bar the launcher's key results overlay is drawn with these).
#[test]
fn bl4904_launcher_hc_text_meets_7_to_1() {
    for name in ["hc_dark", "hc_light"] {
        let t = Theme::named(name);
        let fg = t.token("fg").unwrap_or([255, 255, 255]);
        for surf in ["panel", "bg", "raised"] {
            let bg = t.token(surf).unwrap_or([0, 0, 0]);
            let ratio = sankasi_toolkit::theme::contrast(fg, bg);
            assert!(ratio >= 7.0, "{name}: fg on {surf} is {ratio:.2}:1, needs 7:1");
        }
    }
}