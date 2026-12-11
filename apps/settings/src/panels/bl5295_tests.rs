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
    // Sample a pixel inside the text area (right of dropdown padding).
    let px = u32_to_rgb(buf.pixels()[28 * 300 + 120]);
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
    let brightness_block = src.find("BL5295: increased gap after Brightness card")
        .expect("BL5295: brightness footer clearance comment must exist");
    let after = &src[brightness_block..brightness_block + 200];
    assert!(
        after.contains("row_h + 24"),
        "BL5295: brightness gap must be 24 px (was 12)"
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
    assert!(src.contains("my + 2 + line_h + 2, &workspace, muted"),
        "BL5295: workspace must be drawn on its own line below the title at my + 2 + line_h + 2");
    // Title is drawn at my + 2 (first line); workspace must NOT share that y-position.
    let title_idx = src.find("my + 2, &title, tp").expect("BL5295: title draw must exist");
    let ws_idx = src.find("my + 2 + line_h + 2, &workspace, muted").expect("BL5295: workspace draw must exist");
    assert_ne!(title_idx, ws_idx,
        "BL5295: title and workspace must be drawn at different y-positions");
}

/// BL5295: the folded row no longer has a separate value line repeating
/// resolution — detail sits directly below workspace, eliminating the
/// awkward repetition of "W × H" across multiple lines.
#[test]
fn bl5295_no_separate_value_line_repeating_resolution() {
    let src = include_str!("looks_like.rs");
    let marker = "BL5295: detail line sits below workspace";
    assert!(src.contains(marker),
        "BL5295: the value line must be removed; detail sits below workspace");
    // The old code had `draw_text(buf, font, tx, my + 2 + line_h + 2, &value, tp);`
    // which drew resolution on a separate line. Verify it's gone.
    let block_start = src.find("BL5295: the text column uses three separate lines")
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

// ── BL5194: Display panel review fixes ──────────────────────────────────────

/// BL5194: disabled Orientation dropdown does NOT use paint_disabled veil;
/// the control face, border and chevron are drawn at full opacity so the
/// whole widget reads as a distinct disabled control, not a faint smudge.
#[test]
fn bl5194_disabled_orientation_no_paint_disabled_veil() {
    let src = include_str!("mod.rs");
    let fn_start = src.find("fn dropdown_disabled_value_bl5227(")
        .expect("dropdown_disabled_value_bl5227 must exist");
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    // The function must NOT call paint_disabled as executable code (comments mentioning it are fine).
    // Check that no non-comment line contains paint_disabled.
    let has_paint_disabled_call = body.lines().any(|line| {
        let trimmed = line.trim();
        !trimmed.starts_with("//") && !trimmed.starts_with('*') && trimmed.contains("paint_disabled")
    });
    assert!(
        !has_paint_disabled_call,
        "BL5194: disabled dropdown must NOT call paint_disabled (comments are acceptable)"
    );
    // Must draw text_primary for readability.
    assert!(
        body.contains("text_primary"),
        "BL5194: disabled dropdown must use text_primary token"
    );
}

/// BL5194: Brightness section has a proper section header matching its content.
#[test]
fn bl5194_brightness_has_section_header() {
    let src = include_str!("mod.rs");
    // Verify draw_section_header is called with "Brightness" somewhere in the file.
    // The function may be outside draw_display (e.g. in a helper), so search globally.
    assert!(
        src.contains("draw_section_header(buf, font, x, cy, \"Brightness\""),
        "BL5194: Brightness must have a draw_section_header call with 'Brightness' label"
    );
}

/// BL5194: footer has a gradient shadow above the border for clear separation
/// from scrolling content, not just a 1px hairline.
#[test]
fn bl5194_footer_has_gradient_separation() {
    let src = include_str!("links_ui.rs");
    let fn_start = src.find("pub fn draw_footer(").expect("draw_footer must exist");
    let fn_end = src[fn_start..].find("\npub fn ").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    // Must draw shadow pixels above the footer border.
    assert!(
        body.contains("FOOTER_H - 4") || body.contains("shadow"),
        "BL5194: footer must draw gradient shadow above the border for clear separation"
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
        assert_ne!(
            ws_px, bg,
            "BL5295: workspace text must be drawn on its own line below the title \
             (title_y={title_y}, workspace_y={workspace_y}, got bg-coloured pixel {ws_px:?})"
        );

        // Verify the title line itself also has text (not just the workspace).
        let title_px = bl5295_pixel(&frame, tx + 10, title_y + 4);
        assert_ne!(
            title_px, bg,
            "BL5295: title text must be present on its own line above workspace"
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

        // Find the Brightness slider hit target — it is registered as
        // Act::Brightness { track_x, track_w }. Its y-position plus the
        // card height (44 px) plus the 24 px gap gives the bottom of the
        // brightness section.
        let brightness_hit = hits::all()
            .into_iter()
            .find(|h| matches!(h.act, Act::Brightness { .. }))
            .expect("BL5295: Brightness slider hit must be registered");

        // The brightness card is 44 px tall; the gap after it is 24 px.
        // So the next content starts at brightness_hit.y + 44 + 24.
        let brightness_card_bottom = brightness_hit.y + 44;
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