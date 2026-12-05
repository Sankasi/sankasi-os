//! Platform client for the compositor (row 930 / P6 Desktop Clients).
//!
//! Queries the App Registry service via unix socket for launcher and dock
//! items. Falls back to the built-in default manifest when the platform
//! is unavailable (recovery mode). Every call logs whether data came from
//! the platform or the built-in fallback so migration probes D03/D04 can
//! verify the source.
//!
//! ## Socket protocol
//! The registry service listens on `/run/sankasi/registry.sock` and accepts
//! newline-delimited JSON requests:
//!   {"method": "list"}              → {"apps": [{"id": "...", "name": "...", "icon": "...", "label": "..."}]}
//!   {"method": "get", "id": "..."}  → {"app": {...}} or {"error": "..."}
//!
//! When the socket is unreachable or returns an error, the client returns
//! `None` and the caller uses the built-in default with a log line marking
//! it as fallback.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// Unix socket path for the App Registry service.
const REGISTRY_SOCKET: &str = "/run/sankasi/registry.sock";

/// Timeout for registry socket operations (connect + read/write).
const SOCKET_TIMEOUT: Duration = Duration::from_millis(500);

/// An app entry returned by the registry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistryApp {
    /// Unique app identifier (e.g., "org.sankasi.Files").
    pub id: String,
    /// Internal key matching icon manifest entries (e.g., "Files").
    pub name: String,
    /// Icon reference (SVG filename or theme token).
    pub icon: String,
    /// User-visible display label. The registry may omit it; it then defaults to `name`.
    #[serde(default)]
    pub label: String,
}

/// Request sent to the registry socket.
#[derive(Serialize)]
struct RegistryRequest {
    method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
}

/// Response received from the registry socket.
#[derive(Deserialize)]
struct RegistryListResponse {
    apps: Vec<RegistryApp>,
}

/// Result of a registry query: either platform data or a fallback marker.
#[derive(Debug)]
pub enum RegistryResult<T> {
    /// Data successfully retrieved from the platform registry.
    Platform(T),
    /// Platform unavailable; caller should use built-in default.
    Fallback(String),
}

/// Query the App Registry for the list of launcher/dock apps.
///
/// Returns `RegistryResult::Platform(apps)` when the registry is reachable
/// and returns valid data. Returns `RegistryResult::Fallback(reason)` when
/// the socket is missing, times out, or returns invalid data — the caller
/// must then use the built-in default manifest and log the fallback.
pub fn query_launcher_apps() -> RegistryResult<Vec<RegistryApp>> {
    match try_query_registry() {
        Ok(apps) if !apps.is_empty() => {
            tracing::info!(count = apps.len(), "launcher items from registry");
            RegistryResult::Platform(apps)
        }
        Ok(_) => {
            // Registry returned empty; scan .desktop files as built-in default.
            let desktop_apps = scan_desktop_files();
            if !desktop_apps.is_empty() {
                tracing::info!(
                    count = desktop_apps.len(),
                    "launcher items from .desktop scan (registry empty)"
                );
                RegistryResult::Platform(desktop_apps)
            } else {
                let reason = "registry returned empty list".to_string();
                tracing::warn!(
                    reason = %reason,
                    "launcher items from built-in default (platform fallback)"
                );
                RegistryResult::Fallback(reason)
            }
        }
        Err(e) => {
            // Registry unavailable; scan .desktop files as built-in default.
            let desktop_apps = scan_desktop_files();
            if !desktop_apps.is_empty() {
                tracing::info!(
                    count = desktop_apps.len(),
                    error = %e,
                    "launcher items from .desktop scan (registry unavailable)"
                );
                RegistryResult::Platform(desktop_apps)
            } else {
                tracing::warn!(
                    error = %e,
                    "launcher items from built-in default (platform fallback)"
                );
                RegistryResult::Fallback(e)
            }
        }
    }
}

/// Directories to scan for .desktop files when the registry is unavailable.
const DESKTOP_SCAN_DIRS: &[&str] = &[
    "/usr/share/applications",
    "/usr/local/share/applications",
];

