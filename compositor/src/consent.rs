//! S14: the trusted consent surface. The consent service (platform/permissions, S13) decides and records; this asks the
//! person. A question from the service's surface door takes the whole screen until it is answered, in the compositor's
//! own pixels (shell/trusted_surface.rs):
//!
//! - **Nothing can draw over it.** While a question is up the display gets a frame the compositor made once from the
//!   desktop, dimmed, with the panel on it. No client buffer reaches the display at all, whatever its layer, and a
//!   client that keeps committing changes nothing on screen.
//! - **Nothing can click it but a device.** The input path checks the question first: only events from libinput answer
//!   (`InputSeat::device_events`). The Mesh control session, the test injectors and the performance probe go through
//!   `handle_events`, which drops them while a question is up. Clients lose keyboard and pointer focus.
//! - **Nothing can read it.** The panel is drawn only on the display path. `shell::capture_screenshot`, which Mesh and
//!   the Capture app get, never has it, and no client has a protocol that reads the screen (CG11).
//! - **It cannot be imitated into a grant.** A yes is only an answer on the door, with the question's nonce, and the
//!   door is not an app's to open. A person who doubts what they see presses Ctrl+Alt+Escape, which no client ever gets:
//!   the compositor says whether a real question is waiting. The panel shows a mark of words that apps in a sandbox
//!   cannot read, so a fake one lacks it.
//!
//! A click that was meant for an app cannot answer: buttons take nothing for the first 750 ms, Allow needs the pointer to
//! have come to it after the question appeared, and Enter does nothing until a button is chosen with Tab. While the
//! session is locked a question waits unseen; the service gives up on it after its own timeout.
//!
//! The door: `/run/sankasi/consent-surface.sock`, 0660 in group `sankasi-surface`. The compositor is setgid to that group
//! (image/build-deb.sh). It sets its effective group back before any thread starts and raises it only on the door's own
//! thread, only around connect(), by the raw syscall, as glibc's wrapper would change every thread. Nothing it starts
//! inherits the group: exec resets the saved group of a program that is not setgid itself. A run with a test variable or
//! without a real display gives the group up for good, so a copy of the binary started by an app cannot use the door.
//!
//! **B10: the person is told of a refusal here too.** The service gives each refusal it has not told with its answer to
//! `next`. It goes up as the compositor's own bar over every window (`Bar::Note`, so never in a screenshot's picture or a
//! recording), when no question or other bar is up and the screen is unlocked with nobody remote; only then does the
//! door say `told`, which the service signs into its records. An app cannot draw this bar away or say it was seen.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub const SURFACE_SOCKET: &str = "/run/sankasi/consent-surface.sock";
/// How long a question's buttons take nothing after it appears.
pub const ARM: Duration = Duration::from_millis(750);
/// How long "no question is waiting" stays if nobody closes it.
const NOTICE: Duration = Duration::from_secs(10);
const RECONNECT: Duration = Duration::from_secs(5);
/// B10: how long a refusal stays on the bar, and how much of it.
const NOTICE_BAR: Duration = Duration::from_secs(8);
const NOTICE_CHARS: usize = 120;
/// How long the door waits for a new question in one request: the thread sleeps in the read, no CPU.
const LONG_POLL_MS: u64 = 20_000;
/// While a question is up: how soon the surface learns the service withdrew it.
const SHOWN_POLL: Duration = Duration::from_millis(500);

/// evdev codes
const KEY_ESC: u32 = 1;
const KEY_TAB: u32 = 15;
const KEY_ENTER: u32 = 28;
const KEY_SPACE: u32 = 57;
const KEY_KPENTER: u32 = 96;
const KEY_UP: u32 = 103;
const KEY_DOWN: u32 = 108;
const KEY_LEFT: u32 = 105;
const KEY_RIGHT: u32 = 106;
pub const BTN_LEFT: u32 = 0x110;

/// A question as the service composed it. The compositor adds no words of an app's.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub id: u64,
    pub nonce: String,
    /// who: "Notes, from Acme, wants to"
    pub who: String,
    /// what: "use your camera"
    pub what: String,
    /// how long: "for this session"
    pub how_long: String,
    pub app_id: String,
    pub signer: String,
    /// the readable form the service composed (A9); None from an older service, which draws the plain sentence
    pub card: Option<Card>,
    /// BL2840-BL2844: a first-use prompt (docs/design/permission-prompts.md): the service's model, drawn by shell/permission_dialog.rs
    pub prompt: Option<crate::shell::permission_dialog::Model>,
}

/// BL883: one row of a list the person picks from inside a question (the screen share's source: the whole screen, or one window).
/// `icon` is the app's picture as premultiplied RGBA `(width, height, pixels)`, made by the compositor, never by an app.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Choice {
    pub label: String,
    pub sub: String,
    pub icon: Option<std::sync::Arc<(u32, u32, Vec<u8>)>>,
}

/// The question as the service laid it out: a title, what it is, one plain warning, who asked, and the button labels.
/// Every piece is text from the service; the surface draws it and adds nothing of an app's.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Card {
    pub title: String,
    /// the first letter of the app's name, drawn on a tile (a package's own picture is never drawn here)
    pub glyph: String,
    pub name: String,
    pub lines: Vec<String>,
    pub warning: String,
    pub note: String,
    pub asked_by: String,
    pub allow: String,
    pub deny: String,
    /// which of the system dialog's variants this is (permission when the service says nothing)
    pub variant: crate::shell::system_dialog::Variant,
    /// label and value rows: the device, what it may do, for how long
    pub details: Vec<(String, String)>,
    /// BL883: rows to pick one from (Up and Down, or a click); the answer says which
    pub choices: Vec<Choice>,
    /// BL3077: the primary button does something that cannot be undone (Log Out): it is drawn in the `error` role, not the accent
    pub destructive: bool,
}

impl Card {
    pub fn from_json(v: &Value) -> Option<Card> {
        let s = |k: &str, max: usize| -> String {
            v[k].as_str().unwrap_or("").chars().take(max).collect()
        };
        let c = Card {
            title: s("title", 160),
            glyph: s("glyph", 1),
            name: s("name", 80),
            lines: v["lines"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|l| l.as_str())
                        .take(6)
                        .map(|l| l.chars().take(160).collect())
                        .collect()
                })
                .unwrap_or_default(),
            warning: s("warning", 240),
            note: s("note", 240),
            asked_by: s("asked_by", 160),
            allow: s("allow", 24),
            deny: s("deny", 24),
            variant: crate::shell::system_dialog::Variant::parse(
                v["variant"].as_str().unwrap_or(""),
            ),
            details: v["details"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|p| {
                            let (k, val) = (p[0].as_str()?, p[1].as_str()?);
                            Some((
                                k.chars().take(32).collect(),
                                val.chars().take(160).collect(),
                            ))
                        })
                        .take(6)
                        .collect()
                })
                .unwrap_or_default(),
            choices: vec![],
            destructive: v["destructive"].as_bool().unwrap_or(false),
        };
        // a card with no title is no card: the plain sentence is drawn instead
        (!c.title.is_empty()).then_some(c)
    }
}

impl Question {
    pub fn from_json(v: &Value) -> Option<Question> {
        let s = |k: &str| v[k].as_str().map(str::to_string);
        let q = Question {
            prompt: crate::shell::permission_dialog::Model::from_json(&v["model"]),
            id: v["id"].as_u64()?,
            nonce: s("nonce")?,
            who: s("who")?,
            what: s("what")?,
            how_long: s("how_long")?,
            app_id: s("app_id").unwrap_or_default(),
            signer: s("signer").unwrap_or_default(),
            card: Card::from_json(&v["card"]),
        };
        // who, what and how long, or no question
        (!q.who.is_empty() && !q.what.is_empty() && !q.how_long.is_empty() && !q.nonce.is_empty())
            .then_some(q)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Deny,
    Allow,
    /// closes "no question is waiting"
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub id: u64,
    pub nonce: String,
    pub allow: bool,
    /// BL883: the row picked, for a question that has rows
    pub choice: Option<usize>,
    /// BL2840-BL2844: the person's whole decision on a first-use prompt (the option, Remember, Always)
    pub detail: Option<Value>,
}

/// What the panel shows and where, in physical pixels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PanelLayout {
    pub size: (u32, u32),
    pub panel: (i32, i32, i32, i32),
    pub buttons: Vec<(Button, (i32, i32, i32, i32))>,
    /// text, x, y, pixel size, and the role it is drawn in (the colour is the active theme's, chosen at paint time)
    pub lines: Vec<(String, i32, i32, f32, crate::shell::system_dialog::Role)>,
    /// the buttons' words; empty means the surface's own Allow and Don't allow
    pub allow_label: String,
    pub deny_label: String,
    pub scale: f32,
    pub variant: crate::shell::system_dialog::Variant,
    /// the icon well
    pub icon: Option<(i32, i32, i32, i32)>,
    /// quiet divider rules (x, y, w, h)
    pub rules: Vec<(i32, i32, i32, i32)>,
    /// what a screen reader says for the whole dialog
    pub label: String,
    /// the user's font-size multiplier this was laid out for
    pub text_scale: f32,
    /// one button only, and it is the Deny one drawn as the primary (an error's OK)
    pub primary_is_deny: bool,
    /// BL3077: the primary button is destructive: the `error` role
    pub destructive: bool,
    /// BL883: the rows to pick from: where each is, and what it says
    pub choice_rects: Vec<(i32, i32, i32, i32)>,
    pub choice_items: Vec<Choice>,
}

impl PanelLayout {
    /// The row at a point, when the question has rows.
    pub fn choice_at(&self, x: f64, y: f64) -> Option<usize> {
        self.choice_rects.iter().position(|r| x >= r.0 as f64 && x < (r.0 + r.2) as f64 && y >= r.1 as f64 && y < (r.1 + r.3) as f64)
    }

    pub fn button_at(&self, x: f64, y: f64) -> Option<Button> {
        self.buttons.iter().find_map(|(b, r)| {
            (x >= r.0 as f64 && y >= r.1 as f64 && x < (r.0 + r.2) as f64 && y < (r.1 + r.3) as f64)
                .then_some(*b)
        })
    }
    /// The middle of a button, for tests and for nothing else.
    pub fn centre_of(&self, b: Button) -> Option<(f64, f64)> {
        self.buttons
            .iter()
            .find(|(x, _)| *x == b)
            .map(|(_, r)| ((r.0 + r.2 / 2) as f64, (r.1 + r.3 / 2) as f64))
    }
}

