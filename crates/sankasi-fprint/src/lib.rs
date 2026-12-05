//! BL3526 / BL3507: the fingerprint reader through fprintd. fprintd owns the reader and the stored prints
//! (`net.reactivated.Fprint` on the system bus); this crate is the client both the Settings > Biometrics pane (reader state, the enrolled
//! fingers, enrolling, removing) and the lock screen (is a print enrolled, listen for a touch) use, behind [`Fprint`] so each tests with
//! [`FakeFprint`], and the real client ([`Fprintd`]) is tested against a fake fprintd service on a private bus (tests/fprintd_bus.rs).
//!
//! fprintd cannot delete one finger: `DeleteEnrolledFingers` removes every print of the user. [`Fprint::delete_all`] says so.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The fingers fprintd names, in the order a new print is given one.
pub const FINGERS: [&str; 10] = [
    "right-index-finger",
    "left-index-finger",
    "right-thumb",
    "left-thumb",
    "right-middle-finger",
    "left-middle-finger",
    "right-ring-finger",
    "left-ring-finger",
    "right-little-finger",
    "left-little-finger",
];

/// "right-index-finger" -> "Right index finger".
pub fn finger_label(id: &str) -> String {
    let mut s = id.replace('-', " ");
    if let Some(c) = s.get(0..1) {
        s = c.to_uppercase() + &s[1..];
    }
    s
}

/// The finger a new print is given: the first of [`FINGERS`] not enrolled yet.
pub fn next_free_finger(enrolled: &[String]) -> Option<&'static str> {
    FINGERS.iter().copied().find(|f| !enrolled.iter().any(|e| e == f))
}

/// A directory used instead of `$XDG_CONFIG_HOME` (tests: the environment is shared by every thread of a test binary, so a test hands the
/// directory over here instead of setting the variable). Process-wide, because the lock screen reads it on a thread of its own.
static CONFIG_DIR_OVERRIDE: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);

/// Use `dir` as the config directory (None: the environment's again).
pub fn set_config_dir_override(dir: Option<std::path::PathBuf>) {
    *CONFIG_DIR_OVERRIDE.lock().unwrap_or_else(|e| e.into_inner()) = dir;
}

/// Where the "Use fingerprint to unlock" choice is kept: a one-line file the Settings pane writes and the lock screen reads
/// (`$XDG_CONFIG_HOME/sankasi/fingerprint-unlock`, "on" or "off"). No file means on: a person who enrolled a finger expects it to work.
pub fn unlock_path() -> std::path::PathBuf {
    if let Some(dir) = CONFIG_DIR_OVERRIDE.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return dir.join("sankasi").join("fingerprint-unlock");
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"));
    base.join("sankasi").join("fingerprint-unlock")
}

/// Whether the lock screen may unlock with a fingerprint.
pub fn unlock_enabled() -> bool {
    std::fs::read_to_string(unlock_path()).map(|t| t.trim() != "off").unwrap_or(true)
}

/// Write the choice.
pub fn set_unlock_enabled(on: bool) -> std::io::Result<()> {
    let p = unlock_path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(p, if on { "on\n" } else { "off\n" })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reader {
    /// a reader fprintd drives, by name
    Connected(String),
    /// no reader (or fprintd is not installed)
    NotConnected,
    /// fprintd answered with a fault
    Error(String),
}

/// What an enrolment reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnrollEvent {
    /// one more touch was good
    StagePassed,
    /// the touch must be repeated (reason in fprintd's words)
    Retry(String),
    /// the print is stored
    Completed,
    /// it did not work (reason in fprintd's words)
    Failed(String),
}

/// What a verification reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifyEvent {
    Match,
    NoMatch,
    Retry(String),
    /// the reader went away or fprintd failed
    Failed(String),
}

/// A running enrolment or verification: its events, and a way to stop it.
pub struct Session<E> {
    pub events: Receiver<E>,
    stop: Arc<AtomicBool>,
}