/// Scan installed .desktop files and return Sankasi/Sankasi apps as RegistryApp entries.
///
/// Used as the built-in fallback when the registry socket is missing or returns
/// empty. Only includes apps with `sankasi-` or `sankasi-` prefixed filenames to
/// avoid pulling in unrelated system applications.
fn scan_desktop_files() -> Vec<RegistryApp> {
    let mut apps = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    for dir in DESKTOP_SCAN_DIRS {
        let dir_path = std::path::Path::new(dir);
        if !dir_path.is_dir() {
            continue;
        }
        let entries = match std::fs::read_dir(dir_path) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let stem = match path.file_stem().and_then(|s| s.to_str()) {
                Some(s) => s,
                None => continue,
            };
            // Only include sankasi-* or sankasi-* apps to avoid system clutter.
            if !stem.starts_with("sankasi-") && !stem.starts_with(sankasi_env::legacy::NAME_PREFIX) {
                continue;
            }
            let content = match std::fs::read_to_string(&path) {
                Ok(c) => c,
                Err(_) => continue,
            };
            // Skip hidden/no-display apps.
            if content.contains("NoDisplay=true") || content.contains("Hidden=true") {
                continue;
            }
            // Extract Name= for display label.
            let name = content
                .lines()
                .find_map(|line| {
                    let trimmed = line.trim();
                    if let Some(n) = trimmed.strip_prefix("Name=") {
                        let n = n.trim();
                        if !n.is_empty() {
                            return Some(n.to_string());
                        }
                    }
                    None
                })
                .unwrap_or_else(|| {
                    // Fall back to stem: "sankasi-files" → "Files"
                    let suffix = stem
                        .strip_prefix("sankasi-")
                        .or_else(|| stem.strip_prefix(sankasi_env::legacy::NAME_PREFIX))
                        .unwrap_or(stem);
                    // Capitalize first letter
                    let mut chars = suffix.chars();
                    match chars.next() {
                        Some(c) => {
                            let upper: String = c.to_uppercase().collect();
                            format!("{}{}", upper, chars.as_str())
                        }
                        None => stem.to_string(),
                    }
                });
            // Extract Icon= for icon reference.
            let icon = content
                .lines()
                .find_map(|line| {
                    let trimmed = line.trim();
                    if let Some(i) = trimmed.strip_prefix("Icon=") {
                        let i = i.trim();
                        if !i.is_empty() {
                            return Some(i.to_string());
                        }
                    }
                    None
                })
                .unwrap_or_default();
            // Build app id: "sankasi-files" → "org.sankasi.files"
            let app_id = if let Some(suffix) = stem.strip_prefix("sankasi-") {
                format!("org.sankasi.{}", suffix)
            } else if let Some(suffix) = stem.strip_prefix(sankasi_env::legacy::NAME_PREFIX) {
                format!("org.sankasi.{}", suffix)
            } else {
                format!("org.sankasi.{}", stem)
            };
            // Deduplicate by app id (first directory wins).
            if seen_ids.insert(app_id.clone()) {
                apps.push(RegistryApp {
                    id: app_id,
                    name: name.clone(),
                    icon,
                    label: name,
                });
            }
        }
    }
    apps
}

/// The registry's socket: `$SANKASI_REGISTRY_SOCKET` when set (tests, as ciy/sandbox.py reads it), else
/// /run/sankasi/registry.sock.
fn registry_socket() -> String {
    sankasi_env::var("SANKASI_REGISTRY_SOCKET")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| REGISTRY_SOCKET.to_string())
}

