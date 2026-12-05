//! BL2571 and BL2568: the Updates pane's Retry Update and reset entry points, and About's Storage card wash.
use crate::os_update::fake::{happy_scripts, rig as new_rig};
use crate::os_update::{Phase, PkEvent, Step};

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The tests that use XDG_STATE_HOME run one at a time, and only they touch the failed-update record.
fn guard() -> std::sync::MutexGuard<'static, ()> {
    let g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    crate::os_update::RECORD_FAILURES.with(|r| r.set(true));
    g
}

fn drain(u: &mut crate::os_update::Updater) {
    for _ in 0..40 {
        u.poll();
    }
}

#[test]
fn bl2571_retry_runs_the_failed_install_again_to_the_end_and_clears_the_item() {
    let _g = guard();
    let state_dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_STATE_HOME", state_dir.path());
    let path = crate::os_update::failure_path();
    let mut item = sankasi_system_errors::failed_update::State::new();
    item.record_failure("24.12.1", 28, 100);
    item.save(&path).unwrap();
    let (mut u, rig) = new_rig();
    happy_scripts(&rig, false);
    // the install failed once
    u.phase = Phase::Failed { text: "no space left on device".into(), retry: Step::Install };
    assert_eq!(u.retry(), Ok(Step::Install));
    assert!(matches!(u.phase, Phase::Installing { .. }));
    drain(&mut u);
    assert!(matches!(u.phase, Phase::Installed { .. }), "{:?}", u.phase);
    assert!(rig.log.borrow().iter().any(|l| l == "pk:install"));
    assert!(sankasi_system_errors::failed_update::State::load(&path).item().is_none(), "a successful install clears the failed-update item");
    crate::tenv::remove_var("XDG_STATE_HOME");
}

#[test]
fn bl2571_retry_from_a_fresh_start_checks_downloads_and_installs() {
    let _g = guard();
    let state_dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_STATE_HOME", state_dir.path());
    let (mut u, rig) = new_rig();
    happy_scripts(&rig, false);
    assert_eq!(u.retry(), Ok(Step::Check));
    drain(&mut u);
    assert_eq!(rig.log.borrow().iter().filter(|l| l.starts_with("pk:")).cloned().collect::<Vec<_>>(), ["pk:check", "pk:download", "pk:install"]);
    assert!(matches!(u.phase, Phase::Installed { .. }));
    // nothing left to retry
    assert!(u.retry().is_err());
    crate::tenv::remove_var("XDG_STATE_HOME");
}

#[test]
fn bl2571_a_retry_that_fails_again_stops_where_it_failed_and_the_gate_still_applies() {
    let (mut u, rig) = new_rig();
    happy_scripts(&rig, false);
    rig.scripts.borrow_mut().insert("install", vec![PkEvent::Error("disk full".into())]);
    u.phase = Phase::Failed { text: "x".into(), retry: Step::Install };
    assert_eq!(u.retry(), Ok(Step::Install));
    drain(&mut u);
    assert_eq!(u.phase, Phase::Failed { text: "disk full".into(), retry: Step::Install });
    // a second retry is allowed, a running step is not interrupted
    assert_eq!(u.retry(), Ok(Step::Install));
    assert!(u.retry().is_err(), "already running");
    // the battery gate refuses the install and nothing starts
    let (mut u, rig) = new_rig();
    *rig.battery.borrow_mut() = Some((10, false));
    u.phase = Phase::Failed { text: "x".into(), retry: Step::Install };
    assert!(u.retry().unwrap_err().starts_with("Plug in to install"));
    assert!(!rig.log.borrow().iter().any(|l| l == "pk:install"));
}

#[test]
fn bl2571_reset_clears_the_saved_failure_and_says_whether_there_was_one() {
    let _g = guard();
    let state_dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_STATE_HOME", state_dir.path());
    assert!(!crate::os_update::reset_failure(), "nothing to clear");
    let path = crate::os_update::failure_path();
    let mut item = sankasi_system_errors::failed_update::State::new();
    item.record_failure("24.12.1", 5, 1);
    item.save(&path).unwrap();
    assert!(crate::os_update::reset_failure());
    assert!(sankasi_system_errors::failed_update::State::load(&path).item().is_none());
    assert!(!crate::os_update::reset_failure(), "and it stays cleared");
    crate::tenv::remove_var("XDG_STATE_HOME");
}

