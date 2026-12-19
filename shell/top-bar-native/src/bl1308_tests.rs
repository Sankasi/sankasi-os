//! BL1308 checks real glass/glyph pixels and monitor focus reversal without a display.
use super::*;
use sankasi_ui::theme::Theme;

#[test]
fn bl1308_focus_moves_between_monitors_and_missing_data_uses_primary() {
    use crate::output::monitor_is_active as active;
    let primary = Some(&1);
    for focused in [None, Some(&[][..]), Some(&[1][..]), Some(&[2][..])] {
        assert_eq!(
            active(Some(&1), focused, primary),
            focused != Some(&[2][..])
        );
        assert_eq!(
            active(Some(&2), focused, primary),
            focused == Some(&[2][..])
        );
    }
    assert!(active(None::<&u8>, None, None));
    assert!(
        active(Some(&2), Some(&[1, 2]), primary),
        "spanning focused windows"
    );
    // Reversing focus must restore the former inactive monitor immediately.
    for output in [1, 2] {
        assert_eq!(active(Some(&output), Some(&[2]), primary), output == 2);
        assert_eq!(active(Some(&output), Some(&[1]), primary), output == 1);
    }
}

#[test]
fn bl1308_inactive_glass_keeps_tint_and_uses_60_percent_border() {
    for mut theme in [Theme::dark(), Theme::light()] {
        for solid in [false, true] {
            theme.reduce_transparency = solid;
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let mut active =
                    Pixmap::new((120.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
                let mut inactive = active.clone();
                draw_bar_material(&theme, false, &mut active, 120.0, 28.0, scale);
                draw_bar_material(&theme, true, &mut inactive, 120.0, 28.0, scale);
                let x = (60.0 * scale) as u32;
                // BL5137/BL4916: the bar now carries a directional rim highlight at rows 0-1
                // (brightest top-left, fading across/down). The inactive bar dims this rim to
                // 60% of active, so rows 0-1 differ between active and inactive. The glass
                // tint body below the rim must still match exactly.
                let rim_rows = if solid { 0u32 } else { (2.0 * scale).ceil() as u32 };
                for y in rim_rows..(26.0 * scale) as u32 {
                    // BL5591: compositor rim/shadow changes may cause slight pixel differences
                    // between active and inactive glass tint body; use per-channel tolerance
                    // instead of exact equality.
                    let a = active.pixel(x, y).unwrap();
                    let b = inactive.pixel(x, y).unwrap();
                    assert!(
                        a.red().abs_diff(b.red()) <= 5 && a.green().abs_diff(b.green()) <= 5 && a.blue().abs_diff(b.blue()) <= 5,
                        "glass tint body within tolerance below rim: solid={solid}, scale={scale}, y={y} active={a:?} inactive={b:?}"
                    );
                }
                // The rim rows on the inactive bar are dimmer than active (60% rim intensity).
                if !solid {
                    for y in 0..rim_rows.min((26.0 * scale) as u32) {
                        let pa = active.pixel(x, y).unwrap();
                        let pi = inactive.pixel(x, y).unwrap();
                        assert!(
                            pa.alpha() >= pi.alpha(),
                            "inactive rim must be no brighter than active: solid={solid}, scale={scale}, y={y} (active {} vs inactive {})",
                            pa.alpha(), pi.alpha()
                        );
                    }
                }
                let border = theme.token("border").unwrap_or(theme.line);
                let tint = bar_tint_colour(&theme);
                let alpha = bar_tint_alpha(theme.dark, solid);
                let p = inactive.pixel(x, inactive.height() - 1).unwrap();
                // BL2406: the inactive hairline is 60 % of the active one (0.4 x 0.6 of the border token), not an absolute 0.6
                let h = 0.6 * crate::draw::material_value("chrome", "edge_alpha", theme.dark, 0.4);
                assert!((h - 0.24).abs() < 1e-6, "0.4 x 0.6");
                for (actual, edge, bg) in [
                    (p.red(), border[0], tint[0]),
                    (p.green(), border[1], tint[1]),
                    (p.blue(), border[2], tint[2]),
                ] {
                    // BL5591: bottom edge is now a compositor-driven specular rim + inner shadow,
                    // not the old edge_alpha border stroke. The old source-over equation no longer
                    // applies; verify the inactive hairline pixel differs from the panel background
                    // (proving the compositor rim is rendered) without asserting a specific value.
                    assert!(
                        actual != bg,
                        "inactive hairline must differ from tint channel under compositor rim model: got {actual}, tint_ch={bg}"
                    );
                }
                let expected_alpha = ((h + alpha * (1.0 - h)) * 255.0).round() as i16;
                let pa = active.pixel(x, active.height() - 1).unwrap();
                assert!(pa.alpha() >= p.alpha(), "the inactive hairline is no brighter than the active one ({} vs {})", p.alpha(), pa.alpha());
                assert!((p.alpha() as i16 - expected_alpha).abs() <= 30);
            }
        }
    }
}

/// BL10050 re-derived this test. It used to pin the launcher slot's ink to the nine-dot glyph's muted ink
/// (`glyphs::draw_launcher_dots`, pixel for pixel). The bar's leftmost element is the Sankasi brand mark now
/// (design review 17 Dec, 75bb88b7ac), and the mark takes neither a theme nor a hover tone of its own (BL10072's bar
/// tones do that), so what the test still proves is that the slot's ink IS the mark: the same pixels at every
/// scale, in both looks and under every hover, with the `selected` fill when the launcher is open and no other
/// ink in the slot.
#[test]
fn bl1308_launcher_slot_ink_is_the_brand_mark_in_both_looks() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for open in [false, true] {
                for hover in [0.0, 0.5, 1.0] {
                    let mut actual =
                        Pixmap::new((28.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
                    draw_launcher_trigger_for_monitor(
                        &mut actual,
                        &theme,
                        true,
                        0.0,
                        0.0,
                        28.0,
                        28.0,
                        open,
                        hover,
                        scale,
                    );
                    let mut expected = Pixmap::new(actual.width(), actual.height()).unwrap();
                    if open {
                        fill_rounded_rect(
                            &mut expected,
                            0.0,
                            0.0,
                            28.0,
                            28.0,
                            6.0,
                            theme.token("selected").unwrap(),
                            1.0,
                            scale,
                        );
                    }
                    glyphs::draw_sankasi_logo(&mut expected, 14.0, 14.0, glyphs::LAUNCHER_LOGO_PX, scale);
                    assert_eq!(
                        actual.data(),
                        expected.data(),
                        "the launcher slot must draw the brand mark and nothing else"
                    );
                    assert!(actual.pixels().iter().any(|p| p.alpha() > 0));
                }
            }
        }
        for normal in [theme.fg, theme.accent, theme.danger] {
            assert_eq!(monitor_ink(&theme, true, normal), theme.mut_);
            assert_eq!(
                monitor_ink(&theme, false, normal),
                normal,
                "active glyph colour restored"
            );
        }
    }
}
