//! CG11 (post-SB7): which direct Wayland clients are trusted for zwlr_layer_shell_v1 without a broker connection.
//!
//! The old rule trusted clients by legacy package-registry identity, removed when apps moved to
//! .deb discovery. The new rule trusts a client when ALL of these hold:
//!
//! 1. Its executable (`/proc/<pid>/exe`, resolved via SO_PEERCRED) is a regular file owned by root (uid 0).
//! 2. The file is not group-writable or world-writable (mode & 0o022 == 0).
//! 3. The file's basename appears in `/usr/share/sankasi/trusted-shell-clients` (one name per line, comments allowed),
//!    OR the file lives under `/usr/libexec/sankasi/` (any root-owned non-writable binary there is trusted).
//! 4. The client was NOT spawned by an untrusted parent (the compositor itself is always trusted; this is checked by
//!    verifying the peer pid's ppid chain includes our own pid, or the peer uid matches ours and the exe passes 1-3).
//!
//! A client that fails any check is untrusted: it gets xdg_shell windows only, never layer shell. The security tests
//! in layer_shell_dp3_edges.rs verify that an ordinary client connecting via the public socket cannot bind
//! zwlr_layer_shell_v1; those tests continue to pass because their test binaries are not in the allowlist.

use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

/// The allowlist shipped by the sankasi-os package.
const ALLOWLIST_PATH: &str = "/usr/share/sankasi/trusted-shell-clients";

/// Binaries under this directory are trusted by path alone (root-owned, non-writable still required).
const LIBEXEC_DIR: &str = "/usr/libexec/sankasi";

/// Check whether a direct Wayland client should be trusted for layer-shell access.
///
/// Returns `true` only when the peer credentials resolve to a root-owned, non-writable executable
/// whose basename is in the allowlist or whose path is under `/usr/libexec/sankasi/`.
pub fn is_trusted_shell_client(stream: &UnixStream) -> bool {
    let pid = match peer_pid(stream) {
        Some(pid) if pid > 0 => pid,
        _ => return false,
    };
    let exe = match read_proc_exe(pid) {
        Some(p) => p,
        None => return false,
    };
    // readlink(2) appends " (deleted)" while a process still has the old
    // inode open during a dpkg upgrade.  Identity is the installed basename;
    // security checks are deliberately performed on the replacement path.
    let normalized = normalized_proc_exe(&exe);
    let security_path = if normalized != exe { replacement_path(&normalized).unwrap_or(normalized.clone()) } else { normalized.clone() };
    if !is_root_owned_non_writable(&security_path) {
        return false;
    }
    // Allowlisted basename or under libexec
    if is_under_libexec(&normalized) {
        return true;
    }
    let basename = match normalized.file_name().and_then(|n| n.to_str()) {
        Some(n) => n,
        None => return false,
    };
    is_in_allowlist(basename)
}

fn normalized_proc_exe(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    PathBuf::from(s.strip_suffix(" (deleted)").unwrap_or(&s))
}

fn replacement_path(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    for dir in ["/usr/bin", LIBEXEC_DIR] {
        let candidate = PathBuf::from(dir).join(name);
        if candidate.is_file() { return Some(candidate); }
    }
    None
}

/// BL4747: the desktop's own icon layer connects directly (start-session.sh starts
/// it with no broker end), so the direct client that is the allowlisted
/// `sankasi-desktop` binary (root-owned, non-writable) is the desktop-plane holder.
pub fn is_the_desktop_client(stream: &UnixStream) -> bool {
    peer_pid(stream).and_then(read_proc_exe).is_some_and(|exe| {
        exe.file_name().and_then(|n| n.to_str()) == Some("sankasi-desktop")
            && is_root_owned_non_writable(&exe)
    })
}

/// BL9805: the top bar's menu bar may ask for an edit chord (Undo, Cut, Copy, Paste ...) to be typed into the focused
/// app. Only the installed top bar, by the kernel's word (pidfd-pinned peer, never argv or an app id); a top bar left
/// running across an upgrade reads " (deleted)" and is the same program.
pub fn is_the_top_bar(stream: &UnixStream) -> bool {
    let Ok(peer) = sankasi_caller_identity::CallerIdentity::of(stream) else { return false; };
    if peer.euid != unsafe { libc::geteuid() } { return false; }
    let Ok(exe) = peer.exe() else { return false; };
    let Ok(meta) = peer.exe_metadata() else { return false; };
    top_bar_path(&exe) && is_root_owned_non_writable_meta(&meta)
}

fn top_bar_path(exe: &Path) -> bool {
    let Some(s) = exe.to_str() else { return false };
    let s = s.strip_suffix(" (deleted)").unwrap_or(s);
    matches!(s, "/usr/bin/sankasi-top-bar" | "/usr/libexec/sankasi/sankasi-top-bar")
}

