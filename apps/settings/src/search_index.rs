//! BL1680 / BL2006 / BL2007 / BL2008 (docs/design/settings-host.md sections 6 and 10 row 6): the search index client. The index lives
//! outside the window; this module is Settings' side of it: whether it answers (the bus name has an owner), how it is retried when it
//! is gone, and how a slow query is kept off the UI. While it does not answer the search field says "Search unavailable" with a Retry;
//! every pane stays browsable; results return by themselves.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

/// What the search field shows while the index is not answering.
pub const UNAVAILABLE_TEXT: &str = "Search unavailable";
/// The index service's well-known name on the session bus.
pub const INDEX_NAME: &str = "org.sankasi.SettingsIndex1";

thread_local! {
    static UP: Cell<bool> = const { Cell::new(true) };
}

/// Whether the index process is answering now.
pub fn available() -> bool {
    UP.with(|u| u.get())
}

/// The index client's report: the process went away (`false`) or answers again (`true`).
pub fn set_available(up: bool) {
    UP.with(|u| u.set(up));
}

// ---- BL2007: retry with a backoff ---------------------------------------------------------------------------------------------

/// The waits between retries once the index has vanished: 1, 2, 4 seconds, then 30 for ever (never faster, never a busy loop).
pub const RETRY_STEPS: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(4)];
pub const RETRY_CAP: Duration = Duration::from_secs(30);
/// While the index is up it is looked at this often (so a vanish is seen within half a second).
pub const WATCH_EVERY: Duration = Duration::from_millis(200);

pub fn retry_delay(attempt: usize) -> Duration {
    RETRY_STEPS.get(attempt).copied().unwrap_or(RETRY_CAP)
}

/// The bus, as far as the client needs it: does the index name have an owner?
pub trait Bus {
    fn has_owner(&self) -> Result<bool, String>;
}

/// The client's logic on an injected clock: [`IndexClient::step`] looks at the bus when it is due and says whether availability changed.
#[derive(Debug)]
pub struct IndexClient {
    up: bool,
    seen_owner: bool,
    attempt: usize,
    next_at: Instant,
    closed: bool,
    /// How many retry probes were made since the index vanished (tests).
    pub retries: u32,
}

impl IndexClient {
    pub fn new(now: Instant) -> IndexClient {
        IndexClient { up: true, seen_owner: false, attempt: 0, next_at: now, closed: false, retries: 0 }
    }

    pub fn is_up(&self) -> bool {
        self.up
    }

    /// Settings closed: no more looking, no more retries.
    pub fn close(&mut self) {
        self.closed = true;
    }

    /// When the next probe is due (None once closed).
    pub fn next_probe(&self) -> Option<Instant> {
        (!self.closed).then_some(self.next_at)
    }

    fn vanished(&mut self, now: Instant) {
        self.up = false;
        self.attempt = 0;
        self.next_at = now + retry_delay(0);
    }

    /// Look at the bus if a probe is due. `Some(up)` when availability changed. An index that was never seen on the bus is the in-process
    /// one: its absence is not a vanish.
    pub fn step(&mut self, now: Instant, bus: &dyn Bus) -> Option<bool> {
        if self.closed || now < self.next_at {
            return None;
        }
        if self.up {
            self.next_at = now + WATCH_EVERY;
            match bus.has_owner() {
                Ok(true) => {
                    self.seen_owner = true;
                    None
                }
                _ if !self.seen_owner => None,
                _ => {
                    self.vanished(now);
                    Some(false)
                }
            }
        } else {
            self.retries += 1;
            match bus.has_owner() {
                Ok(true) => {
                    self.up = true;
                    self.attempt = 0;
                    self.next_at = now + WATCH_EVERY;
                    Some(true)
                }
                _ => {
                    self.attempt += 1;
                    self.next_at = now + retry_delay(self.attempt);
                    None
                }
            }
        }
    }
}

// ---- BL2006: the real watcher on the session bus --------------------------------------------------------------------------------

struct ZbusBus {
    connection: Option<zbus::Connection>,
    address: Option<String>,
    runtime: tokio::runtime::Runtime,
}

impl ZbusBus {
    fn connect(&mut self) -> Result<(), String> {
        if self.connection.is_some() {
            return Ok(());
        }
        let conn = self.runtime.block_on(async {
            match &self.address {
                Some(a) => zbus::connection::Builder::address(a.as_str()).map_err(|e| e.to_string())?.build().await.map_err(|e| e.to_string()),
                None => zbus::Connection::session().await.map_err(|e| e.to_string()),
            }
        })?;
        self.connection = Some(conn);
        Ok(())
    }
}