/// The surface's state: the question up, what the person has done on it.
#[derive(Debug, Default)]
pub struct ConsentSurface {
    question: Option<Question>,
    notice_until: Option<Instant>,
    shown_at: Option<Instant>,
    armed: bool,
    pub focus: Option<Button>,
    pub hover: Option<Button>,
    pub pressed: Option<Button>,
    /// the pointer has been off Allow since the question appeared
    allow_reached: bool,
    /// the last question answered here: a stale copy on its way from the door does not come back
    answered: Option<u64>,
    decisions: Vec<Decision>,
    pub layout: Option<PanelLayout>,
    /// S11: the folder picker, when the runtime asked for one (picker_door.rs)
    pub picker: Option<crate::picker_door::PickerSurface>,
    /// something on the panel changed; `taken_rev` is what the display has
    pub rev: u64,
    taken_rev: u64,
    mark: Option<String>,
    /// the theme's text-size multiplier and reduced-motion setting, set once per pass of the main loop (`step`)
    pub text_scale: f32,
    pub reduced_motion: bool,
    /// when the dialog appeared, and when it was answered (it fades out (duration from dialog.exit) before the screen is given back)
    appeared: Option<Instant>,
    closing: Option<Instant>,
    /// B10: refusals the service gave us, not shown yet
    notices: std::collections::VecDeque<(u64, String)>,
    told: Vec<u64>,
    /// Quit-confirm: window ids awaiting confirmation before close. The compositor composes a local Confirmation
    /// question (not from the permissions service) and closes the window only when the person allows it.
    pub pending_quit_confirm: Vec<crate::state::WindowId>,
    /// BL733: session actions from the top bar (lock, log out, restart, shut down, switch user) awaiting the person's
    /// answer, as (nonce, action). Nothing runs until the system dialog's primary button is chosen.
    pub pending_session_confirm: Vec<(String, SessionAction)>,
    /// BL1880: the bar asked for the dialog and wants the keyboard back when it is gone (its button that opened the popover is focused).
    pub return_focus_to_bar: bool,
    /// BL733: session actions the person confirmed, taken by the main loop.
    confirmed_sessions: Vec<SessionAction>,
    session_seq: u64,
    /// BL883: questions of the portal capture door (portal_capture_door.rs) awaiting the person's answer, as (nonce,
    /// request id), and the answers (request id, allowed) the door takes. Local, like the quit and session questions: the
    /// service never sees them.
    pub pending_capture_confirm: Vec<(String, u64)>,
    confirmed_captures: Vec<(u64, bool, Option<usize>)>,
    /// BL883: the row picked now in a question that has rows
    pub choice: usize,
    capture_seq: u64,
    /// BL2844: what Settings took back, as (app id, kind), pushed by the consent service over the trusted door; the main loop
    /// hands it to the capture door, which ends that app's running share.
    pub revoked: Vec<(String, String)>,
    /// BL2840-BL2844: the first-use prompt being asked, and what the person has done on it
    pub ui: Option<PromptUi>,
    /// the microphone prompt's input, open only while its dialog is up
    mic: Option<sankasi_permissions::mic_input::MicPreview>,
    /// "Test microphone" was pressed: the main loop opens Sound Settings
    test_microphone: bool,
    /// the window thumbnail picked for a one-window share (an index into the picker's list), for the capture door
    pub window_pick: Option<usize>,
    window_pick_id: Option<crate::state::WindowId>,
}

/// A first-use prompt on the trusted surface.
#[derive(Debug)]
pub struct PromptUi {
    pub model: crate::shell::permission_dialog::Model,
    pub state: crate::shell::permission_dialog::State,
    pub layout: Option<crate::shell::permission_dialog::Layout>,
    /// a one-window share's picker: the windows listed, by id, in the order of `model.windows`
    pub window_ids: Vec<crate::state::WindowId>,
}

/// BL733: what the top bar can ask the system dialog to confirm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionAction {
    Lock,
    LogOut,
    Restart,
    PowerOff,
    SwitchUser,
    /// Settings' Power pane: suspend to RAM (logind), confirmed on the same dialog.
    Suspend,
}

impl SessionAction {
    /// The launch-socket word: `confirm-session <word>`.
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "lock" => Self::Lock,
            "log-out" => Self::LogOut,
            "restart" => Self::Restart,
            "power-off" => Self::PowerOff,
            "switch-user" => Self::SwitchUser,
            "suspend" => Self::Suspend,
            _ => return None,
        })
    }
    pub fn word(self) -> &'static str {
        match self {
            Self::Lock => "lock",
            Self::LogOut => "log-out",
            Self::Restart => "restart",
            Self::PowerOff => "power-off",
            Self::SwitchUser => "switch-user",
            Self::Suspend => "suspend",
        }
    }
    /// (title, one line, primary button, variant)
    fn words(self) -> (&'static str, &'static str, &'static str, crate::shell::system_dialog::Variant) {
        use crate::shell::system_dialog::Variant::{Confirmation, Warning};
        match self {
            Self::Lock => ("Lock Screen?", "You will need your password to come back.", "Lock", Confirmation),
            Self::SwitchUser => ("Switch User?", "Your session stays signed in.", "Switch User", Confirmation),
            Self::LogOut => ("Log Out?", "Open apps are closed. Unsaved work may be lost.", "Log Out", Warning),
            Self::Restart => ("Restart?", "Open apps are closed. Unsaved work may be lost.", "Restart", Warning),
            Self::PowerOff => ("Shut Down?", "Open apps are closed. Unsaved work may be lost.", "Shut Down", Warning),
            Self::Suspend => ("Suspend?", "The screen locks and the computer sleeps.", "Suspend", Confirmation),
        }
    }
}

impl ConsentSurface {
    /// Compose a local quit-confirm question for a window close. The question uses the Confirmation variant so the
    /// system dialog draws it with the confirmation icon and button layout. Returns the question id so the caller
    /// can match the answer back to the window.
    pub fn ask_quit_confirm(&mut self, wid: crate::state::WindowId, title: &str) -> u64 {
        // Reuse an existing pending question's id space: start at 1_000_000 to avoid colliding with service ids.
        let id = 1_000_000 + self.pending_quit_confirm.len() as u64;
        let q = Question {
            prompt: None,
            id,
            nonce: format!("quit-{wid:?}"),
            who: String::new(),
            what: format!(
                "Quit {}?",
                if title.is_empty() {
                    "this window"
                } else {
                    title
                }
            ),
            how_long: String::new(),
            app_id: String::new(),
            signer: String::new(),
            card: Some(Card {
                title: if title.is_empty() {
                    "Quit?".into()
                } else {
                    format!("Quit {title}?")
                },
                glyph: String::new(),
                name: String::new(),
                lines: vec!["Unsaved work may be lost.".into()],
                warning: String::new(),
                note: String::new(),
                asked_by: String::new(),
                allow: "Quit".into(),
                deny: "Cancel".into(),
                variant: crate::shell::system_dialog::Variant::Confirmation,
                details: vec![],
                choices: vec![],
                destructive: false,
            }),
        };
        self.pending_quit_confirm.push(wid);
        self.ask(q);
        id
    }

    /// BL733: ask the person to confirm a session action the top bar chose. The question is the system dialog (one
    /// component, theme roles only); the action runs only when its primary button is chosen (`take_confirmed_sessions`).
    pub fn ask_session_confirm(&mut self, action: SessionAction) -> u64 {
        self.ask_session_confirm_with(action, "", &[])
    }

    /// BL3077: [`ask_session_confirm`] with what the question can say about this session: for Log Out the name of the account ("Log out of
    /// 'ada'? Unsaved work will be lost.") and the apps that hold unsaved work, listed under it; the Log Out button is the destructive one.
    pub fn ask_session_confirm_with(&mut self, action: SessionAction, user: &str, unsaved_apps: &[String]) -> u64 {
        self.session_seq += 1;
        let id = 2_000_000 + self.session_seq;
        let nonce = format!("session-{}-{}", action.word(), self.session_seq);
        let (title, line, allow, variant) = action.words();
        let mut lines = vec![line.to_string()];
        let destructive = action == SessionAction::LogOut;
        if destructive {
            if !user.is_empty() {
                lines = vec![format!("Log out of '{user}'? Unsaved work will be lost.")];
            }
            if !unsaved_apps.is_empty() {
                const SHOWN: usize = 5;
                lines.push(if unsaved_apps.len() == 1 { "1 app has unsaved work:".to_string() } else { format!("{} apps have unsaved work:", unsaved_apps.len()) });
                lines.extend(unsaved_apps.iter().take(SHOWN).cloned());
                if unsaved_apps.len() > SHOWN {
                    lines.push(format!("and {} more", unsaved_apps.len() - SHOWN));
                }
            }
        }
        let q = Question {
            prompt: None,
            id,
            nonce: nonce.clone(),
            who: String::new(),
            what: title.to_string(),
            how_long: String::new(),
            app_id: String::new(),
            signer: String::new(),
            card: Some(Card {
                title: title.to_string(),
                lines,
                allow: allow.to_string(),
                deny: "Cancel".into(),
                variant,
                destructive,
                ..Default::default()
            }),
        };
        self.pending_session_confirm.push((nonce, action));
        self.ask(q);
        id
    }

    /// BL883: ask whether an app may do something the portal brought (take a screenshot, or the frontend's own access
    /// question). The card is the system dialog's permission variant; the app's id is the frontend's, and the words are the
    /// compositor's. `request` comes back with the answer from `take_capture_answers`.
    pub fn ask_capture_confirm(&mut self, request: u64, app: &str, title: &str, line: &str, warning: &str) -> u64 {
        self.ask_capture_pick(request, app, title, line, warning, vec![])
    }

    /// BL883: the same question with rows to pick one from (the screen share's source). The answer carries the row.
    pub fn ask_capture_pick(&mut self, request: u64, app: &str, title: &str, line: &str, warning: &str, choices: Vec<Choice>) -> u64 {
        self.capture_seq += 1;
        let id = 3_000_000 + self.capture_seq;
        let nonce = format!("capture-{}-{}", request, self.capture_seq);
        let name: String = if app.is_empty() { "An app".into() } else { app.chars().take(80).collect() };
        let q = Question {
            prompt: None,
            id,
            nonce: nonce.clone(),
            who: name.clone(),
            what: title.to_string(),
            how_long: "once".into(),
            app_id: app.to_string(),
            signer: String::new(),
            card: Some(Card {
                title: title.chars().take(160).collect(),
                glyph: name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
                name,
                lines: if line.is_empty() { vec![] } else { vec![line.chars().take(160).collect()] },
                warning: warning.chars().take(240).collect(),
                allow: if choices.is_empty() { "Allow".into() } else { "Share".into() },
                deny: "Deny".into(),
                choices,
                ..Default::default()
            }),
        };
        self.pending_capture_confirm.push((nonce, request));
        self.ask(q);
        id
    }

