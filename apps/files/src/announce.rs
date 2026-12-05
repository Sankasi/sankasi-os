//! BL1904: transfer progress and result announcements for assistive technology (files-browser-ux.txt p.24). Progress is
//! spoken at 25 percent steps and on completion, failure and cancel (with the failed file and the reason), and never more
//! often than every two seconds: when several are due inside that window only the newest is kept and it is said once the
//! gap has passed. The sink is whatever carries text to the accessibility layer (the live status node of the window's
//! accessibility tree; a fake in tests).
use crate::ops::Report;
use std::time::{Duration, Instant};

pub const MIN_GAP: Duration = Duration::from_secs(2);

/// Where announcements go.
pub trait AtSink {
    fn announce(&mut self, text: &str, at: Instant);
}

#[derive(Default)]
pub struct Announcer {
    /// Highest 25 percent step already queued or said (0, 25, 50, 75).
    step: u8,
    last: Option<Instant>,
    pending: Option<String>,
    /// A result was queued: later progress never replaces it.
    terminal: bool,
}

fn items(n: usize) -> String {
    if n == 1 { "1 item".into() } else { format!("{n} items") }
}

impl Announcer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Progress of the running operation: queues the next 25 percent step once it is reached.
    pub fn progress(&mut self, done: usize, total: usize, now: Instant, sink: &mut dyn AtSink) {
        if total > 0 && !self.terminal {
            let pct = (done.min(total) * 100 / total) as u8;
            let step = pct / 25 * 25;
            if step > self.step && step < 100 {
                self.step = step;
                self.pending = Some(format!("{step} percent, {} of {}", done, items(total)));
            }
        }
        self.tick(now, sink);
    }

    /// The operation ended: success, failure (first failed file and why) or cancel.
    pub fn finish(&mut self, report: &Report, cancelled: bool, total: usize, now: Instant, sink: &mut dyn AtSink) {
        let text = if cancelled {
            format!("{} cancelled after {} of {}.", report.verb, report.done, items(total.max(report.done)))
        } else if let Some(e) = report.failed.first() {
            let more = if report.failed.len() > 1 { format!(" {} more failed.", report.failed.len() - 1) } else { String::new() };
            format!("{} failed: {}{}", report.verb, e.human_message(), more)
        } else {
            format!("100 percent. {} {}.", report.verb, items(report.done))
        };
        self.pending = Some(text);
        self.terminal = true;
        self.tick(now, sink);
    }

    /// Say what is waiting when the two second gap has passed. Returns whether something is still waiting.
    pub fn tick(&mut self, now: Instant, sink: &mut dyn AtSink) -> bool {
        if self.pending.is_some() && self.last.is_none_or(|l| now.saturating_duration_since(l) >= MIN_GAP) {
            if let Some(t) = self.pending.take() {
                sink.announce(&t, now);
                self.last = Some(now);
            }
        }
        self.pending.is_some()
    }

    pub fn waiting(&self) -> bool {
        self.pending.is_some()
    }

    /// A new operation starts: the steps begin again.
    pub fn reset(&mut self) {
        self.step = 0;
        self.terminal = false;
    }
}

/// The window's own sink: the newest announcement is the name of the live status node in the accessibility tree, and the
/// last ones are kept for the tests and the debug log.
#[derive(Default)]
pub struct StatusLine {
    pub current: Option<String>,
    pub log: Vec<(Instant, String)>,
}

impl AtSink for StatusLine {
    fn announce(&mut self, text: &str, at: Instant) {
        self.current = Some(text.to_string());
        self.log.push((at, text.to_string()));
        if self.log.len() > 50 {
            self.log.remove(0);
        }
    }
}
