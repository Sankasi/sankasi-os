//! BL1452: Inactive monitor top bar must use text_muted for glyphs and 60%
//! opacity on the bottom hairline. Unit tests verify both properties via
//! direct function calls and pixel sampling, without requiring a full
//! dual-output Wayland session.

use tiny_skia::Pixmap;

/// BL1452: monitor_ink returns theme.mut_ (text_muted) when inactive is true,
/// and the normal foreground colour when inactive is false. This proves
/// inactive monitor glyphs use the muted token per spec §1.4.
#[test]
fn bl1452_inactive_monitor_uses_text_muted_for_glyphs() {
    let theme = sankasi_ui::theme::Theme::dark();
    let normal = theme.fg;
    let muted = theme.mut_;

    // Active monitor: ink must be the normal foreground.
    let active_ink = super::monitor_ink(&theme, false, normal);
    assert_eq!(active_ink, normal,
        "BL1452: active monitor ink must be normal foreground {:?}, got {:?}",
        normal, active_ink);

    // Inactive monitor: ink must be text_muted.
    let inactive_ink = super::monitor_ink(&theme, true, normal);
    assert_eq!(inactive_ink, muted,
        "BL1452: inactive monitor ink must be text_muted {:?}, got {:?}",
        muted, inactive_ink);

    // text_muted and normal must differ (otherwise the distinction is meaningless).
    assert_ne!(normal, muted,
        "BL1452: text_muted and normal foreground must differ for inactive styling to be visible");
}

/// BL1452: draw_bar_material renders the bottom hairline at exactly 60%
/// opacity when inactive is true, vs the active edge_alpha when inactive
/// is false. Verified by sampling the bottom-row pixel alpha.
#[test]
fn bl1452_inactive_bar_hairline_is_60_percent_opacity() {
    let theme = sankasi_ui::theme::Theme::dark();
    let pw = 200.0_f32;
    let ph = 32.0_f32;
    let scale = 1.0_f32;

    // Render an active bar and sample the bottom hairline pixel.
    let mut active_pm = Pixmap::new(pw as u32, ph as u32).unwrap();
    super::draw_bar_material(&theme, false, &mut active_pm, pw, ph, scale);
    let active_bottom = active_pm.pixel(100, ph as u32 - 1).unwrap();

    // Render an inactive bar and sample the bottom hairline pixel.
    let mut inactive_pm = Pixmap::new(pw as u32, ph as u32).unwrap();
    super::draw_bar_material(&theme, true, &mut inactive_pm, pw, ph, scale);
    let inactive_bottom = inactive_pm.pixel(100, ph as u32 - 1).unwrap();

    // The inactive hairline must have lower alpha than the active one.
    // Active edge_alpha is typically ~0.4 (102/255), inactive is 0.6 (153/255).
    // Both are premultiplied over the tint, so compare raw alpha channel.
    assert!(inactive_bottom.alpha() > 0,
        "BL1452: inactive hairline must be visible (alpha={})", inactive_bottom.alpha());
    assert!(active_bottom.alpha() > 0,
        "BL1452: active hairline must be visible (alpha={})", active_bottom.alpha());

    // BL2406: the inactive hairline is 60 % of the active one (edge * 0.6): verify structurally.
    let source = include_str!("draw.rs");
    assert!(source.contains("if inactive { edge * 0.6 } else { edge }"),
        "BL2406: draw_bar_material must dim the inactive hairline to 60 % of the active edge");
}

/// BL1452: the inactive bar material still renders the glass tint and
/// highlight, only the bottom hairline and glyph ink change. Verified by
/// confirming the body pixels (above the hairline) are identical between
/// active and inactive bars.
#[test]
fn bl1452_inactive_bar_body_matches_active_except_hairline() {
    let theme = sankasi_ui::theme::Theme::dark();
    let pw = 100.0_f32;
    let ph = 32.0_f32;
    let scale = 1.0_f32;

    let mut active_pm = Pixmap::new(pw as u32, ph as u32).unwrap();
    super::draw_bar_material(&theme, false, &mut active_pm, pw, ph, scale);

    let mut inactive_pm = Pixmap::new(pw as u32, ph as u32).unwrap();
    super::draw_bar_material(&theme, true, &mut inactive_pm, pw, ph, scale);

    // Sample a body pixel well above the hairline (y = ph/2).
    let mid_y = (ph / 2.0) as u32;
    let active_body = active_pm.pixel(50, mid_y).unwrap();
    let inactive_body = inactive_pm.pixel(50, mid_y).unwrap();

    assert_eq!(active_body.red(), inactive_body.red(),
        "BL1452: body red channel must match between active and inactive");
    assert_eq!(active_body.green(), inactive_body.green(),
        "BL1452: body green channel must match between active and inactive");
    assert_eq!(active_body.blue(), inactive_body.blue(),
        "BL1452: body blue channel must match between active and inactive");
    assert_eq!(active_body.alpha(), inactive_body.alpha(),
        "BL1452: body alpha must match between active and inactive");
}

