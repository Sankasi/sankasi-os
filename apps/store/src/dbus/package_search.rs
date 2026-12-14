//! BL123: PackageKit-backed package search with in-memory cache.
//!
//! Queries all available Debian packages through `pkcon get-packages` and
//! caches the results (name + summary) for sub-second search. The cache is
//! built once at startup in a background thread so the UI never blocks on
//! the initial PackageKit query (~60k packages on Debian stable).
//!
//! Search merges PackageKit results with AppStream metadata: if a package
//! has AppStream data (name, summary, icon, categories), that takes priority;
//! otherwise the raw PackageKit name/summary is used as a fallback entry.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::Instant;

/// A minimal package entry from PackageKit, used when no AppStream metadata
/// exists for the package.
#[derive(Clone, Debug)]
pub struct PkgEntry {
    pub package_name: String,
    pub summary: String,
}

/// Thread-safe cache of all available packages from PackageKit.
/// Built once at startup; read-only afterwards.
#[derive(Clone)]
pub struct PackageSearchCache {
    /// Map from lowercase package name to entry.
    entries: Arc<RwLock<Option<HashMap<String, PkgEntry>>>>,
    /// Whether the background build has completed.
    ready: Arc<RwLock<bool>>,
}

impl PackageSearchCache {
    /// Create a new cache and start building it in a background thread.
    /// The cache will be empty until the build completes; searches during
    /// that window return only AppStream results (no PackageKit fallback).
    pub fn new() -> Self {
        // BL9366 (reopened): tests must never spawn pkcon get-packages — the
        // background builder thread leaks orphan processes that exhaust D-Bus
        // connections. Tests use with_builder() with a canned source instead.
        #[cfg(test)]
        {
            return Self::with_builder(|| Ok(Default::default()));
        }
        #[cfg(not(test))]
        Self::with_builder(build_package_cache)
    }

    /// Same as [`new`](Self::new) with the source of the package list injected (tests use a canned one, so they
    /// do not depend on the host's apt cache or PackageKit).
    pub fn with_builder<F>(build: F) -> Self
    where
        F: FnOnce() -> Result<HashMap<String, PkgEntry>, String> + Send + 'static,
    {
        let entries: Arc<RwLock<Option<HashMap<String, PkgEntry>>>> =
            Arc::new(RwLock::new(None));
        let ready = Arc::new(RwLock::new(false));

        let entries_clone = entries.clone();
        let ready_clone = ready.clone();

        std::thread::Builder::new()
            .name("bl123-pkg-cache".into())
            .spawn(move || {
                let t0 = Instant::now();
                match build() {
                    Ok(map) => {
                        let elapsed = t0.elapsed();
                        log::info!(
                            "BL123: package cache built: {} packages in {:.2}s",
                            map.len(),
                            elapsed.as_secs_f64()
                        );
                        *entries_clone.write().unwrap() = Some(map);
                        *ready_clone.write().unwrap() = true;
                    }
                    Err(e) => {
                        log::warn!("BL123: package cache build failed: {}", e);
                        *ready_clone.write().unwrap() = true; // Mark ready even on failure
                    }
                }
            })
            .expect("spawn package cache builder thread");

        Self { entries, ready }
    }

    /// Search the cache for packages matching `query` (case-insensitive substring).
    /// Returns matching entries sorted by relevance (exact match first, then prefix,
    /// then substring). Returns empty vec if cache isn't ready yet.
    pub fn search(&self, query: &str) -> Vec<PkgEntry> {
        let guard = self.entries.read().unwrap();
        let map = match guard.as_ref() {
            Some(m) => m,
            None => return Vec::new(),
        };

        if query.is_empty() {
            return Vec::new(); // Don't return all 60k packages on empty query
        }

        let q = query.to_lowercase();
        let mut results: Vec<(PkgEntry, u8)> = map
            .iter()
            .filter(|(name, entry)| {
                name.contains(&q) || entry.summary.to_lowercase().contains(&q)
            })
            .map(|(name, entry)| {
                let score = if *name == q {
                    0 // Exact match
                } else if name.starts_with(&q) {
                    1 // Prefix match
                } else if name.contains(&q) {
                    2 // Name substring
                } else {
                    3 // Summary match only
                };
                (entry.clone(), score)
            })
            .collect();

        results.sort_by_key(|(_, score)| *score);
        results.into_iter().map(|(e, _)| e).collect()
    }

