//! BL9735 (pc5audit/terminal-tab-chrome): opening/closing tabs and switching pane
//! layouts keeps the strip's compact action group aligned (one row, even gaps, no
//! overlap with the tabs or each other) and the tab titles readable.
use crate::config::TermConfig;
use crate::tabs::{self, StripButton, TabManager};
use crate::titlerow::close_rect;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

const W: u32 = 1100;
const H: u32 = 600;

fn actions(tabs: &TabManager) -> [(i32, i32, u32, u32); 4] {
    // the shipped frame anchors the split controls right after the + button
    tabs::set_split_anchor(Some(tabs.new_tab_rect(W).0 + tabs::NEW_TAB_SIZE as i32 + 8));
    // left-to-right: Find, new-tab, split stacked, split
    [
        tabs.find_rect(W),
        tabs.new_tab_rect(W),
        tabs::strip_button_rect(W, StripButton::SplitStacked),
        tabs::strip_button_rect(W, StripButton::Split),
    ]
}

#[test]
fn bl9735_controls_aligned_and_titles_readable_across_tabs_and_pane_layouts() {
    let config = TermConfig::default();
    let theme = Theme::dark();
    let mut tabs = TabManager::new_with_size(&config, W, H);
    let mut baseline: Option<[(i32, i32, u32, u32); 4]> = None;
    for step in 0..6usize {
        match step {
            0 | 1 | 2 => tabs.new_tab(&config),
            3 => { tabs.close_active(); }
            4 => tabs.split_horizontal(&config),
            _ => tabs.split_vertical(&config),
        }
        let a = actions(&tabs);
        let row = tabs::tab_bar_h() as i32;
        // every action is a compact target vertically centred in the one tab row
        for r in a {
            assert!(r.1 >= 0 && r.1 + r.3 as i32 <= row, "action inside the tab row: {r:?}");
            assert!((r.1 + r.3 as i32 / 2 - row / 2).abs() <= 2, "action vertically centred: {r:?}");
            assert!(r.3 <= 32, "compact action target, not an oversized circle: {r:?}");
        }
        // left-to-right group with even 8 px gaps, never overlapping
        for pair in a.windows(2) {
            let (l, r) = (pair[0], pair[1]);
            assert!(r.0 >= l.0 + l.2 as i32, "actions must not overlap: {l:?} {r:?}");
            assert_eq!(r.0 - (l.0 + l.2 as i32), 8, "even strip gap: {l:?} {r:?}");
        }
        // the group clears the last tab (Find must not sit on the close control)
        let layout = tabs.strip_layout_in(W, 0);
        let (lx, lw) = *layout.last().unwrap();
        let (cl, _) = close_rect(lx, lw);
        assert!(a[0].0 >= cl, "Find must clear the last tab's close button: find={} close={cl}", a[0].0);
        assert!(a[1].0 >= lx + lw as i32, "new-tab follows the last tab");
        // titles stay readable: every tab keeps a sane width for its title
        for (_, tw) in &layout {
            assert!(*tw >= tabs::MIN_TAB_W && *tw <= tabs::TAB_MAX_W, "tab width keeps the title readable: {tw}");
        }
        // the rendered active tab actually paints title ink
        let mut buf = Renderer::new(W, H);
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        crate::draw_frame(&mut buf, &theme, &mut font, &tabs);
        let (ax, aw) = layout[tabs.active_index()];
        let fill = theme.token("surface").unwrap_or(theme.panel);
        let (pw, _) = buf.size_px();
        let mut ink = 0;
        for y in 8..(row - 8) {
            for x in (ax + 30)..(ax + aw as i32 - 30) {
                let c = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * pw + x as u32) as usize]);
                if (0..3).any(|k| (c[k] as i32 - fill[k] as i32).abs() > 24) { ink += 1; }
            }
        }
        assert!(ink > 20, "step {step}: the active tab title must paint readable ink (got {ink})");
        // pane layouts really switched
        if step >= 4 {
            assert!(tabs.pane_count_of(tabs.active_index()) > 1, "pane layout switched at step {step}");
        }
        match &baseline {
            None => baseline = Some(a),
            Some(b) => {
                for (br, ar) in b.iter().zip(a.iter()) {
                    assert_eq!((br.1, br.3), (ar.1, ar.3), "action row/height stable across steps: {br:?} {ar:?}");
                }
            }
        }
    }
}