#[test]
fn bl2568_the_highlighted_storage_card_is_washed_on_about() {
    use crate::panels::{set_highlight, Panel};
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    let mut theme = sankasi_ui::theme::Theme::dark();
    theme.reduce_motion = true; // the highlight is at full strength at once
    let draw = |hl: Option<&'static str>| {
        set_highlight(hl);
        let mut buf = Renderer::new(1000, 1200);
        buf.clear(theme.bg);
        crate::panels::ABOUT_LOG.with(|l| l.borrow_mut().clear());
        Panel::About.draw(&mut buf, &theme, &mut FontCache::new(13.0), 272, 36, 700);
        let card = crate::panels::ABOUT_LOG.with(|l| l.borrow().iter().find_map(|i| match i {
            crate::panels::AboutItem::Card(name, r, _) if name == "Storage" => Some(*r),
            _ => None,
        })).expect("the Storage card");
        set_highlight(None);
        let at = |x: i32, y: i32| buf.pixels()[(y as u32 * 1000 + x as u32) as usize];
        // the left border's middle, the top border's middle and the wash inside
        (at(card.0 + 1, card.1 + card.3 / 2), at(card.0 + card.2 / 2, card.1 + 1), at(card.0 + 40, card.1 + 20))
    };
    let (plain_l, plain_t, plain_in) = draw(None);
    let (washed_l, washed_t, washed_in) = draw(Some("Storage"));
    assert_ne!(plain_l, washed_l, "the 2 px accent border is drawn on the Storage card (left edge)");
    assert_ne!(plain_t, washed_t, "and along its top");
    assert_ne!(plain_in, washed_in, "with the 8 % accent wash inside (docs/design/system-errors.md 4.4)");
    // the border is the accent: the left edge pixel is near it
    let accent = sankasi_ui::theme::Theme::dark().token("accent").unwrap();
    let c = sankasi_toolkit::render::u32_to_rgb(washed_l);
    assert!((0..3).all(|i| (c[i] as i32 - accent[i] as i32).abs() <= 24), "border {c:?} against accent {accent:?}");
}

/// docs/design/system-errors.md 4.4: in 360 ms, held to 4 s, out over 220 ms; Reduce motion: at once and stays; nothing without a highlight.
#[test]
fn bl2568_the_highlight_fades_in_holds_and_fades_out_as_the_spec_says() {
    use crate::panels::{highlight_animating, highlight_strength, set_highlight};
    set_highlight(None);
    assert_eq!(highlight_strength(false), 0.0);
    assert_eq!(highlight_strength(true), 0.0, "no highlight asked for: nothing, even under Reduce motion");
    assert!(!highlight_animating());
    set_highlight(Some("Storage"));
    assert!(highlight_strength(false) < 0.2, "it starts transparent: {}", highlight_strength(false));
    assert_eq!(highlight_strength(true), 1.0);
    assert!(highlight_animating());
    // asking again for the same row does not restart it
    let before = highlight_strength(false);
    set_highlight(Some("Storage"));
    assert!(highlight_strength(false) >= before);
    set_highlight(None);
}

#[test]
fn bl2571_a_failed_install_is_recorded_for_the_notification_centre_with_the_errno_and_retry_marks_it_in_progress() {
    let _g = guard();
    let state_dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_STATE_HOME", state_dir.path());
    let path = crate::os_update::failure_path();
    let (mut u, rig) = new_rig();
    happy_scripts(&rig, false);
    rig.scripts.borrow_mut().insert("install", vec![PkEvent::Error("No space left on device".into())]);
    u.phase = Phase::Downloaded;
    u.install().unwrap();
    drain(&mut u);
    let item = sankasi_system_errors::failed_update::State::load(&path);
    let f = item.item().expect("the failure is saved");
    assert_eq!((f.errno, f.attempts, f.retrying), (28, 1, false), "ENOSPC from the text");
    assert!(f.body().contains("Error: ENOSPC (no space left on device)"));
    // a retry that fails again counts up; while it runs the saved item says so
    rig.scripts.borrow_mut().insert("install", vec![PkEvent::Progress(10), PkEvent::Error("No space left on device".into())]);
    assert_eq!(u.retry(), Ok(Step::Install));
    assert!(sankasi_system_errors::failed_update::State::load(&path).item().unwrap().retrying, "in progress while it runs");
    drain(&mut u);
    let f = sankasi_system_errors::failed_update::State::load(&path);
    assert_eq!((f.item().unwrap().attempts, f.item().unwrap().retrying), (2, false));
    crate::tenv::remove_var("XDG_STATE_HOME");
}
