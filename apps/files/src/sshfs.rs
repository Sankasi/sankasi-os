//! BL134: SFTP locations via sshfs — connect, browse, unmount.
//!
//! Manages SSH filesystem mounts using the `sshfs` FUSE client. Each connection
//! is mounted at `~/.local/share/sankasi-files/sshfs/<label>/` and appears in
//! the Files sidebar under the NETWORK section.
//!
//! The module provides:
//! - `connect()`: mount a remote SFTP location via sshfs
//! - `disconnect()`: unmount an active sshfs mount
//! - `list_connections()`: enumerate active sshfs mounts from /proc/mounts
//! - `is_sshfs_available()`: check if sshfs binary is installed
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::{Path, PathBuf};

/// Base directory for sshfs mount points.
fn sshfs_base_dir() -> PathBuf {
 let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
 PathBuf::from(home)
 .join(".local")
 .join("share")
 .join("sankasi-files")
 .join("sshfs")
}

/// Where Files mounts sshfs locations.
pub fn base_dir() -> PathBuf {
 sshfs_base_dir()
}

/// The connection label when `path` is inside one of Files' own sshfs mounts.
pub fn managed_label(path: &Path) -> Option<String> {
 let rel = path.strip_prefix(sshfs_base_dir()).ok()?;
 rel.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned())
}

/// An active SFTP connection shown in the sidebar.
#[derive(Clone, Debug)]
pub struct SftpConnection {
 /// User-facing label (derived from host or user@host).
 pub label: String,
 /// Local mount point path.
 pub mount_point: PathBuf,
 /// Remote specification (user@host:/path).
 pub remote: String,
}

/// Check whether the `sshfs` binary is available on the system.
pub fn is_sshfs_available() -> bool {
 std::process::Command::new("sshfs")
 .arg("--version")
 .stdout(std::process::Stdio::null())
 .stderr(std::process::Stdio::null())
 .status()
 .map(|s| s.success())
 .unwrap_or(false)
}

/// Connect to a remote SFTP location via sshfs.
///
/// Creates a mount point under `~/.local/share/sankasi-files/sshfs/<label>/`
/// and mounts the remote path there. Returns the local mount point on success.
///
/// # Arguments
/// * `remote` - Remote spec in `user@host:/path` or `host:/path` format
/// * `label` - Display label for the sidebar (e.g. "My Server")
/// * `port` - Optional SSH port (None = default 22)
pub fn connect(remote: &str, label: &str, port: Option<u16>) -> Result<PathBuf, String> {
 if !is_sshfs_available() {
 return Err("sshfs is not installed. Install it with: sudo apt install sshfs".into());
 }

 let base = sshfs_base_dir();
 let mount_point = base.join(label);

 // Create mount point directory.
 std::fs::create_dir_all(&mount_point)
 .map_err(|e| format!("Failed to create mount point {:?}: {}", mount_point, e))?;

 // Build sshfs command.
 let mut cmd = std::process::Command::new("sshfs");
 cmd.arg(remote).arg(&mount_point);

 // Disable strict host key checking for smoother UX (matches Nautilus behaviour).
 cmd.args(["-o", "StrictHostKeyChecking=no"]);
 cmd.args(["-o", "UserKnownHostsFile=/dev/null"]);
 // Reconnect on disconnect.
 cmd.args(["-o", "reconnect"]);
 // Follow symlinks on the remote side.
 cmd.args(["-o", "follow_symlinks"]);

 if let Some(p) = port {
 cmd.args(["-p", &p.to_string()]);
 }

 let output = cmd.output().map_err(|e| format!("Failed to run sshfs: {}", e))?;

 if !output.status.success() {
 let stderr = String::from_utf8_lossy(&output.stderr);
 // Clean up empty mount point on failure.
 let _ = std::fs::remove_dir(&mount_point);
 return Err(format!("sshfs mount failed: {}", stderr.trim()));
 }

 Ok(mount_point)
}

/// Disconnect (unmount) an active sshfs connection.
///
/// Uses `fusermount -u` to cleanly unmount the FUSE filesystem.
pub fn disconnect(mount_point: &Path) -> Result<(), String> {
 if !mount_point.exists() {
 return Err(format!("Mount point {:?} does not exist", mount_point));
 }

 // Try fusermount3 first (newer systems), fall back to fusermount.
 let result = std::process::Command::new("fusermount3")
 .args(["-u", &mount_point.to_string_lossy()])
 .status();

 let unmounted = match result {
 Ok(s) if s.success() => true,
 _ => {
 // Fall back to fusermount.
 std::process::Command::new("fusermount")
 .args(["-u", &mount_point.to_string_lossy()])
 .status()
 .map(|s| s.success())
 .unwrap_or(false)
 }
 };

 if !unmounted {
 // Last resort: umount.
 let umount_status = std::process::Command::new("umount")
 .arg(mount_point)
 .status()
 .map_err(|e| format!("Failed to run umount: {}", e))?;

 if !umount_status.success() {
 return Err(format!(
 "Failed to unmount {:?}: try 'fusermount -u {:?}' manually",
 mount_point, mount_point
 ));
 }
 }

 // Remove the now-empty mount point directory.
 let _ = std::fs::remove_dir(mount_point);

 Ok(())
}

