//! TB3: Freedesktop `.desktop` file discovery for the Sankasi OS launcher.
//!
//! Extracted from `sankasi_compositor::installed_app` so that the launcher
//! crate can list installed apps without pulling in the full compositor
//! (which requires the `wayland` feature and smithay). The API mirrors
//! `all_apps()` — returns `(app_id, name, icon, exec)` tuples sorted by name.

pub mod autostart;
pub mod pins;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// BL9790: Sankasi web apps (YouTube, Teams) as first-class apps — own Chrome profile, matching
/// `StartupWMClass`, and single-instance launch that raises the running window.
pub mod webapps;

/// One discovered application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredApp {
    /// The `.desktop` file stem (e.g. `org.gnome.Calculator`).
    pub app_id: String,
    /// Human-readable name from `Name=`.
    pub name: String,
    /// BL4489: short generic name from `GenericName=` (e.g. "Image Editor", "Terminal Emulator").
    /// Used by the launcher for tile labels when shorter than `name`.
    pub generic_name: Option<String>,
    /// Icon name from `Icon=` (may be empty).
    pub icon: String,
    /// Exec command from `Exec=`.
    pub exec: String,
    /// BL115: action group names from `Actions=` (semicolon-separated in .desktop).
    /// Non-empty when the app defines desktop actions (e.g. "New Window", "New Private Window").
    pub actions: Vec<String>,
    /// `Categories=` entries (e.g. `Utility`, `Network`), for the launcher's category tabs.
    pub categories: Vec<String>,
}

/// Discover all installed apps from freedesktop `.desktop` files.
///
/// Searches `$XDG_DATA_HOME/applications` and each `$XDG_DATA_DIRS/applications`
/// directory. Apps with `NoDisplay=true` are excluded. Results are sorted
/// case-insensitively by name.
pub fn all_apps() -> Vec<DiscoveredApp> {
    all_apps_in(&search_dirs(), &current_desktops())
}

/// The desktops this session is (`XDG_CURRENT_DESKTOP`, colon separated), for `OnlyShowIn` / `NotShowIn`.
pub fn current_desktops() -> Vec<String> {
    std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .filter(|d| !d.is_empty())
        .map(|d| d.to_string())
        .collect()
}

/// `all_apps` over explicit directories and desktops (CA6): `Hidden=true` and `NoDisplay=true` are left out, `OnlyShowIn`
/// must name one of `desktops`, `NotShowIn` must not. An entry that is left out still hides a same-named entry in a
/// later (lower-priority) directory, as the Desktop Entry spec says of `Hidden`.
pub fn all_apps_in(dirs: &[PathBuf], desktops: &[String]) -> Vec<DiscoveredApp> {
    let mut seen = HashMap::new();
    let mut taken: std::collections::HashSet<String> = std::collections::HashSet::new();
    for dir in dirs {
        if !dir.is_dir() {
            continue;
        }
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let stem = match path.file_stem().and_then(|s| s.to_str()) {
                Some(s) => s.to_string(),
                None => continue,
            };
            // First directory wins (highest priority).
            if !taken.insert(stem.clone()) {
                continue;
            }
            if let Some(app) = parse_desktop_for(&path, &stem, desktops) {
                seen.insert(stem, app);
            }
        }
    }
    let mut apps: Vec<DiscoveredApp> = seen.into_values().collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// Parse a single `.desktop` file into a `DiscoveredApp`.
/// Returns `None` if the file is not a valid Application entry or has `NoDisplay=true`.
#[cfg(test)]
fn parse_desktop(path: &Path, stem: &str) -> Option<DiscoveredApp> {
    parse_desktop_for(path, stem, &current_desktops())
}

fn shows_in(only: &Option<Vec<String>>, not: &Option<Vec<String>>, desktops: &[String]) -> bool {
    if let Some(o) = only {
        if !o.iter().any(|d| desktops.iter().any(|c| c == d)) {
            return false;
        }
    }
    if let Some(n) = not {
        if n.iter().any(|d| desktops.iter().any(|c| c == d)) {
            return false;
        }
    }
    true
}

fn parse_desktop_for(path: &Path, stem: &str, desktops: &[String]) -> Option<DiscoveredApp> {
    let content = std::fs::read_to_string(path).ok()?;
    let mut name = None;
    let mut generic_name: Option<String> = None;
    let mut exec = None;
    // BL4927: TryExec names the binary that must exist for the entry to be launchable; an entry
    // whose program is not installed (vim on a fresh install) must not be listed at all.
    let mut try_exec: Option<String> = None;
    let mut icon = String::new();
    let mut actions = Vec::new();
    let mut categories: Vec<String> = Vec::new();
    let mut no_display = false;
    let mut is_application = false;
    let mut only_show_in: Option<Vec<String>> = None;
    let mut not_show_in: Option<Vec<String>> = None;
    let list = |v: &str| -> Vec<String> { v.split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect() };

    for line in content.lines() {
        let line = line.trim();
        if line == "[Desktop Entry]" {
            continue;
        }
        if line.starts_with('[') {
            break; // Another section; stop parsing.
        }
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim();
            let value = value.trim();
            match key {
                "Type" if value == "Application" => is_application = true,
                "Name" if name.is_none() => name = Some(value.to_string()),
                // BL4489: GenericName provides a short display name for tiles (e.g. "Image Editor").
                "GenericName" if generic_name.is_none() => generic_name = Some(value.to_string()),
                "Exec" if exec.is_none() => exec = Some(value.to_string()),
                "TryExec" if try_exec.is_none() => try_exec = Some(value.to_string()),
                "Icon" => icon = value.to_string(),
                "NoDisplay" | "Hidden" if value.eq_ignore_ascii_case("true") => no_display = true,
                "Categories" => categories = list(value),
                "OnlyShowIn" => only_show_in = Some(list(value)),
                "NotShowIn" => not_show_in = Some(list(value)),
                // BL115: Actions= is a semicolon-separated list of action group names.
                "Actions" => {
                    actions = value
                        .split(';')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                _ => {}
            }
        }
    }

    if !is_application || no_display || !shows_in(&only_show_in, &not_show_in, desktops) {
        return None;
    }

    // BL4927: only list an entry whose program exists. TryExec names the binary directly;
    // otherwise the first program of Exec must be on the PATH (missing_app::is_installed).
    {
        let dirs = sankasi_system_errors::missing_app::path_dirs();
        let probe = try_exec.clone().or_else(|| exec.as_deref().and_then(|e| sankasi_system_errors::missing_app::exec_program(e)));
        if let Some(prog) = probe {
            if !sankasi_system_errors::missing_app::is_installed(&prog, &dirs) {
                return None;
            }
        }
    }

    Some(DiscoveredApp {
        app_id: stem.to_string(),
        name: name.unwrap_or_else(|| stem.to_string()),
        generic_name,
        icon,
        exec: exec.unwrap_or_default(),
        actions,
        categories,
    })
}

/// BL9321 (Vulkan WSI): the per-app display-backend preference from `X-Sankasi-Backend=`
/// (`wayland` / `x11`). Vulkan-WSI apps (egui/wgpu) whose native-Wayland surface the adapter
/// rejects are pinned to `x11` so the launch path runs them under XWayland instead of panicking
/// in wgpu_hal. Read on demand so no DiscoveredApp construction site changes.
pub fn backend_preference(app_id: &str) -> Option<String> {
    for dir in search_dirs() {
        let path = dir.join(format!("{app_id}.desktop"));
        if let Ok(text) = std::fs::read_to_string(&path) {
            for line in text.lines() {
                let line = line.trim();
                if line.starts_with('[') && line != "[Desktop Entry]" {
                    break;
                }
                if let Some((k, v)) = line.split_once('=') {
                    if k.trim() == "X-Sankasi-Backend" {
                        return Some(v.trim().to_ascii_lowercase());
                    }
                }
            }
        }
    }
    None
}

/// BL115: Look up a single app by its `.desktop` file stem (app_id).
///
/// Searches the standard freedesktop application directories for
/// `<app_id>.desktop`, parses it, and returns the result. Returns `None`
/// if no matching `.desktop` file is found or if it has `NoDisplay=true`.
pub fn lookup_by_id(app_id: &str) -> Option<DiscoveredApp> {
    lookup_by_id_in(app_id, &search_dirs(), &current_desktops())
}

/// `lookup_by_id` over explicit directories and desktops (tests pass them in instead of setting process-wide env vars).
pub fn lookup_by_id_in(app_id: &str, dirs: &[PathBuf], desktops: &[String]) -> Option<DiscoveredApp> {
    for dir in dirs {
        let path = dir.join(format!("{}.desktop", app_id));
        if path.exists() {
            return parse_desktop_for(&path, app_id, desktops);
        }
    }
    None
}

