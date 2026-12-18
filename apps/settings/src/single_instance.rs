//! BL2708: Settings is single-instance. The first Settings holds a lock and listens on a socket in the runtime directory; any later
//! launch (the launcher, the bar, `--panel X`, the disk-full and notification hooks, `--retry-update`) hands what it was asked for to
//! that one and exits. The running Settings switches to the requested pane, answers with the pane it shows, and asks the compositor to
//! bring its window back (the activation file the compositor watches: restored if minimised, raised and focused).
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::{
        fd::{AsRawFd, RawFd},
        unix::net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// The window's app id: the name of the activation file.
pub const APP_ID: &str = "sankasi-settings";
/// How long a second launch waits for the running Settings to answer before it gives up and opens its own window.
pub const FORWARD_WAIT: Duration = Duration::from_secs(5);

/// What a launch asks for, as the environment and command line of the process say it (`--panel`, `--open`, `--retry-update`...).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub url: Option<String>,
    pub highlight: Option<String>,
    pub panel: Option<String>,
    pub notif_app: Option<String>,
    /// BL4954: open the Notifications pane on the labelled history view.
    pub notif_history: bool,
    pub retry_update: bool,
}

impl Request {
    /// The request of this process: the variables the argument parsing set, and the flag.
    pub fn from_env(args: &[String]) -> Self {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let arg_value = |name: &str| args.windows(2).find(|a| a[0] == name).map(|a| a[1].clone()).filter(|v| !v.is_empty());
        let url_arg = args.iter().skip(1).find(|a| a.starts_with("sankasi-settings://") || a.starts_with("settings://")).cloned();
        Self {
            url: var("SANKASI_SETTINGS_URL").or(url_arg),
            highlight: var("SANKASI_SETTINGS_HIGHLIGHT"),
            panel: var("SANKASI_SETTINGS_PANEL").or_else(|| arg_value("--panel")),
            notif_app: var("SANKASI_SETTINGS_NOTIF_APP"),
            notif_history: var("SANKASI_SETTINGS_NOTIF_HISTORY").is_some(),
            retry_update: args.iter().any(|a| a == "--retry-update"),
        }
    }
}

/// The first Settings: it holds the lock for as long as it lives and listens for the later launches.
pub struct Primary {
    _lock: fs::File,
    listener: UnixListener,
    runtime: PathBuf,
}

pub enum Role {
    /// This process is the Settings: keep the guard, open the window.
    Primary(Primary),
    /// Another Settings took the request; this is what it answered. Exit.
    Forwarded(String),
    /// No runtime directory, or a Settings that holds the lock but does not answer: open a window on our own.
    Alone,
}

fn paths(runtime: &Path) -> (PathBuf, PathBuf) {
    let dir = runtime.join("sankasi");
    (dir.join("settings.lock"), dir.join("settings.sock"))
}