    /// Test-only: the panel changed.
    #[cfg(test)]
    pub fn touch_for_test(&mut self) {
        self.touch();
    }

    /// The rows of the question that is up (0 when it has none).
    pub fn choice_count(&self) -> usize {
        self.question.as_ref().and_then(|q| q.card.as_ref()).map(|c| c.choices.len()).unwrap_or(0)
    }

    /// BL883 tests: the person's press on this question's button, as the decision the surface would record.
    #[cfg(test)]
    pub fn inject_decision_for_test(&mut self, id: u64, nonce: &str, allow: bool) {
        let choice = self.question.as_ref().and_then(|q| q.card.as_ref()).filter(|c| !c.choices.is_empty()).map(|_| self.choice);
        self.decisions.push(Decision { id, nonce: nonce.to_string(), allow, choice, detail: None });
    }

    /// BL883: the answers (request, allowed, the row picked) the person gave to the portal's questions since the last call.
    /// BL2844: the revocations the service pushed since the last call.
    pub fn take_revocations(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.revoked)
    }

    pub fn take_capture_answers(&mut self) -> Vec<(u64, bool, Option<usize>)> {
        std::mem::take(&mut self.confirmed_captures)
    }

    /// BL733: the session actions the person confirmed since the last call.
    pub fn take_confirmed_sessions(&mut self) -> Vec<SessionAction> {
        std::mem::take(&mut self.confirmed_sessions)
    }

    /// Take the window ids whose quit-confirm was allowed. Called by the main loop after `take_decisions` to close
    /// the confirmed windows. Denied or unanswered questions leave their window ids in `pending_quit_confirm` until
    /// withdrawn.
    pub fn take_confirmed_quits(&mut self) -> Vec<crate::state::WindowId> {
        let decisions = self.take_decisions();
        let mut confirmed = vec![];
        for d in decisions {
            if d.id >= 3_000_000 {
                // BL883: the portal's question (a capture or the frontend's access question): allowed or not, the door is told
                if let Some(i) = self.pending_capture_confirm.iter().position(|(n, _)| *n == d.nonce) {
                    let (_, request) = self.pending_capture_confirm.remove(i);
                    self.confirmed_captures.push((request, d.allow, d.choice));
                }
                continue;
            }
            if d.id >= 2_000_000 {
                // BL733: a session action's answer. Denied (or Escape) drops it; nothing runs.
                if let Some(i) = self.pending_session_confirm.iter().position(|(n, _)| *n == d.nonce) {
                    let (_, action) = self.pending_session_confirm.remove(i);
                    if d.allow {
                        self.confirmed_sessions.push(action);
                    }
                }
                continue;
            }
            if d.allow && d.id >= 1_000_000 {
                // Match back to the pending window id by the nonce pattern quit-WindowId(n)
                if let Some(idx) = self
                    .pending_quit_confirm
                    .iter()
                    .position(|w| format!("quit-{w:?}") == d.nonce)
                {
                    confirmed.push(self.pending_quit_confirm.remove(idx));
                }
            }
        }
        confirmed
    }

    /// B10: refusals from the door. One already waiting is not queued twice, should the door offer it again.
    pub fn notify(&mut self, list: Vec<(u64, String)>) {
        for n in list {
            if !self.notices.iter().any(|x| x.0 == n.0) {
                self.notices.push_back(n);
            }
        }
    }

    /// B10: the next refusal to show. Once taken it counts as shown.
    fn next_notice(&mut self) -> Option<String> {
        let (record, text) = self.notices.pop_front()?;
        self.told.push(record);
        Some(text)
    }

    pub fn notices_waiting(&self) -> usize {
        self.notices.len()
    }

    pub fn question(&self) -> Option<&Question> {
        self.question.as_ref()
    }
    pub fn notice(&self) -> bool {
        self.notice_until.is_some()
    }
    /// The screen and the input are the surface's. A locked session keeps its lock screen, and a question waits.
    pub fn holds(&self, lock: crate::state::SessionLockState) -> bool {
        lock == crate::state::SessionLockState::Unlocked
            && (self.question.is_some()
                || self.notice_until.is_some()
                || self.picker.is_some()
                || self.closing.is_some())
    }

    /// The dialog is fading out after an answer: the screen is the surface's for the exit duration more, no more questions.
    pub fn closing(&self) -> bool {
        self.closing.is_some()
    }

    /// The dialog's pose now (MO6, MO28): alpha, lift, scale and backdrop dim from the platform motion registry's
    /// `dialog.enter` / `dialog.exit` events. Reduced motion gives the end state at once.
    pub fn pose(&self, now: Instant) -> crate::shell::system_dialog::DialogPose {
        use crate::shell::system_dialog::DialogPose;
        let since = |t: Instant| now.saturating_duration_since(t).as_millis() as u64;
        match (self.closing, self.appeared) {
            (Some(t), _) => DialogPose::at(since(t), true, self.reduced_motion),
            (None, Some(t)) => DialogPose::at(since(t), false, self.reduced_motion),
            (None, None) => DialogPose {
                alpha: 1.0,
                lift_px: 0.0,
                scale: 1.0,
                dim_alpha: 0.0,
            },
        }
    }

    /// Backwards-compatible alpha accessor (callers that only need opacity). Prefer [`pose`] for new code.
    pub fn alpha(&self, now: Instant) -> f32 {
        self.pose(now).alpha
    }

    /// Start the fade out of the dialog that is on screen (nothing when it has not been laid out, or with reduced motion).
    fn start_closing(&mut self) {
        if self.layout.is_some()
            && !self.reduced_motion
            && self.picker.is_none()
            && self.closing.is_none()
        {
            self.closing = Some(Instant::now());
        }
    }

    /// S11: the wheel, while the folder picker is up (a notch is one row).
    pub fn scroll(&mut self, notches: f64) {
        if let Some(p) = self.picker.as_mut() {
            let rows = if notches > 0.0 {
                1
            } else if notches < 0.0 {
                -1
            } else {
                0
            };
            if p.scroll(rows) {
                self.touch();
            }
        }
    }

    /// S11: a folder picker comes up (one at a time; the door only offers one when no question is up).
    pub fn picker_ask(&mut self, p: crate::picker_door::PickerSurface) {
        tracing::info!(id = p.id, "S11: the folder picker is up");
        self.picker = Some(p);
        self.touch();
    }

    /// S11: what the person did with the picker, once, and the picker is gone.
    pub fn take_picker_outcome(&mut self) -> Option<(u64, crate::shell::folder_picker::Press)> {
        let done = self
            .picker
            .as_mut()
            .and_then(|p| p.take_outcome().map(|o| (p.id, o)));
        if done.is_some() {
            self.picker = None;
            self.touch();
        }
        done
    }

    /// Where the panel is on the display, for whichever is up.
    pub fn panel_rect(&self) -> Option<(i32, i32, i32, i32)> {
        match &self.picker {
            Some(p) => p.layout.as_ref().map(|l| l.panel),
            None => self.layout.as_ref().map(|l| l.panel),
        }
    }
    pub fn armed(&self) -> bool {
        self.armed
    }

    /// Test-only: clear all consent state (question, closing, notice, picker, armed) so that
    /// `holds()` returns false and non-device events route to windows again. Production code
    /// must never bypass the exit animation or decision flow this way.
    #[cfg(test)]
    pub fn reset_for_test(&mut self) {
        self.question = None;
        self.closing = None;
        self.notice_until = None;
        self.picker = None;
        self.armed = false;
        self.layout = None;
    }

    fn touch(&mut self) {
        self.rev += 1;
    }

    /// A question from the door. The same one again changes nothing, so polling does not re-arm it.
    pub fn ask(&mut self, q: Question) {
        if self.answered == Some(q.id) || self.question.as_ref().is_some_and(|c| c.id == q.id) {
            return;
        }
        self.notice_until = None;
        // the id only: the words go on the screen, not in a log
        tracing::info!(id = q.id, "S14: a question is up");
        self.ui = q.prompt.clone().map(|m| PromptUi { state: crate::shell::permission_dialog::State::new(&m), model: m, layout: None, window_ids: vec![] });
        self.mic = None;
        self.window_pick = None;
        if self.ui.as_ref().is_some_and(|u| u.model.meter) && !test_run() {
            let mut m = sankasi_permissions::mic_input::MicPreview::new(sankasi_permissions::mic_input::MicInput::start_default);
            m.show();
            self.mic = Some(m);
        }
        self.question = Some(q);
        self.shown_at = None;
        self.armed = false;
        self.focus = None;
        self.hover = None;
        self.pressed = None;
        self.allow_reached = false;
        self.choice = 0;
        self.layout = None;
        self.closing = None;
        self.appeared = Some(Instant::now());
        self.touch();
    }

    /// The service has no such question any more (timed out, or the door was lost).
    pub fn withdraw(&mut self) {
        if self.question.take().is_some() {
            self.ui = None;
            self.mic = None;
            self.start_closing();
            if self.closing.is_none() {
                self.layout = None;
            }
            self.touch();
        }
    }

    /// The door was lost: ids start again with the service.
    pub fn door_lost(&mut self) {
        self.answered = None;
        // the service gives what was not told again, to the next connection
        self.notices.clear();
        self.withdraw();
    }

    /// The person's own check: is anything really asking?
    pub fn attention(&mut self, now: Instant) {
        if self.question.is_none() {
            self.notice_until = Some(now + NOTICE);
            self.appeared = Some(Instant::now());
            self.closing = None;
            self.shown_at = Some(now);
            self.armed = true;
            self.pressed = None;
            self.hover = None;
            self.focus = None;
            self.layout = None;
            self.touch();
        }
    }

    /// Time passing, once per pass of the main loop while something is up. The clock of a question starts when it is
    /// really on the screen, so one that waited behind the lock screen is armed afresh.
    pub fn tick(&mut self, lock: crate::state::SessionLockState, now: Instant) {
        if let Some(t) = self.closing {
            let exit_dur =
                crate::shell::system_dialog::DialogPose::duration_ms(true, self.reduced_motion);
            if now.saturating_duration_since(t).as_millis() as f64 >= exit_dur {
                self.closing = None;
                self.layout = None;
                self.touch();
            }
        }
        if let Some(t) = self.notice_until {
            if now >= t {
                self.notice_until = None;
                self.layout = None;
                self.touch();
            }
        }
        if let (Some(u), Some(m)) = (self.ui.as_mut(), self.mic.as_ref()) {
            // BL2841: the level follows the sound (the recorder reports every 50 ms)
            let level = m.level().unwrap_or(0.0);
            if (level - u.state.meter).abs() > 0.01 {
                u.state.meter = level;
                self.rev += 1;
            }
        }
        if self.question.is_none() {
            return;
        }
        if lock != crate::state::SessionLockState::Unlocked {
            self.shown_at = None;
            self.armed = false;
            self.pressed = None;
            return;
        }
        let at = *self.shown_at.get_or_insert(now);
        if !self.armed && now.duration_since(at) >= ARM {
            self.armed = true;
            self.touch();
        }
    }

    fn set_hover(&mut self, b: Option<Button>) {
        if b != Some(Button::Allow) {
            self.allow_reached = true;
        }
        if self.hover != b {
            self.hover = b;
            self.touch();
        }
    }

    /// Whether Allow is on the panel at all: it is not unless every word of the question fitted.
    fn allow_offered(&self) -> bool {
        self.layout
            .as_ref()
            .is_some_and(|l| l.buttons.iter().any(|(b, _)| *b == Button::Allow))
    }

    /// Whether the Allow button would take a click now.
    pub fn allow_live(&self) -> bool {
        self.armed && self.allow_reached && self.allow_offered() && self.ui.as_ref().is_none_or(|u| u.state.allow_ready(&u.model))
    }

    /// BL2844: the window the person picked for a one-window share, once.
    pub fn take_window_pick_id(&mut self) -> Option<crate::state::WindowId> {
        self.window_pick_id.take()
    }

    /// BL2841: "Test microphone" was pressed since the last call.
    pub fn take_test_microphone(&mut self) -> bool {
        std::mem::take(&mut self.test_microphone)
    }

    /// A press or key moved something that changes the dialog's size (the window picker): lay it out again.
    fn relayout(&mut self) {
        if let Some(u) = self.ui.as_mut() {
            u.layout = None;
        }
        self.layout = None;
    }

    /// The pointer moved, in physical pixels (from a device: `InputSeat::device_events`).
    pub fn pointer_moved(&mut self, x: f64, y: f64) {
        if let Some(p) = self.picker.as_mut() {
            if p.pointer_moved(x, y) {
                self.touch();
            }
            return;
        }
        let b = self.layout.as_ref().and_then(|l| l.button_at(x, y));
        self.set_hover(b);
        if let Some(u) = self.ui.as_mut() {
            if let Some(l) = u.layout.as_ref() {
                if u.state.pointer_move(l, &u.model, x, y) {
                    self.rev += 1;
                }
            }
        }
    }

    /// The pointer moved from `from` (physical pixels, where it was before; None when unknown) to `(x, y)`. A move that
    /// lands on Allow from somewhere that was not Allow is the pointer coming to it, however far it jumped: an
    /// absolute device (a tablet, a touch screen, the click tool's virtual mouse) puts the pointer on a point at once,
    /// with nothing in between to see it leave another button. A pointer that was already on Allow still has to leave
    /// and come back.
    pub fn pointer_moved_from(&mut self, from: Option<(f64, f64)>, x: f64, y: f64) {
        let before =
            from.and_then(|(fx, fy)| self.layout.as_ref().and_then(|l| l.button_at(fx, fy)));
        let now = self.layout.as_ref().and_then(|l| l.button_at(x, y));
        if now == Some(Button::Allow) && from.is_some() && before != Some(Button::Allow) {
            self.allow_reached = true;
        }
        self.pointer_moved(x, y);
    }

    /// A pointer button, in physical pixels (from a device). Press and release on the same button answer.
    pub fn button(&mut self, button: u32, pressed: bool, x: f64, y: f64) {
        if button != BTN_LEFT {
            return;
        }
        if let Some(p) = self.picker.as_mut() {
            if p.button(pressed, x, y, Instant::now()) {
                self.touch();
            }
            return;
        }
        if self.closing.is_some() {
            return;
        }
        if pressed && self.armed {
            if let Some(u) = self.ui.as_mut() {
                if let Some(l) = u.layout.as_ref() {
                    use crate::shell::permission_dialog::{hit, Focus, Outcome};
                    if let Some(f) = hit(l, &u.model, x, y).filter(|f| !matches!(f, Focus::Allow | Focus::Deny)) {
                        let _ = f;
                        let was = u.state.picker_visible(&u.model);
                        let out = u.state.click(l, &u.model, x, y);
                        let now = u.state.picker_visible(&u.model);
                        if out == Outcome::TestMicrophone {
                            self.test_microphone = true;
                        }
                        if was != now {
                            self.relayout();
                        }
                        self.touch();
                        return;
                    }
                }
            }
            if let Some(i) = self.layout.as_ref().and_then(|l| l.choice_at(x, y)) {
                self.choice = i;
                self.touch();
                return;
            }
        }
        let at = self.layout.as_ref().and_then(|l| l.button_at(x, y));
        if pressed {
            self.pressed = at.filter(|b| match b {
                Button::Allow => self.allow_live(),
                _ => self.armed,
            });
            if at.is_some() && self.pressed.is_none() {
                // no words of the question: only why the press was not taken
                tracing::info!(
                    armed = self.armed,
                    allow_reached = self.allow_reached,
                    allow_offered = self.allow_offered(),
                    "S14: a press on a button was not taken (not armed yet, or the pointer was on Allow already)"
                );
            }
            self.touch();
        } else if let Some(p) = self.pressed.take() {
            self.touch();
            if at == Some(p) {
                self.activate(p);
            }
        }
    }

    /// A key (from a device). Escape says no once armed; Enter and Space act only on a button chosen with Tab or the
    /// arrows, so someone typing in an app when the question appears answers nothing.
    pub fn key(&mut self, code: u32, pressed: bool) {
        if !pressed {
            return;
        }
        if let Some(p) = self.picker.as_mut() {
            if p.key(code, pressed) {
                self.touch();
            }
            return;
        }
        if self.closing.is_some() {
            return;
        }
        if self.notice_until.is_some() {
            self.notice_until = None;
            self.layout = None;
            self.touch();
            return;
        }
        if !self.armed {
            return;
        }
        if code != KEY_ESC {
            if let Some(u) = self.ui.as_mut() {
                use crate::shell::permission_dialog::Outcome;
                let Some(l) = u.layout.as_ref() else { return };
                let was = u.state.picker_visible(&u.model);
                let ready = u.state.allow_ready(&u.model);
                let out = u.state.key(l, &u.model, code, false);
                let now = u.state.picker_visible(&u.model);
                match out {
                    Outcome::Allow if ready => self.activate(Button::Allow),
                    Outcome::Allow | Outcome::None => {}
                    Outcome::Deny => self.activate(Button::Deny),
                    Outcome::TestMicrophone => self.test_microphone = true,
                    Outcome::Redraw => {}
                }
                if was != now {
                    self.relayout();
                }
                self.touch();
                return;
            }
        }
        match code {
            KEY_ESC => self.activate(Button::Deny),
            KEY_UP | KEY_DOWN if self.choice_count() > 0 => {
                let n = self.choice_count();
                self.choice = if code == KEY_UP { (self.choice + n - 1) % n } else { (self.choice + 1) % n };
                self.touch();
            }
            KEY_TAB | KEY_LEFT | KEY_RIGHT => {
                let offered = self.allow_offered();
                self.focus = match self.focus {
                    Some(Button::Deny) if offered => Some(Button::Allow),
                    Some(Button::Allow) => Some(Button::Deny),
                    Some(x) => Some(x),
                    None => Some(Button::Deny),
                };
                self.touch();
            }
            KEY_ENTER | KEY_KPENTER | KEY_SPACE => {
                if let Some(b) = self.focus {
                    self.activate(b);
                }
            }
            _ => {}
        }
    }

    fn activate(&mut self, b: Button) {
        match b {
            Button::Close => {
                self.notice_until = None;
                self.start_closing();
                if self.closing.is_none() {
                    self.layout = None;
                }
            }
            Button::Allow | Button::Deny => {
                self.start_closing();
                if let Some(q) = self.question.take() {
                    self.answered = Some(q.id);
                    let choice = q.card.as_ref().filter(|c| !c.choices.is_empty()).map(|_| self.choice);
                    let detail = self.ui.as_ref().map(|u| u.state.decision(&u.model, b == Button::Allow));
                    if let Some(u) = self.ui.as_ref() {
                        self.window_pick = u.state.picked_window.filter(|_| b == Button::Allow);
                        self.window_pick_id = self.window_pick.and_then(|i| u.window_ids.get(i).copied());
                    }
                    self.decisions.push(Decision {
                        id: q.id,
                        nonce: q.nonce,
                        allow: b == Button::Allow && detail.as_ref().is_none_or(|d| d["allow"] == json!(true)),
                        choice,
                        detail,
                    });
                    self.ui = None;
                    self.mic = None;
                }
                if self.closing.is_none() {
                    self.layout = None;
                }
            }
        }
        self.touch();
    }

    pub fn take_decisions(&mut self) -> Vec<Decision> {
        std::mem::take(&mut self.decisions)
    }

    /// BL4353: the answers that belong to the consent SERVICE (its own question ids, below 1_000_000). The compositor's local questions (a window's
    /// quit-confirm 1_000_000.., a session action 2_000_000.., a capture 3_000_000..) stay for `take_confirmed_quits` / `take_confirmed_sessions`.
    /// The door used to take every decision and send it to the service, so a confirmed Shut Down, Restart or Log Out never reached the main loop.
    pub fn take_service_decisions(&mut self) -> Vec<Decision> {
        let (service, local): (Vec<Decision>, Vec<Decision>) = std::mem::take(&mut self.decisions).into_iter().partition(|d| d.id < 1_000_000);
        self.decisions = local;
        service
    }

    /// The panel changed since the display last took it.
    pub fn take_redraw(&mut self) -> bool {
        let changed = self.rev != self.taken_rev;
        self.taken_rev = self.rev;
        changed || self.animating(Instant::now())
    }

    /// The dialog is fading in or out: the display wants a frame every pass until it is done (MO6, MO28).
    pub fn animating(&self, now: Instant) -> bool {
        // the microphone prompt's meter moves with the sound, motion setting or not
        if self.mic.as_ref().is_some_and(|m| m.listening()) {
            return true;
        }
        if self.reduced_motion {
            return false;
        }
        let enter_dur = crate::shell::system_dialog::DialogPose::duration_ms(false, false);
        self.closing.is_some()
            || self.appeared.is_some_and(|t| {
                now.saturating_duration_since(t).as_millis() as f64 <= enter_dur + 40.0
            })
    }

    pub fn mark(&mut self) -> &str {
        self.mark.get_or_insert_with(load_mark)
    }
}

