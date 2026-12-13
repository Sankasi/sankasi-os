//! BL1127, ported to the Looks like cards by BL1523: the real Display pane and its acknowledged scale actions. The intent
//! of each test is kept: one control per monitor in the shared control column, the real scale preview path with
//! Keep/Revert, keyboard focus that never applies anything by itself, accessibility names, stale actions refused, and the
//! pane's scroll range unchanged.
use super::*;

fn heads(scale: f64) -> Vec<crate::wlr_outputs::WlrHead> {
    vec![crate::wlr_outputs::WlrHead {
        name: "BL1127-DP".into(),
        width: 1920,
        height: 1080,
        refresh_hz: 60,
        scale,
        enabled: true,
        position: (0, 0),
        transform: wayland_client::protocol::wl_output::Transform::Normal,
    }]
}

#[test]
fn bl1127_closed_scale_is_one_compact_row_in_the_control_column() {
    crate::desktop_config::with_live_heads_for_test(heads(1.25), || {
        let theme = Theme::dark();
        let mut frame = Renderer::new(1000, 1200);
        frame.clear(theme.bg);
        hits::clear();
        draw_display(&mut frame, &theme, &mut FontCache::new(13.0), 260, 20, 700);
        // folded: the one in use, a stepper and Show all; no five cards until asked (BL1806)
        assert_eq!(looks_like::card_rects().len(), 1, "one monitor folded: one miniature");
        assert!(hits::all().iter().any(|h| h.act == Act::LooksLikeToggle("BL1127-DP".into())), "Show all");
        // BL9005: BL5180 removed the Resolution row; the Looks like row's toggle ends at the control column's right edge
        let res = hits::all().into_iter().find(|h| matches!(h.act, Act::LooksLikeToggle(_))).expect("the Looks like toggle");
        let right = looks_like::row_right_edge("BL1127-DP").unwrap();
        assert!((0..5).contains(&(res.x + res.w - right)), "the row ends at the control column's right edge: {} vs {right}", res.x + res.w);
        // 1.25x is none of this panel's five modes: it stays visible, no preset is selected
        assert_paints_scale_via(&frame, &theme, "BL1127-DP", 125);
    });
}

fn assert_paints_scale_via(frame: &Renderer, theme: &Theme, name: &str, pct: u32) {
    looks_like::assert_paints_scale(frame, theme, name, pct);
}

struct Reset;
impl Drop for Reset {
    fn drop(&mut self) {
        crate::desktop_config::remove_fake_output_backend();
    }
}

fn raw_config() -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(crate::desktop_config::config_path()).unwrap_or_else(|_| "{}".into())).unwrap()
}