pub fn runtime_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Become the Settings, or hand the request to the one that is. `runtime` is `$XDG_RUNTIME_DIR`.
pub fn acquire(runtime: &Path, req: &Request) -> Role {
    let (lock_path, sock_path) = paths(runtime);
    if fs::create_dir_all(lock_path.parent().unwrap()).is_err() {
        return Role::Alone;
    }
    let Ok(lock) = fs::OpenOptions::new().write(true).create(true).truncate(false).open(&lock_path) else {
        return Role::Alone;
    };
    // SAFETY: flock on a descriptor this function owns
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        let _ = fs::remove_file(&sock_path);
        return match UnixListener::bind(&sock_path).and_then(|l| l.set_nonblocking(true).map(|_| l)) {
            Ok(listener) => Role::Primary(Primary { _lock: lock, listener, runtime: runtime.to_path_buf() }),
            Err(_) => Role::Alone,
        };
    }
    // someone else holds it: a Settings is running (or starting: its socket may not be there yet)
    let end = Instant::now() + FORWARD_WAIT;
    while Instant::now() < end {
        if let Ok(mut s) = UnixStream::connect(&sock_path) {
            let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
            let _ = s.set_write_timeout(Some(Duration::from_secs(1)));
            let line = serde_json::to_string(req).unwrap_or_default();
            if s.write_all(format!("{line}\n").as_bytes()).is_ok() {
                let mut answer = String::new();
                if BufReader::new(&s).read_line(&mut answer).is_ok() && answer.starts_with("ok") {
                    return Role::Forwarded(answer.trim_end().to_string());
                }
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Role::Alone
}

impl Primary {
    /// The descriptor that becomes readable when a later launch has something to hand over (for the event loop's poll).
    pub fn fd(&self) -> RawFd {
        self.listener.as_raw_fd()
    }

    /// Take every request waiting: `apply` switches the window and returns what it now shows; the answer goes back to the launch,
    /// and the compositor is asked to bring the window forward. Returns how many were handled.
    pub fn serve(&self, mut apply: impl FnMut(Request) -> String) -> usize {
        let mut handled = 0;
        while let Ok((mut conn, _)) = self.listener.accept() {
            let _ = conn.set_nonblocking(false);
            let _ = conn.set_read_timeout(Some(Duration::from_secs(1)));
            let mut line = String::new();
            if BufReader::new((&conn).take(64 * 1024)).read_line(&mut line).is_err() {
                continue;
            }
            let Ok(req) = serde_json::from_str::<Request>(line.trim()) else {
                let _ = conn.write_all(b"error not a request\n");
                continue;
            };
            let shown = apply(req);
            request_activation(&self.runtime);
            let _ = conn.write_all(format!("ok {shown}\n").as_bytes());
            handled += 1;
        }
        handled
    }
}

/// `$XDG_RUNTIME_DIR/sankasi/activate/sankasi-settings`: the compositor brings that app's window back (restored, raised, focused).
pub fn request_activation(runtime: &Path) -> bool {
    let dir = runtime.join("sankasi/activate");
    fs::create_dir_all(&dir).is_ok() && fs::File::create(dir.join(APP_ID)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(panel: &str) -> Request {
        Request { panel: Some(panel.into()), ..Default::default() }
    }

    #[test]
    fn bl2708_the_first_launch_is_the_settings_and_a_later_one_hands_over_its_request_and_gets_the_answer() {
        let dir = tempfile::tempdir().unwrap();
        let first = match acquire(dir.path(), &Request::default()) {
            Role::Primary(p) => p,
            _ => panic!("the first launch is the Settings"),
        };
        let runtime = dir.path().to_path_buf();
        let second = std::thread::spawn(move || acquire(&runtime, &Request { url: Some("sankasi-settings://sound".into()), highlight: Some("x".into()), retry_update: true, ..req("Sound") }));
        // the running Settings serves it
        let mut got = Vec::new();
        let end = Instant::now() + Duration::from_secs(5);
        while got.is_empty() {
            assert!(Instant::now() < end, "no request arrived");
            first.serve(|r| {
                got.push(r);
                "Sound".to_string()
            });
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(got[0].url.as_deref(), Some("sankasi-settings://sound"));
        assert_eq!(got[0].highlight.as_deref(), Some("x"));
        assert_eq!(got[0].panel.as_deref(), Some("Sound"));
        assert!(got[0].retry_update);
        match second.join().unwrap() {
            Role::Forwarded(answer) => assert_eq!(answer, "ok Sound"),
            _ => panic!("the second launch hands over and ends"),
        }
        assert!(dir.path().join("sankasi/activate").join(APP_ID).exists(), "the window is asked to come forward");
    }

    #[test]
    fn bl2708_when_the_settings_ends_its_lock_goes_and_the_next_launch_is_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        let first = acquire(dir.path(), &Request::default());
        assert!(matches!(first, Role::Primary(_)));
        drop(first);
        assert!(matches!(acquire(dir.path(), &Request::default()), Role::Primary(_)), "a lock does not outlive its process: no stale state");
    }

    #[test]
    fn bl2708_the_request_is_read_from_the_variables_the_arguments_set() {
        let args = vec!["sankasi-settings".to_string(), "--retry-update".to_string()];
        let r = Request::from_env(&args);
        assert!(r.retry_update);
        assert!(!Request::from_env(&["x".to_string()]).retry_update);
    }

    #[test]
    fn bl5302_tour_style_panel_and_settings_uri_arguments_are_forwarded() {
        let args = vec!["sankasi-settings".into(), "--panel".into(), "power".into()];
        assert_eq!(Request::from_env(&args).panel.as_deref(), Some("power"));
        let args = vec!["sankasi-settings".into(), "settings://pane/power".into()];
        assert_eq!(Request::from_env(&args).url.as_deref(), Some("settings://pane/power"));
    }
}