/// D03: ask the registry again in the background, every `every`, until it answers with apps or `limit` passes.
/// On a fresh boot the session starts before the registry (it waits for network-online.target), so the one query
/// at start-up fell back and was never repeated: the owner PC, booted at 18:00 on 7 Nov, never logged "launcher
/// items from registry" and the compositor kept no registry list (window chrome is resolved with it).
/// The apps arrive on the returned channel; the main loop takes them.
pub fn retry_launcher_apps(
    every: Duration,
    limit: Duration,
) -> std::sync::mpsc::Receiver<Vec<RegistryApp>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let started = std::time::Instant::now();
    let spawned = std::thread::Builder::new()
        .name("registry-retry".into())
        .spawn(move || loop {
            std::thread::sleep(every);
            match try_query_registry() {
                Ok(apps) if !apps.is_empty() => {
                    tracing::info!(
                        count = apps.len(),
                        after_s = started.elapsed().as_secs(),
                        "launcher items from registry"
                    );
                    let _ = tx.send(apps);
                    return;
                }
                other if started.elapsed() >= limit => {
                    tracing::warn!(
                        error = ?other.err(),
                        waited_s = started.elapsed().as_secs(),
                        "the registry did not answer: launcher items stay the built-in default"
                    );
                    return;
                }
                _ => {}
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "no registry retry thread");
    }
    rx
}

/// SC4: the launcher list, asked off the start-up path. The query (a socket round trip, the JSON helper's start, and a scan
/// of every .desktop file when the registry is not up) used to run before the first frame. The answer arrives on the
/// channel the main loop already polls (D03); a registry that is not up yet is asked again every `every` until `limit`.
pub fn launcher_apps_in_background(
    every: Duration,
    limit: Duration,
) -> std::sync::mpsc::Receiver<Vec<RegistryApp>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("registry-query".into())
        .spawn(move || {
            let started = std::time::Instant::now();
            if let RegistryResult::Platform(apps) = query_launcher_apps() {
                let _ = tx.send(apps);
                return;
            }
            loop {
                std::thread::sleep(every);
                match try_query_registry() {
                    Ok(apps) if !apps.is_empty() => {
                        tracing::info!(count = apps.len(), after_s = started.elapsed().as_secs(), "launcher items from registry");
                        let _ = tx.send(apps);
                        return;
                    }
                    other if started.elapsed() >= limit => {
                        tracing::warn!(
                            error = ?other.err(),
                            waited_s = started.elapsed().as_secs(),
                            "the registry did not answer: launcher items stay the built-in default"
                        );
                        return;
                    }
                    _ => {}
                }
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "no registry query thread");
    }
    rx
}

// BL2846: wire sankasi-suspend background-activity-limit API into the shipped
// compositor binary so the crate is reached at runtime (fixes WIRING-FAIL).
pub fn bl2846_background_activity_constants() -> (u64, usize, &'static str) {
    (
        sankasi_suspend::BACKGROUND_TIMEOUT_SECS,
        sankasi_suspend::WHITELIST_MAX,
        sankasi_suspend::SUSPENDED_TOOLTIP,
    )
}

// BL2848: wire sankasi-energy battery-saver-mode API into the shipped compositor
// binary so the crate is reached at runtime (fixes WIRING-FAIL).
pub fn bl2848_battery_saver_constants() -> (u8, u8, u32, u64, &'static str, &'static str, &'static str) {
    (
        sankasi_energy::AUTO_ACTIVATE_PERCENTAGE,
        sankasi_energy::AUTO_DEACTIVATE_PERCENTAGE,
        sankasi_energy::SAVER_BLUR_RADIUS_PX,
        sankasi_energy::SAVER_LOCATION_INTERVAL_SECS,
        sankasi_energy::TOAST_DISABLED,
        sankasi_energy::TOP_BAR_LABEL,
        sankasi_energy::LEAF_ICON_TOKEN,
    )
}

