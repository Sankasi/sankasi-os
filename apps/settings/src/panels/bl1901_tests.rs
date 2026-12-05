//! BL1901: the folded scale chooser's stepper is two chevron buttons named "Previous scale" and "Next scale", Show all says what it
//! reveals (All scales) and lists every scale, and closing it returns focus to the chooser. Drawn through the real Display pane.
use super::*;
use sankasi_toolkit::focus::FocusManager;

const MON: &str = "BL1901-DP";

fn heads() -> Vec<crate::wlr_outputs::WlrHead> {
    vec![crate::wlr_outputs::WlrHead {
        name: MON.into(),
        width: 1920,
        height: 1080,
        refresh_hz: 60,
        scale: 1.0,
        enabled: true,
        position: (0, 0),
        transform: wayland_client::protocol::wl_output::Transform::Normal,
    }]
}

fn frame(state: &crate::state::SettingsState, fm: &mut FocusManager) -> Renderer {
    let mut buf = Renderer::new(1280, 1000);
    crate::draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), state, fm);
    buf
}

fn names() -> Vec<String> {
    hits::all().iter().filter(|h| matches!(&h.act, Act::LooksLike(n, ..) | Act::LooksLikeToggle(n) if n == MON)).map(|h| crate::a11y_tree::describe(&h.act).1).collect()
}

#[test]
fn bl1901_the_stepper_has_named_chevron_buttons_show_all_lists_every_scale_and_focus_returns_on_collapse() {
    let runtime = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    crate::display_layout::install_test_positions(vec![(MON.into(), 0, 0)]);
    looks_like::expand(MON, false);
    crate::desktop_config::with_live_heads_for_test(heads(), || {
        let mut state = crate::state::SettingsState::new();
        state.set_active_panel(0);
        let mut fm = FocusManager::new();
        let buf = frame(&state, &mut fm);
        crate::focusnav::sync(&mut fm, &state, buf.size());
        // the two stepper buttons and the toggle carry words
        let n = names();
        assert!(n.iter().any(|s| s == "Previous scale"), "{n:?}");
        assert!(n.iter().any(|s| s == "Next scale"), "{n:?}");
        assert!(n.iter().any(|s| s == "Show all scales"), "Show all says what it reveals: {n:?}");
        // and the same names reach the accessibility tree
        let tree = crate::a11y_tree::tree(&state, &fm);
        for want in ["Previous scale", "Next scale", "Show all scales"] {
            assert!(tree.nodes.iter().any(|node| node.name == want), "the tree has {want}");
        }
        // Show all lists every scale value
        hits::perform(&Act::LooksLikeToggle(MON.into())).unwrap();
        let _ = frame(&state, &mut fm);
        let cards = looks_like::drawn_cards(MON);
        assert_eq!(cards.len(), 5, "every scale value is listed");
        let mut sizes: Vec<_> = cards.iter().map(|c| (c.width, c.height)).collect();
        sizes.dedup();
        assert_eq!(sizes.len(), 5, "five different values");
        assert!(names().iter().any(|s| s == "Show fewer scales"), "the open state says what it does: {:?}", names());
        // focus on a card, then collapse: focus lands on the chooser's toggle, not on the sidebar
        let buf = frame(&state, &mut fm);
        crate::focusnav::sync(&mut fm, &state, buf.size());
        let card = hits::all().into_iter().find(|h| matches!(&h.act, Act::LooksLike(n, ..) if n == MON)).unwrap();
        assert!(fm.focus_key(&card.key()), "a card takes focus");
        hits::perform(&Act::LooksLikeToggle(MON.into())).unwrap();
        let buf = frame(&state, &mut fm);
        crate::focusnav::sync(&mut fm, &state, buf.size());
        assert_eq!(fm.focused_key(), Some(format!("{:?}", Act::LooksLikeToggle(MON.into())).as_str()), "focus returns to the chooser on collapse");
    });
}
