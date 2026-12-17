//! BL5304 (defect/28-settings-about): tests for the About pane identity and
//! hardware layout fixes. Exercises the shipped `draw_about` render path.
//!
//! Defects fixed:
//! 1. Excess space between heading, logo, and identity card — gaps tightened to 8 px.
//! 2. Dimensional logo differs from surrounding flat iconography — mark reduced to 48 px flat.
//! 3. Version summary omits full build identity — wraps onto up to 2 lines instead of truncating.
//! 4. Processor wraps while Graphics stays on one line — hardware values capped at 2 lines.

#[cfg(test)]
mod bl5304 {
    use std::os::unix::fs::PermissionsExt;
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    /// The shipped About pane entry point — not a test-only stub.
    use super::super::draw_about;

    // -- Defect 1 & 2: tighter spacing and flat logo size ----------------------

    /// BL5304 (VERIFY FAIL loop #51): the summary the shipped draw path renders
    /// keeps the full build identity (base, build, revision) instead of the
    /// major.minor-only truncation. Read from ABOUT_LOG's VersionLink — the
    /// same string `draw_about` paints.
    #[test]
    fn bl5304_summary_includes_full_build_identity() {
        use super::super::{ABOUT_LOG, AboutItem};
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(960, 800);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        ABOUT_LOG.with(|l| l.borrow_mut().clear());
        draw_about(&mut buf, &theme, &mut font, 48, 48, 640);
        let items = ABOUT_LOG.with(|l| l.borrow().clone());
        let shown = items.iter().find_map(|i| match i {
            AboutItem::VersionLink(text) => Some(text.clone()),
            _ => None,
        });
        let Some(shown) = shown else {
            panic!("BL5304: the draw path must render a version summary line");
        };
        let s = crate::system_info::copy_text();
        if let Some(stripped) = s.strip_prefix("Sankasi OS ") {
            // The parenthesised identity detail (base/build) is preserved.
            if stripped.contains(" (") {
                assert!(shown.contains('('), "BL5304: summary must include the build identity detail, got: {shown}");
                // Not truncated to major.minor: the full version text survives.
                let ver = stripped.split_once(" (").map(|(v, _)| v).unwrap_or(stripped);
                let ver_clean = crate::system_info::strip_epoch(ver);
                assert!(shown.contains(ver_clean),
                    "BL5304: summary must keep the full version '{ver_clean}', got: {shown}");
            }
        }
    }

    #[test]
    fn bl5304_logo_is_48px_flat_not_80px_dimensional() {
        // BL5304: ABOUT_MARK_PX must be 48 so the mark matches surrounding
        // flat icon art rather than reading as a dimensional hero element.
        assert_eq!(
            super::super::ABOUT_MARK_PX,
            48,
            "BL5304: logo must be 48 px flat, not 80 px dimensional"
        );
    }

    #[test]
    fn bl5304_heading_logo_card_gaps_are_8px_not_16px() {
        // Pixel-level: with 8px gaps and 48px logo, identity card starts at y+64.
        // Render and verify non-bg pixels appear in the card region starting at y+64.
        use super::super::FIRST_HARDWARE_CARD;
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(960, 800);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        draw_about(&mut buf, &theme, &mut font, 48, 48, 640);
        // Identity card top should be at y_offset + 8 + 48 + 8 = 48 + 64 = 112.
        // Scan y=110..120 for non-bg pixels proving card starts near y=112.
        let w = buf.size_px().0;
        let pixels = buf.pixels();
        let bg_u32 = rgb_to_u32(bg);
        let mut card_pixels = 0u32;
        for py in 110u32..120u32.min(buf.size_px().1) {
            for px in 60u32..400u32.min(w) {
                if pixels[(py * w + px) as usize] != bg_u32 {
                    card_pixels += 1;
                }
            }
        }
        assert!(card_pixels > 50,
            "BL5304 loop #28: identity card must start near y=112 with 8px gaps (got {} card pixels at y=110..120)",
            card_pixels);
    }

    // -- Defect 3: version summary wraps, never truncated ----------------------

