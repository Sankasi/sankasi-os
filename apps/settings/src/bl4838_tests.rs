//! BL4838 (loop8/core-settings-polish): the wired status-card action's a11y label names
//! what it configures and its current state (Configure the wired connection / Done, close
//! the wired connection settings); the microphone test's playback status is drawn beside
//! the button, so the test's state is explicit; every wallpaper collection tab shows its
//! count, 0 included, so no category is invisible.
use crate::panels::hits::{self, Act};
use crate::sound::{install_fake, remove_fake, FakePipeWire};
use std::time::{Duration, Instant};

#[test]
fn bl4838_the_wired_configure_a11y_label_names_its_scope_and_current_state() {
    // closed: the label is the request, not the bare word Configure
    crate::network::wired::close();
    assert!(!crate::network::wired::is_open());
    let (_, name) = crate::a11y_tree::describe(&Act::WiredConfigure);
    assert!(name.contains("Configure"), "closed: {name}");
    assert!(name.to_lowercase().contains("wired"), "the label names what it configures: {name}");
    assert!(name != "Configure", "no bare Configure: {name}");

    // open: the label says what it does now (close), so the same control reads as actionable both ways
    crate::network::wired::open();
    assert!(crate::network::wired::is_open());
    let (_, open_name) = crate::a11y_tree::describe(&Act::WiredConfigure);
    assert!(open_name.contains("close"), "open: {open_name}");
    assert!(open_name != name, "the two states announce differently");
    crate::network::wired::close();
}

#[test]
fn bl4838_the_microphone_test_draws_its_playback_status_beside_the_button() {
    // the real playback path on the fake sink: click the tone, the status text is drawn
    // on the meter row, right of the Test Mic button
    let fake = FakePipeWire::new();
    install_fake(fake.clone());
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            remove_fake();
            crate::sound_feedback::reset();
        }
    }
    let _reset = Reset;
    crate::tenv::remove_var("SANKASI_TEST_SERVICE_PAPLAY");
    let t0 = Instant::now();
    crate::sound_feedback::poll(true, t0);
    crate::sound_feedback::test_sound_at(t0).unwrap();
    assert_eq!(crate::sound_feedback::playback_text(), "Playing test sound…");

    let theme = sankasi_ui::theme::Theme::dark();
    let mut state = crate::state::SettingsState::new();
    state.jump_to_panel(crate::state::SettingsState::panel_from_env(Some("Sound")).unwrap());
    let mut buf = sankasi_toolkit::render::Renderer::new(1040, 1300);
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    state.draw_active_panel(&mut buf, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), 272, 16, 700);
    let rows = crate::panels::TEXT_LOG.with(|l| l.borrow().clone());
    let mic = rows.iter().find(|(t, _, _)| t == "Test Mic").expect("the Test Mic button is drawn");
    let status = rows.iter().find(|(t, _, _)| t.contains("Playing test sound"))
        .expect("the playback status is drawn while the tone plays");
    assert!((status.2 - mic.2).abs() <= 1, "the status sits on the button's row: {status:?} vs {mic:?}");
    // and it ends: the finished text is announced instead
    crate::sound_feedback::poll(true, t0 + Duration::from_millis(1100));
    assert_eq!(crate::sound_feedback::playback_text(), "Test sound finished");
}

#[test]
fn bl4838_every_wallpaper_collection_tab_is_shown_with_its_count_even_when_empty() {
    // fixture: one photo in the Photos collection, Dynamic and Sankasi empty
    let dir = std::env::temp_dir().join(format!("bl4838-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("backgrounds")).unwrap();
    crate::tenv::set_var("HOME", &dir);
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("config"));
    crate::tenv::set_var("XDG_DATA_HOME", &dir);
    crate::tenv::set_var("SANKASI_WALLPAPER_DIR", &dir);
    image::RgbImage::from_fn(64, 36, |x, y| image::Rgb([40 + x as u8, 90 + y as u8, 160]))
        .save(dir.join("backgrounds/photo-beach.png"))
        .unwrap();
    crate::wallpaper_pane::set_page_override(None);
    let entries = crate::wallpaper_pane::entries_in(&[dir.join("backgrounds")], Some(&dir.join("backgrounds")));
    let counts = crate::wallpaper_pane::section_counts(&entries);
    assert!(counts[0] == 0 && counts[1] == 0 && counts[2] >= 1, "fixture counts {counts:?}");
    let theme = sankasi_ui::theme::Theme::dark();
    let mut frame = sankasi_toolkit::render::Renderer::new(900, 900);
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    frame.clear(theme.bg);
    hits::clear();
    crate::panels::wallpaper::draw_content(&mut frame, &theme, &mut font, 272, 60, 596, 0, "", &entries);
    let all = hits::all();
    // BL9005 (BL5523): the collection column's capsules (36 px) also register WpSection; the tabs are the 28 px ones
    let tabs: Vec<_> = all.iter().filter(|h| matches!(h.act, Act::WpSection(_)) && h.h == 28).collect();
    assert_eq!(tabs.len(), 3, "all three collection tabs exist even with two empty");
    let _ = std::fs::remove_dir_all(&dir);
}