const MARK_WORDS: [&str; 64] = [
    "amber", "anchor", "aspen", "basil", "birch", "brook", "cedar", "cinder", "clover", "comet",
    "copper", "coral", "crane", "dawn", "delta", "ember", "falcon", "fern", "fjord", "flint",
    "garnet", "ginger", "glacier", "harbor", "hazel", "heron", "indigo", "iris", "ivory", "jasper",
    "juniper", "kestrel", "lagoon", "lantern", "linden", "lotus", "maple", "meadow", "mica",
    "monsoon", "moss", "nectar", "oak", "onyx", "orchid", "otter", "pebble", "pine", "plume",
    "quartz", "quill", "raven", "reed", "river", "saffron", "sage", "slate", "sparrow", "tamarind",
    "teal", "thistle", "tundra", "willow", "zephyr",
];

/// The words for random bytes.
pub fn mark_from(bytes: [u8; 3]) -> String {
    bytes
        .iter()
        .map(|b| MARK_WORDS[*b as usize % MARK_WORDS.len()])
        .collect::<Vec<_>>()
        .join(" ")
}

fn mark_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".local/state")))?;
    Some(base.join("sankasi/consent-mark"))
}

/// The person's mark: three words chosen once on this device, in a file of their own (0600) that the sandbox (S8) does
/// not let an app read. It is shown on every question. An unsandboxed program of the same user can read it, as it can
/// read everything else of theirs; that program is not what this boundary is about.
fn load_mark() -> String {
    let Some(path) = mark_path() else {
        return String::new();
    };
    if let Ok(s) = std::fs::read_to_string(&path) {
        let s = s.trim();
        if !s.is_empty() {
            return s.to_string();
        }
    }
    let mut b = [0u8; 3];
    let got = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b));
    if got.is_err() {
        return String::new();
    }
    let words = mark_from(b);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let written = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)
        .and_then(|mut f| f.write_all(words.as_bytes()));
    if let Err(e) = written {
        tracing::warn!(error = %e, "S14: the mark could not be kept; a new one next time");
    }
    words
}

