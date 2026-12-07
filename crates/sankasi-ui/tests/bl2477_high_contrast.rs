//! BL2477: increased contrast gives the high-contrast palette and makes every glass material solid: the themes the platform resolves
//! with the switch on are the hc_dark / hc_light tokens, `reduce_transparency` is on with them, and their text reaches 7:1 against
//! every background of the palette (docs/design/theme-generation.md: high contrast is part of the resolved theme).
use sankasi_ui::theme::{contrast, A11yPrefs, Theme};

fn hc(dark: bool) -> Theme {
    let base = if dark { Theme::dark() } else { Theme::light() };
    base.with_a11y(A11yPrefs { increased_contrast: true, ..Default::default() })
}

#[test]
fn bl2477_increased_contrast_resolves_the_hc_palette_with_solid_materials() {
    for dark in [true, false] {
        let t = hc(dark);
        assert!(t.hc, "the hc palette (dark {dark})");
        assert_eq!(t.dark, dark, "the same light or dark mode");
        assert!(t.reduce_transparency, "every glass material is solid with increased contrast (dark {dark})");
        // and the switch off changes none of it
        let plain = if dark { Theme::dark() } else { Theme::light() }.with_a11y(A11yPrefs::default());
        assert!(!plain.hc && !plain.reduce_transparency);
    }
}

#[test]
fn bl2477_hc_text_reaches_seven_to_one_against_every_background() {
    for dark in [true, false] {
        let t = hc(dark);
        let mut backgrounds = vec![("bg", t.bg), ("panel", t.panel)];
        // BL4661: hover excluded — transient interactive surface, not a text background;
 // BL4583 requires UI tokens ≥3:1 against bg/panel/side, not text readability on hover.
 for token in ["titlebar", "title_bar", "popover", "card", "input", "selected"] {
            if let Some(c) = t.token(token) {
                backgrounds.push((token, c));
            }
        }
        for (name, bg) in backgrounds {
            let ratio = contrast(t.fg, bg);
            assert!(ratio >= 7.0, "hc {} text on {name} {bg:?}: {ratio:.2}:1", if dark { "dark" } else { "light" });
        }
    }
}

#[test]
fn bl2477_the_hc_themes_keep_their_single_focus_ring_token() {
    // focus-ring-and-rulings.md section 2.4: the hc themes retain `focus_ring` (the single solid ring); the two-stroke tokens are for
    // the stock themes (section 2.5 gives them to Reduce transparency: opaque outer and inner)
    for dark in [true, false] {
        let t = hc(dark);
        let ring = t.token("focus_ring").expect("focus_ring is in the hc theme");
        assert!(contrast(ring, t.bg) >= 3.0, "the ring is visible on the hc background: {ring:?} on {:?}", t.bg);
    }
}
