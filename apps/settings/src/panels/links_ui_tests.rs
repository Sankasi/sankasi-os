//! BL3470 to BL3474: the visuals of docs/design/settings-search-links-reset.md measured against the spec's numbers.
use super::*;
use crate::desktop_config;
use sankasi_toolkit::render::Renderer;

const W: u32 = 1040;
const H: u32 = 720;

fn isolated() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    crate::tenv::set_var("HOME", d.path());
    crate::tenv::set_var("XDG_CONFIG_HOME", d.path().join("config"));
    crate::pane_reset::reset_flow_for_test();
    reset_toasts_for_test();
    hits::clear();
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    d
}

fn frame() -> (Renderer, Theme, FontCache) {
    let theme = Theme::dark();
    let mut buf = Renderer::new(W, H);
    buf.clear(theme.token("panel").unwrap_or(theme.panel));
    (buf, theme, FontCache::new(13.0))
}

fn logged(text: &str) -> bool {
    TEXT_LOG.with(|l| l.borrow().iter().any(|(t, _, _)| t == text))
}

fn differs(a: &Renderer, b: &Renderer, r: (i32, i32, i32, i32)) -> bool {
    (r.1..r.1 + r.3).any(|y| (r.0..r.0 + r.2).any(|x| a.pixels()[(y as u32 * W + x as u32) as usize] != b.pixels()[(y as u32 * W + x as u32) as usize]))
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

// ---- BL3471 and BL3472: the toast ---------------------------------------------------------------------------------------------------------

#[test]
fn bl3471_the_toast_comes_in_over_fast_holds_four_seconds_and_leaves_over_instant() {
    let t0 = Instant::now();
    let p = |at: u64, reduced| phase(t0, t0, None, ERROR_HOLD, t0 + ms(at), reduced);
    assert_eq!(p(0, false), Some((0.0, 8)), "it starts 8 px low and clear");
    let (a, dy) = p(70, false).unwrap();
    assert!(a > 0.0 && a < 1.0 && dy > 0 && dy < 8, "mid-entry: {a} {dy}");
    assert_eq!(p(140, false), Some((1.0, 0)), "in over `fast` (140 ms)");
    assert_eq!(p(140 + 3999, false), Some((1.0, 0)), "4 s from the end of its entry");
    let (a, dy) = p(140 + 4000 + 40, false).unwrap();
    assert!(a > 0.0 && a < 1.0 && dy == 0, "leaving: {a}");
    assert_eq!(p(140 + 4000 + 80, false), None, "gone after `instant` (80 ms)");
    // Reduce Motion: there at once, no rise, and gone at once
    assert_eq!(p(0, true), Some((1.0, 0)));
    assert_eq!(p(140 + 3999, true), Some((1.0, 0)));
    assert_eq!(p(140 + 4000, true), None);
}

#[test]
fn bl3471_the_pointer_on_the_toast_starts_its_four_seconds_again() {
    let t0 = Instant::now();
    let idle = t0 + ms(3000);
    assert!(phase(t0, idle, None, ERROR_HOLD, t0 + ms(6900), false).is_some());
    assert!(phase(t0, idle, None, ERROR_HOLD, t0 + ms(7040), false).is_some(), "fading, not yet gone");
    assert!(phase(t0, idle, None, ERROR_HOLD, t0 + ms(7100), false).is_none());
}

#[test]
fn bl3472_the_undo_toast_lasts_thirty_seconds_and_leaves_over_instant_when_used() {
    let t0 = Instant::now();
    assert_eq!(phase(t0, t0, None, UNDO_HOLD, t0 + ms(29_000), false), Some((1.0, 0)));
    assert_eq!(phase(t0, t0, None, UNDO_HOLD, t0 + ms(30_300), false), None);
    let used = t0 + ms(5_000);
    let (a, _) = phase(t0, t0, Some(used), UNDO_HOLD, used + ms(40), false).unwrap();
    assert!(a > 0.0 && a < 1.0, "{a}");
    assert_eq!(phase(t0, t0, Some(used), UNDO_HOLD, used + ms(80), false), None);
    assert_eq!(phase(t0, t0, Some(used), UNDO_HOLD, used, true), None, "Reduce Motion: at once");
}

#[test]
fn the_toast_is_auto_fit_44_or_64_high_at_most_480_wide_and_24_above_the_bottom_edge() {
    assert_eq!(toast_size(200, None, Some(40)), (16 + 18 + 8 + 200 + 16 + 40 + 16, 44));
    assert_eq!(toast_size(200, Some(180), None), (16 + 18 + 8 + 200 + 16, 64));
    assert_eq!(toast_size(900, Some(10), None).0, 480);
    let (x, y) = toast_origin(1040, 720, 300, 44, 0);
    assert_eq!((x, y), (370, 720 - 24 - 44), "centred, 24 px above the bottom edge");
    assert_eq!(toast_origin(1040, 720, 300, 44, 52).1, 720 - 24 - 44 - 52);
}

#[test]
fn bl3471_an_invalid_link_draws_the_error_toast_with_its_label_sublabel_and_danger_icon_and_it_goes_away() {
    let _d = isolated();
    let (clear, theme, mut font) = frame();
    let t0 = Instant::now();
    show_error(t0);
    let (ww, wh) = (W as i32, H as i32);
    let lw = role_w(&mut font, Role::Headline, ERROR_LABEL);
    let sw = role_w(&mut font, Role::Caption, ERROR_SUB);
    let (w, h) = toast_size(lw, Some(sw), None);
    let (x, y) = toast_origin(ww, wh, w, h, 0);
    let area = (x - 2, y - 2, w + 4, h + 4);
    // at the first instant it is clear
    let mut buf = Renderer::new(W, H);
    buf.clear(theme.token("panel").unwrap_or(theme.panel));
    draw_toasts(&mut buf, &theme, &mut font, t0);
    assert!(!differs(&buf, &clear, area), "nothing yet at 0 ms");
    // in: the text, the sublabel, a danger-coloured icon and a different surface
    buf.clear(theme.token("panel").unwrap_or(theme.panel));
    draw_toasts(&mut buf, &theme, &mut font, t0 + ms(300));
    assert!(differs(&buf, &clear, area));
    assert!(logged(ERROR_LABEL) && logged(ERROR_SUB), "label and sublabel are drawn");
    assert_eq!(ERROR_LABEL, "Can\u{2019}t open that settings link");
    assert_eq!(ERROR_SUB, "The pane or setting doesn\u{2019}t exist.");
    let dg = danger(&theme);
    let reddish = (y..y + h).any(|py| (x + 16..x + 34).any(|px| {
        let c = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(py as u32 * W + px as u32) as usize]);
        (0..3).map(|k| (c[k] as i32 - dg[k] as i32).abs()).sum::<i32>() < 90
    }));
    assert!(reddish, "the alert icon is `danger`");
    assert!(error_visible(t0 + ms(300), false));
    // out
    buf.clear(theme.token("panel").unwrap_or(theme.panel));
    draw_toasts(&mut buf, &theme, &mut font, t0 + ms(140 + 4000 + 200));
    assert!(!differs(&buf, &clear, area), "gone");
    assert!(!error_visible(t0 + ms(5000), false));
}

