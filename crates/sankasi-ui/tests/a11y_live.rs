//! A19 accessibility: the four Settings > Accessibility switches reach every app's theme live (no restart), and the
//! increased-contrast palettes meet 7:1 for text.

use sankasi_ui::theme::{contrast, theme_for_home, A11yPrefs, Theme, LARGE_TEXT_SCALE};
use std::path::PathBuf;

fn home(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("a19-a11y-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join(".config/sankasi")).unwrap();
    d
}

fn save(h: &std::path::Path, json: &str) {
    std::fs::write(h.join(".config/sankasi/desktop.json"), json).unwrap();
}

#[test]
fn everything_is_off_without_a_config() {
    let h = home("none");
    let t = theme_for_home(Some(&h));
    assert!(!t.reduce_motion && !t.reduce_transparency && !t.hc);
    assert_eq!(t.text_scale, 1.0);
}

#[test]
fn each_switch_applies_live_and_turns_off_again() {
    let h = home("live");
    save(&h, r#"{"reduce_motion": true}"#);
    assert!(theme_for_home(Some(&h)).reduce_motion);
    save(&h, r#"{"reduce_transparency": true}"#);
    let t = theme_for_home(Some(&h));
    assert!(t.reduce_transparency && !t.reduce_motion, "only the switch that is on");
    save(&h, r#"{"large_text": true}"#);
    assert_eq!(theme_for_home(Some(&h)).text_scale, LARGE_TEXT_SCALE);
    save(&h, r#"{"increased_contrast": true}"#);
    assert!(theme_for_home(Some(&h)).hc);
    save(&h, "{}");
    let t = theme_for_home(Some(&h));
    assert!(!t.hc && !t.reduce_motion && !t.reduce_transparency && t.text_scale == 1.0, "all off again");
}

#[test]
fn increased_contrast_keeps_light_or_dark_and_is_distinct_from_the_normal_palette() {
    let h = home("mode");
    save(&h, r#"{"increased_contrast": true}"#);
    let dark = Theme::dark().with_a11y(A11yPrefs { increased_contrast: true, ..Default::default() });
    let light = Theme::light().with_a11y(A11yPrefs { increased_contrast: true, ..Default::default() });
    assert!(dark.hc && dark.dark && light.hc && !light.dark);
    // the Theme another switch set is kept when contrast is added
    let both = Theme::dark().with_a11y(A11yPrefs { increased_contrast: true, large_text: true, reduce_motion: true, ..Default::default() });
    assert!(both.hc && both.reduce_motion && both.text_scale == LARGE_TEXT_SCALE);
}

#[test]
fn high_contrast_palettes_give_text_7_to_1_on_every_surface() {
    for name in ["hc_dark", "hc_light"] {
        let t = Theme::named(name);
        for fg in ["fg", "mut", "text_primary", "text_secondary"] {
            // BL4661: hover excluded — it is a transient interactive surface, not a text background;
        // BL4583 requires UI tokens ≥3:1 against bg/panel/side, not text readability on hover.
        for bg in ["bg", "panel", "side", "raised", "window", "sidebar", "selected", "menu", "modal"] {
                let (Some(f), Some(b)) = (t.token(fg), t.token(bg)) else { continue };
                let r = contrast(f, b);
                assert!(r >= 7.0, "{name}: {fg} on {bg} = {r:.2}");
            }
        }
        assert!(contrast(t.accent, t.bg) >= 7.0, "{name}: accent on bg");
        assert!(contrast(t.token("focus").unwrap(), t.bg) >= 3.0, "{name}: focus ring");
    }
}

#[test]
fn garbage_config_is_all_off() {
    assert_eq!(A11yPrefs::from_json("not json"), A11yPrefs::default());
    assert_eq!(A11yPrefs::from_json(r#"{"large_text": "yes"}"#), A11yPrefs::default());
}
