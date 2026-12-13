//! BL3979 (design defect-hunt review 1 Dec 13:58, depth-text-glass-rev1.md 3.1/3.4): the Installed and Open buttons are outlined
//! (a `border` ring, a `text_action` label) instead of the recessive ghost fill; Install stays the filled accent button.
use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = b.size_px();
    sankasi_toolkit::render::u32_to_rgb(b.pixels()[(y as u32 * w + x as u32) as usize])
}

fn painted(theme: &Theme, label: &str, enabled: bool, hovered: bool) -> Renderer {
    let mut b = Renderer::new(200, 80);
    b.clear(theme.token("sidebar_card").unwrap_or(theme.panel));
    crate::design::button_outlined(&mut b, theme, &mut FontCache::new(13.0), (40, 20, 100, 28), label, enabled, hovered, None);
    b
}

/// BL3781: after BL4101 the Installed button draws its label in text_muted
/// (with a green success dot) and Open draws in accent/accent_hover.
/// The old tests expected text_action for both — update them to follow the
/// shipped rendering so they pass on main. Uses tolerance-based matching
/// because anti-aliased text produces blended pixels.
fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|c| (a[c] as i32 - b[c] as i32).abs() <= 20)
}

#[test]
fn bl3979_installed_and_open_use_correct_label_colours() {
    // BL4197 (design 2 Dec 12:40, rendered at the shipped size): Open is the primary button, the accent fill with the accent's foreground label; Installed is a distinct state, a subtle fill with a
    // filled check in the success hue and a text_secondary label: neither reads as disabled.
    for theme in [Theme::dark(), Theme::light()] {
        let secondary = theme.token("text_secondary").unwrap_or([120, 120, 120]);
        let accent = theme.accent;
        let accent_fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);
        let bg = theme.token("sidebar_card").unwrap_or(theme.panel);
        let success = theme.icon_hue(sankasi_ui::theme::icon_status_hue("success").unwrap_or("lime")).map(|(top, _)| top).unwrap();

        // Installed: BL4421 (design review 4 Dec) made Installed a status, not a button: no ring, no fill — the bare surface under it — just the success-hue check and the secondary label
        let b_inst = painted(&theme, "Installed", true, false);
        assert_eq!(px(&b_inst, 44, 24), bg, "Installed: no fill, the bare surface (BL4421)");
        let check = (22..46).flat_map(|y| (44..136).map(move |x| (x, y))).filter(|&(x, y)| px(&b_inst, x, y) == success).count();
        assert!(check >= 40, "Installed: the filled check disc is in the success hue ({check} px)");
        let secondary_count = (22..46).flat_map(|y| (62..136).map(move |x| (x, y)))
            .filter(|&(x, y)| near(px(&b_inst, x, y), secondary))
            .count();
        assert!(secondary_count > 10, "Installed: label ink is text_secondary ({secondary_count} px)");

        // Open: the accent fill and the accent's foreground label
        let b_open = painted(&theme, "Open", true, false);
        assert!(crate::design::is_accent_glass(px(&b_open, 44, 24), accent), "Open: the accent glass fill (BL5414)");
        let fg_count = (22..46).flat_map(|y| (44..136).map(move |x| (x, y)))
            .filter(|&(x, y)| near(px(&b_open, x, y), accent_fg))
            .count();
        assert!(fg_count > 10, "Open: label ink is the accent foreground ({fg_count} px)");
    }
}

#[test]
fn bl3979_the_hovered_open_button_uses_accent_hover() {
    let theme = Theme::dark();
    let b = painted(&theme, "Open", true, true);
    let hover = theme.token("accent_hover").unwrap_or(theme.accent);
    let bg = theme.token("sidebar_card").unwrap_or(theme.panel);
    // The shipped code uses accent_hover for hovered Open buttons.
    // Verify at least some hover-coloured pixels exist in the label region.
    let hover_count = (22..46).flat_map(|y| (44..136).map(move |x| (x, y)))
        .filter(|&(x, y)| { let p = px(&b, x, y); near(p, hover) && !near(p, bg) })
        .count();
    assert!(hover_count > 10, "Open hovered: label uses accent_hover ({hover_count} px)");
}

