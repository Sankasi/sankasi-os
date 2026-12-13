//! BL5085 (loop22/settings-footer-clearance, P0): the Settings host guarantees clearance above
//! the fixed Reset footer on every page and draws the content plane as its own glass layer.
//! (a) the shipped scroll clamp reserves a bottom inset of footer height + 16 px on every page
//! with a footer (footer + 16), so the last control never scrolls under the band; measured by
//! rendering every tour page at end-of-scroll and checking the lowest drawn ink sits at or above
//! the band's top - 16. (b) on a glass pass the content plane carries the shared
//! window_focus::BACKING_CONTENT backing (a real translucent layer, weaker than the sidebar's,
//! stronger than none) so the page is no longer a matte fill between sidebar and grouped cards.

/// Every tour page's last control clears the footer band by 16 px at end-of-scroll.
#[test]
fn bl5085_every_page_ends_16px_above_the_footer_band_at_end_of_scroll() {
    use sankasi_toolkit::icons::IconCache;
    use sankasi_toolkit::render::{Renderer, u32_to_rgb};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let mut theme = Theme::dark();
    theme.reduce_motion = true; // layout rule under test, not motion (bl5035)
    let (w, h) = (900i32, 508i32);
    let side = crate::layout::sidebar_w() as i32;
    let content_x0 = side + 32;
    let content_x1 = content_x0 + (w - side - 64).min(crate::search_view::MAX_CONTENT_W as i32);
    let k = 2usize;
    let mut worst: Vec<String> = vec![];
    let labels: Vec<&str> = crate::state::PANELS.iter().map(|p| p.label()).collect();
    for label in labels {
        if crate::panels::is_restricted_pane(crate::state::PANELS[pane_of(label)]) { continue; }
        let mut state = crate::SettingsState::new();
        state.set_active_panel(pane_of(label));
        let (mut font, mut icons) = (FontCache::new(13.0), IconCache::new());
        let mut fm = crate::FocusManager::new();
        let mut buf = Renderer::new_scaled_f(w as u32, h as u32, 2.0);
        crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        // Scroll+draw until the offset sits at the shipped clamp (the event loop does the same).
        for _ in 0..40 {
            state.scroll_by(1_000_000);
            crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            if state.scroll_offset() == state.max_scroll() { break; }
        }
        let footer = if crate::pane_reset::has_reset(label) { crate::panels::links_ui::FOOTER_H } else { 0 };
        // The inset BL5085 guarantees: the footer band's height plus a 16 px gap above it.
        let gap_needed = if footer > 0 { 16 } else { 0 };
        let band_top = h - footer;
        let (bw, _) = buf.size_px();
        let px = |x: usize, y: usize| u32_to_rgb(buf.pixels()[y * bw as usize + x]);
        let gutter = |y: usize| px((side as usize + 8) * k, y);
        let ink = |y: usize| (content_x0 as usize * k..content_x1 as usize * k).step_by(2).any(|x| {
            let (p, g) = (px(x, y), gutter(y));
            (0..3).map(|c| (p[c] as i32 - g[c] as i32).abs()).sum::<i32>() > 24
        });
        // lowest drawn content ink, measured above the footer band itself (the band is chrome)
        let last = (0..band_top as usize * k - 2).rev().find(|&y| ink(y)).map(|y| (y + 1) as f32 / k as f32).unwrap_or(0.0);
        let clear = band_top as f32 - last;
        if clear < gap_needed as f32 - 0.5 {
            worst.push(format!("{label}: {clear:.1} px above the band, needs {gap_needed}"));
        }
    }
    assert!(worst.is_empty(), "BL5085: pages whose last control is not footer+16 clear at end-of-scroll: {worst:?}");
}

fn pane_of(label: &str) -> usize {
    crate::state::PANELS.iter().position(|p| p.label() == label).unwrap_or_else(|| panic!("no pane {label}"))
}

