//! The password dialog's state machine: pure, no window and no D-Bus.

use crate::helper::AttemptResult;
use sankasi_a11y::{Node, Tree};
use sankasi_toolkit::focus::Role;
use sankasi_toolkit::Rect;

/// A user polkit allows to authenticate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub uid: u32,
    pub name: String,
}

/// One `BeginAuthentication` request.
#[derive(Debug, Clone)]
pub struct AuthRequest {
    pub action_id: String,
    pub message: String,
    pub icon_name: String,
    pub cookie: String,
    pub identities: Vec<Identity>,
}

/// What the dialog ended with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Authenticated,
    Cancelled,
}

/// What to hand to the helper when the user submits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submit {
    pub username: String,
    pub password: String,
}

/// BL3249: the dialog gives up after this long without an answer (docs/design/camera-settings-polkit-keyring.md 2.1).
pub const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// BL2178: keyboard focus targets in tab order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusTarget {
    /// BL3249: the user picker, first in the order when two or more administrators may authenticate.
    UserPicker,
    PasswordField,
    CancelButton,
    AuthenticateButton,
}

pub struct Dialog {
    pub request: AuthRequest,
    pub identity_index: usize,
    password: String,
    pub error: Option<String>,
    /// A helper attempt is running (the dialog ignores input meanwhile).
    pub busy: bool,
    outcome: Option<Outcome>,
    pub attempts: u32,
    /// BL2177: pending alert events for assistive technology.
    alerts: Vec<AlertEvent>,
    /// BL2178: index into [`Dialog::focus_order`] of the keyboard focus (starts on the password field).
    pub focus_index: usize,
    /// BL3249: when the dialog opened, for the 30 s timeout and the entrance.
    pub opened: std::time::Instant,
    /// BL3249: when the current error appeared, for its 140 ms fade.
    pub error_at: Option<std::time::Instant>,
    /// BL3249: the user picker's list is open.
    pub picker_open: bool,
}

impl Dialog {
    pub fn new(request: AuthRequest) -> Self {
        let mut d = Self { request, identity_index: 0, password: String::new(), error: None, busy: false, outcome: None, attempts: 0, alerts: Vec::new(), focus_index: 0, opened: std::time::Instant::now(), error_at: None, picker_open: false };
        // the password field has the keyboard when the dialog opens
        d.focus_index = d.focus_order().iter().position(|t| *t == FocusTarget::PasswordField).unwrap_or(0);
        d
    }

    /// BL3249: whether two or more users may authenticate, so the picker is shown.
    pub fn has_picker(&self) -> bool {
        self.request.identities.len() >= 2
    }

    /// BL3249: the tab order: user picker (only with two or more administrators), password field, Cancel, Authenticate.
    pub fn focus_order(&self) -> Vec<FocusTarget> {
        let mut v = Vec::new();
        if self.has_picker() {
            v.push(FocusTarget::UserPicker);
        }
        v.extend([FocusTarget::PasswordField, FocusTarget::CancelButton, FocusTarget::AuthenticateButton]);
        v
    }

    /// BL2178: the current keyboard focus target.
    pub fn focus_target(&self) -> FocusTarget {
        let o = self.focus_order();
        o[self.focus_index.min(o.len() - 1)]
    }

    /// BL2178: advance focus to the next target in tab order.
    pub fn tab_forward(&mut self) {
        if self.outcome.is_some() {
            return;
        }
        self.picker_open = false;
        self.focus_index = (self.focus_index + 1) % self.focus_order().len();
    }

    /// BL2178: move focus to the previous target in tab order.
    pub fn tab_backward(&mut self) {
        if self.outcome.is_some() {
            return;
        }
        self.picker_open = false;
        let n = self.focus_order().len();
        self.focus_index = if self.focus_index == 0 { n - 1 } else { self.focus_index - 1 };
    }

