//! CA6 (SB7): app discovery from freedesktop `.desktop` files, replacing the legacy package registry
//! (`sankasi-installed`). Apps are ordinary `.deb` packages; their presence is announced by
//! standard `.desktop` files in `/usr/share/applications`, `~/.local/share/applications`, and
//! any directory named in `$XDG_DATA_DIRS`. The compositor reads these to learn an app's name,
//! icon, launch command and category. There is no signing, no manifest.json, no data_label:
//! every discovered app is public, and the compositor always draws the title bar.
//!
//! The old `Known::NotItself` variant (an install that did not verify) has no equivalent here:
//! a `.desktop` file either exists and is parseable, or it does not. `Known::App` carries the
//! parsed entry; `Known::NotInstalled` means no `.desktop` file matched the id.
//!
//! The `app_id` is the `.desktop` file's stem (e.g. `org.gnome.Calculator` from
//! `org.gnome.Calculator.desktop`). Lookup is case-insensitive to match the old behaviour
//! (TM15). Results are cached per search-path set and invalidated when any searched directory's
//! mtime changes.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// What the compositor knows of an app id.
#[derive(Debug, Clone, PartialEq)]
pub enum Known {
    /// A `.desktop` file was found and parsed.
    App {
        /// The `.desktop` file's path.
        dir: PathBuf,
        /// Parsed fields as a JSON-like value for API compatibility with callers that read
        /// `manifest["name"]`, `manifest["chrome"]`, etc. Fields present:
        /// - `name`: the `Name=` value (string)
        /// - `exec`: the `Exec=` value (string)
        /// - `icon`: the `Icon=` value (string, may be empty)
        /// - `categories`: the `Categories=` value (string)
        /// - `no_display`: true when `NoDisplay=true`
        /// - `terminal`: true when `Terminal=true`
        /// Other manifest fields (`data_label`, `chrome`, `device.*`, `runtime`, `entry_points`)
        /// are absent: the compositor defaults to chrome=true, public label, no fixed size, etc.
        manifest: serde_json::Value,
    },
    /// Nothing is installed by that id.
    NotInstalled,
}

impl Known {
    pub fn manifest(&self) -> Option<&serde_json::Value> {
        match self {
            Known::App { manifest, .. } => Some(manifest),
            _ => None,
        }
    }
}

/// Backwards-compatible stub: the old registry root is gone, but callers that pass this path
/// to `known_in` still compile. With `.desktop` discovery the path is ignored; the function
/// searches the standard XDG directories instead. Kept so test code that constructs a fake
/// packages dir does not break at the call site; the tests themselves are rewritten to use
/// `.desktop` files.
pub fn packages_dir() -> PathBuf {
    sankasi_env::var_os("SANKASI_PACKAGES_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/usr/share/applications"))
}

fn this_uid() -> u32 {
    // SAFETY: getuid has no preconditions.
    unsafe { libc::getuid() }
}

/// Directories to search for `.desktop` files, in priority order (first match wins).
/// Follows the XDG Base Directory Specification:
/// 1. `$XDG_DATA_HOME/applications` (default `~/.local/share/applications`)
/// 2. Each `$XDG_DATA_DIRS/applications` (default `/usr/local/share:/usr/share`)
/// When `override_dirs` is non-empty it replaces the list entirely (for tests).
fn search_dirs(override_dirs: &[PathBuf]) -> Vec<PathBuf> {
    if !override_dirs.is_empty() {
        return override_dirs.to_vec();
    }
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(home).join("applications"));
    } else if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/applications"));
    }
    let xdg_data_dirs = std::env::var_os("XDG_DATA_DIRS")
        .map(|v| v.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    for d in xdg_data_dirs.split(':') {
        if !d.is_empty() {
            dirs.push(PathBuf::from(d).join("applications"));
        }
    }
    // Flathub apps installed by the Store: Flatpak's exports, last so a distro entry of the same id wins
    for share in sankasi_app_discovery::flatpak_export_dirs() {
        let apps = share.join("applications");
        if !dirs.contains(&apps) {
            dirs.push(apps);
        }
    }
    dirs
}

