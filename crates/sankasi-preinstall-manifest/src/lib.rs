//! BL2946: Preinstalled app manifest — whitelist/blacklist with symmetric difference comparison.
//!
//! The manifest defines exactly which `sankasi-*` packages must be preinstalled (whitelist)
//! and which must never appear (blacklist / bloatware). The comparison function computes the
//! symmetric difference between an installed package list (from `dpkg -l` or `apk list`) and
//! the manifest, returning missing essentials and extra bloatware separately.

use std::collections::BTreeSet;

/// Whitelist: every `sankasi-*` package that MUST be preinstalled.
/// Source: `image/test-unified-deb-contents.sh` REQUIRED list (usr/bin/sankasi-* entries).
pub const WHITELIST: &[&str] = &[
    "sankasi-calendar",
    "sankasi-camera",
    "sankasi-clock",
    "sankasi-connectivityd",
    "sankasi-crash-dialog",
    "sankasi-files",
    "sankasi-greeter",
    "sankasi-greeter-session",
    "sankasi-hub",
    "sankasi-image-viewer",
    "sankasi-installer",
    "sankasi-launcher",
    "sankasi-maps",
    "sankasi-music",
    "sankasi-notifications",
    "sankasi-photos",
    "sankasi-polkit-agent",
    "sankasi-settings",
    "sankasi-store",
    "sankasi-system-monitor",
    "sankasi-terminal",
    "sankasi-top-bar",
    "sankasi-update-checker",
    "sankasi-weather",
    "sankasi-welcome",
    "sankasi-wifi-enterprise",
];

/// Blacklist: packages that must NEVER be preinstalled (bloatware).
/// Empty for now — add entries as policy decisions are made.
pub const BLACKLIST: &[&str] = &[];

/// Result of comparing an installed package list against the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestDiff {
    /// Packages in the whitelist but NOT in the installed list (missing essentials).
    pub missing: Vec<String>,
    /// Packages in the blacklist AND in the installed list (bloatware present).
    pub bloatware: Vec<String>,
}

impl ManifestDiff {
    /// Whether the installed system matches the manifest exactly:
    /// no missing essentials and no bloatware.
    pub fn is_clean(&self) -> bool {
        self.missing.is_empty() && self.bloatware.is_empty()
    }
}

/// Compare an installed package list against the manifest whitelist and blacklist.
///
/// `installed` should contain package names (e.g. from `dpkg -l` or `apk list`).
/// Only `sankasi-*` packages are considered; non-sankasi packages are ignored.
///
/// Returns a `ManifestDiff` with missing essentials and bloatware.
pub fn compare_manifest(installed: &[&str]) -> ManifestDiff {
    let installed_set: BTreeSet<&str> = installed.iter().copied().collect();

    // Missing = whitelist entries not in installed set.
    let missing: Vec<String> = WHITELIST
        .iter()
        .copied()
        .filter(|pkg| !installed_set.contains(pkg))
        .map(String::from)
        .collect();

    // Bloatware = blacklist entries that ARE in installed set.
    let bloatware: Vec<String> = BLACKLIST
        .iter()
        .copied()
        .filter(|pkg| installed_set.contains(pkg))
        .map(String::from)
        .collect();

    ManifestDiff { missing, bloatware }
}

/// Parse `dpkg -l` output into a list of installed package names.
/// Each line has format: `ii  package-name  version  arch  description`.
/// Only lines starting with `ii` (installed) are included.
pub fn parse_dpkg_list(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.starts_with("ii") {
                // Split on whitespace; package name is the second field.
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 2 {
                    Some(parts[1].to_string())
                } else {
                    None
                }
            } else {
                None
            }
        })
        .collect()
}

/// Parse `apk list --installed` output into a list of installed package names.
/// Each line has format: `package-name-version-r0 arch {origin} (license) [installed]`.
/// Extracts the package name by stripping the version suffix.
pub fn parse_apk_list(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            // Package name is everything before the first `-` followed by a digit (version).
            // Simple heuristic: split on `-` and rejoin until we hit a segment starting with a digit.
            let parts: Vec<&str> = trimmed.split('-').collect();
            let mut name_parts = Vec::new();
            for part in &parts {
                if !name_parts.is_empty() && part.chars().next().map_or(false, |c| c.is_ascii_digit()) {
                    break;
                }
                name_parts.push(*part);
            }
            if name_parts.is_empty() {
                None
            } else {
                Some(name_parts.join("-"))
            }
        })
        .collect()
}

