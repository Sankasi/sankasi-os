//! BL1969: Test Sound feedback. A fake PipeWire sink and an injected clock: the label goes Test Sound, Playing, Done, Test Sound; a
//! second click while playing is ignored (the button is disabled); a sink failure shows its reason.
use super::*;
use crate::panels::hits::{self, Act};
use crate::sound::{install_fake, remove_fake, FakePipeWire};
use std::time::{Duration, Instant};

fn hit_count_idle() -> usize {
    let mut state = crate::state::SettingsState::new();
    state.jump_to_panel(crate::state::SettingsState::panel_from_env(Some("Sound")).unwrap());
    let mut buf = sankasi_toolkit::render::Renderer::new(1040, 1300);
    hits::clear();
    state.draw_active_panel(&mut buf, &sankasi_ui::theme::Theme::dark(), &mut sankasi_toolkit::text::FontCache::new(13.0), 272, 16, 700);
    // (BL3092 added a Test Mic button that performs the same act under another key: only the Test Sound button counts here)
    hits::all().iter().filter(|h| h.act == Act::TestSound && h.key() == "TestSound").count()
}

#[test]
fn bl1969_the_label_runs_test_sound_playing_done_test_sound_a_second_click_is_ignored_and_a_sink_error_is_named() {
    let fake = FakePipeWire::new();
    install_fake(fake.clone());
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            remove_fake();
        }
    }
    let _reset = Reset;
    crate::tenv::remove_var("SANKASI_TEST_SERVICE_PAPLAY");
    let t0 = Instant::now();
    crate::sound_feedback::poll(true, t0);
    assert_eq!(crate::sound_feedback::test_button_label(), "Test Sound");
    assert!(crate::sound_feedback::test_button_enabled());
    assert_eq!(hit_count_idle(), 1, "enabled: one click target");

    // click: Playing, the button disabled
    crate::sound_feedback::test_sound_at(t0).unwrap();
    assert_eq!(crate::sound_feedback::test_button_label(), "Playing");
    assert!(!crate::sound_feedback::test_button_enabled(), "disabled while the tone runs");
    // a second click while playing is ignored: nothing stops, nothing restarts
    crate::sound_feedback::test_sound_at(t0 + Duration::from_millis(200)).unwrap();
    assert_eq!(crate::sound_feedback::test_button_label(), "Playing");
    // and the drawn button registers no hit while disabled, one when it is enabled
    let hit_count = || {
        let mut state = crate::state::SettingsState::new();
        state.jump_to_panel(crate::state::SettingsState::panel_from_env(Some("Sound")).unwrap());
        let mut buf = sankasi_toolkit::render::Renderer::new(1040, 1300);
        hits::clear();
        state.draw_active_panel(&mut buf, &sankasi_ui::theme::Theme::dark(), &mut sankasi_toolkit::text::FontCache::new(13.0), 272, 16, 700);
        hits::all().iter().filter(|h| h.act == Act::TestSound && h.key() == "TestSound").count()
    };
    assert_eq!(hit_count(), 0, "no click target while it plays");
    // the tone ends on the sink's clock: Done, then back to Test Sound after its brief moment
    crate::sound_feedback::poll(true, t0 + Duration::from_millis(500));
    assert_eq!(crate::sound_feedback::test_button_label(), "Playing", "still playing at 500 ms");
    crate::sound_feedback::poll(true, t0 + Duration::from_millis(1100));
    assert_eq!(crate::sound_feedback::test_button_label(), "Done");
    assert!(crate::sound_feedback::test_button_enabled());
    crate::sound_feedback::poll(true, t0 + Duration::from_millis(1100 + 1900));
    assert_eq!(crate::sound_feedback::test_button_label(), "Done", "Done is brief but not gone at 1.9 s");
    crate::sound_feedback::poll(true, t0 + Duration::from_millis(1100 + 2100));
    assert_eq!(crate::sound_feedback::test_button_label(), "Test Sound");

    // a sink that fails: the button stays Test Sound and the reason is named
    fake.fail_test_sound(Some("the output device is busy"));
    let t1 = t0 + Duration::from_secs(10);
    assert!(crate::sound_feedback::test_sound_at(t1).is_err());
    assert_eq!(crate::sound_feedback::test_button_label(), "Test Sound");
    assert!(crate::sound_feedback::test_button_enabled(), "a failure does not leave it disabled");
    assert_eq!(crate::sound_feedback::playback_text(), "Could not play test sound: the output device is busy");
}
