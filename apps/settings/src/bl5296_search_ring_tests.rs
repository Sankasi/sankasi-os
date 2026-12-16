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
    fn unified_frame_with_search_focused(state: &SettingsState) -> Renderer {
        let theme = Theme::dark();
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

    #[test]
    fn bl5296_focused_search_field_renders_its_ring_in_the_shipped_frame() {
        let state = SettingsState::new();
        let theme = Theme::dark();
        let ring = sankasi_toolkit::render::rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme));
        let (fx, fy, fw, fh) = layout::search_field();
        let buf = unified_frame_with_search_focused(&state);
        let px = |x: u32, y: u32| buf.pixels()[(y * 1040 + x) as usize];
        // draw_focus_ring_themed insets its 2 px band by 2: the ring's left band sits at fx+2..fx+4
        let mid_y = (fy + fh / 2) as u32;
        assert_eq!(px(fx as u32 + 2, mid_y), ring, "the focused Search field carries the focus ring");
        assert_eq!(px(fx as u32 + 3, mid_y), ring, "the ring is the crisp 2 px stroke");
        // the ring is inside the field, clear of the field's own edge
        assert!(fx + 4 < fx + fw, "the ring sits inside the field bounds");
    }

    #[test]
    fn bl5296_unfocused_search_field_shows_no_ring() {
        let state = SettingsState::new();
        let theme = Theme::dark();
        let ring = sankasi_toolkit::render::rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme));
        let (fx, _fy, _fw, fh) = layout::search_field();
        let buf = frame(&state);
        let px = |x: u32, y: u32| buf.pixels()[(y * 1040 + x) as usize];
        let mid_y = (layout::search_field().1 + fh / 2) as u32;
        assert_ne!(px(fx as u32 + 2, mid_y), ring, "an unfocused Search field never carries the keyboard ring");
    }
}