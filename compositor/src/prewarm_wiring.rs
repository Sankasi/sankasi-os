//! W141: the compositor's side of the prewarm of app processes. The policy is `sankasi_prewarm::Prewarm` (what to start and stop, and when);
//! this owns it, turns what it says into calls on a [`Warmer`] (which starts a held engine process, releases it at a click, stops it) and
//! gives the launcher one question, [`claim`]: "is there a warm process for this app, and has it been told to go?".
//!
//! Off unless the person asks for it: `prewarm.apps` in desktop.json names the apps to keep warm (an empty list, the default, starts
//! nothing; the dock's own pinned list is the planned source, read from the metadata store, and is not wired yet). Warm processes start
//! only while the desktop is idle, as the policy says, and in the app's normal sandbox.

use sankasi_prewarm::{Action, Policy, Prewarm, Situation};
use std::collections::BTreeSet;
use std::sync::Mutex;

/// Whatever starts, releases and stops the held processes (the launcher's spawn code in production, a fake in tests).
pub trait Warmer {
    /// Starts the app's engine process held (`--hold FIFO`): loaded, no window.
    fn start(&mut self, app: &str) -> Result<(), String>;
    /// Tells a held process to go (one byte on its FIFO). False when it is not there or cannot be told.
    fn release(&mut self, app: &str) -> bool;
    /// Ends a held process that is not wanted.
    fn stop(&mut self, app: &str);
    /// Apps whose held process has ended by itself since the last call.
    fn exited(&mut self) -> Vec<String>;
}

pub struct Wiring<W: Warmer> {
    prewarm: Prewarm,
    warmer: W,
}

impl<W: Warmer> Wiring<W> {
    pub fn new(policy: Policy, warmer: W) -> Wiring<W> {
        Wiring {
            prewarm: Prewarm::new(policy),
            warmer,
        }
    }

    pub fn warmer(&self) -> &W {
        &self.warmer
    }

    /// One look at the desktop (once a second): what the policy says is done through the warmer. A start that fails is reported to the policy,
    /// which rests the app for a minute; a held process that ended by itself is the same.
    pub fn tick(&mut self, now_ms: u64, idle: bool, pinned: &[String], running: &BTreeSet<String>) {
        for app in self.warmer.exited() {
            self.prewarm.start_failed(&app, now_ms);
        }
        let s = Situation {
            now_ms,
            idle,
            pinned,
            running,
        };
        for a in self.prewarm.tick(&s) {
            match a {
                Action::Stop(app) => self.warmer.stop(&app),
                Action::Start(app) => {
                    if let Err(e) = self.warmer.start(&app) {
                        tracing::warn!(app = %app, error = %e, "prewarm: the held start failed");
                        self.prewarm.start_failed(&app, now_ms);
                    }
                }
            }
        }
    }

    /// The person clicked `app`. True when a warm process was there and has been told to go (the launcher starts nothing); false when the click
    /// starts the app as it always did. A warm process that cannot be told is stopped and the click is cold.
    pub fn claim(&mut self, app: &str) -> bool {
        if !self.prewarm.claim(app) {
            return false;
        }
        if self.warmer.release(app) {
            true
        } else {
            self.warmer.stop(app);
            false
        }
    }
}

/// The compositor's one wiring, made when the desktop asks for prewarm (see `enable`).
static WIRING: Mutex<Option<Wiring<crate::launch_socket::HeldProcesses>>> = Mutex::new(None);

/// Turns prewarm on with the production warmer (the launcher's held starts). Safe to call again: the policy is kept.
pub fn enable() {
    let mut w = WIRING.lock().unwrap_or_else(|e| e.into_inner());
    if w.is_none() {
        *w = Some(Wiring::new(
            Policy::default(),
            crate::launch_socket::HeldProcesses::default(),
        ));
    }
}

/// Turns it off: every warm process is stopped.
pub fn disable() {
    let mut w = WIRING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(mut wiring) = w.take() {
        for app in wiring
            .prewarm
            .warm_apps()
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>()
        {
            wiring.warmer.stop(&app);
        }
    }
}

/// The launcher's question at a click: a warm process of `app` was released (so there is nothing to start)?
pub fn claim(app: &str) -> bool {
    let mut w = WIRING.lock().unwrap_or_else(|e| e.into_inner());
    w.as_mut().is_some_and(|wiring| wiring.claim(app))
}