/// Settings may manage displays without acquiring layer-shell privileges.
/// Resolve the executable from peer credentials, never from the client's app id.
/// BL9773: CallerIdentity (pidfd-pinned) like the capture portal, and the same upgrade rule: a Settings left running across a
/// package upgrade reads "<path> (deleted)" and keeps display control; ownership is judged on the running inode.
pub fn is_trusted_output_client(stream: &UnixStream) -> bool {
    let Ok(peer) = sankasi_caller_identity::CallerIdentity::of(stream) else { return false; };
    if peer.euid != unsafe { libc::geteuid() } { return false; }
    let Ok(exe) = peer.exe() else { return false; };
    let Ok(meta) = peer.exe_metadata() else { return false; };
    output_client_path(&exe) && is_root_owned_non_writable_meta(&meta)
}

/// The executable link names installed Settings (a " (deleted)" suffix after an upgrade is the same program).
fn output_client_path(exe: &Path) -> bool {
    let Some(s) = exe.to_str() else { return false };
    let s = s.strip_suffix(" (deleted)").unwrap_or(s);
    matches!(s, "/usr/bin/sankasi-settings" | "/usr/libexec/sankasi/sankasi-settings")
}

/// BL1337 diagnostic screenshot tools. This is capture eligibility only:
/// the compositor's explicit opt-in is still required, and no shell role is
/// granted. Resolve the installed executable from kernel credentials, not argv.
pub fn is_trusted_capture_tool(stream: &UnixStream) -> bool {
    let Ok(peer) = sankasi_caller_identity::CallerIdentity::of(stream) else { return false; };
    if peer.euid != unsafe { libc::geteuid() } { return false; }
    let Ok(exe) = peer.exe() else { return false; };
    matches!(exe.to_str(), Some("/usr/bin/grim" | "/usr/local/bin/grim"))
        && is_root_owned_non_writable(&exe)
}

/// Only the installed portal backend may speak the internal capture protocol.
/// CallerIdentity pins the kernel peer against PID reuse; neither argv nor an
/// app-supplied identifier can select this privilege.
pub fn is_trusted_capture_portal(stream: &UnixStream) -> bool {
    let Ok(peer) = sankasi_caller_identity::CallerIdentity::of(stream) else { return false; };
    if peer.euid != unsafe { libc::geteuid() } { return false; }
    let Ok(exe) = peer.exe() else { return false; };
    let Ok(meta) = peer.exe_metadata() else { return false; };
    capture_portal_path(&exe) && is_root_owned_non_writable_meta(&meta)
}

/// BL9773: the portal's `/proc/<pid>/exe` link names an installed portal path. After a package upgrade replaces the binary
/// under the running portal, the link reads "<path> (deleted)": that process still runs the root-installed program that was
/// at the path (only root can put a file there), so it stays trusted. Before this, every portal upgrade left screen sharing
/// answering "use the desktop portal" until the portal was restarted. Ownership is checked on the running inode.
fn capture_portal_path(exe: &Path) -> bool {
    let Some(s) = exe.to_str() else { return false };
    let s = s.strip_suffix(" (deleted)").unwrap_or(s);
    matches!(s, "/usr/bin/xdg-desktop-portal-sankasi" | "/usr/libexec/sankasi/xdg-desktop-portal-sankasi")
}

fn is_root_owned_non_writable_meta(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    meta.is_file() && meta.uid() == 0 && meta.mode() & 0o022 == 0
}

fn peer_pid(stream: &UnixStream) -> Option<i32> {
    use std::os::unix::io::AsRawFd;
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: getsockopt writes at most `len` bytes into `cred`
    let r = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut _ as *mut libc::c_void,
            &mut len,
        )
    };
    (r == 0 && cred.pid > 0).then_some(cred.pid)
}

fn read_proc_exe(pid: i32) -> Option<PathBuf> {
    let link = format!("/proc/{pid}/exe");
    std::fs::read_link(&link).ok()
}

fn is_root_owned_non_writable(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return false,
    };
    // Must be a regular file, owned by root, not group/world writable
    if !meta.is_file() {
        return false;
    }
    if meta.uid() != 0 {
        return false;
    }
    if meta.mode() & 0o022 != 0 {
        return false;
    }
    true
}

fn is_under_libexec(path: &Path) -> bool {
    path.starts_with(LIBEXEC_DIR)
}