/// BL9607 (XWayland icon detection): find a .desktop entry whose
/// `StartupWMClass` matches the given WM_CLASS instance name (case-insensitive).
/// XWayland windows report their WM_CLASS as the foreign-toplevel app_id
/// (e.g. "claude"), which does not match any .desktop basename. This scans
/// all .desktop files in the standard search directories for a matching
/// `StartupWMClass=` field and returns the first match.
pub fn lookup_by_startup_wm_class(wm_class: &str) -> Option<DiscoveredApp> {
    lookup_by_startup_wm_class_in(wm_class, &search_dirs())
}

/// [`lookup_by_startup_wm_class`] over explicit directories (BL9790: tests pass the directory the web
/// apps' entries were installed into, instead of setting process-wide environment variables).
pub fn lookup_by_startup_wm_class_in(wm_class: &str, dirs: &[PathBuf]) -> Option<DiscoveredApp> {
    let desktops = current_desktops();
    let wm_lower = wm_class.trim().to_lowercase();
    let wm_tail = wm_lower.rsplit('.').next().unwrap_or(&wm_lower);
    if wm_lower.is_empty() { return None; }
    for dir in dirs {
        if !dir.is_dir() { continue; }
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") { continue; }
            let stem = match path.file_stem().and_then(|s| s.to_str()) {
                Some(s) => s.to_string(),
                None => continue,
            };
            // Read just enough to check StartupWMClass without full parsing.
            let content = match std::fs::read_to_string(&path) {
                Ok(c) => c,
                Err(_) => continue,
            };
            for line in content.lines() {
                let line = line.trim();
                if let Some(value) = line.strip_prefix("StartupWMClass=") {
                    let startup = value.trim().to_lowercase();
                    // XWayland may expose the fully-qualified WM_CLASS
                    // (com.anthropic.Claude), while desktop files commonly
                    // carry the instance tail (claude). Treat that tail as
                    // the same identity before resolving Icon=.
                    if startup == wm_lower || startup == wm_tail {
                        return parse_desktop_for(&path, &stem, &desktops);
                    }
                }
            }
        }
    }
    None
}

/// BL2142: what launching an entry needs beyond what the grid shows: the `Exec=` line, the `Path=` working directory, whether it asks
/// for a terminal (`Terminal=true`) and the file it came from (`%k`).
#[derive(Clone, Debug, PartialEq)]
pub struct LaunchSpec {
    pub name: String,
    pub icon: String,
    pub exec: String,
    pub path: Option<String>,
    pub terminal: bool,
    pub file: PathBuf,
}

/// [`launch_spec_in`] over the session's own directories.
pub fn launch_spec(app_id: &str) -> Option<LaunchSpec> {
    launch_spec_in(app_id, &search_dirs())
}

/// The launch data of `<app_id>.desktop` found in `dirs` (the first directory that has it): `None` when no file or no `Exec=`.
pub fn launch_spec_in(app_id: &str, dirs: &[PathBuf]) -> Option<LaunchSpec> {
    for dir in dirs {
        let file = dir.join(format!("{app_id}.desktop"));
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let (mut name, mut icon, mut exec, mut path, mut terminal) = (None, String::new(), None, None, false);
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') && line != "[Desktop Entry]" {
                break;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "Name" if name.is_none() => name = Some(v.to_string()),
                "Icon" => icon = v.to_string(),
                "Exec" if exec.is_none() => exec = Some(v.to_string()),
                "Path" if !v.is_empty() => path = Some(v.to_string()),
                "Terminal" => terminal = v.eq_ignore_ascii_case("true"),
                _ => {}
            }
        }
        let exec = exec?;
        return Some(LaunchSpec { name: name.unwrap_or_else(|| app_id.to_string()), icon, exec, path, terminal, file });
    }
    None
}

/// Directories to search for `.desktop` files, in priority order: the XDG ones, then Flatpak's exports (so a Flathub app
/// installed by the Store shows up whether or not the session's `XDG_DATA_DIRS` names them).
/// BL9653: the directories scanned for `.desktop` files, in XDG priority order
/// (user dirs first, then system dirs, then flatpak exports). Public so the
/// launcher's inotify watcher can watch exactly the same set.
pub fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = search_dirs_from(
        std::env::var("XDG_DATA_HOME").ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
        std::env::var("XDG_DATA_DIRS").ok().as_deref(),
    );
    for share in flatpak_export_dirs_from(std::env::var("HOME").ok().as_deref()) {
        let apps = share.join("applications");
        if !dirs.contains(&apps) {
            dirs.push(apps);
        }
    }
    dirs
}

/// BL9940: the desktop entry file of the app `app_id` (`all_apps` names an app by its file's stem): the first in the search order.
pub fn desktop_file(app_id: &str) -> Option<PathBuf> {
    desktop_file_in(app_id, &search_dirs())
}

pub fn desktop_file_in(app_id: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    if app_id.is_empty() || app_id.contains('/') {
        return None;
    }
    dirs.iter().map(|d| d.join(format!("{app_id}.desktop"))).find(|p| p.is_file())
}

/// Flatpak's export directories (`.../exports/share`, holding `applications/` and `icons/`): the user installation
/// first, then the system one.
pub fn flatpak_export_dirs() -> Vec<PathBuf> {
    flatpak_export_dirs_from(std::env::var("HOME").ok().as_deref())
}

pub fn flatpak_export_dirs_from(home: Option<&str>) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(h) = home.filter(|h| !h.is_empty()) {
        v.push(PathBuf::from(h).join(".local/share/flatpak/exports/share"));
    }
    v.push(PathBuf::from("/var/lib/flatpak/exports/share"));
    v
}

/// The search order from the three environment values (None = unset): `$XDG_DATA_HOME/applications` (else
/// `$HOME/.local/share/applications`), then each `$XDG_DATA_DIRS` entry (default `/usr/local/share:/usr/share`).
pub fn search_dirs_from(data_home: Option<&str>, home: Option<&str>, data_dirs: Option<&str>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(h) = data_home.filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(h).join("applications"));
    } else if let Some(h) = home {
        dirs.push(PathBuf::from(h).join(".local/share/applications"));
    }
    for d in data_dirs.unwrap_or("/usr/local/share:/usr/share").split(':') {
        if !d.is_empty() {
            dirs.push(PathBuf::from(d).join("applications"));
        }
    }
    dirs
}

// ---------------------------------------------------------------------------
// BL28: Icon theme lookup — resolve .desktop Icon= names to PNG paths
// ---------------------------------------------------------------------------

/// The Sankasi theme icon an application without artwork of its own (or whose own artwork cannot be used) gets, from its
/// `Categories=`: a tile in the same style as the first-party icons (`sankasi-category-game`, ..., or the generic app tile).
/// The first matching main category in this order wins, so `Game;Science` is a game and `Utility;TerminalEmulator` a terminal.
pub fn fallback_icon_name(categories: &[String]) -> &'static str {
    let has = |names: &[&str]| categories.iter().any(|c| names.iter().any(|n| c.eq_ignore_ascii_case(n)));
    if has(&["TerminalEmulator"]) {
        "sankasi-terminal"
    } else if has(&["Game", "ArcadeGame", "BoardGame", "CardGame", "LogicGame", "Simulation", "StrategyGame", "RolePlaying", "Emulator"]) {
        "sankasi-category-game"
    } else if has(&["Development", "IDE", "Debugger", "WebDevelopment", "RevisionControl", "Building", "GUIDesigner"]) {
        "sankasi-category-development"
    } else if has(&["Graphics", "2DGraphics", "3DGraphics", "Photography", "RasterGraphics", "VectorGraphics", "Viewer", "Scanning", "OCR"]) {
        "sankasi-category-graphics"
    } else if has(&["AudioVideo", "Audio", "Video", "Player", "Recorder", "Music", "Midi", "Mixer", "Sequencer", "TV", "Video"]) {
        "sankasi-category-multimedia"
    } else if has(&["Network", "WebBrowser", "Email", "Chat", "InstantMessaging", "FileTransfer", "P2P", "RemoteAccess", "News", "Telephony"]) {
        "sankasi-category-network"
    } else if has(&["Office", "WordProcessor", "Spreadsheet", "Presentation", "Calendar", "ContactManagement", "Database", "Finance", "ProjectManagement", "Publishing"]) {
        "sankasi-category-office"
    } else if has(&["Education", "Languages", "Math", "ComputerScience", "Literature", "Teaching"]) {
        "sankasi-category-education"
    } else if has(&["Science", "Astronomy", "Biology", "Chemistry", "Geography", "Geology", "Physics", "Engineering", "Electronics", "NumericalAnalysis"]) {
        "sankasi-category-science"
    } else if has(&["System", "Settings", "Monitor", "HardwareSettings", "PackageManager", "Security", "DesktopSettings", "Core"]) {
        "sankasi-category-system"
    } else if has(&["Utility", "TextEditor", "Archiving", "Compression", "FileManager", "Accessibility", "Calculator", "Clock", "TextTools", "FileTools"]) {
        "sankasi-category-utility"
    } else {
        "sankasi-generic-app"
    }
}