/// Parse a `.desktop` file into the manifest shape callers expect. Returns `None` when the
/// file cannot be read, has no `[Desktop Entry]` section, or lacks a `Name=` key.
fn parse_desktop(path: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let mut name: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut icon = String::new();
    let mut categories = String::new();
    let mut no_display = false;
    let mut terminal = false;
    let mut shortcuts: Vec<serde_json::Value> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line == "[Desktop Entry]" {
            in_entry = true;
            continue;
        }
        if line.starts_with('[') {
            in_entry = false;
            continue;
        }
        if !in_entry || line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, val)) = line.split_once('=') {
            let key = key.trim();
            let val = val.trim();
            // Only take the unlocalized `Name=`; localized `Name[xx]=` is skipped.
            match key {
                "Name" => {
                    if name.is_none() {
                        name = Some(val.to_string());
                    }
                }
                "Exec" => exec = Some(val.to_string()),
                "Icon" => icon = val.to_string(),
                "Categories" => categories = val.to_string(),
                "NoDisplay" => no_display = val.eq_ignore_ascii_case("true"),
                "Terminal" => terminal = val.eq_ignore_ascii_case("true"),
                // BL2643: the app's own shortcuts for the shortcut overlay: `X-Sankasi-Shortcuts=Ctrl+Shift+C=Copy;Ctrl+Shift+V=Paste`
                "X-Sankasi-Shortcuts" => {
                    shortcuts = val.split(';').filter_map(|e| e.split_once('=')).map(|(c, l)| serde_json::json!([c.trim(), l.trim()])).collect();
                }
                _ => {}
            }
        }
    }
    let name = name?;
    Some(serde_json::json!({
        "name": name,
        "exec": exec.unwrap_or_default(),
        "icon": icon,
        "categories": categories,
        "no_display": no_display,
        "terminal": terminal,
        "shortcuts": shortcuts,
    }))
}

type Stamp = Option<(u64, i64, u64)>;

/// Invalidation stamp for the cache: each search directory's inode, mtime and entry count.
fn dir_stamps(dirs: &[PathBuf]) -> Vec<(PathBuf, Stamp, usize)> {
    use std::os::unix::fs::MetadataExt;
    dirs.iter()
        .map(|d| {
            let meta = std::fs::metadata(d).ok();
            let stamp = meta.map(|m| (m.ino(), m.mtime_nsec() + m.mtime() * 1_000_000_000, m.len()));
            let count = std::fs::read_dir(d)
                .map(|rd| rd.count())
                .unwrap_or(0);
            (d.clone(), stamp, count)
        })
        .collect()
}

/// Build the app-id → (path, manifest) map by scanning all search directories. First match
/// wins (user dir overrides system dir). Case-insensitive on the stem.
fn build_index(dirs: &[PathBuf]) -> HashMap<String, (PathBuf, serde_json::Value)> {
    let mut map = HashMap::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let key = stem.to_lowercase();
            // First match wins: user-local dirs come before system dirs in `dirs`.
            if map.contains_key(&key) {
                continue;
            }
            if let Some(manifest) = parse_desktop(&path) {
                map.insert(key, (path, manifest));
            }
        }
    }
    map
}

type Index = HashMap<String, (PathBuf, serde_json::Value)>;
type CacheEntry = (Vec<(PathBuf, Stamp, usize)>, std::sync::Arc<Index>);
static CACHE: Mutex<Option<CacheEntry>> = Mutex::new(None);

