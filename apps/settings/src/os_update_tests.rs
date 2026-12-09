//! BL1856 / BL1857: the OS update flow through the real Settings panel (real draws, real clicks on the drawn buttons) with a fake PackageKit,
//! a fake machine (battery, free space, logind, notifications) and a private state directory.
use crate::os_update::{self, fake, Button, Phase, PkEvent};
use crate::panels::hits::{self, Act};
use crate::state::SettingsState;
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

struct PrivateState {
    _dir: tempfile::TempDir,
    previous: Vec<(&'static str, Option<String>)>,
}
impl PrivateState {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let previous = ["HOME", "XDG_STATE_HOME"].into_iter().map(|k| (k, crate::tenv::var(k).ok())).collect();
        crate::tenv::set_var("HOME", dir.path());
        crate::tenv::set_var("XDG_STATE_HOME", dir.path().join("state"));
        Self { _dir: dir, previous }
    }
}
impl Drop for PrivateState {
    fn drop(&mut self) {
        os_update::reset();
        for (k, v) in &self.previous {
            match v {
                Some(v) => crate::tenv::set_var(k, v),
                None => crate::tenv::remove_var(k),
            }
        }
    }
}

fn render(state: &SettingsState) -> Renderer {
    let mut pixels = Renderer::new(1280, 1500);
    let theme = Theme::dark();
    pixels.clear(theme.bg);
    state.draw_active_panel(&mut pixels, &theme, &mut FontCache::new(13.0), 272, 16, 944);
    pixels
}

fn panel() -> SettingsState {
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some("Updates")).expect("Updates is navigable"));
    state
}

/// Click the drawn button of `b` (a real hit target), then let PackageKit's events arrive until the step settles.
fn press(state: &mut SettingsState, b: Button) {
    render(state);
    let act = Act::OsUpdate(b);
    let (x, y) = hits::centre_of(&act).unwrap_or_else(|| panic!("{b:?} is not drawn as a control; the panel offers {:?}", offered()));
    state.handle_click(x, y);
    assert_eq!(hits::performed().last(), Some(&act));
    while os_update::poll() {}
    render(state);
}

fn offered() -> Vec<Button> {
    hits::all().iter().filter_map(|h| if let Act::OsUpdate(b) = &h.act { Some(*b) } else { None }).collect()
}