#[test]
fn bl3472_confirming_a_reset_raises_the_undo_toast_with_an_undo_control_that_restores_the_values() {
    let _d = isolated();
    desktop_config::update(|c| c.pointer_speed = 1.7).unwrap();
    crate::pane_reset::request("Mouse & Touchpad").unwrap();
    crate::pane_reset::confirm().unwrap();
    assert_eq!(crate::pane_reset::toast_label().as_deref(), Some("Mouse & Touchpad reset to defaults"));
    let (mut buf, theme, mut font) = frame();
    let now = Instant::now();
    draw_toasts(&mut buf, &theme, &mut font, now + ms(300));
    assert!(logged("Mouse & Touchpad reset to defaults") && logged("Undo"));
    let undo = hits::all().into_iter().find(|h| h.act == hits::Act::PaneResetUndo).expect("Undo is a control");
    assert!(undo.h >= 28 - 4 && undo.w > 20, "{}x{}", undo.w, undo.h);
    assert!(undo_visible(now + ms(300), false));
    // pressing Undo restores the value and the toast leaves over 80 ms
    hits::perform(&hits::Act::PaneResetUndo).unwrap();
    assert_eq!(desktop_config::load().pointer_speed, 1.7);
    hits::clear();
    let t1 = now + ms(400);
    draw_toasts(&mut buf, &theme, &mut font, t1);
    assert!(hits::all().iter().all(|h| h.act != hits::Act::PaneResetUndo), "no Undo control once used");
    draw_toasts(&mut buf, &theme, &mut font, t1 + ms(200));
    assert!(!undo_visible(t1 + ms(200), false));
}