    /// Packages whose name is a typo away from `query`'s first word (the ones `search` misses): "firefx" finds firefox-esr. The first
    /// letter must be right (names are pruned on it, so the 60 000 are scanned cheaply). At most `limit`, closest first.
    pub fn fuzzy(&self, query: &str, limit: usize) -> Vec<PkgEntry> {
        let guard = self.entries.read().unwrap();
        let Some(map) = guard.as_ref() else { return Vec::new() };
        let toks = crate::search::tokens(query);
        let Some(first) = toks.first() else { return Vec::new() };
        let Some(c0) = first.chars().next() else { return Vec::new() };
        let mut found: Vec<(f32, PkgEntry)> = map
            .iter()
            .filter(|(name, _)| name.starts_with(c0) && name.len() + 2 >= first.len() && !name.contains(first.as_str()))
            .filter_map(|(name, entry)| {
                let h = crate::search::Hay { name, package: name, summary: "" };
                crate::search::score(query, &h).map(|sc| (sc, entry.clone()))
            })
            .collect();
        found.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.package_name.cmp(&b.1.package_name)));
        found.into_iter().take(limit).map(|(_, e)| e).collect()
    }

    /// Whether the cache has finished building (successfully or not).
    pub fn is_ready(&self) -> bool {
        *self.ready.read().unwrap()
    }

    /// Number of cached packages, or 0 if not ready.
    pub fn len(&self) -> usize {
        self.entries
            .read()
            .unwrap()
            .as_ref()
            .map(|m| m.len())
            .unwrap_or(0)
    }
}

/// Build the package cache by querying PackageKit for all available packages.
/// Uses `pkcon get-packages --filter ~installed` which returns every package
/// in the configured repositories. Each line is:
///   Available\tpackage;version;arch;origin\tsummary
fn build_package_cache() -> Result<HashMap<String, PkgEntry>, String> {
    // PackageKit first; when it is missing, fails or lists nothing (the test machine: the AS3 search for a non-desktop package found
    // nothing), apt's own index is the source.
    match build_package_cache_pkcon() {
        Ok(map) if !map.is_empty() => Ok(map),
        other => {
            let map = build_package_cache_apt();
            if map.is_empty() {
                other
            } else {
                log::info!("BL123: package cache built from apt-cache: {} packages", map.len());
                Ok(map)
            }
        }
    }
}

/// "name - summary" lines (`apt-cache search`) as cache entries; first occurrence wins.
pub fn parse_apt_search(text: &str) -> HashMap<String, PkgEntry> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let Some((name, summary)) = line.split_once(" - ") else { continue };
        let name = name.trim();
        if name.is_empty() || name.contains(' ') {
            continue;
        }
        map.entry(name.to_lowercase()).or_insert(PkgEntry { package_name: name.to_string(), summary: summary.trim().to_string() });
    }
    map
}