impl Bus for std::cell::RefCell<ZbusBus> {
    fn has_owner(&self) -> Result<bool, String> {
        let mut b = self.borrow_mut();
        b.connect()?;
        let conn = b.connection.clone().unwrap();
        let r = b.runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(2), async {
                let proxy = zbus::fdo::DBusProxy::new(&conn).await.map_err(|e| e.to_string())?;
                let name = zbus::names::BusName::try_from(INDEX_NAME).map_err(|e| e.to_string())?;
                proxy.name_has_owner(name).await.map_err(|e| e.to_string())
            })
            .await
            .map_err(|_| "the bus did not answer".to_string())?
        });
        if r.is_err() {
            b.connection = None; // reconnect on the next probe
        }
        r
    }
}

/// The watcher: a thread that looks at the index's bus name and reports changes; [`Watcher::pump`] applies them on the UI thread.
pub struct Watcher {
    events: mpsc::Receiver<bool>,
    closed: Arc<AtomicBool>,
}

impl Watcher {
    /// Start watching `INDEX_NAME` on the session bus (or the bus at `address`).
    pub fn start(address: Option<String>) -> Watcher {
        let (tx, events) = mpsc::channel();
        let closed = Arc::new(AtomicBool::new(false));
        let flag = closed.clone();
        std::thread::spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
            let bus = std::cell::RefCell::new(ZbusBus { connection: None, address, runtime });
            let mut client = IndexClient::new(Instant::now());
            while !flag.load(Ordering::Relaxed) {
                if let Some(up) = client.step(Instant::now(), &bus) {
                    if tx.send(up).is_err() {
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            client.close();
        });
        Watcher { events, closed }
    }

    /// Apply what the watcher saw to the availability flag; true when it changed (the view needs a redraw).
    pub fn pump(&self) -> bool {
        let mut changed = false;
        while let Ok(up) = self.events.try_recv() {
            if available() != up {
                set_available(up);
                changed = true;
            }
        }
        changed
    }

    /// Settings is closing: the thread stops looking and retrying.
    pub fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.close();
    }
}

// ---- BL2008: a slow index never blocks the UI -----------------------------------------------------------------------------------

/// Whoever answers a query: the in-process index, or the service. It may be slow, so it only ever runs on a worker thread.
pub trait Backend: Send + Sync {
    fn query(&self, query: &str) -> Vec<crate::state::SearchResult>;
}

struct InProcess;

impl Backend for InProcess {
    fn query(&self, query: &str) -> Vec<crate::state::SearchResult> {
        crate::state::SettingsState::search_panels(query)
    }
}

thread_local! {
    static BACKEND: std::cell::RefCell<Arc<dyn Backend>> = std::cell::RefCell::new(Arc::new(InProcess));
}

/// The backend queries go to on this thread (the index client installs the service's; tests install fakes).
pub fn set_backend(b: Arc<dyn Backend>) {
    BACKEND.with(|c| *c.borrow_mut() = b);
}

/// Back to the in-process index.
pub fn reset_backend() {
    set_backend(Arc::new(InProcess));
}

pub fn backend() -> Arc<dyn Backend> {
    BACKEND.with(|c| c.borrow().clone())
}

/// A query that takes longer than this shows the Searching state (and a result limit once it answers).
pub const SEARCHING_AFTER: Duration = Duration::from_millis(300);
/// A query that has not answered after this is reported unavailable (for that query).
pub const GIVE_UP_AFTER: Duration = Duration::from_secs(2);
/// How many results a slow index's answer shows.
pub const SLOW_RESULT_LIMIT: usize = 20;
/// How long a query may take before the UI stops waiting for it inline (in-process answers are far inside this).
pub const INLINE_WAIT: Duration = Duration::from_millis(40);

thread_local! {
    static WATCHER: std::cell::RefCell<Option<Watcher>> = const { std::cell::RefCell::new(None) };
}

/// Start watching the index service for this UI thread (the app does it once at startup; tests give a private bus).
pub fn start(address: Option<String>) {
    WATCHER.with(|w| *w.borrow_mut() = Some(Watcher::start(address)));
}

/// Stop watching (Settings is closing, or a test is done).
pub fn stop() {
    WATCHER.with(|w| *w.borrow_mut() = None);
}

/// Apply what the watcher saw; true when availability changed.
pub fn pump() -> bool {
    WATCHER.with(|w| w.borrow().as_ref().is_some_and(|w| w.pump()))
}