#[test]
fn bl3472_the_hold_restarts_while_the_pointer_is_on_the_undo_toast() {
    let _d = isolated();
    desktop_config::update(|c| c.pointer_speed = 1.7).unwrap();
    crate::pane_reset::request("Mouse & Touchpad").unwrap();
    crate::pane_reset::confirm().unwrap();
    crate::pane_reset::tick(25_000);
    crate::pane_reset::hold();
    crate::pane_reset::tick(25_000);
    assert!(crate::pane_reset::toast_label().is_some(), "25 s after the pointer left it, still 5 s in hand");
    crate::pane_reset::tick(6_000);
    assert!(crate::pane_reset::toast_label().is_none(), "30 s after it, gone");
}

// ---- BL3472: the footer button and the dialog --------------------------------------------------------------------------------------------

#[test]
fn bl3472_the_footer_button_is_28_high_right_aligned_16_from_the_edge_in_a_44_band() {
    assert_eq!(footer_button_rect(972, 720, 100), (972 - 124, 720 - 44 + 8, 124, 28), "on the content\'s right edge, 16 px inside the band");
    assert_eq!((FOOTER_H, FOOTER_BUTTON_H), (44, 28));
}

#[test]
fn bl3472_a_pane_with_something_to_reset_has_the_button_and_one_at_its_defaults_has_it_disabled() {
    let _d = isolated();
    let (mut buf, theme, mut font) = frame();
    desktop_config::update(|c| c.natural_scroll = true).unwrap();
    draw_footer(&mut buf, &theme, &mut font, "Mouse & Touchpad", 240, 972);
    let lw = role_w(&mut font, Role::Headline, RESET_LABEL);
    let (x, y, w, h) = footer_button_rect(972, H as i32, lw);
    let hit = hits::all().into_iter().find(|h| h.act == hits::Act::PaneReset("Mouse & Touchpad")).expect("the button is a control");
    assert_eq!((hit.x, hit.y, hit.w, hit.h), (x, y, w, h));
    assert!(logged("Reset to Defaults"));
    // a pane with no settings of its own has no footer
    hits::clear();
    draw_footer(&mut buf, &theme, &mut font, "About", 240, 972);
    assert!(hits::all().is_empty());
    // at its defaults the button is drawn but is not a control
    crate::pane_reset::reset("Mouse & Touchpad").unwrap();
    hits::clear();
    draw_footer(&mut buf, &theme, &mut font, "Mouse & Touchpad", 240, 972);
    assert!(hits::all().is_empty(), "disabled: no pointer target");
}