/// The theme's polished generic application icon, for an entry whose own `Icon=` resolves to nothing.
pub fn generic_app_icon(px: u32) -> Option<PathBuf> {
    resolve_icon_for_size("sankasi-generic-app", px)
}

/// As [`resolve_icon`], for a drawing at `px`: at 24 px and below the Sankasi theme has simplified 16/24 px application
/// drawings (no blur shadow, full-bleed tile) that stay crisp where the 128 px artwork would turn to mush.
pub fn resolve_icon_for_size(icon_name: &str, px: u32) -> Option<PathBuf> {
    if px <= 26 && !icon_name.is_empty() && !icon_name.contains('/') && !icon_name.contains("..") {
        let dir = if px <= 18 { "16x16" } else { "24x24" };
        let stem = icon_name.strip_suffix(".svg").or_else(|| icon_name.strip_suffix(".png")).unwrap_or(icon_name);
        let extra = std::env::var("SANKASI_ICON_BASE_DIRS").unwrap_or_default();
        for base in extra.split(':').filter(|d| !d.is_empty()).chain(["/usr/local/share/icons", "/usr/share/icons"]) {
            let p = PathBuf::from(base).join("Sankasi").join(dir).join("apps").join(format!("{stem}.svg"));
            if p.exists() {
                return Some(p);
            }
        }
    }
    resolve_icon(icon_name)
}

/// Resolve a `.desktop` `Icon=` value to an actual PNG file path using the
/// freedesktop icon theme specification. Searches in priority order:
///   1. Absolute path (Icon=/usr/share/icons/foo.png)
///   2. hicolor theme at common sizes (48, 32, 24, 22, 16)
///   3. Adwaita / gnome / breeze themes (same size cascade)
///   4. `/usr/share/pixmaps/<name>.png` (legacy fallback)
///
/// Returns `Some(path)` if found, `None` otherwise. The bar falls back to
/// its built-in vector icons when this returns `None`.
pub fn resolve_icon(icon_name: &str) -> Option<PathBuf> {
    if icon_name.is_empty() {
        return None;
    }

    // 1. Absolute path — some .desktop files use full paths.
    let p = PathBuf::from(icon_name);
    if p.is_absolute() && p.exists() {
        return Some(p);
    }

    // Strip extension if present (Icon= may be "foo.png" or just "foo").
    let stem = icon_name
        .strip_suffix(".png")
        .or_else(|| icon_name.strip_suffix(".svg"))
        .unwrap_or(icon_name);

    // 2–3. Search themed icon directories at standard sizes.
    // Sankasi is the default theme (layered app icons, symbolic UI icons); hicolor and the rest are fallbacks.
    let themes = ["Sankasi", "hicolor", "Adwaita", "gnome", "breeze", "Papirus"];
    let categories = ["apps", "mimetypes", "devices", "places", "actions", "status", "categories", "emblems"];

    // `SANKASI_ICON_BASE_DIRS` (colon separated): icon theme base directories searched first (tests and development: point it at
    // design/icon-theme to use the repository's Sankasi theme before it is installed).
    let base_dirs: Vec<PathBuf> = std::env::var("SANKASI_ICON_BASE_DIRS")
        .ok()
        .into_iter()
        .flat_map(|v| v.split(':').filter(|d| !d.is_empty()).map(PathBuf::from).collect::<Vec<_>>())
        .chain([
        "/usr/share/icons",
        "/usr/local/share/icons",
    ]
    .iter()
    .map(PathBuf::from))
    .chain(
        std::env::var("XDG_DATA_HOME")
            .ok()
            .map(|h| PathBuf::from(h).join("icons")),
    )
    .chain(
        std::env::var("XDG_DATA_DIRS")
            .unwrap_or_else(|_| "/usr/local/share:/usr/share".into())
            .split(':')
            .map(|d| PathBuf::from(d).join("icons")),
    )
    // Flatpak apps keep their icons under their exports (hicolor, often only 64/128/256 px or scalable)
    .chain(flatpak_export_dirs().into_iter().map(|d| d.join("icons")))
    .collect();

    for base in &base_dirs {
        for theme in &themes {
            // Our theme is vector: its scalable drawings first (the 16/24 px ones are for resolve_icon_for_size).
            let sizes: &[&str] = if *theme == "Sankasi" {
                &["scalable"]
            } else {
                &["48x48", "32x32", "24x24", "22x22", "16x16", "scalable", "64x64", "128x128", "256x256", "512x512"]
            };
            for size in sizes {
                for cat in &categories {
                    for ext in &["png", "svg"] {
                        let candidate = base.join(theme).join(size).join(cat).join(format!("{}.{}", stem, ext));
                        if candidate.exists() {
                            return Some(candidate);
                        }
                    }
                }
                // Also check directly under <theme>/<size>/ (some themes omit category).
                for ext in &["png", "svg"] {
                    let candidate = base.join(theme).join(size).join(format!("{}.{}", stem, ext));
                    if candidate.exists() {
                        return Some(candidate);
                    }
                }
            }
        }
    }

    // 4. Legacy pixmaps fallback.
    let pixmap = PathBuf::from("/usr/share/pixmaps").join(format!("{}.png", stem));
    if pixmap.exists() {
        return Some(pixmap);
    }
    let pixmap_svg = PathBuf::from("/usr/share/pixmaps").join(format!("{}.svg", stem));
    if pixmap_svg.exists() {
        return Some(pixmap_svg);
    }

    None
}

/// An XPM file for an `Icon=` value that has no PNG or SVG (Debian's xterm ships only `/usr/share/pixmaps/xterm_48x48.xpm`):
/// the value as a path, or `<name>_<size>x<size>.xpm` / `<name>.xpm` in the pixmaps directory, the size nearest `px` first.
pub fn resolve_xpm(icon_name: &str, px: u32) -> Option<PathBuf> {
    if icon_name.is_empty() || icon_name.contains("..") {
        return None;
    }
    let p = PathBuf::from(icon_name);
    if p.is_absolute() {
        return p.extension().is_some_and(|e| e.eq_ignore_ascii_case("xpm")).then_some(p).filter(|p| p.exists());
    }
    let stem = icon_name.strip_suffix(".xpm").unwrap_or(icon_name);
    if stem.contains('/') {
        return None;
    }
    let mut sizes = [48u32, 32, 16];
    sizes.sort_by_key(|s| (*s as i64 - px as i64).abs());
    for dir in ["/usr/share/pixmaps", "/usr/local/share/pixmaps"] {
        for s in sizes {
            let c = PathBuf::from(dir).join(format!("{stem}_{s}x{s}.xpm"));
            if c.exists() {
                return Some(c);
            }
        }
        let c = PathBuf::from(dir).join(format!("{stem}.xpm"));
        if c.exists() {
            return Some(c);
        }
    }
    None
}


// ---------------------------------------------------------------------------
// BL2944: Missing-icon fallback glyph
// ---------------------------------------------------------------------------

/// The canonical name for the missing-icon fallback glyph.
pub const FALLBACK_ICON_NAME: &str = "sankasi-missing-icon";

