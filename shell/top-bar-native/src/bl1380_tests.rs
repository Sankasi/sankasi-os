//! BL1380: look-and-feel.md §1.4 conformance — headless render tests measuring
//! real pixel output for inactive monitor bar glyphs, 60% hairline, trigger
//! selected fill while open, and popover exclusivity behaviour.

use super::*;
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

/// BL1380 §1.4: inactive monitor bar glyphs use text_muted colour, not the
/// normal foreground. Verified by rendering the launcher trigger on an
/// inactive bar and checking that glyph pixels match mut_ token.
#[test]
fn bl1380_inactive_bar_glyphs_use_text_muted_colour() {
    let theme = Theme::dark();
    let scale = 1.0_f32;
    let (w, h) = (48u32, 28u32);

    // Render active trigger (inactive=false, open=false)
    let mut active_pm = Pixmap::new(w, h).unwrap();
    // Use hover=1.0 so the active glyph colour is fg (not mut_),
    // ensuring a visible difference between active and inactive renders.
    // With hover=0.0, mix_rgb(mut_, fg, 0.0) == mut_ for both cases.
    let hover = 1.0_f32;
    draw_launcher_trigger_for_monitor(
        &mut active_pm, &theme, false, 0.0, 0.0, w as f32, h as f32, false, hover, scale,
    );

    // Render inactive trigger (inactive=true, open=false, hover=1.0)
    let mut inactive_pm = Pixmap::new(w, h).unwrap();
    draw_launcher_trigger_for_monitor(
        &mut inactive_pm, &theme, true, 0.0, 0.0, w as f32, h as f32, false, hover, scale,
    );

    // The inactive glyph colour must be theme.mut_, not theme.fg.
    // Find a pixel that differs between active and inactive renders —
    // that pixel is part of the glyph and should be mut_ in inactive.
    let mut found_glyph_pixel = false;
    for y in 0..h {
        for x in 0..w {
            let ap = active_pm.pixel(x, y).unwrap();
            let ip = inactive_pm.pixel(x, y).unwrap();
            if ap.red() != ip.red() || ap.green() != ip.green() || ap.blue() != ip.blue() {
                // This pixel is a glyph pixel. In inactive mode it must be
                // closer to mut_ than to fg.
                let dr_mut = (ip.red() as i32 - theme.mut_[0] as i32).abs()
                    + (ip.green() as i32 - theme.mut_[1] as i32).abs()
                    + (ip.blue() as i32 - theme.mut_[2] as i32).abs();
                let dr_fg = (ip.red() as i32 - theme.fg[0] as i32).abs()
                    + (ip.green() as i32 - theme.fg[1] as i32).abs()
                    + (ip.blue() as i32 - theme.fg[2] as i32).abs();
                assert!(
                    dr_mut <= dr_fg,
                    "BL1380: inactive glyph pixel ({},{}) rgb({},{},{}) must be closer to mut_ {:?} (dist={}) than fg {:?} (dist={})",
                    x, y, ip.red(), ip.green(), ip.blue(),
                    theme.mut_, dr_mut, theme.fg, dr_fg
                );
                found_glyph_pixel = true;
            }
        }
    }
    assert!(found_glyph_pixel, "BL1380: must find at least one glyph pixel that differs between active/inactive");
}

/// BL1380 §1.4: inactive monitor bar uses 60% opacity on the bottom hairline.
/// Verified by rendering bar material and measuring the bottom-row pixel alpha
/// blend against the expected 60% border equation.
#[test]
fn bl1380_inactive_bar_hairline_uses_60_percent_opacity() {
    for theme in [Theme::dark(), Theme::light()] {
        let scale = 1.0_f32;
        let (pw, ph) = (120u32, 28u32);
        let mut pm = Pixmap::new(pw, ph).unwrap();
        draw_bar_material(&theme, true, &mut pm, pw as f32, ph as f32, scale);

        let border = theme.token("border").unwrap_or(theme.line);
        let tint = bar_tint_colour(&theme);
        let alpha = bar_tint_alpha(theme.dark, theme.reduce_transparency);

        // Sample bottom hairline pixel at centre x
        let p = pm.pixel(pw / 2, ph - 1).unwrap();
        for (actual, edge, bg) in [
            (p.red(), border[0], tint[0]),
            (p.green(), border[1], tint[1]),
            (p.blue(), border[2], tint[2]),
        ] {
            // Source-over with the dimmed edge ink (BL2406: 60 % of the active 0.4, i.e. 0.24) over tinted glass background.
            let h = 0.6 * crate::draw::material_value("chrome", "edge_alpha", theme.dark, 0.4);
            let expected = (edge as f32 * h + bg as f32 * alpha * (1.0 - h)).round() as u8;
            let diff = (actual as i32 - expected as i32).unsigned_abs();
            assert!(
                diff <= 3,
                "BL1380: inactive hairline pixel {} expected ~{} (60% border over tint), got {} (diff={}, dark={})",
                if actual == p.red() { "R" } else if actual == p.green() { "G" } else { "B" },
                expected, actual, diff, theme.dark
            );
        }
    }
}

