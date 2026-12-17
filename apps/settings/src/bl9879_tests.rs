//! BL9879 (owner/settings-sidebar-stray-line): a 1 px line ran from the "Date & Time" sidebar row across into the content area. It was the Reset
//! footer's top rim: `draw_footer` indexed the physical pixel buffer with LOGICAL coordinates, so on PC5 (scale 2) it was painted at half the
//! footer's height and half its left edge, inside the sidebar. No separator may cross the sidebar's edge, in either frame, at any scale.
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// The rows (physical) where a thin line runs through the sidebar's edge: every pixel from 6 logical px left of the edge to 6 right of it differs
/// from the pixels just above and just below the line.
fn lines_across_the_edge(px: &[u32], w: usize, h: usize, scale: f32) -> Vec<usize> {
    let at = |v: i32| (v as f32 * scale).round() as usize;
    let (x0, x1) = (at(crate::layout::SIDEBAR_W - 6), at(crate::layout::SIDEBAR_W + 6));
    let thick = scale.round().max(1.0) as usize;
    let top = at(crate::layout::ROW_H) + thick;
    (top..h - 2 * thick)
        .filter(|&y| {
            (1..=thick).any(|t| (x0..x1).all(|x| {
                let p = px[y * w + x];
                p != px[(y - 1) * w + x] && p != px[(y + t) * w + x]
            }))
        })
        .collect()
}

#[test]
fn bl9879_the_detector_sees_a_line_that_crosses_the_edge_and_not_one_that_stops_at_it() {
    let (w, h) = (800usize, 400usize);
    let mut px = vec![0x1e1e1eu32; w * h];
    for x in 490..800 { px[200 * w + x] = 0x888888; }
    assert!(lines_across_the_edge(&px, w, h, 2.0).is_empty(), "a line inside the content area is fine");
    for x in 250..800 { px[200 * w + x] = 0x888888; }
    assert_eq!(lines_across_the_edge(&px, w, h, 2.0), [200]);
}

#[test]
fn bl9879_no_separator_crosses_the_sidebar_edge() {
    for (w, h, s) in [(900u32, 748u32, 2.0f32), (900, 748, 1.5), (1280, 800, 1.0)] {
        for dark in [true, false] {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let mut state = crate::SettingsState::new();
            let mut footers = 0;
            for (i, p) in crate::state::PANELS.iter().enumerate() {
                // only a pane with the Reset footer had the line
                if !crate::pane_reset::has_reset(p.label()) { continue; }
                // the panes that only read settings (the others ask the live system)
                if !matches!(p, crate::panels::Panel::Appearance | crate::panels::Panel::Keyboard | crate::panels::Panel::MouseTouchpad) { continue; }
                footers += 1;
                state.set_active_panel(i);
                let (mut black, mut white, mut scratch) = (Renderer::new_scaled_f(w, h, s), Renderer::new_scaled_f(w, h, s), Renderer::new(1, 1));
                let now = std::time::Instant::now();
                crate::layout::set_unified(true);
                let glass = crate::glass_frame(&mut black, &mut white, &mut scratch, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), &state, None, now, None);
                let mut fm = Default::default();
                crate::paint_unified(&mut black, &mut scratch, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), &state, &mut fm, None, now);
                crate::layout::set_unified(false);
                let (pw, ph) = black.size_px();
                for (name, px) in [("glass", &glass[..]), ("opaque", black.pixels())] {
                    let rows = lines_across_the_edge(px, pw as usize, ph as usize, s);
                    assert!(rows.is_empty(), "{} {w}x{h}@{s} dark={dark} {name}: a line crosses the sidebar's edge at rows {rows:?}", p.label());
                }
            }
            assert!(footers >= 2, "the panes with a Reset footer were drawn ({footers})");
        }
    }
}