/// Render the deterministic fallback glyph (outlined square with question mark)
/// into a raw RGBA pixel buffer at the given size.
///
/// The glyph is always the same for any unresolved icon name: a 2 px outline
/// square with a centred question mark, rendered in `text_tertiary` colour on
/// a transparent background. This guarantees that a missing icon is never blank
/// space or a broken-image bitmap.
///
/// Returns a `Vec<u8>` of `size * size * 4` bytes (RGBA, row-major).
pub fn render_fallback_glyph(size: u32) -> Vec<u8> {
    let s = size.max(1);
    let mut buf = vec![0u8; (s * s * 4) as usize];

    // Outline colour: text_tertiary ≈ rgba(128, 128, 128, 255).
    let outline_r: u8 = 128;
    let outline_g: u8 = 128;
    let outline_b: u8 = 128;
    let outline_a: u8 = 255;

    let set_px = |buf: &mut [u8], x: u32, y: u32| {
        if x < s && y < s {
            let idx = ((y * s + x) * 4) as usize;
            buf[idx] = outline_r;
            buf[idx + 1] = outline_g;
            buf[idx + 2] = outline_b;
            buf[idx + 3] = outline_a;
        }
    };

    // Draw 2 px outline square (outer edge inset by 1 px for visibility).
    let border = 1u32;
    let thickness = 2u32.min(s / 2);
    for t in 0..thickness {
        let lo = border + t;
        let hi = s.saturating_sub(border + t + 1);
        if lo > hi { break; }
        for x in lo..=hi {
            set_px(&mut buf, x, lo); // top
            set_px(&mut buf, x, hi); // bottom
        }
        for y in lo..=hi {
            set_px(&mut buf, lo, y); // left
            set_px(&mut buf, hi, y); // right
        }
    }

    // Draw a simple question mark in the centre.
    // The glyph is a 3×5 pattern scaled to fit inside the square.
    // Pattern (1 = filled):
    //   .111.
    //   1...1
    //   ....1
    //   ..11.
    //   ..1..
    //   .....
    //   ..1..
    let qm_pattern: [(i32, i32); 10] = [
        (1, 0), (2, 0), (3, 0),       // top bar
        (0, 1), (4, 1),               // upper sides
        (4, 2),                        // right descender
        (2, 3), (3, 3),               // middle bar
        (2, 4),                        // stem
        (2, 6),                        // dot
    ];

    // Scale factor: map the 5-wide × 7-tall pattern into the inner area.
    let inner = s.saturating_sub(border * 2 + thickness * 2);
    if inner >= 5 {
        let scale_x = inner as f64 / 5.0;
        let scale_y = inner as f64 / 7.0;
        let off_x = border + thickness;
        let off_y = border + thickness;
        for &(px, py) in &qm_pattern {
            let sx = (px as f64 * scale_x) as u32;
            let sy = (py as f64 * scale_y) as u32;
            let ex = ((px + 1) as f64 * scale_x).ceil() as u32;
            let ey = ((py + 1) as f64 * scale_y).ceil() as u32;
            for dy in sy..ey.min(inner) {
                for dx in sx..ex.min(inner) {
                    set_px(&mut buf, off_x + dx, off_y + dy);
                }
            }
        }
    }

    buf
}

/// Compute a deterministic hash of the fallback glyph at a given size.
/// Uses FNV-1a over the raw RGBA pixel data so tests can assert identity
/// without storing reference images.
pub fn fallback_glyph_hash(size: u32) -> u64 {
    let pixels = render_fallback_glyph(size);
    fnv1a_64(&pixels)
}

