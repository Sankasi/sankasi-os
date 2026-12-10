//! BL2033 (files-browser-ux.txt p.20 and p.12): what a permanent delete says about secure erase. Shift+Delete asks with the result of an
//! eligibility check for the storage the files are on, and states that secure erase is not guaranteed on SSDs, copy-on-write file
//! systems or remote storage. Files offers no secure-erase action; the text only tells the truth about what a delete does.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::Path;

/// What the check looks at: the file system, whether the disk spins, whether the place is remote.
#[derive(Clone, Debug, PartialEq)]
pub struct Storage {
    pub fs: String,
    /// `Some(false)`: a flash disk (SSD); `None`: not known.
    pub rotational: Option<bool>,
    pub remote: bool,
}

/// The first two lines of the caveat: always shown with a permanent delete.
pub const CAVEAT: [&str; 2] = ["Secure erase is not guaranteed on SSDs,", "copy-on-write file systems or remote storage."];

thread_local! {
    static OVERRIDE: std::cell::RefCell<Option<Storage>> = const { std::cell::RefCell::new(None) };
}

/// Test hook: the storage every check sees.
pub fn set_storage_for_test(s: Option<Storage>) {
    OVERRIDE.with(|o| *o.borrow_mut() = s);
}

fn cow(fs: &str) -> bool {
    matches!(fs, "btrfs" | "zfs" | "bcachefs" | "f2fs" | "nilfs2")
}

/// The storage `path` is on, from the mount table and the disk's queue file.
pub fn storage_of(path: &Path) -> Storage {
    if let Some(s) = OVERRIDE.with(|o| o.borrow().clone()) {
        return s;
    }
    let text = path.to_string_lossy();
    if text.contains("sftp:") || text.contains("/gvfs/") || text.starts_with("smb://") || text.starts_with("sftp://") {
        return Storage { fs: "remote".into(), rotational: None, remote: true };
    }
    let mounts = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    let mut best: Option<(usize, String, String)> = None;
    for line in mounts.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let Some(dash) = f.iter().position(|x| *x == "-") else { continue };
        let (mount, fs, source) = (f.get(4).copied().unwrap_or("/"), f.get(dash + 1).copied().unwrap_or(""), f.get(dash + 2).copied().unwrap_or(""));
        if path.starts_with(mount) && best.as_ref().is_none_or(|b| mount.len() > b.0) {
            best = Some((mount.len(), fs.to_string(), source.to_string()));
        }
    }
    let (fs, source) = best.map(|b| (b.1, b.2)).unwrap_or_default();
    let remote = matches!(fs.as_str(), "nfs" | "nfs4" | "cifs" | "smb3" | "fuse.sshfs" | "9p") || source.contains(':') || source.starts_with("//");
    let rotational = source.strip_prefix("/dev/").and_then(|dev| {
        let base: String = dev.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('p').to_string();
        std::fs::read_to_string(format!("/sys/block/{base}/queue/rotational")).ok().map(|v| v.trim() == "1")
    });
    Storage { fs, rotational, remote }
}

/// The eligibility line: whether secure erase could even be considered here, and why not.
pub fn eligibility_line(s: &Storage) -> String {
    if s.remote {
        "Secure erase check: not possible on remote storage.".into()
    } else if cow(&s.fs) {
        format!("Secure erase check: not possible on a copy-on-write file system ({}).", s.fs)
    } else if s.rotational == Some(false) {
        "Secure erase check: not reliable on an SSD.".into()
    } else {
        format!("Secure erase check: this disk could be overwritten in place ({}), but Files does not do it.", if s.fs.is_empty() { "unknown file system" } else { &s.fs })
    }
}

/// The lines a permanent-delete dialog shows for `path`: the eligibility line, then the caveat.
pub fn lines_for(path: &Path) -> Vec<String> {
    let mut v = vec![eligibility_line(&storage_of(path))];
    v.extend(CAVEAT.iter().map(|s| s.to_string()));
    v
}