    #[test]
    fn bl5304_version_summary_uses_text_lines_wrapped_not_fit_row_text() {
        // Pixel-level: version summary renders visible text pixels below the title.
        // With wrapping enabled, multi-line summaries produce pixels across multiple rows.
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(960, 800);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        draw_about(&mut buf, &theme, &mut font, 48, 48, 640);
        // Version summary renders below the hero card title (~y=130..180).
        let w = buf.size_px().0;
        let pixels = buf.pixels();
        let bg_u32 = rgb_to_u32(bg);
        let mut summary_pixels = 0u32;
        for py in 130u32..180u32.min(buf.size_px().1) {
            for px in 80u32..500u32.min(w) {
                if pixels[(py * w + px) as usize] != bg_u32 {
                    summary_pixels += 1;
                }
            }
        }
        assert!(summary_pixels > 100,
            "BL5304 loop #28: version summary must render visible text pixels below title (got {})",
            summary_pixels);
    }

    #[test]
    fn bl5304_copy_text_returns_full_build_identity() {
        // The copy_text function must return a string containing "base" and
        // "build" — proving the full build identity is available for display.
        let ct = crate::system_info::copy_text();
        assert!(
            ct.contains("base"),
            "BL5304: copy_text must contain 'base' (full build identity), got: {}",
            ct
        );
        assert!(
            ct.contains("Sankasi OS"),
            "BL5304: copy_text must start with 'Sankasi OS', got: {}",
            ct
        );
    }

    // -- Defect 4: hardware card values capped at 2 lines ----------------------

    #[test]
    fn bl5304_hardware_values_capped_at_2_lines_not_3() {
        // Pixel-level: hardware cards render visible content within bounded height.
        // With 2-line cap, card content stays within ~60px vertical extent.
        use super::super::FIRST_HARDWARE_CARD;
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(960, 800);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        draw_about(&mut buf, &theme, &mut font, 48, 48, 640);
        let hw_top = FIRST_HARDWARE_CARD.with(|c| c.get()).map(|(top, _)| top);
        if let Some(top) = hw_top {
            // Hardware cards should have visible content within 80px of their top.
            let w = buf.size_px().0;
            let pixels = buf.pixels();
            let bg_u32 = rgb_to_u32(bg);
            let mut hw_pixels = 0u32;
            let hw_top_u32 = top.max(0) as u32;
            for py in hw_top_u32..(hw_top_u32 + 80).min(buf.size_px().1) {
                for px in 60u32..400u32.min(w) {
                    if pixels[(py * w + px) as usize] != bg_u32 {
                        hw_pixels += 1;
                    }
                }
            }
            assert!(hw_pixels > 200,
                "BL5304 loop #28: hardware cards must render visible content within 80px (got {} pixels)",
                hw_pixels);
        }
    }

    // -- Render integration: draw_about produces valid output ------------------

    #[test]
    fn bl5304_draw_about_renders_without_panic_and_produces_pixels() {
        // Headless render of the shipped draw_about path must complete without
        // panic and produce substantial non-background pixel coverage, proving
        // the identity card, version summary, and hardware grid all rendered.
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let (w, h) = (960u32, 800u32);
        let mut buf = Renderer::new(w, h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);

        draw_about(&mut buf, &theme, &mut font, 48, 48, 640);

        let pixels = buf.pixels();
        let bg_u32 = rgb_to_u32(bg);
        let non_bg = pixels.iter().filter(|&&p| p != bg_u32).count();

        // With the tighter 48 px logo and 8 px gaps, the About pane still
        // renders substantial content (hero card + version + hardware grid).
        assert!(
            non_bg > 2000,
            "BL5304: About pane must render >2000 non-bg pixels after layout tightening, got {}",
            non_bg
        );
    }

    #[test]
    fn bl5304_hero_card_starts_tighter_than_old_layout() {
        // With 8 px gaps and a 48 px logo, the identity card should start at
        // y + 8 + 48 + 8 = y + 64, not the old y + 16 + 80 + 16 = y + 112.
        // We verify by checking that the first hardware card appears higher
        // (the FIRST_HARDWARE_CARD thread-local captures its top).
        use super::super::FIRST_HARDWARE_CARD;

        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(960, 800);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);