/// BL9951: every caller shares the one index (each look-up copied it, with every app's manifest, several times a second while idle).
fn index_for(override_dirs: &[PathBuf]) -> std::sync::Arc<Index> {
    let dirs = search_dirs(override_dirs);
    let stamps = dir_stamps(&dirs);
    if let Ok(mut guard) = CACHE.lock() {
        if let Some((ref cached_stamps, ref map)) = *guard {
            if *cached_stamps == stamps && override_dirs.is_empty() {
                return map.clone();
            }
        }
        let map = std::sync::Arc::new(build_index(&dirs));
        if override_dirs.is_empty() {
            *guard = Some((stamps, map.clone()));
        }
        map
    } else {
        std::sync::Arc::new(build_index(&dirs))
    }
}

/// What `app_id` is on this machine. When `_packages` points to a directory containing
/// `.desktop` files (test mode), that directory is searched directly instead of the standard
/// XDG paths. Otherwise falls back to the standard search dirs (same as `known()`).
pub fn known_in(app_id: &str, _uid: u32, packages: &Path) -> Known {
    let normalized = app_id.trim().to_lowercase();
    if normalized.is_empty() || !crate::client_text::is_id(&normalized) {
        return Known::NotInstalled;
    }
    // Check if the provided path is a test directory with .desktop files.
    let has_desktop = packages.exists()
        && packages.is_dir()
        && std::fs::read_dir(packages)
            .map(|rd| {
                rd.flatten().any(|e| {
                    e.path().extension().and_then(|ext| ext.to_str()) == Some("desktop")
                })
            })
            .unwrap_or(false);
    let index = if has_desktop {
        std::sync::Arc::new(build_index(&[packages.to_path_buf()]))
    } else {
        index_for(&[])
    };
    match index.get(&normalized) {
        Some((path, manifest)) => Known::App {
            dir: path.clone(),
            manifest: manifest.clone(),
        },
        None => Known::NotInstalled,
    }
}

/// What `app_id` is on this machine. TM15: lookup is case-insensitive.
pub fn known(app_id: &str) -> Known {
    let normalized = app_id.trim().to_lowercase();
    if normalized.is_empty() || !crate::client_text::is_id(&normalized) {
        return Known::NotInstalled;
    }
    let index = index_for(&[]);
    match index.get(&normalized) {
        Some((path, manifest)) => Known::App {
            dir: path.clone(),
            manifest: manifest.clone(),
        },
        None => Known::NotInstalled,
    }
}

/// Reverse lookup: find an app_id by its `.desktop` `Name=` field. Used when a shared app
/// host sets its own app_id via xdg_toplevel.set_app_id but the window title matches another
/// installed app's name. Returns None if no match or multiple matches.
/// Testable variant that accepts explicit search directories, bypassing the global cache.
fn app_id_by_name_in(name: &str, _uid: u32, _packages: &std::path::Path) -> Option<String> {
    // For test compatibility: when `_packages` points to a directory containing `.desktop`
    // files (the old test harness wrote manifests there), scan it directly. Otherwise fall
    // back to the standard search dirs.
    let override_dirs = if _packages.exists() && _packages.is_dir() {
        // Check if it contains .desktop files (test mode) or is a real packages dir (legacy).
        let has_desktop = std::fs::read_dir(_packages)
            .map(|rd| rd.flatten().any(|e| {
                e.path().extension().and_then(|ext| ext.to_str()) == Some("desktop")
            }))
            .unwrap_or(false);
        if has_desktop {
            vec![_packages.to_path_buf()]
        } else {
            vec![]
        }
    } else {
        vec![]
    };
    let index = if override_dirs.is_empty() {
        index_for(&[])
    } else {
        std::sync::Arc::new(build_index(&override_dirs))
    };
    let normalized = name.trim().to_lowercase();
    if normalized.is_empty() {
        return None;
    }
    // Exact match on Name first.
    for (stem, (_path, manifest)) in index.iter() {
        if manifest["name"].as_str().map(|n| n.to_lowercase()) == Some(normalized.clone()) {
            return Some(stem.clone());
        }
    }
    // Word-boundary substring fallback (same logic as the old implementation).
    let mut best: Option<(usize, String)> = None;
    for (stem, (_path, manifest)) in index.iter() {
        if let Some(app_name) = manifest["name"].as_str() {
            let app_name_lower = app_name.to_lowercase();
            if contains_word_boundary(&normalized, &app_name_lower) {
                let len = app_name_lower.len();
                if best.is_none() || len > best.as_ref().unwrap().0 {
                    best = Some((len, stem.clone()));
                }
            }
        }
    }
    best.map(|(_, id)| id)
}

