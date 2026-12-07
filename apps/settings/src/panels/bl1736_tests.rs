//! BL1736: About's Copy action puts the exact build on the clipboard and confirms for two seconds. Driven through the
//! real About pane: the click goes through the registered hit, the text is what the window would hand to the clipboard.
use super::*;
use std::time::{Duration, Instant};

fn draw_about_now(now: Instant) {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(960, 640);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    hits::clear();
    let flow = crate::about_updates::UpdateFlow::new();
    draw_about_at(&mut buf, &theme, &mut font, 220, 20, 700, &flow, now);
}

#[test]
fn bl1736_the_exact_build_string_for_the_fixture_version() {
    assert_eq!(
        crate::system_info::build_summary("0.1.0+202611280337.g84fad9474", None, "Debian 13"),
        "Sankasi OS 0.1.0 (base Debian 13, build 202611280337, 84fad9474)"
    );
    // a version with no build metadata takes the build id from os-release
    assert_eq!(crate::system_info::build_summary("0.1.0", Some("202611280337"), "Debian 13"), "Sankasi OS 0.1.0 (base Debian 13, build 202611280337)");
}

#[test]
fn bl1736_clicking_copy_queues_the_string_and_shows_copied_for_two_seconds_and_is_keyboard_reachable() {
    let _ = take_pending_clipboard();
    let t0 = Instant::now();
    draw_about_now(t0);
    let copy = hits::all().into_iter().find(|h| h.act == Act::CopyAll).expect("About has a Copy action even before any click");
    // keyboard reachable: it is one of the pane's focus targets
    let state = {
        let mut s = crate::state::SettingsState::new();
        s.set_active_panel(crate::state::PANELS.iter().position(|p| matches!(p, Panel::About)).unwrap());
        s
    };
    let mut fm = sankasi_toolkit::focus::FocusManager::new();
    let mut frame = Renderer::new(960, 640);
    state.draw_active_panel(&mut frame, &Theme::dark(), &mut FontCache::new(13.0), 220, 20, 700);
    crate::focusnav::sync(&mut fm, &state, frame.size());
    assert!(fm.accessible_nodes().iter().any(|n| fm.target_key(n.0).contains("CopyAll")), "Copy is reachable by keyboard");
    // the click
    assert_eq!(copy_button_label(t0), super::COPY_LABEL);
    // anchored on instants taken either side of the click, so a stalled machine cannot move the 2 s window under the test
    let before = Instant::now();
    hits::perform(&copy.act).unwrap();
    let now = Instant::now();
    // BL3131: the Copy All action copies the three-line OS/kernel/compositor block.
    assert_eq!(take_pending_clipboard().as_deref(), Some(crate::system_info::format_copy_all().as_str()));
    assert_eq!(copy_button_label(before), "Copied");
    assert_eq!(copy_button_label(before + Duration::from_millis(1900)), "Copied");
    assert_eq!(copy_button_label(now + Duration::from_millis(2100)), super::COPY_LABEL, "the confirmation ends after 2 s");
    // the pane's own drawing keeps the same hit target while it says Copied
    draw_about_now(before);
    assert!(hits::all().iter().any(|h| h.act == Act::CopyAll));
    assert!(copied_pending(before));
}
