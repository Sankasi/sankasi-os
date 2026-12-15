//! BL9781 (tour/files-second-window): a second launch of sankasi-files must produce a
//! new window within 1 s. The first instance owns a per-user instance socket; a later
//! launch hands it a `new-window` request and exits, and the running instance opens the
//! window (as a child process of itself). If the hand-off cannot be completed (no ack
//! within the budget) the failure is logged and surfaced, and the later launch falls
//! back to creating its own window so a window always appears.
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

/// Env flag set on the child the running instance spawns so the child does not hand off again.
pub const SKIP_ENV: &str = "SANKASI_FILES_SKIP_HANDOFF";
/// How long a later launch waits for the running instance to acknowledge the hand-off.
const ACK_BUDGET: Duration = Duration::from_millis(700);

pub enum Outcome {
    /// This process owns the instance socket and serves hand-off requests.
    Primary,
    /// The running instance acknowledged; this process should exit without a window.
    HandedOff,
    /// The hand-off failed (logged); this process must create its own window.
    Fallback,
    /// No hand-off machinery (no runtime dir / skip flag / bind failed); run normally.
    Skip,
}

fn socket_path() -> Option<PathBuf> {
    let rt = std::env::var_os("XDG_RUNTIME_DIR")?;
    let dir = PathBuf::from(rt).join("sankasi").join("files");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("instance.sock"))
}

/// Decide this launch's role. Called once at startup, before any window is created.
pub fn startup() -> Outcome {
    if std::env::var_os(SKIP_ENV).is_some() {
        return Outcome::Skip;
    }
    let Some(sock) = socket_path() else { return Outcome::Skip };
    // A live instance? Hand it the new-window request and wait for the ack.
    if let Ok(mut conn) = UnixStream::connect(&sock) {
        let _ = conn.write_all(b"new-window\n");
        let _ = conn.set_read_timeout(Some(ACK_BUDGET));
        let mut ack = String::new();
        if conn.read_to_string(&mut ack).is_ok() && ack.trim() == "ok" {
            return Outcome::HandedOff;
        }
        // Surface the failure: never silently drop a new-window request.
        log::warn!("sankasi-files: single-instance hand-off failed (no acknowledgement within {} ms); opening a new window in this process", ACK_BUDGET.as_millis());
        eprintln!("sankasi-files: hand-off to the running instance failed; opening a new window here");
        return Outcome::Fallback;
    }
    // No live listener: clear any stale socket and become the primary.
    let _ = std::fs::remove_file(&sock);
    match UnixListener::bind(&sock) {
        Ok(listener) => {
            spawn_accept_thread(listener);
            Outcome::Primary
        }
        Err(e) => {
            log::warn!("sankasi-files: cannot bind instance socket ({e}); continuing without hand-off");
            Outcome::Skip
        }
    }
}

/// Serve hand-off requests: each `new-window` opens a new window as a child process of
/// this (running) instance, then acknowledges so the requesting launch can exit.
fn spawn_accept_thread(listener: UnixListener) {
    let _ = std::thread::Builder::new().name("files-instance".into()).spawn(move || {
        for conn in listener.incoming() {
            let Ok(mut conn) = conn else { continue };
            let mut line = String::new();
            if BufReader::new(&conn).read_line(&mut line).is_err() {
                continue;
            }
            if line.trim() != "new-window" {
                let _ = conn.write_all(b"fail\n");
                continue;
            }
            let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("sankasi-files"));
            let spawned = std::process::Command::new(exe).env(SKIP_ENV, "1").spawn().is_ok();
            if !spawned {
                log::warn!("sankasi-files: hand-off could not spawn a new window process");
            }
            let _ = conn.write_all(if spawned { b"ok\n" } else { b"fail\n" });
        }
    });
}