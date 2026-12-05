//! BL2848: the battery saver through the real service on a scripted battery: motion and blur read back from the compositor, the files the top
//! bar, the update checker and a location poller read, the request file, the toast, and the power profile.
use super::*;
use crate::session::battery_notify::{BatteryInfo, FakeUPower};
use crate::state::{CompositorState, OutputConfig};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Log {
    profile: Vec<bool>,
    toasts: Vec<String>,
}

struct Rec(Arc<Mutex<Log>>);
impl Effects for Rec {
    fn set_power_saver(&mut self, on: bool) {
        self.0.lock().unwrap().profile.push(on);
    }
    fn toast(&mut self, text: &str) {
        self.0.lock().unwrap().toasts.push(text.to_string());
    }
}

/// A battery the test moves.
#[derive(Clone)]
struct Bat(Arc<Mutex<BatteryInfo>>);
impl BatteryBackend for Bat {
    fn read_battery(&self) -> BatteryInfo {
        self.0.lock().unwrap().clone()
    }
}

static L: Mutex<()> = Mutex::new(());

struct Fixture {
    _g: std::sync::MutexGuard<'static, ()>,
    svc: SaverService,
    state: CompositorState,
    bat: Bat,
    log: Arc<Mutex<Log>>,
    now: Instant,
    dir: std::path::PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        sankasi_energy::set_dir_override(None);
        crate::shell::glass::set_battery_saver(false);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture(percent: u8) -> Fixture {
    let g = L.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("sk-saver-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    sankasi_energy::set_dir_override(Some(dir.clone()));
    let bat = Bat(Arc::new(Mutex::new(BatteryInfo { present: true, percent, charging: false, on_ac: false })));
    let log = Arc::new(Mutex::new(Log::default()));
    let svc = SaverService::new(Box::new(bat.clone()), Box::new(Rec(log.clone())));
    let state = CompositorState::new(OutputConfig { physical_size: (1280, 800), ..Default::default() });
    Fixture { _g: g, svc, state, bat, log, now: Instant::now(), dir }
}

impl Fixture {
    fn tick(&mut self, secs: u64) {
        self.now += Duration::from_secs(secs);
        self.svc.tick(&mut self.state, self.now);
    }
    fn set(&self, percent: u8, charging: bool) {
        *self.bat.0.lock().unwrap() = BatteryInfo { present: true, percent, charging, on_ac: charging };
    }
}

#[test]
fn bl2848_at_20_percent_it_switches_on_motion_is_off_and_every_blur_is_8_px() {
    let mut f = fixture(50);
    f.tick(0);
    assert!(!f.state.battery_saver && !f.state.motion_reduced(), "50 percent: nothing changes");
    let launcher = crate::shell::glass::material_blur("launcher");
    assert_eq!(launcher, 20, "the launcher's own blur (dark, BL4201)");
    f.set(20, false);
    f.tick(2);
    assert!(f.state.battery_saver, "on at 20 percent");
    assert!(f.state.motion_reduced(), "the motion preference is off: windows use the reduced-motion paths");
    assert!(crate::windows::motion::reduced(&f.state));
    for m in ["launcher", "popover", "bar", "switcher", "hud"] {
        assert!(crate::shell::glass::material_blur(m) <= sankasi_energy::SAVER_BLUR_RADIUS_PX, "{m}: blur at most 8 px");
    }
    assert_eq!(crate::shell::glass::material_blur("launcher"), 8);
    assert_eq!(crate::shell::glass::bar_blur_radius(), 8);
    assert_eq!(sankasi_energy::read_state(), Some(ActivationReason::Automatic));
    assert!(sankasi_energy::background_sync_paused(), "background sync waits");
    assert_eq!(sankasi_energy::location_interval_secs(60), 900, "location polling at most every 15 minutes");
    assert_eq!(f.log.lock().unwrap().profile, [true], "the power-saver profile (the CPU governor)");
}

#[test]
fn bl2848_charged_above_30_percent_it_switches_off_with_the_toast_and_everything_comes_back() {
    let mut f = fixture(15);
    f.tick(0);
    assert!(f.state.battery_saver);
    f.set(30, true);
    f.tick(2);
    assert!(f.state.battery_saver, "30 percent: still on");
    assert_eq!(f.log.lock().unwrap().toasts, ["Battery saver on"], "the enable toast at 20 percent, once");
    f.set(31, true);
    f.tick(2);
    assert!(!f.state.battery_saver && !f.state.motion_reduced(), "31 percent: off, motion back, no restart");
    assert_eq!(crate::shell::glass::material_blur("launcher"), 20, "the blur is the token's again (dark, BL4201)");
    assert!(crate::shell::glass::bar_blur_radius() > 8);
    assert_eq!(f.log.lock().unwrap().toasts, ["Battery saver on", "Battery saver turned off"], "the enable and the dismissal toast, once each");
    assert_eq!(f.log.lock().unwrap().profile, [true, false], "the earlier power profile is restored");
    assert_eq!(sankasi_energy::read_state(), None);
    assert!(!sankasi_energy::background_sync_paused());
    assert_eq!(sankasi_energy::location_interval_secs(60), 60);
    f.tick(2);
    assert_eq!(f.log.lock().unwrap().toasts.len(), 2, "not again on the next pass");
}

#[test]
fn bl2848_the_top_bars_request_turns_it_on_by_hand_and_off_with_the_toast_and_the_battery_does_not_undo_it() {
    let mut f = fixture(80);
    f.tick(0);
    sankasi_energy::request(true).unwrap();
    f.tick(0);
    assert!(f.state.battery_saver, "on by request at 80 percent");
    assert_eq!(sankasi_energy::read_state(), Some(ActivationReason::Manual));
    assert!(sankasi_energy::take_request().is_none(), "the request was taken");
    f.set(90, true);
    f.tick(2);
    f.tick(2);
    assert!(f.state.battery_saver, "the battery does not switch off what the person switched on");
    sankasi_energy::request(false).unwrap();
    f.tick(0);
    assert!(!f.state.battery_saver);
    assert_eq!(f.log.lock().unwrap().toasts, ["Battery saver on", "Battery saver turned off"], "the toasts of a manual enable and a manual disable");
    assert_eq!(f.log.lock().unwrap().profile, [true, false]);
}

#[test]
fn bl2848_a_machine_without_a_battery_never_switches_it_on_by_itself_but_the_quick_setting_works() {
    let mut f = fixture(5);
    *f.bat.0.lock().unwrap() = BatteryInfo::default();
    f.tick(0);
    f.tick(2);
    assert!(!f.state.battery_saver);
    sankasi_energy::request(true).unwrap();
    f.tick(0);
    assert!(f.state.battery_saver);
}

#[test]
fn bl2848_a_stale_state_file_of_an_earlier_session_is_cleared_when_the_session_starts() {
    let f = fixture(50);
    sankasi_energy::write_state(Some(ActivationReason::Automatic)).unwrap();
    assert!(sankasi_energy::background_sync_paused());
    let _svc = SaverService::system();
    assert!(!sankasi_energy::background_sync_paused(), "sync is not paused by a saver that is not on");
    drop(f);
}

#[test]
fn bl2848_the_shipped_compositor_runs_the_service_and_the_update_checker_waits_for_it() {
    let main = include_str!("../main.rs");
    assert!(main.contains("SaverService::system()") && main.contains("battery_saver.tick(&mut state"), "main.rs runs it every pass");
    assert!(include_str!("../../Cargo.toml").contains("sankasi-energy"));
    assert!(include_str!("../windows/motion.rs").contains("state.motion_reduced()"), "windows read motion through the saver");
    assert!(include_str!("../shell/glass.rs").contains("saver_cap("), "glass blur through the cap");
    let uc = include_str!("../../../apps/update-checker/src/main.rs");
    assert!(uc.contains("background_sync_paused"), "the update checker's periodic check waits");
}