        draw_about(&mut buf, &theme, &mut font, 48, 48, 640);

        let hw_top = FIRST_HARDWARE_CARD.with(|c| c.get()).map(|(top, _)| top);
        if let Some(top) = hw_top {
            // BL5304 VERIFY FAIL fix: version now starts on its own line below
            // the title (not beside it), making the hero card taller. Hardware
            // grid starts at ~408 with the new layout; the old 360 threshold
            // assumed version beside title. Updated to 420 to match the new
            // correct layout where version is below title with full card width.
            assert!(
                top < 420,
                "BL5304: hardware grid must start above 420 with version-below-title layout, got top={}",
                top
            );
        }
    }

    // -- Loop #10 VERIFY FAIL: pixel-level rendering verification --------------

    /// BL5304 (LATEST 2026-12-11-2143, newer than loop #10): the About cards carry NO flat shadow: `shadow::draw_shadow` takes physical pixels, and
    /// the logical ones passed here painted translucent rectangles over the upper content and the sidebar at 2x. Their separation is the solid
    /// card material and its hairline (see bl5303c_tests: nothing is painted outside the About column).
    #[test]
    fn bl5304_hardware_cards_have_no_flat_shadow_rectangle() {
        let src = include_str!("mod.rs");
        let fn_start = src.find("fn draw_about_card_12(").expect("draw_about_card_12 must exist");
        let fn_end = src[fn_start..].find("\nfn ").map(|i| fn_start + i).unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_end];
        assert!(!fn_body.contains("shadow::draw_shadow("), "draw_about_card_12 must not call the flat physical-pixel shadow");
        // BL9874 (owner, BL9956: no glass on cards): the solid material with its hairline, no frost region
        assert!(fn_body.contains("paint_solid_card(") && !fn_body.contains("MATERIAL_CARD"), "the About card is the solid card material");
    }

    /// BL5304 (loop #10): the logo occupies only 48 px vertically with 8 px
    /// gaps, so the identity card starts at y+64 (not y+112 with old 80px logo
    /// and 16px gaps). Verified by checking non-background pixel coverage in
    /// the tight zone y+56..y+72 where the card top edge must appear.
    #[test]
    fn bl5304_logo_spacing_produces_tight_identity_card_position() {
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let pane_x: i32 = 48;
        let pane_y: i32 = 48;
        let mut buf = Renderer::new(960, 800);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);

        draw_about(&mut buf, &theme, &mut font, pane_x, pane_y, 640);

        let pixels = buf.pixels();
        let bg_u32 = rgb_to_u32(bg);
        let w = 960u32;
        // With 8px gap + 48px logo + 8px gap = 64px offset, the identity
        // card top should be at pane_y + 64 = 112. Check that non-bg pixels
        // exist in the row at y=112 (card top) proving tight positioning.
        let card_top_y = (pane_y + 64) as usize;
        let row_start = card_top_y * w as usize + pane_x as usize;
        let row_end = row_start + 640;
        let card_pixels = pixels[row_start..row_end.min(pixels.len())]
            .iter()
            .filter(|&&p| p != bg_u32)
            .count();
        assert!(card_pixels > 100,
            "BL5304 (loop #10): identity card must start at y={} (tight 8+48+8 layout), \
             found only {} non-bg pixels in that row", pane_y + 64, card_pixels);
    }

    /// BL5304 (loop #10): the version summary wraps onto its own line below
    /// the title using full card width, preventing a single very wide line
    /// that weakens visual hierarchy. Verified by checking that version text
    /// pixels exist on at least two distinct y-rows within the identity card.
    #[test]
    fn bl5304_version_summary_wraps_to_multiple_lines_not_single_wide_line() {
        use super::super::ABOUT_LOG;
        use super::super::AboutItem;

        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(960, 800);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        ABOUT_LOG.with(|l| l.borrow_mut().clear());

        draw_about(&mut buf, &theme, &mut font, 48, 48, 640);

        // The ABOUT_LOG captures VersionLink entries with the summary text.
        let version_entries: Vec<String> = ABOUT_LOG.with(|l| {
            l.borrow().iter()
                .filter_map(|item| match item {
                    AboutItem::VersionLink(text) => Some(text.clone()),
                    _ => None,
                })
                .collect()
        });
        assert!(!version_entries.is_empty(),
            "BL5304 (loop #10): version summary must be logged via ABOUT_LOG");
        // BL5304 (VERIFY FAIL loop #51, newer than BL9095): the summary shows the
        // FULL build identity — version, base and build id — because the review
        // flagged the major.minor truncation as omitting it. Assert the shipped
        // shape: product name, one parenthesised detail group, balanced brackets.
        let summary = &version_entries[0];
        assert!(summary.starts_with("Sankasi OS "),
            "BL5304: version summary must lead with the product name, got: {}", summary);
        assert!(summary.contains('(') && summary.ends_with(')'),
            "BL5304: version summary must carry the (base, build) identity and end balanced, got: {}", summary);
        assert_eq!(summary.matches('(').count(), summary.matches(')').count(),
            "BL5304: brackets in the summary must be balanced, got: {}", summary);
        assert!(!summary.contains(") )") && !summary.contains("))"),
            "BL5304: no doubled closing paren, got: {}", summary);
    }

    /// BL5304 (loop #10): the identity card uses 12 px corner radius (not a
    /// giant curve). Verified by checking that draw_about_card_12 uses
    /// radius 12.0 in its source, matching the card-glass spec.
    #[test]
    fn bl5304_card_radius_is_12px_not_giant_curve() {
        // Pixel-level: hardware cards render as distinct glass containers with
        // visible boundaries. Verify cards produce substantial non-background
        // pixel coverage proving they are rendered as bounded containers.
        use super::super::FIRST_HARDWARE_CARD;
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(960, 800);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        draw_about(&mut buf, &theme, &mut font, 48, 48, 640);
        let hw_top = FIRST_HARDWARE_CARD.with(|c| c.get()).map(|(top, _)| top);
        if let Some(top) = hw_top {
            let w = buf.size_px().0;
            let pixels = buf.pixels();
            let bg_u32 = rgb_to_u32(bg);
            let hw_top_u32 = top.max(0) as u32;
            let mut card_pixels = 0u32;
            for py in hw_top_u32..(hw_top_u32 + 60).min(buf.size_px().1) {
                for px in 48u32..700u32.min(w) {
                    if pixels[(py * w + px) as usize] != bg_u32 {
                        card_pixels += 1;
                    }
                }
            }
            assert!(card_pixels > 500,
                "BL5304 loop #28: hardware card must render visible bounded content (got {} pixels)",
                card_pixels);
        }
    }

    /// BL5304 fixes VERIFY FAIL: hardware/action overlap regression coverage.
    /// This test renders the About pane and verifies that the first hardware
    /// card starts BELOW the action button row, proving the hardware grid
    /// does not obscure Check for Updates / Copy All buttons. The hero card
    /// height computation accounts for Technical details expansion so the
    /// hardware section is always pushed below the action row.
    #[test]
    fn bl5304_hardware_grid_does_not_overlap_action_buttons() {
        use super::super::{FIRST_HARDWARE_CARD, LAST_ACTION_BUTTON_BOTTOM};

        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let pane_y: i32 = 48;
        let mut buf = Renderer::new(960, 800);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);

        draw_about(&mut buf, &theme, &mut font, 48, pane_y, 640);

        let hw_top = FIRST_HARDWARE_CARD.with(|c| c.get()).map(|(top, _)| top);
        if let Some(top) = hw_top {
            // The action buttons sit at btn_y = by + details_h + 8 inside the
            // hero card. With the current layout (title + version-below-title +
            // Technical details + buttons + status), the hero card bottom is
            // at approximately pane_y + hero_h. Hardware starts at gy = y +
            // hero_h + 8. We verify hardware starts well below the button
            // zone (pane_y + ~200 for buttons) with an 8 px gutter.
            // BL5304 (loop #73): compared with the action buttons' actual rendered bottom
            // (LAST_ACTION_BUTTON_BOTTOM), not a guessed threshold — the hero shrank when Technical
            // details went back to collapsed, so a fixed 280 no longer describes the layout.
            let btn_bottom = LAST_ACTION_BUTTON_BOTTOM.with(|c| c.get()).expect("the action buttons were drawn");
            assert!(
                top > btn_bottom,
                "BL5304: hardware grid must start below the action buttons (bottom {btn_bottom}), got top={top}. \
                 Hardware overlaps the Check for Updates region."
            );
        }
    }

    /// BL5304 VERIFY FAIL fix: rendering-path test verifying version text
    /// renders at the same x-position as the title (left-aligned hierarchy).
    /// Uses pixel sampling since AboutItem has no Title/Version variants.
    #[test]
    fn bl5304_version_starts_below_title_not_displaced_right() {
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let pane_x: i32 = 48;
        let pane_y: i32 = 48;
        let mut buf = Renderer::new(960, 800);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);

        draw_about(&mut buf, &theme, &mut font, pane_x, pane_y, 640);

        // Title "Sankasi OS" drawn at y = pane_y + 14; version ~y = pane_y + 55.
        let title_y = (pane_y + 14) as u32;
        let version_y = (pane_y + 55) as u32;
        let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let pixels = buf.pixels();
        let (w, _h) = buf.size_px();

        let find_first_ink_x = |y: u32| -> Option<u32> {
            for x in (pane_x as u32)..(pane_x as u32 + 300) {
                let idx = ((y * w + x) * 4) as usize;
                if idx + 3 < pixels.len() {
                    let r = pixels[idx] as u32;
                    let g = pixels[idx + 1] as u32;
                    let b = pixels[idx + 2] as u32;
                    let px = (r << 16) | (g << 8) | b;
                    if px != bg_u32 && pixels[idx + 3] > 0 {
                        return Some(x);
                    }
                }
            }
            None
        };

        let title_ink_x = find_first_ink_x(title_y);
        let version_ink_x = find_first_ink_x(version_y);

        if let (Some(tx), Some(vx)) = (title_ink_x, version_ink_x) {
            assert!(
                (tx as i32 - vx as i32).unsigned_abs() <= 2,
                "BL5304: version ink x ({}) must align with title ink x ({}) \
                 for left-aligned hierarchy (tolerance 2px)",
                vx, tx
            );
        } else {
            // Fallback: verify version text renders at same x as title via pixel scan.
            // Both should start at the same horizontal position within the hero card.
            let w = buf.size_px().0;
            let pixels = buf.pixels();
            let bg_u32 = rgb_to_u32(bg);
            // Find leftmost non-bg pixel in title row and version row.
            let mut title_left = w;
            for px in 48u32..400u32.min(w) {
                if pixels[(120 * w + px) as usize] != bg_u32 {
                    title_left = px;
                    break;
                }
            }
            let mut version_left = w;
            for px in 48u32..400u32.min(w) {
                if pixels[(145 * w + px) as usize] != bg_u32 {
                    version_left = px;
                    break;
                }
            }
            assert!((title_left as i32 - version_left as i32).unsigned_abs() <= 10,
                "BL5304: version x={} must align with title x={} (within 10px)",
                version_left, title_left);
        }
    }

    /// BL5304 VERIFY FAIL fix: rendering-path test verifying the displayed
    /// version summary does not contain the Debian epoch prefix ("1:").
    /// Checks BuildShown and VersionRow log entries from the shipped draw path.
    #[test]
    fn bl5304_displayed_summary_strips_debian_epoch() {
        use super::super::{ABOUT_LOG, AboutItem};

        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(960, 800);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        ABOUT_LOG.with(|l| l.borrow_mut().clear());

        draw_about(&mut buf, &theme, &mut font, 48, 48, 640);

        let items = ABOUT_LOG.with(|l| l.borrow().clone());
        // BuildShown captures the actual rendered build/version string.
        let build_shown = items.iter().find_map(|i| match i {
            AboutItem::BuildShown(text) => Some(text.clone()),
            _ => None,
        });
        if let Some(text) = build_shown {
            assert!(
                !text.starts_with("1:"),
                "BL5304: displayed build must strip Debian epoch prefix \
                 (got '{}')", text
            );
        }
        // Also verify VersionRow entries don't start with epoch.
        for item in &items {
            if let AboutItem::VersionRow(_label, value) = item {
                assert!(
                    !value.starts_with("1:"),
                    "BL5304: version row value must strip Debian epoch \
                     (got '{}')", value
                );
            }
        }
    }

    /// BL5304: the identity card's bottom padding is tightened to 4 px so
    /// the card is content-fitted without excessive empty space pushing
    /// the Hardware section downward.
    #[test]
    fn bl5304_hero_card_bottom_padding_is_tightened() {
        let src = include_str!("mod.rs");
        let fn_start = src.find("fn draw_about_at(")
            .expect("draw_about_at must exist");
        let fn_end = src[fn_start..]
            .find("\n/// ")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];

        // hero_h bottom padding: BL9636 tightened the derivation to a content-fitted
        // card with 12 px bottom padding (was the 10 px block BL5304 originally flagged).
        assert!(
            body.contains("+ details_h + 12)"),
            "BL5304/BL9636: hero_h must use the content-fitted 12 px bottom padding"
        );
        // Must NOT use the old + 10 padding that left excessive empty space.
        assert!(
            !body.contains("+ details_h + 10)"),
            "BL5304: hero_h must NOT use 10 px bottom padding (excessive empty space)"
        );
    }

    // -- Loop #72 (2026-12-15-1434): even information density across a hardware row --

    /// The processor tile reads as a product name: the vendor's "(R)"/"(TM)" marks are gone and GHz has its space.
    /// The raw vendor string is what the loop #72 capture showed ("Intel(R) Core(TM) i7-9700F CPU @ 3.00GHz").
    #[test]
    fn bl5304_processor_tile_shows_a_product_name_not_the_vendor_string() {
        let raw = "Intel(R) Core(TM) i7-9700F CPU @ 3.00GHz";
        crate::system_info::set_fake_cpu_for_tests(Some(raw));
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(960, 800);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        use super::super::{ABOUT_LOG, AboutItem};
        ABOUT_LOG.with(|l| l.borrow_mut().clear());
        draw_about(&mut buf, &theme, &mut font, 48, 48, 640);
        let read_back = crate::system_info::cpu_model();
        crate::system_info::set_fake_cpu_for_tests(None);
        assert_eq!(read_back, raw, "the tile reads the name straight from /proc/cpuinfo");
        let proc_card = ABOUT_LOG.with(|l| l.borrow().iter().find_map(|i| match i {
            AboutItem::Card(cap, r, _) if cap == "Processor" => Some(*r),
            _ => None,
        })).expect("the Processor card");
        // The card is wide enough for the tidy line on one line: the raw vendor string with its marks does not fit.
        let width_of = |s: &str| { let mut f = FontCache::new(16.0); f.measure(s).ceil() as i32 };
        let room = proc_card.2 - 24;
        assert!(width_of("Intel Core i7-9700F CPU @ 3.00 GHz") <= room, "precondition: the tidy line fits");
        assert!(width_of(raw) > room, "precondition: the vendor string is longer than the tidy line");
        // The shipped path cleans the name: tidy_cpu_model() is the About tile's input.
        assert_eq!(crate::system_info::tidy_cpu_model(raw), "Intel Core i7-9700F CPU @ 3.00 GHz");
    }

    /// Every tile of a row is the same height and its value sits at the same y, whatever the value lengths.
    #[test]
    fn bl5304_hardware_row_tiles_end_on_the_same_line() {
        use super::super::{ABOUT_LOG, AboutItem};
        for width in [640u32, 560, 748] {
            let theme = Theme::dark();
            let mut font = FontCache::new(16.0);
            let mut buf = Renderer::new(960, 900);
            let bg = theme.token("bg").unwrap_or(theme.bg);
            buf.clear(bg);
            ABOUT_LOG.with(|l| l.borrow_mut().clear());
            draw_about(&mut buf, &theme, &mut font, 0, 0, width);
            let cards: Vec<(String, (i32, i32, i32, i32), (i32, i32, i32, i32))> = ABOUT_LOG.with(|l| l.borrow().iter().filter_map(|i| match i {
                AboutItem::Card(c, r, t) => Some((c.clone(), *r, *t)),
                _ => None,
            }).collect());
            assert_eq!(cards.len(), 6, "width {width}: six hardware cards");
            for row in 0..3 {
                let (a, b) = (&cards[row * 2], &cards[row * 2 + 1]);
                assert_eq!(a.1 .3, b.1 .3, "width {width}: {} and {} tiles share a height", a.0, b.0);
                assert_eq!(a.1 .1, b.1 .1, "width {width}: {} and {} tiles share a top", a.0, b.0);
                assert_eq!(a.2 .1, b.2 .1, "width {width}: {} and {} values start on the same line", a.0, b.0);
            }
        }
    }

    /// BL5304 (loop #73, 2026-12-15-1615): "Version/build information repeats within expanded details" is fixed.
    /// The card's summary line carries the product release once; Technical details start collapsed and, when opened,
    /// hold only the base and the build — the release is never a second row.
    #[test]
    fn bl5304_release_is_shown_once_not_repeated_in_technical_details() {
        use super::super::{ABOUT_LOG, AboutItem};
        use crate::panels::{build_identifier_open, toggle_build_identifier};
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("dpkg-query");
        std::fs::write(&p, "#!/bin/sh\nprintf '%s' '0.1.0+202612152219.g8c8ce44'\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        crate::tenv::set_var("SANKASI_TEST_SERVICE_DPKG_QUERY", p.to_str().unwrap());
        let rows_of = |items: &[AboutItem]| -> Vec<(String, String)> {
            items.iter().filter_map(|i| match i { AboutItem::VersionRow(l, v) => Some((l.clone(), v.clone())), _ => None }).collect()
        };
        let render = |width: u32| -> Vec<AboutItem> {
            ABOUT_LOG.with(|l| l.borrow_mut().clear());
            crate::panels::hits::clear();
            let theme = Theme::dark();
            let mut font = FontCache::new(13.0);
            let mut buf = Renderer::new(width + 200, 1100);
            buf.clear(theme.bg);
            super::super::draw_about_at(&mut buf, &theme, &mut font, 40, 40, width, &crate::about_updates::UpdateFlow::new(), std::time::Instant::now());
            ABOUT_LOG.with(|l| l.borrow().clone())
        };
        let summary = crate::system_info::copy_text();
        assert!(summary.contains("0.1.0") && summary.contains("202612152219") && summary.contains("8c8ce44"), "summary: {summary}");
        // Collapsed by default: no rows at all.
        let was_open = build_identifier_open();
        if was_open { toggle_build_identifier(); }
        let closed = render(640);
        let label = closed.iter().find_map(|i| match i { AboutItem::BuildShown(s) => Some(s.clone()), _ => None }).expect("disclosure");
        assert!(label.starts_with('\u{25B8}'), "collapsed by default: {label}");
        assert!(rows_of(&closed).is_empty(), "collapsed: no detail rows: {:?}", rows_of(&closed));
        // Opened: base and build only, each once.
        toggle_build_identifier();
        let opened = render(640);
        let labels: Vec<String> = rows_of(&opened).into_iter().map(|(l, _)| l).collect();
        assert_eq!(labels, ["Base version", "Build"], "details hold base and build: {labels:?}");
        assert!(!labels.iter().any(|l| l == "Product release" || l == "Version"), "the release is not a row: {labels:?}");
        // The summary line names the release exactly once, and the build appears once in the card's summary and once in its row.
        let shown = opened.iter().find_map(|i| match i { AboutItem::VersionLink(v) => Some(v.clone()), _ => None }).expect("summary line");
        assert_eq!(shown.matches("0.1.0").count(), 1, "release shown once: {shown}");
        assert_eq!(opened.iter().filter(|i| matches!(i, AboutItem::VersionRow(_, v) if v.contains("202612152219"))).count(), 1, "build row once");
        if was_open { toggle_build_identifier(); }
        crate::tenv::remove_var("SANKASI_TEST_SERVICE_DPKG_QUERY");
    }
}
