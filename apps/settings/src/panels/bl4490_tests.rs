//! BL4490 (settings/footer-clearance-regression): the Display pane's last control
//! and its caption must scroll fully above the fixed footer band so they are never
//! hidden behind "Reset to Defaults".
//!
//! Root cause: draw_display ended with `let _ = cy;` instead of calling
//! note_bottom(cy), so content_bottom() stayed at 0 and max_scroll was too small
//! to let the VRR row clear the footer.

use super::*;

/// BL4490: when the Display pane is scrolled to its maximum, every hit rect's
/// bottom edge (y + h) lies strictly above the footer band's top edge
/// (window_height - FOOTER_H). This proves the last visible control is not
/// occluded by the fixed footer.
#[test]
fn bl4490_display_last_row_clears_footer_when_scrolled_to_max() {
    use crate::state::{PANELS, SettingsState};
    use crate::{draw_frame, FocusManager, IconCache};

    let display_idx = PANELS
        .iter()
        .position(|p| p.label() == "Display")
        .expect("Display pane must exist");

    let win_w: u32 = 1040;
    let win_h: u32 = 520;
    let theme = Theme::dark();

    let mut state = SettingsState::new();
    state.set_active_panel(display_idx);

    // First draw populates content_bottom via note_bottom calls.
    let mut buf = Renderer::new(win_w, win_h);
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut fm = FocusManager::new();
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

    // Scroll to the absolute end so the last row is just above the footer.
    state.scroll_by(1_000_000);

    // Re-draw at max scroll; hits now reflect the scrolled positions.
    hits::clear();
    let mut buf2 = Renderer::new(win_w, win_h);
    draw_frame(&mut buf2, &theme, &mut font, &mut icons, &state, &mut fm);

    let footer_top = win_h as i32 - crate::panels::links_ui::FOOTER_H;
    let all_hits = hits::all();

    assert!(
        !all_hits.is_empty(),
        "BL4490: Display pane must produce at least one hit rect"
    );

    for h in &all_hits {
        let bottom = h.y + h.h as i32;
        assert!(
            bottom <= footer_top,
            "BL4490: hit rect bottom {} exceeds footer top {} (hit: {:?} at y={}, h={})",
            bottom,
            footer_top,
            h.act,
            h.y,
            h.h
        );
    }
}