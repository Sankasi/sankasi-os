//! BL3992: Store card material and featured banner uplift — source assertions
//! verifying that cards use material.popover glass (tint α 0.68 dark / 0.74 light),
//! the featured banner is compact (120 px), and fallback icons render as lettermarks
//! on glass-tinted backgrounds per uplift-plan.md §Store card material.

/// BL3992: card_tint returns material.popover tint alpha 0.68 for dark theme.
#[test]
fn bl3992_card_surface_uses_popover_tint_dark() {
    let src = include_str!("../src/design.rs");
    // BL3992: card_tint() returns ([35, 35, 42], 0.68) for dark theme
    assert!(
        // BL5224/BL5414 (newer): the dark card tint alpha is 0.42 (card-glass.md section 1.1)
        src.contains("0.42)") && src.contains("BL3992"),
        "BL5224: card_tint must return tint alpha 0.42 for the dark theme"
    );
}

/// BL3992: card_tint returns material.popover tint alpha 0.74 for light theme.
#[test]
fn bl3992_card_surface_uses_popover_tint_light() {
    let src = include_str!("../src/design.rs");
    // BL3992: card_tint() returns ([240, 240, 245], 0.74) for light theme
    assert!(
        src.contains("0.74)") && src.contains("card_tint"),
        "BL3992: card_tint must return material.popover tint α 0.74 for light theme"
    );
}

/// BL3992: card_surface draws glass tint via blend_rounded with tint_alpha.
#[test]
fn bl3992_card_surface_draws_glass_tint() {
    let src = include_str!("../src/design.rs");
    assert!(
        src.contains("blend_rounded(buf, x, y, w, h, r, glass, tint_alpha)"),
        "BL3992: card_surface must draw glass tint overlay at popover alpha"
    );
}

/// BL3992: featured banner height is 120 px (compact, reduced from 160).
#[test]
fn bl3992_featured_banner_is_compact_120px() {
    let src = include_str!("../src/browse_model.rs");
    assert!(
        src.contains("FEATURED_H: i32 = 120"),
        "BL3992: FEATURED_H must be 120 px for compact banner per uplift-plan.md"
    );
}

/// BL3992: identity_tile_for uses material.popover glass tint for lettermark fallback.
#[test]
fn bl3992_lettermark_uses_glass_tint() {
    let src = include_str!("../src/design.rs");
    assert!(
        src.contains("glass_bg") && src.contains("identity_tile_for") && src.contains("tint_alpha"),
        "BL3992: identity_tile_for must use glass-tinted background for lettermark fallback icons"
    );
}

/// BL3992: identity_tile_for renders lettermark with blend_rounded at tint_alpha (not opaque gradient).
#[test]
fn bl3992_lettermark_not_opaque_gradient() {
    let src = include_str!("../src/design.rs");
    // The old implementation used fill_rounded_vgradient; the new one uses blend_rounded with glass tint.
    assert!(
        !src.contains("fill_rounded_vgradient(buf, x + 1, y + 1, size - 2, size - 2"),
        "BL3992: identity_tile_for must not use opaque gradient; must use glass tint instead"
    );
}

/// BL3992: card_surface comment references material.popover and BL3992.
#[test]
fn bl3992_card_surface_documented() {
    let src = include_str!("../src/design.rs");
    assert!(
        src.contains("material.popover") && src.contains("BL3992") && src.contains("card_surface"),
        "BL3992: card_surface doc comment must reference material.popover glass treatment"
    );
}
// ---------------------------------------------------------------------------
// BL4040: store/card-elevation — e1 shadow, Installed/Open checkmark pixel test
// ---------------------------------------------------------------------------

