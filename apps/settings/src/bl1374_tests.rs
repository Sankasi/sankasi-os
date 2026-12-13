use super::*;
use sankasi_toolkit::{
    focus::FocusAction,
    icons::IconCache,
    render::{rgb_to_u32, u32_to_rgb, Renderer},
    text::FontCache,
    window::Modifiers,
};
use sankasi_ui::theme::Theme;

fn save(image: &Renderer, name: &str) {
    let (w, h) = image.size_px();
    let mut bytes = format!("P6\n{w} {h}\n255\n").into_bytes();
    bytes.extend(image.pixels().iter().flat_map(|&p| u32_to_rgb(p)));
    std::fs::write(
        std::env::temp_dir().join(format!("bl1374-settings-{name}.ppm")),
        bytes,
    )
    .unwrap();
}

#[test]
fn bl1374_all_settings_panes_follow_the_drawn_control_order_and_reach_search() {
    let mut state = SettingsState::new();
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    for index in 0..state.panel_labels().len() {
        state.jump_to_panel(index);
        let mut image = Renderer::new(1280, 1800);
        let mut fm = FocusManager::new();
        crate::draw_frame(&mut image, &theme, &mut font, &mut icons, &state, &mut fm);
        let nodes = fm.accessible_nodes();
        assert_eq!(fm.target_key(nodes[0].0), "search");
        for hit in hits::all() {
            if hit.x >= 240 && hit.y >= 0 && hit.y + hit.h <= 1800 && hit.x + hit.w <= 1280 {
                assert!(
                    nodes
                        .iter()
                        .any(|n| fm.target_key(n.0) == hit.key()),
                    "drawn control {:?} missing on pane {index}",
                    hit.act
                );
            }
        }
        let keys: Vec<_> = nodes
            .iter()
            .filter(|n| n.4)
            .map(|n| fm.target_key(n.0).to_string())
            .collect();
        let pane: Vec<_> = nodes.iter().skip(1 + state.panel_labels().len()).collect();
        for pair in pane.windows(2) {
            assert!(
                (pair[0].3.y as i32, pair[0].3.x as i32)
                    <= (pair[1].3.y as i32, pair[1].3.x as i32)
            );
        }
        for key in &keys {
            assert!(matches!(
                fm.handle_key(15, &Modifiers::default()),
                FocusAction::Moved(_)
            ));
            assert_eq!(fm.focused_key(), Some(key.as_str()));
        }
        for key in keys.iter().rev().skip(1).chain(keys.last()) {
            fm.handle_key(
                15,
                &Modifiers {
                    shift: true,
                    ..Default::default()
                },
            );
            assert_eq!(fm.focused_key(), Some(key.as_str()));
        }
        assert_eq!(fm.focused_key(), Some(keys.last().unwrap().as_str()));
    }
}

#[test]
fn bl1374_settings_search_result_and_unified_search_ring_use_real_behavior_and_pixels() {
    let mut state = SettingsState::new();
    state.set_search_query("keyboard");
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut image = Renderer::new(1280, 1000);
    let mut fm = FocusManager::new();
    crate::draw_frame(&mut image, &theme, &mut font, &mut icons, &state, &mut fm);
    let expected = state.search_results()[0].panel_index;
    let count = fm.len();
    let mut reached = false;
    for _ in 0..count {
        fm.handle_key(15, &Modifiers::default());
        if fm.focused_key() == Some("search-result-0") {
            reached = true;
            break;
        }
    }
    assert!(reached, "search result reached by Tab");
    let FocusAction::Activated(id) = fm.handle_key(28, &Modifiers::default()) else {
        panic!()
    };
    activate(&mut state, &fm, id);
    assert_eq!(state.active_panel_index(), expected);
    assert!(!state.is_searching());
    crate::layout::set_unified(true);
    let mut scratch = Renderer::new(1280, 972);
    fm.blur();
    crate::paint_unified(
        &mut image,
        &mut scratch,
        &theme,
        &mut font,
        &mut icons,
        &state,
        &mut fm,
        None,
        std::time::Instant::now(),
    );
    let unfocused = image.pixels().to_vec(); // BL9005: the frame before the search field takes focus
    fm.handle_key(15, &Modifiers::default());
    assert_eq!(fm.focused_key(), Some("search"));
    crate::paint_unified(
        &mut image,
        &mut scratch,
        &theme,
        &mut font,
        &mut icons,
        &state,
        &mut fm,
        None,
        std::time::Instant::now(),
    );
    let (x, y, w, h) = crate::layout::search_field();
    // BL9005 (BL5296, later than BL4446): the ring is the single themed focus_ring stroke around the field: pixels around the field changed
    // from the unfocused frame, and some of them are blue-family (the focus_ring token)
    let ring = theme.token("focus_ring").unwrap_or([53, 105, 189]);
    let mut changed = 0;
    let mut blue = 0;
    for yy in (y - 6).max(0)..=(y + h + 6) {
        for xx in (x - 6).max(0)..=(x + w + 6) {
            let i = yy as usize * 1280 + xx as usize;
            if image.pixels()[i] != unfocused[i] {
                changed += 1;
                let c = sankasi_toolkit::render::u32_to_rgb(image.pixels()[i]);
                if (0..3).map(|k| (c[k] as i32 - ring[k] as i32).abs()).sum::<i32>() < 120 {
                    blue += 1;
                }
            }
        }
    }
    assert!(changed > 12 && blue > 4, "real search ring in title row (changed {changed}, ring-coloured {blue})");
    save(&image, "search-focus");
    crate::layout::set_unified(false);
}

#[test]
fn bl1374_focused_pointer_speed_slider_changes_real_config_with_arrows() {
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some("Mouse & Touchpad")).unwrap());
    let mut image = Renderer::new(1280, 1000);
    let mut fm = FocusManager::new();
    crate::draw_frame(
        &mut image,
        &Theme::dark(),
        &mut FontCache::new(13.0),
        &mut IconCache::new(),
        &state,
        &mut fm,
    );
    let mut reached = false;
    for _ in 0..fm.len() {
        fm.handle_key(15, &Modifiers::default());
        if fm
            .focused_target()
            .is_some_and(|t| t.role == sankasi_toolkit::focus::Role::Slider)
        {
            reached = true;
            break;
        }
    }
    assert!(reached);
    let before = crate::desktop_config::load().pointer_speed;
    let key = if before < 1.0 { 106 } else { 105 };
    assert!(adjust_slider(&fm, key));
    assert_ne!(crate::desktop_config::load().pointer_speed, before);
}
