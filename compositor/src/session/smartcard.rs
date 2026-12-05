//! BL1216: smart-card unlock on the lock screen (docs/design/lock-smartcard.md, the design team's spec).
//!
//! The lock card switches by itself between the password field and the PIN field: a card inserted shows "Reading card", then the PIN
//! prompt (3 attempts, a 30 s lockout after the third wrong one); a card removed clears the PIN and puts the password field back. The
//! person never picks a method. This module is the whole of that behaviour except the pixels (`shell::lock_smartcard_paint`):
//!
//! - `SmartCardBackend`: what the lock needs from the hardware. The shipped one (`Pkcs11Backend`) watches the reader with OpenSC's
//!   `pkcs11-tool` (pcscd underneath), reads the card's certificate with `openssl`, and checks the PIN through PAM (`sankasi-smartcard`,
//!   pam_pkcs11). `FixtureBackend` is a scripted one, so the headless tests run the real lock path with no reader.
//! - `CardUi`: the state machine the lock card draws and the keyboard drives. It is pure (every method that depends on time takes `now`).
//!
//! `LockScreenController` owns the backend and calls `LockPrompt::set_smart_card_present` / `set_smart_card_authenticated` from here.
use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

/// The PIN is digits only, at most this many (the spec's 8); reaching it submits.
pub const PIN_MAX: usize = 8;
/// Wrong PINs before the lockout.
pub const ATTEMPTS: u8 = 3;
/// How long the card stays locked out after the last wrong PIN.
pub const LOCKOUT: Duration = Duration::from_secs(30);
/// "Reading card" stays at least this long, so it never flashes.
pub const READING_MIN: Duration = Duration::from_millis(400);
/// "Authenticated" is held this long before the session opens.
pub const SUCCESS_HOLD: Duration = Duration::from_millis(400);
/// After this many failed reads the action is "Use password" instead of "Try again".
pub const READ_RETRIES: u8 = 2;

/// Why a card cannot be used (spec section 4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardError {
    /// The certificate is not enrolled for this device.
    Unknown,
    /// The certificate expired on this date (YYYY-MM-DD).
    Expired(String),
    /// pcscd answers but no reader is plugged in (only when one has been connected before).
    NoReader,
    /// The card could not be read (transient).
    ReadFailed,
}

/// What the hardware tells the lock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardEvent {
    /// A card is in the reader (its certificate is being read).
    Inserted,
    /// The card was taken out.
    Removed,
    /// The certificate was read: the card's fingerprint, or why it is no good.
    Read(Result<String, CardError>),
    /// There is no reader to watch.
    ReaderMissing,
    /// The PIN was accepted (C_Login returned CKR_OK).
    PinAccepted,
    /// The PIN was refused.
    PinRefused,
}

/// What the lock needs from the card hardware. `poll` never blocks.
pub trait SmartCardBackend: Send {
    /// The events since the last call.
    fn poll(&mut self) -> Vec<CardEvent>;
    /// Check this PIN; the answer comes back through `poll` as `PinAccepted` or `PinRefused`.
    fn submit_pin(&mut self, pin: String);
    /// Read the card again (after a failed read).
    fn retry_read(&mut self);
}

/// A scripted backend for the headless tests: events are queued with `push`, PINs are checked against `pin`.
pub struct FixtureBackend {
    queue: VecDeque<CardEvent>,
    pin: String,
    /// Every PIN `submit_pin` was given, in order (the test's own record; never printed).
    pub submitted: Vec<String>,
    /// How many times a read was retried.
    pub retries: u32,
}

impl FixtureBackend {
    pub fn new(pin: &str) -> Self {
        Self { queue: VecDeque::new(), pin: pin.to_string(), submitted: Vec::new(), retries: 0 }
    }
    pub fn push(&mut self, e: CardEvent) {
        self.queue.push_back(e);
    }
}

impl SmartCardBackend for FixtureBackend {
    fn poll(&mut self) -> Vec<CardEvent> {
        self.queue.drain(..).collect()
    }
    fn submit_pin(&mut self, pin: String) {
        let ok = pin == self.pin;
        self.submitted.push(pin);
        self.queue.push_back(if ok { CardEvent::PinAccepted } else { CardEvent::PinRefused });
    }
    fn retry_read(&mut self) {
        self.retries += 1;
    }
}

