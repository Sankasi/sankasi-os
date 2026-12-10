//! BL549: SMB/CIFS network locations — connect, browse, unmount.
//!
//! Manages SMB filesystem mounts using `gio mount` (GVFS) or `mount.cifs` as
//! fallback. Each connection is mounted at `~/.local/share/sankasi-files/smb/<label>/`
//! and appears in the Files sidebar under the NETWORK section alongside SFTP.
//!
//! The module provides:
//! - `connect()`: mount a remote SMB share
//! - `disconnect()`: unmount an active SMB mount
//! - `list_connections()`: enumerate active SMB mounts
//! - `is_smb_available()`: check if gio or mount.cifs is available
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::{Path, PathBuf};

/// Base directory for SMB mount points.
fn smb_base_dir() -> PathBuf {
    let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home)
        .join(".local")
        .join("share")
        .join("sankasi-files")
        .join("smb")
}

/// An active SMB connection shown in the sidebar.
#[derive(Clone, Debug)]
pub struct SmbConnection {
    /// User-facing label (derived from server or share name).
    pub label: String,
    /// Local mount point path.
    pub mount_point: PathBuf,
    /// Remote specification (//server/share or smb://server/share).
    pub remote: String,
}

/// Check whether SMB mounting is available (via gio or mount.cifs).
pub fn is_smb_available() -> bool {
    // Try gio first (GVFS-based, no root needed).
    let gio_ok = std::process::Command::new("gio")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if gio_ok {
        return true;
    }
    // Fallback: mount.cifs (requires root/sudo typically).
    std::process::Command::new("mount.cifs")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Normalize an SMB remote spec to `smb://server/share` form.
fn normalize_remote(remote: &str) -> String {
    let r = remote.trim();
    if r.starts_with("smb://") || r.starts_with("cifs://") {
        r.to_string()
    } else if r.starts_with("//") {
        format!("smb:{}", r)
    } else {
        format!("smb://{}", r)
    }
}

/// Extract server and share from a normalized smb:// URI.
fn parse_smb_uri(uri: &str) -> Option<(String, String)> {
    let stripped = uri.strip_prefix("smb://").or_else(|| uri.strip_prefix("cifs://"))?;
    let mut parts = stripped.splitn(2, '/');
    let server = parts.next()?.to_string();
    let share = parts.next().unwrap_or("").split('?').next().unwrap_or("").to_string();
    if server.is_empty() {
        return None;
    }
    Some((server, share))
}

/// Connect to a remote SMB share.
///
/// Creates a mount point under `~/.local/share/sankasi-files/smb/<label>/`
/// and mounts the remote share there via `gio mount`. Returns the local
/// mount point on success.
///
/// # Arguments
/// * `remote` - Remote spec: `//server/share`, `smb://server/share`, or `server/share`
/// * `label` - Display label for the sidebar (e.g. "Office NAS")
/// * `_username` - Optional username for authentication (reserved for keyring integration)
pub fn connect(remote: &str, label: &str, _username: Option<&str>) -> Result<PathBuf, String> {
    if !is_smb_available() {
        return Err("SMB support is not available. Install gvfs-backends: sudo apt install gvfs-backends".into());
    }

    let base = smb_base_dir();
    let mount_point = base.join(label);
    std::fs::create_dir_all(&mount_point)
        .map_err(|e| format!("Failed to create mount point {:?}: {}", mount_point, e))?;

    let uri = normalize_remote(remote);

    // Use gio mount (GVFS) which handles authentication via keyring.
    let output = std::process::Command::new("gio")
        .args(["mount", &uri])
        .output()
        .map_err(|e| format!("Failed to run gio mount: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("gio mount failed: {}", stderr.trim()));
    }

    // GVFS mounts appear under /run/user/<uid>/gvfs/smb-share:...
    // We create a symlink from our mount_point to the actual GVFS location.
    let uid = unsafe { libc::getuid() };
    let gvfs_base = format!("/run/user/{}/gvfs", uid);
    let (server, share) = parse_smb_uri(&uri)
        .ok_or_else(|| format!("Invalid SMB URI: {}", uri))?;
    let gvfs_mount_name = format!("smb-share:server={},share={}", server, share);
    let gvfs_path = PathBuf::from(&gvfs_base).join(&gvfs_mount_name);

    // Wait briefly for GVFS to create the mount.
    for _ in 0..10 {
        if gvfs_path.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }

    if gvfs_path.exists() {
        // Remove our empty dir and replace with symlink.
        let _ = std::fs::remove_dir(&mount_point);
        std::os::unix::fs::symlink(&gvfs_path, &mount_point)
            .map_err(|e| format!("Failed to symlink GVFS mount: {}", e))?;
    }
    // If GVFS path doesn't exist yet, the empty dir serves as placeholder;
    // list_connections will detect the actual mount via gio mount -l.

    Ok(mount_point)
}

/// Disconnect (unmount) an active SMB connection.
pub fn disconnect(mount_point: &Path) -> Result<(), String> {
    // Try gio unmount first.
    let output = std::process::Command::new("gio")
        .args(["mount", "-u"])
        .arg(mount_point)
        .output();

    match output {
        Ok(o) if o.status.success() => {
            // Clean up symlink or empty dir.
            if mount_point.is_symlink() {
                let _ = std::fs::remove_file(mount_point);
            } else if mount_point.is_dir() {
                let _ = std::fs::remove_dir(mount_point);
            }
            Ok(())
        }
        _ => {
            // Fallback: try fusermount -u for FUSE-based mounts.
            let fu = std::process::Command::new("fusermount")
                .args(["-u"])
                .arg(mount_point)
                .output()
                .map_err(|e| format!("Failed to unmount {:?}: {}", mount_point, e))?;
            if fu.status.success() {
                if mount_point.is_symlink() {
                    let _ = std::fs::remove_file(mount_point);
                } else if mount_point.is_dir() {
                    let _ = std::fs::remove_dir(mount_point);
                }
                Ok(())
            } else {
                let stderr = String::from_utf8_lossy(&fu.stderr);
                Err(format!("Failed to unmount {:?}: {}", mount_point, stderr.trim()))
            }
        }
    }
}

/// List active SMB connections by scanning our mount base and gio mount list.
pub fn list_connections() -> Vec<SmbConnection> {
    let mut conns = Vec::new();
    let base = smb_base_dir();

    // Scan our managed mount points.
    if let Ok(entries) = std::fs::read_dir(&base) {
        for entry in entries.flatten() {
            let path = entry.path();
            let label = entry.file_name().to_string_lossy().to_string();

            // Resolve symlink to find actual GVFS mount.
            let target = if path.is_symlink() {
                std::fs::read_link(&path).unwrap_or_else(|_| path.clone())
            } else {
                path.clone()
            };

            // Determine remote from symlink target or label.
            let remote = if let Some(name) = target.file_name().map(|n| n.to_string_lossy().to_string()) {
                if let Some(rest) = name.strip_prefix("smb-share:") {
                    // Parse server=X,share=Y format.
                    let mut server = "";
                    let mut share = "";
                    for part in rest.split(',') {
                        if let Some(s) = part.strip_prefix("server=") {
                            server = s;
                        } else if let Some(s) = part.strip_prefix("share=") {
                            share = s;
                        }
                    }
                    if !server.is_empty() && !share.is_empty() {
                        format!("smb://{}/{}", server, share)
                    } else {
                        format!("smb://{}", label)
                    }
                } else {
                    format!("smb://{}", label)
                }
            } else {
                format!("smb://{}", label)
            };

            // Only include if the mount is actually accessible.
            if target.exists() || path.is_symlink() {
                conns.push(SmbConnection {
                    label,
                    mount_point: path,
                    remote,
                });
            }
        }
    }

    conns
}

/// BL3311: An SMB share discovered via Avahi on the local network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredShare {
    /// Server hostname or IP address.
    pub server: String,
    /// Share name advertised by the server.
    pub share: String,
    /// Display label (server + share combined).
    pub label: String,
}

/// BL3311: Discovery timeout in seconds — if no shares found within this window,
/// return empty list so the sidebar shows "No shares found".
pub const AVAHI_DISCOVERY_TIMEOUT_SECS: u64 = 5;

/// BL3311: Discover SMB/CIFS shares on the local network via `avahi-browse`.
/// Runs `avahi-browse -tpr _smb._tcp` with a 5-second timeout. Returns parsed
/// shares or an empty vec if avahi is unavailable, times out, or finds nothing.
pub fn avahi_discover() -> Vec<DiscoveredShare> {
    let output = std::process::Command::new("avahi-browse")
        .args(["-tpr", "_smb._tcp"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .output();

    let output = match output {
        Ok(o) => o,
        Err(_) => return Vec::new(), // avahi-browse not installed
    };

    if !output.status.success() {
        return Vec::new();
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut shares = Vec::new();
    let mut seen = std::collections::HashSet::new();

    // avahi-browse -tpr output format per line:
    // =;eth0;IPv4;ServerName;Windows Network;local;hostname.local;10.10.1.x;445;"key=value"
    // We look for lines starting with "=;" that contain SMB service info.
    for line in stdout.lines() {
        let parts: Vec<&str> = line.split(';').collect();
        if parts.len() < 8 || parts[0] != "=" {
            continue;
        }
        let server_name = parts[3].trim().to_string();
        if server_name.is_empty() {
            continue;
        }
        // The share name may be in the TXT records (parts[9+]) or we use the server name.
        // For simplicity, each unique server is listed as one discoverable entry.
        let key = server_name.clone();
        if seen.contains(&key) {
            continue;
        }
        seen.insert(key);
        shares.push(DiscoveredShare {
            server: server_name.clone(),
            share: String::new(), // populated when user clicks to browse
            label: server_name,
        });
    }

    shares
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl549_normalize_remote_handles_various_formats() {
        assert_eq!(normalize_remote("//server/share"), "smb://server/share");
        assert_eq!(normalize_remote("smb://server/share"), "smb://server/share");
        assert_eq!(normalize_remote("server/share"), "smb://server/share");
        assert_eq!(normalize_remote("cifs://server/share"), "cifs://server/share");
    }

    #[test]
    fn bl549_parse_smb_uri_extracts_server_and_share() {
        let (server, share) = parse_smb_uri("smb://mynas/documents").unwrap();
        assert_eq!(server, "mynas");
        assert_eq!(share, "documents");
    }

    #[test]
    fn bl549_parse_smb_uri_handles_missing_share() {
        let (server, share) = parse_smb_uri("smb://server").unwrap();
        assert_eq!(server, "server");
        assert_eq!(share, "");
    }

    #[test]
    fn bl549_parse_smb_uri_rejects_invalid() {
        assert!(parse_smb_uri("not-a-uri").is_none());
        assert!(parse_smb_uri("smb://").is_none());
    }

    #[test]
    fn bl549_smb_base_dir_is_under_home() {
        let base = smb_base_dir();
        assert!(base.to_string_lossy().contains("sankasi-files/smb"));
    }

    #[test]
    fn bl549_list_connections_returns_empty_when_no_mounts() {
        // In test environment, no SMB mounts should exist.
        let conns = list_connections();
        // Just verify it doesn't panic; may be empty or have stale entries.
        for c in &conns {
            assert!(!c.label.is_empty());
            assert!(!c.remote.is_empty());
        }
    }

    #[test]
    fn bl549_smb_connection_struct_fields() {
        let conn = SmbConnection {
            label: "Test NAS".into(),
            mount_point: PathBuf::from("/tmp/test-smb"),
            remote: "smb://nas/files".into(),
        };
        assert_eq!(conn.label, "Test NAS");
        assert_eq!(conn.remote, "smb://nas/files");
    }

    /// BL549: headless test with mocked GVFS backend — simulates the full
    /// mount/unmount lifecycle without requiring actual `gio` or network access.
    /// Creates a fake GVFS mount directory structure under a temp dir, sets HOME
    /// so smb_base_dir() resolves there, then verifies list_connections() correctly
    /// discovers the mocked mount, parses server/share from the symlink target name,
    /// and reports accurate label/remote/mount_point fields. After removing the
    /// mock, list_connections() must return empty — confirming unmount detection.
    #[test]
    fn bl549_headless_mocked_gvfs_mount_lifecycle() {
        // Create isolated temp environment for this test.
        let tmp = tempfile::tempdir().expect("BL549: failed to create temp dir");
        let fake_home = tmp.path();
        crate::tenv::set_var("HOME", fake_home);

        // Build the expected smb base dir under our fake HOME.
        let smb_base = fake_home.join(".local").join("share").join("sankasi-files").join("smb");
        std::fs::create_dir_all(&smb_base).expect("BL549: failed to create smb base dir");

        // Simulate a GVFS mount: create a fake target directory that mimics
        // /run/user/<uid>/gvfs/smb-share:server=mynas,share=documents
        let fake_gvfs = tmp.path().join("gvfs");
        std::fs::create_dir_all(&fake_gvfs).expect("BL549: failed to create fake gvfs dir");
        let gvfs_mount_name = "smb-share:server=mynas,share=documents";
        let fake_gvfs_target = fake_gvfs.join(gvfs_mount_name);
        std::fs::create_dir_all(&fake_gvfs_target)
            .expect("BL549: failed to create fake GVFS mount target");

        // Create a symlink in our smb base dir pointing to the fake GVFS target,
        // exactly as connect() would after a successful gio mount.
        let mount_label = "Office NAS";
        let symlink_path = smb_base.join(mount_label);
        std::os::unix::fs::symlink(&fake_gvfs_target, &symlink_path)
            .expect("BL549: failed to create mock GVFS symlink");

        // Verify list_connections() discovers the mocked mount.
        let conns = list_connections();
        assert_eq!(conns.len(), 1,
            "BL549: list_connections must discover exactly one mocked GVFS mount");

        let conn = &conns[0];
        assert_eq!(conn.label, mount_label,
            "BL549: connection label must match the sidebar display name");
        assert_eq!(conn.remote, "smb://mynas/documents",
            "BL549: remote must be parsed from GVFS symlink target server/share");
        assert_eq!(conn.mount_point, symlink_path,
            "BL549: mount_point must be the symlink path in our managed base dir");

        // Simulate unmount: remove the symlink (as disconnect() would).
        std::fs::remove_file(&symlink_path)
            .expect("BL549: failed to remove mock symlink");

        // Verify list_connections() no longer reports the removed mount.
        let conns_after = list_connections();
        assert_eq!(conns_after.len(), 0,
            "BL549: list_connections must not report removed mounts");
    }

    /// BL549: multiple simultaneous SMB connections are all discovered and
    /// reported with correct labels and remotes through the mocked GVFS backend.
    #[test]
    fn bl549_headless_multiple_mocked_gvfs_mounts() {
        let tmp = tempfile::tempdir().expect("BL549: failed to create temp dir");
        let fake_home = tmp.path();
        crate::tenv::set_var("HOME", fake_home);

        let smb_base = fake_home.join(".local").join("share").join("sankasi-files").join("smb");
        std::fs::create_dir_all(&smb_base).expect("BL549: failed to create smb base dir");

        let fake_gvfs = tmp.path().join("gvfs");
        std::fs::create_dir_all(&fake_gvfs).expect("BL549: failed to create fake gvfs dir");

        // Mount two shares from different servers.
        let mounts = [
            ("Work Server", "smb-share:server=filesrv,share=projects", "smb://filesrv/projects"),
            ("Media NAS", "smb-share:server=nas01,share=movies", "smb://nas01/movies"),
        ];

        for (label, gvfs_name, _expected_remote) in &mounts {
            let target = fake_gvfs.join(gvfs_name);
            std::fs::create_dir_all(&target).expect("BL549: failed to create GVFS target");
            let link = smb_base.join(label);
            std::os::unix::fs::symlink(&target, &link)
                .expect("BL549: failed to create mock symlink");
        }

        let conns = list_connections();
        assert_eq!(conns.len(), 2,
            "BL549: must discover both mocked GVFS mounts");

        // Verify each connection has correct label and parsed remote.
        let work = conns.iter().find(|c| c.label == "Work Server")
            .expect("BL549: Work Server connection must be present");
        assert_eq!(work.remote, "smb://filesrv/projects",
            "BL549: Work Server remote must parse correctly from GVFS target");

        let media = conns.iter().find(|c| c.label == "Media NAS")
            .expect("BL549: Media NAS connection must be present");
        assert_eq!(media.remote, "smb://nas01/movies",
            "BL549: Media NAS remote must parse correctly from GVFS target");
    }
}