#[test]
fn bl3472_the_confirmation_dialog_is_420_wide_lists_the_changes_and_starts_on_cancel() {
    // BL9005: `pending` reads the live sound state; without the fake it queried the host's PipeWire and the test hung
    crate::sound::install_fake(crate::sound::FakePipeWire::new());
    let _d = isolated();
    desktop_config::update(|c| {
        c.pointer_speed = 1.7;
        c.natural_scroll = true;
    })
    .unwrap();
    crate::pane_reset::request("Mouse & Touchpad").unwrap();
    let d = super::spec3_ui::current_dialog().expect("the reset dialog");
    assert_eq!((d.title.as_str(), d.body.as_str(), d.confirm.as_str(), d.cancel.as_str()), ("Reset Mouse & Touchpad to defaults?", "These settings will change:", "Reset", "Cancel"));
    assert_eq!((d.width, d.pad), (420, 24));
    assert_eq!(d.list, ["Pointer speed", "Natural scrolling"]);
    let (mut buf, theme, mut font) = frame();
    super::spec3_ui::draw_dialog(&mut buf, &theme, &mut font, 240, 40, 700);
    for t in ["Reset Mouse & Touchpad to defaults?", "These settings will change:", "Pointer speed", "Natural scrolling", "Cancel", "Reset"] {
        assert!(logged(t), "{t} is drawn");
    }
    assert!(hits::all().iter().any(|h| h.act == hits::Act::PaneResetConfirm) && hits::all().iter().any(|h| h.act == hits::Act::PaneResetCancel));
    // Esc cancels and changes nothing
    let r = super::spec3_ui::dialog_key(sankasi_toolkit::focus::KEY_ESC).unwrap();
    assert!(r.is_ok());
    assert!(super::spec3_ui::current_dialog().is_none());
    assert_eq!(desktop_config::load().pointer_speed, 1.7);
    assert_eq!(super::spec3_ui::dialog_height_ex(1, false, 3), 24 + 24 + 8 + 18 + 12 + 18 * 3 + 8 * 2 + 24 + 32 + 24);
}

// ---- BL3473: the Copy Link glyph -----------------------------------------------------------------------------------------------------------

#[test]
fn bl3473_the_glyph_crosses_to_the_check_in_80_ms_holds_1_5_s_and_crosses_back() {
    let t0 = Instant::now();
    let m = |at: u64, r| check_mix(t0, t0 + ms(at), r);
    assert_eq!(m(0, false), 0.0);
    assert!(m(40, false) > 0.0 && m(40, false) < 1.0);
    assert_eq!(m(80, false), 1.0, "the check is whole after `instant`");
    assert_eq!(m(80 + 1499, false), 1.0, "held 1.5 s");
    assert!(m(80 + 1500 + 40, false) > 0.0 && m(80 + 1500 + 40, false) < 1.0, "and back over 80 ms");
    assert_eq!(m(80 + 1500 + 80, false), 0.0);
    // Reduce Motion: it swaps at once and the 1.5 s hold remains
    assert_eq!((m(0, true), m(1499, true), m(1500, true)), (1.0, 1.0, 0.0));
    assert_eq!((check_total(false), check_total(true)), (ms(1660), ms(1500)));
}

#[test]
fn bl3473_the_button_is_a_16_px_glyph_in_a_24_px_target_with_hover_fill_and_a_tooltip_after_400_ms() {
    let _d = isolated();
    assert_eq!((COPY_TARGET, COPY_GLYPH), (24, 16));
    let (mut buf, theme, mut font) = frame();
    let rest = {
        let mut b = Renderer::new(W, H);
        b.clear(theme.token("panel").unwrap_or(theme.panel));
        draw_copy_button(&mut b, &theme, &mut font, 0, 400, 300, 0.0, false);
        b
    };
    // the glyph is inside the target, 4 px from each side, and nothing is drawn outside the target
    assert!(differs(&rest, &buf, (404, 304, 16, 16)), "the glyph");
    assert!(!differs(&rest, &buf, (396, 296, 32, 4)) && !differs(&rest, &buf, (396, 324, 32, 4)), "nothing outside the target");
    // hovering fills the target
    note_pointer(412, 312);
    let mut hov = Renderer::new(W, H);
    hov.clear(theme.token("panel").unwrap_or(theme.panel));
    draw_copy_button(&mut hov, &theme, &mut font, 0, 400, 300, 0.0, false);
    assert!(differs(&rest, &hov, (400, 300, 4, 4)), "the hover fill reaches the corner of the target");
    assert!(!logged("Copy link"), "no tooltip before 400 ms");
    assert!(tooltip_pending(Instant::now()));
    std::thread::sleep(ms(420));
    draw_copy_button(&mut buf, &theme, &mut font, 0, 400, 300, 0.0, false);
    assert!(logged("Copy link"), "the tooltip after 400 ms");
    note_pointer(-50, -50);
}