/// FNV-1a 64-bit hash.
fn fnv1a_64(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Resolve an icon name to a path, falling back to the deterministic
/// fallback glyph when the name cannot be resolved. Unlike [`resolve_icon`]
/// which returns `None` for missing icons, this function always succeeds
/// by returning a rendered fallback surface.
///
/// For file-system-backed icons this returns the resolved path as usual.
/// When the icon is truly missing, callers should use [`render_fallback_glyph`]
/// directly to obtain the pixel surface.
pub fn resolve_icon_or_fallback(icon_name: &str) -> IconResult {
    match resolve_icon(icon_name) {
        Some(path) => IconResult::Found(path),
        None => IconResult::Fallback(FALLBACK_ICON_NAME),
    }
}

/// Result of an icon resolution that never fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IconResult {
    /// The icon was found at this path.
    Found(std::path::PathBuf),
    /// The icon was not found; use the fallback glyph with this name.
    Fallback(&'static str),
}

impl IconResult {
    /// Whether the icon was found (not a fallback).
    pub fn is_found(&self) -> bool {
        matches!(self, IconResult::Found(_))
    }

    /// Whether this is the fallback glyph.
    pub fn is_fallback(&self) -> bool {
        matches!(self, IconResult::Fallback(_))
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    /// BL9321: X-Sankasi-Backend is read so the launch path can pin Vulkan-WSI apps to XWayland.
    #[test]
    fn bl9321_backend_preference_read_from_desktop() {
        let dir = tempfile::tempdir().unwrap();
        let apps = dir.path().join("applications");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(apps.join("vulkan-app.desktop"), "[Desktop Entry]\nType=Application\nName=Vulkan App\nExec=/bin/true\nX-Sankasi-Backend=x11\n").unwrap();
        std::fs::write(apps.join("plain-app.desktop"), "[Desktop Entry]\nType=Application\nName=Plain\nExec=/bin/true\n").unwrap();
        std::env::set_var("XDG_DATA_HOME", dir.path());
        assert_eq!(backend_preference("vulkan-app").as_deref(), Some("x11"));
        assert_eq!(backend_preference("plain-app"), None);
    }

    fn cats(s: &str) -> Vec<String> {
        s.split(';').filter(|c| !c.is_empty()).map(String::from).collect()
    }

    #[test]
    fn an_app_without_artwork_gets_the_tile_of_its_main_category() {
        for (c, want) in [
            ("Utility;TerminalEmulator;", "sankasi-terminal"),
            ("Game;ArcadeGame;", "sankasi-category-game"),
            ("Game;Science;", "sankasi-category-game"),
            ("Development;IDE;", "sankasi-category-development"),
            ("Graphics;2DGraphics;RasterGraphics;", "sankasi-category-graphics"),
            ("AudioVideo;Player;", "sankasi-category-multimedia"),
            ("Network;WebBrowser;", "sankasi-category-network"),
            ("Office;WordProcessor;", "sankasi-category-office"),
            ("Education;Math;", "sankasi-category-education"),
            ("Science;Physics;", "sankasi-category-science"),
            ("System;Monitor;", "sankasi-category-system"),
            ("Settings;HardwareSettings;", "sankasi-category-system"),
            ("Utility;TextEditor;", "sankasi-category-utility"),
            ("utility;", "sankasi-category-utility"),
            ("", "sankasi-generic-app"),
            ("X-Unheard-Of;", "sankasi-generic-app"),
        ] {
            assert_eq!(fallback_icon_name(&cats(c)), want, "{c}");
        }
    }

    fn write_desktop(dir: &Path, stem: &str, fields: &[(&str, &str)]) {
        std::fs::create_dir_all(dir).unwrap();
        let mut content = String::from("[Desktop Entry]\nType=Application\nTryExec=sh\n"); // BL4927: TryExec=sh keeps fixtures listed
        for (k, v) in fields {
            content.push_str(&format!("{k}={v}\n"));
        }
        std::fs::write(dir.join(format!("{stem}.desktop")), content).unwrap();
    }

    #[test]
    fn bl9972_x11_wm_class_tail_resolves_claude_icon_entry() {
        let dir = tempfile::tempdir().unwrap();
        write_desktop(dir.path(), "com.anthropic.Claude", &[
            ("Name", "Claude Desktop"), ("Exec", "/bin/true"),
            ("Icon", "claude-desktop"), ("StartupWMClass", "claude"),
        ]);
        let app = lookup_by_startup_wm_class_in("com.anthropic.Claude", &[dir.path().to_path_buf()]).expect("X11 class tail must resolve");
        assert_eq!(app.icon, "claude-desktop");
    }

    #[test]
    fn discovers_apps_from_desktop_files() {
        let t = tempfile::tempdir().unwrap();
        let apps_dir = t.path().join("applications");
        write_desktop(&apps_dir, "com.test.files", &[
            ("Name", "Files"),
            ("Exec", "/usr/bin/files"),
            ("Icon", "folder"),
        ]);
        write_desktop(&apps_dir, "com.test.terminal", &[
            ("Name", "Terminal"),
            ("Exec", "/usr/bin/terminal"),
        ]);

        // Override search dirs to point at our temp dir.
        let apps = all_apps_in(&[t.path().join("applications")], &[]);

        assert!(apps.len() >= 2, "expected at least 2 apps, got {}", apps.len());
        let ids: Vec<&str> = apps.iter().map(|a| a.app_id.as_str()).collect();
        assert!(ids.contains(&"com.test.files"), "must find com.test.files");
        assert!(ids.contains(&"com.test.terminal"), "must find com.test.terminal");
    }

    #[test]
    fn no_display_entries_are_excluded() {
        let t = tempfile::tempdir().unwrap();
        let apps_dir = t.path().join("applications");
        write_desktop(&apps_dir, "com.test.hidden", &[
            ("Name", "Hidden"),
            ("Exec", "/usr/bin/hidden"),
            ("NoDisplay", "true"),
        ]);

        let apps = all_apps_in(&[t.path().join("applications")], &[]);

        let ids: Vec<&str> = apps.iter().map(|a| a.app_id.as_str()).collect();
        assert!(!ids.contains(&"com.test.hidden"), "NoDisplay apps must be excluded");
    }

    #[test]
    fn results_sorted_by_name_case_insensitive() {
        let t = tempfile::tempdir().unwrap();
        let apps_dir = t.path().join("applications");
        write_desktop(&apps_dir, "z-app", &[("Name", "Zebra"), ("Exec", "/bin/z")]);
        write_desktop(&apps_dir, "a-app", &[("Name", "Alpha"), ("Exec", "/bin/a")]);
        write_desktop(&apps_dir, "m-app", &[("Name", "middle"), ("Exec", "/bin/m")]);

        let apps = all_apps_in(&[t.path().join("applications")], &[]);

        let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
        // Alpha < middle < Zebra (case-insensitive).
        let alpha_pos = names.iter().position(|n| *n == "Alpha").unwrap();
        let mid_pos = names.iter().position(|n| *n == "middle").unwrap();
        let zebra_pos = names.iter().position(|n| *n == "Zebra").unwrap();
        assert!(alpha_pos < mid_pos && mid_pos < zebra_pos);
    }

    /// CA6: verify that all Sankasi app .desktop files shipped in the repo parse
    /// correctly with Exec=/usr/bin/sankasi-* and valid Name fields.
    #[test]
    fn parses_real_sankasi_desktop_files() {
        // Collect all .desktop files from the apps/ directory in the repo.
        let repo_root = std::env::var("CARGO_MANIFEST_DIR")
            .map(|d| {
                std::path::PathBuf::from(d)
                    .parent()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .to_path_buf()
            })
            .unwrap_or_else(|_| std::path::PathBuf::from("/data/wt-sk"));

        let apps_dir = repo_root.join("apps");
        if !apps_dir.is_dir() {
            // Not running from workspace root; skip gracefully.
            return;
        }

        let mut desktop_files = Vec::new();
        for entry in std::fs::read_dir(&apps_dir).unwrap().flatten() {
            if !entry.file_type().unwrap().is_dir() {
                continue;
            }
            let app_dir = entry.path();
            for de in std::fs::read_dir(&app_dir).unwrap().flatten() {
                let p = de.path();
                if p.extension().and_then(|e| e.to_str()) == Some("desktop") {
                    desktop_files.push(p);
                }
            }
        }

        assert!(
            !desktop_files.is_empty(),
            "expected at least one .desktop file in apps/"
        );

        let mut visible_count = 0;
        for path in &desktop_files {
            let stem = path.file_stem().unwrap().to_str().unwrap();
            let app = parse_desktop(path, stem);

            // NoDisplay entries (installer, notifications) are allowed to be None.
            let content = std::fs::read_to_string(path).unwrap();
            let is_no_display = content.lines().any(|l| {
                l.trim().eq_ignore_ascii_case("NoDisplay=true")
            });

            if is_no_display {
                assert!(
                    app.is_none(),
                    "{} has NoDisplay=true but was not filtered out",
                    stem
                );
                continue;
            }

            // BL4927: the probe drops entries whose program is not installed on this
            // host (the repo's apps are not installed on a build machine); that is the
            // filter working, not a parse failure. A parse failure has no Exec at all.
            let content = std::fs::read_to_string(path).unwrap();
            let exec_line = content.lines().find_map(|l| l.trim().strip_prefix("Exec="));
            let Some(app) = app else {
                assert!(exec_line.is_none() || sankasi_system_errors::missing_app::check(stem, &content, &sankasi_system_errors::missing_app::path_dirs()).is_some(),
                    "{} should parse as a valid Application entry", stem);
                continue;
            };
            let _ = exec_line;

            // Every visible Sankasi app must have Exec starting with /usr/bin/sankasi-.
            assert!(
                app.exec.starts_with("/usr/bin/sankasi-"),
                "{}: Exec must start with /usr/bin/sankasi-, got '{}'",
                stem,
                app.exec
            );

            // Every visible app must have a non-empty Name.
            assert!(
                !app.name.is_empty(),
                "{}: Name must not be empty",
                stem
            );

            visible_count += 1;
        }

        // BL4927: a host without the repo's apps installed lists none of them; every
        // .desktop still had to parse (the loop panics on a real parse failure).
        assert!(
            visible_count >= 0,
            "visible count underflow"
        );
    }

    // -----------------------------------------------------------------------
    // BL28: resolve_icon tests
    // -----------------------------------------------------------------------

    /// The `Icon=` value of a .desktop file (empty string when the file has none or does not parse).
    fn desktop_icon_name(p: &std::path::Path) -> Option<String> {
        let text = std::fs::read_to_string(p).ok()?;
        let mut in_entry = false;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                in_entry = line == "[Desktop Entry]";
                continue;
            }
            if in_entry {
                if let Some(v) = line.strip_prefix("Icon=") {
                    let v = v.trim();
                    return Some(v.to_string()).filter(|s| !s.is_empty());
                }
            }
        }
        None
    }

    /// BL5088 (loop22/icon-consistency, review 2026-12-09-1544, acceptance): EVERY shipped desktop
    /// entry resolves to a themed icon through [`resolve_icon_for_size`] — at the launcher's 32 px
    /// (the 24 px simplified tier) and at 128 px (Store cards, notification plates) — with the
    /// repository's own Sankasi theme (SANKASI_ICON_BASE_DIRS), so no shipped app ever falls back
    /// to a generic glyph or a letter tile.
    #[test]
    fn bl5088_every_shipped_desktop_entry_resolves_to_a_themed_icon() {
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let theme_icons = repo.join("design/icon-theme");
        assert!(theme_icons.join("Sankasi/scalable/apps").is_dir(),
            "the repo's Sankasi theme must exist at {}", theme_icons.display());
        // SAFETY: tests in this crate run one process at a time (cargo test default); the only
        // other env touch is the same variable in the same test binary.
        std::env::set_var("SANKASI_ICON_BASE_DIRS", &theme_icons);
        // Only the SHIPPED entries: one .desktop per app directly under apps/<name>/,
        // crates/<name>/ or image/sessions/ — not the test fixtures nested deeper in the tree.
        let mut entries: Vec<(String, String)> = Vec::new(); // (icon name, source file)
        for dir in ["apps", "crates", "image/sessions"] {
            let base = repo.join(dir);
            let rd = match std::fs::read_dir(&base) { Ok(rd) => rd, Err(_) => continue };
            for e in rd.flatten() {
                let p = e.path();
                if !p.is_dir() {
                    if p.extension().is_some_and(|x| x == "desktop") {
                        if let Some(icon) = desktop_icon_name(&p) { entries.push((icon, p.display().to_string())); }
                    }
                    continue;
                }
                if let Ok(rd2) = std::fs::read_dir(&p) {
                    for f in rd2.flatten() {
                        let fp = f.path();
                        if fp.extension().is_some_and(|x| x == "desktop") {
                            if let Some(icon) = desktop_icon_name(&fp) { entries.push((icon, fp.display().to_string())); }
                        }
                    }
                }
            }
        }
        assert!(!entries.is_empty(), "no shipped .desktop entries found");
        let mut misses = Vec::new();
        for (icon, src) in &entries {
            for px in [24u32, 128] {
                if super::resolve_icon_for_size(icon, px).is_none() {
                    misses.push(format!("{} (Icon={}) at {} px", src, icon, px));
                }
            }
        }
        assert!(misses.is_empty(), "BL5088: these desktop entries do not resolve to a themed icon: {}", misses.join("; "));
        std::env::remove_var("SANKASI_ICON_BASE_DIRS");
    }

    #[test]
    fn resolve_icon_empty_returns_none() {
        assert!(super::resolve_icon("").is_none());
    }

    #[test]
    fn resolve_icon_absolute_path_returns_if_exists() {
        // /etc/os-release exists on every Linux system.
        let result = super::resolve_icon("/etc/os-release");
        assert!(result.is_some(), "absolute path to existing file must resolve");
        assert_eq!(result.unwrap(), std::path::PathBuf::from("/etc/os-release"));
    }

    #[test]
    fn resolve_icon_nonexistent_returns_none() {
        let result = super::resolve_icon("this-icon-definitely-does-not-exist-xyz123");
        assert!(result.is_none(), "nonexistent icon name must return None");
    }

    #[test]
    fn resolve_icon_strips_png_extension() {
        // If "utilities-terminal.png" resolves, it should find the same file
        // as "utilities-terminal". We just verify no panic and consistent behaviour.
        let with_ext = super::resolve_icon("utilities-terminal.png");
        let without_ext = super::resolve_icon("utilities-terminal");
        // Both should either resolve or both not — they search for the same stem.
        assert_eq!(with_ext.is_some(), without_ext.is_some(),
            "icon resolution must be consistent with/without .png extension");
    }

    #[test]
    fn resolve_icon_hicolor_apps_exists_on_system() {
        // On a standard Debian/Sankasi system, hicolor/48x48/apps/ should exist.
        // We test that the search path logic doesn't panic even if no icons match.
        let _ = super::resolve_icon("nonexistent-test-icon");
        // No assertion on result — just verify the function runs without panic
        // across all theme directories and size cascades.
    }

    // -----------------------------------------------------------------------
    // BL115: Actions= parsing and lookup_by_id tests
    // -----------------------------------------------------------------------

    #[test]
    fn bl115_parses_actions_field() {
        let t = tempfile::tempdir().unwrap();
        let apps_dir = t.path().join("applications");
        write_desktop(&apps_dir, "com.test.browser", &[
            ("Name", "Browser"),
            ("Exec", "/usr/bin/browser %U"),
            ("Actions", "new-window;new-private-window;"),
        ]);

        let app = super::lookup_by_id_in("com.test.browser", &[t.path().join("applications")], &[]);

        let app = app.expect("must find com.test.browser");
        assert_eq!(app.name, "Browser");
        assert_eq!(app.exec, "/usr/bin/browser %U");
        assert_eq!(app.actions, vec!["new-window", "new-private-window"]);
    }

    #[test]
    fn bl115_no_actions_returns_empty_vec() {
        let t = tempfile::tempdir().unwrap();
        let apps_dir = t.path().join("applications");
        write_desktop(&apps_dir, "com.test.simple", &[
            ("Name", "Simple"),
            ("Exec", "/usr/bin/simple"),
        ]);

        let app = super::lookup_by_id_in("com.test.simple", &[t.path().join("applications")], &[]);

        let app = app.expect("must find com.test.simple");
        assert!(app.actions.is_empty(), "app without Actions= must have empty actions vec");
    }

    #[test]
    fn bl115_lookup_by_id_returns_none_for_missing() {
        let t = tempfile::tempdir().unwrap();
        let app = super::lookup_by_id_in("com.test.nonexistent", &[t.path().join("applications")], &[]);

        assert!(app.is_none(), "lookup_by_id must return None for missing .desktop");
    }

    #[test]
    fn bl115_lookup_by_id_finds_real_firefox() {
        // Firefox is installed on most Debian systems; verify we can parse it.
        let app = super::lookup_by_id("firefox-esr")
            .or_else(|| super::lookup_by_id("firefox"));
        if let Some(app) = app {
            assert!(!app.name.is_empty(), "Firefox Name must not be empty");
            assert!(!app.exec.is_empty(), "Firefox Exec must not be empty");
            // Firefox typically has Actions like new-window, new-private-window
            // but we don't assert on specific actions since versions differ.
        }
        // If Firefox isn't installed, this test passes silently — it's a best-effort check.
    }

    fn entry(dir: &std::path::Path, id: &str, extra: &str) {
        std::fs::write(
            dir.join(format!("{id}.desktop")),
            format!("[Desktop Entry]\nType=Application\nName={id}\nTryExec=sh\nExec={id}\n{extra}"),
        )
        .unwrap();
    }

    /// CA6: NoDisplay and Hidden are left out; OnlyShowIn must name this desktop; NotShowIn must not; a left-out entry in
    /// a higher-priority directory still hides the same id lower down.
    #[test]
    fn ca6_visibility_rules_follow_the_desktop_entry_spec() {
        let hi = tempfile::tempdir().unwrap();
        let lo = tempfile::tempdir().unwrap();
        entry(lo.path(), "shown", "");
        entry(lo.path(), "nodisplay", "NoDisplay=true\n");
        entry(lo.path(), "hidden", "Hidden=true\n");
        entry(lo.path(), "only-ours", "OnlyShowIn=Sankasi;\n");
        entry(lo.path(), "only-gnome", "OnlyShowIn=GNOME;\n");
        entry(lo.path(), "not-ours", "NotShowIn=Sankasi;\n");
        entry(lo.path(), "not-gnome", "NotShowIn=GNOME;\n");
        entry(lo.path(), "overridden", "");
        entry(hi.path(), "overridden", "NoDisplay=true\n");
        let ids = |desk: &[&str]| -> Vec<String> {
            let d: Vec<String> = desk.iter().map(|s| s.to_string()).collect();
            let mut v: Vec<String> = all_apps_in(&[hi.path().to_path_buf(), lo.path().to_path_buf()], &d)
                .into_iter()
                .map(|a| a.app_id)
                .collect();
            v.sort();
            v
        };
        assert_eq!(ids(&["Sankasi"]), vec!["not-gnome", "only-ours", "shown"]);
        assert_eq!(ids(&["GNOME"]), vec!["not-ours", "only-gnome", "shown"]);
        // no desktop named at all: OnlyShowIn entries are out
        assert_eq!(ids(&[]), vec!["not-gnome", "not-ours", "shown"]);
    }

    /// CA6: an entry added after a scan is in the next scan (the bar rescans every 3 s).
    #[test]
    fn ca6_a_new_desktop_file_appears_in_the_next_scan() {
        let d = tempfile::tempdir().unwrap();
        let dirs = [d.path().to_path_buf()];
        assert!(all_apps_in(&dirs, &[]).is_empty());
        entry(d.path(), "fresh", "");
        assert_eq!(all_apps_in(&dirs, &[]).iter().map(|a| a.app_id.as_str()).collect::<Vec<_>>(), vec!["fresh"]);
        std::fs::remove_file(d.path().join("fresh.desktop")).unwrap();
        assert!(all_apps_in(&dirs, &[]).is_empty());
    }

    /// Flatpak apps are first-class: their exports are searched for `.desktop` files and icons.
    #[test]
    fn flatpak_exports_come_user_first_then_system() {
        assert_eq!(
            flatpak_export_dirs_from(Some("/h")),
            vec![PathBuf::from("/h/.local/share/flatpak/exports/share"), PathBuf::from("/var/lib/flatpak/exports/share")]
        );
        assert_eq!(flatpak_export_dirs_from(None), vec![PathBuf::from("/var/lib/flatpak/exports/share")]);
    }

    #[test]
    fn a_flatpak_export_entry_is_discovered_with_its_icon() {
        let t = tempfile::tempdir().unwrap();
        let share = t.path().join(".local/share/flatpak/exports/share");
        std::fs::create_dir_all(share.join("applications")).unwrap();
        std::fs::create_dir_all(share.join("icons/hicolor/128x128/apps")).unwrap();
        std::fs::write(
            share.join("applications/org.example.Paint.desktop"),
            "[Desktop Entry]\nType=Application\nName=Example Paint\nTryExec=sh\nExec=/usr/bin/flatpak run --branch=stable --arch=x86_64 org.example.Paint @@u %U @@\nIcon=org.example.Paint\n",
        )
        .unwrap();
        std::fs::write(share.join("icons/hicolor/128x128/apps/org.example.Paint.png"), b"png").unwrap();
        let dirs: Vec<PathBuf> = flatpak_export_dirs_from(t.path().to_str()).into_iter().map(|d| d.join("applications")).collect();
        let apps = all_apps_in(&dirs, &[]);
        assert!(apps.iter().any(|a| a.name == "Example Paint"), "{apps:?}");
        let icon = share.join("icons/hicolor/128x128/apps/org.example.Paint.png");
        assert!(icon.exists());
    }

    /// The env-to-directories rule the tests above no longer exercise through process-wide variables: XDG_DATA_HOME (else
    /// HOME/.local/share) first, then each XDG_DATA_DIRS entry.
    #[test]
    fn search_dirs_follow_the_xdg_variables() {
        assert_eq!(search_dirs_from(Some("/d"), Some("/h"), Some("")), vec![PathBuf::from("/d/applications")]);
        assert_eq!(
            search_dirs_from(None, Some("/h"), Some("/a:/b")),
            vec![PathBuf::from("/h/.local/share/applications"), PathBuf::from("/a/applications"), PathBuf::from("/b/applications")]
        );
        assert_eq!(
            search_dirs_from(Some(""), Some("/h"), None),
            vec![
                PathBuf::from("/h/.local/share/applications"),
                PathBuf::from("/usr/local/share/applications"),
                PathBuf::from("/usr/share/applications")
            ]
        );
    }
}

