//! OR14: startup feedback. A click on the dock shows the busy cursor at once and keeps showing it until the app's
//! first window maps or a timeout passes.
//!
//! The compositor sees the press on the dock before it knows which app the person meant (the dock package asks the
//! launch socket a moment later), so the feedback has two steps: a guess at the press (short, 1.5 s: the click may
//! have hit a running app or empty dock space) that a named launch from the launch socket replaces with the full 10 s
//! wait for that app's window. Any window that maps ends a guess; the named app's window ends its own wait.
//!
//! The machine is plain data with the time passed in, so the tests drive it without a clock. One shared copy
//! (`note_*`, `is_busy`) lets the launch-socket thread and the input path talk to the main loop.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a named launch may take to show its first window before the busy cursor stops anyway.
pub const LAUNCH_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a dock press shows busy before the launch socket names an app.
pub const GUESS_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    /// `None`: a press on the dock, the app not known yet.
    app: Option<String>,
    started: Instant,
    limit: Duration,
}

impl Entry {
    fn limit(&self) -> Duration {
        self.limit
    }
    fn live(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started) < self.limit()
    }
}

#[derive(Debug, Default)]
pub struct StartupFeedback {
    entries: Vec<Entry>,
}

impl StartupFeedback {
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// A press on the dock: busy now, app unknown.
    pub fn press(&mut self, now: Instant) {
        self.tick(now);
        self.entries
            .retain(|e| e.app.is_some() || e.limit == LAUNCH_TIMEOUT);
        self.entries.push(Entry {
            app: None,
            started: now,
            limit: GUESS_TIMEOUT,
        });
    }

    /// The launch socket was asked to start `app`: the full wait for its window. Replaces the guess the press made
    /// and an earlier wait for the same app.
    pub fn launch(&mut self, app: &str, now: Instant) {
        self.tick(now);
        self.entries
            .retain(|e| e.app.as_deref().is_some_and(|a| a != app));
        self.entries.push(Entry {
            app: Some(app.to_string()),
            started: now,
            limit: LAUNCH_TIMEOUT,
        });
    }

    /// An xdg launch without an app-id hint waits for the first window.
    pub fn activation_launch(&mut self, now: Instant) {
        self.entries.retain(|e| e.app.is_some());
        self.entries.push(Entry {
            app: None,
            started: now,
            limit: LAUNCH_TIMEOUT,
        });
    }

    /// A window of `app` mapped: its wait is over, and so is any guess (a window did open).
    pub fn mapped(&mut self, app: &str) {
        self.entries
            .retain(|e| e.app.as_deref().is_some_and(|a| a != app));
    }

    /// Drop what has timed out.
    pub fn tick(&mut self, now: Instant) {
        self.entries.retain(|e| e.live(now));
    }

    /// Whether the busy cursor shows at `now`.
    pub fn busy(&self, now: Instant) -> bool {
        self.entries.iter().any(|e| e.live(now))
    }
}

static SHARED: Mutex<StartupFeedback> = Mutex::new(StartupFeedback::new());

fn with<R>(f: impl FnOnce(&mut StartupFeedback) -> R) -> Option<R> {
    SHARED.lock().ok().map(|mut s| f(&mut s))
}

/// A press on the dock.
pub fn note_press() {
    with(|s| s.press(Instant::now()));
}
/// The launch socket was asked to start `app`.
pub fn note_launch(app: &str) {
    with(|s| s.launch(app, Instant::now()));
}
pub fn note_activation_launch() {
    with(|s| s.activation_launch(Instant::now()));
}
/// A window of `app` mapped.
pub fn note_mapped(app: &str) {
    with(|s| s.mapped(app));
}
/// BL9775: when a trusted client (the top bar's launcher, the dock) last asked for an activation token: the app it starts
/// next. A window taking the focus within LAUNCH_TIMEOUT of it is that launch arriving, and completes the launcher
/// handoff (BL9740); any other window that maps or raises itself (an app restarting, an X11 app activating itself) is not,
/// and leaves an open launcher on screen with the keyboard.
static LAUNCH_TOKEN_AT: Mutex<Option<Instant>> = Mutex::new(None);

pub fn note_launch_token() {
    if let Ok(mut t) = LAUNCH_TOKEN_AT.lock() {
        *t = Some(Instant::now());
    }
}

