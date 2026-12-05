use super::*;
use crate::focusnav::{StoreFocus, Outcome};
use crate::state::Tab;
use sankasi_toolkit::focus::{KEY_ENTER, KEY_TAB};
use sankasi_toolkit::window::Modifiers;
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

fn frame(state: &StoreState) {
    draw_frame(
        &mut Renderer::new(1200, 1000),
        &Theme::dark(),
        &mut FontCache::new(13.0),
        state,
    );
}

#[test]
fn bl1374_every_painted_store_button_is_in_the_real_forward_reverse_key_cycle() {
    let mut state = StoreState::new_for_test();
    let app = state.catalog.all_by_name()[0].clone();
    state.installed.push(crate::state::InstalledEntry {
        name: "Fixture".into(),
        package_name: "fixture".into(),
        exec: "fixture".into(),
        ..Default::default()
    });
    state.updates.push(crate::state::UpdateEntry {
        name: "Fixture".into(),
        package_name: "fixture".into(),
        current_version: "1".into(),
        new_version: "2".into(),
        ..Default::default()
    });
    for tab in [Tab::Browse, Tab::AppPage, Tab::Updates, Tab::Installed] {
        state.active_tab = tab;
        state.selected_app = Some(app.clone());
        frame(&state);
        let mut focus = StoreFocus::new();
        focus.sync(&state, 1200);
        for button in state.focus_buttons.borrow().iter() {
            assert!(
                focus
                    .fm
                    .accessible_nodes()
                    .iter()
                    .any(|n| n.3.x == button.rect.x
                        && n.3.y == button.rect.y
                        && n.3.w == button.rect.w
                        && n.3.h == button.rect.h
                        && n.4 == button.enabled),
                "painted {} must be reachable with the same availability",
                button.name
            );
        }
        let nodes: Vec<_> = focus
            .fm
            .accessible_nodes()
            .into_iter()
            .filter(|n| n.4)
            .map(|n| (focus.fm.target_key(n.0).to_string(), n.3))
            .collect();
        assert!(nodes.len() > 5);
        for pair in nodes.windows(2) {
            let group = |r: sankasi_toolkit::Rect| if r.x < 200.0 { 0 } else { 1 };
            let (a, b) = (pair[0].1, pair[1].1);
            assert!(
                (group(a), a.y as i32, a.x as i32) <= (group(b), b.y as i32, b.x as i32),
                "visual reading order"
            );
        }
        for (key, r) in &nodes {
            assert!(matches!(
                focus.key(KEY_TAB, &Modifiers::default()),
                Outcome::Redraw
            ));
            assert_eq!(focus.fm.focused_key(), Some(key.as_str()));
            let Outcome::Click(x, y) = focus.key(KEY_ENTER, &Modifiers::default()) else {
                panic!("Enter activates {key}")
            };
            assert!(
                x as f32 >= r.x
                    && (x as f32) < r.x + r.w
                    && y as f32 >= r.y
                    && (y as f32) < r.y + r.h
            );
        }
        for (key, _) in nodes.iter().rev().skip(1).chain(nodes.last()) {
            focus.key(
                KEY_TAB,
                &Modifiers {
                    shift: true,
                    ..Default::default()
                },
            );
            assert_eq!(focus.fm.focused_key(), Some(key.as_str()));
        }
    }
}

#[test]
fn bl1374_store_card_action_is_keyboard_reachable_without_opening_its_page() {
    let mut state = StoreState::new_for_test();
    state.discover_all = true;
    frame(&state);
    let mut focus = StoreFocus::new();
    focus.sync(&state, 1200);
    let mut installed = false;
    for _ in 0..focus.fm.len() {
        focus.key(KEY_TAB, &Modifiers::default());
        if focus
            .fm
            .focused_target()
            .is_some_and(|t| t.name == "Install")
        {
            let mut image = Renderer::new(1200, 1000);
            draw_frame(
                &mut image,
                &Theme::dark(),
                &mut FontCache::new(13.0),
                &state,
            );
            focus.fm.draw_focus_ring(&mut image, &Theme::dark());
            let mut evidence = b"P6\n1200 1000\n255\n".to_vec();
            evidence.extend(
                image
                    .pixels()
                    .iter()
                    .flat_map(|&p| sankasi_toolkit::render::u32_to_rgb(p)),
            );
            std::fs::write(
                std::env::temp_dir().join("bl1374-store-focus.ppm"),
                evidence,
            )
            .unwrap();
            let Outcome::Click(x, y) = focus.key(KEY_ENTER, &Modifiers::default()) else {
                panic!()
            };
            assert!(matches!(
                state.handle_click(x, y, 1200),
                crate::state::ClickAction::Install(_)
            ));
            assert_eq!(
                state.active_tab,
                Tab::Browse,
                "keyboard reached the action, not only the card body"
            );
            installed = true;
            break;
        }
    }
    assert!(installed, "at least one actual Install button traversed");
    state.confirm_remove = Some("fixture".into());
    frame(&state);
    focus.sync(&state, 1200);
    let nodes = focus.fm.accessible_nodes();
    assert_eq!(nodes.len(), 2, "modal traps background controls");
    focus.key(KEY_TAB, &Modifiers::default());
    assert_eq!(focus.fm.focused_key(), Some("remove-cancel"));
    let Outcome::Click(x, y) = focus.key(KEY_ENTER, &Modifiers::default()) else {
        panic!()
    };
    assert_eq!(
        crate::confirm::hit_test(1200, 1000, x, y),
        crate::confirm::Hit::Cancel
    );
}

#[test]
fn bl1374_store_review_tab_focus_types_into_each_real_field_and_reaches_submit() {
    let mut state = StoreState::new_for_test();
    state.selected_app = Some(state.catalog.all_by_name()[0].clone());
    state.active_tab = Tab::AppPage;
    state.reviews_open = true;
    state.review_draft = Some(crate::state::ReviewDraft {
        stars: 4,
        summary: String::new(),
        text: String::new(),
        in_text: false,
        consent: false,
    });
    frame(&state);
    let mut focus = StoreFocus::new();
    focus.sync(&state, 1200);
    assert!(
        focus
            .fm
            .accessible_nodes()
            .iter()
            .all(|n| focus.fm.target_key(n.0).starts_with("review-")),
        "review form traps background controls"
    );
    for (key, text) in [
        ("review-FieldSummary", "Summary"),
        ("review-FieldText", "Review body"),
    ] {
        let mut reached = false;
        for _ in 0..focus.fm.len() {
            focus.key(KEY_TAB, &Modifiers::default());
            focus.entered_field(&mut state);
            if focus.fm.focused_key() == Some(key) {
                reached = true;
                break;
            }
        }
        assert!(reached, "actual field reached through Tab");
        assert!(state.review_text(text));
    }
    assert_eq!(state.review_draft.as_ref().unwrap().summary, "Summary");
    assert_eq!(state.review_draft.as_ref().unwrap().text, "Review body");
    frame(&state);
    focus.sync(&state, 1200);
    let mut submitted = false;
    for _ in 0..focus.fm.len() {
        focus.key(KEY_TAB, &Modifiers::default());
        focus.entered_field(&mut state);
        if focus.fm.focused_key() == Some("review-Submit") {
            let Outcome::Click(x, y) = focus.key(KEY_ENTER, &Modifiers::default()) else {
                panic!()
            };
            let _ = state.handle_click(x, y, 1200);
            submitted = true;
            break;
        }
    }
    assert!(
        submitted && state.review_draft.as_ref().unwrap().consent,
        "keyboard reaches the real consent step without sending a review"
    );
}
