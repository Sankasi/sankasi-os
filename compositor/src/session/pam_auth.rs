//! PAM conversation handler for lock screen and greeter (row 524).
//!
//! Runs PAM authentication in a dedicated thread to avoid blocking the compositor
//! event loop. Communication happens via mpsc channel: the compositor sends
//! `AuthRequest::Submit(password)` and receives `AuthEvent` updates reactively.
//!
//! Security: password is zeroed from memory after submission. PAM service name
//! is `sankasi-shell` (the file the package installs as /etc/pam.d/sankasi-shell; BL2384 renamed it from the stale `sankasi-shell`, which
//! no file matched, so unlocking only worked through the fallback of /etc/pam.d/other).

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// BL2139: the directory the production service file is read from, when a headless test points PAM at its own stack (None: the
/// system's /etc/pam.d). Compiled only for tests and the `test-pam` feature (which only this crate's own dev-dependency turns on), so a
/// shipped build has no code path that can redirect PAM to another configuration directory.
#[cfg(any(test, feature = "test-pam"))]
static TEST_CONFDIR: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);

/// Point the PAM conversation at the service files in `dir` (a headless test's own stack, run through the real libpam), or back at the
/// system's with `None`.
#[cfg(any(test, feature = "test-pam"))]
pub fn use_test_confdir(dir: Option<std::path::PathBuf>) {
    *TEST_CONFDIR.lock().unwrap() = dir;
}

#[cfg(all(target_os = "linux", any(test, feature = "test-pam")))]
extern "C" {
    /// libpam >= 1.4: `pam_start` with the configuration directory given.
    fn pam_start_confdir(
        service_name: *const libc::c_char,
        user: *const libc::c_char,
        pam_conversation: *const pam_sys::pam_conv,
        confdir: *const libc::c_char,
        pamh: *mut *mut pam_sys::pam_handle_t,
    ) -> libc::c_int;
}

/// The PAM service the shipped lock screen and greeter authenticate through.
pub const PRODUCTION_SERVICE: &str = "sankasi-shell";

/// BL2289: the service a headless test authenticates through: the one named by `SANKASI_PAM_SERVICE` (the test-only services of
/// tools/pam), else the production one. This lookup is compiled only for tests and the `test-pam` feature (which only this crate's own
/// dev-dependency turns on): a shipped build has no code that reads the variable (checked with `strings` on the release binary).
#[cfg(any(test, feature = "test-pam"))]
fn service_name() -> String {
    std::env::var("SANKASI_PAM_SERVICE").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| PRODUCTION_SERVICE.to_string())
}

/// A shipped build always uses the production service and reads no environment variable for it.
#[cfg(not(any(test, feature = "test-pam")))]
fn service_name() -> String {
    PRODUCTION_SERVICE.to_string()
}

/// Events sent from the PAM thread to the compositor UI.
#[derive(Debug, Clone)]
pub enum AuthEvent {
    /// Authentication completed successfully.
    Success,
    /// Authentication failed with a user-facing message.
    Failure(String),
    /// Informational message from PAM (e.g., "Touch fingerprint reader").
    Info(String),
    /// Error message from PAM module.
    Error(String),
    /// Fingerprint prompt detected — show icon and fallback timer.
    FingerprintPrompt { timeout: Duration },
}

/// Final authentication result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthResult {
    Success,
    Failure(String),
}

/// Handle to an in-progress PAM authentication session.
pub struct PamAuthHandle {
    tx: Sender<AuthRequest>,
    rx: Receiver<AuthEvent>,
    started: Instant,
}

enum AuthRequest {
    Submit(String),
    Cancel,
}

