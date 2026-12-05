//! PTY management for the terminal: a real pseudo-terminal with the user's shell on its slave side.
//!
//! Until 25 Nov this was a stub that spawned nothing, read nothing and wrote nothing: keys were only drawn into the
//! grid, the prompt was a string the app printed itself, and no command ever ran (the test machine: `echo hello` Return showed no
//! `hello` and no new prompt). Tabs made in unit tests still have no PTY (`Tab::new`); the app spawns one per tab.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

/// BL2208: how a shell ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitStatus {
    /// `exit N`
    Code(i32),
    /// killed by a signal
    Signal(i32),
}

impl ExitStatus {
    /// Zero is a clean exit; anything else (a non-zero code, a signal) is not.
    pub fn is_clean(self) -> bool {
        self == ExitStatus::Code(0)
    }

    /// The line the tab shows.
    pub fn describe(self) -> String {
        match self {
            ExitStatus::Code(c) => format!("Shell exited with status {c}"),
            ExitStatus::Signal(s) => {
                let name = match s {
                    1 => " (SIGHUP)",
                    2 => " (SIGINT)",
                    6 => " (SIGABRT)",
                    9 => " (SIGKILL)",
                    11 => " (SIGSEGV)",
                    15 => " (SIGTERM)",
                    _ => "",
                };
                format!("Shell was killed by signal {s}{name}")
            }
        }
    }
}

/// A shell running on a pseudo-terminal.
pub struct PtySession {
    /// The master side: the shell's output is read here and the keys written here. Non-blocking.
    master: OwnedFd,
    child: Child,
}

impl PtySession {
    /// Start `shell` (an interactive shell; `args` after it) on a new PTY of `cols` x `rows`, in `cwd` when given.
    pub fn spawn(
        shell: &str,
        args: &[&str],
        cwd: Option<&str>,
        cols: usize,
        rows: usize,
        env: &[(&str, &str)],
    ) -> io::Result<Self> {
        Self::spawn_opts(shell, args, cwd, cols, rows, env, false)
    }

