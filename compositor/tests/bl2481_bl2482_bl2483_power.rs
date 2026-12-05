//! BL2481 low-battery warnings, BL2483 lid close and BL2482 suspend/resume, headless: the compositor's own policy objects driven
//! with a recording sink (no D-Bus daemon is needed, so these run on any build host). A fake UPower is a `BatteryReading`
//! sequence; the fake logind is the sink that records what the machine was asked to do.
use sankasi_compositor::session::power_mgr::*;
use sankasi_compositor::session_restore;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use std::time::{Duration, Instant};

// ───────────────────────── BL2481 ─────────────────────────

#[derive(Default)]
struct Battery {
    notes: Vec<(String, String, bool)>,
    profile: Option<String>,
    profile_sets: Vec<String>,
    cap: Option<Option<f32>>,
}
impl BatterySink for Battery {
    fn notify(&mut self, summary: &str, body: &str, critical: bool) {
        self.notes.push((summary.into(), body.into(), critical));
    }
    fn current_profile(&mut self) -> Option<String> {
        self.profile.clone().or(Some("performance".into()))
    }
    fn set_profile(&mut self, name: &str) {
        self.profile = Some(name.into());
        self.profile_sets.push(name.into());
    }
    fn brightness_cap(&mut self, cap: Option<f32>) {
        self.cap = Some(cap);
    }
}

fn reading(percent: u8, charging: bool, minutes: Option<u64>) -> BatteryReading {
    BatteryReading { percent, charging, time_to_empty: minutes.map(|m| Duration::from_secs(m * 60)) }
}

#[test]
fn bl2481_the_warning_comes_at_15_percent_with_the_percentage_and_the_time_left_and_the_critical_one_at_5_dims_and_forces_power_saver() {
    let mut policy = BatteryPolicy::default();
    let mut sink = Battery::default();
    policy.step(reading(40, false, Some(300)), true, &mut sink);
    policy.step(reading(16, false, Some(100)), true, &mut sink);
    assert!(sink.notes.is_empty(), "16 % is above the warning level");
    // 14 %: the warning, persistent (it stays until dismissed), with the percentage and the estimate
    policy.step(reading(14, false, Some(125)), true, &mut sink);
    assert_eq!(sink.notes.len(), 1);
    let (summary, body, critical) = &sink.notes[0];
    assert_eq!(summary, "Battery low");
    assert!(body.contains("14%") && body.contains("about 2 h 5 min left"), "{body}");
    assert!(!critical);
    assert_eq!(sink.profile.as_deref(), Some("power-saver"));
    assert_eq!(sink.cap, None, "the screen is not touched yet");
    // once per discharge
    policy.step(reading(13, false, Some(110)), true, &mut sink);
    assert_eq!(sink.notes.len(), 1);
    // 4 %: critical, the screen held to 50 %, power saver forced
    policy.step(reading(4, false, Some(12)), true, &mut sink);
    assert_eq!(sink.notes.len(), 2);
    assert_eq!(sink.notes[1].0, "Battery critically low");
    assert!(sink.notes[1].1.contains("4%") && sink.notes[1].1.contains("about 12 min left"), "{}", sink.notes[1].1);
    assert!(sink.notes[1].2, "urgency critical");
    assert_eq!(sink.cap, Some(Some(0.5)), "brightness = 50 %");
    assert_eq!(sink.profile.as_deref(), Some("power-saver"));
    // the charger comes back: the profile and the brightness go back
    policy.step(reading(4, true, None), true, &mut sink);
    assert_eq!(sink.cap, Some(None));
    assert_eq!(sink.profile.as_deref(), Some("performance"), "the profile that was set before the warning");
}

#[test]
fn bl2481_straight_to_critical_still_saves_the_profile_and_with_warnings_off_nothing_is_touched() {
    let mut policy = BatteryPolicy::default();
    let mut sink = Battery::default();
    policy.step(reading(30, false, None), true, &mut sink);
    policy.step(reading(4, false, None), true, &mut sink);
    assert_eq!(sink.notes.len(), 1, "the critical warning only");
    assert_eq!((sink.cap, sink.profile.as_deref()), (Some(Some(0.5)), Some("power-saver")));
    let mut quiet = Battery::default();
    let mut policy = BatteryPolicy::default();
    policy.step(reading(30, false, None), false, &mut quiet);
    policy.step(reading(4, false, None), false, &mut quiet);
    assert!(quiet.notes.is_empty() && quiet.cap.is_none() && quiet.profile.is_none(), "Settings > Power turned the warnings off");
}

