//! BL2628: the Printers pane follows CUPS. cupsd's D-Bus notifier (`org.cups.cupsd.Notifier` on the system bus) says when a printer was
//! added, removed, changed or changed state; a worker thread listens while the pane is showing, a burst of signals is merged
//! (`Coalescer`), and the pane's list is read again at most `COALESCE` after the first one, well inside 500 ms.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How long a burst of signals is merged before the list is read again.
pub const COALESCE: Duration = Duration::from_millis(150);
/// The signals that change what the list shows.
pub const MEMBERS: [&str; 5] = ["PrinterAdded", "PrinterDeleted", "PrinterRemoved", "PrinterModified", "PrinterStateChanged"];

/// Merges signals: the first one starts a window of `COALESCE`; when it ends one refresh is due, whatever number arrived.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Coalescer {
    first: Option<Instant>,
}

impl Coalescer {
    pub fn signal(&mut self, now: Instant) {
        self.first.get_or_insert(now);
    }

    pub fn pending(&self) -> bool {
        self.first.is_some()
    }

    /// True once (and the window resets) when the window of the first signal has run out.
    pub fn take_due(&mut self, now: Instant) -> bool {
        match self.first {
            Some(f) if now.duration_since(f) >= COALESCE => {
                self.first = None;
                true
            }
            _ => false,
        }
    }
}

struct Worker {
    rx: mpsc::Receiver<()>,
    ready: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

#[derive(Default)]
struct Live {
    worker: Option<Worker>,
    coalescer: Coalescer,
    #[cfg(test)]
    address: Option<String>,
}

thread_local! {
    static LIVE: std::cell::RefCell<Live> = std::cell::RefCell::new(Live::default());
}

/// Tests: listen on this private bus instead of the system bus.
#[cfg(test)]
pub fn use_bus(address: Option<String>) {
    LIVE.with(|l| *l.borrow_mut() = Live { address, ..Live::default() });
}

fn ensure_worker() {
    LIVE.with(|l| {
        let mut l = l.borrow_mut();
        if l.worker.is_some() {
            return;
        }
        #[cfg(test)]
        let address = l.address.clone();
        #[cfg(not(test))]
        let address: Option<String> = None;
        let (tx, rx) = mpsc::channel();
        let ready = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = ready.clone();
        std::thread::spawn(move || listen(address, tx, flag));
        l.worker = Some(Worker { rx, ready });
    });
}

fn listen(address: Option<String>, tx: mpsc::Sender<()>, ready: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    use futures_util::StreamExt;
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
    rt.block_on(async move {
        let conn = match &address {
            Some(a) => match zbus::connection::Builder::address(a.as_str()) {
                Ok(b) => b.build().await,
                Err(e) => Err(e),
            },
            None => zbus::Connection::system().await,
        };
        let Ok(conn) = conn else { return };
        let Ok(builder) = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).interface("org.cups.cupsd.Notifier") else { return };
        let Ok(mut stream) = zbus::MessageStream::for_match_rule(builder.build(), &conn, None).await else { return };
        ready.store(true, std::sync::atomic::Ordering::SeqCst);
        while let Some(Ok(msg)) = stream.next().await {
            let header = msg.header();
            if header.member().is_some_and(|m| MEMBERS.contains(&m.as_str())) && tx.send(()).is_err() {
                return;
            }
        }
    });
}

/// Called each frame of the window loop: starts listening while the pane shows, takes the signals the worker saw, and when a merged
/// burst is due makes the list read again. True when the pane must redraw.
pub fn poll(visible: bool, now: Instant) -> bool {
    if visible {
        ensure_worker();
    }
    let due = LIVE.with(|l| {
        let mut l = l.borrow_mut();
        let mut got = false;
        if let Some(w) = &l.worker {
            while w.rx.try_recv().is_ok() {
                got = true;
            }
        }
        if got {
            l.coalescer.signal(now);
        }
        l.coalescer.take_due(now)
    });
    if due {
        crate::printers::invalidate();
    }
    due
}

/// A signal is waiting out its merge window (the window loop wakes soon).
pub fn pending() -> bool {
    LIVE.with(|l| l.borrow().coalescer.pending())
}

/// Tests: the worker is connected and subscribed.
#[cfg(test)]
pub fn listening() -> bool {
    LIVE.with(|l| l.borrow().worker.as_ref().is_some_and(|w| w.ready.load(std::sync::atomic::Ordering::SeqCst)))
}
