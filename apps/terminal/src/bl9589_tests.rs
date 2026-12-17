//! BL9589 (astra57/terminal-tab-vertical-rhythm): the oversized active-tab
//! capsule crowded the adjacent controls in 51-typing.png. Fix: centre the
//! tabs within the 36 px strip using 28 px-high capsules, 4 px vertical
//! clearance and 8 px horizontal separation; retain the existing tab
//! identities and close actions.
//!
//! These tests render one and four tabs at 1x and 2x through the shipped
//! strip painter (titlerow::draw_bar) and assert the tab bounds stay inside
//! the strip without touching neighbouring controls.

use super::*;
use sankasi_toolkit::render::{rgb_to_u32, Renderer};
use sankasi_ui::theme::Theme;

/// The strip fill the shipped bar paints over: the `titlebar` token
/// (titlerow::draw_bar receives it from draw_strip_layer as the surface colour).
fn strip_fill(theme: &Theme) -> [u8; 3] {
    theme.token("surface").unwrap_or(theme.panel)
}

/// Render `n` tabs through the shipped painter on a fresh buffer at `scale`.
fn render_strip(n: usize, scale: f32) -> (Renderer, TabManager) {
    let theme = Theme::dark();
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    for _ in 0..n {
        tabs.new_tab(&config);
    }
    tabs.switch_to(0);
    let mut font = FontCache::with_family(config.font_size, &config.font_family);
    let mut buf = Renderer::new_scaled_f(800, 240, scale);
    let fill = strip_fill(&theme);
    // the shipped caller (draw_strip_layer) paints the strip band before the bar; do the same
    let (bw, bh) = buf.size();
    buf.fill_rect(0, 0, bw, bh, fill);
    titlerow::draw_bar(&mut buf, &theme, &tabs, None, std::time::Instant::now(), fill);
    let _ = &mut font;
    (buf, tabs)
}

fn px_at(buf: &Renderer, x: u32, y: u32) -> u32 {
    buf.pixels()[(y * buf.size_px().0 + x) as usize]
}

/// The vertical clearance of the capsule: 28 px high, centred in the 36 px
/// strip, so 4 px of strip above and below (BL9589).
#[test]
fn bl9589_capsule_is_28px_centred_with_4px_clearance() {
    assert_eq!(tabs::ROW_H, 36, "BL9589: the strip is 36 px");
    assert_eq!(tabs::TAB_H, 28, "BL9589: the capsule is 28 px high");
    assert_eq!(crate::titlerow::TAB_TOP, 4, "BL9589: the capsule sits 4 px below the strip top");
    assert_eq!((tabs::ROW_H - tabs::TAB_H) as i32 - crate::titlerow::TAB_TOP, 4,
        "BL9589: 4 px of clearance below the capsule");
    assert_eq!(tabs::TAB_RADIUS, tabs::TAB_H / 2, "BL9589: the capsule keeps its pill geometry (radius = height/2)");
    // The strip controls share the same band: the 28 px shared capsule is centred too.
    assert_eq!(titlerow::STRIP_CTRL_H, tabs::TAB_H, "BL9589: the strip controls match the capsule height");
}

