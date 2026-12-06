//! BL1974, BL2111: the greeter runs before any person is chosen, so it cannot read anyone's desktop.json. Large text, high
//! contrast, the on-screen keyboard, Reduce motion and Reduce transparency come from this computer's own configuration,
//! `/etc/sankasi/accessibility.json`, which Settings writes only while the person has "Use on login screen" on (BL2109). It is
//! read at start and again whenever it changes (inotify on its directory, so the atomic rename that replaces it is seen). A
//! missing or unreadable file means the defaults.
use sankasi_ui::theme::Theme;
use std::ffi::{CString, OsString};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub const SYSTEM_FILE: &str = "/etc/sankasi/accessibility.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub reduce_motion: bool,
    pub reduce_transparency: bool,
    pub large_text: bool,
    pub high_contrast: bool,
    pub on_screen_keyboard: bool,
    /// BL2521: screen reader enabled — persists to AccountsService.
    pub screen_reader: bool,
}

pub fn parse(text: &str) -> Flags {
    let v: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let flag = |k: &str| v.get(k).and_then(|b| b.as_bool()).unwrap_or(false);
    // BL2521: screen_reader persists to AccountsService and applies immediately.
    Flags { reduce_motion: flag("reduce_motion"), reduce_transparency: flag("reduce_transparency"), large_text: flag("large_text"), high_contrast: flag("high_contrast"), on_screen_keyboard: flag("on_screen_keyboard"), screen_reader: flag("screen_reader") }
}

/// `SANKASI_GREETER_CONFIG` (tests) else [`SYSTEM_FILE`].
pub fn path() -> PathBuf {
    std::env::var_os("SANKASI_GREETER_CONFIG").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(SYSTEM_FILE))
}

pub fn load(path: &Path) -> Flags {
    std::fs::read_to_string(path).map(|t| parse(&t)).unwrap_or_default()
}

/// The greeter's theme: Obsidian Black with the system's motion and transparency flags.
#[cfg(test)]
pub fn theme(path: &Path) -> Theme {
    let mut t = Theme::dark();
    apply_theme(load(path), &mut t);
    t
}

pub fn apply_theme(f: Flags, t: &mut Theme) {
    t.reduce_motion = f.reduce_motion;
    t.reduce_transparency = f.reduce_transparency;
}

/// Watches the directory of the system file and says when the file was created, replaced, rewritten or removed.
pub struct Watcher {
    fd: OwnedFd,
    name: OsString,
}

impl Watcher {
    pub fn new(path: &Path) -> Option<Watcher> {
        let dir = path.parent()?;
        let name = path.file_name()?.to_os_string();
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return None;
        }
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        let c = CString::new(dir.as_os_str().as_bytes()).ok()?;
        let mask = libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_MOVED_FROM | libc::IN_CREATE | libc::IN_DELETE;
        (unsafe { libc::inotify_add_watch(fd.as_raw_fd(), c.as_ptr(), mask) } >= 0).then_some(Watcher { fd, name })
    }

    /// For the event loop's poll set.
    pub fn fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    /// Drain pending events; true when any of them was about the system file.
    pub fn changed(&self) -> bool {
        let mut buf = [0u8; 4096];
        let mut hit = false;
        loop {
            let n = unsafe { libc::read(self.fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                return hit;
            }
            let (mut off, n) = (0usize, n as usize);
            while off + 16 <= n {
                let len = u32::from_ne_bytes(buf[off + 12..off + 16].try_into().unwrap()) as usize;
                let name = &buf[off + 16..(off + 16 + len).min(n)];
                let name = &name[..name.iter().position(|b| *b == 0).unwrap_or(name.len())];
                hit |= name == self.name.as_bytes();
                off += 16 + len;
            }
        }
    }
}