/// Once a second from the main loop.
pub fn tick(now_ms: u64, idle: bool, pinned: &[String], running: &BTreeSet<String>) {
    let mut w = WIRING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(wiring) = w.as_mut() {
        wiring.tick(now_ms, idle, pinned, running);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        started: Vec<String>,
        released: Vec<String>,
        stopped: Vec<String>,
        fail_start: BTreeSet<String>,
        fail_release: bool,
        died: Vec<String>,
    }
    impl Warmer for Fake {
        fn start(&mut self, app: &str) -> Result<(), String> {
            if self.fail_start.contains(app) {
                return Err("no".into());
            }
            self.started.push(app.into());
            Ok(())
        }
        fn release(&mut self, app: &str) -> bool {
            self.released.push(app.into());
            !self.fail_release
        }
        fn stop(&mut self, app: &str) {
            self.stopped.push(app.into());
        }
        fn exited(&mut self) -> Vec<String> {
            std::mem::take(&mut self.died)
        }
    }

    fn pins() -> Vec<String> {
        ["com.a", "com.b", "com.c"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    }

    #[test]
    fn an_idle_desktop_warms_one_pinned_app_a_second_and_a_busy_one_none() {
        let mut w = Wiring::new(Policy::default(), Fake::default());
        let none = BTreeSet::new();
        w.tick(0, false, &pins(), &none);
        assert!(
            w.warmer().started.is_empty(),
            "nothing starts while the person is busy"
        );
        w.tick(1_000, true, &pins(), &none);
        w.tick(1_500, true, &pins(), &none);
        assert_eq!(w.warmer().started, vec!["com.a"], "one start, then the gap");
        w.tick(2_100, true, &pins(), &none);
        w.tick(3_200, true, &pins(), &none);
        w.tick(4_300, true, &pins(), &none);
        assert_eq!(
            w.warmer().started,
            vec!["com.a", "com.b", "com.c"],
            "three at most, in the dock's order"
        );
    }

    #[test]
    fn a_click_on_a_warm_app_releases_it_and_a_click_on_a_cold_one_does_not() {
        let mut w = Wiring::new(Policy::default(), Fake::default());
        let none = BTreeSet::new();
        w.tick(1_000, true, &pins(), &none);
        assert!(w.claim("com.a"), "warm: released, nothing to start");
        assert_eq!(w.warmer().released, vec!["com.a"]);
        assert!(
            !w.claim("com.a"),
            "no longer warm: a second click starts it as always"
        );
        assert!(!w.claim("com.z"), "never warm");
        assert_eq!(w.warmer().released.len(), 1);
    }

    #[test]
    fn a_warm_process_that_cannot_be_released_is_stopped_and_the_click_is_cold() {
        let mut w = Wiring::new(
            Policy::default(),
            Fake {
                fail_release: true,
                ..Default::default()
            },
        );
        w.tick(1_000, true, &pins(), &BTreeSet::new());
        assert!(!w.claim("com.a"));
        assert_eq!(w.warmer().stopped, vec!["com.a"]);
    }

    #[test]
    fn a_failed_or_dead_start_rests_the_app_for_a_minute() {
        let mut w = Wiring::new(
            Policy::default(),
            Fake {
                fail_start: ["com.a".to_string()].into(),
                ..Default::default()
            },
        );
        let none = BTreeSet::new();
        w.tick(1_000, true, &pins(), &none);
        w.tick(2_100, true, &pins(), &none);
        assert_eq!(
            w.warmer().started,
            vec!["com.b"],
            "com.a failed, the next is tried"
        );
        // a held process that dies by itself rests too
        w.warmer.died.push("com.b".into());
        w.tick(3_200, true, &pins(), &none);
        assert!(w.warmer().started.contains(&"com.c".to_string()));
        assert_eq!(
            w.warmer().started.iter().filter(|a| *a == "com.b").count(),
            1,
            "not tried again within the minute"
        );
    }

    #[test]
    fn an_unpinned_or_now_running_app_is_stopped() {
        let mut w = Wiring::new(Policy::default(), Fake::default());
        let none = BTreeSet::new();
        w.tick(1_000, true, &pins(), &none);
        w.tick(2_100, true, &["com.b".to_string()], &none);
        assert_eq!(w.warmer().stopped, vec!["com.a"], "unpinned");
        w.tick(
            3_200,
            true,
            &["com.b".to_string()],
            &["com.b".to_string()].into(),
        );
        assert!(
            w.warmer().stopped.contains(&"com.b".to_string()),
            "it has a window now"
        );
    }
}
