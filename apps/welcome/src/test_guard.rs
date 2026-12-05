//! BL3341: a per-test timeout guard. The Rust test harness has none: one test that waits on a child that never answers holds the whole suite,
//! and a run once sat on a Welcome Wi-Fi test for 27 hours. `guard(secs, body)` runs the body on its own thread; when it does not finish in
//! `secs` seconds the processes registered with `register` are killed and the test fails with a message naming the limit. A panic in the body
//! is the test's panic. Use it in any test that starts a process, a bus or a socket.
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::Duration;

static PIDS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// A child the guard must kill if the test runs out of time.
pub fn register(pid: u32) {
    if let Ok(mut p) = PIDS.lock() {
        p.push(pid);
    }
}

fn kill_registered() {
    if let Ok(mut p) = PIDS.lock() {
        for pid in p.drain(..) {
            unsafe { libc::kill(pid as i32, libc::SIGKILL) };
        }
    }
}

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

struct Exit(Arc<AtomicBool>);
impl Drop for Exit {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}
thread_local! {
    static EXIT: RefCell<Option<Exit>> = const { RefCell::new(None) };
}

/// A watchdog for the calling test: when its thread is still running after `secs` seconds the registered children are killed and the whole
/// test binary aborts naming the test (a loud stop in a minute or two instead of a run that holds the suite for a day). Called once from
/// `WelcomeState::new`, which every test in this crate makes; `guard` is the soft per-body version.
pub fn watch(secs: u64) {
    EXIT.with(|e| {
        if e.borrow().is_some() {
            return;
        }
        let done = Arc::new(AtomicBool::new(false));
        *e.borrow_mut() = Some(Exit(done.clone()));
        let name = std::thread::current().name().unwrap_or("?").to_string();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(secs));
            if !done.load(Ordering::SeqCst) {
                kill_registered();
                eprintln!("BL3341: test {name} was still running after {secs} s: aborting the test run (a hung test; its children were killed)");
                std::process::abort();
            }
        });
    });
}

pub fn guard<F: FnOnce() + Send + 'static>(secs: u64, body: F) {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(body));
        let _ = tx.send(r);
    });
    match rx.recv_timeout(Duration::from_secs(secs)) {
        Ok(Ok(())) => {}
        Ok(Err(panic)) => std::panic::resume_unwind(panic),
        Err(_) => {
            kill_registered();
            panic!("BL3341: the test did not finish within {secs} s (its child processes were killed)");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_that_finishes_passes_and_its_panic_is_the_tests() {
        guard(5, || {});
        let r = std::panic::catch_unwind(|| guard(5, || panic!("inner")));
        assert!(r.is_err());
    }

    #[test]
    fn a_body_that_hangs_fails_inside_its_limit_and_its_child_is_killed() {
        let child = std::process::Command::new("sleep").arg("600").spawn().unwrap();
        let pid = child.id();
        let t = std::time::Instant::now();
        let r = std::panic::catch_unwind(move || {
            guard(1, move || {
                register(pid);
                std::thread::sleep(Duration::from_secs(600));
            })
        });
        assert!(r.is_err(), "the guard fails the test");
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
        std::thread::sleep(Duration::from_millis(200));
        let mut child = child;
        assert!(child.try_wait().unwrap().is_some(), "the child was killed");
    }
}