#[test]
fn bl3473_clicking_a_result_s_copy_button_copies_its_link_and_does_not_open_the_row() {
    let _d = isolated();
    let mut state = crate::state::SettingsState::new();
    state.set_search_query("mute");
    let results = state.search_results().to_vec();
    assert!(!results.is_empty());
    let (mut buf, theme, mut font) = frame();
    crate::search_view::draw(&mut buf, &theme, &mut font, "mute", &results, 0, None);
    let r = crate::search_view::copy_rect(0, W);
    assert_eq!((r.2, r.3), (24, 24));
    assert_eq!(crate::search_view::copy_at(r.0 + 12, r.1 + 12, results.len()), Some(0));
    assert_eq!(crate::search_view::copy_at(r.0 - 2, r.1 + 12, results.len()), None);
    state.handle_click(r.0 + 12, r.1 + 12);
    let link = crate::host::link::search_result_link(results[0].panel_index, results[0].option_match).unwrap();
    assert_eq!(crate::panels::take_pending_clipboard().as_deref(), Some(link.as_str()));
    assert!(state.is_searching(), "the row did not open");
    assert!(crate::panels::search_link_active(Instant::now()));
}

// ---- BL3470: the empty state ----------------------------------------------------------------------------------------------------------

#[test]
fn bl3470_the_empty_state_is_a_48_px_icon_then_16_px_then_the_heading_then_8_px_then_the_body_centred() {
    let (ix, iy, hy, by) = empty_layout(272, 700, 108, 720);
    assert_eq!(hy - iy, 48 + 16, "icon, 16 px");
    assert_eq!(by - hy, 20 + 8, "the 20 px heading, 8 px");
    assert_eq!(ix, 272 + 350 - 24, "centred across the results column");
    let block = 48 + 16 + 20 + 8 + 18;
    assert_eq!(iy - 108, (720 - 108 - block) / 2, "centred in the viewport");
}

#[test]
fn bl3470_the_empty_state_says_no_settings_match_and_browse_categories_is_a_link_that_opens_the_categories() {
    let _d = isolated();
    let (mut buf, theme, mut font) = frame();
    let rect = draw_empty_state(&mut buf, &theme, &mut font, 272, 700, 108);
    assert!(logged("No settings match") && logged("browse categories") && logged("Try a different term, or "));
    assert!(empty_link_at(rect.0 + 4, rect.1 + 4) && !empty_link_at(rect.0 - 10, rect.1 + 4));
    // the link is `text_action`, and `text_action_hover` with the pointer on it
    let colour_of = |t: &str| TEXT_LOG.with(|l| l.borrow().iter().rev().find(|(x, _, _)| x == t).map(|(_, c, _)| *c));
    assert_eq!(colour_of("browse categories"), Some(theme.text_action()));
    note_pointer(rect.0 + 4, rect.1 + 4);
    draw_empty_state(&mut buf, &theme, &mut font, 272, 700, 108);
    assert_eq!(colour_of("browse categories"), Some(theme.text_action_hover()));
    note_pointer(-50, -50);
    // Tab lands on it, Esc gives the focus back, Enter and a click open the categories and focus the first tile
    let mut state = crate::state::SettingsState::new();
    state.set_search_query("qzqzqzqz");
    assert!(state.search_results().is_empty());
    assert!(state.search_key(sankasi_toolkit::focus::KEY_TAB) && empty_link_focused());
    assert!(state.search_key(sankasi_toolkit::focus::KEY_ESC) && !empty_link_focused());
    state.search_key(sankasi_toolkit::focus::KEY_TAB);
    assert!(state.search_key(28));
    assert!(!state.is_searching() && take_browse_request(), "the search ended and the first tile is to be focused");
    state.set_search_query("qzqzqzqz");
    draw_empty_state(&mut buf, &theme, &mut font, 272, 700, 108);
    state.handle_click(rect.0 + 4, rect.1 + 4);
    assert!(!state.is_searching() && take_browse_request());
}