#[test]
fn bl1127_pointer_keyboard_accessibility_and_stale_actions_use_the_real_scale_preview_path() {
    looks_like::expand("BL1127-DP", true);
    use crate::desktop_config::{self as dc, DisplayOutput, FakeOutputBackend};
    dc::install_fake_output_backend(FakeOutputBackend::new(vec![DisplayOutput {
        name: "BL1127-DP".into(),
        width: 1920,
        height: 1080,
        refresh_hz: 60,
        scale: 1.0,
        primary: true,
    }]));
    let _reset = Reset;
    crate::display_layout::install_test_positions(vec![("BL1127-DP".into(), 0, 0)]);
    crate::desktop_config::with_live_heads_for_test(heads(1.0), || {
        let mut state = crate::state::SettingsState::new();
        state.set_active_panel(0);
        let draw = || {
            let mut f = Renderer::new(1000, 1200);
            f.clear(Theme::dark().bg);
            hits::clear();
            draw_display(&mut f, &Theme::dark(), &mut FontCache::new(13.0), 260, 20, 700);
            f
        };
        let frame = draw();
        // 1080p, no EDID size: 1x default, the third card; the five modes of the spec table
        let cards: Vec<_> = hits::all().into_iter().filter_map(|h| match h.act { Act::LooksLike(n, w, hh) if n == "BL1127-DP" => Some((w, hh)), _ => None }).collect();
        assert_eq!(cards, vec![(1600, 900), (1792, 1008), (1920, 1080), (2048, 1152), (2240, 1260)]);
        assert_eq!(looks_like::painted_selection(&frame, &Theme::dark(), "BL1127-DP"), vec![(1920, 1080)]);
        let tree = crate::a11y_tree::tree(&state, &sankasi_toolkit::focus::FocusManager::new());
        let names: Vec<_> = tree.nodes.iter().filter(|n| n.name.contains("BL1127-DP looks like")).map(|n| n.name.clone()).collect();
        assert_eq!(names.len(), 5, "every card is exposed to assistive technology: {names:?}");
        assert!(names.iter().any(|n| n.ends_with("1920 \u{d7} 1080")));

        // keyboard: moving focus onto a card applies nothing; activating it starts the preview
        let before = raw_config();
        let mut focus = sankasi_toolkit::focus::FocusManager::new();
        crate::focusnav::sync(&mut focus, &state, (1000, 1200));
        assert!(focus.focus_key(&format!("{:?}", Act::LooksLike("BL1127-DP".into(), 1600, 900))));
        assert_eq!(raw_config(), before, "focus alone cannot apply a scale (BL1525)");
        assert!(!crate::display_layout::pending());
        crate::focusnav::activate(&mut state, &focus, focus.focused_id().unwrap());
        assert!(crate::display_layout::pending(), "a choice requires Keep/Revert acknowledgement");
        let c = raw_config();
        assert_eq!(c["display_looks_like"], serde_json::json!([1600, 900]));
        assert_eq!(c["display_scale"].as_f64().unwrap(), 1920.0 / 1600.0);
        crate::display_layout::revert().unwrap();
        assert_eq!(raw_config()["display_looks_like"], serde_json::Value::Null, "revert restores the file exactly");
        assert_eq!(dc::load().display_scale, before["display_scale"].as_f64().unwrap_or(dc::load().display_scale));

        // pointer: a click on the 2048 x 1152 card (a desktop larger than the panel) previews it and Keep makes it stay
        let _ = draw();
        let (x, y) = hits::centre_of(&Act::LooksLike("BL1127-DP".into(), 2048, 1152)).unwrap();
        state.pointer_down(x, y);
        state.pointer_up();
        assert!(crate::display_layout::pending());
        assert_eq!(raw_config()["display_looks_like"], serde_json::json!([2048, 1152]));
        crate::display_layout::keep().unwrap();
        assert_eq!(raw_config()["display_looks_like"], serde_json::json!([2048, 1152]), "Keep persists the choice");

        // a click outside every card changes nothing
        let night = dc::load().night_light;
        let _ = draw();
        let (nx, ny) = hits::centre_of(&Act::NightLight).unwrap();
        let cfg_before = raw_config()["display_looks_like"].clone();
        state.pointer_down(nx, ny);
        state.pointer_up();
        assert_eq!(raw_config()["display_looks_like"], cfg_before);
        let _ = night;

        // stale or forged actions cannot apply a scale
        assert!(hits::perform(&Act::LooksLike("BL1127-DP".into(), 1234, 777)).is_err(), "not one of the five modes");
        assert!(hits::perform(&Act::LooksLike("no-such-output".into(), 1920, 1080)).is_err(), "a disconnected monitor");
        // leaving the pane draws nothing for it
        state.set_active_panel(1);
        assert!(!crate::display_layout::pending());
    });
}

#[test]
fn bl1127_cards_stay_in_the_viewport_without_changing_scroll_extent_and_disconnect_removes_them() {
    hits::clear();
    looks_like::begin_frame();
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut frame = Renderer::new(600, 400);
    frame.clear(theme.bg);
    looks_like::expand("near-edge", true);
    let h = looks_like::block(&mut frame, &theme, &mut font, 20, 20, 560, "near-edge", None, (1920, 1080), None, 1.0);
    let bottom = CONTENT_BOTTOM.with(|b| b.get());
    assert!(bottom >= 20 + h - 1 && bottom <= 20 + h + 1, "the row's card is the pane's content: {bottom} vs {}", 20 + h);
    let cards = looks_like::card_rects();
    assert_eq!(cards.len(), 5);
    assert!(cards.iter().all(|c| c.0 >= 20 && c.0 + c.2 as i32 <= 580 && c.1 >= 20 && c.1 + c.3 as i32 <= 20 + h), "every card inside its card");
    // the next topology has no such output: its cards are gone and a stale click is refused
    looks_like::begin_frame();
    assert!(looks_like::drawn_outputs().is_empty());
    assert!(looks_like::choose("near-edge", 1920, 1080).is_err(), "removed-output choices cannot be applied");
}