#[test]
fn bl1856_check_download_install_then_restart_now_counts_down_30_s_and_calls_logind_with_the_prepared_update() {
    let _s = PrivateState::new();
    let (updater, rig) = fake::rig();
    fake::happy_scripts(&rig, true);
    os_update::install(updater);
    let mut state = panel();
    render(&state);
    assert_eq!(offered(), vec![Button::Check], "before anything: Check");

    // Check: the list arrives, Download is offered
    press(&mut state, Button::Check);
    assert_eq!(os_update::with(|u| u.status()), "3 updates available (42.0 MB)");
    assert_eq!(offered(), vec![Button::Download, Button::Check]);

    // Download shows progress and a Cancel while it runs; step it one event at a time
    render(&state);
    let (x, y) = hits::centre_of(&Act::OsUpdate(Button::Download)).unwrap();
    state.handle_click(x, y);
    assert!(matches!(os_update::with(|u| u.phase.clone()), Phase::Downloading { percent: 0 }));
    render(&state);
    assert_eq!(offered(), vec![Button::Cancel], "while downloading: Cancel");
    assert!(os_update::poll());
    assert_eq!(os_update::with(|u| u.progress()), Some(40), "the progress is PackageKit's");
    render(&state);
    while os_update::poll() {}
    render(&state);
    assert_eq!(os_update::with(|u| u.phase.clone()), Phase::Downloaded);
    assert_eq!(offered(), vec![Button::Install]);

    // Install: progress, then installed with a restart needed
    press(&mut state, Button::Install);
    assert_eq!(os_update::with(|u| u.phase.clone()), Phase::Installed { reboot_required: true });
    assert_eq!(offered(), vec![Button::RestartNow, Button::RestartLater], "the panel offers Restart now and Restart later");
    assert!(os_update::with(|u| u.status()).contains("Restart to finish"));

    // the bar's update dot is the restart-pending state file, and a notification offers Restart
    assert!(os_update::restart_pending_file(), "the file the top bar reads says a restart is pending");
    let notes = rig.notifications.borrow();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].2, vec![("restart-now".to_string(), "Restart".to_string())], "the notification offers Restart");
    drop(notes);

    // Restart now (BL2488): a 30 second countdown starts with a Cancel; nothing is prepared and nothing reboots yet
    press(&mut state, Button::RestartNow);
    assert_eq!(offered(), vec![Button::Cancel], "during the countdown: Cancel");
    assert!(os_update::with(|u| u.status()).starts_with("Restarting in "), "{}", os_update::with(|u| u.status()));
    let left = os_update::with(|u| u.restart_remaining_at(std::time::Instant::now())).expect("the countdown runs");
    assert!((29..=30).contains(&left), "30 seconds to go: {left}");
    assert!(!rig.log.borrow().iter().any(|l| l == "logind:reboot" || l.starts_with("pk:offline")), "not yet: {:?}", rig.log.borrow());
    // Cancel stops it: the restart stays pending, Restart now is offered again, nothing rebooted
    press(&mut state, Button::Cancel);
    assert_eq!(offered(), vec![Button::RestartNow, Button::RestartLater], "after Cancel the prompt is back: the restart is still pending");
    assert!(os_update::restart_pending_file());
    assert!(os_update::with(|u| u.restart_tick(std::time::Instant::now() + std::time::Duration::from_secs(60)).unwrap() == false), "a cancelled countdown never fires");
    assert!(!rig.log.borrow().iter().any(|l| l == "logind:reboot"));
    // again, and let the 30 seconds run out: PackageKit prepares the offline update, then logind reboots, in that order
    press(&mut state, Button::RestartNow);
    assert!(os_update::with(|u| u.restart_tick(std::time::Instant::now() + std::time::Duration::from_secs(29)).unwrap() == false), "29 s: still counting");
    assert!(os_update::with(|u| u.restart_tick(std::time::Instant::now() + std::time::Duration::from_secs(31)).unwrap()), "30 s: it restarts");
    let log = rig.log.borrow().clone();
    let trigger = log.iter().position(|l| l == "pk:offline-trigger:reboot").expect("the offline update was prepared");
    let reboot = log.iter().position(|l| l == "logind:reboot").expect("logind was asked to reboot");
    assert!(trigger < reboot, "the prepared-update flag is set before logind reboots: {log:?}");
    assert_eq!(log.iter().filter(|l| *l == "logind:reboot").count(), 1, "once");
}

#[test]
fn bl1856_restart_later_hides_the_prompt_but_the_bar_dot_stays() {
    let _s = PrivateState::new();
    let (updater, rig) = fake::rig();
    fake::happy_scripts(&rig, true);
    os_update::install(updater);
    let mut state = panel();
    for b in [Button::Check, Button::Download, Button::Install] {
        press(&mut state, b);
    }
    assert_eq!(offered(), vec![Button::RestartNow, Button::RestartLater]);
    press(&mut state, Button::RestartLater);
    assert_eq!(offered(), vec![Button::RestartNow], "the later prompt is gone; Restart now remains");
    assert!(os_update::restart_pending_file(), "the bar dot stays until the machine restarts");
    assert!(!rig.log.borrow().iter().any(|l| l == "logind:reboot"), "nothing rebooted");
}

#[test]
fn bl1856_an_install_that_needs_no_restart_shows_no_dot_and_no_restart_buttons() {
    let _s = PrivateState::new();
    let (updater, rig) = fake::rig();
    fake::happy_scripts(&rig, false);
    os_update::install(updater);
    let mut state = panel();
    for b in [Button::Check, Button::Download, Button::Install] {
        press(&mut state, b);
    }
    assert_eq!(os_update::with(|u| u.phase.clone()), Phase::Installed { reboot_required: false });
    assert_eq!(offered(), vec![Button::Check]);
    assert!(!os_update::restart_pending_file());
    assert!(rig.notifications.borrow().is_empty());
}

