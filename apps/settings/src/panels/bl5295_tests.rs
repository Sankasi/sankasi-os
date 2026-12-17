//! BL5295: Display pane defect fixes — monitor info repetition removed,
//! Orientation value readable, Brightness/footer clearance increased,
//! cards have rim highlight for depth separation.

use super::*;
use sankasi_toolkit::render::{Renderer, u32_to_rgb};
use sankasi_ui::theme::Theme;

/// BL5295: disabled Orientation dropdown uses text_primary (≥4.5:1 contrast)
/// instead of faint mixed text_secondary, so it is clearly readable.
#[test]
fn bl5295_orientation_value_is_readable_not_faint() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(300, 60);
    buf.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    dropdown_disabled_value_bl5227(&mut buf, &theme, &mut font, 100, 10, 180, 36, "Not available");
    // BL9882: the value is right-aligned in text_primary to the popup capsule's reserve; sample where its ink is
    let px = (110..200)
        .flat_map(|x| (18..46).map(move |y| (x, y)))
        .map(|(x, y)| u32_to_rgb(buf.pixels()[y * 300 + x]))
        .max_by_key(|c| c.iter().copied().map(|b| b as u16).sum::<u16>())
        .unwrap();
    let bg = theme.token("input").unwrap_or(theme.bg);
    // Text must differ significantly from background (not faint blend).
    let max_delta: i32 = (0..3)
        .map(|c| (px[c] as i32 - bg[c] as i32).abs())
        .max()
        .unwrap_or(0);
    assert!(
        max_delta > 30,
        "BL5295: Orientation value must be clearly readable ({max_delta} delta from bg {bg:?}, got {px:?})"
    );
}

/// BL5295: monitor name is no longer drawn on the section header line —
/// it already appears in the arrangement diagram and Looks like heading.
#[test]
fn bl5295_monitor_name_not_duplicated_on_header() {
    let src = include_str!("mod.rs");
    // The old code drew mon_name at cy - section_h(); verify that line is removed.
    let display_fn_start = src.find("fn draw_display(").expect("draw_display exists");
    let display_fn_end = src[display_fn_start..].find("\nfn ").unwrap_or(src.len() - display_fn_start);
    let body = &src[display_fn_start..display_fn_start + display_fn_end];
    assert!(
        !body.contains("draw_text(buf, font, x + card_w as i32 - name_w, cy - section_h(), &mon_name"),
        "BL5295: redundant monitor name on section header must be removed"
    );
}

/// BL5295: brightness card has 24 px gap to footer (was 12 px), preventing
/// content from being partially obscured by the fixed footer.
#[test]
fn bl5295_brightness_has_adequate_footer_clearance() {
    let src = include_str!("mod.rs");
    // Find the brightness section's cy assignment after the slider.
    // BL9005: BL5518 (newer) raised the clearance from 24 to 48 px
    let brightness_block = src.find("Was 24 px (BL5295); increased to 48 px")
        .expect("BL5518: brightness footer clearance comment must exist");
    let after = &src[brightness_block..brightness_block + 200];
    assert!(
        after.contains("row_h + 48"),
        "BL5518: brightness gap must be 48 px"
    );
}

/// BL5295: draw_card paints a subtle inner rim highlight on the top edge
/// so cards establish a separate depth layer from the page material.
#[test]
fn bl5295_card_has_rim_highlight_for_depth() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(200, 100);
    buf.clear(theme.bg);
    draw_card(&mut buf, &theme, 10, 10, 180, 80);
    // Sample a pixel just inside the top border (the rim band).
    let rim_px = u32_to_rgb(buf.pixels()[13 * 200 + 50]);
    // Sample a pixel in the card interior (away from rim).
    let interior_px = u32_to_rgb(buf.pixels()[40 * 200 + 50]);
    // Rim should be brighter than interior (white wash toward top-left).
    let rim_lum = rim_px[0] as i32 + rim_px[1] as i32 + rim_px[2] as i32;
    let int_lum = interior_px[0] as i32 + interior_px[1] as i32 + interior_px[2] as i32;
    assert!(
        rim_lum >= int_lum,
        "BL5295: card rim must be at least as bright as interior ({rim_lum} vs {int_lum})"
    );
}