#[test]
fn bl1523_with_no_monitor_known_the_five_cards_are_still_drawn_and_inert() {
    let runtime = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    crate::desktop_config::install_fake_output_backend(crate::desktop_config::FakeOutputBackend::new(vec![]));
    let _reset = Reset;
    let theme = Theme::dark();
    let mut frame = Renderer::new(1000, 1200);
    frame.clear(theme.bg);
    hits::clear();
    draw_display(&mut frame, &theme, &mut FontCache::new(13.0), 260, 20, 700);
    assert_eq!(looks_like::card_rects().len(), 1, "the row is there (folded), as the old disabled dropdown was");
    assert!(!hits::all().iter().any(|h| matches!(h.act, Act::LooksLike(..))), "with no monitor nothing can be chosen");
    assert!(looks_like::drawn_outputs().is_empty());
}

/// BL1748 (docs/design/scaling-and-splash.md section 1, Settings > Display): a row of five cards per monitor, each a miniature
/// desktop with windows proportional to the mode's logical size, `Looks like W x H` under every card, `W x H @ S x` in secondary
/// text under the selected one only, one row per monitor.
#[test]
fn bl1748_two_monitors_two_rows_of_five_cards_with_the_spec_labels_and_proportional_miniatures() {
    looks_like::expand("BL1748-A", true);
    looks_like::expand("BL1748-B", true);
    let head = |name: &str, w: u32, h: u32, scale: f64, x: i32| crate::wlr_outputs::WlrHead {
        name: name.into(),
        width: w,
        height: h,
        refresh_hz: 60,
        scale,
        enabled: true,
        position: (x, 0),
        transform: wayland_client::protocol::wl_output::Transform::Normal,
    };
    let runtime = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    crate::display_layout::install_test_positions(vec![("BL1748-A".into(), 0, 0), ("BL1748-B".into(), 1920, 0)]);
    // A: 1080p at its default; B: 4K at 1.5x, the "Looks like 2560 x 1440" card
    let heads = vec![head("BL1748-A", 1920, 1080, 1.0, 0), head("BL1748-B", 3840, 2160, 1.5, 1920)];
    crate::desktop_config::with_live_heads_for_test(heads, || {
        let theme = Theme::dark();
        let mut frame = Renderer::new(1000, 1600);
        frame.clear(theme.bg);
        hits::clear();
        draw_display(&mut frame, &theme, &mut FontCache::new(13.0), 260, 20, 700);
        let mut names = looks_like::drawn_outputs();
        names.sort();
        assert_eq!(names, vec!["BL1748-A".to_string(), "BL1748-B".to_string()], "one row per monitor");
        for (name, sizes, selected) in [
            ("BL1748-A", [(1600, 900), (1792, 1008), (1920, 1080), (2048, 1152), (2240, 1260)], 2usize),
            ("BL1748-B", [(1536, 864), (1680, 945), (1920, 1080), (2560, 1440), (3008, 1692)], 3usize),
        ] {
            let cards = looks_like::drawn_cards(name);
            assert_eq!(cards.len(), 5, "{name}: five cards");
            for (i, (c, (w, h))) in cards.iter().zip(sizes).enumerate() {
                assert_eq!((c.width, c.height), (w, h));
                assert_eq!(c.label, format!("{w} \u{d7} {h}"), "{name} card {i}: the size under the card (the header says Looks like once)");
                assert_eq!(c.selected, i == selected, "{name} card {i}");
                // secondary text under the selected card only
                assert_eq!(c.secondary.is_some(), i == selected, "{name} card {i}: secondary text only under the selected one");
                // the Default tag is on the middle card
                assert_eq!(c.tag, (i == 2).then_some("Default"), "{name} card {i}");
            }
            let sel = &cards[selected];
            // BL9005 (BL5194): the secondary under the selected card is the scale only; the dimensions are the card's own label
            let want = if name == "BL1748-A" { "@ 1\u{d7}" } else { "@ 1.5\u{d7}" };
            assert_eq!(sel.secondary.as_deref(), Some(want), "{name}: `{{W}} x {{H}} @ {{scale}}x` under the selected card");
            // the miniature's window is as large, in proportion to the thumbnail, as a window of fixed logical size is on that
            // desktop: window width x logical width is the same for every mode (within a pixel of rounding)
            let products: Vec<f64> = cards.iter().map(|c| c.miniature_window_w as f64 * c.width as f64 / c.miniature_w as f64).collect();
            for p in &products {
                assert!((p - 640.0).abs() < 640.0 * 0.06, "{name}: window x logical width = {p}, wanted about 640");
            }
            // and so a larger desktop shows a smaller window
            assert!(cards.windows(2).all(|w| w[0].miniature_window_w >= w[1].miniature_window_w));
        }
    });
}