#[test]
fn bl2481_the_fade_holds_half_brightness_under_the_idle_ladder_and_lifts_with_the_cap() {
    let now = Instant::now();
    let mut fade = DimFade::new(now);
    assert_eq!(fade.level(now), 1.0);
    fade.set_cap(Some(CRITICAL_BRIGHTNESS), now, true);
    assert_eq!(fade.level(now), 0.5, "the cap dims to half at once (reduced motion)");
    fade.set_dimmed(true, now, true);
    assert_eq!(fade.level(now), DIM_LEVEL, "the idle dim goes below it");
    fade.set_dimmed(false, now, true);
    assert_eq!(fade.level(now), 0.5, "input brings it back only to the cap");
    fade.set_cap(None, now, true);
    assert_eq!(fade.level(now), 1.0);
}

#[test]
fn bl2481_the_time_left_comes_from_the_draw() {
    assert_eq!(time_to_empty(10_000_000, 20_000_000), Some(Duration::from_secs(1800)), "10 Wh at 20 W");
    assert_eq!(time_to_empty(10, 0), None, "no draw, no estimate");
    assert_eq!(format_remaining(Duration::from_secs(3 * 3600 + 120)), "3 h 2 min");
    assert_eq!(format_remaining(Duration::from_secs(45 * 60)), "45 min");
    assert_eq!(format_remaining(Duration::from_secs(2 * 3600)), "2 h");
    assert_eq!(format_remaining(Duration::from_secs(20)), "under a minute");
    assert_eq!((WARN_PERCENT, CRITICAL_PERCENT), (15, 5));
}

// ───────────────────────── BL2483 ─────────────────────────

#[derive(Default)]
struct Machine {
    log: Vec<&'static str>,
}
impl PowerSink for Machine {
    fn screen(&mut self, on: bool) -> usize {
        self.log.push(if on { "screen on" } else { "screen off" });
        1
    }
    fn dim(&mut self, _dimmed: bool) {}
    fn lock(&mut self) {
        self.log.push("lock");
    }
    fn suspend(&mut self) {
        self.log.push("suspend");
    }
    fn power_off(&mut self) {
        self.log.push("power off");
    }
}

#[test]
fn bl2483_closing_the_lid_on_battery_suspends_after_the_three_second_debounce() {
    let t0 = Instant::now();
    let mut lid = LidSuspend::default();
    let mut machine = Machine::default();
    let action = lid.closed(LidAction::Suspend, false, t0);
    apply_lid(action, false, &mut machine);
    assert!(machine.log.is_empty(), "nothing at the moment of closing: {:?}", machine.log);
    for ms in [500u64, 1500, 2900] {
        assert!(!lid.tick(t0 + Duration::from_millis(ms)), "{ms} ms: still waiting");
    }
    assert!(lid.tick(t0 + LID_DEBOUNCE), "at t = 3 s the suspend is due");
    apply_lid(LidAction::Suspend, false, &mut machine);
    assert_eq!(machine.log, ["suspend"], "suspend initiated at 3 s, once");
    assert!(!lid.tick(t0 + Duration::from_secs(10)), "and not again");
}

#[test]
fn bl2483_a_lid_bump_does_not_suspend() {
    let t0 = Instant::now();
    let mut lid = LidSuspend::default();
    lid.closed(LidAction::Suspend, false, t0);
    assert!(lid.pending());
    lid.opened(); // reopened after a second
    assert!(!lid.pending());
    assert!(!lid.tick(t0 + Duration::from_secs(30)), "the debounce was cancelled");
    // the edges the watcher reports: closed, then opened
    let mut watch = LidWatcher::default();
    assert!(!watch.update(false) && !watch.take_opened());
    assert!(watch.update(true), "the closing edge");
    assert!(!watch.update(true));
    assert!(!watch.update(false) && watch.take_opened(), "the opening edge, once");
    assert!(!watch.take_opened());
}

#[test]
fn bl2483_closing_the_lid_on_mains_power_locks_the_screen_and_keeps_the_machine_running() {
    let t0 = Instant::now();
    let mut lid = LidSuspend::default();
    let mut machine = Machine::default();
    let action = lid.closed(LidAction::Suspend, true, t0);
    assert_eq!(action, LidAction::Lock);
    apply_lid(action, true, &mut machine);
    assert_eq!(machine.log, ["lock", "screen off"], "locked, screen off, not suspended");
    for s in [1u64, 3, 10, 60] {
        assert!(!lid.tick(t0 + Duration::from_secs(s)), "{s} s: no suspend on mains");
    }
    assert!(!machine.log.contains(&"suspend"));
}

