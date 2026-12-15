//! BL9764 (pc5audit/terminal-tab-chrome, P1): the tab strip mixed gray pill tabs, a large circular
//! close button and tightly packed toolbar icons. The strip controls now share one 32 px size and
//! 8 px gutter on the frosted strip. This test opens multiple tabs and verifies the titles, close
//! controls and new-tab action remain distinct and aligned: every strip control is the shared size
//! and vertical centre, the Find/new-tab gutter is the shared gap, and each tab's close control sits
//! inside its tab leaving room for the title.

#[cfg(test)]
mod tests {
    use crate::config::TermConfig;
    use crate::tabs::{self, TabManager};

    #[test]
    fn bl9764_strip_controls_share_size_and_alignment_with_multiple_tabs() {
        let mut tabs = TabManager::new_with_size(&TermConfig::default(), 1200, 700);
        for _ in 0..3 {
            tabs.new_tab(&TermConfig::default());
        }
        let w = 1200u32;
        let bar_h = tabs::tab_bar_h();
        let centre = bar_h as i32 / 2;
        let mut rects = vec![];
        for b in [tabs::StripButton::SplitStacked, tabs::StripButton::Split] {
            rects.push(tabs::strip_button_rect_in(w, b, bar_h));
        }
        rects.push(tabs.new_tab_rect(w));
        rects.push(tabs.find_rect(w));
        for (x, y, bw, bh) in &rects {
            assert_eq!(*bh, tabs::STRIP_BTN, "strip control height is the shared 32 px, got {bh}");
            assert_eq!(*y + *bh as i32 / 2, centre, "strip control vertically centred on the strip");
            let _ = x;
            let _ = bw;
        }
        // Find sits left of new-tab with the shared gutter
        let (_, _, fw, _) = tabs.find_rect(w);
        let (nx, _, _, _) = tabs.new_tab_rect(w);
        let (fx, _, _, _) = tabs.find_rect(w);
        assert_eq!(nx - (fx + fw as i32), 8, "Find/new-tab share the 8 px gutter");

        // three tabs: each close control inside its tab, title space left of it
        let layout = tabs.strip_layout_in(w, 0);
        assert_eq!(layout.len(), 3, "three tabs laid out");
        for (x, tw) in &layout {
            let (cl, ct) = crate::titlerow::close_rect(*x, *tw);
            assert!(cl >= *x && cl + tabs::CLOSE_HIT as i32 <= *x + *tw as i32, "close control inside its tab");
            assert_eq!(ct + tabs::CLOSE_HIT as i32 / 2, centre, "close control centred on the strip");
            let title_left = *x + tabs::TAB_ICON as i32 + tabs::TAB_ICON_GAP as i32;
            assert!(cl - title_left > 40, "title has room left of the close control");
        }
    }
}