    /// BL3249: choose the user to authenticate as (a click on a row of the picker, or Enter on the focused row).
    pub fn pick(&mut self, i: usize) {
        if !self.busy && i < self.request.identities.len() {
            self.identity_index = i;
        }
        self.picker_open = false;
    }

    /// BL3249: open or close the picker's list.
    pub fn toggle_picker(&mut self) {
        if self.has_picker() && !self.busy && self.outcome.is_none() {
            self.picker_open = !self.picker_open;
        }
    }

    /// BL3249: past the 30 s timeout with nothing authenticated (an attempt that is running is allowed to finish): cancels. True when it did.
    pub fn check_timeout(&mut self, now: std::time::Instant) -> bool {
        if self.outcome.is_none() && !self.busy && now.saturating_duration_since(self.opened) >= TIMEOUT {
            self.cancel();
            return true;
        }
        false
    }

    /// BL3249: 0 to 1 over 140 ms (fast) after an error appears; Reduce Motion shows it at once.
    pub fn error_alpha(&self, now: std::time::Instant, reduce_motion: bool) -> f32 {
        match (&self.error, self.error_at) {
            (None, _) => 0.0,
            (Some(_), Some(at)) if !reduce_motion => (now.saturating_duration_since(at).as_millis() as f32 / 140.0).clamp(0.0, 1.0),
            _ => 1.0,
        }
    }

    pub fn identity(&self) -> Option<&Identity> {
        self.request.identities.get(self.identity_index)
    }

    /// Number of typed characters (the dialog shows dots, never the text).
    pub fn typed_len(&self) -> usize {
        self.password.chars().count()
    }

    /// Typed text; control characters are ignored. Clears the error line.
    pub fn type_text(&mut self, text: &str) {
        if self.busy || self.outcome.is_some() {
            return;
        }
        let t: String = text.chars().filter(|c| !c.is_control()).collect();
        if !t.is_empty() {
            self.password.push_str(&t);
        }
    }

    /// BL2178: backspace only removes a character when the password field is focused.
    pub fn backspace(&mut self) {
        if !self.busy && self.outcome.is_none() && self.focus_target() == FocusTarget::PasswordField {
            self.password.pop();
        }
    }

    /// Switch to the next identity that may authenticate (when polkit offered several).
    pub fn next_identity(&mut self) {
        if !self.busy && self.request.identities.len() > 1 {
            self.identity_index = (self.identity_index + 1) % self.request.identities.len();
        }
    }

    /// Enter / the Authenticate button. None if nothing to submit (empty, busy, finished, no identity).
    pub fn submit(&mut self) -> Option<Submit> {
        if self.busy || self.outcome.is_some() || self.password.is_empty() {
            return None;
        }
        let username = self.identity()?.name.clone();
        self.busy = true;
        // BL3249: the error stays until the next submission
        self.error = None;
        self.error_at = None;
        self.picker_open = false;
        self.attempts += 1;
        Some(Submit { username, password: self.password.clone() })
    }

    /// The helper answered. Success ends the dialog; failure shows the error, empties the field and lets the user retry.
    pub fn finish_attempt(&mut self, result: AttemptResult) {
        self.busy = false;
        match result {
            AttemptResult::Success => {
                self.password.clear();
                self.outcome = Some(Outcome::Authenticated);
            }
            AttemptResult::Failure(msg) => {
                self.password.clear();
                // a wrong password is heard (honours the sound-effects setting)
                sankasi_toolkit::sound_theme::play_event("dialog-error");
                let err = if msg.eq_ignore_ascii_case("Authentication failure") || msg.is_empty() {
                    "Incorrect password. Try again.".to_string()
                } else {
                    msg
                };
                // BL2177: emit alert for screen readers.
                self.alerts.push(AlertEvent { message: err.clone() });
                self.error = Some(err);
                self.error_at = Some(std::time::Instant::now());
            }
            AttemptResult::HelperError(msg) => {
                self.password.clear();
                // BL2177: emit alert for screen readers.
                self.alerts.push(AlertEvent { message: msg.clone() });
                self.error = Some(msg);
                self.error_at = Some(std::time::Instant::now());
            }
        }
    }