/// The door's group, while this process may still use it.
static SURFACE_GID: AtomicU32 = AtomicU32::new(u32::MAX);

/// BL2844: a screen-capture prompt that can share one window lists the windows the person may pick (the compositor's own list:
/// no app supplies it), by id, in the order the picker shows them.
fn fill_window_picker(state: &mut crate::state::CompositorState) {
    use crate::shell::permission_dialog::{window_thumb, Kind, WindowThumb, THUMB_H, THUMB_W};
    let wants = state.consent.ui.as_ref().is_some_and(|u| u.model.kind == Kind::Screen && u.window_ids.is_empty() && u.model.windows.is_empty());
    if !wants {
        return;
    }
    // each tile is THUMB_W x THUMB_H logical pixels: its picture is made at the output's scale, from the window's own snapshot
    let (w, _) = state.output.physical_size;
    let (lw, _) = state.output.logical_size();
    let s = (w as f32 / lw.max(1) as f32).max(0.1);
    let (tw, th) = ((THUMB_W as f32 * s).round() as u32, (THUMB_H as f32 * s).round() as u32);
    let mut ids = vec![];
    let mut thumbs = vec![];
    for id in crate::windows::stacking_order(state).into_iter().rev() {
        let Some(ws) = state.windows.get(&id) else { continue };
        if ws.minimized || ws.desktop_plane || !ws.chrome || ws.client_pixels.is_none() {
            continue;
        }
        // as for a screencast: a protected or secure-input window is not offered, and shows no picture
        if state.capture_guard.check_with(ws.id.0, crate::or10::CaptureRequester::Screencast, crate::or10::should_exclude_from_capture(ws.protection, false)).is_err() {
            continue;
        }
        let title: String = if ws.title.is_empty() { ws.app_id.clone() } else { ws.title.chars().take(80).collect() };
        let picture = crate::state::window_pixels(ws).and_then(|cb| window_thumb(&cb.pixels, cb.width, cb.height, tw, th));
        ids.push(id);
        thumbs.push(WindowThumb { title, picture });
    }
    if let Some(u) = state.consent.ui.as_mut() {
        u.model.windows = thumbs;
        u.window_ids = ids;
        u.layout = None;
    }
    state.consent.layout = None;
}

/// A run for tests, as the rest of the compositor marks them.
fn test_run() -> bool {
    [
        "SANKASI_TEST_OUTPUT",
        "SANKASI_TEST_KEYS",
        "SANKASI_CONSENT_SOCKET",
    ]
    .iter()
    .any(|k| sankasi_env::var_os(k).is_some())
}

/// First thing in main, before any thread: a setgid start sets its group back at once and keeps it only as the saved
/// group. A test run gives it up altogether.
pub fn settle_group() {
    // SAFETY: plain credential calls, one thread so far
    unsafe {
        let (real, eff) = (libc::getgid(), libc::getegid());
        if real == eff {
            return;
        }
        if test_run() {
            libc::setresgid(real, real, real);
        } else {
            SURFACE_GID.store(eff, Ordering::SeqCst);
            libc::setresgid(u32::MAX, real, u32::MAX);
        }
    }
}

/// No door in this run: the group goes for good.
pub fn forget_group() {
    if SURFACE_GID.swap(u32::MAX, Ordering::SeqCst) != u32::MAX {
        // SAFETY: glibc applies this to every thread
        unsafe {
            let real = libc::getgid();
            libc::setresgid(real, real, real);
        }
    }
}