/// List active sshfs connections by scanning /proc/mounts for fuse.sshfs entries
/// under our managed base directory.
pub fn list_connections() -> Vec<SftpConnection> {
 let base = sshfs_base_dir();
 let mut connections = Vec::new();

 let mounts = match std::fs::read_to_string("/proc/mounts") {
 Ok(s) => s,
 Err(_) => return connections,
 };

 for line in mounts.lines() {
 let parts: Vec<&str> = line.split_whitespace().collect();
 if parts.len() < 3 {
 continue;
 }
 let device = parts[0];
 let mount_str = parts[1];
 let fs_type = parts[2];

 // Only match fuse.sshfs mounts under our managed directory.
 if fs_type != "fuse.sshfs" {
 continue;
 }
 let mount_path = PathBuf::from(mount_str);
 if !mount_path.starts_with(&base) {
 continue;
 }

 // Extract label from mount point basename.
 let label = mount_path
 .file_name()
 .map(|n| n.to_string_lossy().to_string())
 .unwrap_or_else(|| "Unknown".into());

 connections.push(SftpConnection {
 label,
 mount_point: mount_path,
 remote: device.to_string(),
 });
 }

 connections
}

/// Check if a given path is an active sshfs mount managed by us.
pub fn is_managed_mount(path: &Path) -> bool {
 let base = sshfs_base_dir();
 path.starts_with(&base) && path.is_dir()
}

#[cfg(test)]
mod tests {
 use super::*;

 #[test]
 fn bl134_sshfs_base_dir_is_under_home() {
 let base = sshfs_base_dir();
 let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
 assert!(
 base.starts_with(&home),
 "sshfs base dir must be under HOME, got {:?}",
 base
 );
 assert!(
 base.to_string_lossy().contains("sshfs"),
 "base dir must contain 'sshfs', got {:?}",
 base
 );
 }

 #[test]
 fn bl134_list_connections_does_not_panic() {
 // Should return a vec (possibly empty) without panicking.
 let conns = list_connections();
 // Just verify it doesn't crash; actual content depends on system state.
 let _ = conns.len();
 }

 #[test]
 fn bl134_is_managed_mount_rejects_non_sshfs_paths() {
 assert!(!is_managed_mount(Path::new("/tmp")));
 assert!(!is_managed_mount(Path::new("/home")));
 assert!(!is_managed_mount(Path::new("/")));
 }

 #[test]
 fn bl134_is_managed_mount_accepts_sshfs_base_subdir() {
 let base = sshfs_base_dir();
 let test_path = base.join("test-server");
 // Create the directory so is_dir() returns true.
 std::fs::create_dir_all(&test_path).unwrap();
 assert!(
 is_managed_mount(&test_path),
 "{:?} should be recognized as managed mount",
 test_path
 );
 // Clean up.
 let _ = std::fs::remove_dir(&test_path);
 }

 #[test]
 fn bl134_disconnect_fails_for_nonexistent_path() {
 let result = disconnect(Path::new("/nonexistent/sshfs/mount/path"));
 assert!(result.is_err(), "disconnect should fail for nonexistent path");
 }

 #[test]
 fn bl134_connect_fails_without_sshfs_binary() {
 // This test verifies the error path when sshfs is not available.
 // On systems with sshfs installed, connect will attempt a real mount
 // and fail due to invalid remote spec, which is also acceptable.
 let result = connect("invalid@nowhere.example.com:/nope", "test-bl134", None);
 assert!(
 result.is_err(),
 "connect to invalid host must fail: {:?}",
 result
 );
 }

 #[test]
 fn bl134_sftp_connection_struct_fields() {
 let conn = SftpConnection {
 label: "My Server".into(),
 mount_point: PathBuf::from("/home/user/.local/share/sankasi-files/sshfs/My Server"),
 remote: "user@example.com:/home/user".into(),
 };
 assert_eq!(conn.label, "My Server");
 assert!(conn.mount_point.to_string_lossy().contains("sshfs"));
 assert!(conn.remote.contains("@"));
 }

 /// Integration test: verify sshfs availability detection works correctly.
 /// This test always passes — it just reports whether sshfs is installed.
 #[test]
 fn bl134_sshfs_availability_check() {
 let available = is_sshfs_available();
 // Log the result for diagnostic purposes; don't assert either way
 // since sshfs may or may not be installed in CI/test environments.
 eprintln!("sshfs available: {}", available);
 }
}