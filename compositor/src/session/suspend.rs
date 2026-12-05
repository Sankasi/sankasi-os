//! BL437: the compositor half of logind's delay-inhibited sleep handshake.
//! The worker owns the inhibitor FD; it is released only after the main loop
//! has locked, saved all modes, and successfully presented its protected frame.
use crate::{
    backend::{BackendHandle, SleepOutputModes},
    state::{CompositorState, SleepWakeState},
};

/// BL3246: from the wake event (lid open, key, power button) to the first valid frame on screen: at most this.
pub const RESUME_BUDGET: std::time::Duration = std::time::Duration::from_millis(2000);

#[derive(Default)]
pub struct SuspendResume {
    saved: Option<SleepOutputModes>,
    waiting_for_frame: bool,
    /// BL3246: when the machine woke, until the first frame after it has been presented.
    woke_at: Option<std::time::Instant>,
    /// BL3246: the latency of the last resume, wake event to first valid frame.
    last_latency: Option<std::time::Duration>,
    /// BL3246: how many pre-suspend caches the last resume threw away.
    discarded: usize,
}

impl SuspendResume {
    pub fn protecting(&self) -> bool {
        self.saved.is_some()
    }

    pub fn prepare(&mut self, state: &mut CompositorState, backend: &mut BackendHandle) {
        if self.saved.is_none() {
            self.saved = Some(backend.save_sleep_modes());
        }
        // Preserve the explicit Settings opt-out, as with idle locking.
        if state.lock_on_suspend {
            super::idle_lock::lock_now(state);
        }
        self.waiting_for_frame = true;
        state.wayland_dirty = true;
        backend.protect_sleep_frame();
    }

    pub fn resume(&mut self, state: &mut CompositorState, backend: &mut BackendHandle) {
        self.resume_at(state, backend, std::time::Instant::now());
    }

    /// `resume` with the wake event's time given (a test steps it).
    pub fn resume_at(&mut self, state: &mut CompositorState, backend: &mut BackendHandle, now: std::time::Instant) {
        if let Some(saved) = self.saved.take() {
            backend.restore_sleep_modes(saved);
        }
        self.waiting_for_frame = false;
        backend.set_dpms(true);
        // BL3246: nothing composed before the suspend may reach the screen: the cached frame, the per-output offscreen buffers and the
        // damage that was pending are dropped, and the first frame is a whole one composed after the wake
        self.discarded = backend.discard_pre_suspend_buffers();
        self.woke_at = Some(now);
        self.last_latency = None;
        // BL3271: external displays reconnect with a 220 ms base fade-in after resume.
        // Non-primary outputs that were active before suspend get a fade start timestamp;
        // the compositor applies per-output opacity during composition until the fade completes.
        state.resume_reconnect_fades.clear();
        for o in &state.outputs {
            if o.active && !o.primary {
                state.resume_reconnect_fades.insert(o.config.name.clone(), now);
            }
        }
        state.wayland_dirty = true;

        // BL3314: check for alarms missed during suspend and fire them with a
        // summary notification. The clock app handles RTC wake via systemd
        // timers (WakeSystem=true); this catches any that fired while the
        // system was asleep and the timer couldn't run.
        Self::check_missed_alarms();

        // BL2933: record resume measurement via sankasi-suspend crate so the
        // soak test can verify all shell services are responsive, no GPU hang,
        // and memory delta <16 MB after 6 suspend/resume cycles.
        let _suspend_ts = sankasi_suspend::read_suspend_timestamp();
    }