/// Check if `haystack` contains `needle` as a whole-word substring.
fn contains_word_boundary(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut search_from = 0;
    while let Some(pos) = haystack[search_from..].find(needle) {
        let abs_pos = search_from + pos;
        let end_pos = abs_pos + needle.len();
        let left_ok = abs_pos == 0 || !haystack.as_bytes()[abs_pos - 1].is_ascii_alphanumeric();
        let right_ok =
            end_pos >= haystack.len() || !haystack.as_bytes()[end_pos].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        search_from = abs_pos + 1;
    }
    false
}

pub fn app_id_by_name(name: &str) -> Option<String> {
    app_id_by_name_in(name, this_uid(), &packages_dir())
}

/// All discovered apps, for the launcher / top-bar app list (CA6). Returns `(app_id, name,
/// icon, exec)` tuples sorted by name. Skips `NoDisplay=true` entries. This is the API
/// sk-bar should call for the app list (see docs/checklist.md CA6 note).
pub fn all_apps() -> Vec<(String, String, String, String)> {
    let index = index_for(&[]);
    let mut apps: Vec<_> = index
        .iter()
        .filter_map(|(stem, (_path, manifest))| {
            if manifest["no_display"].as_bool() == Some(true) {
                return None;
            }
            let name = manifest["name"].as_str().unwrap_or("").to_string();
            let icon = manifest["icon"].as_str().unwrap_or("").to_string();
            let exec = manifest["exec"].as_str().unwrap_or("").to_string();
            Some((stem.clone(), name, icon, exec))
        })
        .collect();
    apps.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    apps
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn bl9951_look_ups_share_one_index() {
        // (another test may add an app between the two)
        assert!((0..5).any(|_| std::sync::Arc::ptr_eq(&index_for(&[]), &index_for(&[]))));
    }

    /// Helper: write a `.desktop` file into `dir` with the given stem and fields.
    fn write_desktop(dir: &Path, stem: &str, fields: &[(&str, &str)]) {
        std::fs::create_dir_all(dir).unwrap();
        let mut content = String::from("[Desktop Entry]\nType=Application\n");
        for (k, v) in fields {
            content.push_str(&format!("{k}={v}\n"));
        }
        std::fs::write(dir.join(format!("{stem}.desktop")), content).unwrap();
    }

    #[test]
    fn a_desktop_file_is_discovered_and_nothing_else() {
        let t = tempfile::tempdir().unwrap();
        let apps = t.path().join("apps");
        write_desktop(&apps, "com.acme.bank", &[("Name", "Bank"), ("Exec", "/usr/bin/bank")]);
        write_desktop(
            &apps,
            "com.acme.notes",
            &[("Name", "Notes"), ("Exec", "/usr/bin/notes"), ("Icon", "notes-icon")],
        );
        let k = known_in("com.acme.bank", this_uid(), &apps);
        match k {
            Known::App { dir, manifest } => {
                assert_eq!(manifest["name"], "Bank");
                assert_eq!(manifest["exec"], "/usr/bin/bank");
                assert_eq!(dir, apps.join("com.acme.bank.desktop"));
            }
            other => panic!("expected App, got {other:?}"),
        }
        assert_eq!(known_in("com.acme.none", this_uid(), &apps), Known::NotInstalled);
        assert_eq!(known_in("../../etc", this_uid(), &apps), Known::NotInstalled);
    }

    #[test]
    fn lookup_is_case_insensitive() {
        let t = tempfile::tempdir().unwrap();
        let apps = t.path().join("apps");
        write_desktop(&apps, "Com.Acme.Terminal", &[("Name", "Terminal"), ("Exec", "term")]);
        assert!(matches!(
            known_in("com.acme.terminal", this_uid(), &apps),
            Known::App { .. }
        ));
        assert!(matches!(
            known_in("COM.ACME.TERMINAL", this_uid(), &apps),
            Known::App { .. }
        ));
    }

    #[test]
    fn app_id_by_name_word_boundary_match_resolves_shared_host_title() {
        let t = tempfile::tempdir().unwrap();
        let apps = t.path().join("apps");
        write_desktop(
            &apps,
            "org.sankasi.builder",
            &[("Name", "Platform Builder"), ("Exec", "builder")],
        );
        write_desktop(&apps, "org.sankasi.chat", &[("Name", "Chat"), ("Exec", "chat")]);
        assert_eq!(
            app_id_by_name_in("Platform Builder", this_uid(), &apps),
            Some("org.sankasi.builder".to_string())
        );
        assert_eq!(
            app_id_by_name_in("Chat", this_uid(), &apps),
            Some("org.sankasi.chat".to_string())
        );
        assert_eq!(
            app_id_by_name_in("Platform Builder - My Project", this_uid(), &apps),
            Some("org.sankasi.builder".to_string())
        );
        assert_eq!(
            app_id_by_name_in("PLATFORM BUILDER settings", this_uid(), &apps),
            Some("org.sankasi.builder".to_string())
        );
        assert_eq!(app_id_by_name_in("Calculator", this_uid(), &apps), None);
    }

    #[test]
    fn contains_word_boundary_prevents_false_matches() {
        assert!(!contains_word_boundary("platform builder", "chat"));
        assert!(contains_word_boundary(
            "platform builder - project x",
            "platform builder"
        ));
        assert!(contains_word_boundary("app-settings-panel", "settings"));
        assert!(!contains_word_boundary("settings", "set"));
        assert!(!contains_word_boundary("anything", ""));
        assert!(contains_word_boundary("chat window", "chat"));
        assert!(contains_word_boundary("open chat", "chat"));
    }

    #[test]
    fn no_display_entries_are_excluded_from_all_apps() {
        let t = tempfile::tempdir().unwrap();
        // search_dirs appends "applications" to XDG_DATA_HOME, so write there.
        let apps = t.path().join("applications");
        write_desktop(&apps, "visible", &[("Name", "Visible"), ("Exec", "vis")]);
        write_desktop(
            &apps,
            "hidden",
            &[("Name", "Hidden"), ("Exec", "hid"), ("NoDisplay", "true")],
        );
        // Temporarily override search dirs via env var
        let prev = std::env::var_os("XDG_DATA_DIRS");
        let prev_home = std::env::var_os("XDG_DATA_HOME");
        std::env::set_var("XDG_DATA_HOME", t.path());
        std::env::set_var("XDG_DATA_DIRS", "");
        // Clear cache so it picks up the new dirs
        if let Ok(mut c) = CACHE.lock() {
            *c = None;
        }
        let all = all_apps();
        // Restore
        match prev {
            Some(v) => std::env::set_var("XDG_DATA_DIRS", v),
            None => std::env::remove_var("XDG_DATA_DIRS"),
        }
        match prev_home {
            Some(v) => std::env::set_var("XDG_DATA_HOME", v),
            None => std::env::remove_var("XDG_DATA_HOME"),
        }
        if let Ok(mut c) = CACHE.lock() {
            *c = None;
        }
        assert!(all.iter().any(|(id, _, _, _)| id == "visible"));
        assert!(!all.iter().any(|(id, _, _, _)| id == "hidden"));
    }
}

