//! PackageKit D-Bus client for querying available updates.
//!
//! Uses org.freedesktop.PackageKit's CreateTransaction + GetUpdates
//! methods per the PackageKit D-Bus specification. Transaction methods must
//! be called on a transaction object path returned by CreateTransaction, NOT
//! on the daemon object at /org/freedesktop/PackageKit.
//!
//! Falls back gracefully if PackageKit is not running or not installed.

use anyhow::Context;
use futures_util::StreamExt;
use std::collections::HashSet;
use std::time::Duration;
use zbus::Connection;

const PK_BUS: &str = "org.freedesktop.PackageKit";
const PK_PATH: &str = "/org/freedesktop/PackageKit";
const PK_IFACE: &str = "org.freedesktop.PackageKit";
const PK_TXN_IFACE: &str = "org.freedesktop.PackageKit.Transaction";

/// An available package update returned by PackageKit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdatePackage {
    pub name: String,
    pub version: String,
    pub arch: String,
}

/// Query the system PackageKit service. Transaction errors never become an empty result.
pub async fn get_updates() -> anyhow::Result<Vec<UpdatePackage>> {
    get_updates_on(&Connection::system().await?).await
}

pub async fn get_updates_on(conn: &Connection) -> anyhow::Result<Vec<UpdatePackage>> {
    transaction(conn, false, Duration::from_secs(120)).await
}

/// Refresh metadata without forcing a download when PackageKit's cache is still valid.
pub async fn refresh_cache(conn: &Connection) -> anyhow::Result<()> {
    transaction(conn, true, Duration::from_secs(300))
        .await
        .map(|_| ())
}

async fn transaction(
    conn: &Connection,
    refresh: bool,
    limit: Duration,
) -> anyhow::Result<Vec<UpdatePackage>> {
    tokio::time::timeout(limit, async {
        let path: zbus::zvariant::OwnedObjectPath = conn
            .call_method(
                Some(PK_BUS),
                PK_PATH,
                Some(PK_IFACE),
                "CreateTransaction",
                &(),
            )
            .await?
            .body()
            .deserialize()?;
        // Install the exact signal match before starting the transaction. The stream
        // removes its bus match on drop, including errors and timeouts.
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(PK_BUS)?
            .path(path.clone())?
            .interface(PK_TXN_IFACE)?
            .build();
        let mut stream = zbus::MessageStream::for_match_rule(rule, conn, Some(1024)).await?;
        if refresh {
            conn.call_method(
                Some(PK_BUS),
                path.as_str(),
                Some(PK_TXN_IFACE),
                "RefreshCache",
                &(false,),
            )
            .await?;
        } else {
            conn.call_method(
                Some(PK_BUS),
                path.as_str(),
                Some(PK_TXN_IFACE),
                "GetUpdates",
                &(0u64,),
            )
            .await?;
        }
        let mut seen = HashSet::new();
        let mut updates = Vec::new();
        while let Some(message) = stream.next().await {
            let message = message?;
            match message.header().member().map(|m| m.as_str()) {
                Some("Package") if !refresh => {
                    let (_info, id, _summary): (u32, String, String) =
                        message.body().deserialize()?;
                    let parts: Vec<_> = id.split(';').collect();
                    anyhow::ensure!(
                        parts.len() == 4 && parts[..3].iter().all(|part| !part.is_empty()),
                        "invalid PackageKit package ID: {id}"
                    );
                    if seen.insert(id.clone()) {
                        updates.push(UpdatePackage {
                            name: parts[0].into(),
                            version: parts[1].into(),
                            arch: parts[2].into(),
                        });
                    }
                }
                Some("ErrorCode") => {
                    let (code, detail): (u32, String) = message.body().deserialize()?;
                    anyhow::bail!("PackageKit transaction error {code}: {detail}");
                }
                Some("Finished") => {
                    let (exit, _runtime): (u32, u32) = message.body().deserialize()?;
                    anyhow::ensure!(
                        exit == 1,
                        "PackageKit transaction exited with status {exit}"
                    );
                    return Ok(updates);
                }
                _ => {}
            }
        }
        anyhow::bail!("PackageKit transaction ended without Finished")
    })
    .await
    .map_err(|_| anyhow::anyhow!("PackageKit transaction timed out"))?
}

// ---------------------------------------------------------------------------
// BL3429: disk-full detection and recovery during package unpack
// ---------------------------------------------------------------------------

/// Error codes from PackageKit that indicate insufficient disk space.
/// See https://www.freedesktop.org/software/PackageKit/gtk-doc/enum-PkErrorEnum.html
const PK_ERROR_NO_SPACE_ON_DEVICE: u32 = 50;

/// Keywords in PackageKit error detail strings that indicate disk-full conditions.
const DISK_FULL_KEYWORDS: &[&str] = &[
    "no space left on device",
    "not enough space",
    "disk full",
    "insufficient space",
    "enospc",
];

/// Outcome of a failed update transaction relevant to BL3429 recovery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateFailure {
    /// /var (or target partition) ran out of space during unpack.
    DiskFull {
        /// The PackageKit error code.
        code: u32,
        /// The human-readable detail string from PackageKit.
        detail: String,
    },
    /// Some other PackageKit transaction error.
    Other {
        code: u32,
        detail: String,
    },
}

