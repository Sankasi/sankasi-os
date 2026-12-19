//! BL10087: the open folder updates live, the way Finder does. The folder on screen is watched with inotify
//! (no polling): a file another process creates, renames, deletes or grows is seen through the kernel's queue and
//! the view reloads once the events quiet down for [`DEBOUNCE_MS`], so a burst (a download, an extraction, a
//! `make install`) collapses into a single reload. The Trash's own directory is watched by the same descriptor so
//! the sidebar's Trash count keeps up. A lost event (queue overflow) is answered with one reload of the folder.
#![allow(dead_code)] // BL4845 warnings sweep: items used by main.rs / tests, some unused in some builds
use inotify::{EventMask, Inotify, WatchMask};
use std::os::fd::{AsRawFd, RawFd};
use std::path::{Path, PathBuf};

/// How quiet the event stream must be before the view reloads (the backlog row: "debounce bursts (100 ms)").
pub const DEBOUNCE_MS: u128 = 100;

/// The suffixes a browser leaves on a file that is still downloading: Chrome/Safari `.crdownload`, Firefox
/// `.part`, Edge/Opera `.download`. A listed entry carrying one of these is a download in progress.
pub const PARTIAL_SUFFIXES: [&str; 4] = [".crdownload", ".part", ".partial", ".download"];

/// The partial-download suffix `name` ends with, if any.
pub fn partial_suffix(name: &str) -> Option<&'static str> {
    PARTIAL_SUFFIXES.iter().copied().find(|s| name.len() > s.len() && name.ends_with(s))
}

/// What a drain of the watcher saw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LiveEvents {
    /// The open folder changed (create, delete, rename, write, attributes).
    pub folder: bool,
    /// The Trash directory changed; the sidebar's Trash count must redraw.
    pub trash: bool,
}

impl LiveEvents {
    pub fn any(self) -> bool {
        self.folder || self.trash
    }
}

/// The watch on the open folder (and on the Trash directory), over one inotify descriptor.
pub struct LiveWatcher {
    ino: Inotify,
    /// The Trash directory has its own descriptor: whichever queue an event came from, its meaning is known
    /// without comparing watch descriptors.
    trash: Option<Inotify>,
    dir: PathBuf,
    /// The kernel dropped events (queue overflow); the answer is one reload of the folder.
    overflow: bool,
}

/// Everything a live watch must see: creation, deletion, both ends of a rename, a close after writes,
/// and attribute changes (a growing file's size and mtime).
fn masks() -> WatchMask {
    WatchMask::CREATE | WatchMask::DELETE | WatchMask::MOVED_FROM | WatchMask::MOVED_TO | WatchMask::CLOSE_WRITE | WatchMask::ATTRIB
}

impl LiveWatcher {
    /// Watch `dir` and (when it exists) `trash`.
    pub fn watch(dir: &Path, trash: Option<&Path>) -> std::io::Result<LiveWatcher> {
        let mut ino = Inotify::init()?;
        ino.add_watch(dir, masks())?;
        let trash = trash.filter(|t| t.is_dir()).and_then(|t| Inotify::init().ok().and_then(|mut ti| ti.add_watch(t, masks()).map(|_| ti).ok()));
        Ok(LiveWatcher { ino, trash, dir: dir.to_path_buf(), overflow: false })
    }

    /// The folder this watcher watches.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The descriptors the window loop waits on (the folder's, and the Trash's when there is one).
    pub fn fds(&self) -> Vec<RawFd> {
        let mut fds = vec![self.ino.as_raw_fd()];
        if let Some(t) = &self.trash {
            fds.push(t.as_raw_fd());
        }
        fds
    }

    /// Read what happened on one queue since the last drain (never blocks). A queue overflow counts as a change
    /// of the folder: the events were lost and the folder must be read again.
    fn drain_one(ino: &mut Inotify, overflow: &mut bool) -> bool {
        let mut any = false;
        let mut buf = [0u8; 8192];
        loop {
            let events = match ino.read_events(&mut buf) {
                Ok(e) => e.collect::<Vec<_>>(),
                Err(_) => break,
            };
            if events.is_empty() {
                break;
            }
            any = true;
            for ev in events {
                if ev.mask.contains(EventMask::Q_OVERFLOW) {
                    *overflow = true;
                }
            }
        }
        any
    }

    /// Read what happened since the last drain (never blocks).
    pub fn drain(&mut self) -> LiveEvents {
        let mut out = LiveEvents::default();
        if Self::drain_one(&mut self.ino, &mut self.overflow) {
            out.folder = true;
        }
        if let Some(t) = &mut self.trash {
            if Self::drain_one(t, &mut false) {
                out.trash = true;
            }
        }
        if std::mem::take(&mut self.overflow) {
            out.folder = true;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_suffix_recognises_the_browser_tmp_names() {
        assert_eq!(partial_suffix("movie.mkv.crdownload"), Some(".crdownload"));
        assert_eq!(partial_suffix("archive.tar.gz.part"), Some(".part"));
        assert_eq!(partial_suffix("setup.download"), Some(".download"));
        // A bare suffix is not a file: ".part" alone would be a hidden file named "part".
        assert_eq!(partial_suffix(".part"), None);
        assert_eq!(partial_suffix("report.pdf"), None);
        assert_eq!(partial_suffix("partial.txt"), None);
        assert_eq!(partial_suffix(".crdownloadx"), None);
    }
}