/// SB7: regression guard — the compositor must never depend on a legacy package-registry crate or the legacy fs crate.
/// Apps are ordinary .deb packages discovered via .desktop files; the signing registry is gone.
/// This test scans Cargo.toml for any reference to the removed crates and fails if one appears.
#[cfg(test)]
mod no_legacy_registry_regression {
    #[test]
    fn compositor_does_not_depend_on_legacy_registry_crates() {
        let cargo_toml = include_str!("../Cargo.toml");
        let forbidden = [
            "sankasi-installed",
            "sankasi_installed",
            "signing-core",
            "signing_core",
            "secstore",
            "sankasi-trust",
            "sankasi_trust",
            "sankasi-fs",
            "sankasi_fs",
        ];
        for name in &forbidden {
            assert!(
                !cargo_toml.contains(name),
                "SB7 regression: compositor/Cargo.toml references '{name}', which is a legacy package-registry crate \
                 that must not return. Apps are discovered via .desktop files (CA6)."
            );
        }
    }

    #[test]
    fn workspace_does_not_include_legacy_registry_crates() {
        let workspace_toml = include_str!("../../Cargo.toml");
        let forbidden_members = ["installed", "signing-core", "trust", "secstore"];
        for member in &forbidden_members {
            // Match as a workspace member path entry like `"crates/installed"` or `"installed"`.
            let pattern = format!("\"{member}\"");
            let crates_pattern = format!("\"crates/{member}\"");
            assert!(
                !workspace_toml.contains(&pattern) && !workspace_toml.contains(&crates_pattern),
                "SB7 regression: workspace Cargo.toml includes '{member}' as a member, which is \
                 a legacy package-registry crate that must not return. Apps are ordinary .deb packages (CA6)."
            );
        }
    }

