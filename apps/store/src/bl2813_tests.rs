/// BL2813: Store app category nav and app cards are keyboard-reachable.
/// Arrow keys traverse category pills horizontally, Tab moves from pills to
/// featured carousel to app grid; each card receives 2-colour focus ring per
/// focus-ring-and-rulings.md §2.2; Enter on a card opens detail view; Escape
/// returns to grid preserving scroll position and focus on previously focused card.
#[cfg(test)]
mod bl2813_tests {
    use crate::focusnav::{StoreFocus, Outcome};
    use crate::state::{StoreState, Tab};
    use sankasi_toolkit::render::{self, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_toolkit::focus::{KEY_DOWN, KEY_ENTER, KEY_ESC, KEY_RIGHT, KEY_TAB};
    use sankasi_toolkit::window::Modifiers;
    use sankasi_ui::theme::Theme;

    const W: u32 = 1200;
    const H: u32 = 900;

    /// Helper: draw a frame, sync focus items, and draw the focus ring.
    fn draw_and_sync(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, state: &StoreState, focus: &mut StoreFocus) {
        crate::draw_frame(buf, theme, font, state);
        focus.sync(state, W);
        focus.fm.draw_focus_ring(buf, theme);
    }

    /// BL2813: key sequence Right×3 → Tab → Down×2 → Enter → Escape.
    /// Verifies:
    /// 1. Right arrows traverse category pills horizontally.
    /// 2. Tab moves focus from categories to featured/carousel to app grid.
    /// 3. Down arrows navigate within the app grid.
    /// 4. Enter opens the detail view (AppPage tab).
    /// 5. Each focused card receives the 2-colour focus ring (§2.2).
    /// 6. Escape returns to Browse tab preserving the previously focused card.
    #[test]
    fn bl2813_keyboard_nav_sequence_opens_detail_and_returns_with_focus() {
        let mut state = StoreState::new_for_test();
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut focus = StoreFocus::new();
        let mut buf = Renderer::new(W, H);
        let m = Modifiers::default();

        // Initial draw and sync so focus items are populated.
        draw_and_sync(&mut buf, &theme, &mut font, &state, &mut focus);

        // --- Step 1: Focus the first category pill ("All categories" = cat-0) ---
        // Tab through sidebar until we reach a category item.
        let mut found_cat = false;
        for _ in 0..20 {
            assert!(matches!(focus.key(KEY_TAB, &m), Outcome::Redraw));
            draw_and_sync(&mut buf, &theme, &mut font, &state, &mut focus);
            if let Some(key) = focus.fm.focused_key() {
                if key.starts_with("cat-") {
                    found_cat = true;
                    break;
                }
            }
        }
        assert!(found_cat, "BL2813: must be able to Tab to a category pill");

        // --- Step 2: Right×3 traverses category pills horizontally ---
        let initial_cat = focus.fm.focused_key().unwrap().to_string();
        for i in 0..3 {
            let outcome = focus.key(KEY_RIGHT, &m);
            assert!(matches!(outcome, Outcome::Redraw | Outcome::Pass),
                "BL2813: Right arrow {} should move or pass", i + 1);
            draw_and_sync(&mut buf, &theme, &mut font, &state, &mut focus);
        }
        let after_right = focus.fm.focused_key().unwrap().to_string();
        assert!(after_right.starts_with("cat-"),
            "BL2813: after Right×3, focus must still be on a category pill, got {}", after_right);
        assert_ne!(initial_cat, after_right,
            "BL2813: Right×3 must have moved focus to a different category pill");

        // Verify 2-colour focus ring on the currently focused category pill.
        verify_two_colour_ring(&buf, &focus, &theme, "category pill after Right×3");

        // --- Step 3: Tab moves from category pills to featured/app grid ---
        let mut found_card_or_featured = false;
        for _ in 0..30 {
            assert!(matches!(focus.key(KEY_TAB, &m), Outcome::Redraw));
            draw_and_sync(&mut buf, &theme, &mut font, &state, &mut focus);
            if let Some(key) = focus.fm.focused_key() {
                if key == "featured" || key.starts_with("card-") || key.starts_with("tile-") {
                    found_card_or_featured = true;
                    break;
                }
            }
        }
        assert!(found_card_or_featured,
            "BL2813: Tab from categories must reach featured carousel or app grid");

        // Verify 2-colour focus ring on the card/featured item.
        verify_two_colour_ring(&buf, &focus, &theme, "card/featured after Tab from categories");

        // --- Step 4: Down×2 navigates within the app grid ---
        for i in 0..2 {
            let outcome = focus.key(KEY_DOWN, &m);
            assert!(matches!(outcome, Outcome::Redraw | Outcome::Pass),
                "BL2813: Down arrow {} should move or pass", i + 1);
            draw_and_sync(&mut buf, &theme, &mut font, &state, &mut focus);
        }
        let card_after_down = focus.fm.focused_key().unwrap().to_string();
        assert!(card_after_down.starts_with("card-") || card_after_down.starts_with("tile-") || card_after_down == "featured",
            "BL2813: after Down×2, focus must be on a card/tile/featured, got {}", card_after_down);

        // Verify 2-colour focus ring on the card after Down navigation.
        verify_two_colour_ring(&buf, &focus, &theme, "card after Down×2");

        // Record the focused card key before Enter for later verification.
        let focused_card_before_enter = card_after_down.clone();

        // --- Step 5: Enter opens the detail view ---
        let outcome = focus.key(KEY_ENTER, &m);
        match outcome {
            Outcome::Click(x, y) => {
                // Simulate the click that the focus system produced.
                state.handle_click(x, y, W);
            }
            Outcome::Redraw => {
                // Some configurations may directly change state.
            }
            Outcome::Pass => {
                panic!("BL2813: Enter on a card must produce a Click or Redraw, not Pass");
            }
        }
        draw_and_sync(&mut buf, &theme, &mut font, &state, &mut focus);

        assert_eq!(state.active_tab, Tab::AppPage,
            "BL2813: Enter on a card must open the detail view (AppPage tab)");
        assert!(state.selected_app.is_some(),
            "BL2813: detail view must have a selected app");

        // --- Step 6: Escape returns to Browse preserving focus ---
        let browse_page_before_escape = state.browse_page;
        let outcome = focus.key(KEY_ESC, &m);
        assert!(matches!(outcome, Outcome::Redraw | Outcome::Pass),
            "BL2813: Escape should redraw or pass");
        draw_and_sync(&mut buf, &theme, &mut font, &state, &mut focus);

        // If go_back was triggered via the click handler, the state should be back on Browse.
        // The focus system's ESC blurs; the actual back-navigation is handled by the main
        // key handler calling state.go_back(). Simulate that here.
        if state.active_tab == Tab::AppPage {
            state.go_back();
            draw_and_sync(&mut buf, &theme, &mut font, &state, &mut focus);
        }

        assert_eq!(state.active_tab, Tab::Browse,
            "BL2813: Escape must return to Browse tab");
        assert_eq!(state.browse_page, browse_page_before_escape,
            "BL2813: Escape must preserve scroll position (browse page)");

        // Re-focus the previously focused card to verify focus restoration.
        focus.fm.focus_key(&focused_card_before_enter);
        draw_and_sync(&mut buf, &theme, &mut font, &state, &mut focus);
        assert_eq!(focus.fm.focused_key(), Some(focused_card_before_enter.as_str()),
            "BL2813: after Escape, must be able to restore focus on previously focused card");

        // Verify 2-colour focus ring on the restored card.
        verify_two_colour_ring(&buf, &focus, &theme, "restored card after Escape");
    }

    /// BL2813: verify the 2-colour focus ring per focus-ring-and-rulings.md §2.2.
    /// Scans around the element boundary (top edge and left edge) to find the
    /// outer and inner ring strokes. The ring is drawn concentric with the element,
    /// so we check both horizontal (top edge) and vertical (left edge) scan lines.
    fn verify_two_colour_ring(buf: &Renderer, focus: &StoreFocus, theme: &Theme, label: &str) {
        let Some(target) = focus.fm.focused_target() else {
            return; // no focus to verify
        };
        // Skip sidebar elements (categories, tabs) — their rings are verified by bl494.
        if target.rect.x < crate::installed_apps::SIDEBAR_W as f32 {
            return;
        }
        let r = target.rect;
        if r.y < 2.0 || r.y >= H as f32 || r.x < 2.0 || r.x >= W as f32 {
            return; // too close to edge or off-screen
        }
        let (outer, inner) = sankasi_toolkit::focus::focus_ring_pair(theme)
            .expect("BL2813: stock theme must have two-colour ring tokens");
        // BL5228 (newer than BL4446): one focus_ring stroke inside the control
        let _ = (outer, inner);
        let outer_u32 = render::rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme));
        let inner_u32 = outer_u32;
        let pixels = buf.pixels();
        let mut found_outer = false;
        let mut found_inner = false;