/// Symmetric difference between two sets: items in either but not both.
/// Used to verify that the installed sankasi-* packages match the whitelist exactly.
pub fn symmetric_difference(a: &[&str], b: &[&str]) -> Vec<String> {
    let set_a: BTreeSet<&str> = a.iter().copied().collect();
    let set_b: BTreeSet<&str> = b.iter().copied().collect();

    let mut diff: Vec<String> = set_a
        .symmetric_difference(&set_b)
        .map(|s| s.to_string())
        .collect();
    diff.sort();
    diff
}

#[cfg(test)]
mod bl2946_tests {
    use super::*;

    // -- Whitelist completeness -----------------------------------------

    #[test]
    fn bl2946_whitelist_is_not_empty() {
        assert!(!WHITELIST.is_empty(), "BL2946: whitelist must contain entries");
    }

    #[test]
    fn bl2946_whitelist_count_matches_spec() {
        assert_eq!(
            WHITELIST.len(),
            26,
            "BL2946: whitelist must have exactly 26 sankasi packages (System Monitor joined, BL3260; the crash dialog, BL3295)"
        );
    }

    #[test]
    fn bl2946_whitelist_all_start_with_sankasi() {
        for pkg in WHITELIST {
            assert!(
                pkg.starts_with("sankasi-"),
                "BL2946: all whitelist entries must start with 'sankasi-', got '{pkg}'"
            );
        }
    }

    #[test]
    fn bl2946_whitelist_has_no_duplicates() {
        let set: BTreeSet<&str> = WHITELIST.iter().copied().collect();
        assert_eq!(
            set.len(),
            WHITELIST.len(),
            "BL2946: whitelist must have no duplicates"
        );
    }

    #[test]
    fn bl2946_whitelist_contains_essentials() {
        let essentials = [
            "sankasi-terminal",
            "sankasi-files",
            "sankasi-settings",
            "sankasi-greeter",
            "sankasi-store",
        ];
        for e in &essentials {
            assert!(
                WHITELIST.contains(e),
                "BL2946: essential package '{e}' must be in whitelist"
            );
        }
    }

    // -- Blacklist ------------------------------------------------------

    #[test]
    fn bl2946_blacklist_entries_are_valid() {
        for pkg in BLACKLIST {
            assert!(
                !WHITELIST.contains(pkg),
                "BL2946: blacklisted package '{pkg}' must not also be whitelisted"
            );
        }
    }

    // -- compare_manifest -----------------------------------------------

    #[test]
    fn bl2946_perfect_match_is_clean() {
        let installed: Vec<&str> = WHITELIST.to_vec();
        let diff = compare_manifest(&installed);
        assert!(diff.is_clean(), "BL2946: perfect match must be clean");
        assert!(diff.missing.is_empty());
        assert!(diff.bloatware.is_empty());
    }

    #[test]
    fn bl2946_missing_package_detected() {
        let mut installed: Vec<&str> = WHITELIST.to_vec();
        installed.retain(|p| *p != "sankasi-terminal");
        let diff = compare_manifest(&installed);
        assert!(!diff.is_clean());
        assert_eq!(diff.missing, vec!["sankasi-terminal"]);
        assert!(diff.bloatware.is_empty());
    }

    #[test]
    fn bl2946_extra_non_sankasi_package_ignored() {
        let mut installed: Vec<&str> = WHITELIST.to_vec();
        installed.push("vim");
        installed.push("curl");
        let diff = compare_manifest(&installed);
        assert!(
            diff.is_clean(),
            "BL2946: non-sankasi extras must not affect manifest check"
        );
    }

    #[test]
    fn bl2946_empty_installed_reports_all_missing() {
        let diff = compare_manifest(&[]);
        assert_eq!(diff.missing.len(), WHITELIST.len());
        assert!(diff.bloatware.is_empty());
    }

    // -- parse_dpkg_list ------------------------------------------------