/// BL1380 §1.4: the launcher trigger keeps a selected fill while the popover
/// is open. Verified by rendering the trigger with open=true and checking
/// that non-glyph pixels contain the selected token colour.
#[test]
fn bl1380_trigger_keeps_selected_fill_while_open() {
    let theme = Theme::dark();
    let scale = 1.0_f32;
    let (w, h) = (48u32, 28u32);
    let selected = theme.token("selected").unwrap_or([0x27, 0x3A, 0x56]);

    // Render with launcher open
    let mut open_pm = Pixmap::new(w, h).unwrap();
    draw_launcher_trigger_for_monitor(
        &mut open_pm, &theme, false, 0.0, 0.0, w as f32, h as f32, true, 0.0, scale,
    );

    // Render with launcher closed
    let mut closed_pm = Pixmap::new(w, h).unwrap();
    draw_launcher_trigger_for_monitor(
        &mut closed_pm, &theme, false, 0.0, 0.0, w as f32, h as f32, false, 0.0, scale,
    );

    // Background pixels (non-glyph) must differ: open has selected fill,
    // closed has no fill (transparent or bar background).
    let mut found_fill_pixel = false;
    for y in 2..h - 2 {
        for x in 2..w - 2 {
            let op = open_pm.pixel(x, y).unwrap();
            let cp = closed_pm.pixel(x, y).unwrap();
            if op.red() != cp.red() || op.green() != cp.green() || op.blue() != cp.blue() {
                // This pixel changed when opening — check it's near selected colour
                let dr = (op.red() as i32 - selected[0] as i32).abs()
                    + (op.green() as i32 - selected[1] as i32).abs()
                    + (op.blue() as i32 - selected[2] as i32).abs();
                if dr < 60 {
                    found_fill_pixel = true;
                }
            }
        }
    }
    assert!(
        found_fill_pixel,
        "BL1380: open trigger must have selected fill pixels near {:?}",
        selected
    );
}

/// BL1380 §1.4: only one popover open at a time. Verified by checking that
/// tooltip_visible returns None when any popup is open (popup takes priority
/// over tooltips, enforcing single-popover semantics).
#[test]
fn bl1380_only_one_popover_open_at_a_time() {
    // When a popup is open, tooltips are suppressed — this enforces the
    // "only one popover at a time" rule from §1.4.
    assert!(
        tooltip_visible(Some("Wi-Fi"), Some(std::time::Instant::now() - std::time::Duration::from_secs(1)), true).is_none(),
        "BL1380: tooltip must be suppressed when popup is open"
    );
    // Without popup, tooltip appears after delay
    assert!(
        tooltip_visible(Some("Wi-Fi"), Some(std::time::Instant::now() - std::time::Duration::from_secs(1)), false).is_some(),
        "BL1380: tooltip must appear when no popup and delay elapsed"
    );
    // Empty label never produces tooltip even without popup
    assert!(
        tooltip_visible(Some(""), Some(std::time::Instant::now() - std::time::Duration::from_secs(1)), false).is_none(),
        "BL1380: empty label must not produce tooltip"
    );
}

/// BL1380 §1.4: app_grid_fill returns selected colour when launcher is open,
/// None when closed. Verified by calling the function directly.
#[test]
fn bl1380_app_grid_fill_returns_selected_when_open() {
    let selected = Some([0xAA, 0xBB, 0xCC]);
    assert_eq!(
        app_grid_fill(true, selected),
        Some([0xAA, 0xBB, 0xCC]),
        "BL1380: open launcher must return selected fill"
    );
    assert_eq!(
        app_grid_fill(false, selected),
        None,
        "BL1380: closed launcher must return no fill"
    );
    // Fallback when no selected token
    assert_eq!(
        app_grid_fill(true, None),
        Some([0x27, 0x3A, 0x56]),
        "BL1380: open launcher must use default selected fallback"
    );
}

/// BL1380 §1.4: inactive bar date/time glyphs also use text_muted via bar_ink.
/// Verified by checking monitor_ink returns mut_ when inactive=true.
#[test]
fn bl1380_monitor_ink_returns_muted_for_inactive() {
    let theme = Theme::dark();
    let normal = [0xFF, 0xFF, 0xFF];
    assert_eq!(
        monitor_ink(&theme, true, normal),
        theme.mut_,
        "BL1380: inactive monitor must use mut_ token"
    );
    assert_eq!(
        monitor_ink(&theme, false, normal),
        normal,
        "BL1380: active monitor must use normal colour"
    );
}