/// What the lock card shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    /// No card (or the person chose the password): the password field.
    Idle,
    /// "Reading card..."
    Reading,
    /// The PIN field.
    Pin,
    /// The PIN is with the backend.
    Verifying,
    /// "Authenticated", held before the session opens.
    Success,
    /// Locked out until `lockout_until`.
    Lockout,
    /// An error from section 4.
    Error(CardError),
}

/// What the lock should do after an event or a tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    /// Open the session.
    Unlock,
}

/// The state machine behind the lock card's smart-card states.
#[derive(Clone, Debug)]
pub struct CardUi {
    pub phase: Phase,
    /// The digits typed (never logged, wiped on every exit from the PIN field).
    pin: String,
    pub attempts_left: u8,
    /// The person chose "Use password instead" (or pressed Escape): the card is ignored until it is taken out.
    pub use_password: bool,
    /// The keyboard focus is on the "Use password instead" link.
    pub link_focus: bool,
    pub link_hover: bool,
    since: Option<Instant>,
    read_done: Option<Result<String, CardError>>,
    read_failures: u8,
    pub lockout_until: Option<Instant>,
    /// When the last wrong PIN was refused (the field shakes from here).
    pub refused_at: Option<Instant>,
    /// A PIN is ready for the backend (taken once by the controller).
    submitted: Option<String>,
    /// A retry of the read was asked for.
    retry: bool,
}

impl Default for CardUi {
    fn default() -> Self {
        Self::new()
    }
}

impl CardUi {
    pub fn new() -> Self {
        Self {
            phase: Phase::Idle,
            pin: String::new(),
            attempts_left: ATTEMPTS,
            use_password: false,
            link_focus: false,
            link_hover: false,
            since: None,
            read_done: None,
            read_failures: 0,
            lockout_until: None,
            refused_at: None,
            submitted: None,
            retry: false,
        }
    }

    /// Whether the card states replace the password field.
    pub fn visible(&self) -> bool {
        self.phase != Phase::Idle && !self.use_password
    }
    /// Whether keys go to the PIN field.
    pub fn pin_active(&self) -> bool {
        self.visible() && self.phase == Phase::Pin
    }
    /// How many digits are typed (the dots drawn).
    pub fn digits(&self) -> usize {
        self.pin.chars().count()
    }
    /// Whether "Use password instead" is on the card: with the PIN prompt, the lockout and every error, never while reading or after success.
    pub fn link_visible(&self) -> bool {
        self.visible() && matches!(self.phase, Phase::Pin | Phase::Verifying | Phase::Lockout | Phase::Error(_))
    }
    /// Whether an error's action is "Try again" (a read can still be retried) rather than "Use password".
    pub fn can_retry(&self) -> bool {
        matches!(self.phase, Phase::Error(CardError::ReadFailed)) && self.read_failures < READ_RETRIES
    }
    /// Seconds left of the lockout, for the "0:NN" countdown.
    pub fn lockout_left(&self, now: Instant) -> Option<u64> {
        self.lockout_until.map(|t| t.saturating_duration_since(now).as_secs_f32().ceil() as u64)
    }
    /// Milliseconds since the last wrong PIN while the shake runs (180 ms).
    pub fn shake_ms(&self, now: Instant) -> Option<u128> {
        self.refused_at.map(|t| now.saturating_duration_since(t).as_millis()).filter(|ms| *ms < 180)
    }
    /// Seconds since the current phase began.
    pub fn phase_ms(&self, now: Instant) -> u128 {
        self.since.map_or(0, |t| now.saturating_duration_since(t).as_millis())
    }

    fn wipe_pin(&mut self) {
        let n = self.pin.len();
        self.pin.clear();
        self.pin.extend(std::iter::repeat('\0').take(n));
        self.pin.clear();
    }
    fn enter_phase(&mut self, p: Phase, now: Instant) {
        self.phase = p;
        self.since = Some(now);
        self.link_focus = false;
    }

