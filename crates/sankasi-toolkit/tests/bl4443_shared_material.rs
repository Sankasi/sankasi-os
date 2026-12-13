//! BL4443 (design apps review 5 Dec, design-review/apps-20261205-0503/review.md, "P1 Shared window material"): every windowed app presents
//! its frames on the shared window material. The material itself (BL4418: 18% of what is behind under an 82% neutral tint, 60 px blur,
//! 22 px corners) is the compositor's, laid under every transparent pixel of a window (compositor window_acrylic, tokens_match_the_spec);
//! an app is on it when it presents through the toolkit's one glass helper, `vibrancy::present_glass` or `vibrancy::glass_argb` (a
//! transparent root, its cards on `glass_tint` backings), and falls back to its opaque frame only where glass is not wanted (high contrast,
//! Reduce transparency, no vibrancy protocol). This test walks every app that opens a toolkit window and checks its present path.
use std::path::{Path, PathBuf};

/// Apps that open a window but are not an ordinary app window on the material, each with its reason.
const NOT_WINDOWED: &[(&str, &str)] = &[
    ("greeter", "the login screen: full screen over the session wallpaper, before any window exists"),
    ("installer", "the installer: full screen on the live system"),
    ("launcher", "the app launcher overlay over the whole desktop, its own glass sheet"),
    ("notifications", "notification banners and the centre: shell surfaces with their own popover glass"),
    ("media-player", "a video player: the picture fills the window edge to edge, its controls float on it"),
    ("polkit-agent", "the authentication prompt: a layer-shell surface over the dimmed screen (trusted UI), not an app window"),
    ("crash-dialog", "the crash sheet composes its own animated card (enter motion) into an alpha frame"),
];

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") && !p.to_string_lossy().contains("test") {
            out.push(p);
        }
    }
}

#[test]
fn bl4443_every_windowed_app_presents_on_the_shared_window_material() {
    let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps");
    let mut checked = Vec::new();
    let mut missing = Vec::new();
    let mut names: Vec<_> = std::fs::read_dir(&apps).expect("the apps folder").flatten().map(|e| e.path()).filter(|p| p.join("src").is_dir()).collect();
    names.sort();
    for app in names {
        let name = app.file_name().unwrap().to_string_lossy().to_string();
        let mut files = Vec::new();
        sources(&app.join("src"), &mut files);
        let text: String = files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).collect();
        // an app with a toolkit window
        if !text.contains("Window::new") {
            continue;
        }
        if let Some((_, why)) = NOT_WINDOWED.iter().find(|(n, _)| *n == name) {
            assert!(!why.is_empty());
            continue;
        }
        checked.push(name.clone());
        if !(text.contains("vibrancy::present_glass(") || text.contains("vibrancy::glass_argb(")) {
            missing.push(name);
        }
    }
    assert!(checked.len() >= 18, "the walk found the windowed apps: {checked:?}");
    assert!(missing.is_empty(), "windowed apps that present opaque frames instead of the shared material: {missing:?} (checked {checked:?})");
}

/// The exemptions name real apps, so a renamed or removed app cannot hide behind a stale entry.
#[test]
fn bl4443_every_exemption_is_a_real_app_with_a_window() {
    let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps");
    for (name, _) in NOT_WINDOWED {
        let mut files = Vec::new();
        sources(&apps.join(name).join("src"), &mut files);
        let text: String = files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).collect();
        assert!(text.contains("Window::new"), "{name} is exempt but opens no toolkit window");
    }
}

/// The backing laid over the material for cards, bands, sidebars and dense text is BL4418's neutral tint at the design team's alphas, the same in both
/// looks (no v7 navy, no Daylight halving): in a glass pass the black and white passes differ by exactly that alpha toward the tint.
#[test]
fn bl4443_the_backing_is_the_neutral_tint_at_the_ruled_alphas() {
    use sankasi_toolkit::window_focus::*;
    assert_eq!((BACKING_DARK, BACKING_LIGHT), ([0x1C, 0x20, 0x28], [0xF4, 0xF6, 0xFA]));
    // BL5313 raised BACKING_SIDEBAR from 0.28 to 0.45 for heavier sidebar frost.
 assert_eq!((BACKING_CARD, BACKING_BAND, BACKING_SIDEBAR, BACKING_TEXT_OUTPUT), (0.08, 0.22, 0.45, 0.40));
    // BL5416 (card-glass.md §1.1): card-specific tint colours and opacity
    // distinct from the shared BACKING_DARK/LIGHT used by bands/sidebars/text.
    assert_eq!(CARD_TINT_DARK, [18, 18, 24]);
    assert_eq!(CARD_TINT_LIGHT, [240, 242, 246]);
    assert_eq!((CARD_TINT_ALPHA_DARK, CARD_TINT_ALPHA_LIGHT), (0.42, 0.48));
    for dark in [true, false] {
        let mut theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
        theme.dark = dark;
        let tint = if dark { BACKING_DARK } else { BACKING_LIGHT };
        assert!(glass_tint(&theme, BACKING_BAND).is_none(), "no backing outside a glass pass");
        for a in [BACKING_CARD, BACKING_BAND, BACKING_SIDEBAR, BACKING_TEXT_OUTPUT] {
            #[allow(unused_mut)] // BL4845 warnings sweep
            let mut pass = |key: [u8; 3]| {
                set_glass_key(Some(key));
                let c = glass_tint(&theme, a).unwrap();
                set_glass_key(None);
                c
            };
            let (b, w) = (pass([0, 0, 0]), pass([255, 255, 255]));
            for i in 0..3 {
                // the frame's alpha is 1 - (white - black) / 255, its colour the tint
                let alpha = 1.0 - (w[i] as f32 - b[i] as f32) / 255.0; // (each pass is rounded to a level)
                assert!((alpha - a).abs() <= 0.008, "dark={dark} alpha {a}: channel {i} gives {alpha}");
                let colour = b[i] as f32 / alpha.max(1e-3);
                assert!((colour - tint[i] as f32).abs() <= 0.6 / a + 0.5, "dark={dark} alpha {a}: channel {i} is {colour}, the tint {}", tint[i]);
            }
        }
    }
}
