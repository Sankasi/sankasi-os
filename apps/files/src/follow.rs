//! BL2005: Files follows the service files live. The Shared links panel and the Managed badges refresh when `shares.json` or
//! `managed.json` change on disk. The services replace those files atomically (rename), so the folder is watched with inotify,
//! with no polling; when the kernel's queue overflows (events were lost) the answer is one rescan of both files.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use inotify::{EventMask, Inotify, WatchMask};
use std::os::fd::{AsRawFd, RawFd};
use std::path::{Path, PathBuf};

pub const SHARES: &str = "shares.json";
pub const MANAGED: &str = "managed.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changed {
    pub shares: bool,
    pub managed: bool,
}

impl Changed {
    pub fn any(self) -> bool {
        self.shares || self.managed
    }
}

pub struct Follower {
    ino: Inotify,
    pub dir: PathBuf,
    /// Overflows answered with a rescan.
    pub rescans: usize,
    forced_overflow: bool,
}

impl Follower {
    pub fn watch(dir: &Path) -> std::io::Result<Follower> {
        std::fs::create_dir_all(dir)?;
        let mut ino = Inotify::init()?;
        ino.add_watch(dir, WatchMask::CLOSE_WRITE | WatchMask::MOVED_TO | WatchMask::CREATE | WatchMask::DELETE | WatchMask::MOVED_FROM)?;
        Ok(Follower { ino, dir: dir.to_path_buf(), rescans: 0, forced_overflow: false })
    }

    /// The descriptor the window loop waits on.
    pub fn fd(&self) -> RawFd {
        self.ino.as_raw_fd()
    }

    /// Tests: behave as if the kernel dropped events.
    pub fn force_overflow(&mut self) {
        self.forced_overflow = true;
    }

    /// Read what happened (never blocks).
    pub fn poll(&mut self) -> Changed {
        let mut out = Changed::default();
        let mut buf = [0u8; 4096];
        loop {
            let events = match self.ino.read_events(&mut buf) {
                Ok(e) => e,
                Err(_) => break,
            };
            let mut any = false;
            for ev in events {
                any = true;
                if ev.mask.contains(EventMask::Q_OVERFLOW) {
                    self.forced_overflow = true;
                    continue;
                }
                match ev.name.and_then(|n| n.to_str()) {
                    Some(SHARES) => out.shares = true,
                    Some(MANAGED) => out.managed = true,
                    _ => {}
                }
            }
            if !any {
                break;
            }
        }
        if std::mem::take(&mut self.forced_overflow) {
            // events were lost: look at both files again, once
            self.rescans += 1;
            out = Changed { shares: true, managed: true };
        }
        out
    }
}
