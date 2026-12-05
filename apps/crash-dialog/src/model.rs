//! The crash dialog's state (docs/design/crash-dialog.md): the report, the consent for this report, the preview, the redaction toggle. Nothing
//! is sent without `consent`, and the consent and the toggle are forgotten with the dialog.

use sankasi_crash_report::metadata::{RealSystem, SystemSource};
use sankasi_crash_report::queue::Queue;
use sankasi_crash_report::redact::{self, Context, Preview};
use sankasi_crash_report::upload::{self, Network, NetworkManagerNetwork, TlsTransport, Transport};
use sankasi_crash_report::{Outcome, Report, SubmitError};

pub const BODY_TEXT: &str = "A crash report has been prepared. You can review it before sending.";
pub const CONSENT_LABEL: &str = "Send to Sankasi team";
pub const PRIVACY_LABEL: &str = "Privacy policy";
pub const PRIVACY_URL: &str = "https://sankasi.com/privacy";
pub const BANNER_TEXT: &str = "Sensitive information is now visible. Do not share screenshots of this view.";
pub const SHOW_REDACTED_LABEL: &str = "Show redacted content";
pub const HIDE_REDACTED_LABEL: &str = "Hide sensitive content";

/// What the dialog reaches for: the computer, the network, the queue.
pub struct Services {
    pub sys: Box<dyn SystemSource>,
    pub transport: Box<dyn Transport>,
    pub net: Box<dyn Network>,
    pub queue: Queue,
    pub url: Option<String>,
}

impl Services {
    pub fn system() -> Services {
        Services { sys: Box::new(RealSystem), transport: Box::new(TlsTransport::new(Vec::new())), net: Box::new(NetworkManagerNetwork), queue: Queue::system(), url: upload::endpoint() }
    }
}

/// How the dialog ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// Don't Send, Escape, or the crashed app came back
    Dismissed,
    Sent,
    /// kept to be sent when the computer is online
    Queued,
}

pub struct Dialog {
    pub app_name: String,
    pub app_version: String,
    raw: String,
    pub ctx: Context,
    svc: Services,
    /// this report's consent: unchecked at the start, never remembered
    pub consent: bool,
    pub show_redacted: bool,
    pub error: Option<String>,
    pub done: Option<Done>,
}

impl Dialog {
    pub fn new(app_name: &str, app_version: &str, raw_report: String, ctx: Context, svc: Services) -> Dialog {
        Dialog { app_name: app_name.to_string(), app_version: app_version.to_string(), raw: raw_report, ctx, svc, consent: false, show_redacted: false, error: None, done: None }
    }

    pub fn title(&self) -> String {
        // BL2835: the shipped dialog reaches the crate's spec-formatted title.
        sankasi_crash_dialog::format_title(&self.app_name)
    }

    pub fn toggle_consent(&mut self) {
        self.consent = !self.consent;
    }

    pub fn can_send(&self) -> bool {
        self.consent
    }

    pub fn toggle_redacted(&mut self) {
        self.show_redacted = !self.show_redacted;
    }

    pub fn redacted_label(&self) -> &'static str {
        if self.show_redacted { HIDE_REDACTED_LABEL } else { SHOW_REDACTED_LABEL }
    }

    /// The preview now: redacted, or the original when the person asked to see it.
    pub fn preview(&self) -> Preview {
        redact::preview(&self.raw, &self.ctx, self.show_redacted)
    }

    /// Lines of the report beyond the 500 the preview shows.
    pub fn lines_beyond_cap(&self) -> usize {
        self.raw.lines().count().saturating_sub(redact::MAX_PREVIEW_LINES)
    }

    /// The text Ctrl+C copies: what the preview shows.
    pub fn preview_text(&self) -> String {
        self.preview().lines.join("\n")
    }

    pub fn dismiss(&mut self) {
        self.done = Some(Done::Dismissed);
    }

    /// Send Report: only with the box checked. Sent now, or kept in the queue for when the computer is online.
    pub fn send(&mut self, now: u64) -> bool {
        if !self.can_send() {
            return false;
        }
        let report = Report { app_name: self.app_name.clone(), app_version: self.app_version.clone(), text: self.raw.clone(), comment: None };
        let r = sankasi_crash_report::submit(&report, self.consent, &self.ctx, self.svc.sys.as_ref(), self.svc.transport.as_ref(), self.svc.net.as_ref(), &self.svc.queue, self.svc.url.as_deref(), now);
        match r {
            Ok(Outcome::Sent) => {
                self.done = Some(Done::Sent);
                true
            }
            Ok(Outcome::Queued(_)) => {
                self.done = Some(Done::Queued);
                true
            }
            Err(SubmitError::NoConsent) => false,
            Err(SubmitError::Queue(e)) => {
                self.error = Some(format!("The report could not be sent or kept: {e}"));
                false
            }
        }
    }
}