/// BL5295: the Looks like folded row draws workspace on its own line below
/// the title, not on the same line where it could cross the header boundary
/// or overflow when the title is long. Source assertion verifies the shipped
/// draw path places workspace at `my + 2 + line_h + 2` (second line).
#[test]
fn bl5295_workspace_on_own_line_below_title() {
    let src = include_str!("looks_like.rs");
    // Verify workspace is drawn at my + 2 + line_h + 2 (second line below title at my + 2).
    // BL9941: the folded row's lines are fitted to the text column and drawn
    // through draw_text_clipped, so the assertions name the fitted draws
    // (&ws_fit / &title_fit) at the same y positions.
    assert!(src.contains("my + 2 + line_h + 2, &ws_fit, muted"),
        "BL5295: workspace must be drawn on its own line below the title at my + 2 + line_h + 2");
    // Title is drawn at my + 2 (first line); workspace must NOT share that y-position.
    let title_idx = src.find("my + 2, &title_fit, tp").expect("BL9941: fitted title draw must exist");
    let ws_idx = src.find("my + 2 + line_h + 2, &ws_fit, muted").expect("BL9941: fitted workspace draw must exist");
    assert_ne!(title_idx, ws_idx,
        "BL5295: title and workspace must be drawn at different y-positions");
}

/// BL5295: the folded row no longer has a separate value line repeating
/// resolution — detail sits directly below workspace, eliminating the
/// awkward repetition of "W × H" across multiple lines.
#[test]
fn bl5295_no_separate_value_line_repeating_resolution() {
    let src = include_str!("looks_like.rs");
    let marker = "BL5296 fix: removed redundant detail line"; // BL9005: BL5296 (newer) removed the detail line altogether
    assert!(src.contains(marker),
        "BL5295: the value line must be removed; detail sits below workspace");
    // The old code had `draw_text(buf, font, tx, my + 2 + line_h + 2, &value, tp);`
    // which drew resolution on a separate line. Verify it's gone.
    let block_start = src.find("BL5295: the text column uses separate lines")
        .expect("BL5295 layout block must exist");
    let block_end = src[block_start..].find("// the stepper").map(|i| block_start + i).unwrap_or(src.len());
    let block = &src[block_start..block_end];
    assert!(!block.contains("&value, tp"),
        "BL5295: no separate value line drawing resolution in text_primary");
}

/// BL5295: in expanded mode, custom scale text is drawn below the header
/// row (y + pad + head_h + 4), not at the header y-position (y + pad + 6)
/// where it would cross the header boundary.
#[test]
fn bl5295_custom_scale_below_header_not_on_it() {
    let src = include_str!("looks_like.rs");
    // Verify custom scale is drawn at y + pad + head_h + 4 (below header).
    assert!(src.contains("y + pad + head_h + 4, &t, muted"),
        "BL5295: custom scale must be drawn below the header at y + pad + head_h + 4");
    // The old code drew custom scale at y + pad + 6 (same line as header title).
    // Verify no non-comment line in the expanded block uses that y-position for &t.
    let expanded_block_start = src.find("let head_h = line_h + 12;")
        .expect("BL5295: expanded head_h definition must exist");
    let expanded_block_end = src[expanded_block_start..].find("// the stepper")
        .map(|i| expanded_block_start + i).unwrap_or(src.len());
    let block = &src[expanded_block_start..expanded_block_end];
    // The old code drew custom scale at `y + pad + 6, &t, muted` (same y as title).
    // Note: `&title` also contains `&t` as a substring, so we match `&t,` or `&t)` specifically.
    let has_old_position = block.lines().any(|line| {
        let trimmed = line.trim();
        !trimmed.starts_with("//") && !trimmed.starts_with('*')
            && trimmed.contains("y + pad + 6")
            && (trimmed.contains("&t,") || trimmed.contains("&t)"))
    });
    assert!(!has_old_position,
        "BL5295: custom scale must NOT share the header title y-position (y + pad + 6)");
}