#[test]
fn bl1856_cancel_stops_a_download_and_goes_back_to_available() {
    let _s = PrivateState::new();
    let (updater, rig) = fake::rig();
    fake::happy_scripts(&rig, true);
    os_update::install(updater);
    let mut state = panel();
    press(&mut state, Button::Check);
    render(&state);
    let (x, y) = hits::centre_of(&Act::OsUpdate(Button::Download)).unwrap();
    state.handle_click(x, y);
    assert!(os_update::poll()); // 40 %
    press(&mut state, Button::Cancel);
    assert!(rig.log.borrow().iter().any(|l| l == "pk:cancel"));
    assert_eq!(os_update::with(|u| u.phase.clone()), Phase::Available { count: 3, bytes: 42_000_000 });
    assert_eq!(offered(), vec![Button::Download, Button::Check], "Download is offered again");
}

// ---- BL1857: the safety gates ----------------------------------------------------------------------------------------------

fn to_downloaded(state: &mut SettingsState) {
    press(state, Button::Check);
    press(state, Button::Download);
    assert_eq!(os_update::with(|u| u.phase.clone()), Phase::Downloaded);
}

#[test]
fn bl1857_install_is_disabled_below_30_percent_unplugged_with_the_reason_shown() {
    let _s = PrivateState::new();
    let (updater, rig) = fake::rig();
    fake::happy_scripts(&rig, true);
    os_update::install(updater);
    let mut state = panel();
    to_downloaded(&mut state);
    *rig.battery.borrow_mut() = Some((29, false));
    render(&state);
    assert!(hits::centre_of(&Act::OsUpdate(Button::Install)).is_none(), "no Install target at 29 % unplugged");
    let buttons = os_update::with(|u| u.buttons());
    assert_eq!(buttons.len(), 1);
    assert_eq!((buttons[0].0, buttons[0].1), (Button::Install, false));
    let why = buttons[0].2.clone().expect("the reason is given");
    assert!(why.contains("29%") && why.contains("30%") && why.contains("Plug in"), "{why}");
    // pressing it anyway (a keyboard path) starts nothing
    assert!(os_update::press(Button::Install).is_err());
    assert!(!rig.log.borrow().iter().any(|l| l == "pk:install"), "PackageKit was never asked to install");
    // at exactly 30 % it is enabled; plugged in it is enabled at any level
    *rig.battery.borrow_mut() = Some((30, false));
    render(&state);
    assert!(hits::centre_of(&Act::OsUpdate(Button::Install)).is_some());
    *rig.battery.borrow_mut() = Some((5, true));
    render(&state);
    assert!(hits::centre_of(&Act::OsUpdate(Button::Install)).is_some(), "on AC power the level does not matter");
    *rig.battery.borrow_mut() = None; // a desktop PC has no battery
    render(&state);
    assert!(hits::centre_of(&Act::OsUpdate(Button::Install)).is_some());
}

#[test]
fn bl1857_under_2_gb_free_on_root_warns_but_does_not_block() {
    let _s = PrivateState::new();
    let (updater, rig) = fake::rig();
    fake::happy_scripts(&rig, true);
    os_update::install(updater);
    let mut state = panel();
    to_downloaded(&mut state);
    assert_eq!(os_update::with(|u| u.space_warning()), None, "50 GB free: no warning");
    *rig.free.borrow_mut() = Some(1_500_000_000);
    let warning = os_update::with(|u| u.space_warning()).expect("1.5 GB free warns");
    assert!(warning.contains("1.5 GB") && warning.contains("2 GB"), "{warning}");
    render(&state);
    assert!(hits::centre_of(&Act::OsUpdate(Button::Install)).is_some(), "a warning, not a block");
    *rig.free.borrow_mut() = Some(2 * 1024 * 1024 * 1024);
    assert_eq!(os_update::with(|u| u.space_warning()), None, "exactly 2 GB is enough");
}

