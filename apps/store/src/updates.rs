//! The Updates tab's data (grouping, sizes, changelogs, the restart flag) lives in `crates/sankasi-updates`, shared with the background
//! update checker; this re-exports it under the paths the Store uses.
pub use sankasi_updates::*;

/// Installed versions for PackageKit's candidate list. One read-only dpkg query
/// preserves version deltas even when `apt list` itself is unavailable.
pub fn installed_versions(packages: &[String]) -> std::collections::HashMap<String, String> {
    let mut versions = std::collections::HashMap::new();
    if packages.is_empty() {
        return versions;
    }
    if let Ok(output) = std::process::Command::new("dpkg-query")
        .args(["-W", "-f=${binary:Package}\t${Version}\n", "--"])
        .args(packages)
        .output()
    {
        // dpkg can report the known packages while returning nonzero for a
        // missing one; keep that useful partial result without inventing versions.
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            if let Some((name, version)) = line.split_once('\t') {
                if !version.trim().is_empty() {
                    versions.insert(name.to_string(), version.trim().to_string());
                    if let Some((base, _arch)) = name.split_once(':') {
                        versions
                            .entry(base.to_string())
                            .or_insert_with(|| version.trim().to_string());
                    }
                }
            }
        }
    }
    versions
}

/// Fetch the exact version listed in the row, off the UI thread. Bound network
/// stalls and suppress interactive pagers; an unavailable changelog is explicit.
pub fn fetch_candidate_changelog(package: &str, version: &str) -> Option<String> {
    let candidate = if version.is_empty() {
        package.to_string()
    } else {
        format!("{package}={version}")
    };
    let output = std::process::Command::new("timeout")
        .args(["15s", "apt-get", "changelog", "-q", "--", &candidate])
        .env("LC_ALL", "C")
        .env("PAGER", "cat")
        .env("DEBIAN_FRONTEND", "noninteractive")
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    (output.status.success() && !text.trim().is_empty()).then_some(text)
}