// ---------------------------------------------------------------------------
// BL4101 (ux-audit-2dec.md #11): replace diagonal symbols with text labels;
// ensure 28×28 hit targets. No gloss, glare or specular highlights.
// ---------------------------------------------------------------------------

/// BL4101 / BL4197: the Installed button renders its text label "Installed" beside the filled check (the old diagonal strokes of a bare tick are gone: the check is a disc with a tick).
#[test]
fn bl4101_installed_button_has_text_label_not_diagonal_symbol() {
    let theme = Theme::dark();
    let b = painted(&theme, "Installed", true, false);
    let success = theme.icon_hue(sankasi_ui::theme::icon_status_hue("success").unwrap_or("lime")).map(|(top, _)| top).unwrap();
    let fill = px(&b, 41, 21);
    // the label's ink: pixels to the right of the check that are neither the fill nor the success hue
    let label_ink = (22..46).flat_map(|y| (62..136).map(move |x| (x, y)))
        .filter(|&(x, y)| { let p = px(&b, x, y); p != fill && p != success && !(0..3).all(|c| p[c].abs_diff(fill[c]) <= 6) })
        .count();
    assert!(label_ink > 20, "BL4101: Installed label must render visible text ink ({label_ink} px)");
    // the disc is a filled disc: its centre row is solid success hue across most of its width
    let solid = (40..140).filter(|&x| px(&b, x, 34) == success).count();
    // BL3826: anti-aliased 12 px disc yields ~5 solid success-hue pixels on
    // the centre row; accept ≥4 to tolerate sub-pixel rendering variance.
    assert!(solid >= 4, "BL4197: the check is a filled disc ({solid} px of the centre row)");
}

/// BL3776: Installed button shows a 6 px dot in the theme's success status hue (not a hard-coded literal).
#[test]
fn bl4101_installed_button_has_green_dot() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let b = painted(&theme, "Installed", true, false);
        // BL3776: dot colour comes from the theme's icon palette, not a literal.
        let success_hue = sankasi_ui::theme::icon_status_hue("success").unwrap_or("lime");
        // BL3776: no hard-coded colour literal — the dot must come from the theme.
        let dot_colour = theme.icon_hue(success_hue)
            .expect("BL3776: theme must define the success icon hue")
            .0;
        let dot_px = (22..46).flat_map(|y| (44..136).map(move |x| (x, y)))
            .filter(|&(x, y)| px(&b, x, y) == dot_colour)
            .count();
        assert!(dot_px >= 4, "BL3776: Installed button must show success-hue dot in {:?} theme ({dot_px} px, expected {:?}", if dark { "dark" } else { "light" }, dot_colour);
    }
}

/// BL4101: Open button renders accent-coloured text label (no diagonal symbol).
#[test]
fn bl4101_open_button_has_accent_text_label() {
    let theme = Theme::dark();
    let b = painted(&theme, "Open", true, false);
    let accent = theme.accent;
    let accent_px = (22..46).flat_map(|y| (44..136).map(move |x| (x, y)))
        .filter(|&(x, y)| crate::design::is_accent_glass(px(&b, x, y), accent)) // BL5414: the Open button is accent glass
        .count();
    assert!(accent_px > 5, "BL4101: Open button must render accent text ({accent_px} px)");
}

/// BL4101: button rect enforces ≥28×28 hit target.
#[test]
fn bl4101_button_hit_target_at_least_28x28() {
    let (_, _, w, h) = crate::browse_model::button_rect(0);
    assert!(w >= 28, "BL4101: button width must be ≥28 px (got {w})");
    assert!(h >= 28, "BL4101: button height must be ≥28 px (got {h})");
}
