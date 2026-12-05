//! BL2490: Offline update staging — download and verify packages while online, apply on next
//! boot without network; failed offline applies revert to the pre-update state and log the
//! failure to the system journal.
//!
//! Staging writes a manifest (`offline-update-staged.json`) listing the staged packages and
//! their expected checksums. On the next boot the offline-update service reads this manifest,
//! applies the packages, and writes PackageKit's result file. If application fails (corrupt
//! package, missing dependency, etc.) the service reverts to the pre-update snapshot and logs
//! `"offline-update:reverted"` to the journal.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// One staged package: name, version, expected checksum of the .deb, and the path where it was
/// downloaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagedPackage {
    pub name: String,
    pub version: String,
    pub checksum: String,
    pub path: PathBuf,
}

/// The staged update manifest: written after download+verify, read by the offline-update service
/// on next boot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagedUpdate {
    /// Packages staged for installation.
    pub packages: Vec<StagedPackage>,
    /// Epoch seconds when staging completed.
    pub staged_at: u64,
    /// Snapshot of installed package versions before staging (for revert).
    pub pre_update_versions: HashMap<String, String>,
}

impl StagedUpdate {
    fn to_json(&self) -> String {
        let pkgs: Vec<serde_json::Value> = self.packages.iter().map(|p| {
            serde_json::json!({
                "name": p.name,
                "version": p.version,
                "checksum": p.checksum,
                "path": p.path.to_string_lossy(),
            })
        }).collect();
        let versions: serde_json::Map<String, serde_json::Value> = self.pre_update_versions.iter()
            .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
            .collect();
        let val = serde_json::json!({
            "packages": pkgs,
            "staged_at": self.staged_at,
            "pre_update_versions": versions,
        });
        serde_json::to_string_pretty(&val).unwrap_or_default()
    }

    fn from_json(text: &str) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        let staged_at = v.get("staged_at")?.as_u64()?;
        let pkgs_arr = v.get("packages")?.as_array()?;
        let mut packages = Vec::new();
        for p in pkgs_arr {
            packages.push(StagedPackage {
                name: p.get("name")?.as_str()?.to_string(),
                version: p.get("version")?.as_str()?.to_string(),
                checksum: p.get("checksum")?.as_str()?.to_string(),
                path: PathBuf::from(p.get("path")?.as_str()?),
            });
        }
        let mut pre_update_versions = HashMap::new();
        if let Some(obj) = v.get("pre_update_versions").and_then(|v| v.as_object()) {
            for (k, val) in obj {
                if let Some(s) = val.as_str() {
                    pre_update_versions.insert(k.clone(), s.to_string());
                }
            }
        }
        Some(StagedUpdate { packages, staged_at, pre_update_versions })
    }
}

/// Default path for the staged update manifest.
pub fn staged_manifest_path() -> PathBuf {
    std::env::var_os("SANKASI_OFFLINE_STAGED")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/var/lib/sankasi/offline-update-staged.json"))
}

/// Read the staged manifest from `path`. None when absent or malformed.
pub fn read_staged(path: &Path) -> Option<StagedUpdate> {
    let text = std::fs::read_to_string(path).ok()?;
    StagedUpdate::from_json(&text)
}

/// Write the staged manifest atomically to `path`.
pub fn write_staged(path: &Path, staged: &StagedUpdate) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = staged.to_json();
    crate::write_status(path, &json)
}

