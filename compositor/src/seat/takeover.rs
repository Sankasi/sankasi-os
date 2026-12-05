//! BL3192: the clipboard take-over. The compositor does not see clipboard data (smithay hands a paste from the source client straight to the
//! pasting client), so a copy dies with the app that made it and nothing is ever sanitised. This keeps a bounded, sanitised copy of the TEXT
//! of a selection (text/plain, text/html and the plain aliases UTF8_STRING and text/plain;charset=utf-8, nothing else: never an image, a file
//! or a URI list) and offers it itself, but only once the source client has gone; while the source lives its own offer is the one pasted.
//!
//! Never taken: a selection that offers `x-kde-passwordManagerHint`, `application/x-sankasi-sensitive` or `application/x-sankasi-secret`, one
//! from a password field (BL2787, `clip_history::is_password_field`) or from a surface whose password field has the focus (BL3194
//! provenance). Those stay pass-through. Everything is dropped when the session locks.
//!
//! The data is read through a bounded reader (1 MB, 500 ms in all; a read that times out is thrown away, never half kept), HTML goes through
//! `sanitise_html` and `truncate_html` before it is stored, and what a paste is answered with is chosen by `negotiate_rich_mime`. This file
//! holds the rules and the state; `wayland_socket.rs` asks the source for the data and serves the copy.

use super::clip_history::{is_password_field, is_secret};
use super::clipboard::{html_to_plain_text, negotiate_rich_mime, sanitise_html, truncate_html, MAX_HTML_BYTES, MIME_TEXT_HTML, MIME_TEXT_PLAIN};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long the whole read of one type may take.
pub const READ_TIMEOUT: Duration = Duration::from_millis(500);
/// How long after a selection was cleared its source client may still be there before the copy is dropped (a client that only unset its
/// selection is not gone, and its copy is not offered).
pub const GONE_GRACE: Duration = Duration::from_millis(1500);
/// The plain-text types a selection may offer, best first (the first one offered is the one read).
pub const PLAIN_MIMES: &[&str] = &["text/plain;charset=utf-8", "text/plain", "UTF8_STRING"];
/// Offers that keep a selection out of the take-over (the password-manager hint of KDE and Sankasi's own mark, besides the history's list).
pub const SENSITIVE_MIMES: &[&str] = &["x-kde-passwordManagerHint", "application/x-sankasi-sensitive"];

/// Whether the offer marks its data as sensitive.
pub fn is_sensitive(mimes: &[String]) -> bool {
    is_secret(mimes) || mimes.iter().any(|m| SENSITIVE_MIMES.iter().any(|s| m.eq_ignore_ascii_case(s)))
}

/// The types to read for a selection that offers `mimes`: the first plain type and text/html, in that order; nothing for a sensitive one, a
/// password field's, or one that offers no text at all.
pub fn plan(mimes: &[String], password_field: bool, secret_provenance: bool) -> Vec<&'static str> {
    if is_sensitive(mimes) || password_field || secret_provenance || is_password_field(mimes) {
        return Vec::new();
    }
    let mut want = Vec::new();
    if let Some(p) = PLAIN_MIMES.iter().find(|p| mimes.iter().any(|m| m.eq_ignore_ascii_case(p))) {
        want.push(*p);
    }
    if mimes.iter().any(|m| m.eq_ignore_ascii_case(MIME_TEXT_HTML)) {
        want.push(MIME_TEXT_HTML);
    }
    want
}

/// Read from `r` until it ends, `cap` + 1 bytes have come, or `timeout` has passed in all: (the bytes, whether the time ran out). More than `cap`
/// bytes means the source has more than is kept.
pub fn read_bounded(r: &mut std::os::unix::net::UnixStream, cap: usize, timeout: Duration) -> (Vec<u8>, bool) {
    use std::io::Read;
    let start = Instant::now();
    let mut out = Vec::new();
    let mut chunk = [0u8; 16384];
    loop {
        let left = timeout.saturating_sub(start.elapsed());
        if left.is_zero() {
            return (out, true);
        }
        let _ = r.set_read_timeout(Some(left));
        match r.read(&mut chunk) {
            Ok(0) => return (out, false),
            Ok(n) => {
                out.extend_from_slice(&chunk[..n]);
                if out.len() > cap {
                    return (out, false);
                }
            }
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return (out, true),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return (out, false),
        }
    }
}