    /// Cancel button, Escape, or polkit cancelling the request.
    pub fn cancel(&mut self) {
        self.password.clear();
        self.outcome = Some(Outcome::Cancelled);
    }

    pub fn outcome(&self) -> Option<&Outcome> {
        self.outcome.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helper::{authenticate, ScriptedHelper};

    fn dialog() -> Dialog {
        Dialog::new(AuthRequest {
            action_id: "org.freedesktop.packagekit.package-install".into(),
            message: "Authentication is required to install software".into(),
            icon_name: String::new(),
            cookie: "c1".into(),
            identities: vec![Identity { uid: 1000, name: "robin".into() }, Identity { uid: 0, name: "root".into() }],
        })
    }

    fn helper() -> ScriptedHelper {
        ScriptedHelper { user: "robin".into(), accepts: "right".into() }
    }

    fn run_attempt(d: &mut Dialog) {
        let s = d.submit().expect("something to submit");
        let r = authenticate(&helper(), &s.username, &d.request.cookie, &s.password);
        d.finish_attempt(r);
    }

    #[test]
    #[serial_test::serial]
    fn typing_builds_the_password_and_shows_only_its_length() {
        let mut d = dialog();
        d.type_text("ab");
        d.type_text("c\n\u{7}");
        assert_eq!(d.typed_len(), 3);
        d.backspace();
        assert_eq!(d.typed_len(), 2);
    }

    #[test]
    #[serial_test::serial]
    fn an_empty_password_is_not_submitted() {
        let mut d = dialog();
        assert!(d.submit().is_none());
        assert!(!d.busy);
    }

    #[test]
    #[serial_test::serial]
    fn the_right_password_authenticates() {
        let mut d = dialog();
        d.type_text("right");
        run_attempt(&mut d);
        assert_eq!(d.outcome(), Some(&Outcome::Authenticated));
        assert_eq!(d.typed_len(), 0, "the password is wiped");
        assert!(d.error.is_none());
    }

    /// BL sound: a wrong password plays `dialog-error`; the right one and a cancel are silent.
    #[test]
    #[serial_test::serial]
    fn a_wrong_password_is_heard() {
        use sankasi_toolkit::sound_theme::testing::FakePlayer;
        let fp = FakePlayer::install();
        let mut d = dialog();
        d.type_text("wrong");
        d.submit().unwrap();
        d.finish_attempt(AttemptResult::Failure("Authentication failure".into()));
        assert_eq!(fp.played_n(1, std::time::Duration::from_secs(3)), ["0.70 dialog-error.wav"]);
        let mut d = dialog();
        d.type_text("right");
        d.submit().unwrap();
        d.finish_attempt(AttemptResult::Success);
        d.cancel();
        assert_eq!(fp.played().len(), 1, "success and cancel play nothing");
    }

    /// A wrong password shows an error, empties the field and keeps the dialog open for a retry.
    #[test]
    #[serial_test::serial]
    fn a_wrong_password_shows_an_error_and_allows_a_retry() {
        let mut d = dialog();
        d.type_text("wrong");
        run_attempt(&mut d);
        assert!(d.outcome().is_none(), "the dialog stays open");
        assert_eq!(d.error.as_deref(), Some("Incorrect password. Try again."));
        assert_eq!(d.typed_len(), 0);
        assert!(!d.busy);
        d.type_text("right");
        assert!(d.error.is_some(), "BL3249: the error stays while typing (until the next submission)");
        run_attempt(&mut d);
        assert!(d.error.is_none(), "and goes at the next submission");
        assert_eq!(d.outcome(), Some(&Outcome::Authenticated));
        assert_eq!(d.attempts, 2);
    }

    /// Cancel returns Cancelled and wipes what was typed.
    #[test]
    #[serial_test::serial]
    fn cancel_returns_cancelled() {
        let mut d = dialog();
        d.type_text("half typed");
        d.cancel();
        assert_eq!(d.outcome(), Some(&Outcome::Cancelled));
        assert_eq!(d.typed_len(), 0);
        assert!(d.submit().is_none(), "nothing more after cancelling");
    }

    #[test]
    #[serial_test::serial]
    fn input_is_ignored_while_an_attempt_runs() {
        let mut d = dialog();
        d.type_text("x");
        let _ = d.submit().unwrap();
        d.type_text("more");
        d.backspace();
        assert_eq!(d.typed_len(), 1);
        assert!(d.submit().is_none(), "no second submit while busy");
    }

    #[test]
    #[serial_test::serial]
    fn a_helper_problem_is_shown_as_the_error() {
        let mut d = dialog();
        d.type_text("x");
        let _ = d.submit();
        d.finish_attempt(AttemptResult::HelperError("cannot run the authentication helper".into()));
        assert!(d.error.as_deref().unwrap().contains("cannot run"));
        assert!(d.outcome().is_none());
    }

    #[test]
    #[serial_test::serial]
    fn identities_can_be_switched_and_the_submit_names_the_chosen_user() {
        let mut d = dialog();
        d.type_text("pw");
        d.next_identity();
        assert_eq!(d.submit().unwrap().username, "root");
        let mut one = Dialog::new(AuthRequest { identities: vec![Identity { uid: 1, name: "a".into() }], ..dialog().request });
        one.next_identity();
        assert_eq!(one.identity_index, 0);
    }
}

// ── BL2177: accessibility tree for the polkit authentication dialog ──

/// An alert event emitted when the dialog state changes in a way a screen
/// reader should announce (wrong password, helper error).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertEvent {
    pub message: String,
}

