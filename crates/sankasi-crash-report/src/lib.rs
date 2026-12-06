//! The crash report pipeline (BL3296 to BL3299): a report is redacted and given its metadata (`payload`), shown in a preview, uploaded only
//! with the person's consent for that report (`submit`; nothing is remembered between reports), and queued when the computer is offline or the
//! server cannot be reached (`process_queue` retries with backoff).

pub mod metadata;
pub mod queue;
pub mod redact;
pub mod upload;

use metadata::SystemSource;
use queue::Queue;
use redact::Context;
use serde::Serialize;
use upload::{Network, Transport, UploadError};

/// A crash as the app or the compositor recorded it.
#[derive(Clone, Debug)]
pub struct Report {
    pub app_name: String,
    pub app_version: String,
    /// the raw text: the stack trace, the log tail
    pub text: String,
    /// what the person wrote ("What were you doing when this happened?")
    pub comment: Option<String>,
}

#[derive(Serialize)]
struct Payload<'a> {
    schema: u32,
    metadata: &'a metadata::Metadata,
    report: &'a str,
    comment: Option<&'a str>,
    redactions: usize,
}

/// The JSON that is sent: redacted text and metadata; never the original.
pub fn payload(report: &Report, ctx: &Context, sys: &dyn SystemSource) -> String {
    let md = metadata::collect(sys, &report.app_name, &report.app_version);
    let red = redact::redact(&report.text, ctx);
    let comment = report.comment.as_ref().map(|c| redact::redact(c, ctx).text);
    serde_json::to_string(&Payload { schema: 1, metadata: &md, report: &red.text, comment: comment.as_deref(), redactions: red.count }).unwrap_or_default()
}

#[derive(Debug, PartialEq, Eq)]
pub enum SubmitError {
    /// the box "Send to Sankasi team" was not checked: nothing is sent and nothing is stored
    NoConsent,
    Queue(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Sent,
    /// kept to be sent when the computer is online (the queue id)
    Queued(String),
}

/// The Report button: with `consent` (this report's own checkbox) the report goes now, or into the queue when offline, no server is set up or
/// the upload fails for a reason that may pass.
#[allow(clippy::too_many_arguments)]
pub fn submit(report: &Report, consent: bool, ctx: &Context, sys: &dyn SystemSource, transport: &dyn Transport, net: &dyn Network, queue: &Queue, url: Option<&str>, now: u64) -> Result<Outcome, SubmitError> {
    if !consent {
        return Err(SubmitError::NoConsent);
    }
    let body = payload(report, ctx, sys);
    if let (Some(url), true) = (url, net.online()) {
        match transport.post(url, body.as_bytes()) {
            Ok(()) => return Ok(Outcome::Sent),
            Err(UploadError::Rejected(_)) | Err(UploadError::NotHttps) => return Err(SubmitError::Queue("the server did not accept the report".into())),
            Err(UploadError::Transient(_)) => {}
        }
    }
    let id = queue.enqueue(&report.app_name, &body, now).map_err(|e| SubmitError::Queue(e.to_string()))?;
    Ok(Outcome::Queued(id))
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub sent: usize,
    pub failed: usize,
    pub dropped: usize,
    /// offline, or no server: nothing was tried
    pub waiting: usize,
}

/// One pass over the queue: the due reports are sent; a failure that may pass backs off; a refusal drops the report; offline nothing is tried
/// (and no failure is counted, so the first report goes the moment the network is back).
pub fn process_queue(queue: &Queue, transport: &dyn Transport, net: &dyn Network, url: Option<&str>, now: u64) -> Run {
    let mut run = Run::default();
    let due = queue.due(now);
    let Some(url) = url else {
        run.waiting = due.len();
        return run;
    };
    if due.is_empty() {
        return run;
    }
    if !net.online() {
        run.waiting = due.len();
        return run;
    }
    for e in due {
        match transport.post(url, e.payload.as_bytes()) {
            Ok(()) => {
                queue.remove(&e.id);
                run.sent += 1;
            }
            Err(UploadError::Rejected(_)) | Err(UploadError::NotHttps) => {
                queue.remove(&e.id);
                run.dropped += 1;
            }
            Err(UploadError::Transient(_)) => {
                let _ = queue.record_failure(&e.id, now);
                run.failed += 1;
            }
        }
    }
    run
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