fn one_head(scale: f64) -> Vec<crate::wlr_outputs::WlrHead> {
    heads(scale)
}

/// BL1806: the Looks like choice is a compact row, so Resolution, the choice, Brightness, Night Light and the rest of the Display
/// pane fit a 1920 x 1080 window with one monitor, with nothing past the clip edge and no scrolling (the five cards pushed Night Light
/// below the first view in review 2026-11-27-2252).
#[test]
fn bl1806_display_fits_a_1920x1080_window_without_scrolling() {
    let runtime = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    crate::display_layout::install_test_positions(vec![("BL1127-DP".into(), 0, 0)]);
    looks_like::expand("BL1127-DP", false);
    crate::desktop_config::with_live_heads_for_test(one_head(1.0), || {
        let theme = Theme::dark();
        let (w, h) = (1920u32, 1080u32);
        let mut buf = Renderer::new(w, h);
        let mut font = FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        let mut fm = sankasi_toolkit::focus::FocusManager::new();
        let mut state = crate::state::SettingsState::new();
        state.set_active_panel(0);
        crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        assert_eq!(state.max_scroll(), 0, "the whole Display pane is in the first view");
        let all = hits::all();
        for (what, act) in [
            ("Night Light", Act::NightLight),
            ("the Looks like row", Act::LooksLikeToggle("BL1127-DP".into())),
        ] {
            let hit = all.iter().find(|x| x.act == act).unwrap_or_else(|| panic!("{what} is drawn"));
            assert!(hit.y >= 0 && hit.y + hit.h <= h as i32, "{what} inside the viewport: y {} h {}", hit.y, hit.h);
        }
        let night = all.iter().filter(|x| matches!(x.act, Act::NightLight | Act::NlSchedule(_) | Act::NlStrength { .. } | Act::NlTemperature { .. })).map(|x| x.y + x.h).max().unwrap();
        assert!(night <= h as i32 - 16, "Night Light ends {} px inside the window", h as i32 - night);
        // nothing painted past the clip edge: the pane's content ends inside the window with the scroll gutter
        assert!(crate::panels::content_bottom() <= h as i32, "content ends at {}", crate::panels::content_bottom());
        // the folded row is compact: one 78 px card, not a 200 px block
        let toggle = all.iter().find(|x| x.act == Act::LooksLikeToggle("BL1127-DP".into())).unwrap();
        assert!(toggle.h <= 40);
        assert_eq!(looks_like::card_rects().len(), 1);
    });
}