impl Dialog {
    /// Build the accessibility tree for this dialog state. The tree has:
    /// - A root Dialog node named by the action message.
    /// - A TextField node for the password field, labelled with the user.
    /// - Cancel and Authenticate button nodes.
    /// - An Alert node when an error is present (wrong password / helper error).
    ///
    /// Bounds are placeholder (0,0,1,1) since the dialog is headless here;
    /// the UI layer provides real geometry when publishing.
    pub fn a11y_tree(&self) -> Tree {
        let dialog_name = if self.request.message.is_empty() {
            self.request.action_id.clone()
        } else {
            self.request.message.clone()
        };
        let placeholder = Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 };

        let mut nodes = Vec::new();

        // Root: the dialog itself.
        nodes.push(Node {
            key: "dialog".into(),
            role: Role::Dialog,
            name: dialog_name.clone(),
            bounds: placeholder,
            enabled: true,
            focused: false,
            parent: None,
            selected: false,
            text: None,
            value: None,
        });

        // BL3249: the user picker, with two or more administrators.
        if self.has_picker() {
            nodes.push(Node {
                key: "user-picker".into(),
                role: Role::ComboBox,
                name: format!("Authenticate as {}", self.identity().map(|i| i.name.as_str()).unwrap_or("")),
                bounds: placeholder,
                enabled: !self.busy && self.outcome.is_none(),
                focused: self.focus_target() == FocusTarget::UserPicker && self.outcome.is_none(),
                parent: Some("dialog".into()),
                selected: false,
                text: None,
                value: None,
            });
        }

        // Password field, labelled with the authenticating user.
        let user_label = self.identity()
            .map(|id| format!("Password for {}", id.name))
            .unwrap_or_else(|| "Password".into());
        let pw_focused = self.focus_target() == FocusTarget::PasswordField && self.outcome.is_none() && !self.busy;
        nodes.push(Node {
            key: "password-field".into(),
            role: Role::TextField,
            name: user_label,
            bounds: placeholder,
            enabled: !self.busy && self.outcome.is_none(),
            focused: pw_focused,
            parent: Some("dialog".into()),
            selected: false,
            text: None, // dots only, never the typed text
            value: None,
        });