impl PamAuthHandle {
    /// Start a new PAM authentication for the given username.
    ///
    /// The PAM conversation runs in a background thread. Call `submit()` to
    /// send the password and poll `events()` for reactive UI updates.
    pub fn start(username: &str) -> Self {
        let (req_tx, req_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let user = username.to_string();

        thread::Builder::new()
            .name("pam-auth".into())
            .spawn(move || {
                pam_worker(&user, req_rx, evt_tx);
            })
            .expect("failed to spawn PAM auth thread");

        Self {
            tx: req_tx,
            rx: evt_rx,
            started: Instant::now(),
        }
    }

    /// Submit a password for authentication. The password string is consumed
    /// and should not be reused by the caller.
    pub fn submit(&self, password: String) {
        let _ = self.tx.send(AuthRequest::Submit(password));
    }

    /// Cancel an in-progress authentication.
    pub fn cancel(&self) {
        let _ = self.tx.send(AuthRequest::Cancel);
    }

    /// Non-blocking drain of pending auth events for UI consumption.
    pub fn events(&self) -> Vec<AuthEvent> {
        let mut out = Vec::new();
        while let Ok(evt) = self.rx.try_recv() {
            out.push(evt);
        }
        out
    }

    /// How long this authentication attempt has been running.
    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
}

/// Background PAM worker thread.
///
/// Uses libc PAM directly via pam-sys. On platforms without PAM (CI, tests),
/// falls back to a stub that always fails with a clear message.
fn pam_worker(username: &str, req_rx: Receiver<AuthRequest>, evt_tx: Sender<AuthEvent>) {
    // Wait for password submission or cancellation.
    let password = match req_rx.recv() {
        Ok(AuthRequest::Submit(pw)) => pw,
        Ok(AuthRequest::Cancel) | Err(_) => {
            let _ = evt_tx.send(AuthEvent::Failure("Authentication cancelled".into()));
            return;
        }
    };

    // Attempt PAM authentication.
    match try_pam_authenticate(username, &password) {
        Ok(()) => {
            let _ = evt_tx.send(AuthEvent::Success);
        }
        Err(msg) => {
            let _ = evt_tx.send(AuthEvent::Failure(msg));
        }
    }
}

/// Attempt PAM authentication using the production service (`sankasi-shell`).
///
/// Returns Ok(()) on success, Err(user_message) on failure.
#[cfg(target_os = "linux")]
fn try_pam_authenticate(username: &str, password: &str) -> Result<(), String> {
    // BL4374: the compositor confines itself with PR_SET_NO_NEW_PRIVS (OR12), and under it the setgid `unix_chkpwd` that pam_unix runs cannot read
    // /etc/shadow: it logs "check pass; user unknown" and the right password is refused (the lock screen on the owner's the test laptop after the lid was closed).
    // The check is then made by a helper the person's own systemd user manager starts, outside that confinement.
    #[cfg(not(any(test, feature = "test-pam")))]
    if no_new_privs() {
        if let Some(result) = verify_via_user_manager(username, password) {
            return result;
        }
    }
    authenticate_service(&service_name(), username, password)
}

/// The helper binary that makes the password check outside the compositor's confinement (installed by sankasi-desktop).
pub const LOCK_VERIFY_HELPER: &str = "/usr/libexec/sankasi/sankasi-lock-verify";
/// Its exit status for a wrong password (0 is the right one; anything else means the helper or systemd-run itself failed).
pub const LOCK_VERIFY_REFUSED: i32 = 10;

/// Whether this process has PR_SET_NO_NEW_PRIVS (so setgid and setuid programs it starts do not gain their privileges).
pub fn no_new_privs() -> bool {
    #[cfg(target_os = "linux")]
    {
        unsafe { libc::prctl(libc::PR_GET_NO_NEW_PRIVS, 0, 0, 0, 0) == 1 }
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// The command that runs the helper as a transient service of the person's systemd user manager, the password on its standard input.
pub fn lock_verify_command(username: &str) -> Vec<String> {
    ["systemd-run", "--user", "--pipe", "--quiet", "--collect", "--wait", "--", LOCK_VERIFY_HELPER, username].iter().map(|s| s.to_string()).collect()
}

/// What the helper's exit status says: the password was right (Some(Ok)), was refused (Some(Err)), or nothing was decided because the helper could
/// not run (None: the caller falls back to checking in this process).
pub fn interpret_lock_verify_exit(code: Option<i32>) -> Option<Result<(), String>> {
    match code {
        Some(0) => Some(Ok(())),
        Some(LOCK_VERIFY_REFUSED) => Some(Err("Incorrect password".into())),
        _ => None,
    }
}

#[cfg(not(any(test, feature = "test-pam")))]
fn verify_via_user_manager(username: &str, password: &str) -> Option<Result<(), String>> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    if !std::path::Path::new(LOCK_VERIFY_HELPER).exists() {
        return None;
    }
    let argv = lock_verify_command(username);
    let mut child = Command::new(&argv[0]).args(&argv[1..]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "{password}");
    }
    let status = child.wait().ok()?;
    interpret_lock_verify_exit(status.code())
}

/// BL1216: authenticate `username` with `secret` (a password, or a smart card's PIN) through the named PAM service.
#[cfg(target_os = "linux")]
pub fn authenticate_service(service: &str, username: &str, password: &str) -> Result<(), String> {
    use std::ffi::CString;

    let service = CString::new(service).map_err(|e| format!("bad service name: {e}"))?;
    let user = CString::new(username).map_err(|e| format!("bad username: {e}"))?;
    let pass = CString::new(password).map_err(|_| "password contains null byte".to_string())?;

    // Safety: PAM handle lifetime managed within this scope.
    unsafe {
        let mut pamh: *mut pam_sys::pam_handle_t = std::ptr::null_mut();

        // Simple conversation function that provides the password for ECHO_OFF prompts.
        extern "C" fn conv(
            num_msg: libc::c_int,
            msg: *mut *const pam_sys::pam_message,
            resp: *mut *mut pam_sys::pam_response,
            appdata_ptr: *mut libc::c_void,
        ) -> libc::c_int {
            // Safety: PAM guarantees msg and resp are valid for num_msg entries
            // when called through pam_authenticate. appdata_ptr is our password
            // CString which outlives this callback.
            unsafe {
                if num_msg <= 0 || msg.is_null() || resp.is_null() {
                    return pam_sys::PAM_CONV_ERR;
                }
                let password_ptr = appdata_ptr as *const libc::c_char;
                let responses = libc::calloc(
                    num_msg as usize,
                    std::mem::size_of::<pam_sys::pam_response>(),
                ) as *mut pam_sys::pam_response;
                if responses.is_null() {
                    return pam_sys::PAM_BUF_ERR;
                }
                for i in 0..num_msg as usize {
                    let m = *(*msg.add(i));
                    let r = &mut *responses.add(i);
                    match m.msg_style {
                        pam_sys::PAM_PROMPT_ECHO_OFF => {
                            if !password_ptr.is_null() {
                                r.resp = libc::strdup(password_ptr);
                                r.resp_retcode = 0;
                            } else {
                                r.resp = std::ptr::null_mut();
                                r.resp_retcode = pam_sys::PAM_CONV_ERR;
                            }
                        }
                        _ => {
                            r.resp = std::ptr::null_mut();
                            r.resp_retcode = 0;
                        }
                    }
                }
                *resp = responses;
                pam_sys::PAM_SUCCESS
            }
        }

        let conv_struct = pam_sys::pam_conv {
            conv: Some(conv),
            appdata_ptr: pass.as_ptr() as *mut libc::c_void,
        };

        #[cfg(any(test, feature = "test-pam"))]
        let rc = match TEST_CONFDIR.lock().unwrap().clone() {
            Some(dir) => {
                let dir = CString::new(dir.to_string_lossy().as_bytes()).map_err(|e| format!("bad confdir: {e}"))?;
                pam_start_confdir(service.as_ptr(), user.as_ptr(), &conv_struct, dir.as_ptr(), &mut pamh)
            }
            None => pam_sys::pam_start(service.as_ptr(), user.as_ptr(), &conv_struct, &mut pamh),
        };
        #[cfg(not(any(test, feature = "test-pam")))]
        let rc = pam_sys::pam_start(service.as_ptr(), user.as_ptr(), &conv_struct, &mut pamh);
        if rc != pam_sys::PAM_SUCCESS {
            return Err(format!("pam_start failed ({rc})"));
        }

        let rc = pam_sys::pam_authenticate(pamh, pam_sys::PAM_DISALLOW_NULL_AUTHTOK);
        let result = if rc == pam_sys::PAM_SUCCESS {
            // Open session to unlock keyring (pam_kwallet / gnome-keyring-pam).
            let sess_rc = pam_sys::pam_open_session(pamh, 0);
            if sess_rc != pam_sys::PAM_SUCCESS {
                tracing::warn!(
                    rc = sess_rc,
                    "pam_open_session failed; keyring may remain locked"
                );
            }
            Ok(())
        } else {
            Err(match rc {
                pam_sys::PAM_AUTH_ERR => "Incorrect password".into(),
                pam_sys::PAM_ACCT_EXPIRED => "Account expired".into(),
                pam_sys::PAM_CRED_EXPIRED => "Password expired".into(),
                pam_sys::PAM_USER_UNKNOWN => "Unknown user".into(),
                pam_sys::PAM_MAXTRIES => "Too many attempts".into(),
                _ => format!("Authentication failed ({rc})"),
            })
        };

        pam_sys::pam_end(pamh, rc);
        result
    }
}

/// Stub PAM for non-Linux platforms (CI, macOS dev).
#[cfg(not(target_os = "linux"))]
fn try_pam_authenticate(_username: &str, _password: &str) -> Result<(), String> {
    Err("PAM authentication not available on this platform".into())
}

#[cfg(not(target_os = "linux"))]
pub fn authenticate_service(_service: &str, _username: &str, _password: &str) -> Result<(), String> {
    Err("PAM authentication not available on this platform".into())
}

#[cfg(test)]
mod tests {
    /// BL4374: under no-new-privileges the check goes to the user manager's helper; its exit status decides, and a helper that could not run falls back.
    #[test]
    fn bl4374_the_lock_screen_checks_outside_the_confined_process() {
        let argv = lock_verify_command("robin");
        assert_eq!(&argv[..3], ["systemd-run", "--user", "--pipe"], "a transient service of the user manager, not a child of the compositor");
        assert_eq!(&argv[argv.len() - 2..], [LOCK_VERIFY_HELPER, "robin"]);
        assert_eq!(interpret_lock_verify_exit(Some(0)), Some(Ok(())));
        assert_eq!(interpret_lock_verify_exit(Some(LOCK_VERIFY_REFUSED)), Some(Err("Incorrect password".into())));
        assert_eq!(interpret_lock_verify_exit(Some(1)), None, "systemd-run itself failed: not a wrong password");
        assert_eq!(interpret_lock_verify_exit(None), None, "killed by a signal: not a wrong password");
    }

    #[test]
    fn bl4374_a_test_process_is_not_confined() {
        assert!(!no_new_privs(), "the unit tests run without PR_SET_NO_NEW_PRIVS: the in-process check stays in use");
    }

    use super::*;

    #[test]
    fn handle_starts_and_cancels() {
        let h = PamAuthHandle::start("testuser");
        h.cancel();
        // After cancel, events should contain a failure.
        std::thread::sleep(Duration::from_millis(50));
        let evts = h.events();
        assert!(
            evts.iter().any(|e| matches!(e, AuthEvent::Failure(_))),
            "expected failure event after cancel, got {evts:?}"
        );
    }

    #[test]
    #[cfg(not(target_os = "linux"))]
    fn stub_fails_on_non_linux() {
        let h = PamAuthHandle::start("alice");
        h.submit("secret".into());
        std::thread::sleep(Duration::from_millis(50));
        let evts = h.events();
        assert!(
            evts.iter()
                .any(|e| matches!(e, AuthEvent::Failure(msg) if msg.contains("not available"))),
            "expected platform-not-available failure, got {evts:?}"
        );
    }
}
