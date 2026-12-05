//! The compositor's side: one helper process, started on the first request and kept for the next ones. A request
//! that gets no answer in time kills the helper (the next request starts a new one). A helper that died three times
//! within a minute, or cannot be started at all, is left alone for a minute: requests fail at once meanwhile, so a
//! broken helper never costs the compositor a restart loop.
use crate::{read_reply, write_request, Op, Reply, Status};
use std::io;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Where the deb installs the helper.
pub const HELPER: &str = "/usr/libexec/sankasi/sankasi-decode";

/// The helper: `$SANKASI_DECODE_HELPER` when set (tests, a development tree), else [`HELPER`].
pub fn helper_path() -> PathBuf {
    sankasi_env::var_os("SANKASI_DECODE_HELPER")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(HELPER))
}

const MAX_DEATHS: usize = 3;
const DEATH_WINDOW: Duration = Duration::from_secs(60);
const REST: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// The helper could not be started (not installed?).
    Unavailable(String),
    /// The helper answered no: the input is not one it reads ([`Status`] as a number).
    Refused(u32),
    /// No answer in time: the helper was stopped.
    Timeout,
    /// The helper went away or answered nonsense.
    Failed(String),
    /// The helper kept failing; requests are not tried for a while.
    Resting,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::Unavailable(e) => write!(f, "decode helper unavailable: {e}"),
            DecodeError::Refused(s) => write!(f, "decode helper refused the input (status {s})"),
            DecodeError::Timeout => write!(f, "decode helper took too long and was stopped"),
            DecodeError::Failed(e) => write!(f, "decode helper failed: {e}"),
            DecodeError::Resting => write!(f, "decode helper kept failing; not tried for a minute"),
        }
    }
}

struct Running {
    child: Child,
    stdin: ChildStdin,
    replies: mpsc::Receiver<io::Result<Reply>>,
}

#[derive(Default)]
struct State {
    running: Option<Running>,
    deaths: Vec<Instant>,
    resting_until: Option<Instant>,
    starts: u32,
}

pub struct Decoder {
    path: PathBuf,
    state: Mutex<State>,
}

impl Decoder {
    pub fn new(path: PathBuf) -> Decoder {
        Decoder {
            path,
            state: Mutex::new(State::default()),
        }
    }

    /// The compositor's one decoder, on [`helper_path`].
    pub fn global() -> &'static Decoder {
        static D: OnceLock<Decoder> = OnceLock::new();
        D.get_or_init(|| Decoder::new(helper_path()))
    }

    /// How many helper processes this decoder started (tests: one for many requests, a new one after a kill).
    pub fn starts(&self) -> u32 {
        self.state.lock().map(|s| s.starts).unwrap_or(0)
    }

    /// The pid of the helper running now, if any.
    pub fn pid(&self) -> Option<u32> {
        self.state
            .lock()
            .ok()?
            .running
            .as_ref()
            .map(|r| r.child.id())
    }

    pub fn request(
        &self,
        op: Op,
        a: u32,
        b: u32,
        payload: &[u8],
        timeout: Duration,
    ) -> Result<Reply, DecodeError> {
        let mut st = self
            .state
            .lock()
            .map_err(|_| DecodeError::Failed("poisoned".into()))?;
        if let Some(t) = st.resting_until {
            if Instant::now() < t {
                return Err(DecodeError::Resting);
            }
            st.resting_until = None;
        }
        if st.running.is_none() {
            match spawn(&self.path) {
                Ok(r) => {
                    st.starts += 1;
                    st.running = Some(r);
                }
                Err(e) => {
                    // not installed or not runnable: do not try at every icon
                    st.resting_until = Some(Instant::now() + REST);
                    return Err(DecodeError::Unavailable(format!(
                        "{}: {e}",
                        self.path.display()
                    )));
                }
            }
        }
        let r = st.running.as_mut().unwrap();
        if let Err(e) = write_request(&mut r.stdin, op, a, b, payload) {
            died(&mut st);
            return Err(DecodeError::Failed(e.to_string()));
        }
        match r.replies.recv_timeout(timeout) {
            Ok(Ok(rep)) if rep.status == Status::Ok as u32 => Ok(rep),
            Ok(Ok(rep)) => Err(DecodeError::Refused(rep.status)),
            Ok(Err(e)) => {
                died(&mut st);
                Err(DecodeError::Failed(e.to_string()))
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                died(&mut st);
                Err(DecodeError::Timeout)
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                died(&mut st);
                Err(DecodeError::Failed("the helper exited".into()))
            }
        }
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        if let Ok(st) = self.state.get_mut() {
            if let Some(mut r) = st.running.take() {
                let _ = r.child.kill();
                let _ = r.child.wait();
            }
        }
    }
}

fn died(st: &mut State) {
    if let Some(mut r) = st.running.take() {
        let _ = r.child.kill();
        let _ = r.child.wait();
    }
    let now = Instant::now();
    st.deaths.retain(|t| now.duration_since(*t) < DEATH_WINDOW);
    st.deaths.push(now);
    if st.deaths.len() >= MAX_DEATHS {
        st.resting_until = Some(now + REST);
        st.deaths.clear();
    }
}

fn spawn(path: &std::path::Path) -> io::Result<Running> {
    let mut child = Command::new(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env_clear()
        .spawn()?;
    let stdin = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let (tx, replies) = mpsc::channel();
    std::thread::Builder::new()
        .name("decode-replies".into())
        .spawn(move || loop {
            let r = read_reply(&mut stdout);
            let end = r.is_err();
            if tx.send(r).is_err() || end {
                return;
            }
        })?;
    Ok(Running {
        child,
        stdin,
        replies,
    })
}