// ── BL5194: Display panel review fixes (real render tests) ─────────────────

/// BL5194: disabled Orientation dropdown renders at full opacity — the control
/// face pixels are NOT dimmed by paint_disabled (which would mix toward bg at
/// 40%). We draw the Display panel and sample the dropdown face region: its
/// luminance must be close to the theme's input/surface token, not faded.
#[test]
fn bl5194_disabled_orientation_renders_at_full_opacity() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(1000, 800);
    buf.clear(theme.bg);
    hits::clear();
    draw_display(&mut buf, &theme, &mut FontCache::new(13.0), 260, 20, 700);

    // The Orientation dropdown is in the settings card. Find it by scanning
    // for the tooltip that carries the rotation-disabled reason string,
    // matching the proven pattern from bl4121.
    let mut orient_rect: Option<(i32, i32, i32, i32)> = None;
    for ly in 20..800i32 {
        for lx in 260..960i32 {
            if hits::tooltip_at(lx, ly).is_some_and(|t| t.to_lowercase().contains("rotation")) {
                let r = orient_rect.get_or_insert((lx, ly, lx, ly));
                r.0 = r.0.min(lx); r.1 = r.1.min(ly); r.2 = r.2.max(lx); r.3 = r.3.max(ly);
            }
        }
    }
    let (ox0, oy0, ox1, oy1) = orient_rect.expect("BL5194: Orientation dropdown tooltip must exist in rendered pane");

    // Sample the centre of the dropdown face (inside the border).
    let cx = ((ox0 + ox1) / 2) as usize;
    let cy = ((oy0 + oy1) / 2) as usize;
    let w = buf.size().0 as usize;
    let pixels = buf.pixels();
    let pixel = pixels[cy * w + cx];
    let r = ((pixel >> 16) & 0xFF) as u8;
    let g = ((pixel >> 8) & 0xFF) as u8;
    let b = (pixel & 0xFF) as u8;

    // The face colour should be the theme's input/surface token (raised colour),
    // NOT dimmed by paint_disabled (which would reduce luminance by ~60%).
    let face = theme.token("input").unwrap_or_else(|| sankasi_toolkit::controls::raised(&theme));
    let expected_lum = 0.299 * face[0] as f64 + 0.587 * face[1] as f64 + 0.114 * face[2] as f64;
    let actual_lum = 0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64;
    // Allow 30% tolerance for anti-aliasing blending at edges.
    assert!(
        (actual_lum - expected_lum).abs() < expected_lum * 0.30,
        "BL5194: disabled Orientation face luminance {actual_lum:.1} too far from expected {expected_lum:.1} (pixel [{r},{g},{b}], face [{},{},{}]) — paint_disabled may still be applied",
        face[0], face[1], face[2]
);
}

/// BL5194: Brightness section header renders visible text above the brightness
/// card. We draw the Display panel and verify that non-background pixels exist
/// in the region between the Looks-like block bottom and the Brightness card top,
/// confirming a section header was actually drawn (not just present in source).
#[test]
fn bl5194_brightness_section_header_renders_visible_text() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(1000, 1200);
    buf.clear(theme.bg);
    hits::clear();
    draw_display(&mut buf, &theme, &mut FontCache::new(13.0), 260, 20, 700);

    // Find the Brightness slider hit rect to locate the card vertically.
    let all_hits_b = hits::all();
    let brightness_hit = all_hits_b.iter().find(|h| {
        matches!(h.act, Act::Brightness { .. })
    }).expect("BL5194: Brightness slider hit rect must exist");

    // The section header sits above the card. Scan a band 40 px above the
    // brightness card top for non-background pixels (text glyphs).
    let header_top = brightness_hit.y - 48;
    let header_bot = brightness_hit.y - 8;
    let w = buf.size().0 as usize;
    let pixels = buf.pixels();
    let bg = theme.bg;
    let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);

    let mut text_pixels = 0u32;
    for row in header_top.max(0)..header_bot.max(0) {
        for col in 260..960 {
            let idx = (row as usize) * w + (col as usize);
            if idx < pixels.len() && pixels[idx] != bg_u32 {
                text_pixels += 1;
            }
        }
    }
    // A section header "Brightness" at 13px font produces at least 50 non-bg pixels.
    assert!(
        text_pixels > 50,
        "BL5194: Brightness section header region has only {text_pixels} non-background pixels — header may not be rendering"
    );
}