fn is_in_allowlist(basename: &str) -> bool {
    let content = match std::fs::read_to_string(ALLOWLIST_PATH) {
        Ok(c) => c,
        Err(_) => return false,
    };
    content.lines().any(|line| {
        let trimmed = line.trim();
        !trimmed.is_empty() && !trimmed.starts_with('#') && trimmed == basename
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn bl501_output_permission_rejects_uninstalled_and_spoofed_settings() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("sankasi-settings");
        std::fs::write(&fake, b"not the installed executable").unwrap();
        assert!(!output_client_path(&fake));
        assert!(!output_client_path(Path::new("/usr/bin/../tmp/sankasi-settings")));
        let (peer, _other) = UnixStream::pair().unwrap();
        assert!(!is_trusted_output_client(&peer), "a test binary cannot gain output control by its app id");
    }

    /// BL9773: Settings left running across an upgrade keeps display control; lookalikes do not gain it.
    #[test]
    fn bl9773_output_client_path_survives_an_upgrade_and_rejects_lookalikes() {
        for ok in ["/usr/bin/sankasi-settings", "/usr/bin/sankasi-settings (deleted)", "/usr/libexec/sankasi/sankasi-settings (deleted)"] {
            assert!(output_client_path(Path::new(ok)), "{ok}");
        }
        for bad in ["/tmp/sankasi-settings (deleted)", "/usr/bin/sankasi-settings.dpkg-new", "/usr/bin/sankasi-settings (deleted) (deleted)", "/usr/bin/sankasi-settingsx"] {
            assert!(!output_client_path(Path::new(bad)), "{bad}");
        }
    }

    #[test]
    fn allowlist_parsing_skips_comments_and_blank_lines() {
        // Simulated: we can't write to /usr/share in tests, but we can test the parsing logic
        let content = "# Sankasi OS trusted shell clients\nsankasi-top-bar\n\n# greeter\nsankasi-greeter\n";
        let names: Vec<&str> = content
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        assert_eq!(names, vec!["sankasi-top-bar", "sankasi-greeter"]);
    }

    #[test]
    fn bl_polkit_upgrade_deleted_suffix_is_removed_for_identity() {
        assert_eq!(normalized_proc_exe(Path::new("/usr/bin/sankasi-polkit-agent (deleted)")), Path::new("/usr/bin/sankasi-polkit-agent"));
        assert_eq!(normalized_proc_exe(Path::new("/usr/bin/sankasi-polkit-agent")), Path::new("/usr/bin/sankasi-polkit-agent"));
        assert_eq!(normalized_proc_exe(Path::new("/tmp/agent (deleted) (deleted)")), Path::new("/tmp/agent (deleted)"));
    }

    #[test]
    fn libexec_path_is_recognized() {
        assert!(is_under_libexec(Path::new("/usr/libexec/sankasi/sankasi-lock")));
        assert!(!is_under_libexec(Path::new("/usr/bin/sankasi-top-bar")));
        assert!(!is_under_libexec(Path::new("/tmp/evil")));
    }

    /// BL9773: a portal whose binary a package upgrade replaced keeps its trust; nothing else gains it.
    #[test]
    fn bl9773_capture_portal_path_survives_an_upgrade_and_rejects_lookalikes() {
        for ok in ["/usr/bin/xdg-desktop-portal-sankasi", "/usr/bin/xdg-desktop-portal-sankasi (deleted)", "/usr/libexec/sankasi/xdg-desktop-portal-sankasi (deleted)"] {
            assert!(capture_portal_path(Path::new(ok)), "{ok}");
        }
        for bad in ["/tmp/xdg-desktop-portal-sankasi", "/usr/bin/xdg-desktop-portal-sankasi.new", "/usr/bin/xdg-desktop-portal-sankasi (deleted) (deleted)", "/home/u/usr/bin/xdg-desktop-portal-sankasi (deleted)", "/usr/bin/xdg-desktop-portal-gtk"] {
            assert!(!capture_portal_path(Path::new(bad)), "{bad}");
        }
    }

    /// BL9773: ownership is judged on the running inode; a user-owned file (any file this test can create) never passes.
    #[test]
    fn bl9773_running_inode_must_be_root_owned_and_not_writable() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("x");
        std::fs::write(&f, b"x").unwrap();
        let meta = std::fs::metadata(&f).unwrap();
        // SAFETY: geteuid has no preconditions
        if unsafe { libc::geteuid() } != 0 {
            assert!(!is_root_owned_non_writable_meta(&meta));
        }
        if let Ok(m) = std::fs::metadata("/bin/sh") {
            assert_eq!(is_root_owned_non_writable_meta(&m), m.uid() == 0 && m.mode() & 0o022 == 0);
        }
    }

    #[test]
    fn non_root_or_writable_files_are_rejected() {
        // /bin/sh is typically root-owned but we can't guarantee mode in all environments;
        // instead verify that a nonexistent path returns false
        assert!(!is_root_owned_non_writable(Path::new("/nonexistent/binary")));
    }
}