impl<E> Session<E> {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

impl<E> Drop for Session<E> {
    fn drop(&mut self) {
        self.stop();
    }
}

pub trait Fprint: Send + Sync {
    fn reader(&self) -> Reader;
    /// The finger ids enrolled for `user`.
    fn enrolled(&self, user: &str) -> Result<Vec<String>, String>;
    fn enroll(&self, user: &str, finger: &str) -> Result<Session<EnrollEvent>, String>;
    fn verify(&self, user: &str) -> Result<Session<VerifyEvent>, String>;
    /// Remove every print of `user` (fprintd offers no per-finger removal).
    fn delete_all(&self, user: &str) -> Result<(), String>;
}

// ---- the real client -------------------------------------------------------------------------------------------------------------

/// fprintd on the system bus (or, in tests, on `bus`).
#[derive(Clone, Debug, Default)]
pub struct Fprintd {
    pub bus: Option<String>,
}

const SERVICE: &str = "net.reactivated.Fprint";
const MANAGER_PATH: &str = "/net/reactivated/Fprint/Manager";
const MANAGER: &str = "net.reactivated.Fprint.Manager";
const DEVICE: &str = "net.reactivated.Fprint.Device";

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime")
}

impl Fprintd {
    pub fn system() -> Self {
        Fprintd { bus: None }
    }

    pub fn on_bus(address: &str) -> Self {
        Fprintd { bus: Some(address.to_string()) }
    }

    async fn connect(&self) -> Result<zbus::Connection, String> {
        match &self.bus {
            Some(a) => zbus::connection::Builder::address(a.as_str()).map_err(|e| e.to_string())?.build().await.map_err(|e| e.to_string()),
            None => zbus::Connection::system().await.map_err(|e| e.to_string()),
        }
    }

    /// The default device's path; Ok(None) when there is none.
    async fn device(conn: &zbus::Connection) -> Result<Option<String>, String> {
        match conn.call_method(Some(SERVICE), MANAGER_PATH, Some(MANAGER), "GetDefaultDevice", &()).await {
            Ok(m) => {
                let p: zbus::zvariant::OwnedObjectPath = m.body().deserialize().map_err(|e| e.to_string())?;
                Ok(Some(p.as_str().to_string()))
            }
            Err(e) => {
                let s = e.to_string();
                if s.contains("NoSuchDevice") || s.contains("ServiceUnknown") || s.contains("NameHasNoOwner") || s.contains("not provided by any .service") {
                    Ok(None)
                } else {
                    Err(s)
                }
            }
        }
    }

    async fn reader_async(&self) -> Reader {
        let conn = match self.connect().await {
            Ok(c) => c,
            Err(_) => return Reader::NotConnected,
        };
        match Self::device(&conn).await {
            Ok(Some(path)) => {
                let name = conn
                    .call_method(Some(SERVICE), path.as_str(), Some("org.freedesktop.DBus.Properties"), "Get", &(DEVICE, "name"))
                    .await
                    .ok()
                    .and_then(|m| m.body().deserialize::<zbus::zvariant::OwnedValue>().ok())
                    .and_then(|v| String::try_from(v).ok())
                    .unwrap_or_else(|| "Fingerprint reader".into());
                Reader::Connected(name)
            }
            Ok(None) => Reader::NotConnected,
            Err(e) => Reader::Error(e),
        }
    }

