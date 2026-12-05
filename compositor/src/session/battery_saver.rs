//! BL2848: the battery saver, wired. `sankasi-energy` is the state machine (on at 20 percent or by request, off by request or once charged
//! above 30 percent, the toast text) and the two files the session shares; this is what runs it in the compositor: the battery read every
//! 2 s, the top bar's request file taken, and the effects applied and undone without a restart:
//!  - motion off: `CompositorState::battery_saver` makes `motion_reduced()` true (look-and-feel 9: Reduce motion's behaviour);
//!  - glass blur at 8 px: every material's blur is capped at `SAVER_BLUR_RADIUS_PX` (`shell::glass`);
//!  - the CPU governor: the power-profiles-daemon profile `power-saver` (its governor and energy preference), the earlier profile restored after;
//!  - background sync and location polling: the state file (`sankasi_energy::background_sync_paused`, `location_interval_secs`), which the
//!    update checker reads before a periodic check and a location poller reads for its interval;
//!  - the dismissal toast, through the notification daemon.
//! The top-bar's leaf icon, "Battery saver on" label and the quick-setting row are the shell's (they read the state file and write the request).

use crate::session::battery_notify::{BatteryBackend, SysfsBattery};
use crate::state::CompositorState;
use sankasi_energy::{ActivationReason, BatterySaver};
use std::time::{Duration, Instant};

/// How often the battery is read.
pub const POLL_EVERY: Duration = Duration::from_secs(2);

/// What the saver does outside the compositor's own frame.
pub trait Effects {
    /// The power-profiles-daemon profile `power-saver` (the CPU governor) on, or the earlier profile back.
    fn set_power_saver(&mut self, on: bool);
    /// A toast for the person.
    fn toast(&mut self, text: &str);
}

/// The real effects: `powerprofilesctl` and the notification daemon, on a thread of their own (neither may hold the frame).
#[derive(Default)]
pub struct RealEffects {
    before: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}

impl Effects for RealEffects {
    fn set_power_saver(&mut self, on: bool) {
        let before = self.before.clone();
        std::thread::spawn(move || {
            let run = |args: &[&str]| std::process::Command::new("powerprofilesctl").args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok();
            if on {
                let cur = run(&["get"]).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| !s.is_empty());
                if cur.as_deref() != Some("power-saver") {
                    *before.lock().unwrap_or_else(|e| e.into_inner()) = cur;
                }
                let _ = run(&["set", "power-saver"]);
            } else if let Some(p) = before.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let _ = run(&["set", &p]);
            }
        });
    }

    fn toast(&mut self, text: &str) {
        let text = text.to_string();
        std::thread::spawn(move || {
            let _ = std::process::Command::new("busctl")
                .args(["--user", "call", "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "Notify", "susssasa{sv}i", "Sankasi OS", "0", "battery-caution", &text, "", "0", "0", "-1"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        });
    }
}

pub struct SaverService {
    pub saver: BatterySaver,
    battery: Box<dyn BatteryBackend>,
    effects: Box<dyn Effects>,
    last: Option<Instant>,
    /// what was last applied (the saver's `active`)
    applied: bool,
}

impl SaverService {
    pub fn new(battery: Box<dyn BatteryBackend>, effects: Box<dyn Effects>) -> SaverService {
        SaverService { saver: BatterySaver::new(), battery, effects, last: None, applied: false }
    }

    /// The real one: the battery from sysfs, the effects of the machine.
    pub fn system() -> SaverService {
        // a stale state file of an earlier session (a crash with the saver on) must not pause sync of a session that starts with it off
        let _ = sankasi_energy::write_state(None);
        SaverService::new(Box::new(SysfsBattery), Box::new(RealEffects::default()))
    }

    /// One pass of the main loop: the request taken at once, the battery every 2 s; the effects follow the saver's state.
    pub fn tick(&mut self, state: &mut CompositorState, now: Instant) {
        if let Some(on) = sankasi_energy::take_request() {
            self.saver.apply_request(on);
        }
        if self.last.map_or(true, |t| now.saturating_duration_since(t) >= POLL_EVERY) {
            self.last = Some(now);
            let b = self.battery.read_battery();
            // a machine with no battery (a desktop) never switches it on by itself
            if b.present {
                self.saver.update_battery_level(b.percent);
            }
        }
        if self.saver.active != self.applied {
            self.applied = self.saver.active;
            self.apply(state);
        }
        if let Some(t) = self.saver.take_toast() {
            self.effects.toast(&t);
        }
    }

    fn apply(&mut self, state: &mut CompositorState) {
        let on = self.saver.active;
        state.battery_saver = on;
        crate::shell::glass::set_battery_saver(on);
        state.lock_prompt.rev += 1;
        state.wayland_dirty = true;
        let _ = sankasi_energy::write_state(if on { self.saver.reason } else { None });
        self.effects.set_power_saver(on);
        // the enable toast (battery-saver-and-misc5.md 1.3: a manual enable or at 20 percent); the disable toast is the saver's own pending one
        if on {
            self.effects.toast(sankasi_energy::TOAST_ENABLED);
        }
        tracing::info!(on, reason = ?self.saver.reason, "battery saver");
    }

    /// Why it is on (the top bar says "automatic" or not).
    pub fn reason(&self) -> Option<ActivationReason> {
        self.saver.reason
    }
}

#[cfg(test)]
#[path = "battery_saver_tests.rs"]
mod battery_saver_tests;
