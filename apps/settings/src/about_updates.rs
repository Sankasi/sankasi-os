//! BL1274: asynchronous About check, fixed action geometry, eased result reveal.
use crate::system_info::UpdateCheckResult;
use sankasi_toolkit::controls::Tween;
use std::{
    cell::RefCell,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Instant,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    Checking,
    Result(UpdateCheckResult),
}

pub struct UpdateFlow {
    pub phase: Phase,
    receiver: Option<Receiver<UpdateCheckResult>>,
    reveal: Tween,
    /// When the running check began (the spinner's clock).
    started: Option<Instant>,
}

impl UpdateFlow {
    pub fn new() -> Self {
        Self {
            phase: Phase::Idle,
            receiver: None,
            reveal: Tween::new(1.0),
            started: None,
        }
    }

    /// Milliseconds the running check has taken at `now` (0 when none runs).
    pub fn checking_ms(&self, now: Instant) -> f64 {
        match (self.checking(), self.started) {
            (true, Some(t)) => now.saturating_duration_since(t).as_secs_f64() * 1000.0,
            _ => 0.0,
        }
    }

    pub fn checking(&self) -> bool {
        self.phase == Phase::Checking
    }

    /// One in-flight job; redraw never starts work and repeated activation is inert.
    fn start_with(&mut self, job: impl FnOnce() -> UpdateCheckResult + Send + 'static) -> bool {
        if self.checking() {
            return false;
        }
        let (tx, rx) = mpsc::channel();
        self.phase = Phase::Checking;
        self.started = Some(Instant::now());
        self.receiver = Some(rx);
        if let Err(e) = std::thread::Builder::new()
            .name("about-update-check".into())
            .spawn(move || {
                let _ = tx.send(job());
            })
        {
            self.receiver = None;
            self.phase = Phase::Result(UpdateCheckResult::Error(format!(
                "Could not start check: {e}"
            )));
            self.reveal = Tween::new(1.0);
        }
        true
    }

    pub fn poll(&mut self, now: Instant, reduce_motion: bool) -> bool {
        // Once Reduce Motion settles a reveal, turning it off must not rewind it.
        if reduce_motion {
            self.reveal = Tween::new(1.0);
        }
        let result = match self.receiver.as_ref().map(Receiver::try_recv) {
            Some(Ok(result)) => result,
            Some(Err(TryRecvError::Disconnected)) => {
                UpdateCheckResult::Error("Update checker stopped".into())
            }
            _ => return false,
        };
        self.receiver = None;
        self.phase = Phase::Result(result);
        self.reveal = Tween::new(0.0);
        self.reveal.reduce_motion = reduce_motion;
        self.reveal.set_target(1.0, now);
        true
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.reveal.animating(now)
    }
    pub fn opacity(&self, now: Instant) -> f32 {
        self.reveal.value(now)
    }
    pub fn label(&self) -> &'static str {
        match &self.phase {
            Phase::Idle => "Check for Updates",
            Phase::Checking => "Checking…",
            Phase::Result(UpdateCheckResult::UpdatesAvailable(n)) if *n > 0 => "Open Updates",
            Phase::Result(_) => "Check Again",
        }
    }
    pub fn status(&self) -> String {
        match &self.phase {
            Phase::Idle => "Check for available updates.".into(),
            Phase::Checking => "Checking for updates…".into(),
            Phase::Result(result) => result.to_string(),
        }
    }
}

thread_local! { static FLOW: RefCell<UpdateFlow> = RefCell::new(UpdateFlow::new()); }
pub fn with<R>(f: impl FnOnce(&UpdateFlow) -> R) -> R {
    FLOW.with(|flow| f(&flow.borrow()))
}
pub fn poll(now: Instant, reduce_motion: bool) -> bool {
    FLOW.with(|flow| flow.borrow_mut().poll(now, reduce_motion))
}
pub fn start() {
    // BL3339: a check for updates also looks for a newer OS version (the About pane's update badge)
    if !cfg!(test) {
        crate::os_version::detect_in_background();
    }
    FLOW.with(|flow| {
        flow.borrow_mut()
            .start_with(crate::system_info::update_check_task());
    });
}
pub fn reset() {
    FLOW.with(|flow| *flow.borrow_mut() = UpdateFlow::new());
}
pub fn opens_store() -> bool {
    with(
        |flow| matches!(&flow.phase, Phase::Result(UpdateCheckResult::UpdatesAvailable(n)) if *n > 0),
    )
}

#[cfg(test)]
#[path = "about_updates_tests.rs"]
mod tests;