    /// Claim the device for `user` and run `body` (which starts the operation and forwards its signals), until it ends or `stop` is set.
    fn spawn_session<E: Send + 'static>(
        &self,
        user: &str,
        member_start: &'static str,
        start_arg: Option<String>,
        member_stop: &'static str,
        signal: &'static str,
        map: fn(&str, bool) -> Option<(E, bool)>,
    ) -> Result<Session<E>, String> {
        let (tx, rx): (Sender<E>, Receiver<E>) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let ready: Arc<Mutex<Option<Result<(), String>>>> = Arc::new(Mutex::new(None));
        let (me, user, stop2, ready2) = (self.clone(), user.to_string(), stop.clone(), ready.clone());
        std::thread::spawn(move || {
            use futures_util::StreamExt;
            rt().block_on(async move {
                let setup = async {
                    let conn = me.connect().await?;
                    let path = Self::device(&conn).await?.ok_or_else(|| "No fingerprint reader".to_string())?;
                    let proxy = zbus::Proxy::new(&conn, SERVICE, path, DEVICE).await.map_err(|e| e.to_string())?;
                    let stream = proxy.receive_signal(signal).await.map_err(|e| e.to_string())?;
                    proxy.call_method("Claim", &(user.as_str(),)).await.map_err(|e| e.to_string())?;
                    let started = match &start_arg {
                        Some(a) => proxy.call_method(member_start, &(a.as_str(),)).await,
                        None => proxy.call_method(member_start, &()).await,
                    };
                    if let Err(e) = started {
                        let _ = proxy.call_method("Release", &()).await;
                        return Err(e.to_string());
                    }
                    Ok::<_, String>((proxy, stream))
                };
                let (proxy, mut stream) = match setup.await {
                    Ok(x) => {
                        *ready2.lock().unwrap() = Some(Ok(()));
                        x
                    }
                    Err(e) => {
                        *ready2.lock().unwrap() = Some(Err(e));
                        return;
                    }
                };
                loop {
                    if stop2.load(Ordering::SeqCst) {
                        break;
                    }
                    match tokio::time::timeout(Duration::from_millis(100), stream.next()).await {
                        Ok(Some(msg)) => {
                            let Ok((result, done)) = msg.body().deserialize::<(String, bool)>() else { continue };
                            if let Some((ev, end)) = map(&result, done) {
                                let _ = tx.send(ev);
                                if end {
                                    break;
                                }
                            }
                        }
                        Ok(None) => break,
                        Err(_) => {}
                    }
                }
                let _ = proxy.call_method(member_stop, &()).await;
                let _ = proxy.call_method("Release", &()).await;
            });
        });
        // the operation has started (or failed to) before the caller gets the session
        let t0 = std::time::Instant::now();
        loop {
            if let Some(r) = ready.lock().unwrap().take() {
                return r.map(|()| Session { events: rx, stop });
            }
            if t0.elapsed() > Duration::from_secs(10) {
                stop.store(true, Ordering::SeqCst);
                return Err("fprintd did not answer".into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// fprintd's `EnrollStatus` result strings.
pub fn map_enroll(result: &str, done: bool) -> Option<(EnrollEvent, bool)> {
    Some(match result {
        "enroll-stage-passed" => (EnrollEvent::StagePassed, done),
        "enroll-completed" => (EnrollEvent::Completed, true),
        "enroll-retry-scan" | "enroll-swipe-too-short" | "enroll-finger-not-centered" | "enroll-remove-and-retry" => (EnrollEvent::Retry(result.trim_start_matches("enroll-").replace('-', " ")), done),
        other => (EnrollEvent::Failed(other.trim_start_matches("enroll-").replace('-', " ")), true),
    })
}

/// fprintd's `VerifyStatus` result strings.
pub fn map_verify(result: &str, done: bool) -> Option<(VerifyEvent, bool)> {
    Some(match result {
        "verify-match" => (VerifyEvent::Match, true),
        "verify-no-match" => (VerifyEvent::NoMatch, true),
        "verify-retry-scan" | "verify-swipe-too-short" | "verify-finger-not-centered" | "verify-remove-and-retry" => (VerifyEvent::Retry(result.trim_start_matches("verify-").replace('-', " ")), done),
        other => (VerifyEvent::Failed(other.trim_start_matches("verify-").replace('-', " ")), true),
    })
}

impl Fprint for Fprintd {
    fn reader(&self) -> Reader {
        rt().block_on(self.reader_async())
    }

    fn enrolled(&self, user: &str) -> Result<Vec<String>, String> {
        rt().block_on(async {
            let conn = self.connect().await?;
            let Some(path) = Self::device(&conn).await? else { return Ok(Vec::new()) };
            match conn.call_method(Some(SERVICE), path.as_str(), Some(DEVICE), "ListEnrolledFingers", &(user,)).await {
                Ok(m) => m.body().deserialize::<Vec<String>>().map_err(|e| e.to_string()),
                Err(e) if e.to_string().contains("NoEnrolledPrints") => Ok(Vec::new()),
                Err(e) => Err(e.to_string()),
            }
        })
    }

    fn enroll(&self, user: &str, finger: &str) -> Result<Session<EnrollEvent>, String> {
        self.spawn_session(user, "EnrollStart", Some(finger.to_string()), "EnrollStop", "EnrollStatus", map_enroll)
    }

    fn verify(&self, user: &str) -> Result<Session<VerifyEvent>, String> {
        self.spawn_session(user, "VerifyStart", Some("any".to_string()), "VerifyStop", "VerifyStatus", map_verify)
    }

    fn delete_all(&self, user: &str) -> Result<(), String> {
        rt().block_on(async {
            let conn = self.connect().await?;
            let path = Self::device(&conn).await?.ok_or_else(|| "No fingerprint reader".to_string())?;
            conn.call_method(Some(SERVICE), path.as_str(), Some(DEVICE), "DeleteEnrolledFingers", &(user,)).await.map(|_| ()).map_err(|e| e.to_string())
        })
    }
}

// ---- the fake --------------------------------------------------------------------------------------------------------------------

/// A scripted reader for the tests of the pane and the lock screen.
#[derive(Clone, Default)]
pub struct FakeFprint {
    inner: Arc<Mutex<FakeState>>,
}

#[derive(Default)]
struct FakeState {
    reader: Option<Reader>,
    enrolled: Vec<String>,
    /// events the next enrolment will send
    enroll_script: Vec<EnrollEvent>,
    /// events the next verification will send
    verify_script: Vec<VerifyEvent>,
    /// the enrolment/verification calls seen: (what, user, finger)
    pub calls: Vec<(String, String, String)>,
}

impl FakeFprint {
    pub fn new(reader: Reader, enrolled: &[&str]) -> Self {
        let f = FakeFprint::default();
        {
            let mut s = f.inner.lock().unwrap();
            s.reader = Some(reader);
            s.enrolled = enrolled.iter().map(|s| s.to_string()).collect();
            s.enroll_script = vec![EnrollEvent::StagePassed, EnrollEvent::StagePassed, EnrollEvent::Completed];
            s.verify_script = vec![VerifyEvent::Match];
        }
        f
    }

    pub fn set_reader(&self, r: Reader) {
        self.inner.lock().unwrap().reader = Some(r);
    }

    pub fn script_enroll(&self, events: Vec<EnrollEvent>) {
        self.inner.lock().unwrap().enroll_script = events;
    }

    pub fn script_verify(&self, events: Vec<VerifyEvent>) {
        self.inner.lock().unwrap().verify_script = events;
    }

    pub fn calls(&self) -> Vec<(String, String, String)> {
        self.inner.lock().unwrap().calls.clone()
    }

    pub fn enrolled_now(&self) -> Vec<String> {
        self.inner.lock().unwrap().enrolled.clone()
    }
}

impl Fprint for FakeFprint {
    fn reader(&self) -> Reader {
        self.inner.lock().unwrap().reader.clone().unwrap_or(Reader::NotConnected)
    }

    fn enrolled(&self, _user: &str) -> Result<Vec<String>, String> {
        Ok(self.inner.lock().unwrap().enrolled.clone())
    }

    fn enroll(&self, user: &str, finger: &str) -> Result<Session<EnrollEvent>, String> {
        let mut s = self.inner.lock().unwrap();
        s.calls.push(("enroll".into(), user.into(), finger.into()));
        let (tx, rx) = channel();
        let script = s.enroll_script.clone();
        if script.contains(&EnrollEvent::Completed) && !s.enrolled.iter().any(|f| f == finger) {
            s.enrolled.push(finger.to_string());
        }
        for e in script {
            let _ = tx.send(e);
        }
        Ok(Session { events: rx, stop: Arc::new(AtomicBool::new(false)) })
    }

    fn verify(&self, user: &str) -> Result<Session<VerifyEvent>, String> {
        let mut s = self.inner.lock().unwrap();
        s.calls.push(("verify".into(), user.into(), String::new()));
        let (tx, rx) = channel();
        for e in s.verify_script.clone() {
            let _ = tx.send(e);
        }
        Ok(Session { events: rx, stop: Arc::new(AtomicBool::new(false)) })
    }

    fn delete_all(&self, user: &str) -> Result<(), String> {
        let mut s = self.inner.lock().unwrap();
        s.calls.push(("delete_all".into(), user.into(), String::new()));
        s.enrolled.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finger_ids_read_as_words_and_a_new_print_takes_the_first_free_finger() {
        assert_eq!(finger_label("right-index-finger"), "Right index finger");
        assert_eq!(finger_label("left-thumb"), "Left thumb");
        assert_eq!(next_free_finger(&[]), Some("right-index-finger"));
        assert_eq!(next_free_finger(&["right-index-finger".to_string()]), Some("left-index-finger"));
        let all: Vec<String> = FINGERS.iter().map(|s| s.to_string()).collect();
        assert_eq!(next_free_finger(&all), None);
    }

    #[test]
    fn fprintds_result_strings_map_to_events() {
        assert_eq!(map_enroll("enroll-stage-passed", false), Some((EnrollEvent::StagePassed, false)));
        assert_eq!(map_enroll("enroll-completed", true), Some((EnrollEvent::Completed, true)));
        assert_eq!(map_enroll("enroll-retry-scan", false), Some((EnrollEvent::Retry("retry scan".into()), false)));
        assert_eq!(map_enroll("enroll-data-full", true), Some((EnrollEvent::Failed("data full".into()), true)));
        assert_eq!(map_verify("verify-match", true), Some((VerifyEvent::Match, true)));
        assert_eq!(map_verify("verify-no-match", true), Some((VerifyEvent::NoMatch, true)));
        assert_eq!(map_verify("verify-disconnected", true), Some((VerifyEvent::Failed("disconnected".into()), true)));
    }

    #[test]
    fn the_fake_enrols_verifies_and_deletes() {
        let f = FakeFprint::new(Reader::Connected("Fake sensor".into()), &[]);
        assert_eq!(f.reader(), Reader::Connected("Fake sensor".into()));
        let s = f.enroll("ana", "right-index-finger").unwrap();
        let ev: Vec<_> = s.events.try_iter().collect();
        assert_eq!(ev, [EnrollEvent::StagePassed, EnrollEvent::StagePassed, EnrollEvent::Completed]);
        assert_eq!(f.enrolled("ana").unwrap(), ["right-index-finger"]);
        f.delete_all("ana").unwrap();
        assert!(f.enrolled("ana").unwrap().is_empty());
    }
}

#[cfg(test)]
mod unlock_tests {
    use super::*;

    #[test]
    fn the_unlock_choice_defaults_on_and_is_kept_in_a_file() {
        let dir = std::env::temp_dir().join(format!("skfp-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        set_config_dir_override(Some(dir.clone()));
        assert!(unlock_enabled(), "no file: on");
        set_unlock_enabled(false).unwrap();
        assert!(!unlock_enabled());
        assert_eq!(std::fs::read_to_string(unlock_path()).unwrap().trim(), "off");
        set_unlock_enabled(true).unwrap();
        assert!(unlock_enabled());
        set_config_dir_override(None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