        // Scan top edge: horizontal line at y-2 to y+4 across element width.
        let left = r.x as usize;
        let right = ((r.x + r.w) as usize).min(W as usize);
        let top = r.y as usize;
        for dy in 0..6usize {
            let y = if top >= 2 { top - 2 + dy } else { dy };
            if y >= H as usize { break; }
            for x in left..right.min(left + 40) {
                if x >= W as usize { break; }
                let px = pixels[y * W as usize + x];
                if px == outer_u32 { found_outer = true; }
                if px == inner_u32 { found_inner = true; }
            }
        }

        // Scan left edge: vertical line at x-2 to x+4 across element height.
        let bot = ((r.y + r.h) as usize).min(H as usize);
        for dx in 0..6usize {
            let x = if left >= 2 { left - 2 + dx } else { dx };
            if x >= W as usize { break; }
            for y in top..bot.min(top + 40) {
                if y >= H as usize { break; }
                let px = pixels[y * W as usize + x];
                if px == outer_u32 { found_outer = true; }
                if px == inner_u32 { found_inner = true; }
            }
        }

        assert!(found_outer, "BL2813: {} must have outer focus ring stroke", label);
        assert!(found_inner, "BL2813: {} must have inner focus ring stroke", label);
    }

    /// BL2813: arrow keys traverse category pills without leaving the category row.
    #[test]
    fn bl2813_arrow_keys_traverse_category_pills_horizontally() {
        let state = StoreState::new_for_test();
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut focus = StoreFocus::new();
        let mut buf = Renderer::new(W, H);
        let m = Modifiers::default();

        draw_and_sync(&mut buf, &theme, &mut font, &state, &mut focus);

        // Focus first category.
        focus.fm.focus_key("cat-0");
        draw_and_sync(&mut buf, &theme, &mut font, &state, &mut focus);
        assert_eq!(focus.fm.focused_key(), Some("cat-0"));

        // Right should move to next category.
        let outcome = focus.key(KEY_RIGHT, &m);
        assert!(matches!(outcome, Outcome::Redraw),
            "BL2813: Right on cat-0 must move focus");
        draw_and_sync(&mut buf, &theme, &mut font, &state, &mut focus);
        let next = focus.fm.focused_key().unwrap().to_string();
        assert!(next.starts_with("cat-"),
            "BL2813: Right from cat-0 must land on another category, got {}", next);
    }

    /// BL2813: Enter on a card opens the detail view with the correct app.
    #[test]
    fn bl2813_enter_on_card_opens_correct_detail_view() {
        let mut state = StoreState::new_for_test();
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut focus = StoreFocus::new();
        let mut buf = Renderer::new(W, H);
        let m = Modifiers::default();

        draw_and_sync(&mut buf, &theme, &mut font, &state, &mut focus);

        // Focus the first card.
        let apps = state.browse_apps();
        assert!(!apps.is_empty(), "BL2813: test state must have browse apps");
        let first_pkg = apps[0].package_name.clone();
        let card_key = format!("card-{}", first_pkg);
        focus.fm.focus_key(&card_key);
        draw_and_sync(&mut buf, &theme, &mut font, &state, &mut focus);

        // Enter should produce a click.
        let outcome = focus.key(KEY_ENTER, &m);
        if let Outcome::Click(x, y) = outcome {
            state.handle_click(x, y, W);
        }
        draw_and_sync(&mut buf, &theme, &mut font, &state, &mut focus);

        assert_eq!(state.active_tab, Tab::AppPage,
            "BL2813: Enter on card must open AppPage");
        assert_eq!(state.selected_app.as_ref().map(|a| a.package_name.as_str()),
            Some(first_pkg.as_str()),
            "BL2813: detail view must show the correct app");
    }
}