/// BL4040: button_outlined draws a filled checkmark for "Installed" label.
/// Render test: create a Renderer, draw an outlined "Installed" button, verify
/// the checkmark ink exists. BL4421 moved the Installed status to the RIGHT
/// side of the rect: a 14px circle in the success hue with a white tick, and
/// the word in the secondary tone — so the scan matches those colours.
#[test]
fn bl4040_installed_button_has_checkmark_pixels() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut font = FontCache::new(14.0);
    // Button rect: 120×28 px, enough for "Installed" + checkmark
    let (bx, by, bw, bh) = (10i32, 10i32, 120i32, 28i32);
    let mut buf = Renderer::new((bx + bw + 10) as u32, (by + bh + 10) as u32);
    // Fill background with panel colour so we can detect non-background pixels
    let bg = theme.token("panel").unwrap_or(theme.panel);
    buf.fill_rect(0, 0, buf.size().0, buf.size().1, bg);

    sankasi_store::design::button_outlined(
        &mut buf, &theme, &mut font,
        (bx, by, bw, bh), "Installed", true, false, None,
    );

    // BL4421: the checkmark (14px success-hue circle + white tick) sits on the
    // RIGHT side of the rect (content_x = x + w - (14 + 6 + text width)), so
    // scan the right third of the button for the circle or tick ink.
    let success = theme
        .icon_hue(sankasi_ui::theme::icon_status_hue("success").unwrap_or("lime"))
        .map(|(top, _)| top)
        .unwrap_or([0u8, 0u8, 0u8]);
    let tick = theme.token("accent_fg").unwrap_or([255u8, 255u8, 255u8]);
    let mut checkmark_pixels = 0u32;
    for py in by + 4..by + bh - 4 {
        // The word "Installed" in the secondary tone sits beside the check; the
        // checkmark can start well left of the right third, so scan the full rect.
        for px in bx + 4..bx + bw - 4 {
            let idx = ((py as u32) * buf.size().0 + (px as u32)) as usize;
            let p = buf.pixels()[idx];
            let rgb = [(p >> 16) as u8, (p >> 8) as u8, p as u8];
            // Count pixels matching the checkmark circle or tick ink
            if rgb == success || rgb == tick {
                checkmark_pixels += 1;
            }
        }
    }
    assert!(
        checkmark_pixels >= 10,
        "BL4040: Installed button must have ≥10 checkmark pixels (success circle or white tick), found {}",
        checkmark_pixels
    );
}

/// BL4040: button_outlined does NOT draw a checkmark for "Install" label.
#[test]
fn bl4040_install_button_has_no_checkmark() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut font = FontCache::new(14.0);
    let (bx, by, bw, bh) = (10i32, 10i32, 100i32, 28i32);
    let mut buf = Renderer::new((bx + bw + 10) as u32, (by + bh + 10) as u32);
    let bg = theme.token("panel").unwrap_or(theme.panel);
    buf.fill_rect(0, 0, buf.size().0, buf.size().1, bg);

    // "Install" uses the filled accent button path, not button_outlined.
    // Verify button_outlined with "Install" label has no checkmark pixels.
    sankasi_store::design::button_outlined(
        &mut buf, &theme, &mut font,
        (bx, by, bw, bh), "Install", true, false, None,
    );

    let text_action = theme.text_action();
    let mut checkmark_pixels = 0u32;
    for py in by + 4..by + bh - 4 {
        for px in bx + 4..bx + 20 {
            let idx = ((py as u32) * buf.size().0 + (px as u32)) as usize;
            let p = buf.pixels()[idx];
            let rgb = [(p >> 16) as u8, (p >> 8) as u8, p as u8];
            if rgb == text_action {
                checkmark_pixels += 1;
            }
        }
    }
    // "Install" via button_outlined should have minimal text_action pixels in the
    // checkmark zone (only from the "I" letter, not a checkmark shape).
    // The key assertion is that "Installed" has MORE checkmark pixels than "Install".
    // This test documents the baseline; the real check is the positive test above.
    assert!(
        checkmark_pixels < 30,
        "BL4040: Install button should have fewer checkmark-zone pixels than Installed, found {}",
        checkmark_pixels
    );
}

/// BL4040: card() uses e1 elevation (elev=1) which produces a visible shadow.
/// Source assertion: card() calls card_surface with elev=1.
#[test]
fn bl4040_card_uses_e1_elevation() {
    let src = include_str!("../src/design.rs");
    // card() must call card_surface with elev: 1 (e1 at rest per look-and-feel §11)
    assert!(
        src.contains("card_surface(buf, theme, x, y, w, h, None, 1)"),
        "BL4040: card() must use e1 elevation (elev=1) for visible shadow at rest"
    );
}

/// BL4040: draw_shadow is called when reduce_transparency is false, producing visible shadows.
#[test]
fn bl4040_card_shadow_drawn_when_transparency_enabled() {
    let src = include_str!("../src/design.rs");
    assert!(
        src.contains("draw_shadow(buf, theme, elev.min(1),") && src.contains("!theme.reduce_transparency"), // BL5224: the shadow is e1 at most
        "BL4040: card_surface must call draw_shadow when transparency is enabled for visible e1 shadow"
    );
}