/// BL1807: the Night Light group has the inset every group has under its last label, and the pane's scroll end leaves a gutter of at
/// least 16 px under the last group.
#[test]
fn bl1807_night_light_keeps_its_bottom_inset_and_the_scroll_end_leaves_a_gutter() {
    let runtime = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    crate::display_layout::install_test_positions(vec![("BL1127-DP".into(), 0, 0)]);
    // a window too short for the pane: it scrolls, and the end of the scroll is what is measured
    crate::desktop_config::with_live_heads_for_test(one_head(1.0), || {
        let theme = Theme::dark();
        let (w, h) = (1280u32, 640u32);
        let mut font = FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        let mut fm = sankasi_toolkit::focus::FocusManager::new();
        let mut state = crate::state::SettingsState::new();
        state.set_active_panel(0);
        let mut buf = Renderer::new(w, h);
        crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let max = state.max_scroll();
        assert!(max > 0, "the pane scrolls in a 640 px window");
        state.scroll_by(max);
        let mut buf = Renderer::new(w, h);
        crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let bottom = crate::panels::content_bottom();
        assert!(bottom <= h as i32 - 16, "the last group ends {} px above the clip edge", h as i32 - bottom);
        // the Night Light group: its card ends 12 px under the last thing its block draws (the preview labels)
        let nl_cards: Vec<_> = crate::panels::spacing_cards().into_iter().filter(|(y0, y1)| {
            hits::all().iter().any(|x| x.act == Act::NightLight && x.y >= *y0 && x.y + x.h <= *y1)
        }).collect();
        assert_eq!(nl_cards.len(), 1, "one card holds the Night Light switch");
        let mut probe = Renderer::new(w + 64, 1000);
        let card_w = crate::search_view::MAX_CONTENT_W;
        let end = crate::panels::night_light_probe_end(&mut probe, &theme, &mut font, card_w);
        let (y0, y1) = nl_cards[0];
        assert_eq!(y1 - y0, end + 12, "12 px under the last label, as every group");
    });
}

/// BL1808: "Looks like" is said once (the group header), the five miniatures show the size difference with their windows (as large,
/// in proportion, as the desktop is small) and unselected cards carry no helper text.
#[test]
fn bl1808_the_label_is_said_once_and_the_miniatures_show_the_size_ratio() {
    let runtime = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    crate::display_layout::install_test_positions(vec![("BL1127-DP".into(), 0, 0)]);
    looks_like::expand("BL1127-DP", true);
    crate::desktop_config::with_live_heads_for_test(one_head(1.0), || {
        let theme = Theme::dark();
        let mut frame = Renderer::new(1000, 1400);
        frame.clear(theme.bg);
        hits::clear();
        draw_display(&mut frame, &theme, &mut FontCache::new(13.0), 260, 20, 700);
        assert_eq!(looks_like::occurrences("Looks like"), 1, "the words are in the group header once, not under every card");
        let cards = looks_like::drawn_cards("BL1127-DP");
        assert_eq!(cards.len(), 5);
        // the window of each miniature is the ratio of the logical widths smaller or larger than its neighbour's
        for a in 0..5 {
            for b in a + 1..5 {
                let (wa, wb) = (cards[a].miniature_window_w as f64, cards[b].miniature_window_w as f64);
                let want = cards[b].width as f64 / cards[a].width as f64;
                assert!((wb / wa - 1.0 / want).abs() < 0.08 * (1.0 / want), "cards {a} and {b}: window width ratio {} vs 1/{want}", wb / wa);
            }
        }
        // helper text only under the selected card
        assert_eq!(cards.iter().filter(|c| c.secondary.is_some()).count(), 1);
        assert!(cards.iter().filter(|c| !c.selected).all(|c| c.secondary.is_none()));
        // folded, the words are still said once
        looks_like::expand("BL1127-DP", false);
        hits::clear();
        draw_display(&mut frame, &theme, &mut FontCache::new(13.0), 260, 20, 700);
        assert_eq!(looks_like::occurrences("Looks like"), 1);
    });
}

