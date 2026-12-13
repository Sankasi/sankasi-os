#[cfg(test)]
mod bl494_tests {
    use crate::focusnav::{StoreFocus, Outcome};
    use crate::state::StoreState;
    use sankasi_toolkit::{render::{self, Renderer}, text::FontCache};
    use sankasi_toolkit::focus::KEY_TAB;
    use sankasi_toolkit::window::Modifiers;
    use sankasi_ui::theme::Theme;

    #[test]
    fn bl494_store_tab_order_and_rings_follow_the_real_frame() {
        let state = StoreState::new_for_test();
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut focus = StoreFocus::new();
        let mut buf = Renderer::new(1200, 1200);
        crate::draw_frame(&mut buf, &theme, &mut font, &state);
        focus.sync(&state, 1200);
        let m = Modifiers::default();
        let mut keys = Vec::new();
        for _ in 0..focus.fm.len() {
            assert!(matches!(focus.key(KEY_TAB, &m), Outcome::Redraw));
            let key = focus.fm.focused_key().unwrap().to_owned();
            keys.push(key.clone());
            crate::draw_frame(&mut buf, &theme, &mut font, &state);
            focus.sync(&state, 1200);
            assert_eq!(focus.fm.focused_key(), Some(key.as_str()), "the real frame preserves focus");
            let r = focus.fm.focused_target().unwrap().rect;
            focus.fm.draw_focus_ring(&mut buf, &theme);
            if r.y >= 6.0 && r.y < 1200.0 {
                // BL3826/BL4066/BL4446: the shipped two-band ring is the keyboard outline outside
                // the element bounds (draw_focus_ring_pair): after a 2 px gap, the inner stroke on
                // rows y-4..y-3, the outer one on rows y-6..y-5.
                let (outer, inner) = sankasi_toolkit::focus::focus_ring_pair(&theme).expect("the stock theme has the two-colour ring");
                let (col, top) = ((r.x + r.w / 2.0) as usize, r.y as usize);
                // BL5228 (newer than BL4446): ONE 2 px focus_ring stroke inset 2 px inside the control
                let _ = (outer, inner);
                assert_eq!(buf.pixels()[(top + 3) * 1200 + col], render::rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme)), "{key} has the focus_ring stroke inside the control");
            }
        }
        // BL5597 (newer): the one sidebar is the v3 one: after search and Discover come Create, Work and Play (controls that open their category pages), then Installed and Updates
        assert_eq!(&keys[..4], &["search", "tab-browse", "nav-create", "nav-work"]);
        for key in keys.iter().rev().skip(1) {
            focus.key(KEY_TAB, &Modifiers { shift: true, ..m });
            assert_eq!(focus.fm.focused_key(), Some(key.as_str()));
        }
    }
}