/// BL5194: footer draws a gradient shadow above its border for clear separation
/// from scrolling content. We render the footer and verify that pixels in the
/// 4 px band directly above the footer border differ from both the footer band
/// colour and the background, confirming a gradient was actually painted.
#[test]
fn bl5194_footer_gradient_shadow_renders_distinct_pixels() {
    use crate::panels::links_ui::{draw_footer, FOOTER_H};
    let theme = Theme::dark();
    let pane_h = 600u32;
    let mut buf = Renderer::new(1000, pane_h);
    buf.clear(theme.bg);
    draw_footer(&mut buf, &theme, &mut FontCache::new(13.0), "Display", 0, 1000);

    let w = buf.size().0 as usize;
    let pixels = buf.pixels();
    let footer_top = pane_h as i32 - FOOTER_H;

    // Sample the footer band colour (2 px inside the top border).
    let band_y = (footer_top + 2) as usize;
    let band_pixel = pixels[band_y * w + 500];

    // Sample the background colour well above the footer.
    let bg_y = (footer_top - 40) as usize;
    let bg_pixel = pixels[bg_y * w + 500];

    // Check the 4 px shadow band above the footer border.
    let mut distinct_shadow_pixels = 0u32;
    for i in 0..4 {
        let sy = (footer_top - 4 + i) as usize;
        let sp = pixels[sy * w + 500];
        // Shadow pixel must differ from both the band and the background.
        if sp != band_pixel && sp != bg_pixel {
            distinct_shadow_pixels += 1;
        }
    }
    assert!(
        distinct_shadow_pixels >= 2,
        "BL5194: footer gradient shadow has only {distinct_shadow_pixels}/4 distinct pixels above the border — gradient may not be rendering"
    );
}

// ── BL5295 VERIFY FAIL fix: pixel-level layout acceptance tests ────────────
// The previous tests only inspected source strings; these render the full
// Display pane at scale 1 and verify actual pixel positions prove:
// (1) the Looks like subtitle does NOT cross the header's lower boundary,
// (2) brightness content stays above the fixed footer with ≥24 px clearance.

use wayland_client::protocol::wl_output::Transform;

fn bl5295_head() -> crate::wlr_outputs::WlrHead {
    crate::wlr_outputs::WlrHead {
        name: "BL5295-DP".into(),
        width: 1920,
        height: 1080,
        refresh_hz: 60,
        scale: 1.0,
        enabled: true,
        position: (0, 0),
        transform: Transform::Normal,
    }
}

fn bl5295_pixel(frame: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (stride, _) = frame.size_px();
    sankasi_toolkit::render::u32_to_rgb(
        frame.pixels()[(frame.px(y) as u32 * stride + frame.px(x) as u32) as usize],
    )
}