/// One finished read of the source's data, sent from the reader thread to the compositor's loop.
#[derive(Debug)]
pub struct TakeoverRead {
    pub generation: u64,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
    pub timed_out: bool,
}

/// Which stored copy a requested type means: the HTML one or the plain one.
fn kind_of(mime: &str) -> Option<&'static str> {
    if mime.eq_ignore_ascii_case(MIME_TEXT_HTML) {
        Some(MIME_TEXT_HTML)
    } else if PLAIN_MIMES.iter().any(|p| p.eq_ignore_ascii_case(mime)) || mime.eq_ignore_ascii_case("STRING") {
        Some(MIME_TEXT_PLAIN)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// nothing held
    Idle,
    /// the source is live and its text is being read
    Reading,
    /// the source's selection was cleared at that moment; it is offered once its client is gone
    Cleared(Instant),
    /// the copy is the clipboard's content
    Serving,
}

/// What `deliver` made of a read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Delivery {
    /// the copy was cut to 1 MB (the compositor says so in its toast)
    pub truncated: bool,
    /// the read was kept
    pub kept: bool,
}

#[derive(Debug)]
pub struct Takeover {
    generation: u64,
    phase: Phase,
    /// the types the source offered that this holds a copy for, and the copies: "text/html" (sanitised) and "text/plain"
    html: Option<Arc<Vec<u8>>>,
    plain: Option<Arc<Vec<u8>>>,
    offered_plain: Vec<String>,
    truncated: bool,
}

impl Default for Takeover {
    fn default() -> Self {
        Takeover { generation: 0, phase: Phase::Idle, html: None, plain: None, offered_plain: Vec::new(), truncated: false }
    }
}

impl Takeover {
    pub fn new() -> Takeover {
        Takeover::default()
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn is_serving(&self) -> bool {
        self.phase == Phase::Serving
    }

    pub fn holds_anything(&self) -> bool {
        self.html.is_some() || self.plain.is_some()
    }

    /// A new client selection: whatever was held is dropped, and the types to read now are returned (empty: nothing is taken).
    pub fn new_source(&mut self, mimes: &[String], password_field: bool, secret_provenance: bool) -> Vec<&'static str> {
        self.generation += 1;
        self.html = None;
        self.plain = None;
        self.truncated = false;
        self.offered_plain = mimes.iter().filter(|m| kind_of(m) == Some(MIME_TEXT_PLAIN)).cloned().collect();
        let want = plan(mimes, password_field, secret_provenance);
        self.phase = if want.is_empty() { Phase::Idle } else { Phase::Reading };
        want
    }

    /// One read came back (`bytes`, `timed_out`) for `mime` of selection `generation`. A read of an old selection, of a type that was not
    /// planned, or one that timed out is not kept. HTML is cut to 1 MB and sanitised; plain text is cut to 1 MB.
    pub fn deliver(&mut self, generation: u64, mime: &str, bytes: Vec<u8>, timed_out: bool) -> Delivery {
        if generation != self.generation || !matches!(self.phase, Phase::Reading | Phase::Cleared(_)) || timed_out || bytes.is_empty() {
            return Delivery::default();
        }
        let mut d = Delivery::default();
        match kind_of(mime) {
            Some(MIME_TEXT_HTML) => {
                let (kept, cut) = truncate_html(&bytes);
                d.truncated = cut;
                let clean = sanitise_html(&String::from_utf8_lossy(kept));
                self.html = Some(Arc::new(clean.html.into_bytes()));
                d.kept = true;
            }
            Some(MIME_TEXT_PLAIN) => {
                let cut = bytes.len() > MAX_HTML_BYTES;
                let mut end = bytes.len().min(MAX_HTML_BYTES);
                while end > 0 && end < bytes.len() && (bytes[end] & 0xC0) == 0x80 {
                    end -= 1; // not in the middle of a character
                }
                d.truncated = cut;
                self.plain = Some(Arc::new(bytes[..end].to_vec()));
                d.kept = true;
            }
            _ => {}
        }
        self.truncated |= d.truncated;
        d
    }