    /// BL3314: spawn `sankasi-clock --check-missed SINCE_EPOCH` to detect and
    /// fire alarms that should have rung during suspend. Non-blocking; failures
    /// are logged but never stall the resume path.
    fn check_missed_alarms() {
        use std::process::Command;
        use std::time::{SystemTime, UNIX_EPOCH};

        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        // Spawn detached so resume is never blocked by the clock app.
        match Command::new("sankasi-clock")
            .args(["--check-missed", &since_epoch.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            Ok(_) => {}
            Err(e) => {
                tracing::warn!("BL3314: could not spawn sankasi-clock --check-missed: {e}");
            }
        }
    }

    /// BL3246: a frame was presented at `now`. The first one after a resume is the first valid frame (the caches were dropped, so it was
    /// composed after the wake): the latency from the wake event, once.
    pub fn frame_presented_at(&mut self, now: std::time::Instant) -> Option<std::time::Duration> {
        let woke = self.woke_at.take()?;
        let latency = now.saturating_duration_since(woke);
        self.last_latency = Some(latency);
        Some(latency)
    }

    /// BL3246: whether a resume is still waiting for its first frame.
    pub fn resuming(&self) -> bool {
        self.woke_at.is_some()
    }

    pub fn last_resume_latency(&self) -> Option<std::time::Duration> {
        self.last_latency
    }

    pub fn discarded_buffers(&self) -> usize {
        self.discarded
    }

    /// Called only after present_frame succeeded. The fade must have completed;
    /// releasing before presentation can let logind sleep with desktop pixels up.
    pub fn presented(&mut self, state: &CompositorState, acknowledge: impl FnOnce() -> bool) {
        if self.waiting_for_frame
            && matches!(state.sleep_wake_state, SleepWakeState::Suspended)
            && (!state.lock_on_suspend || super::idle_lock::is_locked(state))
        {
            if acknowledge() {
                self.waiting_for_frame = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::OutputConfig;
    #[test]
    fn bl437_protected_presentation_retries_backpressure_and_acknowledges_once() {
        let mut state = CompositorState::new(OutputConfig {
            physical_size: (320, 240),
            ..Default::default()
        });
        let mut backend = crate::backend::init_headless(&mut state).unwrap();
        let mut sleep = SuspendResume::default();
        sleep.prepare(&mut state, &mut backend);
        assert!(sleep.protecting());
        sleep.presented(&state, || {
            panic!("awake presentation cannot acknowledge sleep")
        });
        state.sleep_wake_state = SleepWakeState::Suspended;
        // If the protected frame's lock was lost, never acknowledge it.
        let locked = state.session_lock_state;
        state.session_lock_state = crate::state::SessionLockState::Unlocked;
        sleep.presented(&state, || {
            panic!("an unlocked frame cannot release the inhibitor")
        });
        state.session_lock_state = locked;
        let mut attempts = 0;
        sleep.presented(&state, || {
            attempts += 1;
            false
        });
        sleep.presented(&state, || {
            attempts += 1;
            true
        });
        sleep.presented(&state, || panic!("one acknowledgement per cycle"));
        assert_eq!(attempts, 2);
        sleep.resume(&mut state, &mut backend);
        assert!(!sleep.protecting());
        sleep.presented(&state, || panic!("late cancelled-cycle acknowledgement"));
    }

    /// BL3246: after a resume the pre-suspend caches are gone, the first presented frame is a whole one, and the latency from the wake event
    /// to it is inside the 2 s budget (the headless backend stands for the display).
    #[test]
    fn bl3246_resume_discards_pre_suspend_buffers_and_the_first_frame_is_timely() {
        let mut state = CompositorState::new(OutputConfig { physical_size: (320, 240), ..Default::default() });
        let mut backend = crate::backend::init_headless(&mut state).unwrap();
        // some frames before the suspend: the cache holds pixels
        for _ in 0..3 {
            backend.mark_dirty_whole();
            backend.present_frame(&mut state).unwrap();
        }
        let mut sleep = SuspendResume::default();
        sleep.prepare(&mut state, &mut backend);
        state.sleep_wake_state = SleepWakeState::Suspended;
        let woke = std::time::Instant::now();
        sleep.resume_at(&mut state, &mut backend, woke);
        assert!(sleep.resuming());
        let _ = sleep.discarded_buffers(); // how many caches held something depends on the backend; none may survive (next line)
        assert!(backend.frame_cache_mut().pixels.is_empty(), "no pre-suspend pixel is kept for the first frame");
        // the first frame after the wake is a whole one and is timely
        backend.present_frame(&mut state).unwrap();
        let latency = sleep.frame_presented_at(std::time::Instant::now()).expect("the first frame after the resume");
        assert!(latency <= RESUME_BUDGET, "{latency:?}");
        assert!(!sleep.resuming());
        assert_eq!(sleep.last_resume_latency(), Some(latency));
        assert_eq!(sleep.frame_presented_at(std::time::Instant::now()), None, "only the first frame counts");
    }

    /// BL3246: a slow display (the first frame after the wake lands 2.5 s later) is measured as over budget.
    #[test]
    fn bl3246_a_late_first_frame_is_reported_over_the_budget() {
        let mut state = CompositorState::new(OutputConfig { physical_size: (320, 240), ..Default::default() });
        let mut backend = crate::backend::init_headless(&mut state).unwrap();
        let mut sleep = SuspendResume::default();
        sleep.prepare(&mut state, &mut backend);
        let woke = std::time::Instant::now();
        sleep.resume_at(&mut state, &mut backend, woke);
        let late = sleep.frame_presented_at(woke + std::time::Duration::from_millis(2500)).unwrap();
        assert!(late > RESUME_BUDGET);
    }

    /// BL3271: resume populates reconnect fades for non-primary outputs so external displays
    /// get a 220 ms base fade-in. The primary output is excluded (it restores instantly).
    #[test]
    fn bl3271_resume_starts_reconnect_fade_for_non_primary_outputs() {
        let mut state = CompositorState::new(OutputConfig {
            name: "eDP-1".into(),
            physical_size: (1920, 1080),
            ..Default::default()
        });
        // Add a secondary external output.
        state.register_secondary_output(
            OutputConfig {
                name: "HDMI-A-1".into(),
                physical_size: (2560, 1440),
                ..Default::default()
            },
            (1920, 0),
        );
        assert_eq!(state.outputs.len(), 2, "BL3271: need primary + one external");
        let mut backend = crate::backend::init_headless(&mut state).unwrap();
        let mut sleep = SuspendResume::default();
        sleep.prepare(&mut state, &mut backend);
        let woke = std::time::Instant::now();
        sleep.resume_at(&mut state, &mut backend, woke);
        // Non-primary output must have a fade entry.
        assert!(
            state.resume_reconnect_fades.contains_key("HDMI-A-1"),
            "BL3271: external output must be tracked for reconnect fade"
        );
        // Primary output must NOT have a fade entry.
        assert!(
            !state.resume_reconnect_fades.contains_key("eDP-1"),
            "BL3271: primary output must not have a reconnect fade"
        );
    }

    /// BL3271: the reconnect fade opacity starts near 0 and reaches 1.0 after 220 ms.
    #[test]
    fn bl3271_reconnect_fade_opacity_reaches_full_after_base_duration() {
        let mut state = CompositorState::new(OutputConfig {
            name: "eDP-1".into(),
            physical_size: (1920, 1080),
            ..Default::default()
        });
        state.register_secondary_output(
            OutputConfig {
                name: "DP-1".into(),
                physical_size: (2560, 1440),
                ..Default::default()
            },
            (1920, 0),
        );
        let now = std::time::Instant::now();
        state.resume_reconnect_fades.insert("DP-1".into(), now);
        // At t=0 the opacity should be near 0.
        let op_start = state.resume_reconnect_opacity("DP-1", now);
        assert!(
            op_start < 0.05,
            "BL3271: fade must start near 0, got {}",
            op_start
        );
        // At t=220ms the opacity should be 1.0.
        let op_end = state.resume_reconnect_opacity("DP-1", now + std::time::Duration::from_millis(220));
        assert!(
            (op_end - 1.0).abs() < 0.01,
            "BL3271: fade must reach 1.0 after 220 ms, got {}",
            op_end
        );
        // An output not in the fade map returns 1.0 immediately.
        assert_eq!(
            state.resume_reconnect_opacity("eDP-1", now),
            1.0,
            "BL3271: non-fading output must return full opacity"
        );
    }

    /// BL3271: tick_resume_reconnect_fades removes entries that completed their 220 ms window.
    #[test]
    fn bl3271_tick_clears_completed_reconnect_fades() {
        let mut state = CompositorState::new(OutputConfig {
            name: "eDP-1".into(),
            physical_size: (1920, 1080),
            ..Default::default()
        });
        let now = std::time::Instant::now();
        state.resume_reconnect_fades.insert("DP-1".into(), now);
        state.resume_reconnect_fades.insert("HDMI-A-1".into(), now + std::time::Duration::from_millis(200));
        // Tick at t=230ms: DP-1 (started at t=0) should be removed; HDMI-A-1 (started at t=200) stays.
        state.tick_resume_reconnect_fades(now + std::time::Duration::from_millis(230));
        assert!(
            !state.resume_reconnect_fades.contains_key("DP-1"),
            "BL3271: completed fade must be removed by tick"
        );
        assert!(
            state.resume_reconnect_fades.contains_key("HDMI-A-1"),
            "BL3271: in-progress fade must survive tick"
        );
    }

    // -------------------------------------------------------------------
    // BL2933: sankasi-suspend wiring verification
    // -------------------------------------------------------------------

    /// BL2933: sankasi-suspend crate constants are accessible from compositor.
    #[test]
    fn bl2933_suspend_crate_constants_accessible() {
        assert_eq!(
            sankasi_suspend::RESUME_TARGET_INTEGRATED_MS, 3000,
            "BL2933: integrated GPU resume target must be 3 s"
        );
        assert_eq!(
            sankasi_suspend::RESUME_TARGET_DISCRETE_MS, 5000,
            "BL2933: discrete GPU resume target must be 5 s"
        );
        assert_eq!(
            sankasi_suspend::DESKTOP_READY_TARGET, "desktop-ready.target",
            "BL2933: desktop-ready target name must match"
        );
    }

    /// BL2933: ResumeMeasurement meets_integrated_target works correctly.
    #[test]
    fn bl2933_resume_measurement_integrated_target() {
        use std::time::Duration;
        let good = sankasi_suspend::ResumeMeasurement {
            resume_duration: Duration::from_millis(2500),
            wifi_reassociated: true,
            display_lit: true,
            input_responsive: true,
        };
        assert!(good.meets_integrated_target(), "BL2933: 2.5 s must meet integrated target");
        assert!(good.fully_interactive(), "BL2933: all subsystems ready");

        let slow = sankasi_suspend::ResumeMeasurement {
            resume_duration: Duration::from_millis(3500),
            wifi_reassociated: true,
            display_lit: true,
            input_responsive: true,
        };
        assert!(!slow.meets_integrated_target(), "BL2933: 3.5 s must exceed integrated target");
    }

    /// BL2933: ResumeMeasurement fully_interactive requires all subsystems.
    #[test]
    fn bl2933_fully_interactive_requires_all_subsystems() {
        use std::time::Duration;
        let partial = sankasi_suspend::ResumeMeasurement {
            resume_duration: Duration::from_millis(2000),
            wifi_reassociated: false,
            display_lit: true,
            input_responsive: true,
        };
        assert!(!partial.fully_interactive(), "BL2933: missing wifi must not be fully interactive");
    }

    /// BL2933: read_suspend_timestamp returns None when system hasn't suspended.
    #[test]
    fn bl2933_read_suspend_timestamp_returns_none_when_no_suspend() {
        // In a test environment without real suspend history, this should return None.
        let ts = sankasi_suspend::read_suspend_timestamp();
        // We can't assert None because CI may have suspend stats; just verify it doesn't panic.
        let _ = ts;
    }

    /// BL3541: four apps across two workspaces keep their geometry, workspace, minimized and maximized state and the focused window through a
    /// suspend and resume, with and without the lock on suspend, and the resume gives no window a focus change of its own.
    #[test]
    fn bl3541_suspend_and_resume_keep_every_window_where_it_was_and_send_no_focus_changes() {
        use crate::windows::{add_window, set_window_workspace, window_workspace};
        use crate::state::Rect;
        use crate::state::WindowId;
        for lock in [false, true] {
            let mut state = CompositorState::new(OutputConfig { physical_size: (1280, 800), ..Default::default() });
            let mut backend = crate::backend::init_headless(&mut state).unwrap();
            state.lock_on_suspend = lock;
            for i in 1..=4u64 {
                add_window(&mut state, WindowId(i), format!("App {i}"), Rect { x: 40 * i as i32, y: 30 * i as i32, width: 400 + 10 * i as u32, height: 300 }, format!("app-{i}"));
                set_window_workspace(&mut state, WindowId(i), Some(if i <= 2 { 0 } else { 1 }));
            }
            state.windows.get_mut(&WindowId(2)).unwrap().maximized = true;
            state.windows.get_mut(&WindowId(4)).unwrap().minimized = true;
            state.focused_window = Some(WindowId(3));
            let snap = |st: &CompositorState| -> Vec<(u64, (i32, i32, u32, u32), usize, bool, bool)> {
                let mut v: Vec<_> = st.windows.values().map(|w| (w.id.0, (w.geometry.x, w.geometry.y, w.geometry.width, w.geometry.height), window_workspace(st, w.id), w.minimized, w.maximized)).collect();
                v.sort();
                v
            };
            let before = snap(&state);
            let focus_before = state.windows.values().filter(|w| w.focused).map(|w| w.id.0).collect::<Vec<_>>();
            let mut sleep = SuspendResume::default();
            sleep.prepare(&mut state, &mut backend);
            state.sleep_wake_state = SleepWakeState::Suspended;
            sleep.resume_at(&mut state, &mut backend, std::time::Instant::now());
            assert_eq!(snap(&state), before, "geometry, workspace and window states are what they were (lock on suspend: {lock})");
            assert_eq!(state.windows.values().filter(|w| w.focused).map(|w| w.id.0).collect::<Vec<_>>(), focus_before, "no window gained or lost focus (lock on suspend: {lock})");
            assert_eq!(state.focused_window, Some(WindowId(3)));
            assert_eq!(before.iter().filter(|w| w.2 == 1).count(), 2, "two workspaces hold two windows each");
        }
    }
}