/// connect(2) with the door's group, on this thread alone.
fn connect_door(path: &std::path::Path) -> std::io::Result<UnixStream> {
    let gid = SURFACE_GID.load(Ordering::SeqCst);
    if gid == u32::MAX {
        return UnixStream::connect(path);
    }
    // SAFETY: the raw syscall changes this thread's credentials only (see the module's header)
    unsafe {
        if libc::syscall(libc::SYS_setresgid, u32::MAX, gid, u32::MAX) != 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    let r = UnixStream::connect(path);
    // SAFETY: back to the real group, on this thread; the saved group stays for a reconnect
    let back = unsafe { libc::syscall(libc::SYS_setresgid, u32::MAX, libc::getgid(), u32::MAX) };
    if back != 0 {
        // never go on holding the group
        std::process::abort();
    }
    r
}

/// One pass of the main loop: the door's news, time, and where the panel goes. Costs a channel check when idle.
pub fn step(state: &mut crate::state::CompositorState, door: Option<&mut Door>, now: Instant) {
    if let Some(d) = door {
        d.poll(&mut state.consent);
    }
    let lock = state.session_lock_state;
    state.consent.reduced_motion = state.active_theme.motion.reduce_motion;
    state.consent.text_scale = crate::shell::system_dialog::text_scale(&state.active_theme);
    state.consent.tick(lock, now);
    fill_window_picker(state);
    if state.consent.question().is_some() || state.consent.notice() {
        crate::shell::trusted_surface::ensure_layout(&mut state.consent, &state.output);
    } else if state.capture.bar.is_none()
        && crate::capture::blocked(state).is_none()
        // B10: a locked screen holds a refusal back (it names the app and what it tried; the lock screen shows none of that).
        // `capture::blocked` stopped checking the lock with BL219 (Print may capture the lock screen), which let the notice
        // through onto the lock screen and failed this rule's test (parked with the SB7 tests, un-parked now).
        && lock == crate::state::SessionLockState::Unlocked
    {
        if let Some(text) = state.consent.next_notice() {
            state.capture.bar = Some(crate::capture::Bar::Note {
                text: bar_line(&text),
                until: Some(now + NOTICE_BAR),
            });
            state.wayland_dirty = true;
        }
    }
}

/// While a question or the folder picker holds the screen, no client has the keyboard; when it lets go, the window the
/// person was in has the keyboard and the desktop's focus again (the bar's app name and menus follow `focused_window`).
/// Once per pass of the main loop, after the input.
pub fn keep_focus(
    state: &mut crate::state::CompositorState,
    sock: &mut crate::wayland_socket::WaylandSocket,
    held: &mut Held,
) {
    // a locked session takes the keyboard from every client too (the lock prompt has it), and gives it back on unlock
    if state.consent.holds(state.session_lock_state) || crate::session::idle_lock::is_locked(state)
    {
        if !held.up {
            held.up = true;
            held.window = state.focused_window; // where the person was when it came up
        }
        sock.blur_for_consent();
    } else if std::mem::take(&mut held.up) {
        if state.focused_window.is_none() {
            state.focused_window = held.window.filter(|w| state.windows.contains_key(w));
        }
        sock.restore_focus_after_consent(state);
        // BL1880: the dialog a bar popover's action asked for is gone: the keyboard goes back to the bar button that opened it
        if std::mem::take(&mut state.consent.return_focus_to_bar) {
            sock.focus_top_bar();
        }
    }
}

/// What `keep_focus` remembers while a question or the picker is up.
#[derive(Debug, Default)]
pub struct Held {
    pub up: bool,
    pub window: Option<crate::state::WindowId>,
}

/// S11: one pass for the folder picker: the door's requests, time, and where the picker goes on this output.
pub fn picker_step(
    state: &mut crate::state::CompositorState,
    door: Option<&mut crate::picker_door::PickerDoor>,
    now: Instant,
) {
    if let Some(d) = door {
        d.poll(&mut state.consent, now);
    }
    let (w, h) = state.output.physical_size;
    let (lw, _) = state.output.logical_size();
    let s = w as f32 / lw.max(1) as f32;
    let mut changed = false;
    if let Some(p) = state.consent.picker.as_mut() {
        if p.layout.as_ref().map(|l| l.size) != Some((w, h)) {
            p.layout = Some(crate::shell::folder_picker::layout(&p.fp, w, h, s, p.first));
            changed = true;
        }
    }
    if changed {
        state.consent.rev += 1;
    }
}

/// One line that fits a bar on a small screen, of words the service composed.
fn bar_line(text: &str) -> String {
    let shown: String = text
        .chars()
        .filter(|c| !c.is_control())
        .take(NOTICE_CHARS)
        .collect();
    if shown.chars().count() < text.chars().count() {
        format!("{shown}...")
    } else {
        shown
    }
}

// One of these is alive at a time, so the size of the question does not matter.
#[allow(clippy::large_enum_variant)]
enum DoorEvent {
    /// BL2844: what Settings took back: (app id, kind)
    Revoked(Vec<(String, String)>),
    Question(Option<Box<Question>>),
    Notices(Vec<(u64, String)>),
    Lost,
}

/// What goes back through the door.
enum Out {
    Answer(Decision),
    Told(u64),
}

/// The compositor's end of the consent service's surface door, on a thread of its own: the frame never waits on it.
pub struct Door {
    events: mpsc::Receiver<DoorEvent>,
    decisions: mpsc::Sender<Out>,
    connected_once: bool,
}

impl Door {
    /// `real_display`: on a test run with no display only `SANKASI_CONSENT_SOCKET` opens a door.
    pub fn start(real_display: bool) -> Option<Door> {
        let test_path = sankasi_env::var_os("SANKASI_CONSENT_SOCKET").map(PathBuf::from);
        let path = match (real_display && !test_run(), test_path) {
            (true, _) => PathBuf::from(SURFACE_SOCKET),
            (false, Some(p)) => {
                forget_group();
                p
            }
            (false, None) => {
                forget_group();
                return None;
            }
        };
        Some(Door::at(path))
    }

    pub fn at(path: PathBuf) -> Door {
        let (ev_tx, events) = mpsc::channel();
        let (decisions, dec_rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("consent-door".into())
            .spawn(move || door_loop(path, ev_tx, dec_rx))
            .expect("a thread for the consent door");
        Door {
            events,
            decisions,
            connected_once: false,
        }
    }

    /// Once per pass of the main loop: never blocks.
    pub fn poll(&mut self, s: &mut ConsentSurface) {
        while let Ok(e) = self.events.try_recv() {
            match e {
                DoorEvent::Question(Some(q)) => {
                    self.connected_once = true;
                    s.ask(*q);
                }
                DoorEvent::Question(None) => {
                    self.connected_once = true;
                    s.withdraw();
                }
                DoorEvent::Notices(list) => s.notify(list),
                DoorEvent::Revoked(list) => s.revoked.extend(list),
                DoorEvent::Lost => s.door_lost(),
            }
        }
        for d in s.take_service_decisions() {
            let _ = self.decisions.send(Out::Answer(d));
        }
        for r in std::mem::take(&mut s.told) {
            let _ = self.decisions.send(Out::Told(r));
        }
    }
}

fn door_loop(path: PathBuf, events: mpsc::Sender<DoorEvent>, decisions: mpsc::Receiver<Out>) {
    let mut said = false;
    loop {
        match connect_door(&path) {
            Ok(stream) => {
                said = false;
                tracing::info!("S14: the consent surface is at the service's door");
                let r = serve_door(stream, &events, &decisions);
                if events.send(DoorEvent::Lost).is_err() {
                    return;
                }
                crate::wake::poke();
                tracing::warn!(error = ?r.err(), "S14: the consent service's door closed");
            }
            Err(e) => {
                if !said {
                    // quiet after the first: until the service is here it answers `ask` with no, which is safe
                    tracing::warn!(error = %e, path = %path.display(), "S14: cannot reach the consent service's door");
                    said = true;
                }
            }
        }
        std::thread::sleep(RECONNECT);
    }
}

/// Whether the question the door just heard (by id, None for none) differs from the last one the loop was woken for.
fn question_changed(last: &mut Option<Option<u64>>, now: Option<u64>) -> bool {
    let changed = *last != Some(now);
    *last = Some(now);
    changed
}

fn serve_door(
    stream: UnixStream,
    events: &mpsc::Sender<DoorEvent>,
    decisions: &mpsc::Receiver<Out>,
) -> Result<(), String> {
    let e = |x: std::io::Error| x.to_string();
    stream
        .set_read_timeout(Some(
            Duration::from_millis(LONG_POLL_MS) + Duration::from_secs(15),
        ))
        .map_err(e)?;
    let mut r = BufReader::new(stream.try_clone().map_err(e)?);
    let mut w = stream;
    let mut call = |req: Value| -> Result<Value, String> {
        writeln!(w, "{req}").map_err(e)?;
        let mut line = String::new();
        if r.read_line(&mut line).map_err(e)? == 0 {
            return Err("the service went away".into());
        }
        crate::decode::json("consent answer", &line).map_err(|x| x.to_string())
    };
    let mut showing = false;
    // B10: the last refusal handed to the main loop, and how many it has not shown yet
    let (mut after, mut unshown) = (0u64, 0usize);
    // BL2844: the newest revocation this door has carried to the compositor
    let mut revoked_after = 0u64;
    // the question (by id, or none) the loop was last woken for
    let mut last_sent: Option<Option<u64>> = None;
    loop {
        if showing || unshown > 0 {
            match decisions.recv_timeout(SHOWN_POLL) {
                Ok(Out::Answer(d)) => {
                    let req = match &d.detail {
                        Some(detail) => json!({"method": "answer", "id": d.id, "nonce": d.nonce, "allow": d.allow, "decision": detail}),
                        None => json!({"method": "answer", "id": d.id, "nonce": d.nonce, "allow": d.allow}),
                    };
                    let a = call(req)?;
                    if a["ok"] != json!(true) {
                        tracing::warn!(answer = %a, "S14: the service did not take the answer");
                    }
                }
                Ok(Out::Told(record)) => {
                    unshown = unshown.saturating_sub(1);
                    let a = call(json!({"method": "told", "record": record}))?;
                    if a["ok"] != json!(true) {
                        tracing::warn!(answer = %a, "B10: the service did not take told");
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
        let wait = if showing || unshown > 0 {
            0
        } else {
            LONG_POLL_MS
        };
        let v = call(json!({"method": "next", "wait_ms": wait, "notices_after": after, "revoked_after": revoked_after}))?;
        if v["ok"] != json!(true) {
            return Err(format!("the door refused: {v}"));
        }
        let notices: Vec<(u64, String)> = v["notices"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|n| Some((n["record"].as_u64()?, n["text"].as_str()?.to_string())))
            .collect();
        if !notices.is_empty() {
            after = notices.iter().map(|n| n.0).max().unwrap_or(after);
            unshown += notices.len();
            events
                .send(DoorEvent::Notices(notices))
                .map_err(|_| "the compositor is gone".to_string())?;
            crate::wake::poke();
        }
        let gone: Vec<(String, String)> = v["revoked"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| {
                revoked_after = revoked_after.max(r["seq"].as_u64()?);
                Some((r["app_id"].as_str()?.to_string(), r["kind"].as_str()?.to_string()))
            })
            .collect();
        if !gone.is_empty() {
            events.send(DoorEvent::Revoked(gone)).map_err(|_| "the compositor is gone".to_string())?;
            crate::wake::poke();
        }
        let q = Question::from_json(&v["prompt"]);
        if q.is_none() && !v["prompt"].is_null() {
            tracing::warn!("S14: a question without who, what or how long is not shown");
        }
        showing = q.is_some();
        // the loop is woken when the question changed (a new one, or none any more), not by every poll that says the
        // same again: while refusals are waiting to be shown this answers every 500 ms, and a wake for each kept the
        // idle compositor passing at the display's rate between them (owner PC 8 Nov: 22 passes a second)
        let changed = question_changed(&mut last_sent, q.as_ref().map(|x| x.id));
        events
            .send(DoorEvent::Question(q.map(Box::new)))
            .map_err(|_| "the compositor is gone".to_string())?;
        if changed {
            crate::wake::poke();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::SessionLockState::{Locked, Unlocked};

    fn q(id: u64) -> Question {
        Question {
            prompt: None,
            id,
            nonce: format!("n{id}"),
            who: "Notes, from Acme, wants to".into(),
            what: "use your camera".into(),
            how_long: "for this session".into(),
            app_id: "com.acme.notes".into(),
            signer: "abcd".into(),
            card: None,
        }
    }

    fn laid(s: &mut ConsentSurface, offer_allow: bool) {
        let mut l = PanelLayout {
            size: (1000, 800),
            scale: 1.0,
            ..Default::default()
        };
        l.buttons.push((Button::Deny, (100, 100, 50, 20)));
        if offer_allow {
            l.buttons.push((Button::Allow, (200, 100, 50, 20)));
        }
        s.layout = Some(l);
    }

    fn up(now: Instant, offer_allow: bool) -> ConsentSurface {
        let mut s = ConsentSurface {
            reduced_motion: true,
            ..Default::default()
        };
        s.ask(q(1));
        s.tick(Unlocked, now);
        laid(&mut s, offer_allow);
        s
    }

    #[test]
    fn the_loop_is_woken_for_a_changed_question_not_for_every_poll_that_says_the_same() {
        let mut last = None;
        assert!(question_changed(&mut last, None), "the first answer");
        for _ in 0..10 {
            assert!(!question_changed(&mut last, None), "no question, again");
        }
        assert!(question_changed(&mut last, Some(1)), "a question came");
        assert!(!question_changed(&mut last, Some(1)));
        assert!(question_changed(&mut last, Some(2)), "another one");
        assert!(question_changed(&mut last, None), "it went");
    }

    #[test]
    fn a_click_before_it_is_armed_answers_nothing() {
        let t = Instant::now();
        let mut s = up(t, true);
        s.pointer_moved(0.0, 0.0);
        s.pointer_moved(210.0, 110.0);
        s.button(BTN_LEFT, true, 210.0, 110.0);
        s.button(BTN_LEFT, false, 210.0, 110.0);
        s.button(BTN_LEFT, true, 110.0, 110.0);
        s.button(BTN_LEFT, false, 110.0, 110.0);
        assert!(s.take_decisions().is_empty());
        s.tick(Unlocked, t + ARM);
        s.button(BTN_LEFT, true, 210.0, 110.0);
        s.button(BTN_LEFT, false, 210.0, 110.0);
        let d = s.take_decisions();
        assert_eq!(d.len(), 1);
        assert!(d[0].allow);
        assert_eq!(d[0].nonce, "n1");
        assert!(!s.holds(Unlocked));
    }

    #[test]
    fn a_pointer_already_on_allow_must_leave_and_come_back() {
        let t = Instant::now();
        let mut s = up(t, true);
        s.tick(Unlocked, t + ARM);
        // never moved off Allow since the question appeared
        s.pointer_moved(210.0, 110.0);
        s.button(BTN_LEFT, true, 210.0, 110.0);
        s.button(BTN_LEFT, false, 210.0, 110.0);
        assert!(s.take_decisions().is_empty(), "parked on Allow: no answer");
        assert!(!s.allow_live());
        s.pointer_moved(10.0, 10.0);
        s.pointer_moved(210.0, 110.0);
        assert!(s.allow_live());
    }

    #[test]
    fn a_pointer_that_jumps_onto_allow_from_elsewhere_has_come_to_it() {
        let t = Instant::now();
        let mut s = up(t, true);
        s.tick(Unlocked, t + ARM);
        // an absolute device: one move from where the pointer was (not on a button) to Allow, then the click
        s.pointer_moved_from(Some((10.0, 10.0)), 210.0, 110.0);
        assert!(s.allow_live());
        s.button(BTN_LEFT, true, 210.0, 110.0);
        s.button(BTN_LEFT, false, 210.0, 110.0);
        let d = s.take_decisions();
        assert_eq!(d.len(), 1);
        assert!(d[0].allow);
    }

    #[test]
    fn a_jump_from_allow_to_allow_or_from_nowhere_is_not_coming_to_it() {
        let t = Instant::now();
        let mut s = up(t, true);
        s.tick(Unlocked, t + ARM);
        s.pointer_moved_from(Some((205.0, 105.0)), 210.0, 110.0);
        s.button(BTN_LEFT, true, 210.0, 110.0);
        s.button(BTN_LEFT, false, 210.0, 110.0);
        assert!(s.take_decisions().is_empty(), "it was on Allow already");
        let mut s = up(t, true);
        s.tick(Unlocked, t + ARM);
        s.pointer_moved_from(None, 210.0, 110.0);
        s.button(BTN_LEFT, true, 210.0, 110.0);
        s.button(BTN_LEFT, false, 210.0, 110.0);
        assert!(s.take_decisions().is_empty(), "no earlier place known");
    }

    #[test]
    fn a_press_on_one_button_and_release_on_the_other_answers_nothing() {
        let t = Instant::now();
        let mut s = up(t, true);
        s.tick(Unlocked, t + ARM);
        s.pointer_moved(110.0, 110.0);
        s.button(BTN_LEFT, true, 110.0, 110.0);
        s.button(BTN_LEFT, false, 210.0, 110.0);
        assert!(s.take_decisions().is_empty());
    }

    #[test]
    fn typing_answers_nothing_until_a_button_is_chosen() {
        let t = Instant::now();
        let mut s = up(t, true);
        s.key(KEY_ESC, true);
        s.key(KEY_ENTER, true);
        assert!(s.take_decisions().is_empty(), "not armed yet");
        s.tick(Unlocked, t + ARM);
        s.key(KEY_ENTER, true);
        s.key(KEY_SPACE, true);
        s.key(30, true);
        assert!(s.take_decisions().is_empty(), "no button chosen");
        // Tab reaches Deny first, a second Tab Allow
        s.key(KEY_TAB, true);
        assert_eq!(s.focus, Some(Button::Deny));
        s.key(KEY_TAB, true);
        assert_eq!(s.focus, Some(Button::Allow));
        s.key(KEY_ENTER, true);
        assert!(s.take_decisions()[0].allow);
    }

    #[test]
    fn escape_says_no() {
        let t = Instant::now();
        let mut s = up(t, true);
        s.tick(Unlocked, t + ARM);
        s.key(KEY_ESC, true);
        assert!(!s.take_decisions()[0].allow);
    }

    #[test]
    fn words_that_did_not_fit_take_allow_away_from_keys_and_pointer() {
        let t = Instant::now();
        let mut s = up(t, false);
        s.tick(Unlocked, t + ARM);
        s.pointer_moved(210.0, 110.0);
        s.button(BTN_LEFT, true, 210.0, 110.0);
        s.button(BTN_LEFT, false, 210.0, 110.0);
        s.key(KEY_TAB, true);
        s.key(KEY_TAB, true);
        assert_eq!(s.focus, Some(Button::Deny), "Tab stays off Allow");
        s.key(KEY_ENTER, true);
        assert!(!s.take_decisions()[0].allow);
    }

    #[test]
    fn a_locked_session_shows_nothing_and_a_question_is_armed_afresh_after() {
        let t = Instant::now();
        let mut s = up(t, true);
        s.tick(Unlocked, t + ARM);
        assert!(s.armed());
        s.tick(Locked, t + ARM);
        assert!(!s.holds(Locked));
        assert!(!s.armed());
        let later = t + ARM * 3;
        s.tick(Unlocked, later);
        assert!(s.holds(Unlocked));
        assert!(!s.armed(), "the clock starts when it is on the screen");
        s.tick(Unlocked, later + ARM);
        assert!(s.armed());
    }

    #[test]
    fn the_same_question_again_does_not_rearm_and_an_answered_one_stays_answered() {
        let t = Instant::now();
        let mut s = up(t, true);
        s.tick(Unlocked, t + ARM);
        s.ask(q(1));
        assert!(s.armed());
        s.key(KEY_ESC, true);
        s.ask(q(1));
        assert!(s.question().is_none(), "a stale copy from the door");
        s.ask(q(2));
        assert_eq!(s.question().unwrap().id, 2);
        assert!(!s.armed());
        s.door_lost();
        assert!(s.question().is_none());
        s.ask(q(1));
        assert!(s.question().is_some(), "the service's ids start again");
    }

    #[test]
    fn a_question_without_all_its_words_is_no_question() {
        let good = json!({"id": 1, "nonce": "n", "who": "w", "what": "x", "how_long": "y"});
        assert!(Question::from_json(&good).is_some());
        for k in ["id", "nonce", "who", "what", "how_long"] {
            let mut bad = good.clone();
            bad.as_object_mut().unwrap().remove(k);
            assert!(Question::from_json(&bad).is_none(), "{k}");
        }
        let mut empty = good.clone();
        empty["how_long"] = json!("");
        assert!(Question::from_json(&empty).is_none());
    }

    #[test]
    fn asking_for_a_check_says_so_and_a_real_question_goes_first() {
        let t = Instant::now();
        let mut s = ConsentSurface::default();
        s.attention(t);
        assert!(s.holds(Unlocked));
        assert!(s.notice());
        s.key(30, true);
        assert!(!s.holds(Unlocked), "any key closes it");
        s.attention(t);
        s.ask(q(5));
        assert!(!s.notice());
        s.attention(t);
        assert!(!s.notice(), "a real question is what is up");
        let mut n = ConsentSurface::default();
        n.attention(t);
        n.tick(Unlocked, t + NOTICE);
        assert!(!n.holds(Unlocked), "it closes by itself");
    }

    #[test]
    fn the_mark_is_three_words() {
        assert_eq!(mark_from([0, 1, 2]), "amber anchor aspen");
        assert_eq!(mark_from([64, 65, 66]), "amber anchor aspen");
    }

    #[test]
    fn ask_quit_confirm_composes_a_confirmation_variant_question() {
        let mut s = ConsentSurface::default();
        let wid = crate::state::WindowId(42);
        let id = s.ask_quit_confirm(wid, "Notes");
        assert!(id >= 1_000_000, "quit-confirm ids start at 1_000_000");
        assert_eq!(s.pending_quit_confirm, vec![wid]);
        let q = s.question().expect("a question is up");
        assert_eq!(
            q.card.as_ref().unwrap().variant,
            crate::shell::system_dialog::Variant::Confirmation
        );
        assert_eq!(q.card.as_ref().unwrap().allow, "Quit");
        assert_eq!(q.card.as_ref().unwrap().deny, "Cancel");
        assert!(
            q.what.contains("Notes"),
            "the window title is in the question"
        );
    }

    #[test]
    fn take_confirmed_quits_returns_the_window_on_allow_and_nothing_on_deny() {
        use crate::state::SessionLockState::Unlocked;
        let t = Instant::now();
        let mut s = ConsentSurface {
            reduced_motion: true,
            ..Default::default()
        };
        let wid = crate::state::WindowId(7);
        s.ask_quit_confirm(wid, "Terminal");
        // Set up a layout with an Allow button so clicks register (same pattern as existing tests)
        laid(&mut s, true);
        // Arm the dialog so a click registers
        s.tick(Unlocked, t);
        s.tick(Unlocked, t + ARM);
        // Click Allow (button at 200,100 size 50x20 per laid())
        s.pointer_moved(0.0, 0.0);
        s.pointer_moved(210.0, 110.0);
        s.button(BTN_LEFT, true, 210.0, 110.0);
        s.button(BTN_LEFT, false, 210.0, 110.0);
        let confirmed = s.take_confirmed_quits();
        assert_eq!(
            confirmed,
            vec![wid],
            "the allowed window is returned for close"
        );
        assert!(
            s.pending_quit_confirm.is_empty(),
            "it is removed from pending"
        );
    }

    #[test]
    fn bl733_session_confirm_is_a_system_dialog_and_runs_only_on_allow() {
        use crate::state::SessionLockState::Unlocked;
        let t = Instant::now();
        let mut s = ConsentSurface { reduced_motion: true, ..Default::default() };
        s.ask_session_confirm(SessionAction::Restart);
        let q = s.question().expect("a question is up");
        let c = q.card.as_ref().unwrap();
        assert_eq!(c.variant, crate::shell::system_dialog::Variant::Warning);
        assert_eq!(c.allow, "Restart");
        assert_eq!(c.deny, "Cancel");
        assert!(s.take_confirmed_sessions().is_empty(), "asking runs nothing");
        laid(&mut s, true);
        s.tick(Unlocked, t);
        s.tick(Unlocked, t + ARM);
        s.pointer_moved(0.0, 0.0);
        s.pointer_moved(210.0, 110.0);
        s.button(BTN_LEFT, true, 210.0, 110.0);
        s.button(BTN_LEFT, false, 210.0, 110.0);
        let _ = s.take_confirmed_quits();
        assert_eq!(s.take_confirmed_sessions(), vec![SessionAction::Restart]);
    }

    /// BL4353: the door that carries the service's questions must not swallow the compositor's own: a Shut Down confirmed on the keyboard
    /// still reaches the main loop after the door's pass over the decisions (it used to be sent to the service and lost).
    #[test]
    fn bl4353_the_door_leaves_a_confirmed_shut_down_for_the_main_loop() {
        let t = Instant::now();
        let mut s = ConsentSurface { reduced_motion: true, ..Default::default() };
        s.ask_session_confirm(SessionAction::PowerOff);
        laid(&mut s, true);
        s.tick(Unlocked, t);
        s.tick(Unlocked, t + ARM);
        for code in [KEY_TAB, KEY_TAB, KEY_ENTER] {
            s.key(code, true);
            s.key(code, false);
        }
        assert!(s.take_service_decisions().is_empty(), "a local question's answer is not the service's");
        let _ = s.take_confirmed_quits();
        assert_eq!(s.take_confirmed_sessions(), vec![SessionAction::PowerOff], "the answer is still there for the main loop");
    }

    /// BL4353: the service's own answers (ids below 1_000_000) are still handed to the door.
    #[test]
    fn bl4353_the_services_own_answers_still_go_to_the_door() {
        let mut s = ConsentSurface::default();
        s.decisions.push(Decision { id: 7, nonce: "svc".into(), allow: true, choice: None, detail: None });
        s.decisions.push(Decision { id: 2_000_001, nonce: "session-power-off-1".into(), allow: true, choice: None, detail: None });
        let svc = s.take_service_decisions();
        assert_eq!(svc.len(), 1);
        assert_eq!(svc[0].id, 7);
        assert_eq!(s.take_decisions().len(), 1, "the local one stays");
    }

    /// BL4353: the same question answered from the keyboard (the power key opens it; Tab, Tab, Enter chooses Shut Down) confirms it.
    #[test]
    fn bl4353_shut_down_from_the_keyboard_is_confirmed() {
        let t = Instant::now();
        let mut s = ConsentSurface { reduced_motion: true, ..Default::default() };
        s.ask_session_confirm(SessionAction::PowerOff);
        laid(&mut s, true);
        s.tick(Unlocked, t);
        s.tick(Unlocked, t + ARM);
        for code in [KEY_TAB, KEY_TAB, KEY_ENTER] {
            s.key(code, true);
            s.key(code, false);
        }
        let _ = s.take_confirmed_quits();
        assert_eq!(s.take_confirmed_sessions(), vec![SessionAction::PowerOff], "Tab, Tab, Enter on Shut Down confirms it");
    }


    #[test]
    fn bl883_a_portal_question_is_a_local_permission_card_and_answers_the_door() {
        use crate::state::SessionLockState::Unlocked;
        let t = Instant::now();
        let mut s = ConsentSurface { reduced_motion: true, ..Default::default() };
        s.ask_capture_confirm(41, "org.mozilla.firefox", "Take a screenshot?", "org.mozilla.firefox wants a picture of your screen.", "It sees everything on screen.");
        let q = s.question().expect("a question is up");
        assert!(q.id >= 3_000_000, "a local id: never sent to the service");
        let c = q.card.as_ref().unwrap();
        assert_eq!((c.allow.as_str(), c.deny.as_str()), ("Allow", "Deny"));
        assert_eq!(c.title, "Take a screenshot?");
        assert!(s.take_capture_answers().is_empty(), "asking answers nothing");
        laid(&mut s, true);
        s.tick(Unlocked, t);
        s.tick(Unlocked, t + ARM);
        s.pointer_moved(0.0, 0.0);
        s.pointer_moved(210.0, 110.0);
        s.button(BTN_LEFT, true, 210.0, 110.0);
        s.button(BTN_LEFT, false, 210.0, 110.0);
        let _ = s.take_confirmed_quits();
        assert_eq!(s.take_capture_answers(), vec![(41, true, None)]);
        assert!(s.take_capture_answers().is_empty());
        assert!(s.pending_capture_confirm.is_empty());
        // a Deny answers false (Escape is a deny)
        s.ask_capture_confirm(42, "x", "Take a screenshot?", "", "");
        laid(&mut s, true);
        s.tick(Unlocked, t + ARM * 4);
        s.tick(Unlocked, t + ARM * 5);
        s.key(1, true);
        let _ = s.take_confirmed_quits();
        assert_eq!(s.take_capture_answers(), vec![(42, false, None)]);
    }

    #[test]
    fn bl883_a_question_with_rows_moves_the_pick_with_up_and_down_and_answers_with_it() {
        use crate::state::SessionLockState::Unlocked;
        let t = Instant::now();
        let mut s = ConsentSurface { reduced_motion: true, ..Default::default() };
        let rows = ["Entire screen", "Terminal", "Files"].iter().map(|l| Choice { label: l.to_string(), ..Default::default() }).collect();
        s.ask_capture_pick(7, "org.mozilla.firefox", "What do you want to share?", "", "", rows);
        assert_eq!(s.choice_count(), 3);
        assert_eq!(s.question().unwrap().card.as_ref().unwrap().allow, "Share");
        laid(&mut s, true);
        s.tick(Unlocked, t);
        s.tick(Unlocked, t + ARM);
        assert_eq!(s.choice, 0);
        s.key(108, true);
        s.key(108, true);
        assert_eq!(s.choice, 2, "Down twice");
        s.key(108, true);
        assert_eq!(s.choice, 0, "and it wraps");
        s.key(103, true);
        assert_eq!(s.choice, 2, "Up wraps the other way");
        s.pointer_moved(0.0, 0.0);
        s.pointer_moved(210.0, 110.0);
        s.button(BTN_LEFT, true, 210.0, 110.0);
        s.button(BTN_LEFT, false, 210.0, 110.0);
        let _ = s.take_confirmed_quits();
        assert_eq!(s.take_capture_answers(), vec![(7, true, Some(2))], "Share answers with the row");
    }

    #[test]
    fn bl733_session_words_round_trip_and_unknown_is_refused() {
        for a in [SessionAction::Lock, SessionAction::LogOut, SessionAction::Restart, SessionAction::PowerOff, SessionAction::SwitchUser, SessionAction::Suspend] {
            assert_eq!(SessionAction::parse(a.word()), Some(a));
        }
        assert_eq!(SessionAction::parse("format-disk"), None);
    }

#[cfg(test)]
mod a12_session_wording_tests {
    use super::*;

    /// Reviewer 26 Nov P2: a session action reads the same in the user menu, the power menu and the system dialog that confirms it:
    /// Title Case, and Restart and Shut Down are the same severity.
    #[test]
    fn the_confirm_dialog_words_session_actions_like_the_menus() {
        let words: Vec<(SessionAction, &str)> = vec![
            (SessionAction::Lock, "Lock"),
            (SessionAction::SwitchUser, "Switch User"),
            (SessionAction::Suspend, "Suspend"),
            (SessionAction::LogOut, "Log Out"),
            (SessionAction::Restart, "Restart"),
            (SessionAction::PowerOff, "Shut Down"),
        ];
        for (a, menu_label) in words {
            let (title, _body, button, _variant) = a.words();
            assert_eq!(button, menu_label, "the dialog's button is the menu's label");
            assert!(title.starts_with(menu_label) || a == SessionAction::Lock, "the question names the action: {title}");
        }
    }
}

    /// BL3077: the Log Out question names the account, lists the apps with unsaved work, has Cancel and a destructive Log Out, and runs
    /// only when Log Out is chosen.
    #[test]
    fn bl3077_the_logout_question_names_the_account_lists_the_apps_and_logs_out_only_on_the_destructive_button() {
        use crate::state::SessionLockState::Unlocked;
        let t = Instant::now();
        let apps = vec!["Text Editor".to_string(), "Notes".to_string()];
        let mut s = ConsentSurface { reduced_motion: true, ..Default::default() };
        s.ask_session_confirm_with(SessionAction::LogOut, "ada", &apps);
        let c = s.question().unwrap().card.clone().unwrap();
        assert_eq!(c.lines[0], "Log out of 'ada'? Unsaved work will be lost.");
        assert_eq!(&c.lines[1..], ["2 apps have unsaved work:", "Text Editor", "Notes"]);
        assert_eq!((c.allow.as_str(), c.deny.as_str()), ("Log Out", "Cancel"));
        assert!(c.destructive);
        // other actions are not destructive and say nothing about apps
        let mut o = ConsentSurface { reduced_motion: true, ..Default::default() };
        o.ask_session_confirm_with(SessionAction::Lock, "ada", &apps);
        assert!(!o.question().unwrap().card.as_ref().unwrap().destructive);
        assert_eq!(o.question().unwrap().card.as_ref().unwrap().lines.len(), 1);
        // Cancel returns to the session: nothing is confirmed
        laid(&mut s, true);
        s.tick(Unlocked, t);
        s.tick(Unlocked, t + ARM);
        s.pointer_moved(0.0, 0.0);
        s.pointer_moved(110.0, 110.0);
        s.button(BTN_LEFT, true, 110.0, 110.0);
        s.button(BTN_LEFT, false, 110.0, 110.0);
        assert!(s.take_confirmed_sessions().is_empty(), "Cancel: the session goes on");
        assert!(s.question().is_none(), "and the question is gone");
        // Log Out terminates the session
        let mut s = ConsentSurface { reduced_motion: true, ..Default::default() };
        s.ask_session_confirm_with(SessionAction::LogOut, "ada", &[]);
        assert_eq!(s.question().unwrap().card.as_ref().unwrap().lines, ["Log out of 'ada'? Unsaved work will be lost."], "no apps: no list");
        laid(&mut s, true);
        s.tick(Unlocked, t);
        s.tick(Unlocked, t + ARM);
        s.pointer_moved(0.0, 0.0);
        s.pointer_moved(210.0, 110.0);
        s.button(BTN_LEFT, true, 210.0, 110.0);
        s.button(BTN_LEFT, false, 210.0, 110.0);
        let _ = s.take_confirmed_quits();
        assert_eq!(s.take_confirmed_sessions(), vec![SessionAction::LogOut]);
    }

    #[test]
    fn bl3077_more_than_five_apps_are_summarised() {
        let apps: Vec<String> = (1..=8).map(|i| format!("App {i}")).collect();
        let mut s = ConsentSurface { reduced_motion: true, ..Default::default() };
        s.ask_session_confirm_with(SessionAction::LogOut, "ada", &apps);
        let lines = s.question().unwrap().card.as_ref().unwrap().lines.clone();
        assert_eq!(lines[1], "8 apps have unsaved work:");
        assert_eq!(lines.last().unwrap(), "and 3 more");
        assert_eq!(lines.len(), 1 + 1 + 5 + 1);
    }
}
