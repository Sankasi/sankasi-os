//! Running polkit's authentication helper (or a scripted stand-in for tests).

use std::io::{BufRead, BufReader, Write};

use crate::protocol::{self, HelperLine};

/// One running helper: lines out, lines in.
pub trait HelperSession: Send {
    /// Next stdout line, `None` at end of output.
    fn read_line(&mut self) -> Option<String>;
    fn write_line(&mut self, line: &str) -> std::io::Result<()>;
}

/// Starts helper sessions for a user and cookie.
pub trait HelperLauncher: Send + Sync {
    fn start(&self, username: &str, cookie: &str) -> std::io::Result<Box<dyn HelperSession>>;
}

/// Where Debian puts the setuid helper; `SANKASI_POLKIT_HELPER` overrides it.
pub fn default_helper_path() -> std::path::PathBuf {
    std::env::var_os("SANKASI_POLKIT_HELPER")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "/usr/lib/polkit-1/polkit-agent-helper-1".into())
}

/// The real `polkit-agent-helper-1`.
pub struct RealHelper {
    pub path: std::path::PathBuf,
}

impl Default for RealHelper {
    fn default() -> Self {
        Self { path: default_helper_path() }
    }
}

struct ProcessSession {
    child: std::process::Child,
    out: BufReader<std::process::ChildStdout>,
}

impl HelperSession for ProcessSession {
    fn read_line(&mut self) -> Option<String> {
        let mut s = String::new();
        match self.out.read_line(&mut s) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(s),
        }
    }
    fn write_line(&mut self, line: &str) -> std::io::Result<()> {
        let stdin = self.child.stdin.as_mut().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::BrokenPipe, "no stdin"))?;
        stdin.write_all(line.as_bytes())?;
        stdin.flush()
    }
}

impl Drop for ProcessSession {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl HelperLauncher for RealHelper {
    fn start(&self, username: &str, cookie: &str) -> std::io::Result<Box<dyn HelperSession>> {
        let mut child = std::process::Command::new(&self.path)
            .arg(username)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        let out = BufReader::new(child.stdout.take().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::Other, "no stdout"))?);
        let mut s = ProcessSession { child, out };
        s.write_line(&format!("{}\n", cookie))?; // the cookie is the first line the helper reads
        Ok(Box::new(s))
    }
}

/// Result of one password attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttemptResult {
    Success,
    /// Wrong password (or another PAM failure) with the text to show.
    Failure(String),
    /// The helper could not be run or ended without a verdict.
    HelperError(String),
}

/// Run one attempt: start the helper, answer its password prompt with `password`, and return its verdict.
pub fn authenticate(launcher: &dyn HelperLauncher, username: &str, cookie: &str, password: &str) -> AttemptResult {
    let mut session = match launcher.start(username, cookie) {
        Ok(s) => s,
        Err(e) => return AttemptResult::HelperError(format!("cannot run the authentication helper: {e}")),
    };
    let mut answered = false;
    let mut last_error = String::new();
    while let Some(line) = session.read_line() {
        match protocol::parse_line(&line) {
            HelperLine::Prompt { .. } => {
                if answered {
                    // a second prompt means the first answer was refused
                    return AttemptResult::Failure(if last_error.is_empty() { "Incorrect password".into() } else { last_error });
                }
                answered = true;
                if let Err(e) = session.write_line(&protocol::password_line(password)) {
                    return AttemptResult::HelperError(format!("cannot answer the helper: {e}"));
                }
            }
            HelperLine::Error(t) => last_error = t,
            HelperLine::Info(_) | HelperLine::Other(_) => {}
            HelperLine::Success => return AttemptResult::Success,
            HelperLine::Failure => {
                return AttemptResult::Failure(if last_error.is_empty() { "Incorrect password".into() } else { last_error });
            }
        }
    }
    AttemptResult::HelperError("the authentication helper ended without an answer".into())
}

/// A helper stand-in for tests: asks for a password, accepts exactly `accepts`.
pub struct ScriptedHelper {
    pub user: String,
    pub accepts: String,
}

struct ScriptedSession {
    accepts: String,
    state: u8, // 0 = need cookie, 1 = prompt sent, 2 = verdict pending
    queue: std::collections::VecDeque<String>,
    got_cookie: bool,
}

impl HelperSession for ScriptedSession {
    fn read_line(&mut self) -> Option<String> {
        self.queue.pop_front()
    }
    fn write_line(&mut self, line: &str) -> std::io::Result<()> {
        if !self.got_cookie {
            self.got_cookie = true;
            self.queue.push_back("PAM_PROMPT_ECHO_OFF Password:\n".into());
            self.state = 1;
        } else if self.state == 1 {
            if line.trim_end_matches('\n') == self.accepts {
                self.queue.push_back("SUCCESS\n".into());
            } else {
                self.queue.push_back("PAM_ERROR_MSG Authentication failure\n".into());
                self.queue.push_back("FAILURE\n".into());
            }
            self.state = 2;
        }
        Ok(())
    }
}

impl HelperLauncher for ScriptedHelper {
    fn start(&self, username: &str, cookie: &str) -> std::io::Result<Box<dyn HelperSession>> {
        if username != self.user {
            return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no such user"));
        }
        let mut s = ScriptedSession { accepts: self.accepts.clone(), state: 0, queue: Default::default(), got_cookie: false };
        s.write_line(&format!("{cookie}\n"))?;
        Ok(Box::new(s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h() -> ScriptedHelper {
        ScriptedHelper { user: "robin".into(), accepts: "right".into() }
    }

    #[test]
    fn the_right_password_succeeds() {
        assert_eq!(authenticate(&h(), "robin", "cookie-1", "right"), AttemptResult::Success);
    }

    #[test]
    fn a_wrong_password_fails_with_the_helpers_message() {
        assert_eq!(authenticate(&h(), "robin", "cookie-1", "wrong"), AttemptResult::Failure("Authentication failure".into()));
    }

    #[test]
    fn an_unknown_user_is_a_helper_error() {
        match authenticate(&h(), "nobody", "c", "x") {
            AttemptResult::HelperError(m) => assert!(m.contains("cannot run"), "{m}"),
            other => panic!("{other:?}"),
        }
    }

    /// The real helper path speaks the same protocol: a fake helper script (cookie on stdin, prompt, verdict).
    #[test]
    fn the_real_launcher_drives_a_helper_executable() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("helper.sh");
        std::fs::write(
            &p,
            "#!/bin/sh\nread cookie\necho \"PAM_PROMPT_ECHO_OFF Password:\"\nread pw\nif [ \"$pw\" = secret ] && [ \"$cookie\" = ck ]; then echo SUCCESS; else echo PAM_ERROR_MSG Bad; echo FAILURE; fi\n",
        )
        .unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        let real = RealHelper { path: p };
        assert_eq!(authenticate(&real, "u", "ck", "secret"), AttemptResult::Success);
        assert_eq!(authenticate(&real, "u", "ck", "nope"), AttemptResult::Failure("Bad".into()));
        let missing = RealHelper { path: "/nonexistent/helper".into() };
        assert!(matches!(authenticate(&missing, "u", "ck", "x"), AttemptResult::HelperError(_)));
    }
}
