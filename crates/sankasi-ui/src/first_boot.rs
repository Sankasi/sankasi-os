//! Installer → session → Welcome hand-off. Absence of installer state is a live/non-installed session.
use std::path::{Path, PathBuf};

pub const PENDING: &str = "/var/lib/sankasi/welcome-done"; // Legacy installer filename: an empty file means pending.
pub const COMPLETED: &str = "/var/lib/sankasi/welcome-completed";

/// BL2455: the per-user completion flag file. Versioned so a format change can
/// invalidate stale markers without touching old installations.
pub fn user_marker() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/root".into()))
        .join(".config/sankasi/welcome-done-v1")
}

pub fn should_launch_with(user: &Path, pending: &Path, completed: &Path) -> bool {
    pending.exists() && !completed.exists() && !user.exists()
}

pub fn should_launch() -> bool {
    should_launch_with(&user_marker(), Path::new(PENDING), Path::new(COMPLETED))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl579_installed_first_login_completed_reboot_and_live_session() {
        let root = std::env::temp_dir().join(format!("bl579-policy-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let (user, pending, completed) = (root.join("user"), root.join("pending"), root.join("completed"));
        assert!(!should_launch_with(&user, &pending, &completed), "live session");
        std::fs::write(&pending, b"").unwrap();
        assert!(should_launch_with(&user, &pending, &completed), "installed first login");
        // Dismissal has not committed anything: next login still needs Welcome.
        assert!(should_launch_with(&user, &pending, &completed));
        std::fs::write(&completed, b"done\n").unwrap();
        assert!(!should_launch_with(&user, &pending, &completed), "system completion wins even if cleanup was interrupted");
        std::fs::remove_file(&pending).unwrap();
        assert!(!should_launch_with(&user, &pending, &completed), "second boot, even with a new HOME");
        std::fs::remove_file(&completed).unwrap();
        std::fs::write(&pending, b"").unwrap();
        std::fs::write(&user, b"done").unwrap();
        assert!(!should_launch_with(&user, &pending, &completed), "legacy per-user completion");
        std::fs::remove_dir_all(root).unwrap();
    }
}