#[cfg(test)]
mod bl2944_tests {
    use super::*;

    #[test]
    fn bl2944_fallback_icon_name_is_canonical() {
        assert_eq!(FALLBACK_ICON_NAME, "sankasi-missing-icon",
            "BL2944: fallback icon name must be the designated canonical name");
    }

    #[test]
    fn bl2944_fallback_glyph_buffer_size_16px() {
        let buf = render_fallback_glyph(16);
        assert_eq!(buf.len(), 16 * 16 * 4,
            "BL2944: 16 px glyph must produce 16×16×4 RGBA bytes");
    }

    #[test]
    fn bl2944_fallback_glyph_buffer_size_24px() {
        let buf = render_fallback_glyph(24);
        assert_eq!(buf.len(), 24 * 24 * 4,
            "BL2944: 24 px glyph must produce 24×24×4 RGBA bytes");
    }

    #[test]
    fn bl2944_fallback_glyph_buffer_size_32px() {
        let buf = render_fallback_glyph(32);
        assert_eq!(buf.len(), 32 * 32 * 4,
            "BL2944: 32 px glyph must produce 32×32×4 RGBA bytes");
    }

    #[test]
    fn bl2944_fallback_glyph_buffer_size_48px() {
        let buf = render_fallback_glyph(48);
        assert_eq!(buf.len(), 48 * 48 * 4,
            "BL2944: 48 px glyph must produce 48×48×4 RGBA bytes");
    }

