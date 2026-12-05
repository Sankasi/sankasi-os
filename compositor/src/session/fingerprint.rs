//! BL3507: the fingerprint on the lock screen (docs/design/fingerprint-biometrics.md section 1, design). This is the state machine and the
//! reader side: what fprintd says (is there a reader, is a print enrolled, did a touch match) arrives as [`FpEvent`]s from a
//! [`FingerprintBackend`], [`FpUi`] turns them into the five states of the glyph (with the cross-fades, the 400 ms tooltip delay and the
//! 400 ms hold before the session opens), and `shell::lock_fingerprint_paint` draws them. The production backend runs `sankasi-fprint`
//! (fprintd on the system bus) on its own thread; the headless tests use [`FixtureBackend`] or `sankasi_fprint::FakeFprint`.
use sankasi_fprint::{Fprint, Fprintd, Reader, Session, VerifyEvent};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Spec 1.4: the tooltip shows after the pointer rests on the glyph this long.
pub const TOOLTIP_DELAY_MS: u128 = 400;
/// Spec 1.4 / 1.5 / section 3: state changes and the tooltip's entry take `fast` (look-and-feel.md section 9).
pub const FADE_MS: u128 = 140;
/// Spec 1.4: the tooltip leaves in `instant`.
pub const TOOLTIP_OUT_MS: u128 = 80;
/// Spec 1.5: a match is held this long before the session opens.
pub const ACCEPT_HOLD_MS: u128 = 400;
/// After a touch that did not match, the sensor is listened to again after this long (the "Not recognized" state is readable meanwhile).
const RETRY_AFTER: Duration = Duration::from_millis(1500);
/// How often the reader and the prints are looked at again (a reader plugged in, a finger enrolled in Settings).
const PROBE_EVERY: Duration = Duration::from_secs(2);

/// Spec 1.3: the five states of the glyph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FpState {
    /// no reader: `text_muted`
    #[default]
    NoReader,
    /// a reader and no print: `text_secondary_on_glass`, the tooltip links to Settings
    NotEnrolled,
    /// a print enrolled, the sensor waiting: `accent`
    Listening,
    /// the sensor returned no match or an error: `danger`
    Failed,
    /// a print matched: `accent`
    Accepted,
}

impl FpState {
    /// The tooltip's words (spec 1.3).
    pub fn tooltip(self) -> &'static str {
        match self {
            FpState::NoReader => "No fingerprint reader detected",
            FpState::NotEnrolled => "Enroll fingerprint in Settings",
            FpState::Listening => "Touch to unlock",
            FpState::Failed => "Not recognized. Try again.",
            FpState::Accepted => "Authenticated",
        }
    }
}

/// What the reader side reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FpEvent {
    /// the picture: a reader, a print enrolled, and whether the person allows unlocking with it (Settings' switch)
    Reader { present: bool, enrolled: bool, unlock: bool },
    /// the sensor is listening again (after a no-match)
    Ready,
    /// a touch that did not match (or the sensor failed)
    NoMatch,
    /// a touch matched an enrolled print
    Match,
}

pub trait FingerprintBackend: Send {
    /// The events since the last call.
    fn poll(&mut self) -> Vec<FpEvent>;
}

/// A scripted backend for the headless tests.
#[derive(Default)]
pub struct FixtureBackend {
    queue: VecDeque<FpEvent>,
}

impl FixtureBackend {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn push(&mut self, e: FpEvent) {
        self.queue.push_back(e);
    }
}

impl FingerprintBackend for FixtureBackend {
    fn poll(&mut self) -> Vec<FpEvent> {
        self.queue.drain(..).collect()
    }
}

/// fprintd behind `sankasi-fprint`, on a thread of its own: it probes the reader and the prints, and while a print is enrolled and unlocking
/// with it is allowed it listens to the sensor, restarting after a no-match. It ends when the lock is gone (its events have no reader) or a
/// touch matched.
pub struct FprintBackend {
    events: Receiver<FpEvent>,
    stop: Arc<AtomicBool>,
}

impl FprintBackend {
    pub fn start(username: &str) -> Self {
        let fp: Arc<dyn Fprint> = match std::env::var("SANKASI_FPRINT_BUS") {
            Ok(a) if !a.is_empty() => Arc::new(Fprintd::on_bus(&a)),
            _ => Arc::new(Fprintd::system()),
        };
        Self::with_client(username, fp)
    }

