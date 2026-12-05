//! BL1616: model side of the shortcut commands that need more than a one-line call. A child of `model`.
use super::{ActiveDialog, FileModel};
use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// Counts terminals Files asked for (tests do not spawn real ones).
#[cfg(test)]
pub static TERMINALS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Why permanent deletion of `path` is not allowed, if it is not.
pub fn permanent_delete_blocker(path: &Path) -> Option<String> {
    let home = crate::tenv::var("HOME").ok().map(std::path::PathBuf::from);
    if path.parent().is_none() || home.as_deref() == Some(path) || matches!(path.to_str(), Some("/home" | "/usr" | "/etc" | "/var" | "/boot" | "/bin" | "/lib" | "/opt" | "/root")) {
        return Some("Cannot delete permanently: this is a protected folder".into());
    }
    if crate::sshfs::is_managed_mount(path) && path.parent().is_some_and(|p| p.ends_with("sshfs")) {
        return Some("Cannot delete permanently: this is a connected location, disconnect it instead".into());
    }
    let parent = path.parent()?;
    let c = CString::new(parent.as_os_str().as_bytes()).ok()?;
    // SAFETY: valid NUL-terminated path.
    let writable = unsafe { libc::access(c.as_ptr(), libc::W_OK) } == 0 && (unsafe { libc::geteuid() } != 0 || parent.metadata().map(|m| std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o222 != 0).unwrap_or(false));
    if !writable {
        return Some("Cannot delete permanently: the folder is read-only for you".into());
    }
    None
}

/// Why a terminal cannot be opened at `dir`: local folders only.
pub fn terminal_blocker(dir: &Path) -> Option<String> {
    let s = dir.to_string_lossy();
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    let remote = crate::sshfs::is_managed_mount(dir)
        || s.contains("/gvfs/sftp:") || s.contains("/gvfs/smb-share:") || s.contains("/gvfs/ftp:") || s.contains("/gvfs/dav")
        || crate::index_status::parse_remote_mounts(&mounts).iter().any(|m| dir.starts_with(&m.mount_point));
    remote.then(|| "Open terminal is available on local folders only (this location is remote)".to_string())
}

impl FileModel {
    /// Shift+Delete: the permanent-delete warning, after checking that deleting is allowed here.
    pub fn open_permanent_delete(&mut self) {
        let entries = self.entries();
        let Some(path) = self.selected.and_then(|i| entries.get(i)).map(|e| e.path.clone()) else {
            self.error_message = Some("Select an item to delete permanently".into());
            return;
        };
        if let Some(why) = permanent_delete_blocker(&path) {
            self.error_message = Some(why);
            return;
        }
        self.error_message = None;
        self.open_delete_confirm();
        let lines = crate::erase::lines_for(&path);
        if let Some(ActiveDialog::DeleteConfirm(dc)) = self.active_dialog.as_mut() {
            dc.permanent = true;
            dc.erase_lines = lines;
        }
    }

    /// Alt+T: an unprivileged shell at this folder. Disabled, with the reason shown, on remote locations.
    pub fn open_terminal_command(&mut self) {
        if let Some(why) = terminal_blocker(&self.current) {
            self.error_message = Some(why);
            return;
        }
        #[cfg(test)]
        {
            TERMINALS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return;
        }
        #[cfg(not(test))]
        match self.open_terminal_here() {
            Ok(()) => self.error_message = None,
            Err(e) => self.error_message = Some(e),
        }
    }
}