/// Whether a launch token is pending (made less than LAUNCH_TIMEOUT before `now`); taking it ends it.
pub fn take_launch_token(now: Instant) -> bool {
    LAUNCH_TOKEN_AT
        .lock()
        .ok()
        .and_then(|mut t| t.take())
        .is_some_and(|at| now.saturating_duration_since(at) < LAUNCH_TIMEOUT)
}

/// Whether the busy cursor shows now (also drops what timed out).
pub fn is_busy() -> bool {
    with(|s| {
        let now = Instant::now();
        s.tick(now);
        s.busy(now)
    })
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl431_unnamed_activation_waits_for_map_or_full_launch_timeout() {
        let now = Instant::now();
        let mut s = StartupFeedback::new();
        s.activation_launch(now);
        assert!(s.busy(now + Duration::from_secs(2)));
        s.press(now + Duration::from_secs(1));
        assert!(
            s.busy(now + Duration::from_secs(3)),
            "another bar press must not shorten launch feedback"
        );
        assert!(!s.busy(now + LAUNCH_TIMEOUT));
        s.mapped("first-app");
        assert!(!s.busy(now));
        s.launch("named", now);
        s.activation_launch(now);
        s.mapped("other-app");
        assert!(s.busy(now), "unrelated map must preserve the named wait");
        s.mapped("named");
        assert!(!s.busy(now));
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn idle_at_start() {
        let f = StartupFeedback::new();
        assert!(!f.busy(Instant::now()));
    }

    #[test]
    fn a_dock_press_is_busy_at_once_and_a_guess_times_out() {
        let t0 = Instant::now();
        let mut f = StartupFeedback::new();
        f.press(t0);
        assert!(f.busy(t0), "busy the moment the dock is pressed");
        assert!(f.busy(t0 + ms(1400)));
        assert!(
            !f.busy(t0 + GUESS_TIMEOUT),
            "a press that names no app stops after the guess"
        );
        f.tick(t0 + ms(2000));
        assert!(f.entries.is_empty());
    }

    #[test]
    fn a_named_launch_holds_until_the_window_maps() {
        let t0 = Instant::now();
        let mut f = StartupFeedback::new();
        f.press(t0);
        f.launch("org.sankasi.notes", t0 + ms(300));
        assert_eq!(f.entries.len(), 1, "the named launch replaces the guess");
        assert!(f.busy(t0 + ms(5000)), "still waiting well past the guess");
        f.mapped("org.sankasi.notes");
        assert!(!f.busy(t0 + ms(5001)), "its window mapped: done");
    }

    #[test]
    fn a_named_launch_stops_at_the_ten_second_timeout() {
        let t0 = Instant::now();
        let mut f = StartupFeedback::new();
        f.launch("org.sankasi.files", t0);
        assert!(f.busy(t0 + ms(9999)));
        assert!(!f.busy(t0 + LAUNCH_TIMEOUT));
    }

    #[test]
    fn another_apps_window_does_not_end_this_wait_but_ends_a_guess() {
        let t0 = Instant::now();
        let mut f = StartupFeedback::new();
        f.launch("org.sankasi.files", t0);
        f.mapped("org.sankasi.terminal");
        assert!(f.busy(t0 + ms(100)), "files is still starting");
        let mut g = StartupFeedback::new();
        g.press(t0);
        g.mapped("org.sankasi.terminal");
        assert!(
            !g.busy(t0 + ms(100)),
            "a window opened, so the dock press had its answer"
        );
    }

    #[test]
    fn two_launches_are_tracked_apart() {
        let t0 = Instant::now();
        let mut f = StartupFeedback::new();
        f.launch("a", t0);
        f.launch("b", t0 + ms(10));
        f.mapped("a");
        assert!(f.busy(t0 + ms(20)), "b is still starting");
        f.mapped("b");
        assert!(!f.busy(t0 + ms(30)));
    }

    #[test]
    fn a_second_press_does_not_pile_up_guesses() {
        let t0 = Instant::now();
        let mut f = StartupFeedback::new();
        f.press(t0);
        f.press(t0 + ms(100));
        f.press(t0 + ms(200));
        assert_eq!(f.entries.len(), 1);
    }
}