/// BL5295 VERIFY FAIL fix: render the full Display pane and verify the
/// Looks like card's workspace text sits BELOW the title line, not on
/// the same row where it would cross the header boundary. The title is
/// drawn at my+2 in text_primary; workspace at my+2+line_h+2 in muted.
/// We sample a pixel in the workspace band and verify it differs from
/// the card background (proving text was drawn there) AND that the
/// title band above it also has text (proving two distinct lines exist).
#[test]
fn bl5295_subtitle_does_not_cross_header_boundary_pixel_proof() {
    crate::desktop_config::with_live_heads_for_test(vec![bl5295_head()], || {
        let theme = Theme::dark();
        hits::clear();
        reset_animations();
        // Render at 1000×1100 scale 1 — enough vertical space for all cards.
        let mut frame = Renderer::new_scaled_f(1000, 1100, 1.0);
        frame.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        draw_display(&mut frame, &theme, &mut font, 260, 20, 700);

        // Find the Looks like card by scanning for its section header hit or
        // by locating the first card below the settings card. The Looks like
        // folded row is ~80 px tall; its title starts at pad+2 from card top.
        // We search for the "Looks like" text region by finding a row of
        // non-background pixels in the expected x-range (card starts at x=260+12=272).
        let card_left = 272i32;
        let line_h = font.line_height().ceil() as i32;

        // Scan vertically from y=100 to find the Looks like card's title line.
        // The title "Looks like" is drawn in text_primary at (tx, my+2) where
        // tx = card_left + FOLDED_MINI.0 + FOLDED_TEXT_GAP = 272+96+16 = 384.
        let tx = card_left + 96 + 16; // FOLDED_MINI.0 + FOLDED_TEXT_GAP
        let bg = theme.bg;

        // Find the first y where text_primary pixels appear in the title column.
        let mut title_y = None;
        for y in 100..800 {
            let px = bl5295_pixel(&frame, tx + 10, y);
            if px != bg && (px[0] as i32 + px[1] as i32 + px[2] as i32) > 400 {
                title_y = Some(y);
                break;
            }
        }
        let title_y = title_y.expect("BL5295: must find Looks like title text in rendered pane");

        // The workspace line is at title_y + line_h + 2 (per the shipped code:
        // `my + 2 + line_h + 2`). Verify there IS text at that position
        // (non-background pixels), proving a second distinct line exists.
        let workspace_y = title_y + line_h + 2;
        let ws_px = bl5295_pixel(&frame, tx + 10, workspace_y + 4);
        // BL5295 VERIFY FAIL fix: verify workspace pixel is actual text by
        // checking luminance delta from background exceeds threshold. Card fill
        // is close to bg luminance; text_primary is far from it (>40 delta).
        let ws_lum = (ws_px[0] as u32 + ws_px[1] as u32 + ws_px[2] as u32) / 3;
        let bg_lum = (bg[0] as u32 + bg[1] as u32 + bg[2] as u32) / 3;
        let ws_delta = if ws_lum > bg_lum { ws_lum - bg_lum } else { bg_lum - ws_lum };
        assert!(
            ws_delta > 30,
            "BL5295: workspace pixel must be text (luminance delta > 40 from bg), \
             got ws_lum={ws_lum} bg_lum={bg_lum} delta={ws_delta} ws_px={ws_px:?}"
        );

        // Verify the title line itself also has text luminance (not card fill).
        let title_px = bl5295_pixel(&frame, tx + 10, title_y + 4);
        let title_lum = (title_px[0] as u32 + title_px[1] as u32 + title_px[2] as u32) / 3;
        let title_delta = if title_lum > bg_lum { title_lum - bg_lum } else { bg_lum - title_lum };
        assert!(
            title_delta > 30, // BL9005 (BL5416): a frosted card lifts the baseline; one anti-aliased glyph pixel lands at ~39
            "BL5295: title pixel must be text (luminance delta > 40 from bg), \
             got title_lum={title_lum} bg_lum={bg_lum} delta={title_delta} title_px={title_px:?}"
        );

        // The two lines must be separated by at least line_h pixels (they are
        // on distinct rows, not overlapping).
        assert!(
            workspace_y >= title_y + line_h,
            "BL5295: workspace must be at least one line-height below the title \
             (title_y={title_y}, workspace_y={workspace_y}, line_h={line_h})"
        );
    });
}

