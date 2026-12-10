//! BL1856 / BL1857: the OS update flow of the Updates panel: Check, Download and Install with progress and cancel, then Restart now or
//! Restart later; the safety gates around Install; failures that leave the system unchanged.
//!
//! The flow is a state machine ([`Updater`]) between two traits: [`PackageKit`] (what PackageKit does: query, download, install,
//! cancel, trigger the offline update) and [`Host`] (the machine: battery, free space, logind, notifications, the restart state file
//! the top bar reads, the clipboard). The real implementations at the bottom talk to `pkcon`, UPower, `df`, `loginctl` and the
//! notification daemon; tests install fakes with [`install`]. Nothing here draws: `panels/updates.rs` asks [`with`] what to show.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_updates as su;
use std::cell::RefCell;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// Below this battery percentage, unplugged, Install is disabled (BL1857).
pub const MIN_BATTERY_PERCENT: u8 = 30;
/// Under this much free space on `/`, Install warns (BL1857).
pub const LOW_SPACE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// The restart-pending file the top bar reads (`$XDG_STATE_HOME/sankasi/restart-pending.json`), found through Settings' own environment
/// lookup so each test thread has its own.
pub fn restart_path() -> std::path::PathBuf {
    let base = crate::tenv::var("XDG_STATE_HOME")
        .ok()
        .filter(|b| !b.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(".local/state"));
    base.join("sankasi/restart-pending.json")
}

/// Is a restart pending according to that file?
pub fn restart_pending_file() -> bool {
    std::fs::read_to_string(restart_path()).map(|t| su::restart_pending_in(&t)).unwrap_or(false)
}

/// What the flow is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Checking,
    UpToDate,
    Available { count: u32, bytes: u64 },
    Downloading { percent: u8 },
    Downloaded,
    Installing { percent: u8 },
    /// Installed; `reboot_required` says whether a restart finishes the update.
    Installed { reboot_required: bool },
    /// A step failed with PackageKit's text; the system is unchanged and the step can be tried again.
    Failed { text: String, retry: Step },
}

/// The three PackageKit steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Check,
    Download,
    Install,
}

/// A button of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Check,
    Download,
    Install,
    Cancel,
    RestartNow,
    RestartLater,
    CopyDetails,
}

impl Button {
    pub fn label(self) -> &'static str {
        match self {
            Button::Check => "Check for updates",
            Button::Download => "Download",
            Button::Install => "Install",
            Button::Cancel => "Cancel",
            Button::RestartNow => "Restart now",
            Button::RestartLater => "Restart later",
            Button::CopyDetails => "Copy details",
        }
    }
}

/// What PackageKit reports while a step runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PkEvent {
    /// The update list (Check).
    Updates { packages: Vec<String>, bytes: u64 },
    Progress(u8),
    /// The step finished; for Install, whether the machine must restart.
    Done { reboot_required: bool },
    /// PackageKit's error text.
    Error(String),
    Cancelled,
}

/// The PackageKit side.
pub trait PackageKit {
    fn begin(&mut self, step: Step);
    /// Events since the last call.
    fn poll(&mut self) -> Vec<PkEvent>;
    fn cancel(&mut self);
    /// `org.freedesktop.PackageKit.Offline.Trigger`: prepare the offline update for the next boot (`action` = "reboot").
    fn offline_trigger(&mut self, action: &str) -> Result<(), String>;
}

/// The machine.
pub trait Host {
    /// (percent, on AC power or charging); None without a battery.
    fn battery(&self) -> Option<(u8, bool)>;
    fn free_root_bytes(&self) -> Option<u64>;
    /// logind's Reboot.
    fn logind_reboot(&mut self) -> Result<(), String>;
    fn notify(&mut self, summary: &str, body: &str, actions: &[(&str, &str)]);
    /// Write (Some) or clear (None) the restart-pending state the top bar reads.
    fn set_restart_pending(&mut self, packages: Option<&[String]>);
}

pub struct Updater {
    pub phase: Phase,
    pk: Box<dyn PackageKit>,
    host: Box<dyn Host>,
    packages: Vec<String>,
    bytes: u64,
    /// The Restart now / Restart later prompt is showing (Restart later hides it; the bar dot stays).
    prompt: bool,
    downloaded: bool,
    /// BL2488: when the restart countdown runs out (Restart now started it; Cancel stops it)
    restart_at: Option<std::time::Instant>,
    /// the whole seconds the panel last showed (a change redraws it)
    shown_remaining: Option<u64>,
    /// BL2571: a retry is running: each step that succeeds starts the next until the update is installed or something fails.
    retrying: bool,
}