        // Cancel button.
        let cancel_focused = self.focus_target() == FocusTarget::CancelButton && self.outcome.is_none();
        nodes.push(Node {
            key: "cancel-button".into(),
            role: Role::Button,
            name: "Cancel".into(),
            bounds: placeholder,
            enabled: self.outcome.is_none(),
            focused: cancel_focused,
            parent: Some("dialog".into()),
            selected: false,
            text: None,
            value: None,
        });

        // Authenticate button.
        let auth_enabled = self.typed_len() > 0 && !self.busy && self.outcome.is_none();
        let auth_focused = self.focus_target() == FocusTarget::AuthenticateButton && self.outcome.is_none() && !self.busy;
        nodes.push(Node {
            key: "authenticate-button".into(),
            role: Role::Button,
            name: "Authenticate".into(),
            bounds: placeholder,
            enabled: auth_enabled,
            focused: auth_focused,
            parent: Some("dialog".into()),
            selected: false,
            text: None,
            value: None,
        });

        // Alert node when an error is present (wrong password / helper error).
        if let Some(err) = &self.error {
            nodes.push(Node {
                key: "alert".into(),
                role: Role::Alert,
                name: err.clone(),
                bounds: placeholder,
                enabled: true,
                focused: false,
                parent: Some("dialog".into()),
                selected: false,
                text: None,
                value: None,
            });
        }

        Tree::new("sankasi-polkit-agent", dialog_name.as_str(), nodes)
    }

    /// Pending alert events for assistive technology. Drained after reading.
    pub fn take_alerts(&mut self) -> Vec<AlertEvent> {
        std::mem::take(&mut self.alerts)
    }
}


#[cfg(test)]
mod bl2177_tests {
    use super::*;
    use sankasi_toolkit::focus::Role;

    fn request() -> AuthRequest {
        AuthRequest {
            action_id: "org.freedesktop.packagekit.package-install".into(),
            message: "Authentication is required to install software".into(),
            icon_name: String::new(),
            cookie: "c1".into(),
            identities: vec![Identity { uid: 1000, name: "robin".into() }],
        }
    }

    /// BL2177: the dialog has a Dialog role named by the action message.
    #[test]
    fn bl2177_dialog_role_named_by_action_message() {
        let d = Dialog::new(request());
        let tree = d.a11y_tree();
        let dialog_node = tree.nodes.iter().find(|n| n.role == Role::Dialog)
            .expect("BL2177: must have a Dialog node");
        assert_eq!(
            dialog_node.name,
            "Authentication is required to install software",
            "BL2177: dialog must be named by the action message"
        );
    }

    /// BL2177: the password field is labelled with the user it authenticates.
    #[test]
    fn bl2177_password_field_labelled_with_user() {
        let d = Dialog::new(request());
        let tree = d.a11y_tree();
        let field = tree.nodes.iter().find(|n| n.role == Role::TextField)
            .expect("BL2177: must have a TextField node");
        assert_eq!(
            field.name, "Password for robin",
            "BL2177: password field must be labelled with the authenticating user"
        );
    }

    /// BL2177: Cancel and Authenticate are exposed as named buttons.
    #[test]
    fn bl2177_cancel_and_authenticate_are_named_buttons() {
        let d = Dialog::new(request());
        let tree = d.a11y_tree();
        let buttons: Vec<&Node> = tree.nodes.iter()
            .filter(|n| n.role == Role::Button)
            .collect();
        assert_eq!(buttons.len(), 2, "BL2177: must have exactly 2 buttons");
        let names: Vec<&str> = buttons.iter().map(|b| b.name.as_str()).collect();
        assert!(names.contains(&"Cancel"), "BL2177: must have Cancel button");
        assert!(names.contains(&"Authenticate"), "BL2177: must have Authenticate button");
    }

