//! BL5296 (defect/20-settings-focus-ring, loop #61 follow-up): the desktop review's acceptance for the
//! search field was "Verify Search while actually focused". These tests drive the shipped unified
//! frame (`paint_unified`) with the keyboard focus on the search field and pin that the ring the
//! focused field shows is the crisp `focus_ring_color` stroke, and that an unfocused field shows none.

#[cfg(test)]
mod tests {
    use crate::state::SettingsState;
    use crate::layout;
    use sankasi_toolkit::focus::FocusManager;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    fn near(c: [u8; 3], t: [u8; 3]) -> bool {
        (0..3).all(|k| (c[k] as i32 - t[k] as i32).abs() <= 8)
    }

    /// Draw the shipped unified frame with keyboard focus on the search field (focus_visible set, as
    /// focusnav does the moment a key press moves focus there).
    fn unified_frame_with_search_focused(state: &SettingsState, theme: &Theme) -> Renderer {
        let mut font = sankasi_toolkit::text::FontCache::new(sankasi_toolkit::BODY_SIZE);
        let mut fm = FocusManager::new();
        layout::set_unified(true);
        crate::focusnav::sync(&mut fm, state, (1040, 700));
        let id = (0..fm.len())
            .find(|&i| fm.target_key(i) == "search")
            .expect("the search field is a keyboard focus target");
        fm.focus(id);
        fm.focus_visible = true;
        let mut buf = Renderer::new(1040, 700);
        crate::paint_unified(&mut buf, &mut Renderer::new(1, 1), &theme, &mut font,
            &mut crate::IconCache::new(), state, &mut fm, None, std::time::Instant::now());
        layout::set_unified(false);
        buf
    }

    fn frame(state: &SettingsState) -> Renderer {
        let theme = Theme::dark();
        let mut font = sankasi_toolkit::text::FontCache::new(sankasi_toolkit::BODY_SIZE);
        let mut fm = FocusManager::new();
        layout::set_unified(true);
        let mut buf = Renderer::new(1040, 700);
        crate::paint_unified(&mut buf, &mut Renderer::new(1, 1), &theme, &mut font,
            &mut crate::IconCache::new(), state, &mut fm, None, std::time::Instant::now());
        layout::set_unified(false);
        buf
    }

    /// The rect the shipped title row draws the Search field at and draws its ring on (main.rs draw_title_row): the
    /// toolbar item the component laid out, or, until the first frame, the sidebar's field slot.
    fn shipped_search_rect() -> (i32, i32, i32, i32) {
        crate::title_row_rect(layout::ToolItem::Search)
            .map(|r| (r.0, r.1, r.2 as i32, r.3 as i32))
            .unwrap_or_else(layout::search_field)
    }

    #[test]
    fn bl5296_focused_search_field_renders_its_ring_in_the_shipped_frame() {
        for theme in [Theme::dark(), Theme::light()] {
            let dark = theme.dark;
            let mut state = SettingsState::new();
            // BL5296 (owner spec 18 Dec, focus-ring-and-rulings.md §2): the focused field carries the two-colour inset
            // ring — the 1 px outer stroke on the field's own edge, the 1 px inner stroke inside it.
            let (outer, inner) = sankasi_toolkit::focus::focus_ring_spec_pair(&theme, true);
            let (outer, inner) = (sankasi_toolkit::render::rgb_to_u32(outer), sankasi_toolkit::render::rgb_to_u32(inner));
            let buf = unified_frame_with_search_focused(&state, &theme);
            // read the rect the shipped frame laid out and drew on (the title row is laid out by that frame)
            let (fx, fy, fw, fh) = shipped_search_rect();
            let px = |x: i32, y: i32| buf.pixels()[(y as u32 * 1040 + x as u32) as usize];
            let mid_y = fy + fh / 2;
            assert_eq!(px(fx, mid_y), outer, "dark={dark}: the focused Search field carries the outer stroke at x {}", fx);
            assert_eq!(px(fx + 1, mid_y), inner, "dark={dark}: the inner stroke is the field's second pixel");
            assert_ne!(px(fx + 2, mid_y), outer, "dark={dark}: the field's interior is clear of the ring");
            assert_ne!(px(fx + 2, mid_y), inner, "dark={dark}: the field's interior is clear of the ring");
            // and the ring stays inside the field: the right edge carries the same two strokes
            assert_eq!(px(fx + fw - 1, mid_y), outer, "dark={dark}: the outer stroke closes the field's right edge");
            assert_eq!(px(fx + fw - 2, mid_y), inner, "dark={dark}: the inner stroke closes the field's right edge");
            assert!(fw > 4, "dark={dark}: the ring sits inside the field bounds");
        }
    }

    #[test]
    fn bl5296_unfocused_search_field_shows_no_ring() {
        let state = SettingsState::new();
        let theme = Theme::dark();
        let (outer, inner) = sankasi_toolkit::focus::focus_ring_spec_pair(&theme, true);
        let (outer, inner) = (sankasi_toolkit::render::rgb_to_u32(outer), sankasi_toolkit::render::rgb_to_u32(inner));
        let buf = frame(&state);
        let (fx, fy, _fw, fh) = shipped_search_rect();
        let px = |x: i32, y: i32| buf.pixels()[(y as u32 * 1040 + x as u32) as usize];
        let mid_y = fy + fh / 2;
        assert_ne!(px(fx, mid_y), outer, "an unfocused Search field never carries the keyboard ring");
        assert_ne!(px(fx + 1, mid_y), inner, "an unfocused Search field never carries the keyboard ring");
    }
}