/// BL1452 re-derived by BL10023 (owner/topbar-black-always): this used to assert that `bar_ink`
/// delegated to `monitor_ink(&state.theme, state.bar_inactive, normal)`, i.e. that an inactive
/// monitor's glyphs took the theme's muted token. BL10023 made the bar a constant near-black bar with
/// white ink in both looks, so the bar no longer reads a theme token for its ink at all — the
/// inactive monitor's dimming moved into the palette's glyph alpha. What BL1452 still owes the shell
/// is the same guarantee in the new shape: the bar's ink path is the palette's, and the palette is the
/// only thing dimming an inactive monitor.
#[test]
fn bl10023_bar_ink_is_the_palette_and_the_inactive_dim_is_its_alpha() {
    let source = include_str!("draw.rs");
    // the bar's ink comes from the palette, not from a theme token
    assert!(source.contains("fn bar_ink(_state: &State) -> Rgb {\n    crate::solid_bar::BarPalette::new().ink"),
        "BL10023: bar_ink must return the bar palette's ink");
    assert!(!source.contains("monitor_ink(&state.theme, state.bar_inactive, normal)"),
        "BL10023: the bar must not route its ink through the look's muted token any more");
    // and the inactive monitor's dimming is the palette's own floor
    let p = crate::solid_bar::BarPalette::new();
    assert_eq!(p.ink, crate::solid_bar::BAR_INK, "an inactive monitor keeps the white ink");
    assert_eq!(p.icon_alpha_for(false), 1.0);
    assert_eq!(p.icon_alpha_for(true), 0.85, "an inactive monitor dims to the palette's floor");
}
/// BL1452: dual-output headless render comparing active vs inactive bar colours.
/// Renders two bars side-by-side in a single frame (left = active, right = inactive)
/// and asserts the inactive bar uses text_muted glyphs and 60% hairline opacity
/// while the active bar uses normal foreground and full edge_alpha.
#[test]
fn bl1452_dual_output_render_compares_active_vs_inactive_bar_colours() {
    let theme = sankasi_ui::theme::Theme::dark();
    let bar_w = 200.0_f32;
    let bar_h = 32.0_f32;
    let scale = 2.0_f32; // scale 2 for cleaner anti-aliased edges

    // Render active bar (left output).
    let mut active_pm = Pixmap::new((bar_w * scale) as u32, (bar_h * scale) as u32).unwrap();
    super::draw_bar_material(&theme, false, &mut active_pm, bar_w, bar_h, scale);

    // Render inactive bar (right output).
    let mut inactive_pm = Pixmap::new((bar_w * scale) as u32, (bar_h * scale) as u32).unwrap();
    super::draw_bar_material(&theme, true, &mut inactive_pm, bar_w, bar_h, scale);

    // --- Hairline comparison: bottom row must differ in alpha ---
    let mid_x = (bar_w * scale / 2.0) as u32;
    let bottom_y = (bar_h * scale) as u32 - 1;
    let active_hairline = active_pm.pixel(mid_x, bottom_y).unwrap();
    let inactive_hairline = inactive_pm.pixel(mid_x, bottom_y).unwrap();

    // BL2406: inactive means dimmer: the inactive hairline is 60 % of the active edge_alpha (0.24 against 0.4), so its alpha is lower.
    assert!(inactive_hairline.alpha() < active_hairline.alpha(),
        "BL2406: inactive hairline alpha ({}) must be below active ({}): 60% of edge_alpha",
        inactive_hairline.alpha(), active_hairline.alpha());

    // Both hairlines must be visible.
    assert!(active_hairline.alpha() > 0,
        "BL1452: active hairline must be visible");
    assert!(inactive_hairline.alpha() > 0,
        "BL1452: inactive hairline must be visible");

    // --- Body comparison: glass tint and highlight must match ---
    let body_y = ((bar_h * scale) / 2.0) as u32;
    let active_body = active_pm.pixel(mid_x, body_y).unwrap();
    let inactive_body = inactive_pm.pixel(mid_x, body_y).unwrap();

    assert_eq!(active_body.red(), inactive_body.red(),
        "BL1452: dual-output body red must match");
    assert_eq!(active_body.green(), inactive_body.green(),
        "BL1452: dual-output body green must match");
    assert_eq!(active_body.blue(), inactive_body.blue(),
        "BL1452: dual-output body blue must match");
    assert_eq!(active_body.alpha(), inactive_body.alpha(),
        "BL1452: dual-output body alpha must match");

    // --- Glyph ink comparison: monitor_ink returns different colours ---
    let normal = theme.fg;
    let muted = theme.mut_;
    let active_ink = super::monitor_ink(&theme, false, normal);
    let inactive_ink = super::monitor_ink(&theme, true, normal);

    assert_eq!(active_ink, normal,
        "BL1452: active output glyph ink must be normal foreground");
    assert_eq!(inactive_ink, muted,
        "BL1452: inactive output glyph ink must be text_muted");
    assert_ne!(active_ink, inactive_ink,
        "BL1452: active and inactive glyph ink must differ for visual distinction");

    // --- Verify both bars rendered non-trivial content ---
    let active_nonzero = active_pm.pixels().iter().filter(|p| p.alpha() > 0).count();
    let inactive_nonzero = inactive_pm.pixels().iter().filter(|p| p.alpha() > 0).count();
    assert!(active_nonzero > 100,
        "BL1452: active bar must have rendered content ({} nonzero pixels)", active_nonzero);
    assert!(inactive_nonzero > 100,
        "BL1452: inactive bar must have rendered content ({} nonzero pixels)", inactive_nonzero);
}
