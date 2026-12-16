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

/// BL9940: what a later launch asks the running instance: a new window, at the folder or file it was started with (before, that was
/// lost and the window opened at Home). The target is a JSON string, so any file name stays on one line; a relative path is made
/// absolute here, where the launch's own folder is known.
fn request(arg: Option<&str>) -> String {
    let target = arg.filter(|a| !a.starts_with("--")).map(local_path).map(|p| {
        if p.contains("://") { p } else { std::path::absolute(&p).map(|a| a.to_string_lossy().into_owned()).unwrap_or(p) }
    });
    match target {
        Some(t) => format!("new-window {}\n", serde_json::Value::from(t)),
        None => "new-window\n".into(),
    }
}

/// The target of a request: `Some(None)` is a plain new window, None is not a request.
fn parse_request(line: &str) -> Option<Option<String>> {
    match line.strip_prefix("new-window")? {
        "" => Some(None),
        rest => serde_json::from_str(rest.strip_prefix(' ')?).ok().map(Some),
    }
}

/// A `file://` URI (what `Exec=sankasi-files %U` gets) as its path; anything else unchanged.
pub fn local_path(arg: &str) -> String {
    arg.starts_with("file://")
        .then(|| url::Url::parse(arg).ok()?.to_file_path().ok())
        .flatten()
        .map_or_else(|| arg.to_string(), |p| p.to_string_lossy().into_owned())
}

/// Decide this launch's role. Called once at startup, before any window is created.
pub fn startup() -> Outcome {
    if std::env::var_os(SKIP_ENV).is_some() {
        return Outcome::Skip;
    }
    let Some(sock) = socket_path() else { return Outcome::Skip };
    // A live instance? Hand it the new-window request and wait for the ack.
    if let Ok(mut conn) = UnixStream::connect(&sock) {
        let _ = conn.write_all(request(std::env::args().nth(1).as_deref()).as_bytes());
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
            let Some(target) = parse_request(line.trim_end_matches(['\n', '\r'])) else {
                let _ = conn.write_all(b"fail\n");
                continue;
            };
            let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("sankasi-files"));
            let spawned = std::process::Command::new(exe).args(target).env(SKIP_ENV, "1").spawn().is_ok();
            if !spawned {
                log::warn!("sankasi-files: hand-off could not spawn a new window process");
            }
            let _ = conn.write_all(if spawned { b"ok\n" } else { b"fail\n" });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL9940: the folder or file of a second launch reaches the running instance.
    #[test]
    fn bl9940_the_hand_off_carries_what_to_open() {
        let sent = |a: Option<&str>| parse_request(request(a).trim_end_matches('\n'));
        assert_eq!(sent(None), Some(None));
        assert_eq!(sent(Some("--new-window")), Some(None));
        assert_eq!(sent(Some("/a b/new\nline.txt")), Some(Some("/a b/new\nline.txt".into())));
        assert_eq!(sent(Some("file:///a%20b/c.txt")), Some(Some("/a b/c.txt".into())));
        assert_eq!(sent(Some("sub")), Some(Some(std::env::current_dir().unwrap().join("sub").to_string_lossy().into_owned())));
        assert_eq!(parse_request("new-window"), Some(None), "an older launch");
        assert_eq!((parse_request("new-windows"), parse_request("new-window x"), parse_request("quit")), (None, None, None));
    }

    #[test]
    fn bl9940_a_file_on_the_command_line_is_shown_selected_in_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..600 {
            std::fs::write(dir.path().join(format!("app-{i:03}.desktop")), "x").unwrap();
        }
        for name in ["app-000.desktop", "app-577.desktop"] {
            let file = dir.path().join(name);
            let mut m = crate::model::FileModel::new();
            m.reveal(&file);
            let end = std::time::Instant::now() + Duration::from_secs(5);
            while m.selected_entry().map(|e| e.path.clone()) != Some(file.clone()) {
                assert!(std::time::Instant::now() < end, "{name} was not selected: {:?}", m.selected_entry());
                m.pump_listing(8);
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }
}