#[test]
fn bl2483_the_other_lid_actions_are_carried_out_at_once_as_settings_says() {
    let t0 = Instant::now();
    for (action, on_ac, want) in [(LidAction::PowerOff, false, LidAction::PowerOff), (LidAction::Lock, false, LidAction::Lock), (LidAction::Nothing, true, LidAction::Nothing)] {
        let mut lid = LidSuspend::default();
        assert_eq!(lid.closed(action, on_ac, t0), want);
        assert!(!lid.pending());
    }
}

// ───────────────────────── BL2482 ─────────────────────────

fn desktop() -> CompositorState {
    let mut state = CompositorState::new(OutputConfig { name: "eDP-1".into(), physical_size: (1280, 720), scale: 1., ..Default::default() });
    for (id, app, at) in [
        (1, "org.sankasi.files", Rect { x: 40, y: 60, width: 500, height: 400 }),
        (2, "org.sankasi.terminal", Rect { x: 300, y: 120, width: 640, height: 380 }),
        (3, "org.sankasi.store", Rect { x: 700, y: 200, width: 420, height: 360 }),
    ] {
        windows::add_window(&mut state, WindowId(id), app.into(), at, app.into());
    }
    // two workspaces: the store window lives on the second, the terminal has the focus
    state.pane.add_workspace().ok();
    assert!(windows::move_window_to_workspace(&mut state, WindowId(3), 1));
    windows::set_focus(&mut state, Some(WindowId(2)));
    state
}

#[test]
fn bl2482_suspend_writes_the_session_state_and_resume_puts_every_window_back_within_two_seconds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("run/sankasi/session-state.json");
    let mut state = desktop();
    let before: Vec<_> = (1..=3).map(|i| session_restore::placement_of(&state, WindowId(i)).unwrap()).collect();

    // the suspend: written first (the directory is made), with every window, its workspace and the focus
    session_restore::save_session_state_to(&state, &path).expect("the state is written before the suspend");
    let snap = session_restore::read_wm_state(&path).expect("and readable");
    assert_eq!(snap.windows.len(), 3);
    assert_eq!(snap.windows.iter().filter(|w| w.placement.focused).count(), 1);
    assert!(snap.windows.iter().any(|w| w.placement.workspace == Some(1)), "the second workspace is in it");

    // the machine wakes with the windows disturbed (outputs re-probed, frames reset, the shown workspace changed)
    for i in 1..=3 {
        let w = state.windows.get_mut(&WindowId(i)).unwrap();
        w.geometry = Rect { x: 0, y: 0, width: 300, height: 200 };
    }
    state.pane.switch_workspace(1);
    windows::set_focus(&mut state, Some(WindowId(1)));

    let started = Instant::now();
    let present = session_restore::restore_from(&mut state, &session_restore::read_wm_state(&path).unwrap());
    assert!(started.elapsed() < Duration::from_millis(2000), "restored within 2000 ms: {:?}", started.elapsed());
    assert_eq!(present, 3, "no window lost");
    for (i, was) in (1..=3).zip(&before) {
        assert_eq!(&session_restore::placement_of(&state, WindowId(i)).unwrap(), was, "window {i} is where it was (frame, workspace, focus)");
    }
    assert_eq!(state.focused_window, Some(WindowId(2)), "the focus is back on the terminal");
    assert_eq!(state.pane.active_workspace(), 0, "and the shown workspace");
}

#[test]
fn bl2482_a_window_that_closed_during_the_sleep_does_not_stop_the_others_coming_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("session-state.json");
    let mut state = desktop();
    session_restore::save_session_state_to(&state, &path).unwrap();
    windows::remove_window(&mut state, WindowId(2));
    state.windows.get_mut(&WindowId(1)).unwrap().geometry = Rect { x: 5, y: 5, width: 200, height: 100 };
    let present = session_restore::restore_from(&mut state, &session_restore::read_wm_state(&path).unwrap());
    assert_eq!(present, 2);
    assert_eq!(state.windows[&WindowId(1)].geometry, Rect { x: 40, y: 60, width: 500, height: 400 });
}

#[test]
fn bl2482_a_wake_is_a_gap_in_the_ticks_and_is_reported_once() {
    let t0 = Instant::now();
    let mut ladder = IdleStages::new(PowerTimeouts { dim_secs: 60, off_secs: 120, suspend_secs: 0 }, t0);
    ladder.tick(t0 + Duration::from_secs(1));
    assert!(!ladder.take_resumed(), "ordinary ticks are not a resume");
    ladder.tick(t0 + Duration::from_secs(1) + RESUME_GAP + Duration::from_secs(5));
    assert!(ladder.take_resumed(), "a gap of RESUME_GAP or more is a wake");
    assert!(!ladder.take_resumed(), "once");
}