    /// The hardware said something.
    pub fn apply(&mut self, e: CardEvent, now: Instant) -> Action {
        match e {
            CardEvent::Inserted => {
                self.wipe_pin();
                self.attempts_left = ATTEMPTS;
                self.lockout_until = None;
                self.read_done = None;
                if !self.use_password {
                    self.enter_phase(Phase::Reading, now);
                }
            }
            CardEvent::Removed => {
                // a partial PIN never outlives the card; the password field is back, and the next card starts with 3 attempts
                self.wipe_pin();
                self.submitted = None;
                self.read_done = None;
                self.use_password = false;
                self.attempts_left = ATTEMPTS;
                self.lockout_until = None;
                self.read_failures = 0;
                self.enter_phase(Phase::Idle, now);
            }
            CardEvent::Read(r) => {
                if self.phase == Phase::Reading {
                    self.read_done = Some(r);
                }
            }
            CardEvent::ReaderMissing => {
                // the backend only says so for a reader that was there before (a machine that never had one gets no warning)
                if !self.use_password {
                    self.wipe_pin();
                    self.enter_phase(Phase::Error(CardError::NoReader), now);
                }
            }
            CardEvent::PinAccepted => {
                if self.phase == Phase::Verifying {
                    self.wipe_pin();
                    self.enter_phase(Phase::Success, now);
                }
            }
            CardEvent::PinRefused => {
                if self.phase == Phase::Verifying {
                    self.wipe_pin();
                    self.attempts_left = self.attempts_left.saturating_sub(1);
                    self.refused_at = Some(now);
                    if self.attempts_left == 0 {
                        self.lockout_until = Some(now + LOCKOUT);
                        self.enter_phase(Phase::Lockout, now);
                    } else {
                        self.enter_phase(Phase::Pin, now);
                    }
                }
            }
        }
        Action::None
    }

    /// Time passes: the reading minimum ends, the success hold ends, the lockout ends.
    pub fn tick(&mut self, now: Instant) -> Action {
        match self.phase {
            Phase::Reading if self.since.is_some_and(|t| now.saturating_duration_since(t) >= READING_MIN) => {
                if let Some(r) = self.read_done.take() {
                    match r {
                        Ok(_) => {
                            self.read_failures = 0;
                            self.enter_phase(Phase::Pin, now);
                        }
                        Err(CardError::ReadFailed) => {
                            self.read_failures += 1;
                            self.enter_phase(Phase::Error(CardError::ReadFailed), now);
                        }
                        Err(e) => self.enter_phase(Phase::Error(e), now),
                    }
                }
            }
            Phase::Success if self.since.is_some_and(|t| now.saturating_duration_since(t) >= SUCCESS_HOLD) => {
                return Action::Unlock;
            }
            Phase::Lockout if self.lockout_until.is_some_and(|t| now >= t) => {
                self.attempts_left = ATTEMPTS;
                self.lockout_until = None;
                self.enter_phase(Phase::Pin, now);
            }
            _ => {}
        }
        Action::None
    }

    /// A digit typed into the PIN field; anything else is ignored. Reaching the maximum submits.
    pub fn type_char(&mut self, c: char, now: Instant) -> bool {
        if !self.pin_active() || !c.is_ascii_digit() || self.pin.len() >= PIN_MAX {
            return false;
        }
        self.pin.push(c);
        if self.pin.len() == PIN_MAX {
            self.submit(now);
        }
        true
    }
    pub fn backspace(&mut self) {
        if self.pin_active() {
            self.pin.pop();
        }
    }
    /// Enter: hand the PIN to the backend (if any digit is typed).
    pub fn submit(&mut self, now: Instant) {
        if self.pin_active() && !self.pin.is_empty() {
            self.submitted = Some(std::mem::take(&mut self.pin));
            self.enter_phase(Phase::Verifying, now);
        }
    }
    pub fn take_submitted(&mut self) -> Option<String> {
        self.submitted.take()
    }
    pub fn take_retry(&mut self) -> bool {
        std::mem::take(&mut self.retry)
    }