    /// `spawn`, with `login`: the program is started as a login shell (its argv[0] is the name with a leading `-`). TERM is
    /// xterm-256color and COLORTERM truecolor unless `env` says otherwise (BL2209).
    pub fn spawn_opts(
        shell: &str,
        args: &[&str],
        cwd: Option<&str>,
        cols: usize,
        rows: usize,
        env: &[(&str, &str)],
        login: bool,
    ) -> io::Result<Self> {
        let mut master: libc::c_int = -1;
        let mut slave: libc::c_int = -1;
        let ws = winsize(cols, rows);
        // SAFETY: openpty writes the two descriptors; the name and termios pointers may be null.
        let r = unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null(),
                &ws,
            )
        };
        if r != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: both descriptors were just opened by openpty and are owned here.
        let (master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
        // the shell must not inherit the master
        set_cloexec(master.as_raw_fd());
        let mut cmd = Command::new(shell);
        if login {
            let name = std::path::Path::new(shell).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| shell.to_string());
            cmd.arg0(format!("-{name}"));
        }
        cmd.args(args)
            .stdin(Stdio::from(slave.try_clone()?))
            .stdout(Stdio::from(slave.try_clone()?))
            .stderr(Stdio::from(slave))
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor");
        for (k, v) in env {
            cmd.env(k, v);
        }
        if let Some(dir) = cwd.filter(|d| !d.is_empty() && std::path::Path::new(d).is_dir()) {
            cmd.current_dir(dir);
        } else if let Some(home) = std::env::var_os("HOME") {
            cmd.current_dir(home);
        }
        // SAFETY: only async-signal-safe calls between fork and exec: a new session, the PTY as its controlling
        // terminal (stdin is the slave by now), default signal handling (the app ignores SIGPIPE).
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() < 0 {
                    return Err(io::Error::last_os_error());
                }
                if libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                libc::signal(libc::SIGPIPE, libc::SIG_DFL);
                Ok(())
            });
        }
        let child = cmd.spawn()?;
        set_nonblocking(master.as_raw_fd());
        Ok(Self { master, child })
    }

    /// The master descriptor, for waiting on output.
    pub fn fd(&self) -> RawFd {
        self.master.as_raw_fd()
    }

    /// Read what the shell wrote, without blocking. `Ok(0)` when nothing is waiting; `Err` once the shell side is
    /// closed (the shell exited).
    pub fn read_output(&self, buf: &mut [u8]) -> io::Result<usize> {
        // SAFETY: reads into a buffer we own, at most its length.
        let n = unsafe { libc::read(self.fd(), buf.as_mut_ptr().cast(), buf.len()) };
        if n > 0 {
            return Ok(n as usize);
        }
        if n == 0 {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
        }
        let e = io::Error::last_os_error();
        match e.kind() {
            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted => Ok(0),
            _ => Err(e),
        }
    }

    /// Write keys to the shell. Returns the bytes written (a full PTY buffer drops the rest).
    pub fn write_input(&self, data: &[u8]) -> usize {
        let mut done = 0;
        while done < data.len() {
            // SAFETY: writes from a slice we own, at most its remaining length.
            let n = unsafe {
                libc::write(self.fd(), data[done..].as_ptr().cast(), data.len() - done)
            };
            if n <= 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                if e.kind() == io::ErrorKind::WouldBlock {
                    // the shell is not reading yet: wait for room briefly rather than lose the keys
                    let mut p = libc::pollfd {
                        fd: self.fd(),
                        events: libc::POLLOUT,
                        revents: 0,
                    };
                    // SAFETY: one pollfd we own.
                    if unsafe { libc::poll(&mut p, 1, 100) } > 0 {
                        continue;
                    }
                }
                break;
            }
            done += n as usize;
        }
        done
    }

    /// Tell the shell the terminal's new size (SIGWINCH reaches it).
    pub fn resize(&self, cols: usize, rows: usize) {
        let ws = winsize(cols, rows);
        // SAFETY: TIOCSWINSZ reads the winsize we pass.
        unsafe {
            libc::ioctl(self.fd(), libc::TIOCSWINSZ, &ws);
        }
    }

    /// Whether the shell has exited.
    pub fn exited(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(Some(_)))
    }

    /// BL2208: how the shell ended; waits briefly for it (the PTY closing means it is on its way out). None when it cannot be told.
    pub fn wait_exit(&mut self) -> Option<ExitStatus> {
        use std::os::unix::process::ExitStatusExt;
        for _ in 0..200 {
            match self.child.try_wait() {
                Ok(Some(st)) => return st.code().map(ExitStatus::Code).or_else(|| st.signal().map(ExitStatus::Signal)),
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(5)),
                Err(_) => return None,
            }
        }
        None
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        // the tab is gone: its shell goes too (SIGHUP, as a closed terminal window does)
        // SAFETY: a signal to our own child.
        unsafe {
            libc::kill(self.child.id() as libc::pid_t, libc::SIGHUP);
        }
        let _ = self.child.try_wait();
    }
}

fn winsize(cols: usize, rows: usize) -> libc::winsize {
    libc::winsize {
        ws_row: rows.clamp(1, u16::MAX as usize) as u16,
        ws_col: cols.clamp(1, u16::MAX as usize) as u16,
        ws_xpixel: 0,
        ws_ypixel: 0,
    }
}

fn set_nonblocking(fd: RawFd) {
    // SAFETY: fcntl on a descriptor we own.
    unsafe {
        let fl = libc::fcntl(fd, libc::F_GETFL);
        libc::fcntl(fd, libc::F_SETFL, fl | libc::O_NONBLOCK);
    }
}

fn set_cloexec(fd: RawFd) {
    // SAFETY: fcntl on a descriptor we own.
    unsafe {
        let fl = libc::fcntl(fd, libc::F_GETFD);
        libc::fcntl(fd, libc::F_SETFD, fl | libc::FD_CLOEXEC);
    }
}

/// Modifier presses are part of a paste confirmation chord, not a different action.
pub(crate) fn is_modifier_key(keycode: u32) -> bool {
    matches!(keycode, 29 | 42 | 54 | 56 | 97 | 100 | 125 | 126)
}