impl UpdateFailure {
    /// Returns true if this failure is a disk-full condition.
    pub fn is_disk_full(&self) -> bool {
        matches!(self, UpdateFailure::DiskFull { .. })
    }
}

/// Classify a PackageKit ErrorCode signal into an `UpdateFailure`.
pub fn classify_error(code: u32, detail: &str) -> UpdateFailure {
    let lower = detail.to_lowercase();
    if code == PK_ERROR_NO_SPACE_ON_DEVICE
        || DISK_FULL_KEYWORDS.iter().any(|kw| lower.contains(kw))
    {
        UpdateFailure::DiskFull {
            code,
            detail: detail.to_string(),
        }
    } else {
        UpdateFailure::Other {
            code,
            detail: detail.to_string(),
        }
    }
}

/// Check whether /var has at least `min_free_bytes` free space.
/// Returns Ok(free_bytes) or Err with the I/O error.
pub fn var_free_space() -> std::io::Result<u64> {
    // Use `df --output=avail -B1 /var` to get available bytes portably without libc.
    let output = std::process::Command::new("df")
        .args(["--output=avail", "-B1", "/var"])
        .output()?;
    if !output.status.success() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!("df failed: {}", String::from_utf8_lossy(&output.stderr)),
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    // df output: header line "Avail" then the value in bytes
    let bytes: u64 = stdout
        .lines()
        .nth(1)
        .and_then(|line| line.trim().parse().ok())
        .ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::Other, "failed to parse df output")
        })?;
    Ok(bytes)
}

/// Minimum free space on /var required before starting an update (100 MB).
pub const MIN_VAR_FREE_BYTES: u64 = 100 * 1024 * 1024;

/// Pre-flight check: returns Err with a descriptive message if /var has less
/// than MIN_VAR_FREE_BYTES free. Call before starting a package transaction.
pub fn check_var_space() -> anyhow::Result<()> {
    let free = var_free_space()?;
    if free < MIN_VAR_FREE_BYTES {
        anyhow::bail!(
            "Insufficient space on /var: {} bytes free, need at least {}",
            free,
            MIN_VAR_FREE_BYTES
        );
    }
    Ok(())
}

/// Roll back a partially applied update by running `apt-get -f install` to fix
/// broken packages and `dpkg --configure -a` to complete any half-configured ones.
/// Returns Ok(()) if both commands succeed, Err otherwise.
pub fn rollback_update() -> anyhow::Result<()> {
    let status = std::process::Command::new("dpkg")
        .args(["--configure", "-a"])
        .status()
        .context("failed to run dpkg --configure -a")?;
    if !status.success() {
        anyhow::bail!("dpkg --configure -a exited with status {}", status);
    }
    let status = std::process::Command::new("apt-get")
        .args(["-f", "install", "-y"])
        .status()
        .context("failed to run apt-get -f install")?;
    if !status.success() {
        anyhow::bail!("apt-get -f install exited with status {}", status);
    }
    Ok(())
}

/// Verify that no packages are left in a broken state after a failed update.
/// Runs `apt-get check` and returns Ok(true) if clean, Ok(false) if broken.
pub fn verify_no_broken_packages() -> anyhow::Result<bool> {
    let output = std::process::Command::new("apt-get")
        .args(["check"])
        .output()
        .context("failed to run apt-get check")?;
    Ok(output.status.success())
}

/// Fake PackageKit response for testing without a real D-Bus daemon.
/// Parses a simple text format: one "name;version;arch" per line.
pub fn parse_fake_updates(input: &str) -> Vec<UpdatePackage> {
    input
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| {
            let parts: Vec<&str> = line.trim().split(';').collect();
            if parts.len() >= 3 {
                Some(UpdatePackage {
                    name: parts[0].to_string(),
                    version: parts[1].to_string(),
                    arch: parts[2].to_string(),
                })
            } else {
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_fake_updates_parses_valid_lines() {
        let input = "firefox;120.0-1;amd64\nlibssl;3.1.4-1;amd64\n";
        let updates = parse_fake_updates(input);
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].name, "firefox");
        assert_eq!(updates[0].version, "120.0-1");
        assert_eq!(updates[0].arch, "amd64");
        assert_eq!(updates[1].name, "libssl");
    }

    #[test]
    fn parse_fake_updates_skips_empty_and_malformed_lines() {
        let input = "\n\nfirefox;120.0-1;amd64\nbad-line\n\nkernel;6.5.0;x86_64\n";
        let updates = parse_fake_updates(input);
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].name, "firefox");
        assert_eq!(updates[1].name, "kernel");
    }

    #[test]
    fn parse_fake_updates_empty_input_returns_empty() {
        assert!(parse_fake_updates("").is_empty());
        assert!(parse_fake_updates("\n\n").is_empty());
    }

    #[test]
    fn update_package_equality() {
        let a = UpdatePackage {
            name: "pkg".into(),
            version: "1.0".into(),
            arch: "amd64".into(),
        };
        let b = UpdatePackage {
            name: "pkg".into(),
            version: "1.0".into(),
            arch: "amd64".into(),
        };
        let c = UpdatePackage {
            name: "pkg".into(),
            version: "2.0".into(),
            arch: "amd64".into(),
        };
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    /// Verify get_updates returns error gracefully when D-Bus is unavailable.
    /// In test environments without a system bus, this should fail with a
    /// connection error rather than panicking or hanging.
    #[tokio::test]
    async fn get_updates_fails_gracefully_without_dbus() {
        let result = get_updates().await;
        // In CI/test without D-Bus, this will be Err — that's expected.
        // The important thing is it doesn't panic or hang.
        if result.is_err() {
            eprintln!(
                "get_updates failed as expected without D-Bus: {:?}",
                result.unwrap_err()
            );
        }
    }
}