    /// "Use password instead", or Escape: the card is ignored until it is taken out.
    pub fn choose_password(&mut self, now: Instant) {
        if self.visible() && self.phase != Phase::Success {
            self.wipe_pin();
            self.use_password = true;
            self.enter_phase(Phase::Idle, now);
        }
    }
    /// Escape: reading and every error go back to the password field; the PIN field clears first.
    pub fn escape(&mut self, now: Instant) -> bool {
        match self.phase {
            Phase::Reading | Phase::Error(_) => {
                self.choose_password(now);
                true
            }
            Phase::Pin if self.digits() > 0 => {
                self.wipe_pin();
                true
            }
            _ => false,
        }
    }
    /// The error's action: retry the read, or fall back to the password.
    pub fn error_action(&mut self, now: Instant) {
        if self.can_retry() {
            self.retry = true;
            self.enter_phase(Phase::Reading, now);
        } else {
            self.choose_password(now);
        }
    }
    /// Tab to the link and back (it is the only other focus target).
    pub fn toggle_link_focus(&mut self) -> bool {
        if self.link_visible() {
            self.link_focus = !self.link_focus;
            true
        } else {
            false
        }
    }
    /// Enter or a click on whatever the focus is on; true when the card consumed it.
    pub fn activate(&mut self, now: Instant) -> bool {
        if !self.visible() {
            return false;
        }
        if self.link_focus {
            self.link_focus = false;
            self.choose_password(now);
            return true;
        }
        match self.phase {
            Phase::Pin => {
                self.submit(now);
                true
            }
            Phase::Error(_) => {
                self.error_action(now);
                true
            }
            _ => true,
        }
    }
    /// Forget everything (the lock began or ended).
    pub fn reset(&mut self) {
        self.wipe_pin();
        *self = Self::new();
    }
}

// ---- the shipped backend -------------------------------------------------------------------------------------------------------

/// What `pkcs11-tool --list-slots` says about the reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SlotState {
    /// No slot at all: no reader (or no pcscd).
    NoReader,
    /// A reader, no card in it.
    NoCard,
    /// A card is in a reader.
    Card,
}

/// Read `pkcs11-tool --list-slots`: a slot with a "token label" line has a card in it.
pub fn parse_slots(out: &str) -> SlotState {
    if out.contains("No slots") || !out.contains("Slot ") {
        return SlotState::NoReader;
    }
    if out.lines().any(|l| l.trim_start().starts_with("token label")) {
        SlotState::Card
    } else {
        SlotState::NoCard
    }
}

/// The certificate's SHA-256 fingerprint and expiry from `openssl x509 -noout -fingerprint -sha256 -enddate`.
pub fn parse_cert(out: &str) -> Option<(String, String)> {
    let fp = out.lines().find_map(|l| l.split_once("Fingerprint=").map(|(_, f)| f.trim().replace(':', "").to_lowercase()))?;
    let end = out.lines().find_map(|l| l.strip_prefix("notAfter="))?;
    Some((fp, openssl_date(end)?))
}

/// `Jan  1 00:00:00 2025 GMT` as `2025-01-01`.
pub fn openssl_date(s: &str) -> Option<String> {
    let mut it = s.split_whitespace();
    let month = it.next()?;
    let day: u32 = it.next()?.parse().ok()?;
    let _time = it.next()?;
    let year: u32 = it.next()?.parse().ok()?;
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let m = M.iter().position(|x| *x == month)? as u32 + 1;
    Some(format!("{year:04}-{m:02}-{day:02}"))
}

/// Whether a certificate that expires on `end` (YYYY-MM-DD) has expired on `today` (YYYY-MM-DD): the dates compare as text.
pub fn expired(end: &str, today: &str) -> bool {
    end < today
}

/// The fingerprints this device accepts, one SHA-256 (hex, colons optional) per line of `/etc/sankasi/smartcard-enrolled`.
pub fn enrolled(list: &str, fingerprint: &str) -> bool {
    list.lines().map(|l| l.trim().replace(':', "").to_lowercase()).any(|l| !l.is_empty() && !l.starts_with('#') && l == fingerprint)
}

/// Where the enrolled fingerprints are.
pub const ENROLLED_FILE: &str = "/etc/sankasi/smartcard-enrolled";
/// The PAM service for the PIN (pam_pkcs11): /etc/pam.d/sankasi-smartcard.
pub const PAM_SERVICE: &str = "sankasi-smartcard";

enum Job {
    Pin(String),
    Retry,
}

/// The shipped backend: a worker thread polls the reader every 2 s and checks PINs through PAM, so the compositor never waits on it.
pub struct Pkcs11Backend {
    jobs: Sender<Job>,
    events: Receiver<CardEvent>,
}