    /// BL2177: a wrong password emits an alert event with the error text.
    #[test]
    #[serial_test::serial]
    fn bl2177_wrong_password_emits_alert_event() {
        // Clear any prior alerts.
        // Alerts are now per-dialog; no global drain needed.

        let mut d = Dialog::new(request());
        d.type_text("wrong");
        let _ = d.submit();
        d.finish_attempt(AttemptResult::Failure("Authentication failure".into()));

        // The dialog must have an Alert node in its tree.
        let tree = d.a11y_tree();
        let alert = tree.nodes.iter().find(|n| n.role == Role::Alert)
            .expect("BL2177: wrong password must produce an Alert node");
        assert_eq!(
            alert.name, "Incorrect password. Try again.",
            "BL2177: alert must contain the error message"
        );

        // The alert event must also be emitted for live announcement.
        let alerts = d.take_alerts();
        assert!(
            alerts.iter().any(|a| a.message.contains("Incorrect password")),
            "BL2177: wrong password must emit an alert event (got {:?})",
            alerts
        );
    }

    /// BL2177: no password text is ever exposed in the accessibility tree.
    #[test]
    fn bl2177_no_password_text_in_tree() {
        let mut d = Dialog::new(request());
        d.type_text("secretpass123");
        let tree = d.a11y_tree();

        // No node's name or text should contain the typed password.
        for node in &tree.nodes {
            assert!(
                !node.name.contains("secretpass"),
                "BL2177: node '{}' name must not contain password text",
                node.key
            );
            if let Some(t) = &node.text {
                assert!(
                    !t.text.contains("secretpass"),
                    "BL2177: node '{}' text must not contain password",
                    node.key
                );
            }
        }

        // The password field specifically must have no text content.
        let field = tree.nodes.iter().find(|n| n.role == Role::TextField)
            .expect("BL2177: must have a TextField");
        assert!(
            field.text.is_none(),
            "BL2177: password field must not expose typed text"
        );
    }

    /// BL2177 / BL3249: the alert node stays while the person types again (the error is visible until the next submission, spec 2.3.4)
    /// and disappears at the next submission.
    #[test]
    fn bl2177_alert_clears_at_the_next_submission() {
        let mut d = Dialog::new(request());
        d.type_text("wrong");
        let _ = d.submit();
        d.finish_attempt(AttemptResult::Failure("Authentication failure".into()));
        assert!(d.a11y_tree().nodes.iter().any(|n| n.role == Role::Alert),
            "alert present after failure");

        d.type_text("r");
        assert!(d.a11y_tree().nodes.iter().any(|n| n.role == Role::Alert), "BL3249: still there while typing");
        let _ = d.submit();
        assert!(
            !d.a11y_tree().nodes.iter().any(|n| n.role == Role::Alert),
            "BL2177: alert must disappear at the next submission"
        );
    }

    /// BL2177: the Authenticate button is disabled when the password is empty.
    #[test]
    fn bl2177_authenticate_disabled_when_empty() {
        let d = Dialog::new(request());
        let tree = d.a11y_tree();
        let auth = tree.nodes.iter().find(|n| n.name == "Authenticate")
            .expect("BL2177: must have Authenticate button");
        assert!(
            !auth.enabled,
            "BL2177: Authenticate must be disabled when password is empty"
        );
    }

    /// BL2177: all nodes have non-empty accessible names (no unnamed controls).
    #[test]
    fn bl2177_all_nodes_have_names() {
        let d = Dialog::new(request());
        let tree = d.a11y_tree();
        let unnamed = tree.unnamed();
        assert!(
            unnamed.is_empty(),
            "BL2177: all nodes must have accessible names (unnamed indices: {:?})",
            unnamed
        );
    }
}