    /// The source's selection was cleared (the app unset it, or it went). What is held waits for the source's client to be gone.
    pub fn selection_cleared(&mut self, now: Instant) {
        self.phase = if self.holds_anything() || self.phase == Phase::Reading { Phase::Cleared(now) } else { Phase::Idle };
    }

    /// While `Reading` or `Cleared`: the answer to "is the source's client gone?". Gone: the copy becomes the clipboard (the types to offer are returned);
    /// alive past the grace: the copy is dropped. Otherwise nothing yet.
    pub fn poll_source(&mut self, client_gone: bool, now: Instant) -> Option<Vec<String>> {
        // smithay does not report an owner that died (only one that unset its selection): a live selection whose client is gone is the
        // same as a cleared one
        if self.phase == Phase::Reading {
            if !client_gone {
                return None;
            }
            self.phase = Phase::Cleared(now);
        }
        let Phase::Cleared(at) = self.phase else { return None };
        if client_gone {
            if !self.holds_anything() {
                // the reads had not come back: wait for them, within the grace
                if now.saturating_duration_since(at) > GONE_GRACE {
                    self.clear();
                }
                return None;
            }
            self.derive_fallbacks();
            self.phase = Phase::Serving;
            return Some(self.offered_types());
        }
        if now.saturating_duration_since(at) > GONE_GRACE {
            self.clear();
        }
        None
    }

    /// Only HTML was read: the plain text is made from it; only plain: no HTML (nothing is made up).
    fn derive_fallbacks(&mut self) {
        if self.plain.is_none() {
            if let Some(h) = &self.html {
                let text = html_to_plain_text(&String::from_utf8_lossy(h));
                self.plain = Some(Arc::new(text.into_bytes()));
            }
        }
    }

    /// The types the copy is offered in.
    pub fn offered_types(&self) -> Vec<String> {
        let mut v = Vec::new();
        if self.html.is_some() {
            v.push(MIME_TEXT_HTML.to_string());
        }
        if self.plain.is_some() {
            if self.offered_plain.is_empty() {
                v.push(PLAIN_MIMES[0].to_string());
                v.push(MIME_TEXT_PLAIN.to_string());
            } else {
                v.extend(self.offered_plain.iter().cloned());
            }
        }
        v
    }

    /// The bytes a paste of `mime` gets, while the copy is the clipboard.
    pub fn serve(&self, mime: &str) -> Option<Arc<Vec<u8>>> {
        if self.phase != Phase::Serving {
            return None;
        }
        let want = kind_of(mime)?;
        let available: Vec<String> = [self.html.as_ref().map(|_| MIME_TEXT_HTML.to_string()), self.plain.as_ref().map(|_| MIME_TEXT_PLAIN.to_string())].into_iter().flatten().collect();
        match negotiate_rich_mime(&available, &[want.to_string()])?.as_str() {
            MIME_TEXT_HTML => self.html.clone(),
            _ => self.plain.clone(),
        }
    }

    /// The copy was cut to 1 MB and the person has not been told yet.
    pub fn take_truncated(&mut self) -> bool {
        std::mem::take(&mut self.truncated)
    }

    /// Drop everything (the session locked, a new selection, the copy was replaced). True when the copy was the clipboard's content, which the
    /// compositor must then take back.
    pub fn clear(&mut self) -> bool {
        let was_serving = self.phase == Phase::Serving;
        self.generation += 1;
        self.phase = Phase::Idle;
        self.html = None;
        self.plain = None;
        self.offered_plain.clear();
        self.truncated = false;
        was_serving
    }
}

#[cfg(test)]
#[path = "takeover_tests.rs"]
mod takeover_tests;