/// Whether a key types a character through the keyboard layout in force (letters, digits, punctuation, space, the extra
/// 102nd key, the keypad digits). The toolkit turns such a press into a `TextInput` with the layout's own character (xkb:
/// DE, FR, ...), and that text is what the shell must get; `key_bytes` is the US table and is only right for the US layout.
/// Return, Backspace, Tab, Esc, the arrows, Home/End, Page Up/Down, Insert and Delete are not text: they keep their bytes.
pub fn is_text_key(keycode: u32) -> bool {
    matches!(keycode, 2..=13 | 16..=27 | 30..=41 | 43..=53 | 57 | 86 | 55 | 71..=83)
}

/// The bytes a key sends to the shell (xterm conventions), or None for a key that sends nothing.
/// `keycode` is a Linux evdev code; Return sends `\r` (the line discipline turns it into `\n` for the shell).
pub fn key_bytes(keycode: u32, shift: bool, ctrl: bool) -> Option<Vec<u8>> {
    // the character a key types, unshifted and shifted (US layout)
    let ch: Option<(char, char)> = match keycode {
        2..=11 => {
            let plain = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'];
            let shifted = ['!', '@', '#', '$', '%', '^', '&', '*', '(', ')'];
            let i = (keycode - 2) as usize;
            Some((plain[i], shifted[i]))
        }
        12 => Some(('-', '_')),
        13 => Some(('=', '+')),
        16..=25 => {
            let c = ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p'][(keycode - 16) as usize];
            Some((c, c.to_ascii_uppercase()))
        }
        26 => Some(('[', '{')),
        27 => Some((']', '}')),
        30..=38 => {
            let c = ['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l'][(keycode - 30) as usize];
            Some((c, c.to_ascii_uppercase()))
        }
        39 => Some((';', ':')),
        40 => Some(('\'', '"')),
        41 => Some(('`', '~')),
        43 => Some(('\\', '|')),
        44..=50 => {
            let c = ['z', 'x', 'c', 'v', 'b', 'n', 'm'][(keycode - 44) as usize];
            Some((c, c.to_ascii_uppercase()))
        }
        51 => Some((',', '<')),
        52 => Some(('.', '>')),
        53 => Some(('/', '?')),
        57 => Some((' ', ' ')),
        _ => None,
    };
    if let Some((plain, shifted)) = ch {
        if ctrl {
            // Ctrl+letter (and the few others xterm maps): the control code
            let c = plain.to_ascii_lowercase();
            return match c {
                'a'..='z' => Some(vec![c as u8 & 0x1f]),
                ' ' | '2' => Some(vec![0]),
                '[' => Some(vec![0x1b]),
                '\\' => Some(vec![0x1c]),
                ']' => Some(vec![0x1d]),
                _ => None,
            };
        }
        let c = if shift { shifted } else { plain };
        let mut b = [0u8; 4];
        return Some(c.encode_utf8(&mut b).as_bytes().to_vec());
    }
    let seq: &[u8] = match keycode {
        28 | 96 => b"\r",   // Return, keypad Enter
        14 => b"\x7f",      // Backspace (DEL, as the line discipline's erase character)
        15 => b"\t",        // Tab
        1 => b"\x1b",       // Esc
        103 => b"\x1b[A",   // Up
        108 => b"\x1b[B",   // Down
        106 => b"\x1b[C",   // Right
        105 => b"\x1b[D",   // Left
        102 => b"\x1b[H",   // Home
        107 => b"\x1b[F",   // End
        111 => b"\x1b[3~",  // Delete
        110 => b"\x1b[2~",  // Insert
        104 => b"\x1b[5~",  // Page Up
        109 => b"\x1b[6~",  // Page Down
        _ => return None,
    };
    Some(seq.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn return_sends_carriage_return_and_keys_their_characters() {
        assert_eq!(key_bytes(28, false, false).unwrap(), b"\r");
        assert_eq!(key_bytes(18, false, false).unwrap(), b"e");
        assert_eq!(key_bytes(18, true, false).unwrap(), b"E");
        assert_eq!(key_bytes(46, false, true).unwrap(), [0x03], "Ctrl+C");
        assert_eq!(key_bytes(14, false, false).unwrap(), [0x7f]);
        assert_eq!(key_bytes(52, false, false).unwrap(), b".");
        assert!(key_bytes(59, false, false).is_none(), "F1 sends nothing here");
    }

    /// the test machine 25 Nov: `echo hello` Return showed no `hello` and no new prompt: no shell ran at all. A real PTY with a
    /// real shell: the keys go in, the command's output and the next prompt come out.
    #[test]
    fn a_command_typed_into_the_pty_runs_and_its_output_and_the_next_prompt_come_back() {
        let pty = PtySession::spawn(
            "/bin/sh",
            &["-i"],
            None,
            80,
            24,
            &[("PS1", "PROMPT$ "), ("ENV", "/dev/null")],
        )
        .expect("a PTY with a shell");
        let mut out = Vec::new();
        let read_until = |out: &mut Vec<u8>, want: &dyn Fn(&str) -> bool| {
            let t0 = std::time::Instant::now();
            let mut buf = [0u8; 4096];
            while t0.elapsed() < std::time::Duration::from_secs(10) {
                match pty.read_output(&mut buf) {
                    Ok(0) => std::thread::sleep(std::time::Duration::from_millis(10)),
                    Ok(n) => out.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if want(&String::from_utf8_lossy(out)) {
                    return true;
                }
            }
            false
        };
        assert!(read_until(&mut out, &|s| s.contains("PROMPT$ ")), "the first prompt: {:?}", String::from_utf8_lossy(&out));
        for k in [18, 46, 35, 24, 57, 35, 18, 38, 38, 24, 28] {
            // e c h o space h e l l o Return
            pty.write_input(&key_bytes(k, false, false).unwrap());
        }
        assert!(
            read_until(&mut out, &|s| s.matches("PROMPT$ ").count() >= 2),
            "a second prompt after the command: {:?}",
            String::from_utf8_lossy(&out)
        );
        let s = String::from_utf8_lossy(&out);
        assert!(
            s.split(['\r', '\n']).any(|l| l == "hello"),
            "`hello` on a line of its own: {s:?}"
        );
    }
}

#[cfg(test)]
mod layout_text_tests {
    use super::*;

    /// After Super+Space switches to DE the shell must get the German characters the layout types, not the US table's.
    /// The same key code (evdev 21, the Y key of a US board) types `z` in DE: the keycode table says `y`.
    #[test]
    fn a_character_key_is_typed_from_the_layout_not_the_us_keycode_table() {
        use xkbcommon::xkb;
        let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let state_for = |layout: &str| {
            let km = xkb::Keymap::new_from_names(&ctx, "", "", layout, "", None, xkb::KEYMAP_COMPILE_NO_FLAGS).expect("keymap");
            xkb::State::new(&km)
        };
        let (us, de) = (state_for("us"), state_for("de"));
        let text = |s: &xkb::State, code: u32| s.key_get_utf8(xkb::Keycode::new(code + 8));
        // evdev 21 (Y position): "y" in US, "z" in DE; 44 (Z position): "z" in US, "y" in DE; 12 (minus): "-" vs "ß"
        assert_eq!((text(&us, 21), text(&de, 21)), ("y".to_string(), "z".to_string()));
        assert_eq!((text(&us, 44), text(&de, 44)), ("z".to_string(), "y".to_string()));
        assert_eq!(text(&de, 12), "ß");
        // the old path wrote key_bytes(): the US characters whatever the layout
        assert_eq!(key_bytes(21, false, false), Some(b"y".to_vec()), "the US table (what DE users got)");
        // the fix: those keys are text keys, so the terminal waits for the TextInput carrying the layout's character
        for code in [21u32, 44, 12, 26, 39, 40, 41, 43, 51, 52, 53, 86, 57] {
            assert!(is_text_key(code), "key {code} types text through the layout");
        }
        // everything that is not text keeps its bytes
        for code in [28u32, 14, 15, 1, 103, 108, 105, 106, 102, 107, 104, 109, 110, 111] {
            assert!(!is_text_key(code), "key {code} is not a text key");
            assert!(key_bytes(code, false, false).is_some(), "key {code} still sends its escape sequence");
        }
    }
}
