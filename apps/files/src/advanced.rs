//! BL1661: progressive advanced tools. Expert surfaces (the Properties "Advanced" tab with inode, link count,
//! extended attributes, ACL and checksum, and the Details and Developer view modes) stay hidden until "Show advanced"
//! is turned on; the flag is read at paint time, so turning it on reveals them everywhere without a restart, and it
//! persists in the app state.

use std::cell::Cell;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
}

pub fn enabled() -> bool {
    ON.with(|c| c.get())
}

/// Set the flag in memory only (startup restore, tests).
pub fn set(on: bool) {
    ON.with(|c| c.set(on));
}

/// Flip the flag and persist it in the app state.
pub fn toggle() -> bool {
    let on = !enabled();
    set(on);
    let mut st = crate::state::load();
    st.show_advanced = on;
    crate::state::save(&st);
    on
}

/// Expert view modes: hidden from the cycle and shortcuts until advanced is on.
pub fn mode_allowed(mode: crate::view::ViewMode) -> bool {
    use crate::view::ViewMode::*;
    enabled() || !matches!(mode, Details | Developer)
}

/// The rows of the Properties "Advanced" tab.
pub fn file_facts(path: &Path) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    if let Ok(m) = std::fs::symlink_metadata(path) {
        rows.push(("Inode".to_string(), m.ino().to_string()));
        rows.push(("Hard links".to_string(), m.nlink().to_string()));
        rows.push(("Device".to_string(), format!("{}:{}", libc::major(m.dev()), libc::minor(m.dev()))));
        rows.push(("Blocks".to_string(), m.blocks().to_string()));
    }
    let names = xattr_names(path);
    rows.push(("Extended attributes".to_string(), if names.is_empty() { "none".into() } else { names.join(", ") }));
    rows.push(("ACL".to_string(), if names.iter().any(|n| n.starts_with("system.posix_acl")) { "has entries".into() } else { "none".into() }));
    let sum = std::fs::metadata(path).ok().filter(|m| m.is_file() && m.len() <= 4 * 1024 * 1024).and_then(|_| {
        crate::checksum::hash_file(path, crate::checksum::Algo::Sha256, &std::sync::atomic::AtomicBool::new(false), &std::sync::atomic::AtomicU64::new(0)).ok().flatten()
    });
    // BL1672: a mount point backed by a drive also shows its SMART health (read only, authorised through polkit).
    if path.is_dir() {
        if let Some(v) = crate::mountinfo::volume(path).filter(|v| v.mount_point == path) {
            let lines = if v.device.starts_with("/dev/") {
                crate::diskhealth::describe(&crate::diskhealth::status(&v.device)).join(" ")
            } else {
                "Not a physical drive: there is no SMART data for this volume.".to_string()
            };
            rows.push(("DISK HEALTH".to_string(), lines));
        }
    }
    rows.push(("SHA-256".to_string(), sum.unwrap_or_else(|| "use the Checksum command for large files".into())));
    rows
}

fn xattr_names(path: &Path) -> Vec<String> {
    use std::os::unix::ffi::OsStrExt;
    let Ok(p) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return vec![] };
    let mut buf = vec![0u8; 8192];
    let n = unsafe { libc::llistxattr(p.as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
    if n <= 0 {
        return vec![];
    }
    buf[..n as usize].split(|b| *b == 0).filter(|s| !s.is_empty()).map(|s| String::from_utf8_lossy(s).into_owned()).collect()
}