    pub fn with_client(username: &str, fp: Arc<dyn Fprint>) -> Self {
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (user, stop2) = (username.to_string(), stop.clone());
        let _ = std::thread::Builder::new().name("fingerprint".into()).spawn(move || worker(&user, fp, tx, stop2));
        Self { events: rx, stop }
    }
}

impl Drop for FprintBackend {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

impl FingerprintBackend for FprintBackend {
    fn poll(&mut self) -> Vec<FpEvent> {
        self.events.try_iter().collect()
    }
}

fn worker(user: &str, fp: Arc<dyn Fprint>, tx: std::sync::mpsc::Sender<FpEvent>, stop: Arc<AtomicBool>) {
    let mut last: Option<FpEvent> = None;
    let mut session: Option<Session<VerifyEvent>> = None;
    let mut next_probe = Instant::now();
    let mut next_listen = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        let now = Instant::now();
        if now >= next_probe {
            next_probe = now + PROBE_EVERY;
            let present = matches!(fp.reader(), Reader::Connected(_));
            let enrolled = present && fp.enrolled(user).map(|v| !v.is_empty()).unwrap_or(false);
            let ev = FpEvent::Reader { present, enrolled, unlock: sankasi_fprint::unlock_enabled() };
            if last.as_ref() != Some(&ev) {
                if tx.send(ev.clone()).is_err() {
                    return;
                }
                last = Some(ev);
            }
        }
        let listen = matches!(&last, Some(FpEvent::Reader { present: true, enrolled: true, unlock: true }));
        if !listen {
            session = None;
        } else if session.is_none() && now >= next_listen {
            match fp.verify(user) {
                Ok(s) => {
                    session = Some(s);
                    if tx.send(FpEvent::Ready).is_err() {
                        return;
                    }
                }
                // another client holds the reader, or fprintd is busy: try again later
                Err(_) => next_listen = now + PROBE_EVERY,
            }
        }
        match &session {
            Some(s) => match s.events.recv_timeout(Duration::from_millis(100)) {
                Ok(VerifyEvent::Match) => {
                    let _ = tx.send(FpEvent::Match);
                    return;
                }
                Ok(VerifyEvent::NoMatch) | Ok(VerifyEvent::Failed(_)) => {
                    if tx.send(FpEvent::NoMatch).is_err() {
                        return;
                    }
                    session = None;
                    next_listen = Instant::now() + RETRY_AFTER;
                }
                Ok(VerifyEvent::Retry(_)) | Err(_) => {}
            },
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// The lock card's fingerprint state (what the glyph shows) and the pointer's part in the tooltip.
#[derive(Debug, Default)]
pub struct FpUi {
    /// a `Reader` event has arrived (nothing is drawn before the first probe has answered)
    pub known: bool,
    pub present: bool,
    pub enrolled: bool,
    /// Settings' "Use fingerprint to unlock"
    pub unlock: bool,
    pub state: FpState,
    pub prev: FpState,
    pub since: Option<Instant>,
    /// the pointer rests on the glyph (or on the tooltip once it shows)
    pub hover: bool,
    pub hover_since: Option<Instant>,
    /// the tooltip was leaving: its opacity when the pointer left, and when
    exit: Option<(f32, Instant)>,
    /// the pointer is over the tooltip's link ("Enroll fingerprint in Settings")
    pub link_hover: bool,
}

impl FpUi {
    /// Whether the glyph is on the card: after the first probe, and not when a print is enrolled but unlocking with it is switched off.
    pub fn visible(&self) -> bool {
        self.known && !(self.present && self.enrolled && !self.unlock)
    }

    fn set_state(&mut self, s: FpState, now: Instant) {
        if s != self.state {
            self.prev = self.state;
            self.state = s;
            self.since = Some(now);
        }
    }

    pub fn apply(&mut self, ev: &FpEvent, now: Instant) {
        match ev {
            FpEvent::Reader { present, enrolled, unlock } => {
                let first = !self.known;
                self.known = true;
                (self.present, self.enrolled, self.unlock) = (*present, *enrolled, *unlock);
                let want = if !present {
                    FpState::NoReader
                } else if !enrolled {
                    FpState::NotEnrolled
                } else {
                    FpState::Listening
                };
                // a no-match or a match stays on screen until the sensor listens again; everything else follows the reader
                let holding = matches!(self.state, FpState::Failed | FpState::Accepted) && want == FpState::Listening;
                if !holding {
                    if first {
                        // the first picture is not a change: no cross-fade from nothing
                        self.state = want;
                        self.prev = want;
                        self.since = None;
                    } else {
                        self.set_state(want, now);
                    }
                }
            }
            FpEvent::Ready => {
                if self.state == FpState::Failed {
                    self.set_state(FpState::Listening, now);
                }
            }
            FpEvent::NoMatch => self.set_state(FpState::Failed, now),
            FpEvent::Match => self.set_state(FpState::Accepted, now),
        }
    }

    /// 0 -> 1 over `fast` since the last state change (1 when there was none, and at once under Reduce motion).
    pub fn crossfade(&self, now: Instant, reduced: bool) -> f32 {
        match self.since {
            Some(t) if !reduced => (now.saturating_duration_since(t).as_millis() as f32 / FADE_MS as f32).clamp(0.0, 1.0),
            _ => 1.0,
        }
    }

    /// True once a match has been on screen for the hold: the session opens.
    pub fn unlock_due(&self, now: Instant) -> bool {
        self.state == FpState::Accepted && self.since.is_some_and(|t| now.saturating_duration_since(t).as_millis() >= ACCEPT_HOLD_MS)
    }

    /// The pointer moved on or off the glyph/tooltip. True when the hover changed.
    pub fn set_hover(&mut self, over: bool, now: Instant, reduced: bool) -> bool {
        if over == self.hover {
            return false;
        }
        if over {
            self.hover_since = Some(now);
            self.exit = None;
        } else {
            let a = self.tooltip_alpha(now, reduced);
            self.exit = (a > 0.0).then_some((a, now));
            self.hover_since = None;
            self.link_hover = false;
        }
        self.hover = over;
        true
    }

    /// The tooltip's opacity: 0 for the first 400 ms of a hover, then up over `fast`; leaving takes `instant`. At once under Reduce motion.
    pub fn tooltip_alpha(&self, now: Instant, reduced: bool) -> f32 {
        if let Some(t) = self.hover_since.filter(|_| self.hover) {
            let ms = now.saturating_duration_since(t).as_millis();
            if ms < TOOLTIP_DELAY_MS {
                return 0.0;
            }
            if reduced {
                return 1.0;
            }
            return ((ms - TOOLTIP_DELAY_MS) as f32 / FADE_MS as f32).clamp(0.0, 1.0);
        }
        match self.exit {
            Some((a, t)) if !reduced => (a * (1.0 - now.saturating_duration_since(t).as_millis() as f32 / TOOLTIP_OUT_MS as f32)).clamp(0.0, 1.0),
            _ => 0.0,
        }
    }

    /// The tooltip shows (opacity above zero): its link can be clicked.
    pub fn tooltip_visible(&self, now: Instant, reduced: bool) -> bool {
        self.visible() && self.tooltip_alpha(now, reduced) > 0.0
    }

    /// Something is moving (a cross-fade, the tooltip arriving or leaving, the hold before the unlock): the frame is drawn again.
    pub fn animating(&self, now: Instant, reduced: bool) -> bool {
        if !self.visible() {
            return false;
        }
        let ms_since = |t: Option<Instant>| t.map(|t| now.saturating_duration_since(t).as_millis());
        let fading = !reduced && ms_since(self.since).is_some_and(|ms| ms < FADE_MS);
        let hold = self.state == FpState::Accepted;
        let tip = if self.hover {
            ms_since(self.hover_since).is_some_and(|ms| ms < TOOLTIP_DELAY_MS + FADE_MS)
        } else {
            !reduced && self.exit.is_some_and(|(_, t)| now.saturating_duration_since(t).as_millis() < TOOLTIP_OUT_MS)
        };
        fading || hold || tip
    }
}

#[cfg(test)]
#[path = "fingerprint_tests.rs"]
mod fingerprint_tests;
