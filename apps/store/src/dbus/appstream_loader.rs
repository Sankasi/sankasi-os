//! Load AppStream metadata from the system swcatalog directories.
//!
//! Debian 13 (trixie) ships appstream data in:
//!   - `/usr/share/swcatalog/xml/` — distro-provided XML (from apt packages)
//!   - `/var/lib/swcatalog/xml/`   — locally generated / cached XML
//!
//! Each file is either plain XML or gzip-compressed XML (`.gz`). We parse all
//! `<component type="desktop-application">` entries into our `AppInfo` type.

use crate::store_core::appstream::{parse_appstream_xml, AppInfo};
use std::path::Path;

/// Standard swcatalog directories on Debian 13+.
const SWCATALOG_DIRS: &[&str] = &[
    "/usr/share/swcatalog/xml",
    "/var/lib/swcatalog/xml",
    // Legacy paths (older distros / appstream-generator output)
    "/usr/share/app-info/xmls",
    "/var/lib/app-info/xmls",
];

/// Load all AppStream metadata from the system swcatalog directories.
///
/// Returns a deduplicated list of apps (by package name). Files that cannot be
/// read or parsed are logged and skipped — the store should still start with
/// whatever metadata is available.
pub fn load_appstream_catalog() -> Vec<AppInfo> {
    let mut all_apps: Vec<AppInfo> = Vec::new();

    for dir in SWCATALOG_DIRS {
        let path = Path::new(dir);
        if !path.is_dir() {
            log::debug!("swcatalog dir not found: {}", dir);
            continue;
        }

        match std::fs::read_dir(path) {
            Ok(entries) => {
                for entry in entries.flatten() {
                    let file_path = entry.path();
                    let name = file_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("");

                    // Skip non-XML files
                    if !name.ends_with(".xml") && !name.ends_with(".xml.gz") {
                        continue;
                    }

                    match read_xml_file(&file_path) {
                        Ok(xml) => match parse_appstream_xml(&xml) {
                            Ok(apps) => {
                                log::info!(
                                    "loaded {} apps from {}",
                                    apps.len(),
                                    file_path.display()
                                );
                                all_apps.extend(apps);
                            }
                            Err(e) => {
                                log::warn!(
                                    "failed to parse {}: {}",
                                    file_path.display(),
                                    e
                                );
                            }
                        },
                        Err(e) => {
                            log::warn!(
                                "failed to read {}: {}",
                                file_path.display(),
                                e
                            );
                        }
                    }
                }
            }
            Err(e) => {
                log::warn!("failed to list {}: {}", dir, e);
            }
        }
    }

    // Deduplicate by package name (first occurrence wins)
    let mut seen = std::collections::HashSet::new();
    all_apps.retain(|app| seen.insert(app.package_name.clone()));

    log::info!(
        "AppStream catalog loaded: {} unique apps from swcatalog",
        all_apps.len()
    );
    all_apps
}

/// DEP-11 YAML catalogue directories (Debian: `apt update` fetches the archive's metadata and the appstream hook links it here).
const DEP11_DIRS: &[&str] = &[
    "/var/lib/swcatalog/yaml",
    "/usr/share/swcatalog/yaml",
    "/var/lib/app-info/yaml",
    "/usr/share/app-info/yaml",
];

/// AS1: the desktop applications of every DEP-11 file, read once per process (60 MB of YAML on Debian: the headless tests
/// that build several states share the result).
pub fn load_dep11_catalog() -> Vec<AppInfo> {
    static CACHE: std::sync::OnceLock<Vec<AppInfo>> = std::sync::OnceLock::new();
    CACHE.get_or_init(load_dep11_uncached).clone()
}

fn load_dep11_uncached() -> Vec<AppInfo> {
    let mut apps: Vec<AppInfo> = Vec::new();
    for dir in DEP11_DIRS {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        let mut files: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        for path in files {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
            let Ok(file) = std::fs::File::open(&path) else { continue };
            let parsed = if name.ends_with(".yml.gz") {
                crate::store_core::dep11::parse_dep11(std::io::BufReader::new(flate2::read::GzDecoder::new(file)), "debian")
            } else if name.ends_with(".yml") {
                crate::store_core::dep11::parse_dep11(std::io::BufReader::new(file), "debian")
            } else {
                continue;
            };
            log::info!("DEP-11: {} apps from {}", parsed.len(), path.display());
            apps.extend(parsed);
        }
    }
    let mut seen = std::collections::HashSet::new();
    apps.retain(|a| seen.insert(a.package_name.clone()));
    apps
}

/// Where the catalogue's apps came from, for store.log and the the test machine checks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogSources {
    pub dep11: usize,
    pub xml: usize,
    pub sankasi: usize,
    pub total: usize,
}

/// AS1 + AS5: every app the configured repositories offer: the DEP-11 catalogue (the Debian archive), the XML catalogues,
/// and the packages of our own apt repository. One entry per package, in that order of preference.
pub fn load_repo_catalog() -> (Vec<AppInfo>, CatalogSources) {
    let mut apps = load_dep11_catalog();
    let dep11 = apps.len();
    let mut seen: std::collections::HashSet<String> = apps.iter().map(|a| a.package_name.clone()).collect();
    let mut xml = 0;
    for a in load_appstream_catalog() {
        if seen.insert(a.package_name.clone()) {
            xml += 1;
            apps.push(a);
        }
    }
    let mut sankasi = 0;
    for a in crate::store_core::repo_packages::load_sankasi_packages() {
        if seen.insert(a.package_name.clone()) {
            sankasi += 1;
            apps.push(a);
        }
    }
    let total = apps.len();
    (apps, CatalogSources { dep11, xml, sankasi, total })
}

/// Read an XML file, decompressing if it ends with `.gz`.
fn read_xml_file(path: &Path) -> Result<String, std::io::Error> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");

    if name.ends_with(".gz") {
        use std::io::Read;
        let file = std::fs::File::open(path)?;
        let mut decoder = flate2::read::GzDecoder::new(file);
        let mut xml = String::new();
        decoder.read_to_string(&mut xml)?;
        Ok(xml)
    } else {
        std::fs::read_to_string(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_returns_empty_when_no_dirs_exist() {
        // In a test environment without swcatalog dirs, this should return empty
        // without panicking.
        let apps = load_appstream_catalog();
        // We can't assert empty because the test host might have real swcatalog data.
        // Just verify it doesn't panic and returns a valid vec.
        let _ = apps;
    }
}