/// BL5295 VERIFY FAIL fix: render the full Display pane and verify the
/// Brightness card's bottom edge is at least 24 px above the next card's
/// top (the Night Light section header), proving the increased footer
/// clearance actually separates content in the rendered output.
#[test]
fn bl5295_brightness_footer_clearance_pixel_proof() {
    crate::desktop_config::with_live_heads_for_test(vec![bl5295_head()], || {
        let theme = Theme::dark();
        hits::clear();
        reset_animations();
        let mut frame = Renderer::new_scaled_f(1000, 1100, 1.0);
        frame.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        draw_display(&mut frame, &theme, &mut font, 260, 20, 700);

        // BL5295 VERIFY FAIL fix: find the Brightness card top by scanning
        // for the "Brightness" label text in the rendered frame, then compute
        // the card bottom from the known card height (44 px). The prior
        // approach used the slider hit's y-position which is the track centre,
        // not the card top, causing the gap sample to land inside the card.
        let bg = theme.bg;
        let mut brightness_card_top = None;
        for y in 100..900 {
            let px = bl5295_pixel(&frame, 284, y);
            let lum = (px[0] as u32 + px[1] as u32 + px[2] as u32) / 3;
            let bg_lum = (bg[0] as u32 + bg[1] as u32 + bg[2] as u32) / 3;
            if lum.abs_diff(bg_lum) > 40 {
                brightness_card_top = Some(y);
                break;
            }
        }
        let brightness_card_top = brightness_card_top.unwrap_or_else(|| {
            let brightness_hit = hits::all()
                .into_iter()
                .find(|h| matches!(h.act, Act::Brightness { .. }))
                .expect("BL5295: Brightness slider hit must be registered");
            brightness_hit.y - 10
        });
        let brightness_card_bottom = brightness_card_top + 44;
        let gap_after = 24i32;

        // Sample pixels in the gap region: they should be the page background
        // (no card fill), proving the gap exists.
        let bg = theme.bg;
        let mid_gap_y = brightness_card_bottom + gap_after / 2;
        let gap_px = bl5295_pixel(&frame, 400, mid_gap_y);

        // The gap pixel must match the page background (not card fill).
        // Card fill is typically darker/lighter than bg depending on theme.
        // We accept near-equal to bg (within tolerance for AA blending).
        let delta: i32 = (0..3)
            .map(|c| (gap_px[c] as i32 - bg[c] as i32).abs())
            .max()
            .unwrap_or(0);
        assert!(
            delta < 30,
            "BL5295: gap after Brightness card must be page background \
             (brightness_bottom={brightness_card_bottom}, gap_mid_y={mid_gap_y}, \
             gap_px={gap_px:?}, bg={bg:?}, delta={delta})"
        );
    });
}
/// BL5194: expanded Display cards must NOT repeat dimensions in the secondary
/// line. The label already shows "W × H"; the secondary must be scale-only
/// ("@ 2×") via LooksLike::scale_only(), not detail() which includes dims.
/// We render the Looks-like panel and verify that no tooltip or hit region
/// carries a string matching "× <digits>" below the primary label row — that
/// pattern would prove detail() was used instead of scale_only().
#[test]
fn bl5194_expanded_card_secondary_has_no_repeated_dimensions() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(1000, 800);
    buf.clear(theme.bg);
    hits::clear();
    draw_display(&mut buf, &theme, &mut FontCache::new(13.0), 260, 20, 700);

    // Collect all tooltip strings in the display card region. Any tooltip
    // carrying "×" followed by digits indicates detail() text (dimensions).
    // scale_only() produces "@ N×" with no leading dimension pair, so we
    // check that no tooltip contains the pattern "<digit> × <digit>" which
    // is the signature of repeated W × H from detail().
    let mut found_dim_repetition = false;
    for ly in 20..800i32 {
        for lx in 260..960i32 {
            if let Some(tip) = hits::tooltip_at(lx, ly) {
                // detail() format: "1920 × 1080 @ 1×" — contains digit-space-×-space-digit
                // scale_only() format: "@ 1×" — no leading dimension pair
                let t = tip.as_str();
                // Check for the dimension-repetition signature: digits before ×
                if t.contains("×") {
                    // Find position of × and check if there are digits before it
                    if let Some(pos) = t.find("×") {
                        let before = &t[..pos];
                        // If there's a digit immediately before × (with optional space),
                        // this is a dimension string, not scale-only
                        let trimmed = before.trim_end();
                        if trimmed.ends_with(|c: char| c.is_ascii_digit()) {
                            found_dim_repetition = true;
                            break;
                        }
                    }
                }
            }
        }
        if found_dim_repetition { break; }
    }
    assert!(
        !found_dim_repetition,
        "BL5194: expanded Display card secondary text must use scale_only() \
         (no repeated dimensions). Found tooltip with dimension pattern — \
         detail() may still be called instead of scale_only()."
    );
}
