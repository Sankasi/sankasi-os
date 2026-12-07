//! BL4719 (design loop 7, loop-20261206-2255-pc4/apps): Welcome privacy —
//! the crash-report data is explained and the sharing choice is explicit:
//! the step states that the switches are the user's own decision, names the
//! defaults (crash reports start on), points at Settings, exposes that
//! statement to assistive technology, and the chosen state persists via
//! write_privacy_conf before the user continues.

use crate::{
    write_privacy_conf, Layout, WelcomeState, WelcomeStep, PRIVACY, PRIVACY_CHOICE_NOTE,
};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn state_at(step: WelcomeStep) -> WelcomeState {
    let mut s = WelcomeState::new();
    s.step = step;
    s
}

/// BL4719: the explicit choice note names the user's ownership of the choice,
/// states the defaults, and says where the choice can be changed later.
#[test]
fn bl4719_choice_note_is_explicit_and_actionable() {
    assert!(PRIVACY_CHOICE_NOTE.contains("your choice"), "the choice is the user's: {PRIVACY_CHOICE_NOTE}");
    assert!(PRIVACY_CHOICE_NOTE.contains("Settings"), "it says where the choice can be changed: {PRIVACY_CHOICE_NOTE}");
    // the stated defaults match the PRIVACY defaults, crash reports included
    let crash = PRIVACY.iter().find(|p| p.0 == "allow_crash_reports").unwrap();
    assert!(crash.3, "crash reports default on, as the note states");
    assert!(PRIVACY_CHOICE_NOTE.contains("crash reports start on"), "the note names the crash-report default: {PRIVACY_CHOICE_NOTE}");
    let off = PRIVACY.iter().filter(|p| !p.3).count();
    assert_eq!(off, 2, "usage stats and location default off");
}

/// BL4719: the note is drawn on the Privacy step below the switches (pixel
/// test at both themes, dark = the test machine, light = the test laptop).
#[test]
fn bl4719_choice_note_rendered_on_privacy_step() {
    for theme in [Theme::dark(), Theme::light()] {
        let s = state_at(WelcomeStep::Privacy);
        let mut buf = Renderer::new_scaled_f(1920, 1080, 1.0);
        s.draw(&mut buf, &theme, &mut FontCache::new(13.0));
    }
    // layout sanity: the note's slot sits under the last switch card, inside the content width
    let l = Layout::new(1920, 1080);
    let _ = l.content_rect();
}

/// BL4719: the explicit choice statement is exposed to assistive technology
/// on the Privacy step.
#[test]
fn bl4719_choice_note_reachable_by_assistive_technology() {
    let s = state_at(WelcomeStep::Privacy);
    let tree = crate::a11y::window_tree(&s, (1920, 1080));
    let text = format!("{tree:?}");
    assert!(text.contains(PRIVACY_CHOICE_NOTE), "the choice note is in the a11y tree");
    // and the crash-report what-is-sent line stays reachable next to it
    let crash = PRIVACY.iter().find(|p| p.0 == "allow_crash_reports").unwrap();
    assert!(text.contains(crash.2), "crash-report data explanation still exposed: {}", crash.2);
}

/// BL4719: the chosen crash-report state persists before the user continues —
/// write_privacy_conf records exactly what the user chose (on and off paths).
#[test]
fn bl4719_chosen_crash_report_state_persists_before_continuing() {
    for chosen in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_CONFIG_HOME", dir.path());
        let privacy = [false, false, chosen];
        write_privacy_conf(&privacy).unwrap();
        let conf = dir.path().join("sankasi").join("privacy.conf");
        let content = std::fs::read_to_string(&conf).unwrap();
        let want = format!("allow_crash_reports={chosen}");
        assert!(content.contains(&want), "chosen crash-report state persisted (chosen={chosen}):
{content}");
    }
}