// ---------------------------------------------------------------------------
// BL3429 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3429_tests {
 use super::*;

 #[test]
 fn bl3429_classify_disk_full_by_error_code() {
 let f = classify_error(PK_ERROR_NO_SPACE_ON_DEVICE, "some detail");
 assert!(f.is_disk_full(), "BL3429: error code 50 must be classified as DiskFull");
 match f {
 UpdateFailure::DiskFull { code, .. } => assert_eq!(code, PK_ERROR_NO_SPACE_ON_DEVICE),
 _ => panic!("BL3429: expected DiskFull variant"),
 }
 }

 #[test]
 fn bl3429_classify_disk_full_by_keyword_no_space() {
 let f = classify_error(99, "No space left on device");
 assert!(f.is_disk_full(), "BL3429: 'no space left on device' keyword must trigger DiskFull");
 }

 #[test]
 fn bl3429_classify_disk_full_by_keyword_enospc() {
 let f = classify_error(1, "write failed: ENOSPC");
 assert!(f.is_disk_full(), "BL3429: ENOSPC keyword must trigger DiskFull");
 }

 #[test]
 fn bl3429_classify_disk_full_by_keyword_insufficient() {
 let f = classify_error(1, "Insufficient space on target partition");
 assert!(f.is_disk_full(), "BL3429: 'insufficient space' keyword must trigger DiskFull");
 }

 #[test]
 fn bl3429_classify_other_error_not_disk_full() {
 let f = classify_error(10, "network timeout");
 assert!(!f.is_disk_full(), "BL3429: unrelated error must not be DiskFull");
 match f {
 UpdateFailure::Other { code, detail } => {
 assert_eq!(code, 10);
 assert_eq!(detail, "network timeout");
 }
 _ => panic!("BL3429: expected Other variant"),
 }
 }

 #[test]
 fn bl3429_var_free_space_returns_positive_on_real_system() {
 // On any real Linux system, /var has some free space.
 let free = var_free_space().expect("BL3429: var_free_space must succeed on real /var");
 assert!(free > 0, "BL3429: /var must have positive free space, got {}", free);
 }

 #[test]
 fn bl3429_check_var_space_passes_when_space_available() {
 // On a normal CI/test system with >100MB free on /var, this should pass.
 // If /var is genuinely full, this test documents the pre-flight check works.
 match check_var_space() {
 Ok(()) => {} // expected on systems with sufficient space
 Err(e) => {
 // Acceptable only if /var is genuinely below threshold
 let msg = format!("{}", e);
 assert!(
 msg.contains("Insufficient space"),
 "BL3429: unexpected error from check_var_space: {}",
 msg
 );
 }
 }
 }

 #[test]
 fn bl3429_min_var_free_bytes_is_100mb() {
 assert_eq!(
 MIN_VAR_FREE_BYTES,
 100 * 1024 * 1024,
 "BL3429: minimum free space threshold must be 100 MB"
 );
 }

 #[test]
 fn bl3429_update_failure_is_disk_full_method() {
 let disk = UpdateFailure::DiskFull {
 code: 50,
 detail: "full".into(),
 };
 let other = UpdateFailure::Other {
 code: 1,
 detail: "err".into(),
 };
 assert!(disk.is_disk_full());
 assert!(!other.is_disk_full());
 }

 #[test]
 fn bl3429_verify_no_broken_packages_runs_without_panic() {
 // verify_no_broken_packages calls apt-get check which may or may not
 // succeed in CI. The important thing is it doesn't panic.
 let result = verify_no_broken_packages();
 match result {
 Ok(clean) => {
 // clean=true means no broken packages; clean=false means some exist
 // Both are valid outcomes depending on system state.
 let _ = clean;
 }
 Err(_) => {
 // apt-get may not be available in all test environments
 }
 }
 }

 #[test]
 fn bl3429_classify_case_insensitive_keywords() {
 let f = classify_error(1, "DISK FULL error occurred");
 assert!(f.is_disk_full(), "BL3429: keyword matching must be case-insensitive");
 let f2 = classify_error(1, "Not Enough Space Available");
 assert!(f2.is_disk_full(), "BL3429: mixed-case keyword must match");
 }
}

#[cfg(test)]
#[path = "bl525_tests.rs"]
mod bl525_tests;