/// One and four tabs at 1x and 2x: every tab's bounds stay inside the strip
/// (no capsule pixel in the 4 px clearance bands) and adjacent tabs keep at
/// least the 8 px horizontal separation.
#[test]
fn bl9589_rendered_tabs_stay_inside_the_strip_at_both_scales() {
    for &scale in &[1.0f32, 2.0] {
        for &n in &[1usize, 4] {
            let (buf, tabs) = render_strip(n, scale);
            let theme = Theme::dark();
            let fill = rgb_to_u32(strip_fill(&theme));
            let k = scale;
            let w = buf.size().0;
            let rects = tabs.strip_layout(w);

            // Horizontal: adjacent capsules keep the 8 px separation.
            for i in 0..rects.len().saturating_sub(1) {
                let gap = rects[i + 1].0 - (rects[i].0 + rects[i].1 as i32);
                assert!(gap >= tabs::INTER_TAB_GUTTER_PX,
                    "BL9589 (scale {scale}, {n} tabs): tabs {}/{} gap {gap} px < {} px separation",
                    i, i + 1, tabs::INTER_TAB_GUTTER_PX);
            }

            // The last tab must not touch the right-hand controls: the Find and
            // New-tab capsules sit at or right of area_end with >= 8 px clear.
            let area_end = w as i32 - tabs::strip_group_reserve(w) as i32 - (tabs::NEW_TAB_SIZE + 4) as i32;
            let last = rects.last().unwrap();
            assert!(last.0 + last.1 as i32 <= area_end + 8,
                "BL9589 (scale {scale}, {n} tabs): last tab reaches x={} past the controls' area (end {area_end})",
                last.0 + last.1 as i32);
            // and it must not run under the Find capsule (the left-most control)
            let (fx, _, _, _) = tabs.find_rect(w);
            assert!(last.0 + last.1 as i32 <= fx,
                "BL9589 (scale {scale}, {n} tabs): last tab (ends {}) runs under the Find button (x={fx})",
                last.0 + last.1 as i32);

            // Vertical: scan the rendered pixels of every tab. No pixel may
            // differ from the strip fill inside the 4 px clearance bands
            // (rows 0..4 and 32..36, scaled).
            let inset = tabs::strip_inset();
            let band_top = (crate::titlerow::TAB_TOP as f32 * k) as u32;
            let band_bottom = ((crate::titlerow::TAB_TOP + tabs::TAB_H as i32) as f32 * k) as u32;
            let (pw, _ph) = buf.size_px();
            for &(tx, tw) in &rects {
                let x0 = ((tx.max(inset as i32) as f32) * k) as u32;
                let x1 = (((tx + tw as i32) as f32) * k).min(pw as f32) as u32;
                if x1 <= x0 { continue; }
                for py in 0..band_top as usize {
                    for px in x0 as usize..x1 as usize {
                        assert_eq!(px_at(&buf, px as u32, py as u32), fill,
                            "BL9589 (scale {scale}, {n} tabs): capsule pixel in the top clearance band at ({px},{py})");
                    }
                }
                // the last row of the strip is BL9389's 1 px bottom rim (the strip's
                // edge, not the capsule): the band stops one row short of it
                let strip_px_h = ((tabs::ROW_H - 1) as f32 * k) as usize;
                for py in band_bottom as usize..strip_px_h {
                    for px in x0 as usize..x1 as usize {
                        assert_eq!(px_at(&buf, px as u32, py as u32), fill,
                            "BL9589 (scale {scale}, {n} tabs): capsule pixel in the bottom clearance band at ({px},{py})");
                    }
                }
                // And the capsule itself is rendered: some pixel inside the
                // capsule band differs from the strip fill.
                let mut ink = 0usize;
                for py in band_top as usize..band_bottom as usize {
                    for px in x0 as usize..x1 as usize {
                        if px_at(&buf, px as u32, py as u32) != fill { ink += 1; }
                    }
                }
                assert!(ink > 0, "BL9589 (scale {scale}, {n} tabs): tab at x={tx} rendered nothing");
            }
        }
    }
}

/// The tab identities and close actions survive the rescale: hit-testing still
/// resolves a press inside each tab's capsule to that tab, and the close
/// target still resolves (BL4108's close at 6 px from the tab's right edge).
#[test]
fn bl9589_tab_identities_and_close_actions_retained() {
    let w = 800u32;
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    for _ in 0..4 {
        tabs.new_tab(&config);
    }
    let rects = tabs.strip_layout(w);
    let mid_y = (crate::titlerow::TAB_TOP + tabs::TAB_H as i32 / 2) as f64;
    for (i, &(x, tw)) in rects.iter().enumerate() {
        // the middle of the capsule still identifies its tab and is not the close
        let hit = tabs.strip_hit(w, x as f64 + tw as f64 / 2.0, mid_y);
        assert_eq!(hit, Some((i, false)),
            "BL9589: the middle of tab {i} still hits tab {i} (not the close)");
        // the close target: CLOSE_HIT wide, CLOSE_INSET from the tab's right edge
        let close_x = (x + tw as i32 - tabs::CLOSE_INSET as i32 - tabs::CLOSE_HIT as i32 / 2) as f64;
        let hit = tabs.strip_hit(w, close_x, mid_y);
        assert_eq!(hit, Some((i, true)),
            "BL9589: the close target of tab {i} still resolves to tab {i}'s close");
    }
}
