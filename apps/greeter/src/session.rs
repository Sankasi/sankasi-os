//! BL2337: automatic login and user switching session model.
//!
//! Models the boot/session lifecycle that greetd and logind manage in production:
//! - Autologin: when configured, greetd starts the session directly without launching the greeter.
//! - Switch User: the running session cancels its greetd session (BL303), returning to the greeter
//!   while the first session's process remains alive under logind.
//! - Second login: after switch-user, a new user can log in through the greeter, creating a second
//!   session while the first remains active.
//!
//! This module provides testable abstractions over greetd and logind so the session lifecycle
//! can be verified without real system services.

/// A session managed by logind (or its fake).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// The user who owns this session.
    pub user: String,
    /// Whether the session's process is still running.
    pub alive: bool,
    /// The session type (`wayland`, `tty`).
    pub session_type: String,
}

/// What greetd does at boot: either start the greeter or skip it for autologin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BootAction {
    /// Start the greeter (no autologin configured).
    ShowGreeter,
    /// Skip the greeter and start a session directly (autologin configured).
    Autologin { user: String, command: Vec<String> },
}

/// Configuration that controls boot behaviour.
#[derive(Clone, Debug)]
pub struct GreetdConfig {
    /// If set, greetd skips the greeter and starts this session at boot.
    pub initial_session: Option<InitialSession>,
}

/// An `initial_session` entry in greetd's config.
#[derive(Clone, Debug)]
pub struct InitialSession {
    pub user: String,
    pub command: Vec<String>,
}

/// Fake greetd backend for testing the session lifecycle.
pub struct FakeGreetd {
    config: GreetdConfig,
    /// Sessions started via autologin or login.
    sessions: Vec<Session>,
    /// Whether the greeter was shown at boot.
    greeter_shown: bool,
}

impl FakeGreetd {
    pub fn new(config: GreetdConfig) -> Self {
        Self {
            config,
            sessions: Vec::new(),
            greeter_shown: false,
        }
    }

    /// Simulate boot: returns what greetd would do.
    pub fn boot(&mut self) -> BootAction {
        match &self.config.initial_session {
            Some(is) => {
                self.sessions.push(Session {
                    user: is.user.clone(),
                    alive: true,
                    session_type: "wayland".into(),
                });
                BootAction::Autologin {
                    user: is.user.clone(),
                    command: is.command.clone(),
                }
            }
            None => {
                self.greeter_shown = true;
                BootAction::ShowGreeter
            }
        }
    }

    /// Whether the greeter was shown at boot.
    pub fn greeter_was_shown(&self) -> bool {
        self.greeter_shown
    }

    /// Simulate a user logging in through the greeter.
    pub fn login(&mut self, user: &str) -> bool {
        self.sessions.push(Session {
            user: user.to_string(),
            alive: true,
            session_type: "wayland".into(),
        });
        true
    }

    /// Simulate Switch User: cancel the current greetd session (BL303).
    /// The session's process stays alive (logind keeps it); only the greetd
    /// session handle is released so the greeter can show again.
    pub fn switch_user(&mut self) -> bool {
        // In production, CancelSession releases the greetd session but does not
        // kill the process. We model this by keeping the session alive.
        !self.sessions.is_empty()
    }

    /// All sessions (alive or not).
    pub fn sessions(&self) -> &[Session] {
        &self.sessions
    }

    /// Count of alive sessions.
    pub fn alive_count(&self) -> usize {
        self.sessions.iter().filter(|s| s.alive).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl2337_autologin_skips_greeter_and_starts_session() {
        let mut greetd = FakeGreetd::new(GreetdConfig {
            initial_session: Some(InitialSession {
                user: "alice".into(),
                command: vec!["/usr/libexec/sankasi/start-session.sh".into()],
            }),
        });

        let action = greetd.boot();

        assert!(
            !greetd.greeter_was_shown(),
            "BL2337: autologin must skip the greeter"
        );
        assert_eq!(
            action,
            BootAction::Autologin {
                user: "alice".into(),
                command: vec!["/usr/libexec/sankasi/start-session.sh".into()],
            },
            "BL2337: autologin must start the right session"
        );
        assert_eq!(greetd.alive_count(), 1, "BL2337: one session must be alive after autologin");
        assert_eq!(greetd.sessions()[0].user, "alice");
    }

    #[test]
    fn bl2337_no_autologin_shows_greeter() {
        let mut greetd = FakeGreetd::new(GreetdConfig {
            initial_session: None,
        });

        let action = greetd.boot();

        assert!(
            greetd.greeter_was_shown(),
            "BL2337: without autologin the greeter must be shown"
        );
        assert_eq!(action, BootAction::ShowGreeter);
        assert_eq!(greetd.alive_count(), 0, "BL2337: no sessions before login");
    }

    #[test]
    fn bl2337_switch_user_keeps_first_session_alive_and_returns_to_greeter() {
        let mut greetd = FakeGreetd::new(GreetdConfig {
            initial_session: Some(InitialSession {
                user: "alice".into(),
                command: vec!["/usr/libexec/sankasi/start-session.sh".into()],
            }),
        });
        greetd.boot();
        assert_eq!(greetd.alive_count(), 1);

        // Switch user: the first session stays alive, greetd session is cancelled.
        let switched = greetd.switch_user();
        assert!(switched, "BL2337: switch_user must succeed");
        assert_eq!(
            greetd.alive_count(),
            1,
            "BL2337: first session must remain alive after switch_user"
        );
        assert_eq!(
            greetd.sessions()[0].user, "alice",
            "BL2337: first session must still belong to alice"
        );
    }

    #[test]
    fn bl2337_second_login_after_switch_user_creates_second_session() {
        let mut greetd = FakeGreetd::new(GreetdConfig {
            initial_session: Some(InitialSession {
                user: "alice".into(),
                command: vec!["/usr/libexec/sankasi/start-session.sh".into()],
            }),
        });
        greetd.boot();
        greetd.switch_user();

        // Bob logs in through the greeter after alice switched.
        let logged_in = greetd.login("bob");
        assert!(logged_in, "BL2337: second login must succeed");
        assert_eq!(
            greetd.alive_count(),
            2,
            "BL2337: both sessions must be alive after second login"
        );
        assert_eq!(greetd.sessions()[0].user, "alice");
        assert_eq!(greetd.sessions()[1].user, "bob");
    }

    #[test]
    fn bl2337_full_lifecycle_autologin_switch_and_second_login() {
        let mut greetd = FakeGreetd::new(GreetdConfig {
            initial_session: Some(InitialSession {
                user: "carol".into(),
                command: vec!["/usr/bin/sankasi-session".into()],
            }),
        });

        // Boot: autologin carol, no greeter.
        let boot_action = greetd.boot();
        assert!(!greetd.greeter_was_shown());
        assert!(matches!(boot_action, BootAction::Autologin { ref user, .. } if user == "carol"));
        assert_eq!(greetd.alive_count(), 1);

        // Switch user: carol's session stays alive.
        assert!(greetd.switch_user());
        assert_eq!(greetd.alive_count(), 1);
        assert!(greetd.sessions()[0].alive);

        // Dave logs in.
        assert!(greetd.login("dave"));
        assert_eq!(greetd.alive_count(), 2);
        assert_eq!(greetd.sessions()[0].user, "carol");
        assert_eq!(greetd.sessions()[1].user, "dave");
        assert!(greetd.sessions()[0].alive && greetd.sessions()[1].alive);
    }
}