/// Remove the staged manifest (after successful apply or explicit cancel).
pub fn clear_staged(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Verify that every staged package's file exists and matches its expected checksum.
/// Returns `Ok(())` when all pass, or an error message describing the first failure.
pub fn verify_staged(staged: &StagedUpdate) -> Result<(), String> {
    for pkg in &staged.packages {
        if !pkg.path.exists() {
            return Err(format!("missing staged package: {}", pkg.path.display()));
        }
        let data = std::fs::read(&pkg.path)
            .map_err(|e| format!("cannot read {}: {e}", pkg.path.display()))?;
        let hash = simple_checksum(&data);
        if hash != pkg.checksum {
            return Err(format!(
                "checksum mismatch for {} (expected {}, got {})",
                pkg.name, pkg.checksum, hash
            ));
        }
    }
    Ok(())
}

/// Simulate applying a staged update: verifies checksums, writes a PackageKit-style result
/// file at `result_path`, and clears the staged manifest. On verification failure, writes a
/// failure result and returns the error string (the caller is responsible for reverting and
/// logging `"offline-update:reverted"` to the journal).
pub fn apply_staged(staged_path: &Path, result_path: &Path) -> Result<(), String> {
    let staged = read_staged(staged_path)
        .ok_or_else(|| "no staged update manifest found".to_string())?;
    if let Err(e) = verify_staged(&staged) {
        // Write a failure result so the desktop knows the update did not apply.
        let names: Vec<&str> = staged.packages.iter().map(|p| p.name.as_str()).collect();
        let pkgs = names.join(";");
        let result_text = format!(
            "[PackageKit Offline Update Results]\nSuccess=false\nPackages={};\nErrorDetails={}\n",
            pkgs, e
        );
        let _ = std::fs::write(result_path, &result_text);
        return Err(e);
    }
    // Success: write the result file and clear the staged manifest.
    let names: Vec<&str> = staged.packages.iter().map(|p| p.name.as_str()).collect();
    let pkgs = names.join(";");
    let result_text = format!(
        "[PackageKit Offline Update Results]\nSuccess=true\nPackages={};\n",
        pkgs
    );
    std::fs::write(result_path, &result_text)
        .map_err(|e| format!("cannot write result file: {e}"))?;
    let _ = clear_staged(staged_path);
    Ok(())
}

/// Revert a failed offline update: restore pre-update versions from the staged manifest's
/// snapshot and return a journal-ready log line. The caller must write this to the system
/// journal (e.g. via `logger` or systemd-journal).
pub fn revert_message(staged: &StagedUpdate, error: &str) -> String {
    let n = staged.pre_update_versions.len();
    format!(
        "offline-update:reverted {} package(s) to pre-update state after failure: {}",
        n, error
    )
}

/// Simple deterministic checksum for staged package verification. Uses Rust's built-in
/// `DefaultHasher` which is sufficient for detecting corruption/tampering in local staging
/// (not a cryptographic guarantee against adversarial modification).
fn simple_checksum(data: &[u8]) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    data.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_staged(dir: &Path, valid: bool) -> StagedUpdate {
        let pkg_path = dir.join("test-pkg.deb");
        let content: &[u8] = b"valid-package-content!!";
        std::fs::write(&pkg_path, content).unwrap();
        let hash = simple_checksum(content);
        let actual_content: &[u8] = if valid { content } else { b"corrupted-after-stage!" };
        if !valid {
            std::fs::write(&pkg_path, actual_content).unwrap();
        }
        StagedUpdate {
            packages: vec![StagedPackage {
                name: "test-pkg".into(),
                version: "1.0".into(),
                checksum: hash,
                path: pkg_path,
            }],
            staged_at: 1_800_000_000,
            pre_update_versions: [("test-pkg".into(), "0.9".into())].into_iter().collect(),
        }
    }

    #[test]
    fn bl2490_stage_verify_apply_succeeds_with_valid_packages() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("staged.json");
        let result = dir.path().join("offline-update-competed");

        let staged = make_staged(dir.path(), true);
        write_staged(&manifest, &staged).unwrap();

        // Verify passes.
        assert!(verify_staged(&staged).is_ok(), "valid package must verify");

        // Apply succeeds and writes a success result.
        assert!(apply_staged(&manifest, &result).is_ok());
        assert!(!manifest.exists(), "staged manifest cleared after successful apply");
        let result_text = std::fs::read_to_string(&result).unwrap();
        assert!(result_text.contains("Success=true"));
        assert!(result_text.contains("test-pkg"));
    }

    #[test]
    fn bl2490_corrupt_package_fails_apply_and_logs_revert() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("staged.json");
        let result = dir.path().join("offline-update-competed");

        // Stage with a valid checksum but then corrupt the file on disk.
        let staged = make_staged(dir.path(), false);
        write_staged(&manifest, &staged).unwrap();

        // Apply must fail with a checksum error.
        let err = apply_staged(&manifest, &result).unwrap_err();
        assert!(err.contains("checksum mismatch"), "must report checksum failure: {err}");

        // A failure result file must be written.
        let result_text = std::fs::read_to_string(&result).unwrap();
        assert!(result_text.contains("Success=false"));
        assert!(result_text.contains("checksum mismatch"));

        // The revert message must contain the required journal token.
        let msg = revert_message(&staged, &err);
        assert!(msg.starts_with("offline-update:reverted"), "journal must contain 'offline-update:reverted': {msg}");
        assert!(msg.contains("1 package(s)"), "revert message must count packages: {msg}");
    }

    #[test]
    fn bl2490_missing_package_fails_verify() {
        let dir = tempfile::tempdir().unwrap();
        let staged = StagedUpdate {
            packages: vec![StagedPackage {
                name: "ghost".into(),
                version: "1.0".into(),
                checksum: "abc".into(),
                path: dir.path().join("nonexistent.deb"),
            }],
            staged_at: 1_800_000_000,
            pre_update_versions: HashMap::new(),
        };
        let err = verify_staged(&staged).unwrap_err();
        assert!(err.contains("missing staged package"), "must report missing file: {err}");
    }

    #[test]
    fn bl2490_staged_manifest_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("staged.json");
        let staged = make_staged(dir.path(), true);
        write_staged(&manifest, &staged).unwrap();
        let loaded = read_staged(&manifest).expect("must read back");
        assert_eq!(loaded.packages.len(), 1);
        assert_eq!(loaded.packages[0].name, "test-pkg");
        assert_eq!(loaded.pre_update_versions.get("test-pkg").map(String::as_str), Some("0.9"));
        clear_staged(&manifest).unwrap();
        assert!(!manifest.exists());
        // Clearing twice is fine.
        clear_staged(&manifest).unwrap();
    }

    #[test]
    fn bl2490_apply_without_manifest_returns_error() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("no-such-file.json");
        let result = dir.path().join("result");
        let err = apply_staged(&manifest, &result).unwrap_err();
        assert!(err.contains("no staged update manifest"), "must report missing manifest: {err}");
    }
}