    #[test]
    fn bl2946_parse_dpkg_extracts_installed_packages() {
        let dpkg_output = "\
Desired=Unknown/Install/Remove/Purge/Hold
| Status=Not/Inst/Conf-files/Unpacked/halF-conf/Half-inst/trig-aWait/Trig-pend
|/ Err?=(none)/Reinst-required (Status,Err: uppercase=bad)
||/ Name           Version      Architecture Description
+++-==============-============-============-=================================
ii  sankasi-files  0.1.0        amd64        Sankasi OS file manager
ii  vim            9.0.0        amd64        Vi IMproved
ii  sankasi-terminal 0.1.0      amd64        Sankasi OS terminal
rc  old-package    1.0          amd64        removed but config remains";
        let pkgs = parse_dpkg_list(dpkg_output);
        assert!(pkgs.contains(&"sankasi-files".to_string()));
        assert!(pkgs.contains(&"sankasi-terminal".to_string()));
        assert!(pkgs.contains(&"vim".to_string()));
        assert!(
            !pkgs.contains(&"old-package".to_string()),
            "BL2946: 'rc' status packages must not be included"
        );
    }

    #[test]
    fn bl2946_parse_dpkg_empty_input() {
        assert!(parse_dpkg_list("").is_empty());
    }

    // -- parse_apk_list -------------------------------------------------

    #[test]
    fn bl2946_parse_apk_extracts_package_names() {
        let apk_output = "\
sankasi-files-0.1.0-r0 x86_64 {sankasi} (MIT) [installed]
sankasi-terminal-0.1.0-r0 x86_64 {sankasi} (MIT) [installed]
busybox-1.36.0-r0 x86_64 {busybox} (GPL-2.0) [installed]";
        let pkgs = parse_apk_list(apk_output);
        assert!(pkgs.contains(&"sankasi-files".to_string()));
        assert!(pkgs.contains(&"sankasi-terminal".to_string()));
        assert!(pkgs.contains(&"busybox".to_string()));
    }

    #[test]
    fn bl2946_parse_apk_empty_input() {
        assert!(parse_apk_list("").is_empty());
    }

    // -- symmetric_difference -------------------------------------------

    #[test]
    fn bl2946_symmetric_difference_identical_is_empty() {
        let a = ["sankasi-files", "sankasi-terminal"];
        let b = ["sankasi-files", "sankasi-terminal"];
        assert!(symmetric_difference(&a, &b).is_empty());
    }

    #[test]
    fn bl2946_symmetric_difference_detects_both_sides() {
        let a = ["sankasi-files", "sankasi-terminal"];
        let b = ["sankasi-files", "sankasi-settings"];
        let diff = symmetric_difference(&a, &b);
        assert_eq!(diff, vec!["sankasi-settings", "sankasi-terminal"]);
    }

    #[test]
    fn bl2946_symmetric_difference_empty_vs_full() {
        let a: [&str; 0] = [];
        let b = ["sankasi-files"];
        let diff = symmetric_difference(&a, &b);
        assert_eq!(diff, vec!["sankasi-files"]);
    }

    // -- Full lifecycle: dpkg → compare → assert clean ------------------

    #[test]
    fn bl2946_full_dpkg_lifecycle_clean() {
        // Simulate dpkg output with all whitelist packages plus some non-sankasi.
        let mut lines = vec![
            "+++-==============-============-============-=================================".to_string(),
        ];
        for pkg in WHITELIST {
            lines.push(format!("ii  {pkg}  0.1.0  amd64  Sankasi OS component"));
        }
        lines.push("ii  vim  9.0.0  amd64  Vi IMproved".to_string());
        lines.push("ii  curl  8.0.0  amd64  URL transfer tool".to_string());
        let dpkg_output = lines.join("\n");

        let installed_strs = parse_dpkg_list(&dpkg_output);
        let installed_refs: Vec<&str> = installed_strs.iter().map(String::as_str).collect();
        let diff = compare_manifest(&installed_refs);
        assert!(
            diff.is_clean(),
            "BL2946: full dpkg lifecycle with all whitelist + extras must be clean"
        );
    }

    #[test]
    fn bl2946_full_dpkg_lifecycle_missing_detected() {
        let mut lines = vec![
            "+++-==============-============-============-=================================".to_string(),
        ];
        for pkg in WHITELIST.iter().filter(|p| **p != "sankasi-camera") {
            lines.push(format!("ii  {pkg}  0.1.0  amd64  Sankasi OS component"));
        }
        let dpkg_output = lines.join("\n");

        let installed_strs = parse_dpkg_list(&dpkg_output);
        let installed_refs: Vec<&str> = installed_strs.iter().map(String::as_str).collect();
        let diff = compare_manifest(&installed_refs);
        assert!(!diff.is_clean());
        assert_eq!(diff.missing, vec!["sankasi-camera"]);
    }
}