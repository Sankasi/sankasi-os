#[cfg(test)]
mod tests {
    use crate::focusnav::{StoreFocus, Outcome, items};
    use crate::state::{StoreState, Tab};
    use sankasi_toolkit::focus::{KEY_ENTER, KEY_ESC, KEY_TAB};
    use sankasi_toolkit::window::Modifiers;
    use sankasi_toolkit::render::{Renderer, rgb_to_u32};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    fn mods() -> Modifiers {
        Modifiers { ctrl: false, shift: false, alt: false, logo: false }
    }

    #[test]
    fn bl494_every_drawn_store_control_has_a_token_ring_and_reverse_tab_order() {
        let mut state = StoreState::new_for_test();
        let mut theme = Theme::dark(); theme.x.insert("focus_ring".into(), [17, 230, 201]);
        let mut buf = Renderer::new(1200, 1600); let mut font = FontCache::new(13.0);
        for tab in [Tab::Browse, Tab::Installed, Tab::Updates, Tab::Categories] {
            state.switch_tab(tab);
            crate::draw_frame(&mut buf, &theme, &mut font, &state);
            let mut f = StoreFocus::new(); f.sync(&state, 1200);
            let keys: Vec<_> = f.fm.accessible_nodes().iter().filter(|n| n.4).map(|n| f.fm.target_key(n.0).to_string()).collect();
            for key in &keys {
                f.key(KEY_TAB, &mods());
                assert_eq!(f.fm.focused_key(), Some(key.as_str()));
                crate::draw_frame(&mut buf, &theme, &mut font, &state);
                f.fm.draw_focus_ring(&mut buf, &theme);
                assert!(buf.pixels().iter().filter(|&&p| p == rgb_to_u32([17, 230, 201])).count() > 4, "ring on {key}");
            }
            let mut reverse = mods(); reverse.shift = true;
            for key in keys.iter().rev().skip(1) {
                f.key(KEY_TAB, &reverse);
                assert_eq!(f.fm.focused_key(), Some(key.as_str()));
            }
        }
    }

    #[test]
    fn every_control_has_a_name_and_the_sidebar_tabs_come_first() {
        let state = StoreState::new_for_test();
        let it = items(&state, 1200);
        assert!(it.len() >= 4);
        assert_eq!(it[0].name, "Discover");
        // BL5597: the v3 sidebar's six rows come first, top to bottom
        for (i, n) in ["Create", "Work", "Play", "Installed", "Updates"].iter().enumerate() {
            assert_eq!(it[i + 1].name, *n);
        }
        assert!(it.iter().all(|i| !i.name.trim().is_empty()));
    }

    #[test]
    fn enter_on_a_sidebar_tab_is_a_click_at_its_centre_that_switches_tab() {
        let mut state = StoreState::new_for_test();
        let mut f = StoreFocus::new();
        f.sync(&state, 1200);
        assert!(matches!(f.key(KEY_TAB, &mods()), Outcome::Redraw)); // Search
        assert_eq!(f.fm.focused_key(), Some("search"));
        assert!(matches!(f.key(KEY_TAB, &mods()), Outcome::Redraw)); // Discover
        // BL5597: the v3 sidebar has Create, Work and Play between Discover and Installed
        for _ in 0..3 {
            assert!(matches!(f.key(KEY_TAB, &mods()), Outcome::Redraw));
        }
        assert!(matches!(f.key(KEY_TAB, &mods()), Outcome::Redraw)); // Installed
        let Outcome::Click(x, y) = f.key(KEY_ENTER, &mods()) else { panic!("Enter presses the control") };
        state.handle_click(x, y, 1200);
        assert_eq!(state.active_tab, Tab::Installed);
    }

    #[test]
    fn esc_and_other_keys_drop_the_ring() {
        let state = StoreState::new_for_test();
        let mut f = StoreFocus::new();
        f.sync(&state, 1200);
        f.key(KEY_TAB, &mods());
        assert!(matches!(f.key(KEY_ESC, &mods()), Outcome::Redraw));
        assert!(f.fm.focused_id().is_none());
        f.key(KEY_TAB, &mods());
        assert!(matches!(f.key(30, &mods()), Outcome::Pass));
        assert!(f.fm.focused_id().is_none());
        // without the ring Enter is not ours
        assert!(matches!(f.key(KEY_ENTER, &mods()), Outcome::Pass));
    }

    #[test]
    fn the_ring_is_drawn_round_the_focused_control() {
        use sankasi_toolkit::render;
        let state = StoreState::new_for_test();
        let mut f = StoreFocus::new();
        f.sync(&state, 1200);
        f.key(KEY_TAB, &mods());
        let mut buf = Renderer::new(1200, 800);
        buf.clear([0, 0, 0]);
        let theme = Theme::dark();
        f.fm.draw_focus_ring(&mut buf, &theme);
        // Search is the first control in the sidebar's visual order.
        assert_eq!(f.fm.focused_key(), Some("search"));
        // BL4446 (design): the ring is the keyboard outline round the control: a 2 px clear gap above its top edge, then the inner
        // 2 px band on rows y - 4 .. y - 3, the outer 2 px band on y - 6 .. y - 5; nothing is drawn on the control itself
        let r = f.fm.focused_target().unwrap().rect;
        let (outer, inner) = sankasi_toolkit::focus::focus_ring_pair(&theme).expect("the stock theme has the two-colour ring");
        let (col, top) = ((r.x + r.w / 2.0) as usize, r.y as usize);
        assert!(r.h > 5.0 && top >= 6);
        // BL5228 (newer than BL4446): ONE 2 px stroke in the focus_ring colour, inset 2 px inside the control (rows top + 2 .. top + 3); nothing is
        // drawn outside it or in the 2 px between its edge and the stroke
        let _ = (outer, inner);
        let ring = render::rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme));
        assert_eq!(buf.pixels()[(top + 3) * 1200 + col], ring, "the ring stroke is inside the control");
        assert_eq!(buf.pixels()[(top - 1) * 1200 + col], render::rgb_to_u32([0, 0, 0]), "nothing outside the control");
        assert_eq!(buf.pixels()[(top + 1) * 1200 + col], render::rgb_to_u32([0, 0, 0]), "the 2 px inset stays clear");
    }
}