/// BL2488: how long the machine waits after Restart now, so the person can still cancel.
pub const RESTART_COUNTDOWN: std::time::Duration = std::time::Duration::from_secs(30);

impl Updater {
    pub fn new(pk: Box<dyn PackageKit>, host: Box<dyn Host>) -> Self {
        Updater { phase: Phase::Idle, pk, host, packages: vec![], bytes: 0, prompt: false, downloaded: false, restart_at: None, shown_remaining: None, retrying: false }
    }

    /// A step is running (the main loop polls faster).
    pub fn busy(&self) -> bool {
        matches!(self.phase, Phase::Checking | Phase::Downloading { .. } | Phase::Installing { .. })
    }

    pub fn check(&mut self) {
        if self.busy() {
            return;
        }
        self.phase = Phase::Checking;
        self.downloaded = false;
        self.pk.begin(Step::Check);
    }

    pub fn download(&mut self) {
        if matches!(self.phase, Phase::Available { .. } | Phase::Failed { retry: Step::Download, .. }) {
            self.phase = Phase::Downloading { percent: 0 };
            self.pk.begin(Step::Download);
        }
    }

    /// The safety gate of Install: Err(reason) while Install is disabled (unplugged under 30 percent).
    pub fn install_gate(&self) -> Result<(), String> {
        match self.host.battery() {
            Some((p, on_ac)) if !on_ac && p < MIN_BATTERY_PERCENT => {
                Err(format!("Plug in to install: the battery is at {p}% and updates need {MIN_BATTERY_PERCENT}%"))
            }
            _ => Ok(()),
        }
    }

    /// A warning that does not block Install: under 2 GB free on `/`.
    pub fn space_warning(&self) -> Option<String> {
        let free = self.host.free_root_bytes()?;
        (free < LOW_SPACE_BYTES).then(|| format!("Only {:.1} GB free on /; updates need about 2 GB", free as f64 / 1e9))
    }

    /// BL2571 (Retry Update): run the failed step again and carry on to the end. From a failed step that step; from Downloaded the
    /// install; from Available the download; from Idle (a fresh start after the failure) a new check. Ok(the step started); Err(reason)
    /// when something is already running, there is nothing to retry or the install gate refuses.
    pub fn retry(&mut self) -> Result<Step, String> {
        if self.busy() {
            return Err("An update step is already running".into());
        }
        let step = match &self.phase {
            Phase::Failed { retry, .. } => *retry,
            Phase::Downloaded => Step::Install,
            Phase::Available { .. } => Step::Download,
            Phase::Idle => Step::Check,
            Phase::UpToDate | Phase::Installed { .. } => return Err("Nothing to retry: the system is up to date".into()),
            Phase::Checking | Phase::Downloading { .. } | Phase::Installing { .. } => unreachable!("busy"),
        };
        self.retrying = true;
        // the notification centre's item shows its button in progress
        mark_retrying();
        match step {
            Step::Check => self.check(),
            Step::Download => self.download(),
            Step::Install => {
                if let Err(e) = self.install() {
                    self.retrying = false;
                    return Err(e);
                }
            }
        }
        Ok(step)
    }

    /// Start the install; Err(reason) when a gate refuses (nothing is started).
    pub fn install(&mut self) -> Result<(), String> {
        if !self.can_install() {
            return Ok(());
        }
        self.install_gate()?;
        self.phase = Phase::Installing { percent: 0 };
        self.pk.begin(Step::Install);
        Ok(())
    }

    fn can_install(&self) -> bool {
        matches!(self.phase, Phase::Downloaded | Phase::Failed { retry: Step::Install, .. })
    }

    pub fn cancel(&mut self) {
        if matches!(self.phase, Phase::Downloading { .. } | Phase::Installing { .. } | Phase::Checking) {
            self.pk.cancel();
        }
    }

    /// Restart now (BL2488): start the countdown. When it runs out PackageKit prepares the offline update and logind reboots; Cancel
    /// stops it and nothing has happened.
    pub fn restart_now(&mut self) -> Result<(), String> {
        self.restart_now_at(std::time::Instant::now())
    }

    pub fn restart_now_at(&mut self, now: std::time::Instant) -> Result<(), String> {
        if !matches!(self.phase, Phase::Installed { reboot_required: true }) || self.restart_at.is_some() {
            return Ok(());
        }
        self.restart_at = Some(now + RESTART_COUNTDOWN);
        Ok(())
    }

    /// Cancel the restart countdown (the update stays installed, the restart pending). True when one was running.
    pub fn cancel_restart(&mut self) -> bool {
        self.shown_remaining = None;
        self.restart_at.take().is_some()
    }

