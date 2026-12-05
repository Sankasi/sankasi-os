//! BL3526 (settings/biometrics-pane, docs/design/fingerprint-biometrics.md section 2): the Biometrics pane in the shipped Settings. Tested against
//! `FakeFprint` (the fake fprintd client; the test machine has no fingerprint reader), and the real client against a fake fprintd service on a private bus
//! in crates/sankasi-fprint/tests. fprintd cannot delete one finger: Remove removes every print.
use super::*;
use super::biometrics as bio;
use sankasi_fprint::{EnrollEvent, FakeFprint, Reader};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const X: i32 = 272;
const W: u32 = 976;

static ENV: Mutex<()> = Mutex::new(());

struct Env {
    _g: MutexGuard<'static, ()>,
    _d: tempfile::TempDir,
}

impl Drop for Env {
    fn drop(&mut self) {
        sankasi_fprint::set_config_dir_override(None);
    }
}

fn setup(reader: Reader, enrolled: &[&str]) -> (Env, Arc<FakeFprint>) {
    let g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tempfile::tempdir().unwrap();
    // the unlock choice goes to this directory by injection: no environment variable is set (the environment is shared by every test thread)
    sankasi_fprint::set_config_dir_override(Some(d.path().to_path_buf()));
    let fp = Arc::new(FakeFprint::new(reader, enrolled));
    bio::set_backend(fp.clone(), "ana");
    bio::set_clock(None);
    (Env { _g: g, _d: d }, fp)
}

/// A new reader and prints inside a test that already holds the environment.
fn reset(reader: Reader, enrolled: &[&str]) -> Arc<FakeFprint> {
    let fp = Arc::new(FakeFprint::new(reader, enrolled));
    bio::set_backend(fp.clone(), "ana");
    fp
}

fn draw() -> (Renderer, i32) {
    hits::clear();
    SECTION_TOPS.with(|t| t.borrow_mut().clear());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1280, 900);
    buf.clear(theme.token("surface").unwrap_or(theme.bg));
    let end = bio::draw(&mut buf, &theme, &mut font, X, 16, W);
    (buf, end)
}

fn frame() -> Vec<u32> {
    draw().0.pixels().to_vec()
}

fn count(want: impl Fn(&Act) -> bool) -> usize {
    hits::all().iter().filter(|h| want(&h.act)).count()
}

#[test]
fn the_pane_is_declared_bound_in_the_sidebar_and_opens_from_its_link() {
    let _e = setup(Reader::NotConnected, &[]);
    let set = crate::host::declaration::PaneSet::builtin();
    let d = set.get("biometrics").expect("declared");
    assert_eq!((d.symbol.as_str(), d.colour.as_str()), ("fingerprint", "accent"));
    assert!(matches!(crate::host::declaration::panel_for("biometrics"), Some(Panel::Biometrics)));
    assert!(crate::state::PANELS.iter().any(|p| matches!(p, Panel::Biometrics)), "in the sidebar");
    let mut state = crate::state::SettingsState::new();
    state.jump_to_panel(0);
    let t = crate::host::link::open_in(&mut state, "settings://pane/biometrics").expect("the link the lock screen uses");
    assert_eq!(t.pane, "biometrics");
    assert!(matches!(crate::state::PANELS[state.active_panel_index()], Panel::Biometrics));
    assert_eq!(crate::host::header::of(Panel::Biometrics).description, "Fingerprint reader and enrolled prints");
}

#[test]
fn the_reader_row_shows_connected_not_connected_and_error() {
    let (_e, fp) = setup(Reader::Connected("Fake sensor".into()), &[]);
    let a = frame();
    assert!(matches!(bio::state().0, Reader::Connected(_)));
    fp.set_reader(Reader::NotConnected);
    bio::refresh();
    let b = frame();
    fp.set_reader(Reader::Error("boom".into()));
    bio::refresh();
    let c = frame();
    assert_eq!(bio::state().0, Reader::Error("boom".into()));
    assert!(a != b && b != c && a != c, "three different rows");
}

#[test]
fn enrolled_fingers_are_listed_with_a_remove_action_each_and_none_when_empty() {
    let (_e, _fp) = setup(Reader::Connected("Fake sensor".into()), &["right-index-finger", "left-thumb"]);
    draw();
    let removes: Vec<String> = hits::all().into_iter().filter_map(|h| if let Act::BioRemove(f) = h.act { Some(f) } else { None }).collect();
    assert_eq!(removes, ["right-index-finger", "left-thumb"]);
    let _fp2 = reset(Reader::Connected("Fake sensor".into()), &[]);
    draw();
    assert_eq!(count(|a| matches!(a, Act::BioRemove(_))), 0);
}

#[test]
fn remove_writes_at_once_says_removed_for_600_ms_and_then_the_row_goes() {
    let (_e, fp) = setup(Reader::Connected("Fake sensor".into()), &["right-index-finger"]);
    let t0 = Instant::now();
    bio::set_clock(Some(t0));
    draw();
    let before = frame();
    hits::perform(&Act::BioRemove("right-index-finger".into())).unwrap();
    assert!(fp.calls().iter().any(|c| c.0 == "delete_all" && c.1 == "ana"), "fprintd's DeleteEnrolledFingers: every print goes");
    assert!(fp.enrolled_now().is_empty());
    let during = frame();
    assert_ne!(before, during, "the row now reads Removed");
    assert_eq!(count(|a| matches!(a, Act::BioRemove(_))), 0, "no Remove on a removed row");
    assert!(bio::animating());
    bio::set_clock(Some(t0 + Duration::from_millis(601)));
    assert!(bio::poll(false));
    assert!(!bio::animating());
    assert_ne!(during, frame(), "the row is gone");
}

