//! BL9047 (quality/settings-last-failures): rendering tests for the footer outline of loop 66 ("an unexplained empty outlined footer control").
use super::*;
use sankasi_toolkit::{focus::FocusManager, icons::IconCache, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

/// A pane with nothing to reset still shows a readable label in its footer (the loop 66 control looked like an empty outline): the dimmed label's
/// strongest pixel is clearly lighter than the band, at least 60 of the 765 channel-sum levels (the footer label was skipped by the pane's text guard, leaving the empty outline).
#[test]
fn bl9047_a_footer_with_nothing_to_reset_still_reads_as_a_labelled_control() {
    let (lw, lh) = (900u32, 508u32);
    let theme = Theme::dark();
    let mut checked = 0;
    for (i, p) in crate::state::PANELS.iter().enumerate() {
        if !crate::pane_reset::has_reset(p.label()) || !crate::pane_reset::pending(p.label()).is_empty() {
            continue;
        }
        let mut state = SettingsState::new();
        state.set_active_panel(i);
        let mut buf = Renderer::new_scaled(lw, lh, 2);
        let mut fm = FocusManager::new();
        draw_frame(&mut buf, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), &state, &mut fm);
        let side = crate::layout::sidebar_w();
        let right = side + 32 + (lw as i32 - side - 64).min(crate::search_view::MAX_CONTENT_W as i32);
        let (_, by, _, bh) = crate::panels::links_ui::footer_button_rect(right, lh as i32, 100);
        let sum = |x: i32, y: i32| { let c = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[buf.px(y) as usize * buf.size_px().0 as usize + buf.px(x) as usize]); c.iter().map(|v| *v as i32).sum::<i32>() };
        let band = sum(right - 200, by + bh / 2);
        let strongest = (by + 4..by + bh - 4).flat_map(|y| (right - 130..right).map(move |x| (x, y))).map(|(x, y)| sum(x, y)).max().unwrap();
        assert!(strongest - band >= 60, "{}: the footer label reads: strongest {strongest} over band {band}", p.label());
        checked += 1;
    }
    assert!(checked >= 3, "several panes show the footer with nothing to reset: {checked}");
}