    /// Whole seconds left of the countdown at `now` (None when none runs).
    pub fn restart_remaining_at(&self, now: std::time::Instant) -> Option<u64> {
        self.restart_at.map(|t| {
            let left = t.saturating_duration_since(now);
            left.as_secs() + u64::from(left.subsec_nanos() > 0)
        })
    }

    pub fn restart_counting(&self) -> bool {
        self.restart_at.is_some()
    }

    /// Advance the countdown to `now`: when it has run out the offline update is prepared and logind is asked to reboot, once.
    /// Returns Err when either step is refused (the countdown is over and the restart stays pending).
    pub fn restart_tick(&mut self, now: std::time::Instant) -> Result<bool, String> {
        match self.restart_at {
            Some(t) if now >= t => {
                self.restart_at = None;
                self.pk.offline_trigger("reboot")?;
                self.host.logind_reboot()?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub fn restart_later(&mut self) {
        self.prompt = false;
    }

    /// Drain PackageKit's events; true when anything changed (redraw).
    pub fn poll(&mut self) -> bool {
        let events = self.pk.poll();
        let mut changed = !events.is_empty();
        // BL2488: the countdown ticks with the panel: a new second is a redraw, the end is the reboot
        let now = std::time::Instant::now();
        let remaining = self.restart_remaining_at(now);
        if remaining != self.shown_remaining {
            self.shown_remaining = remaining;
            changed = true;
        }
        match self.restart_tick(now) {
            Ok(true) => changed = true,
            Ok(false) => {}
            Err(e) => {
                log::warn!("BL2488: the restart did not start: {e}");
                changed = true;
            }
        }
        for e in events {
            self.on_event(e);
        }
        changed
    }

    fn on_event(&mut self, e: PkEvent) {
        if matches!(e, PkEvent::Cancelled | PkEvent::Error(_)) {
            self.retrying = false;
        }
        let phase = self.phase.clone();
        match (phase, e) {
            (Phase::Checking, PkEvent::Updates { packages, bytes }) => {
                self.bytes = bytes;
                self.packages = packages;
            }
            (Phase::Checking, PkEvent::Done { .. }) => {
                self.phase = if self.packages.is_empty() { Phase::UpToDate } else { Phase::Available { count: self.packages.len() as u32, bytes: self.bytes } };
                if self.retrying && matches!(self.phase, Phase::Available { .. }) {
                    self.download();
                } else {
                    self.retrying = false;
                }
            }
            (Phase::Downloading { .. }, PkEvent::Progress(p)) => self.phase = Phase::Downloading { percent: p.min(100) },
            (Phase::Installing { .. }, PkEvent::Progress(p)) => self.phase = Phase::Installing { percent: p.min(100) },
            (Phase::Downloading { .. }, PkEvent::Done { .. }) => {
                self.downloaded = true;
                self.phase = Phase::Downloaded;
                if self.retrying && self.install().is_err() {
                    self.retrying = false;
                }
            }
            (Phase::Installing { .. }, PkEvent::Done { reboot_required }) => {
                self.phase = Phase::Installed { reboot_required };
                self.retrying = false;
                // BL2571: an update installed: the failed-update item clears
                clear_failure();
                if reboot_required {
                    self.prompt = true;
                    let pkgs = self.packages.clone();
                    self.host.set_restart_pending(Some(&pkgs));
                    self.host.notify(
                        "Restart to finish updating",
                        "Your updates are installed. Restart to finish.",
                        &[("restart-now", "Restart")],
                    );
                } else {
                    self.host.set_restart_pending(None);
                }
            }
            // a cancelled step goes back to where it started from
            (Phase::Checking, PkEvent::Cancelled) => self.phase = Phase::Idle,
            (Phase::Downloading { .. }, PkEvent::Cancelled) => self.phase = Phase::Available { count: self.packages.len() as u32, bytes: self.bytes },
            (Phase::Installing { .. }, PkEvent::Cancelled) => self.phase = Phase::Downloaded,
            (Phase::Checking, PkEvent::Error(text)) => self.phase = Phase::Failed { text, retry: Step::Check },
            (Phase::Downloading { .. }, PkEvent::Error(text)) => {
                record_failure(&text);
                self.phase = Phase::Failed { text, retry: Step::Download }
            }
            (Phase::Installing { .. }, PkEvent::Error(text)) => {
                record_failure(&text);
                self.phase = Phase::Failed { text, retry: Step::Install }
            }
            _ => {}
        }
    }

    /// PackageKit's error text of the failed step.
    pub fn failure_text(&self) -> Option<&str> {
        match &self.phase {
            Phase::Failed { text, .. } => Some(text),
            _ => None,
        }
    }

    /// The failed step's text for the clipboard ("Copy details").
    pub fn failure_details(&self) -> Option<String> {
        match &self.phase {
            Phase::Failed { text, retry } => Some(format!("Sankasi OS update failed during {:?}.\nPackageKit: {text}\nThe system was left unchanged.", retry)),
            _ => None,
        }
    }

    /// The failed step in plain words for the panel (BL4902); "Copy details" keeps the raw text.
    pub fn failure_summary_text(text: &str, step: Step) -> String {
        failure_plain(text, step)
    }

    pub fn progress(&self) -> Option<u8> {
        match self.phase {
            Phase::Downloading { percent } | Phase::Installing { percent } => Some(percent),
            _ => None,
        }
    }

    pub fn restart_pending(&self) -> bool {
        matches!(self.phase, Phase::Installed { reboot_required: true })
    }

    pub fn status(&self) -> String {
        match &self.phase {
            Phase::Idle => "Check for available updates.".into(),
            Phase::Checking => "Checking for updates…".into(),
            Phase::UpToDate => "Sankasi OS is up to date.".into(),
            Phase::Available { count, bytes } => format!("{} update{} available ({})", count, if *count == 1 { "" } else { "s" }, su::format_size(*bytes)),
            Phase::Downloading { percent } => format!("Downloading updates… {percent}%"),
            Phase::Downloaded => "Updates downloaded and ready to install.".into(),
            Phase::Installing { percent } => format!("Installing updates… {percent}%"),
            Phase::Installed { reboot_required: true } if self.restart_at.is_some() => {
                let n = self.restart_remaining_at(std::time::Instant::now()).unwrap_or(0);
                format!("Restarting in {n} second{}. Cancel to stay.", if n == 1 { "" } else { "s" })
            }
            Phase::Installed { reboot_required: true } if self.prompt => "Updates installed. Restart to finish.".into(),
            Phase::Installed { reboot_required: true } => "Updates installed. A restart is pending.".into(),
            Phase::Installed { .. } => "Updates installed. No restart needed.".into(),
            Phase::Failed { text, retry } => failure_plain(text, *retry),
        }
    }

    /// The buttons the panel shows now, with whether each is enabled and, when it is not, why.
    pub fn buttons(&self) -> Vec<(Button, bool, Option<String>)> {
        let gate = self.install_gate();
        let install = || (Button::Install, gate.is_ok(), gate.clone().err());
        match &self.phase {
            Phase::Idle | Phase::UpToDate | Phase::Checking => vec![(Button::Check, !self.busy(), None)],
            Phase::Available { .. } => vec![(Button::Download, true, None), (Button::Check, true, None)],
            Phase::Downloading { .. } => vec![(Button::Cancel, true, None)],
            Phase::Downloaded => vec![install()],
            Phase::Installing { .. } => vec![(Button::Cancel, true, None)],
            Phase::Installed { reboot_required: true } if self.restart_at.is_some() => vec![(Button::Cancel, true, None)],
            Phase::Installed { reboot_required: true } if self.prompt => vec![(Button::RestartNow, true, None), (Button::RestartLater, true, None)],
            Phase::Installed { reboot_required: true } => vec![(Button::RestartNow, true, None)],
            Phase::Installed { .. } => vec![(Button::Check, true, None)],
            Phase::Failed { retry, .. } => {
                let first = match retry {
                    Step::Install => install(),
                    Step::Download => (Button::Download, true, None),
                    Step::Check => (Button::Check, true, None),
                };
                vec![first, (Button::CopyDetails, true, None)]
            }
        }
    }
}

// ---- the one Updater the panel uses -----------------------------------------------------------------------------------------

thread_local! { static UPDATER: RefCell<Option<Updater>> = const { RefCell::new(None) }; }

/// Install an updater (tests: with fakes). The real one is created on first use.
pub fn install(u: Updater) {
    UPDATER.with(|c| *c.borrow_mut() = Some(u));
}

pub fn reset() {
    UPDATER.with(|c| *c.borrow_mut() = None);
}

pub fn with<R>(f: impl FnOnce(&mut Updater) -> R) -> R {
    UPDATER.with(|c| {
        let mut c = c.borrow_mut();
        let u = c.get_or_insert_with(|| Updater::new(Box::new(RealPackageKit::default()), Box::new(RealHost)));
        f(u)
    })
}

// BL2571: an update step failed: the notification centre's failed-update item takes the version, the errno PackageKit's text names and the
// time (`sankasi-system-errors`).
#[cfg(test)]
thread_local! {
    /// Tests that look at the failed-update record switch this on (and point `XDG_STATE_HOME` at a temporary directory); every other test
    /// leaves the real state directory alone.
    pub(crate) static RECORD_FAILURES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Where the failed-update record is (`$XDG_STATE_HOME/sankasi/update-failure.json`), by the settings environment lookup.
pub fn failure_path() -> std::path::PathBuf {
    let base = crate::tenv::var("XDG_STATE_HOME")
        .ok()
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| crate::tenv::var("HOME").ok().map(|h| std::path::PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("sankasi/update-failure.json")
}

fn touches_record() -> bool {
    #[cfg(test)]
    {
        RECORD_FAILURES.with(|r| r.get())
    }
    #[cfg(not(test))]
    {
        true
    }
}

fn clear_failure() {
    if touches_record() {
        sankasi_system_errors::failed_update::reset_saved(&failure_path());
    }
}

fn mark_retrying() {
    if touches_record() {
        sankasi_system_errors::failed_update::begin_retry_saved(&failure_path());
    }
}

/// BL4902: a failure in short everyday words with the next step, not PackageKit's raw text.
/// The raw text stays behind "Copy details" (failure_details).
fn failure_plain(_text: &str, step: Step) -> String {
    let where_ = match step {
        Step::Check => "while checking for updates",
        Step::Download => "while downloading the updates",
        Step::Install => "while installing the updates",
    };
    format!("The update stopped {}. Nothing was changed on your system - you can try again.", where_)
}

fn record_failure(text: &str) {
    if !touches_record() {
        return;
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    sankasi_system_errors::failed_update::record_saved(&failure_path(), &sankasi_system_errors::failed_update::target_version(), sankasi_system_errors::failed_update::errno_from_text(text), now);
}

/// BL2571: Retry Update (the failed-update notification's button, `sankasi-settings --retry-update`).
pub fn retry() -> Result<Step, String> {
    with(|u| u.retry())
}

/// BL2571: Settings > Updates > reset: clear the failed-update item. True when there was one.
pub fn reset_failure() -> bool {
    sankasi_system_errors::failed_update::reset_saved(&failure_path())
}

/// Drain PackageKit's events (the main loop calls this); true when the panel must redraw.
pub fn poll() -> bool {
    with(|u| u.poll())
}

/// Perform a button; Ok(message) for the action log, Err(reason) when refused. `CopyDetails` returns the text to copy.
pub fn press(b: Button) -> Result<String, String> {
    with(|u| match b {
        Button::Check => {
            u.check();
            Ok("update check".into())
        }
        Button::Download => {
            u.download();
            Ok("update download".into())
        }
        Button::Install => u.install().map(|_| "update install".into()),
        Button::Cancel => {
            if u.cancel_restart() {
                return Ok("restart cancelled".into());
            }
            u.cancel();
            Ok("update cancelled".into())
        }
        Button::RestartNow => u.restart_now().map(|_| "restart".into()),
        Button::RestartLater => {
            u.restart_later();
            Ok("restart later".into())
        }
        Button::CopyDetails => u.failure_details().ok_or_else(|| "nothing to copy".into()),
    })
}

// ---- the real implementations -----------------------------------------------------------------------------------------------

/// PackageKit over D-Bus (org.freedesktop.PackageKit): each step is one transaction run on its own thread and sent as events. Check
/// is GetUpdates, Download and Install are UpdatePackages (only-download or only-trusted) on the packages GetUpdates names; progress
/// is the transaction's Percentage and the error text is PackageKit's ErrorCode. BL2159 runs it against a dbusmock PackageKit.
#[derive(Default)]
pub struct RealPackageKit {
    rx: Option<Receiver<PkEvent>>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    step: Option<Step>,
}

impl PackageKit for RealPackageKit {
    fn begin(&mut self, step: Step) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.step = Some(step);
        self.cancel.store(false, std::sync::atomic::Ordering::SeqCst);
        let cancel = self.cancel.clone();
        // the bus to use is the system bus; a test names a private one (read here: the thread has no per-thread test environment)
        #[cfg(test)]
        let address = crate::tenv::var("SANKASI_TEST_PACKAGEKIT_BUS").ok();
        #[cfg(not(test))]
        let address: Option<String> = None;
        std::thread::spawn(move || run_step(step, address, tx, cancel));
    }

    fn poll(&mut self) -> Vec<PkEvent> {
        let mut out = vec![];
        if let Some(rx) = &self.rx {
            loop {
                match rx.try_recv() {
                    Ok(e) => out.push(e),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.rx = None;
                        break;
                    }
                }
            }
        }
        out
    }

    fn cancel(&mut self) {
        self.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    fn offline_trigger(&mut self, action: &str) -> Result<(), String> {
        let out = crate::service_cli::command("pkcon").args(["offline-trigger", action]).output().map_err(|e| format!("Could not apply the update setting: {}. Try again after restarting.", e))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

const PK: &str = "org.freedesktop.PackageKit";
const PK_ROOT: &str = "/org/freedesktop/PackageKit";
const PK_TX: &str = "org.freedesktop.PackageKit.Transaction";
/// PkTransactionFlagEnum: only trusted packages / only download.
const FLAG_ONLY_TRUSTED: u64 = 1 << 0;
const FLAG_ONLY_DOWNLOAD: u64 = 1 << 2;
/// PkExitEnum
const EXIT_SUCCESS: u32 = 1;
const EXIT_CANCELLED: u32 = 3;

fn run_step(step: Step, address: Option<String>, tx: mpsc::Sender<PkEvent>, cancel: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
        let _ = tx.send(PkEvent::Error("could not start".into()));
        return;
    };
    let result = runtime.block_on(pk_step(step, address, &tx, &cancel));
    match result {
        Ok(()) => {}
        // PackageKit cannot be asked on this machine: the update list falls back to apt's, as before
        Err(PkFail::Unreachable(why)) if step == Step::Check => match su::read_upgradable() {
            Some(items) => {
                let bytes = items.iter().map(|i| i.download_bytes).sum();
                let _ = tx.send(PkEvent::Updates { packages: items.into_iter().map(|i| i.package).collect(), bytes });
                let _ = tx.send(PkEvent::Done { reboot_required: false });
            }
            None => {
                let _ = tx.send(PkEvent::Error(format!("could not read the list of updates ({why})")));
            }
        },
        Err(PkFail::Unreachable(why)) | Err(PkFail::Failed(why)) => {
            let _ = tx.send(PkEvent::Error(why));
        }
    }
}

enum PkFail {
    Unreachable(String),
    Failed(String),
}

async fn pk_transaction<'a>(conn: &'a zbus::Connection) -> Result<zbus::Proxy<'a>, PkFail> {
    let root = zbus::Proxy::new(conn, PK, PK_ROOT, PK).await.map_err(|e| PkFail::Unreachable(e.to_string()))?;
    let path: zbus::zvariant::OwnedObjectPath = root.call("CreateTransaction", &()).await.map_err(|e| PkFail::Unreachable(e.to_string()))?;
    zbus::Proxy::new(conn, PK, path, PK_TX).await.map_err(|e| PkFail::Unreachable(e.to_string()))
}

/// The package ids PackageKit offers as updates, with their "name-version" display text.
async fn pk_updates(conn: &zbus::Connection) -> Result<Vec<(String, String)>, PkFail> {
    use futures_util::StreamExt;
    let t = pk_transaction(conn).await?;
    let mut signals = t.receive_all_signals().await.map_err(|e| PkFail::Unreachable(e.to_string()))?;
    let _: () = t.call("GetUpdates", &(0u64,)).await.map_err(|e| PkFail::Failed(e.to_string()))?;
    let mut found = Vec::new();
    let mut error = None;
    while let Some(msg) = signals.next().await {
        match msg.header().member().map(|m| m.as_str().to_string()).as_deref() {
            Some("Package") => {
                if let Ok((_info, id, _summary)) = msg.body().deserialize::<(u32, String, String)>() {
                    let mut p = id.split(';');
                    let (name, version) = (p.next().unwrap_or(""), p.next().unwrap_or(""));
                    found.push((id.clone(), format!("{name}-{version}")));
                }
            }
            Some("ErrorCode") => error = msg.body().deserialize::<(u32, String)>().ok().map(|(_, d)| d),
            Some("Finished") => break,
            _ => {}
        }
    }
    match error {
        Some(e) => Err(PkFail::Failed(e)),
        None => Ok(found),
    }
}

async fn pk_step(step: Step, address: Option<String>, tx: &mpsc::Sender<PkEvent>, cancel: &std::sync::atomic::AtomicBool) -> Result<(), PkFail> {
    use futures_util::StreamExt;
    use std::sync::atomic::Ordering;
    let conn = match &address {
        Some(a) => zbus::connection::Builder::address(a.as_str()).map_err(|e| PkFail::Unreachable(e.to_string()))?.build().await,
        None => zbus::Connection::system().await,
    }
    .map_err(|e| PkFail::Unreachable(e.to_string()))?;
    let updates = pk_updates(&conn).await?;
    if step == Step::Check {
        let _ = tx.send(PkEvent::Updates { packages: updates.into_iter().map(|(_, n)| n).collect(), bytes: 0 });
        let _ = tx.send(PkEvent::Done { reboot_required: false });
        return Ok(());
    }
    if updates.is_empty() {
        let _ = tx.send(PkEvent::Done { reboot_required: false });
        return Ok(());
    }
    let t = pk_transaction(&conn).await?;
    let mut signals = t.receive_all_signals().await.map_err(|e| PkFail::Unreachable(e.to_string()))?;
    let mut percent = t.receive_property_changed::<u32>("Percentage").await;
    let flags = if step == Step::Download { FLAG_ONLY_DOWNLOAD } else { FLAG_ONLY_TRUSTED };
    let ids: Vec<String> = updates.into_iter().map(|(id, _)| id).collect();
    let _: () = t.call("UpdatePackages", &(flags, ids)).await.map_err(|e| PkFail::Failed(e.to_string()))?;
    let mut last_error = String::new();
    let mut cancelled = false;
    let mut tick = tokio::time::interval(std::time::Duration::from_millis(100));
    loop {
        tokio::select! {
            Some(msg) = signals.next() => match msg.header().member().map(|m| m.as_str().to_string()).as_deref() {
                Some("ErrorCode") => {
                    if let Ok((_, details)) = msg.body().deserialize::<(u32, String)>() {
                        last_error = details;
                    }
                }
                Some("Finished") => {
                    let exit = msg.body().deserialize::<(u32, u32)>().map(|(e, _)| e).unwrap_or(0);
                    let _ = if exit == EXIT_CANCELLED || cancelled {
                        tx.send(PkEvent::Cancelled)
                    } else if exit == EXIT_SUCCESS {
                        tx.send(PkEvent::Done { reboot_required: step == Step::Install && su::reboot_required().is_some() })
                    } else {
                        tx.send(PkEvent::Error(if last_error.is_empty() { "PackageKit failed without a message".into() } else { last_error.clone() }))
                    };
                    return Ok(());
                }
                _ => {}
            },
            Some(change) = percent.next() => {
                if let Ok(p) = change.get().await {
                    if p <= 100 {
                        let _ = tx.send(PkEvent::Progress(p as u8));
                    }
                }
            }
            _ = tick.tick() => {
                if cancel.load(Ordering::SeqCst) && !cancelled {
                    cancelled = true;
                    let _: Result<(), _> = t.call("Cancel", &()).await;
                }
            }
        }
    }
}

/// The percentage in a line of pkcon's plain output ("Percentage: 42", "42%", "... (42%)").
pub fn parse_percent(line: &str) -> Option<u8> {
    let l = line.trim();
    if let Some(rest) = l.strip_prefix("Percentage:") {
        return rest.trim().trim_end_matches('%').parse().ok();
    }
    let idx = l.rfind('%')?;
    let digits: String = l[..idx].chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
    digits.parse().ok()
}

/// The machine: UPower through `upower`, free space through `df`, logind through `loginctl`, the notification daemon's socket, the
/// restart-pending state file the bar reads.
pub struct RealHost;

impl Host for RealHost {
    fn battery(&self) -> Option<(u8, bool)> {
        let out = std::process::Command::new("upower").args(["-i", "/org/freedesktop/UPower/devices/DisplayDevice"]).output().ok()?;
        parse_upower(&String::from_utf8_lossy(&out.stdout))
    }

    fn free_root_bytes(&self) -> Option<u64> {
        let out = std::process::Command::new("df").args(["-B1", "--output=avail", "/"]).output().ok()?;
        String::from_utf8_lossy(&out.stdout).lines().nth(1)?.trim().parse().ok()
    }

    fn logind_reboot(&mut self) -> Result<(), String> {
        let out = std::process::Command::new("loginctl").arg("reboot").output().map_err(|e| format!("The restart could not be started: {}. Try restarting from the power menu.", e))?;
        if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
    }

    fn notify(&mut self, summary: &str, body: &str, actions: &[(&str, &str)]) {
        let _ = su::notify::post("Sankasi Updates", "system-software-update", summary, body, actions);
    }

    fn set_restart_pending(&mut self, packages: Option<&[String]>) {
        let _ = su::write_restart_pending(&restart_path(), packages);
    }
}

/// (percentage, on AC or charging) from `upower -i` of the display device; None when it is not a battery.
pub fn parse_upower(text: &str) -> Option<(u8, bool)> {
    let mut percent = None;
    let mut state = String::new();
    let mut present = true;
    for line in text.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("percentage:") {
            percent = v.trim().trim_end_matches('%').parse::<f32>().ok().map(|p| p.round() as u8);
        } else if let Some(v) = l.strip_prefix("state:") {
            state = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("present:") {
            present = v.trim() == "yes";
        }
    }
    if !present {
        return None;
    }
    let p = percent?;
    Some((p, state != "discharging" && state != "pending-discharge"))
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A scripted PackageKit: each `begin(step)` queues that step's script; `poll` hands the queued events out.
    pub struct FakePk {
        pub log: Rc<RefCell<Vec<String>>>,
        pub scripts: Rc<RefCell<std::collections::HashMap<&'static str, Vec<PkEvent>>>>,
        pub queue: Vec<PkEvent>,
    }
    impl PackageKit for FakePk {
        fn begin(&mut self, step: Step) {
            let key = match step {
                Step::Check => "check",
                Step::Download => "download",
                Step::Install => "install",
            };
            self.log.borrow_mut().push(format!("pk:{key}"));
            self.queue = self.scripts.borrow().get(key).cloned().unwrap_or_default();
        }
        fn poll(&mut self) -> Vec<PkEvent> {
            if self.queue.is_empty() { vec![] } else { vec![self.queue.remove(0)] }
        }
        fn cancel(&mut self) {
            self.log.borrow_mut().push("pk:cancel".into());
            self.queue = vec![PkEvent::Cancelled];
        }
        fn offline_trigger(&mut self, action: &str) -> Result<(), String> {
            self.log.borrow_mut().push(format!("pk:offline-trigger:{action}"));
            Ok(())
        }
    }

    pub struct FakeHost {
        pub log: Rc<RefCell<Vec<String>>>,
        pub battery: Rc<RefCell<Option<(u8, bool)>>>,
        pub free: Rc<RefCell<Option<u64>>>,
        pub notifications: Rc<RefCell<Vec<(String, String, Vec<(String, String)>)>>>,
    }
    impl Host for FakeHost {
        fn battery(&self) -> Option<(u8, bool)> {
            *self.battery.borrow()
        }
        fn free_root_bytes(&self) -> Option<u64> {
            *self.free.borrow()
        }
        fn logind_reboot(&mut self) -> Result<(), String> {
            self.log.borrow_mut().push("logind:reboot".into());
            Ok(())
        }
        fn notify(&mut self, summary: &str, body: &str, actions: &[(&str, &str)]) {
            self.notifications.borrow_mut().push((summary.into(), body.into(), actions.iter().map(|(k, l)| (k.to_string(), l.to_string())).collect()));
        }
        fn set_restart_pending(&mut self, packages: Option<&[String]>) {
            self.log.borrow_mut().push(format!("restart-pending:{}", packages.map_or("clear".to_string(), |p| p.join(","))));
            let _ = su::write_restart_pending(&restart_path(), packages);
        }
    }

    /// The fakes and the handles a test keeps to steer and read them.
    pub struct Rig {
        pub log: Rc<RefCell<Vec<String>>>,
        pub scripts: Rc<RefCell<std::collections::HashMap<&'static str, Vec<PkEvent>>>>,
        pub battery: Rc<RefCell<Option<(u8, bool)>>>,
        pub free: Rc<RefCell<Option<u64>>>,
        pub notifications: Rc<RefCell<Vec<(String, String, Vec<(String, String)>)>>>,
    }

    pub fn rig() -> (Updater, Rig) {
        let log = Rc::new(RefCell::new(vec![]));
        let scripts = Rc::new(RefCell::new(std::collections::HashMap::new()));
        let battery = Rc::new(RefCell::new(Some((80u8, true))));
        let free = Rc::new(RefCell::new(Some(50u64 * 1024 * 1024 * 1024)));
        let notifications = Rc::new(RefCell::new(vec![]));
        let u = Updater::new(
            Box::new(FakePk { log: log.clone(), scripts: scripts.clone(), queue: vec![] }),
            Box::new(FakeHost { log: log.clone(), battery: battery.clone(), free: free.clone(), notifications: notifications.clone() }),
        );
        (u, Rig { log, scripts, battery, free, notifications })
    }

    /// The scripts of a normal run: 3 updates, a download with progress, an install that needs a restart.
    pub fn happy_scripts(rig: &Rig, reboot_required: bool) {
        let mut s = rig.scripts.borrow_mut();
        s.insert("check", vec![PkEvent::Updates { packages: vec!["sankasi-core".into(), "libc6".into(), "openssl".into()], bytes: 42_000_000 }, PkEvent::Done { reboot_required: false }]);
        s.insert("download", vec![PkEvent::Progress(40), PkEvent::Progress(100), PkEvent::Done { reboot_required: false }]);
        s.insert("install", vec![PkEvent::Progress(55), PkEvent::Done { reboot_required }]);
    }
}