#[test]
fn add_fingerprint_scans_then_succeeds_holds_1200_ms_and_lists_the_new_finger() {
    let (_e, fp) = setup(Reader::Connected("Fake sensor".into()), &[]);
    let t0 = Instant::now();
    bio::set_clock(Some(t0));
    draw();
    assert_eq!(count(|a| matches!(a, Act::BioAdd)), 1, "the Add fingerprint button");
    let idle = frame();
    fp.script_enroll(vec![EnrollEvent::StagePassed, EnrollEvent::StagePassed]);
    hits::perform(&Act::BioAdd).unwrap();
    assert_eq!(fp.calls()[0], ("enroll".to_string(), "ana".to_string(), "right-index-finger".to_string()));
    assert_eq!(bio::state().2, bio::Enroll::Scanning { passed: 0 });
    bio::poll(true);
    assert_eq!(bio::state().2, bio::Enroll::Scanning { passed: 2 });
    bio::set_clock(Some(t0 + Duration::from_millis(500)));
    let scanning = frame();
    assert_ne!(idle, scanning);
    assert_eq!(count(|a| matches!(a, Act::BioAdd)), 0, "the button is replaced by the progress bar");
}

#[test]
fn a_finished_enrolment_shows_added_for_1200_ms_then_returns_to_idle_with_the_finger_listed() {
    let (_e, _fp) = setup(Reader::Connected("Fake sensor".into()), &[]);
    let t0 = Instant::now();
    bio::set_clock(Some(t0));
    draw();
    hits::perform(&Act::BioAdd).unwrap();
    bio::poll(true);
    assert_eq!(bio::state().2, bio::Enroll::Success);
    assert_eq!(bio::state().1, ["right-index-finger"], "added to the list at once");
    bio::set_clock(Some(t0 + Duration::from_millis(1199)));
    bio::poll(false);
    assert_eq!(bio::state().2, bio::Enroll::Success);
    bio::set_clock(Some(t0 + Duration::from_millis(1201)));
    assert!(bio::poll(false));
    assert_eq!(bio::state().2, bio::Enroll::Idle);
    draw();
    assert_eq!(count(|a| matches!(a, Act::BioRemove(f) if f == "right-index-finger")), 1);
}

#[test]
fn a_failed_enrolment_offers_try_again() {
    let (_e, fp) = setup(Reader::Connected("Fake sensor".into()), &[]);
    draw();
    fp.script_enroll(vec![EnrollEvent::Failed("data full".into())]);
    hits::perform(&Act::BioAdd).unwrap();
    bio::poll(true);
    assert!(matches!(bio::state().2, bio::Enroll::Failure(_)));
    draw();
    assert_eq!(count(|a| matches!(a, Act::BioAdd)), 1, "Try again");
    fp.script_enroll(vec![EnrollEvent::StagePassed]);
    hits::perform(&Act::BioAdd).unwrap();
    assert!(matches!(bio::state().2, bio::Enroll::Scanning { .. }));
}

#[test]
fn without_a_reader_there_is_nothing_to_add() {
    let (_e, fp) = setup(Reader::NotConnected, &[]);
    draw();
    assert_eq!(count(|a| matches!(a, Act::BioAdd)), 0);
    assert!(hits::perform(&Act::BioAdd).is_err());
    assert!(fp.calls().is_empty());
}

#[test]
fn the_unlock_switch_is_dead_without_prints_and_writes_at_once_with_one() {
    let (_e, _fp) = setup(Reader::Connected("Fake sensor".into()), &[]);
    draw();
    assert_eq!(count(|a| matches!(a, Act::BioToggle)), 0, "disabled: no activation target");
    assert!(hits::perform(&Act::BioToggle).is_err());
    let _fp2 = reset(Reader::Connected("Fake sensor".into()), &["right-index-finger"]);
    draw();
    assert_eq!(count(|a| matches!(a, Act::BioToggle)), 1);
    assert!(sankasi_fprint::unlock_enabled(), "on until it is switched off");
    hits::perform(&Act::BioToggle).unwrap();
    assert!(!sankasi_fprint::unlock_enabled(), "written at once, no apply button");
    assert!(!bio::state().3);
    hits::perform(&Act::BioToggle).unwrap();
    assert!(sankasi_fprint::unlock_enabled());
}

#[test]
fn the_pane_uses_only_listed_tokens_never_the_three_banned_surfaces() {
    let src = include_str!("biometrics.rs");
    for banned in ["surface.elevated", "surface.interactive", "surface.overlay"] {
        let hits = src.lines().filter(|l| l.contains(banned) && !l.trim_start().starts_with("//")).count();
        assert_eq!(hits, 0, "{banned}");
    }
}

/// BL3526 wiring: the shipped Settings binary reaches the Biometrics pane through
/// both its draw path (panels/mod.rs dispatches Panel::Biometrics → biometrics::draw)
/// and its poll path (main.rs calls biometrics::poll when the pane is visible).
#[test]
fn bl3526_shipped_binary_reaches_biometrics_pane() {
    let mod_src = include_str!("mod.rs");
    assert!(
        mod_src.contains("Panel::Biometrics =>") && mod_src.contains("biometrics::draw"),
        "BL3526: panels/mod.rs must dispatch Panel::Biometrics to biometrics::draw"
    );
    let main_src = include_str!("../main.rs");
    assert!(
        main_src.contains("panels::biometrics::poll"),
        "BL3526: main.rs must call panels::biometrics::poll for the shipped event loop"
    );
}