/// The folded row's stepper previews the neighbouring modes and Show all toggles the five cards.
#[test]
fn bl1806_the_stepper_and_show_all_work_on_the_folded_row() {
    use crate::desktop_config::{self as dc, DisplayOutput, FakeOutputBackend};
    dc::install_fake_output_backend(FakeOutputBackend::new(vec![DisplayOutput {
        name: "BL1127-DP".into(), width: 1920, height: 1080, refresh_hz: 60, scale: 1.0, primary: true,
    }]));
    let _reset = Reset;
    let runtime = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    crate::display_layout::install_test_positions(vec![("BL1127-DP".into(), 0, 0)]);
    looks_like::expand("BL1127-DP", false);
    crate::desktop_config::with_live_heads_for_test(heads(1.0), || {
        let mut state = crate::state::SettingsState::new();
        state.set_active_panel(0);
        let draw = || {
            let mut f = Renderer::new(1000, 1200);
            f.clear(Theme::dark().bg);
            hits::clear();
            draw_display(&mut f, &Theme::dark(), &mut FontCache::new(13.0), 260, 20, 700);
        };
        draw();
        let modes: Vec<(u32, u32)> = hits::all().into_iter().filter_map(|h| match h.act { Act::LooksLike(n, w, hh) if n == "BL1127-DP" => Some((w, hh)), _ => None }).collect();
        assert!(modes.contains(&(1792, 1008)) && modes.contains(&(2048, 1152)) && modes.contains(&(1920, 1080)), "previous, next and the one in use: {modes:?}");
        assert_eq!(modes.len(), 3);
        // next: 2048 x 1152, a preview with Keep / Revert
        let (x, y) = hits::centre_of(&Act::LooksLike("BL1127-DP".into(), 2048, 1152)).unwrap();
        state.pointer_down(x, y);
        state.pointer_up();
        assert!(crate::display_layout::pending());
        assert_eq!(raw_config()["display_looks_like"], serde_json::json!([2048, 1152]));
        crate::display_layout::revert().unwrap();
        // the already selected one changes nothing and starts no preview
        draw();
        assert!(hits::perform(&Act::LooksLike("BL1127-DP".into(), 1920, 1080)).is_ok());
        assert!(!crate::display_layout::pending(), "choosing what is in use is not a change");
        // Show all, then Show fewer
        let (x, y) = hits::centre_of(&Act::LooksLikeToggle("BL1127-DP".into())).unwrap();
        state.pointer_down(x, y);
        state.pointer_up();
        draw();
        assert_eq!(looks_like::card_rects().len(), 5);
        let (x, y) = hits::centre_of(&Act::LooksLikeToggle("BL1127-DP".into())).unwrap();
        state.pointer_down(x, y);
        state.pointer_up();
        draw();
        assert_eq!(looks_like::card_rects().len(), 1);
    });
}

/// BL1806 design review material, not a check: the folded and the expanded Looks like row, rendered at 1920 x 1080, as PNGs in
/// `$SANKASI_BL1806_PNG_DIR` (default /tmp/bl1806-png): `cargo test -p sankasi-settings bl1806_png -- --ignored`.
#[test]
#[ignore]
fn bl1806_png_folded_and_expanded_at_1920x1080() {
    let dir = std::path::PathBuf::from(std::env::var_os("SANKASI_BL1806_PNG_DIR").unwrap_or_else(|| "/tmp/bl1806-png".into()));
    std::fs::create_dir_all(&dir).unwrap();
    let runtime = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    crate::display_layout::install_test_positions(vec![("BL1127-DP".into(), 0, 0)]);
    for (state_name, expanded) in [("folded", false), ("expanded", true)] {
        looks_like::expand("BL1127-DP", expanded);
        crate::desktop_config::with_live_heads_for_test(one_head(1.0), || {
            let theme = Theme::dark();
            let mut buf = Renderer::new(1920, 1080);
            let mut font = FontCache::new(13.0);
            let mut icons = sankasi_toolkit::icons::IconCache::new();
            let mut fm = sankasi_toolkit::focus::FocusManager::new();
            let mut state = crate::state::SettingsState::new();
            state.set_active_panel(0);
            crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            let rgb: Vec<u8> = buf.pixels().iter().flat_map(|&p| sankasi_toolkit::render::u32_to_rgb(p)).collect();
            let (w, h) = buf.size_px();
            image::save_buffer(dir.join(format!("display-{state_name}-1920x1080.png")), &rgb, w, h, image::ColorType::Rgb8).unwrap();
            eprintln!("BL1806: {state_name}: max_scroll {}", state.max_scroll());
        });
    }
}
