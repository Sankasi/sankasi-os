//! BL1679: slow pane load and refused write (settings-host.md section 10, rows 3 and 7), through the live state.
use crate::host::loader;
use crate::panels::hits::{self, Act};
use crate::pane_clicks::{click, open};
use crate::state::{SettingsState, PANELS};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn frame(state: &SettingsState) -> (Renderer, Duration) {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1280, 1000);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    let t = Instant::now();
    state.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 800);
    (buf, t.elapsed())
}

#[test]
fn bl1679_a_slow_pane_paints_its_header_fast_and_a_loading_body_while_the_sidebar_stays_live() {
    let slow = PANELS.iter().position(|p| p.label() == "Display").unwrap();
    let other = PANELS.iter().position(|p| p.label() == "About").unwrap();
    loader::set_prepare(Some(Arc::new(move |i| {
        if i == slow {
            std::thread::sleep(Duration::from_secs(2));
        }
    })));
    let mut state = SettingsState::new();
    state.jump_to_panel(other);
    let _ = frame(&state); // the app has drawn before: fonts and icons are warm
    state.jump_to_panel(slow);
    assert!(state.pane_loading(), "the pane is still loading");
    let (buf, took) = frame(&state);
    assert!(took < Duration::from_millis(100), "the frame must not wait for the pane: {took:?}");
    assert!(hits::all().is_empty(), "the loading body has no controls yet");
    // the body is a loading state, not blank: something is painted in the detail area
    let theme = Theme::dark();
    let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
    let (w, h) = buf.size();
    let painted = (0..h).flat_map(|y| (272..272 + 800).map(move |x| (x, y))).filter(|&(x, y)| buf.pixels()[(y * w + x) as usize] != bg).count();
    assert!(painted > 200, "the loading state is drawn ({painted} px)");

    // the sidebar is interactive meanwhile: another pane opens and draws its real body at once
    state.handle_click(100, crate::layout::sidebar_top() + 36 * other as i32 + 4);
    assert_eq!(state.panel_labels()[state.active_panel_index()], "About");
    // its (instant) load step runs on a worker: it is ready within a couple of frames, long before the slow pane's 2 s
    let t = Instant::now();
    while state.pane_loading() && t.elapsed() < Duration::from_millis(250) {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!state.pane_loading());
    let _ = frame(&state);
    assert!(!hits::all().is_empty(), "About draws its controls");

    // back on the slow pane: ready after its load step, with its controls
    state.jump_to_panel(slow);
    let t = Instant::now();
    while state.pane_loading() && t.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(!state.pane_loading());
    let _ = frame(&state);
    assert!(!hits::all().is_empty(), "the loaded body registers its controls");
    loader::set_prepare(None);
}

#[test]
fn bl1679_a_refused_write_reverts_and_shows_the_reason_inline_within_one_frame() {
    let mut s = open("Privacy & Security");
    let before = crate::desktop_config::load().location_services;
    let (clean, _) = frame(&s);
    let clean_px = clean.pixels().to_vec();

    // the owner refuses the write
    hits::refuse_writes_for_test(Some("Location is managed by your administrator"));
    assert!(click(&mut s, &Act::LocationServices));
    assert_eq!(crate::desktop_config::load().location_services, before, "the control keeps the owner's value");
    let (shown, _) = frame(&s);
    let r = hits::refusal().expect("the refusal is kept");
    assert_eq!(r.0, Act::LocationServices);
    assert_eq!(r.1, "Location is managed by your administrator");
    assert_ne!(shown.pixels(), &clean_px[..], "the reason is painted inline in the very next frame");

    // no pending state: the next accepted write goes through and the reason is gone
    hits::refuse_writes_for_test(None);
    assert!(click(&mut s, &Act::LocationServices));
    assert_eq!(crate::desktop_config::load().location_services, !before);
    assert!(hits::refusal().is_none());
    // leaving the pane forgets any refusal
    hits::refuse_writes_for_test(Some("no"));
    assert!(click(&mut s, &Act::LocationServices));
    s.jump_to_panel(0);
    assert!(hits::refusal().is_none());
    hits::refuse_writes_for_test(None);
}