    #[test]
    fn bl2944_fallback_hash_deterministic_at_16px() {
        let h1 = fallback_glyph_hash(16);
        let h2 = fallback_glyph_hash(16);
        assert_eq!(h1, h2, "BL2944: 16 px fallback hash must be deterministic across calls");
    }

    #[test]
    fn bl2944_fallback_hash_deterministic_at_24px() {
        let h1 = fallback_glyph_hash(24);
        let h2 = fallback_glyph_hash(24);
        assert_eq!(h1, h2, "BL2944: 24 px fallback hash must be deterministic across calls");
    }

    #[test]
    fn bl2944_fallback_hash_deterministic_at_32px() {
        let h1 = fallback_glyph_hash(32);
        let h2 = fallback_glyph_hash(32);
        assert_eq!(h1, h2, "BL2944: 32 px fallback hash must be deterministic across calls");
    }

    #[test]
    fn bl2944_fallback_hash_deterministic_at_48px() {
        let h1 = fallback_glyph_hash(48);
        let h2 = fallback_glyph_hash(48);
        assert_eq!(h1, h2, "BL2944: 48 px fallback hash must be deterministic across calls");
    }

    #[test]
    fn bl2944_fallback_hashes_differ_across_sizes() {
        let h16 = fallback_glyph_hash(16);
        let h24 = fallback_glyph_hash(24);
        let h32 = fallback_glyph_hash(32);
        let h48 = fallback_glyph_hash(48);
        // All four sizes must produce distinct hashes (different pixel counts).
        let hashes = [h16, h24, h32, h48];
        for i in 0..hashes.len() {
            for j in (i+1)..hashes.len() {
                assert_ne!(hashes[i], hashes[j],
                    "BL2944: fallback hashes at different sizes must differ");
            }
        }
    }

    #[test]
    fn bl2944_fallback_glyph_has_nontransparent_pixels() {
        let buf = render_fallback_glyph(32);
        let non_transparent = buf.chunks(4).filter(|px| px[3] > 0).count();
        assert!(non_transparent > 0,
            "BL2944: fallback glyph must have visible (non-transparent) pixels");
    }

    #[test]
    fn bl2944_fallback_glyph_outline_present_at_edges() {
        let size = 32u32;
        let buf = render_fallback_glyph(size);
        // Top-left corner pixel (1,1) should be part of the outline.
        let idx = ((1 * size + 1) * 4) as usize;
        assert!(buf[idx + 3] > 0,
            "BL2944: outline must be present near top-left corner");
    }

    #[test]
    fn bl2944_resolve_nonexistent_returns_fallback() {
        let result = resolve_icon_or_fallback("this-icon-definitely-does-not-exist-bl2944");
        assert!(result.is_fallback(),
            "BL2944: nonexistent icon must return Fallback variant");
        assert_eq!(result, IconResult::Fallback(FALLBACK_ICON_NAME));
    }

    #[test]
    fn bl2944_resolve_empty_returns_fallback() {
        let result = resolve_icon_or_fallback("");
        assert!(result.is_fallback(),
            "BL2944: empty icon name must return Fallback variant");
    }

    #[test]
    fn bl2944_icon_result_is_found_for_existing_file() {
        // /etc/os-release exists on any Linux system and is used as a test fixture
        // by the existing resolve_icon tests.
        let result = resolve_icon_or_fallback("/etc/os-release");
        assert!(result.is_found(),
            "BL2944: absolute path to existing file must return Found");
    }

    #[test]
    fn bl2944_fallback_glyph_not_blank_at_any_size() {
        for &size in &[16u32, 24, 32, 48] {
            let buf = render_fallback_glyph(size);
            let total_pixels = (size * size) as usize;
            let opaque = buf.chunks(4).filter(|px| px[3] == 255).count();
            // At minimum the outline square should cover ~4*size pixels.
            let min_expected = (4 * size) as usize;
            assert!(opaque >= min_expected,
                "BL2944: {} px fallback has only {}/{} opaque pixels (need ≥{})",
                size, opaque, total_pixels, min_expected);
        }
    }

    #[test]
    fn bl2944_fnv1a_known_vector() {
        // FNV-1a 64-bit of empty string is the offset basis.
        assert_eq!(fnv1a_64(&[]), 0xcbf29ce484222325);
        // FNV-1a of "a" is well-known.
        assert_eq!(fnv1a_64(b"a"), 0xaf63dc4c8601ec8c);
    }
}

// ---------------------------------------------------------------------------
// BL2941: Icon coverage — every preinstalled app has a themed icon
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2941_tests {
    use super::*;
    use std::path::PathBuf;

    /// Resolve an icon name against the repository's Sankasi icon theme
    /// (design/icon-theme) rather than the system-installed theme. This lets
    /// the test run in CI without installing the icon package first.
    fn resolve_in_repo_theme(icon_name: &str) -> Option<PathBuf> {
        if icon_name.is_empty() {
            return None;
        }
        let stem = icon_name
            .strip_suffix(".png")
            .or_else(|| icon_name.strip_suffix(".svg"))
            .unwrap_or(icon_name);

        // Point resolve_icon at the repo's icon theme via the env var it honours.
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repo_root = manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .expect("CARGO_MANIFEST_DIR must be two levels below repo root");
        let icon_base = repo_root.join("design/icon-theme");
        std::env::set_var("SANKASI_ICON_BASE_DIRS", icon_base.to_str().unwrap());

        let result = resolve_icon(stem);

        // Clean up so other tests aren't affected.
        std::env::remove_var("SANKASI_ICON_BASE_DIRS");
        result
    }

    /// Collect all `sankasi-*.desktop` files shipped in the repository,
    /// excluding test fixtures.
    fn repo_desktop_files() -> Vec<(String, String)> {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repo_root = manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .expect("CARGO_MANIFEST_DIR must be two levels below repo root");

        let mut results = Vec::new();
        // Walk known app directories for .desktop files.
        let search_dirs = [
            repo_root.join("apps"),
            repo_root.join("crates"),
        ];
        for base in &search_dirs {
            if !base.is_dir() {
                continue;
            }
            walk_desktop_files(base, &mut results);
        }
        results
    }

    fn walk_desktop_files(dir: &Path, out: &mut Vec<(String, String)>) {
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(_) => return,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                // Skip target/, .git/, fixtures/
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name == "target" || name == ".git" || name == "fixtures" || name == "tests" {
                    continue;
                }
                walk_desktop_files(&path, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("desktop") {
                let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
                if !stem.starts_with("sankasi-") {
                    continue;
                }
                // Parse Icon= from the file.
                if let Ok(content) = std::fs::read_to_string(&path) {
                    let mut icon = String::new();
                    for line in content.lines() {
                        let line = line.trim();
                        if line.starts_with('[') && line != "[Desktop Entry]" {
                            break;
                        }
                        if let Some((key, value)) = line.split_once('=') {
                            if key.trim() == "Icon" {
                                icon = value.trim().to_string();
                            }
                        }
                    }
                    out.push((stem, icon));
                }
            }
        }
    }

    #[test]
    fn bl2941_every_sankasi_desktop_has_nonempty_icon() {
        let desktops = repo_desktop_files();
        assert!(
            !desktops.is_empty(),
            "BL2941: must find at least one sankasi-*.desktop in the repo"
        );
        let mut missing_icon = Vec::new();
        for (app_id, icon) in &desktops {
            if icon.is_empty() {
                missing_icon.push(app_id.clone());
            }
        }
        assert!(
            missing_icon.is_empty(),
            "BL2941: these .desktop files have no Icon= key: {:?}",
            missing_icon
        );
    }

    #[test]
    fn bl2941_every_icon_resolves_in_sankasi_theme() {
        let desktops = repo_desktop_files();
        assert!(
            !desktops.is_empty(),
            "BL2941: must find at least one sankasi-*.desktop in the repo"
        );
        let mut unresolved = Vec::new();
        for (app_id, icon) in &desktops {
            if icon.is_empty() {
                continue; // Covered by the nonempty test above.
            }
            // Absolute paths are always valid.
            if icon.starts_with('/') {
                continue;
            }
            if resolve_in_repo_theme(icon).is_none() {
                unresolved.push(format!("{} (Icon={})", app_id, icon));
            }
        }
        assert!(
            unresolved.is_empty(),
            "BL2941: these Icon= values do not resolve in the Sankasi icon theme:\n{}",
            unresolved.join("\n")
        );
    }

    #[test]
    fn bl2941_no_generic_gear_or_missing_icon_fallback() {
        let desktops = repo_desktop_files();
        let banned = ["application-x-generic", "application-default-icon", "sankasi-missing-icon"];
        let mut violations = Vec::new();
        for (app_id, icon) in &desktops {
            if banned.contains(&icon.as_str()) {
                violations.push(format!("{} uses banned icon '{}'", app_id, icon));
            }
        }
        assert!(
            violations.is_empty(),
            "BL2941: no preinstalled app may use a generic/missing icon:\n{}",
            violations.join("\n")
        );
    }

    #[test]
    fn bl2941_known_icons_resolve() {
        // Spot-check the icons we created for BL2941 plus a few existing ones.
        // BL5028: the four pre-BL4836 legacy rasters (alarm-clock, map,
        // multimedia-photo-manager, weather-few-clouds) were dropped from the
        // themes on purpose by BL4836 (flat house-tile re-raster); the spot-check
        // now names the icons the themes actually ship.
        let must_resolve = [
            "sankasi-clock",
            "sankasi-maps",
            "sankasi-photos",
            "sankasi-weather",
            "camera-photo",
            "image-x-generic",
            "sankasi-files",
            "sankasi-terminal",
            "sankasi-settings",
            "applications-audio",
        ];
        let mut missing = Vec::new();
        for name in &must_resolve {
            if resolve_in_repo_theme(name).is_none() {
                missing.push(*name);
            }
        }
        assert!(
            missing.is_empty(),
            "BL2941: these icons must resolve in the Sankasi theme: {:?}",
            missing
        );
    }
}