impl Pkcs11Backend {
    pub fn start(username: &str) -> Self {
        let (jtx, jrx) = mpsc::channel::<Job>();
        let (etx, erx) = mpsc::channel::<CardEvent>();
        let user = username.to_string();
        let _ = std::thread::Builder::new().name("smartcard".into()).spawn(move || worker(&user, jrx, etx));
        Self { jobs: jtx, events: erx }
    }
}

impl SmartCardBackend for Pkcs11Backend {
    fn poll(&mut self) -> Vec<CardEvent> {
        self.events.try_iter().collect()
    }
    fn submit_pin(&mut self, pin: String) {
        let _ = self.jobs.send(Job::Pin(pin));
    }
    fn retry_read(&mut self) {
        let _ = self.jobs.send(Job::Retry);
    }
}

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd).args(args).stdin(std::process::Stdio::null()).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn today() -> String {
    // local date from libc, as the lock clock does
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        format!("{:04}-{:02}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday)
    }
}

/// Read the card's certificate: its fingerprint, or why the card is no good.
fn read_card() -> Result<String, CardError> {
    let der = std::process::Command::new("pkcs11-tool")
        .args(["--read-object", "--type", "cert", "--id", "01"])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|_| CardError::ReadFailed)?;
    if !der.status.success() || der.stdout.is_empty() {
        return Err(CardError::ReadFailed);
    }
    let mut child = std::process::Command::new("openssl")
        .args(["x509", "-inform", "DER", "-noout", "-fingerprint", "-sha256", "-enddate"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .map_err(|_| CardError::ReadFailed)?;
    {
        use std::io::Write;
        let mut si = child.stdin.take().ok_or(CardError::ReadFailed)?;
        si.write_all(&der.stdout).map_err(|_| CardError::ReadFailed)?;
    }
    let out = child.wait_with_output().map_err(|_| CardError::ReadFailed)?;
    let (fp, end) = parse_cert(&String::from_utf8_lossy(&out.stdout)).ok_or(CardError::ReadFailed)?;
    if expired(&end, &today()) {
        return Err(CardError::Expired(end));
    }
    if !enrolled(&std::fs::read_to_string(ENROLLED_FILE).unwrap_or_default(), &fp) {
        return Err(CardError::Unknown);
    }
    Ok(fp)
}

fn worker(user: &str, jobs: Receiver<Job>, events: Sender<CardEvent>) {
    let mut last = SlotState::NoCard;
    let mut first = true;
    loop {
        // PIN checks and retries first, then the reader
        while let Ok(j) = jobs.try_recv() {
            match j {
                Job::Pin(pin) => {
                    let ok = super::pam_auth::authenticate_service(PAM_SERVICE, user, &pin).is_ok();
                    let _ = events.send(if ok { CardEvent::PinAccepted } else { CardEvent::PinRefused });
                }
                Job::Retry => {
                    let _ = events.send(CardEvent::Read(read_card()));
                }
            }
        }
        let now = run("pkcs11-tool", &["--list-slots"]).map(|o| parse_slots(&o)).unwrap_or(SlotState::NoReader);
        if now != last || first {
            match (&last, &now) {
                (_, SlotState::Card) => {
                    let _ = events.send(CardEvent::Inserted);
                    let _ = events.send(CardEvent::Read(read_card()));
                }
                (SlotState::Card, _) => {
                    let _ = events.send(CardEvent::Removed);
                }
                _ => {}
            }
            if now == SlotState::NoReader && !first {
                let _ = events.send(CardEvent::ReaderMissing);
            }
            last = now;
            first = false;
        }
        match jobs.recv_timeout(Duration::from_secs(2)) {
            Ok(Job::Pin(pin)) => {
                let ok = super::pam_auth::authenticate_service(PAM_SERVICE, user, &pin).is_ok();
                let _ = events.send(if ok { CardEvent::PinAccepted } else { CardEvent::PinRefused });
            }
            Ok(Job::Retry) => {
                let _ = events.send(CardEvent::Read(read_card()));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// The backend a lock screen starts with: the shipped one.
pub fn production_backend(username: &str) -> Box<dyn SmartCardBackend> {
    Box::new(Pkcs11Backend::start(username))
}

#[cfg(test)]
#[path = "smartcard_tests.rs"]
mod smartcard_tests;