    /// BL3410: the shipped apps' own .desktop entries give the shortcut overlay their shortcuts (at most six; the row of cards under the universal
    /// grid): the Text Editor its file and find shortcuts, Music Space for play and pause.
    #[test]
    fn bl3410_the_shipped_apps_declare_their_shortcuts_for_the_overlay() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let load = |rel: &str| crate::installed_app::parse_desktop(&root.join(rel)).unwrap_or_else(|| panic!("{rel} parses"));
        let chords = |m: &serde_json::Value| -> Vec<String> { m["shortcuts"].as_array().unwrap().iter().map(|e| e[0].as_str().unwrap().to_string()).collect() };
        for rel in ["apps/text/sankasi-text.desktop", "crates/sankasi-music/sankasi-music.desktop", "apps/terminal/sankasi-terminal.desktop", "apps/files/sankasi-files.desktop", "apps/settings/sankasi-settings.desktop"] {
            let m = load(rel);
            let n = m["shortcuts"].as_array().map_or(0, |a| a.len());
            assert!(n >= 1 && n <= crate::shortcut_overlay::MAX_APP, "{rel}: {n} shortcuts");
        }
        let text = chords(&load("apps/text/sankasi-text.desktop"));
        for want in ["Ctrl+N", "Ctrl+O", "Ctrl+S", "Ctrl+F", "Ctrl+Z", "Ctrl+W"] {
            assert!(text.iter().any(|c| c == want), "the Text Editor lists {want}: {text:?}");
        }
        assert!(chords(&load("crates/sankasi-music/sankasi-music.desktop")).iter().any(|c| c == "Space"), "Music lists Space");
        assert!(chords(&load("apps/terminal/sankasi-terminal.desktop")).iter().any(|c| c == "Ctrl+,"), "the terminal lists its Preferences shortcut");
        // six cards wrap to a second row of the overlay
        let l = crate::shell::shortcut_overlay::layout(1920, 1080, 1, 6);
        assert_eq!(l.app_cards.len(), 6);
        assert_eq!(l.app_cards[4].1, l.app_cards[0].1 + 80 + 12, "the fifth card starts the second row");
        assert_eq!(l.container.3, 532);
    }
}