// ---- BL3474: the preview in the Accessibility pane ------------------------------------------------------------------------------------

#[test]
/// BL3474 re-derived per BL9486 (astra54/appearance-motion-demonstrator):
/// the preview is now a 240×120 landscape canvas (was 120×120 square) with
/// a 128×96 miniature window (was 64×48). The test verifies static rendering
/// under Reduce Motion, correct return height, and centred window geometry.
fn bl3474_the_preview_is_a_240x120_landscape_below_the_reduce_motion_toggle_and_is_static_with_a_reduced_label_when_on() {
    let _d = isolated();
    let (mut buf, theme, mut font) = frame();
    super::draw_accessibility_for_test(&mut buf, &theme, &mut font, 272, 16, 700);
    assert!(logged("Reduce motion") && logged("Preview"), "the toggle and the preview's label");
    assert!(hits::all().iter().any(|h| h.act == hits::Act::ReduceMotion), "the toggle is a control");
    // BL9486: the Preview button beside the switch also registers a hit target.
    assert!(hits::all().iter().any(|h| matches!(h.act, hits::Act::ReduceMotionPreview)),
        "BL9486: Preview button must register a ReduceMotionPreview hit target");
    assert!(!logged("Reduced"), "no label while motion is on");
    let toggle = hits::all().into_iter().find(|h| h.act == hits::Act::ReduceMotion).unwrap();
    // the toggle's pane setting turns it on: the preview shows the final frame with its label, the same on every draw
    desktop_config::update(|c| c.reduce_motion = true).unwrap();
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    super::draw_accessibility_for_test(&mut buf, &theme, &mut font, 272, 16, 700);
    assert!(logged("Reduced"));
    let top = toggle.y + toggle.h + 12;
    let (mut a, mut b) = (Renderer::new(W, H), Renderer::new(W, H));
    a.clear(theme.token("panel").unwrap_or(theme.panel));
    b.clear(theme.token("panel").unwrap_or(theme.panel));
    let end = draw_preview(&mut a, &theme, &mut font, 272, top, true);
    std::thread::sleep(ms(300));
    draw_preview(&mut b, &theme, &mut font, 272, top, true);
    // BL9486: static region is now 240×120 landscape instead of 120×120 square.
    assert!(!differs(&a, &b, (272, top, 240, 120)), "static while Reduce Motion is on");
    // BL9486: return height accounts for 120 px canvas + 8 px gap + 16 px label area.
    assert_eq!(end, top + 120 + 8 + 16);
    assert!(!preview_running(Instant::now()), "nothing to redraw while it is still");
    // BL9486: the miniature window is 128×96 centred within the 240×120 canvas at scale 1.
    // Centre of canvas: (272 + 120, top + 60). Window half-size: (64, 48).
    assert_eq!(preview_window(272, top, 1.0), (272 + 120 - 64, top + 60 - 48, 128, 96));
}

#[test]
fn bl3474_with_motion_on_the_preview_keeps_the_window_drawing() {
    let _d = isolated();
    let (mut buf, theme, mut font) = frame();
    draw_preview(&mut buf, &theme, &mut font, 272, 300, false);
    assert!(preview_running(Instant::now()));
    assert!(animating(Instant::now()));
}

#[test]
fn no_forbidden_surface_tokens_in_the_new_visuals() {
    for src in [include_str!("links_ui.rs"), include_str!("../search_view.rs"), include_str!("../ui_glyphs.rs")] {
        for bad in ["surface.elevated", "surface.interactive", "surface.overlay", "\"elevated\"", "\"interactive\"", "\"overlay\""] {
            assert!(!src.contains(bad), "{bad}");
        }
    }
}