#[test]
fn bl1857_a_failed_update_shows_packagekits_text_copies_it_and_leaves_install_ready() {
    let _s = PrivateState::new();
    let (updater, rig) = fake::rig();
    fake::happy_scripts(&rig, true);
    rig.scripts.borrow_mut().insert("install", vec![PkEvent::Progress(30), PkEvent::Error("dpkg: error processing package libc6 (--configure): exit status 1".into())]);
    os_update::install(updater);
    let mut state = panel();
    to_downloaded(&mut state);
    press(&mut state, Button::Install);
    let text = "dpkg: error processing package libc6 (--configure): exit status 1";
    assert_eq!(os_update::with(|u| u.failure_text().map(str::to_string)), Some(text.to_string()), "the PackageKit error text, verbatim");
    // BL4902: the panel's status is plain words with the next step; the raw text stays behind Copy details
    let shown = os_update::with(|u| u.status());
    assert!(!shown.contains(text), "BL4902: no raw PackageKit text in the status: {shown}");
    assert!(shown.contains("Nothing was changed") && shown.contains("try again"), "BL4902: plain words with the next step: {shown}");
    assert_eq!(offered(), vec![Button::Install, Button::CopyDetails], "Install is ready again, next to Copy details");
    // the system is unchanged: no restart pending, no reboot, nothing prepared
    assert!(!os_update::restart_pending_file());
    let log = rig.log.borrow().clone();
    assert!(!log.iter().any(|l| l.starts_with("logind") || l.starts_with("pk:offline") || l.starts_with("restart-pending")), "{log:?}");
    assert!(rig.notifications.borrow().is_empty());
    // Copy details puts the error on the clipboard
    press(&mut state, Button::CopyDetails);
    let clip = crate::panels::take_pending_clipboard().expect("Copy details queued the clipboard text");
    assert!(clip.contains(text) && clip.contains("unchanged"), "{clip}");
    // Install again, now succeeding: the button really is ready
    rig.scripts.borrow_mut().insert("install", vec![PkEvent::Progress(90), PkEvent::Done { reboot_required: false }]);
    press(&mut state, Button::Install);
    assert_eq!(os_update::with(|u| u.phase.clone()), Phase::Installed { reboot_required: false });
}

#[test]
fn bl1857_a_failed_check_or_download_can_be_tried_again() {
    let _s = PrivateState::new();
    let (updater, rig) = fake::rig();
    rig.scripts.borrow_mut().insert("check", vec![PkEvent::Error("Failed to fetch http://deb.example/InRelease".into())]);
    os_update::install(updater);
    let mut state = panel();
    press(&mut state, Button::Check);
    // BL4902: the status is plain words now; the raw PackageKit text stays behind Copy details
    let shown = os_update::with(|u| u.status());
    assert!(shown.contains("while checking for updates") && shown.contains("try again"), "BL4902: plain failure status: {shown}");
    assert!(!shown.contains("Failed to fetch"), "BL4902: no raw text in the status: {shown}");
    assert_eq!(offered(), vec![Button::Check, Button::CopyDetails]);
    fake::happy_scripts(&rig, true);
    press(&mut state, Button::Check);
    assert!(matches!(os_update::with(|u| u.phase.clone()), Phase::Available { count: 3, .. }));
}

#[test]
fn the_pkcon_and_upower_text_is_parsed() {
    assert_eq!(os_update::parse_percent("Percentage:\t42"), Some(42));
    assert_eq!(os_update::parse_percent("Downloading libc6 (73%)"), Some(73));
    assert_eq!(os_update::parse_percent("Transaction: update-packages"), None);
    let battery = "  present:             yes\n  state:               discharging\n  percentage:          28%\n";
    assert_eq!(os_update::parse_upower(battery), Some((28, false)));
    assert_eq!(os_update::parse_upower("  present: yes\n  state: charging\n  percentage: 12%\n"), Some((12, true)));
    assert_eq!(os_update::parse_upower("  present: no\n"), None);
}