fn build_package_cache_apt() -> HashMap<String, PkgEntry> {
    #[cfg(test)]
    {
        return HashMap::new();
    }
    #[cfg(not(test))]
    {
        std::process::Command::new("apt-cache")
            .args(["search", "."])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| parse_apt_search(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default()
    }
}

/// Packages whose name contains `query`, straight from apt (`apt-cache search --names-only`), used when the cache has
/// not finished building or has nothing for the query. Nothing under test.
pub fn live_search(query: &str) -> Vec<PkgEntry> {
    #[cfg(test)]
    {
        let _ = query;
        return Vec::new();
    }
    #[cfg(not(test))]
    {
        let q = query.trim();
        if q.len() < 2 || q.starts_with('-') {
            return Vec::new();
        }
        let out = std::process::Command::new("apt-cache").args(["search", "--names-only", "--", q]).output();
        let Ok(o) = out else { return Vec::new() };
        if !o.status.success() {
            return Vec::new();
        }
        let q = q.to_lowercase();
        let mut v: Vec<PkgEntry> = parse_apt_search(&String::from_utf8_lossy(&o.stdout)).into_values().collect();
        v.sort_by_key(|e| (e.package_name.to_lowercase() != q, !e.package_name.to_lowercase().starts_with(&q), e.package_name.len()));
        v
    }
}

fn build_package_cache_pkcon() -> Result<HashMap<String, PkgEntry>, String> {
    // BL9366 (reopened): tests must never spawn pkcon get-packages — the
    // background builder thread leaks orphan processes that exhaust D-Bus
    // connections. PackageSearchCache::new() already returns empty in tests;
    // this guard is defense-in-depth for any direct caller.
    #[cfg(test)]
    {
        return Err("pkcon disabled in test builds".into());
    }
    #[cfg(not(test))]
    {
    let output = std::process::Command::new("pkcon")
        .args(["get-packages", "--filter", "~installed"])
        .output()
        .map_err(|e| format!("pkcon exec: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("pkcon get-packages failed: {}", stderr));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut map = HashMap::new();

    for line in stdout.lines() {
        // Format: Available\tpackage;version;arch;origin\tsummary
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 3 {
            continue;
        }
        if !parts[0].contains("Available") && !parts[0].contains("Installed") {
            continue;
        }

        // Parse package_id: name;version;arch;origin
        let pkg_parts: Vec<&str> = parts[1].split(';').collect();
        if pkg_parts.is_empty() {
            continue;
        }
        let name = pkg_parts[0].to_string();
        let summary = parts[2].to_string();

        // Only insert if not already present (first occurrence wins)
        let key = name.to_lowercase();
        map.entry(key).or_insert(PkgEntry {
            package_name: name,
            summary,
        });
    }

    Ok(map)
    } // end #[cfg(not(test))]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apt_search_lines_become_cache_entries() {
        let m = parse_apt_search("cowsay - configurable talking cow\nfortune-mod - provides fortune cookies\nbad line\n");
        assert_eq!(m.len(), 2);
        assert_eq!(m["cowsay"].package_name, "cowsay");
        assert_eq!(m["cowsay"].summary, "configurable talking cow");
        assert!(parse_apt_search("").is_empty());
    }


    #[test]
    fn empty_query_returns_no_results_even_when_ready() {
        // Build a cache with known data and verify empty query still returns nothing.
        // This tests the guard clause deterministically without relying on PackageKit.
        let mut map = HashMap::new();
        map.insert("firefox".into(), PkgEntry {
            package_name: "firefox".into(),
            summary: "Web browser".into(),
        });
        map.insert("gimp".into(), PkgEntry {
            package_name: "gimp".into(),
            summary: "Image editor".into(),
        });
        let cache = PackageSearchCache {
            entries: Arc::new(RwLock::new(Some(map))),
            ready: Arc::new(RwLock::new(true)),
        };
        let results = cache.search("");
        assert!(results.is_empty(), "empty query must return no results even with populated cache");
    }

    #[test]
    fn search_on_unready_cache_returns_empty() {
        // A cache whose entries are None (not yet built) must return empty
        // for any query. This is deterministic — no sleep, no PackageKit.
        let cache = PackageSearchCache {
            entries: Arc::new(RwLock::new(None)),
            ready: Arc::new(RwLock::new(false)),
        };
        assert!(!cache.is_ready());
        let results = cache.search("firefox");
        assert!(results.is_empty(), "unready cache must return empty results");
        assert_eq!(cache.len(), 0, "unready cache must report zero length");
    }

    #[test]
    fn cache_build_completes_without_panic() {
        // hermetic: the package list is canned, so this holds on a host without an apt cache or PackageKit
        let cache = PackageSearchCache::with_builder(|| {
            let mut m = HashMap::new();
            m.insert("firefox".to_string(), PkgEntry { package_name: "firefox".into(), summary: "Web browser".into() });
            Ok(m)
        });
        for _ in 0..100 {
            if cache.is_ready() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(cache.is_ready(), "cache must finish building within 10s");
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.search("fire").len(), 1);
    }

    #[test]
    fn cache_marks_ready_when_the_build_fails() {
        let cache = PackageSearchCache::with_builder(|| Err("no package source".to_string()));
        for _ in 0..100 {
            if cache.is_ready() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(cache.is_ready(), "a failed build still marks the cache ready");
        assert_eq!(cache.len(), 0);
        assert!(cache.search("fire").is_empty());
    }

    #[test]
    fn search_returns_sorted_results() {
        // Test the sorting logic directly without needing PackageKit
        let mut map = HashMap::new();
        map.insert("firefox".into(), PkgEntry {
            package_name: "firefox".into(),
            summary: "Web browser".into(),
        });
        map.insert("firefox-esr".into(), PkgEntry {
            package_name: "firefox-esr".into(),
            summary: "Firefox ESR".into(),
        });
        map.insert("thunderbird".into(), PkgEntry {
            package_name: "thunderbird".into(),
            summary: "Email client with firefox-like features".into(),
        });

        let cache = PackageSearchCache {
            entries: Arc::new(RwLock::new(Some(map))),
            ready: Arc::new(RwLock::new(true)),
        };

        let results = cache.search("firefox");
        assert!(!results.is_empty());
        // Exact match "firefox" should come before prefix "firefox-esr"
        assert_eq!(results[0].package_name, "firefox");
        // Prefix "firefox-esr" should come before summary-only match "thunderbird"
        assert_eq!(results[1].package_name, "firefox-esr");
        assert_eq!(results[2].package_name, "thunderbird");
    }
}