/// BL5113 (loop24/settings-footer-still-occludes, P0): glass review 2026-12-09-1901 found
/// the fixed Settings footer covering content on Displays scale/workspace, Sound input volume,
/// and Appearance Fonts at the 960x540 review viewport. Root cause was draw_appearance missing
/// a note_bottom call after the APP THEME card, so content_bottom() didn't account for it and
/// the scroll clamp let content slide under the footer. This test pins the fix at the exact
/// review viewport size for every page with a Reset footer band.
#[test]
fn bl5113_footer_clears_at_review_viewport_960x540() {
    use sankasi_toolkit::icons::IconCache;
    use sankasi_toolkit::render::{Renderer, u32_to_rgb};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    // Review viewport from glass review 2026-12-09-1901.
    let (w, h) = (960i32, 540i32);
    let side = crate::layout::sidebar_w() as i32;
    let content_x0 = side + 32;
    let content_x1 = content_x0 + (w - side - 64).min(crate::search_view::MAX_CONTENT_W as i32);
    let k = 2usize;
    let mut worst: Vec<String> = vec![];
    let labels: Vec<&str> = crate::state::PANELS.iter().map(|p| p.label()).collect();
    for label in labels {
        if crate::panels::is_restricted_pane(crate::state::PANELS[pane_of(label)]) { continue; }
        let mut state = crate::SettingsState::new();
        state.set_active_panel(pane_of(label));
        let (mut font, mut icons) = (FontCache::new(13.0), IconCache::new());
        let mut fm = crate::FocusManager::new();
        let mut buf = Renderer::new_scaled_f(w as u32, h as u32, 2.0);
        crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        // Scroll to end until the offset sits at the shipped clamp.
        for _ in 0..40 {
            state.scroll_by(1_000_000);
            crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            if state.scroll_offset() == state.max_scroll() { break; }
        }
        let footer = if crate::pane_reset::has_reset(label) { crate::panels::links_ui::FOOTER_H } else { 0 };
        let gap_needed = if footer > 0 { 16 } else { 0 };
        let band_top = h - footer;
        let (bw, _) = buf.size_px();
        let px = |x: usize, y: usize| u32_to_rgb(buf.pixels()[y * bw as usize + x]);
        let gutter = |y: usize| px((side as usize + 8) * k, y);
        let ink = |y: usize| (content_x0 as usize * k..content_x1 as usize * k).step_by(2).any(|x| {
            let (p, g) = (px(x, y), gutter(y));
            (0..3).map(|c| (p[c] as i32 - g[c] as i32).abs()).sum::<i32>() > 24
        });
        let last = (0..band_top as usize * k - 2).rev().find(|&y| ink(y)).map(|y| (y + 1) as f32 / k as f32).unwrap_or(0.0);
        let clear = band_top as f32 - last;
        if clear < gap_needed as f32 - 0.5 {
            worst.push(format!("{label}: {clear:.1} px above the band, needs {gap_needed}"));
        }
    }
    assert!(worst.is_empty(), "BL5113: pages whose last control is not footer+16 clear at 960x540 end-of-scroll: {worst:?}");
}

/// The content plane is a distinct glass layer: on a glass pass it carries real alpha
/// (the black/white passes differ there), at the shared BACKING_CONTENT strength -
/// weaker than the sidebar's layer, stronger than the bare acrylic page used to be.
#[test]
fn bl5085_the_content_plane_is_its_own_translucent_glass_layer() {
    use sankasi_toolkit::icons::IconCache;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let state = crate::SettingsState::new();
    let (mut black, mut white, mut scratch) = (
        Renderer::new(1280, 800),
        Renderer::new(1280, 800),
        Renderer::new(1, 1),
    );
    let now = std::time::Instant::now();
    crate::layout::set_unified(true);
    let f = crate::glass_frame(&mut black, &mut white, &mut scratch, &theme, &mut font, &mut icons, &state, None, now, None);
    crate::layout::set_unified(false);
    let alpha = |p: u32| p >> 24;
    let at = |x: u32, y: u32| f[(y * 1280 + x) as usize];

    // The content plane (right of the sidebar, below the title row, above the footer band,
    // in a quiet spot with no card) now carries real alpha at the BACKING_CONTENT strength.
    let plane_alpha = alpha(at(1250, 400)); // BL9005: x 1270 is the always-visible scrollbar thumb (BL3989)
    assert!(
        plane_alpha > 0 && plane_alpha < 255,
        "BL5085: the content plane must be a translucent glass layer, not matte or clear (alpha {plane_alpha})"
    );

    // Distinct layers: the sidebar (BACKING_SIDEBAR 0.28) is heavier than the content plane
    // (BACKING_CONTENT 0.12), and a grouped card (BACKING_CARD 0.08) sits on top of the plane.
    let side_alpha = alpha(at(120, 400));
    assert!(
        side_alpha > plane_alpha,
        "BL5085: the sidebar layer ({side_alpha}) must be heavier than the content plane ({plane_alpha})"
    );
    // A grouped card stacks the BACKING_CARD backing ON TOP of the content plane, so a pixel
    // inside a card is strictly heavier than the bare plane. Probe the pane's first card
    // through the shipped hit log (a card top-left inset) instead of a guessed coordinate.
    let cards = crate::panels::hits::all().into_iter().filter(|h| h.w > 200 && h.h > 40).collect::<Vec<_>>();
    if let Some(c) = cards.first() {
        let card_alpha = alpha(at((c.x + 6).max(0) as u32, (c.y + 6).max(0) as u32));
        assert!(
            card_alpha > plane_alpha,
            "BL5085: a grouped card ({card_alpha}) must read heavier than its content plane ({plane_alpha})"
        );
    }
}