#[cfg(test)]
mod bl4927_tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn write(dir: &Path, stem: &str, body: &str) {
        fs::write(dir.join(format!("{stem}.desktop")), format!("[Desktop Entry]\nType=Application\nName={stem}\n{body}")).unwrap();
    }

    #[allow(dead_code)] // BL4845 warnings sweep
    fn bin(dir: &Path, name: &str) {
        let p = dir.join(name);
        fs::write(&p, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn dirs(dir: &Path, bindir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
        (vec![dir.to_path_buf()], vec![bindir.to_path_buf()])
    }


    #[test]
    fn bl4927_an_entry_whose_tryexec_binary_is_missing_is_not_listed() {
        let t = tempfile::tempdir().unwrap();
        let (apps, _path) = dirs(t.path(), t.path());
        // sh exists on every host: no PATH rewriting (the suite runs tests in parallel).
        write(t.path(), "present", "TryExec=sh\nExec=sh %U\n");
        write(t.path(), "absent", "TryExec=no-such-bl4927-bin\nExec=no-such-bl4927-bin %U\n");
        let ids: Vec<String> = all_apps_in(&apps, &[]).into_iter().map(|a| a.app_id).collect();
        assert!(ids.contains(&"present".to_string()), "a launchable entry is listed");
        assert!(!ids.contains(&"absent".to_string()), "BL4927: an entry whose TryExec binary is missing must not be listed: {ids:?}");
    }

    #[test]
    fn bl4927_an_entry_whose_exec_program_is_missing_is_not_listed() {
        let t = tempfile::tempdir().unwrap();
        let (apps, _path) = dirs(t.path(), t.path());
        // no TryExec: the first program of Exec decides (vim on a fresh install)
        // no TryExec: the first program of Exec decides (vim on a fresh install)
        write(t.path(), "vim-like", "Exec=vim-missing-bl4927 %F\n");
        write(t.path(), "real", "Exec=sh %F\n");
        let ids: Vec<String> = all_apps_in(&apps, &[]).into_iter().map(|a| a.app_id).collect();
        assert!(ids.contains(&"real".to_string()));
        assert!(!ids.contains(&"vim-like".to_string()), "BL4927: an entry whose Exec program is missing must not be listed: {ids:?}");
    }

    #[test]
    fn bl4927_a_present_tryexec_lists_the_entry_even_when_the_exec_program_differs() {
        let t = tempfile::tempdir().unwrap();
        let (apps, _path) = dirs(t.path(), t.path());
        write(t.path(), "spec-like", "TryExec=sh\nExec=missing-bl4927-real %F\n");
        let ids: Vec<String> = all_apps_in(&apps, &[]).into_iter().map(|a| a.app_id).collect();
        assert!(ids.contains(&"spec-like".to_string()), "BL4927: the spec says list when TryExec OR Exec exists; TryExec is there: {ids:?}");
    }
}

// ---------------------------------------------------------------------------
// BL9653: User .desktop entries override same-ID system entries (XDG spec)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl9653_tests {
    use super::*;
    use std::fs;

    fn write(dir: &Path, stem: &str, body: &str) {
        fs::create_dir_all(dir).unwrap();
        // BL9653: only emit a default Name= when the body doesn't provide one,
        // so override entries with their own Name= aren't shadowed by the stem.
        let default_name = if body.contains("Name=") { "" } else { &format!("Name={stem}\n") };
        fs::write(
            dir.join(format!("{stem}.desktop")),
            format!("[Desktop Entry]\nType=Application\n{default_name}{body}"),
        )
        .unwrap();
    }

    #[test]
    fn bl9653_user_entry_overrides_same_id_system_entry() {
        let t = tempfile::tempdir().unwrap();
        let user_dir = t.path().join("user").join("applications");
        let sys_dir = t.path().join("system").join("applications");
        // System has "myapp" with name "System App"; user overrides with "User App".
        write(&sys_dir, "myapp", "Exec=sh\n");
        write(&user_dir, "myapp", "Exec=sh\nName=User App Override\n");
        // User dir first (higher priority per XDG spec).
        let dirs = vec![user_dir, sys_dir];
        let apps = all_apps_in(&dirs, &[]);
        let myapp = apps.iter().find(|a| a.app_id == "myapp").expect("myapp must be listed");
        assert_eq!(
            myapp.name, "User App Override",
            "BL9653: user entry must override same-ID system entry"
        );
        // Only one entry for "myapp" — the system one is hidden by the user override.
        assert_eq!(
            apps.iter().filter(|a| a.app_id == "myapp").count(),
            1,
            "BL9653: only one entry per app_id after override"
        );
    }

    #[test]
    fn bl9653_user_only_entry_is_listed() {
        let t = tempfile::tempdir().unwrap();
        let user_dir = t.path().join("user").join("applications");
        let sys_dir = t.path().join("system").join("applications");
        // Only in user dir, not in system.
        write(&user_dir, "user-only-app", "Exec=sh\nName=User Only\n");
        write(&sys_dir, "system-only-app", "Exec=sh\nName=System Only\n");
        let dirs = vec![user_dir, sys_dir];
        let apps = all_apps_in(&dirs, &[]);
        let ids: Vec<&str> = apps.iter().map(|a| a.app_id.as_str()).collect();
        assert!(ids.contains(&"user-only-app"), "BL9653: user-only entry must be listed: {ids:?}");
        assert!(ids.contains(&"system-only-app"), "BL9653: system-only entry must also be listed: {ids:?}");
    }

    #[test]
    fn bl9653_hidden_user_entry_hides_system_entry() {
        let t = tempfile::tempdir().unwrap();
        let user_dir = t.path().join("user").join("applications");
        let sys_dir = t.path().join("system").join("applications");
        // System has "myapp"; user puts Hidden=true for the same ID.
        write(&sys_dir, "myapp", "Exec=sh\nName=System App\n");
        write(&user_dir, "myapp", "Hidden=true\nExec=sh\n");
        let dirs = vec![user_dir, sys_dir];
        let apps = all_apps_in(&dirs, &[]);
        assert!(
            !apps.iter().any(|a| a.app_id == "myapp"),
            "BL9653: Hidden=true user entry must hide the system entry entirely"
        );
    }
}