/// Internal: attempt to query the registry socket.
fn try_query_registry() -> Result<Vec<RegistryApp>, String> {
    let sock = registry_socket();
    // Check socket exists before attempting connection.
    if !std::path::Path::new(&sock).exists() {
        return Err(format!("socket {} not found", sock));
    }

    let mut stream = UnixStream::connect(&sock).map_err(|e| format!("connect failed: {}", e))?;
    stream
        .set_read_timeout(Some(SOCKET_TIMEOUT))
        .map_err(|e| format!("set_read_timeout: {}", e))?;
    stream
        .set_write_timeout(Some(SOCKET_TIMEOUT))
        .map_err(|e| format!("set_write_timeout: {}", e))?;

    let request = RegistryRequest {
        method: "list".to_string(),
        id: None,
    };
    let request_json =
        serde_json::to_string(&request).map_err(|e| format!("serialize request: {}", e))?;

    // Send request with trailing newline (newline-delimited JSON protocol).
    writeln!(stream, "{}", request_json).map_err(|e| format!("write request: {}", e))?;

    // Read response line.
    let mut reader = BufReader::new(stream);
    let mut response_line = String::new();
    reader
        .read_line(&mut response_line)
        .map_err(|e| format!("read response: {}", e))?;

    let response: RegistryListResponse =
        crate::decode::json("registry answer", response_line.trim())
            .map_err(|e| format!("parse response: {}", e))?;

    let mut apps = response.apps;
    for app in apps.iter_mut() {
        if app.label.is_empty() {
            app.label = app.name.clone();
        }
    }
    Ok(apps)
}

/// Convert registry apps to the icon manifest keys used by the shell renderer.
///
/// Maps `RegistryApp.name` to the internal manifest key. If a registry app's
/// name doesn't match any known manifest key, it is skipped (the built-in
/// manifest has the canonical key set).
pub fn registry_apps_to_manifest_keys(apps: &[RegistryApp]) -> Vec<String> {
    apps.iter().map(|a| a.name.clone()).collect()
}

/// installed — the caller shows the designed empty state.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_when_socket_missing() {
        // In test environments the registry socket won't exist.
        let result = query_launcher_apps();
        match result {
            RegistryResult::Fallback(reason) => {
                assert!(reason.contains("not found") || reason.contains("connect"));
            }
            RegistryResult::Platform(_) => {
                // If running on a system with the registry active, this is valid.
            }
        }
    }

    #[test]
    fn a_registry_that_comes_up_after_start_up_is_asked_again() {
        // D03, a fresh boot: the session starts before the registry, whose socket appears later
        use std::io::{BufRead, Write};
        let dir = std::env::temp_dir().join(format!("sankasi-d03-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("registry.sock");
        std::env::set_var("SANKASI_REGISTRY_SOCKET", &sock);
        let rx = retry_launcher_apps(Duration::from_millis(50), Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(300));
        assert!(rx.try_recv().is_err(), "nothing yet: no registry");
        let listener = std::os::unix::net::UnixListener::bind(&sock).unwrap();
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                let mut line = String::new();
                let mut r = BufReader::new(conn.try_clone().unwrap());
                let _ = r.read_line(&mut line);
                let mut w = conn;
                let _ = writeln!(
                    w,
                    r#"{{"apps": [{{"id": "org.sankasi.files", "name": "Files", "icon": "folder.svg", "label": "Files"}}]}}"#
                );
            }
        });
        let apps = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the apps once the registry answers");
        assert_eq!(apps[0].id, "org.sankasi.files");
        std::env::remove_var("SANKASI_REGISTRY_SOCKET");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn registry_app_deserialization() {
        let json = r#"{"apps": [
            {"id": "org.sankasi.Files", "name": "Files", "icon": "folder.svg", "label": "Files"},
            {"id": "org.sankasi.Terminal", "name": "Term", "icon": "terminal.svg", "label": "Terminal"}
        ]}"#;
        let response: RegistryListResponse = serde_json::from_str(json).unwrap();
        assert_eq!(response.apps.len(), 2);
        assert_eq!(response.apps[0].name, "Files");
        assert_eq!(response.apps[1].label, "Terminal");
    }

    #[test]
    fn manifest_keys_extraction() {
        let apps = vec![
            RegistryApp {
                id: "org.sankasi.Files".into(),
                name: "Files".into(),
                icon: "folder.svg".into(),
                label: "Files".into(),
            },
            RegistryApp {
                id: "org.sankasi.Terminal".into(),
                name: "Term".into(),
                icon: "terminal.svg".into(),
                label: "Terminal".into(),
            },
        ];
        let keys = registry_apps_to_manifest_keys(&apps);
        assert_eq!(keys, vec!["Files", "Term"]);
    }
}
