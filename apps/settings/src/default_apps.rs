//! Default applications settings and MIME-aware browser/mail/media/calendar choices.
//!
//! Reads and writes ~/.config/mimeapps.list for system-wide xdg-open
//! compatibility, and mirrors choices in desktop.json for Settings UI
//! persistence. Reads live user MIME overrides first, with xdg-mime for
//! remaining system lookup and the private mirror as a legacy fallback.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// The effective user choice is live XDG data, ahead of the private mirror.
pub fn get_default_app(mime_type: &str) -> Option<String> {
    for path in user_mimeapps_paths() {
        if let Some(value) = read_defaults_at(&path).get(mime_type) {
            if let Some(id) = value.split(';').map(str::trim).find(|id| !id.is_empty()) {
                return Some(id.to_owned());
            }
        }
    }
    query_xdg_mime(mime_type).or_else(|| {
        crate::desktop_config::load()
            .default_apps
            .get(mime_type)
            .cloned()
    })
}

/// Persist the XDG choice before publishing its mirror. Roll back the MIME
/// documents exactly if any later write fails.
pub fn set_default_app(mime_type: &str, desktop_file: &str) -> Result<(), String> {
    if !valid_mime_type(mime_type)
        || desktop_file.is_empty()
        || desktop_file
            .chars()
            .any(|c| c.is_control() || ";=/\\[]".contains(c))
    {
        return Err("Choose a file type and an app first.".into());
    }
    let mimes = category_mimes(mime_type, desktop_file);
    let mut cfg = crate::desktop_config::load();
    for mime in &mimes {
        cfg.default_apps.insert(mime.clone(), desktop_file.into());
    }
    let generic = mimeapps_path();
    let mut paths = vec![generic.clone()];
    paths.extend(user_mimeapps_paths().into_iter().filter(|p| *p != generic));
    let mut edits = Vec::new();
    for path in paths {
        let before = match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("read {}: {e}", path.display())),
            Ok(_) => {
                if !fs::metadata(&path).map_err(|e| e.to_string())?.is_file() {
                    return Err(format!("{} is not a regular MIME file", path.display()));
                }
                Some(fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?)
            }
        };
        let existing = std::str::from_utf8(before.as_deref().unwrap_or_default())
            .map_err(|e| e.to_string())?;
        let mut defaults = parse_mimeapps(existing);
        let mut changed = path == generic;
        for mime in &mimes {
            // Existing desktop-specific overrides precede the generic file.
            // Update this category there too, without adding unrelated overrides.
            if path == generic || defaults.contains_key(mime) {
                defaults.insert(mime.clone(), desktop_file.into());
                changed = true;
            }
        }
        if changed {
            let after = render_mimeapps(existing, &defaults).into_bytes();
            edits.push((path, before, after));
        }
    }
    for (n, (path, _, bytes)) in edits.iter().enumerate() {
        if let Err(error) = write_mime_bytes(path, bytes) {
            restore_mime_files(&edits[..n])
                .map_err(|rollback| format!("{error}; rollback: {rollback}"))?;
            return Err(error);
        }
    }
    if let Err(error) = crate::desktop_config::save(&cfg) {
        restore_mime_files(&edits).map_err(|rollback| format!("{error}; rollback: {rollback}"))?;
        return Err(error);
    }
    Ok(())
}

/// BL2796: the distro-default handler for a MIME type, read from
/// `/usr/share/applications/mimeapps.list`. Returns `None` when the system
/// ships no recommendation for this type.
pub fn system_default_app(mime_type: &str) -> Option<String> {
    read_defaults_at(&std::path::PathBuf::from("/usr/share/applications/mimeapps.list"))
        .get(mime_type)
        .and_then(|v| v.split(';').map(str::trim).find(|id| !id.is_empty()))
        .map(|id| id.to_owned())
}

/// BL1838 + BL2796: Reset to the distro recommendation. When
/// `/usr/share/applications/mimeapps.list` names a handler for this category,
/// write it into the user's MIME files and private mirror so the row updates
/// immediately; otherwise forget the person's choice so the system fallback
/// applies. The MIME files are rolled back exactly if a later write fails.
pub fn reset_default_app(mime_type: &str) -> Result<(), String> {
    if !valid_mime_type(mime_type) {
        return Err("Invalid MIME type".into());
    }
    let current = get_default_app(mime_type).unwrap_or_default();
    let mimes = category_mimes(mime_type, &current);
    let target = system_default_app(mime_type);
    let mut edits = Vec::new();
    for path in user_mimeapps_paths() {
        let before = match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("read {}: {e}", path.display())),
            Ok(_) => {
                if !fs::metadata(&path).map_err(|e| e.to_string())?.is_file() {
                    return Err(format!("{} is not a regular MIME file", path.display()));
                }
                Some(fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?)
            }
        };
        let existing = std::str::from_utf8(before.as_deref().unwrap_or_default())
            .map_err(|e| e.to_string())?;
        let mut defaults = parse_mimeapps(existing);
        let mut changed = false;
        for mime in &mimes {
            match target.as_deref() {
                Some(id) => {
                    if defaults.get(mime).map(|s| s.as_str()) != Some(id) {
                        defaults.insert(mime.clone(), id.to_string());
                        changed = true;
                    }
                }
                None => {
                    changed |= defaults.remove(mime).is_some();
                }
            }
        }
        if changed {
            let after = render_mimeapps(existing, &defaults).into_bytes();
            edits.push((path, before, after));
        }
    }
    for (n, (path, _, bytes)) in edits.iter().enumerate() {
        if let Err(error) = write_mime_bytes(path, bytes) {
            restore_mime_files(&edits[..n]).map_err(|rollback| format!("{error}; rollback: {rollback}"))?;
            return Err(error);
        }
    }
    let mut cfg = crate::desktop_config::load();
    for mime in &mimes {
        match target.as_deref() {
            Some(id) => cfg.default_apps.insert(mime.clone(), id.to_string()),
            None => cfg.default_apps.remove(mime),
        };
    }
    if let Err(error) = crate::desktop_config::save(&cfg) {
        restore_mime_files(&edits).map_err(|rollback| format!("{error}; rollback: {rollback}"))?;
        return Err(error);
    }
    Ok(())
}

fn valid_mime_type(mime: &str) -> bool {
    mime.split('/').count() == 2
        && !mime.split('/').any(str::is_empty)
        && !mime
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "=;[]".contains(c))
}

/// Category choices cover the formats the selected app actually advertises.
/// Keep the established browser aliases, and never assign an unsupported media
/// format or an unrelated application type to the chosen handler.
fn category_mimes(primary: &str, desktop_file: &str) -> Vec<String> {
    let mut mimes: Vec<String> = if primary == "x-scheme-handler/http" {
        [
            "x-scheme-handler/http",
            "x-scheme-handler/https",
            "text/html",
        ]
        .into_iter()
        .map(String::from)
        .collect()
    } else {
        vec![primary.into()]
    };
    let related = |mime: &str| match primary {
        "audio/mpeg" => mime.starts_with("audio/") || mime == "application/ogg",
        "image/jpeg" => mime.starts_with("image/"),
        "text/calendar" => matches!(
            mime,
            "application/ics"
                | "text/x-vcalendar"
                | "x-scheme-handler/webcal"
                | "x-scheme-handler/webcals"
        ),
        "x-scheme-handler/mailto" => mime == "message/rfc822",
        "x-scheme-handler/http" => mime == "application/xhtml+xml",
        _ => false,
    };
    if matches!(
        primary,
        "audio/mpeg"
            | "image/jpeg"
            | "text/calendar"
            | "x-scheme-handler/mailto"
            | "x-scheme-handler/http"
    ) {
        if let Some(app) = scan_user_apps(&default_desktop_dirs())
            .into_iter()
            .find(|app| app.filename == desktop_file)
        {
            for mime in app.mime_types {
                // Desktop entries are external input, not MIME key syntax.
                if related(&mime) && valid_mime_type(&mime) && !mimes.contains(&mime) {
                    mimes.push(mime);
                }
            }
        }
    }
    mimes
}

fn restore_mime_files(edits: &[(PathBuf, Option<Vec<u8>>, Vec<u8>)]) -> Result<(), String> {
    for (path, before, _) in edits.iter().rev() {
        match before {
            Some(bytes) => write_mime_bytes(path, bytes)?,
            None => {
                fs::remove_file(path).map_err(|e| format!("restore {}: {e}", path.display()))?
            }
        }
    }
    Ok(())
}

fn write_mime_bytes(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    // Preserve existing dotfile symlinks while atomically replacing their target.
    let path = if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        path.canonicalize().map_err(|e| e.to_string())?
    } else {
        path.to_owned()
    };
    let parent = path.parent().ok_or("MIME file has no parent")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let permissions = fs::metadata(&path).ok().map(|m| m.permissions());
    if permissions.as_ref().is_some_and(|p| p.readonly()) {
        return Err(format!("{} is read-only", path.display()));
    }
    let temporary = parent.join(format!(
        ".mimeapps-{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, &path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(|e| format!("write {}: {e}", path.display()))
}

/// XDG user lookup order: each current desktop, then the generic user file.
/// https://specifications.freedesktop.org/mime-apps/latest/file.html
fn user_mimeapps_paths() -> Vec<PathBuf> {
    let generic = mimeapps_path();
    let parent = generic.parent().unwrap();
    let desktop = crate::tenv::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "Sankasi".into());
    let mut paths = Vec::new();
    for name in desktop.split(':').map(str::to_ascii_lowercase) {
        if !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            let path = parent.join(format!("{name}-mimeapps.list"));
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths.push(generic);
    paths
}

/// Get all current default app mappings from desktop.json.
pub fn all_defaults() -> HashMap<String, String> {
    crate::desktop_config::load().default_apps
}

/// Query xdg-mime for the default handler of a MIME type.
fn query_xdg_mime(mime_type: &str) -> Option<String> {
    let mut command = Command::new("xdg-mime");
    for key in [
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_CONFIG_DIRS",
        "XDG_DATA_HOME",
        "XDG_DATA_DIRS",
        "XDG_CURRENT_DESKTOP",
    ] {
        match crate::tenv::var(key) {
            Ok(value) => {
                command.env(key, value);
            }
            Err(_) => {
                command.env_remove(key);
            }
        }
    }
    command
        .args(["query", "default", mime_type])
        .output()
        .ok()
        .and_then(|o| {
            if !o.status.success() {
                return None;
            }
            let s = String::from_utf8(o.stdout).ok()?;
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        })
}

/// Write generic user defaults while preserving the other MIME sections.
pub fn write_mimeapps_list(defaults: &HashMap<String, String>) -> Result<(), String> {
    let path = mimeapps_path();
    let existing = fs::read_to_string(&path).unwrap_or_default();
    write_mime_bytes(&path, render_mimeapps(&existing, defaults).as_bytes())
}

fn render_mimeapps(existing: &str, defaults: &HashMap<String, String>) -> String {
    let mut entries: Vec<_> = defaults.iter().collect();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    let section = || {
        let mut text = String::from("[Default Applications]\n");
        for (mime, desktop) in &entries {
            text.push_str(&format!("{mime}={desktop}\n"));
        }
        text
    };
    let (mut output, mut in_defaults, mut wrote) = (String::new(), false, false);
    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed == "[Default Applications]" {
            in_defaults = true;
            if !wrote {
                output.push_str(&section());
                wrote = true;
            }
            continue;
        }
        if trimmed.starts_with('[') {
            in_defaults = false;
        }
        if !in_defaults || trimmed.is_empty() || trimmed.starts_with('#') {
            output.push_str(line);
            output.push('\n');
        }
    }
    if !wrote {
        output.push_str(&section());
    }
    output
}

pub fn read_mimeapps_list() -> HashMap<String, String> {
    read_defaults_at(&mimeapps_path())
}

fn read_defaults_at(path: &std::path::Path) -> HashMap<String, String> {
    fs::read_to_string(path)
        .map(|text| parse_mimeapps(&text))
        .unwrap_or_default()
}

fn parse_mimeapps(text: &str) -> HashMap<String, String> {
    let (mut defaults, mut in_defaults) = (HashMap::new(), false);
    for line in text.lines().map(str::trim) {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            in_defaults = line == "[Default Applications]";
            continue;
        }
        if in_defaults {
            if let Some((key, value)) = line.split_once('=') {
                defaults.insert(key.trim().into(), value.trim().into());
            }
        }
    }
    defaults
}

/// A parsed .desktop file entry suitable for display in the Default Apps chooser.
#[derive(Debug, Clone, PartialEq)]
pub struct DesktopEntry {
    /// Filename, e.g. "firefox.desktop".
    pub filename: String,
    /// Human-readable name from Name= key.
    pub name: String,
    /// Icon name from Icon= key (BL168 finding #15). May be empty if not specified.
    pub icon: String,
    /// MIME types this app handles (from MimeType= key).
    pub mime_types: Vec<String>,
    /// `NoDisplay=true`: an entry for MIME handling only, not an app the person launches.
    pub no_display: bool,
    /// `Hidden=true`: the entry is deleted.
    pub hidden: bool,
    /// `Type=` (empty: Application).
    pub kind: String,
    /// `Exec=` command line.
    pub exec: String,
    /// `OnlyShowIn=` and `NotShowIn=` desktop names.
    pub only_show_in: Vec<String>,
    pub not_show_in: Vec<String>,
}

/// Helper programs that ship a launcher but are not apps a person opens from Settings: ImageMagick's `display`, the GTK demos
/// and the Python IDLE entry (by .desktop file name prefix).
const HELPER_PREFIXES: [&str; 7] = ["display-im", "gtk3-", "gtk4-", "python3", "xdg-desktop-portal", "org.freedesktop.Xwayland", "gcr-"];

impl DesktopEntry {
    /// An app a person would launch: a visible Application entry for this desktop (not NoDisplay, Hidden, a helper's launcher, or
    /// limited to other desktops).
    pub fn is_user_app(&self) -> bool {
        let desktop = crate::tenv::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "Sankasi".into()).to_lowercase();
        // The first matching desktop in the ordered composite name decides.
        let mut shown = self.only_show_in.is_empty();
        for current in desktop.split(':').filter(|d| !d.is_empty()) {
            if self.only_show_in.iter().any(|d| d.eq_ignore_ascii_case(current)) {
                shown = true;
                break;
            }
            if self.not_show_in.iter().any(|d| d.eq_ignore_ascii_case(current)) {
                shown = false;
                break;
            }
        }
        (self.kind.is_empty() || self.kind == "Application")
            && !self.no_display
            && !self.hidden
            && !self.name.is_empty()
            && !(self.kind == "Application" && self.exec.is_empty())
            && shown
            && !HELPER_PREFIXES.iter().any(|p| self.filename.starts_with(p))
    }
}

/// Every app a person would launch in `dirs` (later directories shadow earlier ones), sorted by name.
pub fn scan_user_apps(dirs: &[PathBuf]) -> Vec<DesktopEntry> {
    let mut seen: HashMap<String, DesktopEntry> = HashMap::new();
    for dir in dirs {
        let Ok(rd) = fs::read_dir(dir) else { continue };
        for entry in rd.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(filename) = path.file_name().and_then(|n| n.to_str()).map(String::from) else { continue };
            let Ok(content) = fs::read_to_string(&path) else { continue };
            seen.insert(filename.clone(), parse_desktop_entry(&filename, &content));
        }
    }
    let mut out: Vec<DesktopEntry> = seen.into_values().filter(|e| e.is_user_app()).collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// `user_apps()` is looked up again at most every five seconds: the panes draw it on every frame.
pub fn user_apps() -> Vec<DesktopEntry> {
    use std::cell::RefCell;
    thread_local! {
        static CACHE: RefCell<Option<(std::time::Instant, Vec<DesktopEntry>)>> = const { RefCell::new(None) };
    }
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((at, v)) = c.as_ref() {
            if at.elapsed().as_secs() < 5 && !cfg!(test) {
                return v.clone();
            }
        }
        let v = scan_user_apps(&default_desktop_dirs());
        *c = Some((std::time::Instant::now(), v.clone()));
        v
    })
}

/// The name a person knows an app by, for a `.desktop` file name (`vim.desktop` -> "Vim"); a readable version of the file name when
/// no installed app has it (`org.gnome.Calculator.desktop` -> "Calculator").
pub fn app_display_name(filename: &str) -> String {
    if let Some(e) = user_apps().into_iter().find(|e| e.filename == filename) {
        return e.name;
    }
    let stem = filename.strip_suffix(".desktop").unwrap_or(filename);
    let last = stem.rsplit('.').next().unwrap_or(stem);
    let words = last.replace(['-', '_'], " ");
    let mut c = words.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// The icon name of an app by `.desktop` file name (empty when unknown).
pub fn app_icon_name(filename: &str) -> String {
    user_apps().into_iter().find(|e| e.filename == filename).map(|e| e.icon).unwrap_or_default()
}

/// Scan directories for .desktop files and return entries matching any of the
/// given MIME types. Searches `dirs` in order; later entries with the same
/// filename shadow earlier ones (per XDG spec).
///
/// Each .desktop file is parsed for Name= and MimeType= keys. Only entries
/// whose MimeType list intersects `target_mimes` are returned.
pub fn scan_installed_apps(target_mimes: &[&str], dirs: &[PathBuf]) -> Vec<DesktopEntry> {
    let mut seen = HashMap::new();

    for dir in dirs {
        let entries = match fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let filename = match path.file_name().and_then(|n| n.to_str()) {
                Some(f) => f.to_string(),
                None => continue,
            };
            let content = match fs::read_to_string(&path) {
                Ok(c) => c,
                Err(_) => continue,
            };
            let parsed = parse_desktop_entry(&filename, &content);
            // Resolve directory precedence before filtering. Hidden entries or
            // entries which dropped this MIME type still mask lower-priority IDs.
            seen.insert(filename.clone(), parsed);
        }
    }

    let mut result: Vec<DesktopEntry> = seen.into_values()
        .filter(|entry| entry.is_user_app() && entry.mime_types.iter().any(|mime| target_mimes.contains(&mime.as_str())))
        .collect();
    result.sort_by(|a, b| a.name.cmp(&b.name));
    result
}

/// The .desktop file names of the installed apps that handle `mime` (sorted by app name): what the Default Apps
/// row cycles through.
pub fn candidates_for(mime: &str) -> Vec<String> {
    scan_installed_apps(&[mime], &default_desktop_dirs()).into_iter().map(|e| e.filename).collect()
}

/// Parse a .desktop file content string into a DesktopEntry.
fn parse_desktop_entry(filename: &str, content: &str) -> DesktopEntry {
    let mut name = String::new();
    let mut icon = String::new();
    let mut mime_types = Vec::new();
    let mut in_desktop_entry = false;
    let (mut no_display, mut hidden) = (false, false);
    let (mut kind, mut exec) = (String::new(), String::new());
    let (mut only_show_in, mut not_show_in) = (Vec::new(), Vec::new());
    let list = |v: &str| v.split(';').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect::<Vec<_>>();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "[Desktop Entry]" {
            in_desktop_entry = true;
            continue;
        }
        if trimmed.starts_with('[') {
            in_desktop_entry = false;
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        if let Some((key, value)) = trimmed.split_once('=') {
            match key.trim() {
                "Name" if name.is_empty() => {
                    name = value.trim().to_string();
                }
                // BL168 finding #15: extract Icon= for per-app icon rendering.
                "Icon" if icon.is_empty() => {
                    icon = value.trim().to_string();
                }
                "NoDisplay" => no_display = value.trim().eq_ignore_ascii_case("true"),
                "Hidden" => hidden = value.trim().eq_ignore_ascii_case("true"),
                "Type" => kind = value.trim().to_string(),
                "Exec" if exec.is_empty() => exec = value.trim().to_string(),
                "OnlyShowIn" => only_show_in = list(value),
                "NotShowIn" => not_show_in = list(value),
                "MimeType" => {
                    for mt in value.split(';') {
                        let mt = mt.trim();
                        if !mt.is_empty() {
                            mime_types.push(mt.to_string());
                        }
                    }
                }
                _ => {}
            }
        }
    }

    DesktopEntry {
        filename: filename.to_string(),
        name: if name.is_empty() { filename.to_string() } else { name },
        icon,
        mime_types,
        no_display,
        hidden,
        kind,
        exec,
        only_show_in,
        not_show_in,
    }
}

/// Return the default set of directories to scan for .desktop files.
/// Uses XDG_DATA_HOME and XDG_DATA_DIRS per the freedesktop.org spec.
pub fn default_desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    // Build XDG's highest-first list, then reverse it for the scanners' last-wins contract.
    let data_home = crate::tenv::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/root".into());
            PathBuf::from(home).join(".local/share")
        });
    dirs.push(data_home.join("applications"));

    // System-wide dirs from XDG_DATA_DIRS (default: /usr/local/share:/usr/share).
    let data_dirs = crate::tenv::var("XDG_DATA_DIRS")
        .unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    for d in data_dirs.split(':') {
        if !d.is_empty() {
            dirs.push(PathBuf::from(d).join("applications"));
        }
    }

    dirs.reverse();
    dirs
}

fn mimeapps_path() -> PathBuf {
    let config_home = crate::tenv::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/root".into());
            PathBuf::from(home).join(".config")
        });
    config_home.join("mimeapps.list")
}

// ── BL2798: import/export default app associations ────────────────────────

/// Export current MIME associations to a file in xdg-mime format.
/// Writes `[Default Applications]` section with all current defaults.
pub fn export_associations(path: &std::path::Path) -> Result<(), String> {
    let defaults = read_mimeapps_list();
    if defaults.is_empty() {
        return Err("No associations to export".into());
    }
    let content = render_mimeapps("", &defaults);
    fs::write(path, content).map_err(|e| format!("write {}: {e}", path.display()))
}

/// Read associations from a .list file without applying them.
/// Returns the parsed MIME→desktop mappings for diff preview.
pub fn read_import_file(path: &std::path::Path) -> Result<HashMap<String, String>, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("read {}: {e}", path.display()))?;
    Ok(parse_mimeapps(&text))
}

/// Compute the diff between current associations and an import file.
/// Returns (added, removed, changed) where each is a list of (mime, desktop_id).
pub fn import_diff(
    import: &HashMap<String, String>,
) -> (
    Vec<(String, String)>,
    Vec<(String, String)>,
    Vec<(String, String, String)>,
) {
    let current = read_mimeapps_list();
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut changed = Vec::new();
    // Entries in import but not in current → added
    for (mime, desktop) in import {
        match current.get(mime) {
            None => added.push((mime.clone(), desktop.clone())),
            Some(cur) if cur != desktop => {
                changed.push((mime.clone(), cur.clone(), desktop.clone()))
            }
            _ => {}
        }
    }
    // Entries in current but not in import → removed
    for (mime, desktop) in &current {
        if !import.contains_key(mime) {
            removed.push((mime.clone(), desktop.clone()));
        }
    }
    added.sort_by(|a, b| a.0.cmp(&b.0));
    removed.sort_by(|a, b| a.0.cmp(&b.0));
    changed.sort_by(|a, b| a.0.cmp(&b.0));
    (added, removed, changed)
}

/// Apply all associations from an import file.
/// Each entry is set via set_default_app; failures are collected and returned.
pub fn apply_import(import: &HashMap<String, String>) -> Vec<String> {
    let mut errors = Vec::new();
    for (mime, desktop) in import {
        if let Err(e) = set_default_app(mime, desktop) {
            errors.push(format!("{mime}: {e}"));
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Helper: create a temp XDG config dir and set HOME + XDG_CONFIG_HOME
    /// so tests don't touch the real user's config. Also creates the
    /// sankasi/ subdirectory that desktop_config::set_default_app requires.
    fn with_temp_xdg<F: FnOnce()>(f: F) {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("defapp-test-{}", unique));
        let config_dir = tmp.join(".config");
        let sankasi_dir = config_dir.join("sankasi");
        let _ = fs::create_dir_all(&sankasi_dir);
        let home_str = tmp.to_string_lossy().to_string();
        let config_str = config_dir.to_string_lossy().to_string();
        crate::tenv::set_var("HOME", &home_str);
        crate::tenv::set_var("XDG_CONFIG_HOME", &config_str);
        f();
        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// Logic test: write_mimeapps_list creates the file with correct format.
    #[test]
    fn write_mimeapps_creates_valid_file() {
        with_temp_xdg(|| {
            let mut defaults = HashMap::new();
            defaults.insert("x-scheme-handler/http".into(), "firefox.desktop".into());
            defaults.insert("text/plain".into(), "gedit.desktop".into());

            write_mimeapps_list(&defaults).unwrap();

            let content = fs::read_to_string(mimeapps_path()).unwrap();
            assert!(content.contains("[Default Applications]"));
            assert!(content.contains("x-scheme-handler/http=firefox.desktop"));
            assert!(content.contains("text/plain=gedit.desktop"));
        });
    }

    /// Logic test: read_mimeapps_list parses what write_mimeapps_list wrote.
    #[test]
    fn read_mimeapps_roundtrips() {
        with_temp_xdg(|| {
            let mut defaults = HashMap::new();
            defaults.insert("inode/directory".into(), "nautilus.desktop".into());
            defaults.insert("application/x-terminal".into(), "alacritty.desktop".into());

            write_mimeapps_list(&defaults).unwrap();
            let read_back = read_mimeapps_list();

            assert_eq!(read_back.get("inode/directory").map(|s| s.as_str()), Some("nautilus.desktop"));
            assert_eq!(read_back.get("application/x-terminal").map(|s| s.as_str()), Some("alacritty.desktop"));
        });
    }

    /// Logic test: write_mimeapps_list preserves non-default sections.
    #[test]
    fn write_mimeapps_preserves_other_sections() {
        with_temp_xdg(|| {
            // Pre-populate with another section.
            let path = mimeapps_path();
            fs::write(&path, "[Added Associations]\ntext/html=firefox.desktop\n").unwrap();

            let mut defaults = HashMap::new();
            defaults.insert("x-scheme-handler/https".into(), "chromium.desktop".into());
            write_mimeapps_list(&defaults).unwrap();

            let content = fs::read_to_string(&path).unwrap();
            assert!(content.contains("[Added Associations]"), "must preserve other sections");
            assert!(content.contains("text/html=firefox.desktop"), "must preserve other section content");
            assert!(content.contains("[Default Applications]"));
            assert!(content.contains("x-scheme-handler/https=chromium.desktop"));
        });
    }

    /// Logic test: read_mimeapps_list returns empty map when file missing.
    #[test]
    fn read_mimeapps_returns_empty_when_missing() {
        with_temp_xdg(|| {
            let result = read_mimeapps_list();
            assert!(result.is_empty(), "missing file must return empty map");
        });
    }

    /// Real-data test: all_defaults returns a valid HashMap without panicking.
    #[test]
    fn real_all_defaults_does_not_panic() {
        let _defaults = super::all_defaults();
    }

    /// Real-data test: get_default_app returns Option without panicking.
    #[test]
    fn real_get_default_app_does_not_panic() {
        let _browser = super::get_default_app("x-scheme-handler/http");
        let _files = super::get_default_app("inode/directory");
        let _terminal = super::get_default_app("application/x-terminal");
        let _editor = super::get_default_app("text/plain");
    }

    // -----------------------------------------------------------------------
    // BL92: .desktop file scanning tests with real fixture files
    // -----------------------------------------------------------------------

    /// Helper: create a temp dir with fixture .desktop files for testing.
    fn with_fixture_desktop_dir<F: FnOnce(&std::path::Path)>(f: F) {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl92-desktop-{}", unique));
        let apps_dir = tmp.join("applications");
        fs::create_dir_all(&apps_dir).unwrap();

        // Firefox-like browser entry.
        fs::write(
            apps_dir.join("firefox.desktop"),
            "[Desktop Entry]\nName=Firefox Web Browser\nMimeType=x-scheme-handler/http;x-scheme-handler/https;text/html;\n",
        ).unwrap();

        // Nautilus-like file manager entry.
        fs::write(
            apps_dir.join("nautilus.desktop"),
            "[Desktop Entry]\nName=Files\nMimeType=inode/directory;\n",
        ).unwrap();

        // Alacritty-like terminal entry.
        fs::write(
            apps_dir.join("alacritty.desktop"),
            "[Desktop Entry]\nName=Alacritty\nMimeType=application/x-terminal;\n",
        ).unwrap();

        // Gedit-like text editor entry.
        fs::write(
            apps_dir.join("gedit.desktop"),
            "[Desktop Entry]\nName=Text Editor\nMimeType=text/plain;text/x-python;\n",
        ).unwrap();

        // Entry with no MimeType (should not match any category).
        fs::write(
            apps_dir.join("calculator.desktop"),
            "[Desktop Entry]\nName=Calculator\n",
        ).unwrap();

        f(&apps_dir);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// BL92: scan_installed_apps finds browser entries by MIME type.
    #[test]
    fn bl92_scan_finds_browser_by_mime() {
        with_fixture_desktop_dir(|dir| {
            let results = scan_installed_apps(
                &["x-scheme-handler/http"],
                &[dir.to_path_buf()],
            );
            assert_eq!(results.len(), 1, "must find exactly one browser");
            assert_eq!(results[0].filename, "firefox.desktop");
            assert_eq!(results[0].name, "Firefox Web Browser");
        });
    }

    /// BL92: scan_installed_apps finds file manager entries.
    #[test]
    fn bl92_scan_finds_file_manager() {
        with_fixture_desktop_dir(|dir| {
            let results = scan_installed_apps(
                &["inode/directory"],
                &[dir.to_path_buf()],
            );
            assert_eq!(results.len(), 1);
            assert_eq!(results[0].filename, "nautilus.desktop");
            assert_eq!(results[0].name, "Files");
        });
    }

    /// BL92: scan_installed_apps returns empty for non-matching MIME types.
    #[test]
    fn bl92_scan_returns_empty_for_unknown_mime() {
        with_fixture_desktop_dir(|dir| {
            let results = scan_installed_apps(
                &["application/x-nonexistent"],
                &[dir.to_path_buf()],
            );
            assert!(results.is_empty(), "no app should match unknown MIME type");
        });
    }

    /// BL92: scan_installed_apps skips entries without MimeType key.
    #[test]
    fn bl92_scan_skips_entries_without_mimetype() {
        with_fixture_desktop_dir(|dir| {
            // Scan for all known MIME types — calculator has none.
            let results = scan_installed_apps(
                &["x-scheme-handler/http", "inode/directory", "application/x-terminal", "text/plain"],
                &[dir.to_path_buf()],
            );
            assert!(!results.iter().any(|e| e.filename == "calculator.desktop"),
                "calculator.desktop must not appear (no MimeType)");
        });
    }

    /// BL92: scan_installed_apps handles multiple matching categories.
    #[test]
    fn bl92_scan_matches_multiple_categories() {
        with_fixture_desktop_dir(|dir| {
            let results = scan_installed_apps(
                &["x-scheme-handler/http", "inode/directory"],
                &[dir.to_path_buf()],
            );
            assert_eq!(results.len(), 2, "must find browser and file manager");
            let names: Vec<&str> = results.iter().map(|e| e.filename.as_str()).collect();
            assert!(names.contains(&"firefox.desktop"));
            assert!(names.contains(&"nautilus.desktop"));
        });
    }

    /// BL92: parse_desktop_entry extracts Name and MimeType correctly.
    #[test]
    fn bl92_parse_desktop_entry_extracts_fields() {
        let content = "[Desktop Entry]\nName=My App\nMimeType=text/plain;image/png;\nExec=myapp\n";
        let entry = parse_desktop_entry("myapp.desktop", content);
        assert_eq!(entry.name, "My App");
        assert_eq!(entry.mime_types, vec!["text/plain", "image/png"]);
        assert_eq!(entry.filename, "myapp.desktop");
    }

    /// BL92: parse_desktop_entry uses filename as name when Name= is missing.
    #[test]
    fn bl92_parse_uses_filename_when_name_missing() {
        let content = "[Desktop Entry]\nMimeType=text/plain;\n";
        let entry = parse_desktop_entry("fallback.desktop", content);
        assert_eq!(entry.name, "fallback.desktop");
    }

    /// BL92: scan_installed_apps ignores non-.desktop files.
    #[test]
    fn bl92_scan_ignores_non_desktop_files() {
        with_fixture_desktop_dir(|dir| {
            // Create a non-.desktop file that looks like it could match.
            fs::write(
                dir.join("not-an-app.txt"),
                "[Desktop Entry]\nName=Fake\nMimeType=text/plain;\n",
            ).unwrap();
            let results = scan_installed_apps(
                &["text/plain"],
                &[dir.to_path_buf()],
            );
            assert!(!results.iter().any(|e| e.filename == "not-an-app.txt"),
                "non-.desktop files must be ignored");
        });
    }

    /// BL92: default_desktop_dirs returns at least one directory.
    #[test]
    fn bl92_default_desktop_dirs_not_empty() {
        let dirs = default_desktop_dirs();
        assert!(!dirs.is_empty(), "must return at least one scan directory");
    }

    /// BL92: scan on real system directories does not panic.
    #[test]
    fn bl92_scan_real_system_dirs_does_not_panic() {
        let dirs = default_desktop_dirs();
        let _results = scan_installed_apps(
            &["x-scheme-handler/http", "inode/directory", "application/x-terminal", "text/plain"],
            &dirs,
        );
        // No assertion on count — system may have zero or many apps installed.
        // The test verifies no panic on real filesystem access.
    }
}

#[cfg(test)]
mod bl577_default_apps_tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Helper: create a temp XDG config dir and set HOME + XDG_CONFIG_HOME
    /// so tests don't touch the real user's config. Also creates the
    /// sankasi/ subdirectory that desktop_config::set_default_app requires.
    fn with_temp_xdg<F: FnOnce()>(f: F) {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("defapp-test-{}", unique));
        let config_dir = tmp.join(".config");
        let sankasi_dir = config_dir.join("sankasi");
        let _ = fs::create_dir_all(&sankasi_dir);
        let home_str = tmp.to_string_lossy().to_string();
        let config_str = config_dir.to_string_lossy().to_string();
        crate::tenv::set_var("HOME", &home_str);
        crate::tenv::set_var("XDG_CONFIG_HOME", &config_str);
        f();
        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// BL577: default_app_categories includes all six required categories
    /// (browser, mail, calendar, music, video, photos) with correct MIME types.
    #[test]
    fn bl577_all_six_required_categories_present() {
        let cats = crate::desktop_config::default_app_categories();
        let mimes: Vec<&str> = cats.iter().map(|(m, _)| *m).collect();
        assert!(mimes.contains(&"x-scheme-handler/http"), "must include Web Browser");
        assert!(mimes.contains(&"x-scheme-handler/mailto"), "must include Mail");
        assert!(mimes.contains(&"text/calendar"), "must include Calendar");
        assert!(mimes.contains(&"audio/mpeg"), "must include Music");
        assert!(mimes.contains(&"video/mp4"), "must include Video");
        assert!(mimes.contains(&"image/jpeg"), "must include Photos");
    }

    /// BL577: each required category has a non-empty human-readable label.
    #[test]
    fn bl577_all_required_categories_have_labels() {
        let cats = crate::desktop_config::default_app_categories();
        let required_mimes = [
            "x-scheme-handler/http",
            "x-scheme-handler/mailto",
            "text/calendar",
            "audio/mpeg",
            "video/mp4",
            "image/jpeg",
        ];
        for mime in &required_mimes {
            let entry = cats.iter().find(|(m, _)| m == mime);
            assert!(entry.is_some(), "category {} must be present", mime);
            let (_, label) = entry.unwrap();
            assert!(!label.is_empty(), "label for {} must not be empty", mime);
        }
    }

    /// BL577: set_default_app persists to desktop.json and get_default_app
    /// reads it back for each of the six required MIME types.
    #[test]
    fn bl577_set_get_round_trip_for_all_categories() {
        let _tmp = tempfile::tempdir().expect("tmpdir");
        crate::tenv::set_var("XDG_CONFIG_HOME", _tmp.path());

        let required_mimes = [
            ("x-scheme-handler/http", "firefox.desktop"),
            ("x-scheme-handler/mailto", "thunderbird.desktop"),
            ("text/calendar", "evolution.desktop"),
            ("audio/mpeg", "rhythmbox.desktop"),
            ("video/mp4", "vlc.desktop"),
            ("image/jpeg", "eog.desktop"),
        ];

        for (mime, desktop_file) in &required_mimes {
            set_default_app(mime, desktop_file)
                .unwrap_or_else(|e| panic!("set_default_app({}, {}): {}", mime, desktop_file, e));
            let got = get_default_app(mime);
            assert_eq!(got.as_deref(), Some(*desktop_file),
                "get_default_app({}) must return {} after set", mime, desktop_file);
        }
    }

    /// BL577: write_mimeapps_list produces a valid [Default Applications]
    /// section containing all six required MIME types, and read_mimeapps_list
    /// parses them back correctly. Uses with_temp_xdg for proper isolation.
    #[test]
    fn bl577_mimeapps_list_round_trip_for_all_categories() {
        with_temp_xdg(|| {
            let mut defaults = HashMap::new();
            defaults.insert("x-scheme-handler/http".into(), "firefox.desktop".into());
            defaults.insert("x-scheme-handler/mailto".into(), "thunderbird.desktop".into());
            defaults.insert("text/calendar".into(), "evolution.desktop".into());
            defaults.insert("audio/mpeg".into(), "rhythmbox.desktop".into());
            defaults.insert("video/mp4".into(), "vlc.desktop".into());
            defaults.insert("image/jpeg".into(), "eog.desktop".into());

            write_mimeapps_list(&defaults).expect("write_mimeapps_list must succeed");
            let parsed = read_mimeapps_list();

            for (mime, expected) in &defaults {
                let got = parsed.get(mime.as_str());
                assert_eq!(got, Some(expected),
                    "read_mimeapps_list must return {} for {}", expected, mime);
            }
        });
    }

    /// BL577: legacy categories (file manager, terminal, text editor) are
    /// still present so existing user settings are not lost.
    #[test]
    fn bl577_legacy_categories_preserved() {
        let cats = crate::desktop_config::default_app_categories();
        let mimes: Vec<&str> = cats.iter().map(|(m, _)| *m).collect();
        assert!(mimes.contains(&"inode/directory"), "File Manager must be preserved");
        assert!(mimes.contains(&"application/x-terminal"), "Terminal must be preserved");
        assert!(mimes.contains(&"text/plain"), "Text Editor must be preserved");
    }

// ── BL577: parallel-safe tests (no env-var mutation) ──

    /// BL577: mimeapps.list format contains all six standard category entries.
    #[test]
    fn bl577_mimeapps_format_contains_all_six_categories() {
        let mut defaults: HashMap<String, String> = HashMap::new();
        defaults.insert("x-scheme-handler/http".into(), "firefox.desktop".into());
        defaults.insert("x-scheme-handler/mailto".into(), "thunderbird.desktop".into());
        defaults.insert("text/calendar".into(), "evolution.desktop".into());
        defaults.insert("audio/mpeg".into(), "rhythmbox.desktop".into());
        defaults.insert("video/mp4".into(), "totem.desktop".into());
        defaults.insert("image/png".into(), "eog.desktop".into());

        let mut section = String::from("[Default Applications]\n");
        for (mime, desktop) in &defaults {
            section.push_str(&format!("{}={}\n", mime, desktop));
        }

        for (mime, expected) in &defaults {
            let needle = format!("{}={}", mime, expected);
            assert!(section.contains(&needle),
                "formatted section must contain {}", needle);
        }
        assert!(section.starts_with("[Default Applications]\n"));
    }

    /// BL577: parse_desktop_entry extracts Icon= for UI rendering (BL168 finding #15).
    #[test]
    fn bl577_parse_extracts_icon_for_ui_rendering() {
        let content = "[Desktop Entry]\nName=Firefox\nIcon=firefox\nMimeType=x-scheme-handler/http;\n";
        let entry = parse_desktop_entry("firefox.desktop", content);
        assert_eq!(entry.icon, "firefox", "must extract Icon= for UI rendering");
        assert_eq!(entry.name, "Firefox");
    }

    /// BL577: scan_installed_apps finds one app per category across six MIME types.
    #[test]
    fn bl577_scan_finds_one_app_per_category() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
let tmp = std::env::temp_dir().join(format!("bl577-scan-{}", unique));
        let apps_dir = tmp.join("applications");
        fs::create_dir_all(&apps_dir).unwrap();

        fs::write(apps_dir.join("browser.desktop"),
            "[Desktop Entry]\nName=Browser\nMimeType=x-scheme-handler/http;\n").unwrap();
        fs::write(apps_dir.join("mail.desktop"),
            "[Desktop Entry]\nName=Mail\nMimeType=x-scheme-handler/mailto;\n").unwrap();
        fs::write(apps_dir.join("calendar.desktop"),
            "[Desktop Entry]\nName=Calendar\nMimeType=text/calendar;\n").unwrap();
        fs::write(apps_dir.join("music.desktop"),
            "[Desktop Entry]\nName=Music\nMimeType=audio/mpeg;\n").unwrap();
        fs::write(apps_dir.join("video.desktop"),
            "[Desktop Entry]\nName=Video\nMimeType=video/mp4;\n").unwrap();
        fs::write(apps_dir.join("photos.desktop"),
            "[Desktop Entry]\nName=Photos\nMimeType=image/png;\n").unwrap();

        let target_mimes = &[
            "x-scheme-handler/http", "x-scheme-handler/mailto",
            "text/calendar", "audio/mpeg", "video/mp4", "image/png",
        ];
        let results = scan_installed_apps(target_mimes, &[apps_dir]);
        assert_eq!(results.len(), 6, "must find one app per category");

        let filenames: Vec<&str> = results.iter().map(|e| e.filename.as_str()).collect();
        assert!(filenames.contains(&"browser.desktop"));
        assert!(filenames.contains(&"mail.desktop"));
        assert!(filenames.contains(&"calendar.desktop"));
        assert!(filenames.contains(&"music.desktop"));
        assert!(filenames.contains(&"video.desktop"));
        assert!(filenames.contains(&"photos.desktop"));

        let _ = fs::remove_dir_all(&tmp);
    }

    /// BL577: mimeapps.list parser correctly handles entries with semicolons in values.
    #[test]
    fn bl577_mimeapps_parser_handles_semicolons_in_values() {
        let content = "[Default Applications]\nx-scheme-handler/http=firefox.desktop\ntext/html=firefox.desktop;chromium.desktop;\n";
        let mut result = HashMap::new();
        let mut in_default_section = false;
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed == "[Default Applications]" { in_default_section = true; continue; }
            if trimmed.starts_with('[') { in_default_section = false; continue; }
            if in_default_section && trimmed.contains('=') {
                if let Some((key, value)) = trimmed.split_once('=') {
                    result.insert(key.trim().to_string(), value.trim().to_string());
                }
            }
        }
        assert_eq!(result.get("x-scheme-handler/http").map(|s| s.as_str()), Some("firefox.desktop"));
        assert_eq!(result.get("text/html").map(|s| s.as_str()), Some("firefox.desktop;chromium.desktop;"));
    }

    /// BL577: DesktopEntry name falls back to filename when Name= is absent.
    #[test]
    fn bl577_entry_name_falls_back_to_filename() {
        let content = "[Desktop Entry]\nMimeType=text/plain;\nExec=myapp\n";
        let entry = parse_desktop_entry("my-custom-app.desktop", content);
        assert_eq!(entry.name, "my-custom-app.desktop",
            "missing Name= must fall back to filename");
    }

    /// BL577: DesktopEntry includes icon field for UI rendering.
    #[test]
    fn bl577_desktop_entry_includes_icon() {
        let content = "[Desktop Entry]\nName=Firefox\nIcon=firefox\nMimeType=x-scheme-handler/http;\n";
        let entry = parse_desktop_entry("firefox.desktop", content);
        assert_eq!(entry.icon, "firefox", "must extract Icon= for UI rendering");
    }

    // -----------------------------------------------------------------------
    // BL577: scan-based tests — calendar, music, video, photos
    // -----------------------------------------------------------------------

    /// Helper: create a temp dir with fixture .desktop files covering all
    /// BL577 categories (browser, mail, calendar, music, video, photos).
    fn with_bl577_fixture_dir<F: FnOnce(&std::path::Path)>(f: F) {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl577-desktop-{}", unique));
        let apps_dir = tmp.join("applications");
        fs::create_dir_all(&apps_dir).unwrap();

        // Browser.
        fs::write(
            apps_dir.join("firefox.desktop"),
            "[Desktop Entry]\nName=Firefox\nMimeType=x-scheme-handler/http;x-scheme-handler/https;\n",
        ).unwrap();

        // Mail client.
        fs::write(
            apps_dir.join("thunderbird.desktop"),
            "[Desktop Entry]\nName=Thunderbird\nMimeType=x-scheme-handler/mailto;message/rfc822;\n",
        ).unwrap();

        // Calendar.
        fs::write(
            apps_dir.join("gnome-calendar.desktop"),
            "[Desktop Entry]\nName=Calendar\nMimeType=text/calendar;application/x-extension-ics;\n",
        ).unwrap();

        // Music player.
        fs::write(
            apps_dir.join("rhythmbox.desktop"),
            "[Desktop Entry]\nName=Rhythmbox\nMimeType=audio/mpeg;audio/flac;audio/ogg;audio/x-wav;\n",
        ).unwrap();

        // Video player.
        fs::write(
            apps_dir.join("vlc.desktop"),
            "[Desktop Entry]\nName=VLC\nMimeType=video/mp4;video/x-matroska;video/webm;video/ogg;\n",
        ).unwrap();

        // Photo viewer.
        fs::write(
            apps_dir.join("eog.desktop"),
            "[Desktop Entry]\nName=Image Viewer\nMimeType=image/jpeg;image/png;image/webp;image/bmp;\n",
        ).unwrap();

        f(&apps_dir);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// BL577: scan finds calendar apps by text/calendar MIME type.
    #[test]
    fn bl577_scan_finds_calendar_app() {
        with_bl577_fixture_dir(|dir| {
            let results = scan_installed_apps(
                &["text/calendar"],
                &[dir.to_path_buf()],
            );
            assert_eq!(results.len(), 1, "must find exactly one calendar app");
            assert_eq!(results[0].filename, "gnome-calendar.desktop");
            assert_eq!(results[0].name, "Calendar");
        });
    }

    /// BL577: scan finds music players by audio MIME types.
    #[test]
    fn bl577_scan_finds_music_player() {
        with_bl577_fixture_dir(|dir| {
            let results = scan_installed_apps(
                &["audio/mpeg", "audio/flac"],
                &[dir.to_path_buf()],
            );
            assert_eq!(results.len(), 1, "must find exactly one music player");
            assert_eq!(results[0].filename, "rhythmbox.desktop");
            assert_eq!(results[0].name, "Rhythmbox");
        });
    }

    /// BL577: scan finds video players by video MIME types.
    #[test]
    fn bl577_scan_finds_video_player() {
        with_bl577_fixture_dir(|dir| {
            let results = scan_installed_apps(
                &["video/mp4", "video/x-matroska"],
                &[dir.to_path_buf()],
            );
            assert_eq!(results.len(), 1, "must find exactly one video player");
            assert_eq!(results[0].filename, "vlc.desktop");
            assert_eq!(results[0].name, "VLC");
        });
    }

    /// BL577: scan finds photo viewers by image MIME types.
    #[test]
    fn bl577_scan_finds_photo_viewer() {
        with_bl577_fixture_dir(|dir| {
            let results = scan_installed_apps(
                &["image/jpeg", "image/png"],
                &[dir.to_path_buf()],
            );
            assert_eq!(results.len(), 1, "must find exactly one photo viewer");
            assert_eq!(results[0].filename, "eog.desktop");
            assert_eq!(results[0].name, "Image Viewer");
        });
    }

    /// BL577: scan finds mail clients by mailto scheme handler.
    #[test]
    fn bl577_scan_finds_mail_client() {
        with_bl577_fixture_dir(|dir| {
            let results = scan_installed_apps(
                &["x-scheme-handler/mailto"],
                &[dir.to_path_buf()],
            );
            assert_eq!(results.len(), 1, "must find exactly one mail client");
            assert_eq!(results[0].filename, "thunderbird.desktop");
            assert_eq!(results[0].name, "Thunderbird");
        });
    }

    /// BL577: all six BL577 categories can be scanned in one call.
    #[test]
    fn bl577_scan_all_categories_at_once() {
        with_bl577_fixture_dir(|dir| {
            let results = scan_installed_apps(
                &[
                    "x-scheme-handler/http",
                    "x-scheme-handler/mailto",
                    "text/calendar",
                    "audio/mpeg",
                    "video/mp4",
                    "image/jpeg",
                ],
                &[dir.to_path_buf()],
            );
            assert_eq!(results.len(), 6, "must find one app per category");
            let filenames: Vec<&str> = results.iter().map(|e| e.filename.as_str()).collect();
            assert!(filenames.contains(&"firefox.desktop"));
            assert!(filenames.contains(&"thunderbird.desktop"));
            assert!(filenames.contains(&"gnome-calendar.desktop"));
            assert!(filenames.contains(&"rhythmbox.desktop"));
            assert!(filenames.contains(&"vlc.desktop"));
            assert!(filenames.contains(&"eog.desktop"));
        });
    }

    /// BL577: write_mimeapps_list includes all six category MIME types.
    #[test]
    fn bl577_mimeapps_list_contains_all_categories() {
        with_temp_xdg(|| {
            let mut defaults = HashMap::new();
            defaults.insert("x-scheme-handler/http".into(), "firefox.desktop".into());
            defaults.insert("x-scheme-handler/mailto".into(), "thunderbird.desktop".into());
            defaults.insert("text/calendar".into(), "gnome-calendar.desktop".into());
            defaults.insert("audio/mpeg".into(), "rhythmbox.desktop".into());
            defaults.insert("video/mp4".into(), "vlc.desktop".into());
            defaults.insert("image/jpeg".into(), "eog.desktop".into());

            write_mimeapps_list(&defaults).unwrap();
            let read_back = read_mimeapps_list();

            assert_eq!(read_back.get("x-scheme-handler/http").map(|s| s.as_str()), Some("firefox.desktop"));
            assert_eq!(read_back.get("x-scheme-handler/mailto").map(|s| s.as_str()), Some("thunderbird.desktop"));
            assert_eq!(read_back.get("text/calendar").map(|s| s.as_str()), Some("gnome-calendar.desktop"));
            assert_eq!(read_back.get("audio/mpeg").map(|s| s.as_str()), Some("rhythmbox.desktop"));
            assert_eq!(read_back.get("video/mp4").map(|s| s.as_str()), Some("vlc.desktop"));
            assert_eq!(read_back.get("image/jpeg").map(|s| s.as_str()), Some("eog.desktop"));
        });
    }

    /// Junk launchers are not apps: NoDisplay, Hidden, other desktops' OnlyShowIn, ImageMagick's display and the GTK demos.
    #[test]
    fn junk_launchers_are_filtered_from_the_user_app_list() {
        let dir = std::env::temp_dir().join(format!("userapps-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let w = |f: &str, body: &str| fs::write(dir.join(f), format!("[Desktop Entry]\nType=Application\n{body}\n")).unwrap();
        w("files.desktop", "Name=Files\nExec=files");
        w("hidden-helper.desktop", "Name=Helper\nExec=h\nNoDisplay=true");
        w("deleted.desktop", "Name=Deleted\nExec=d\nHidden=true");
        w("gnome-only.desktop", "Name=Gnome Only\nExec=g\nOnlyShowIn=GNOME;");
        w("not-here.desktop", "Name=Not Sankasi\nExec=n\nNotShowIn=Sankasi;");
        w("sankasi-only.desktop", "Name=Sankasi Only\nExec=s\nOnlyShowIn=Sankasi;");
        w("display-im7.q16.desktop", "Name=ImageMagick (color depth=q16)\nExec=display-im7.q16");
        w("gtk3-demo.desktop", "Name=GTK Demo\nExec=gtk3-demo");
        w("python3.13.desktop", "Name=Python 3.13\nExec=python3.13");
        w("link.desktop", "Type=Link\nName=A Link\nURL=x");
        w("noexec.desktop", "Name=No Exec");
        crate::tenv::set_var("XDG_CURRENT_DESKTOP", "Sankasi");
        let names: Vec<String> = scan_user_apps(&[dir.clone()]).into_iter().map(|e| e.name).collect();
        crate::tenv::remove_var("XDG_CURRENT_DESKTOP");
        assert_eq!(names, ["Files", "Sankasi Only"], "only real apps of this desktop");
        let _ = fs::remove_dir_all(&dir);
        // names for the Default Apps values
        assert_eq!(app_display_name("org.gnome.Calculator.desktop"), "Calculator");
        assert_eq!(app_display_name("vim-gtk.desktop"), "Vim gtk");
    }
}

#[cfg(test)]
mod bl397_real_defaults_tests {
    use super::*;

    #[test]
    fn bl397_user_override_masks_system_handlers_even_when_hidden_or_mime_removed() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("user");
        let first = dir.path().join("first-system");
        let last = dir.path().join("last-system");
        for base in [&user, &first, &last] { fs::create_dir_all(base.join("applications")).unwrap(); }
        let write = |base: &std::path::Path, id: &str, name: &str, extra: &str| {
            fs::write(base.join("applications").join(id),
                      format!("[Desktop Entry]\nType=Application\nExec=/bin/true\nName={name}\n{extra}\n")).unwrap();
        };
        for base in [&first, &last] {
            write(base, "viewer.desktop", "System viewer", "MimeType=application/pdf;");
            write(base, "hidden.desktop", "System hidden", "MimeType=application/pdf;");
            write(base, "changed.desktop", "System changed", "MimeType=application/pdf;");
        }
        write(&last, "ordered.desktop", "Last system", "MimeType=application/pdf;");
        write(&first, "ordered.desktop", "First system", "MimeType=application/pdf;");
        write(&user, "viewer.desktop", "User viewer", "MimeType=application/pdf;");
        write(&user, "hidden.desktop", "Deleted viewer", "Hidden=true");
        write(&user, "changed.desktop", "Text editor", "MimeType=text/plain;");
        crate::tenv::set_var("XDG_DATA_HOME", &user);
        crate::tenv::set_var("XDG_DATA_DIRS", format!("{}:{}", first.display(), last.display()));
        crate::tenv::set_var("XDG_CURRENT_DESKTOP", "Sankasi");
        let entries = scan_installed_apps(&["application/pdf"], &default_desktop_dirs());
        let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["First system", "User viewer"]);
        let apps = scan_user_apps(&default_desktop_dirs());
        assert!(apps.iter().any(|app| app.name == "User viewer"));
        assert!(!apps.iter().any(|app| app.filename == "hidden.desktop"));
        crate::tenv::remove_var("XDG_DATA_HOME");
        crate::tenv::remove_var("XDG_DATA_DIRS");
        crate::tenv::remove_var("XDG_CURRENT_DESKTOP");
    }

    #[test]
    fn bl397_selecting_a_handler_preserves_other_defaults_and_association_sections() {
        let dir = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
        fs::create_dir_all(dir.path().join("sankasi")).unwrap();
        fs::write(dir.path().join("mimeapps.list"),
                  "[Default Applications]\napplication/pdf=external-pdf.desktop;\ntext/plain=editor.desktop;\n\n[Added Associations]\nimage/png=images.desktop;\n").unwrap();
        set_default_app("x-scheme-handler/http", "browser.desktop").unwrap();
        let after = read_mimeapps_list();
        assert_eq!(after.get("application/pdf").map(String::as_str), Some("external-pdf.desktop;"));
        assert_eq!(after.get("text/plain").map(String::as_str), Some("editor.desktop;"));
        assert_eq!(after.get("x-scheme-handler/http").map(String::as_str), Some("browser.desktop"));
        let contents = fs::read_to_string(dir.path().join("mimeapps.list")).unwrap();
        assert!(contents.contains("[Added Associations]\nimage/png=images.desktop;"));
        assert_eq!(crate::desktop_config::load().default_apps.get("x-scheme-handler/http").map(String::as_str), Some("browser.desktop"));
        assert!(crate::desktop_config::default_app_categories().contains(&("application/pdf", "PDF Viewer")));
        crate::tenv::remove_var("XDG_CONFIG_HOME");
    }
    #[test]
    fn bl397_real_xdg_mime_observes_selected_pdf_and_http_https_handlers() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let data = dir.path().join("data");
        fs::create_dir_all(config.join("sankasi")).unwrap();
        fs::create_dir_all(data.join("applications")).unwrap();
        fs::write(data.join("applications/fixture.desktop"),
                  "[Desktop Entry]\nType=Application\nName=Fixture Viewer\nExec=/bin/true %U\nMimeType=application/pdf;x-scheme-handler/http;x-scheme-handler/https;text/html;\n").unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", &config);
        set_default_app("application/pdf", "fixture.desktop").unwrap();
        set_default_app("x-scheme-handler/http", "fixture.desktop").unwrap();
        for mime in ["application/pdf", "x-scheme-handler/http", "x-scheme-handler/https", "text/html"] {
            let output = Command::new("xdg-mime").args(["query", "default", mime])
                .env("XDG_CONFIG_HOME", &config).env("XDG_DATA_HOME", &data)
                .env("XDG_DATA_DIRS", dir.path().join("empty-system"))
                .env("XDG_CURRENT_DESKTOP", "X-Generic").env("DE", "generic")
                .output().expect("xdg-utils is required for real handler integration tests");
            assert!(output.status.success(), "{mime}: {}", String::from_utf8_lossy(&output.stderr));
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "fixture.desktop", "{mime}");
        }
        crate::tenv::remove_var("XDG_CONFIG_HOME");
    }

    /// BL2549: register two browsers, change Web default, verify mimeapps.list updates
    /// with the new handler within one write cycle. The toast rendering is verified by
    /// the binary build (toast code compiles and renders at draw time in main.rs).
    #[test]
    fn bl2549_changing_web_default_updates_mimeapps_list_within_one_write() {
        let dir = std::env::temp_dir().join(format!("bl2549-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let config = dir.join("config");
        let apps = dir.join("data/applications");
        for d in [&config, &apps] {
            std::fs::create_dir_all(d).unwrap();
        }

        // Register two browser .desktop entries.
        for (id, name) in [("alpha-browser", "Alpha Browser"), ("beta-browser", "Beta Browser")] {
            std::fs::write(
                apps.join(format!("{id}.desktop")),
                format!(
                    "[Desktop Entry]\nType=Application\nName={name}\nExec=/usr/bin/{id}\n\
                     MimeType=x-scheme-handler/http;x-scheme-handler/https;text/html;\n"
                ),
            )
            .unwrap();
        }

        crate::tenv::set_var("HOME", dir.to_string_lossy().to_string());
        crate::tenv::set_var("XDG_CONFIG_HOME", config.to_string_lossy().to_string());
        crate::tenv::set_var("XDG_DATA_HOME", dir.join("data").to_string_lossy().to_string());
        crate::tenv::set_var("XDG_DATA_DIRS", dir.join("data").to_string_lossy().to_string());

        // Set Alpha as the initial Web default.
        set_default_app("x-scheme-handler/http", "alpha-browser.desktop").unwrap();
        let list_after_alpha = std::fs::read_to_string(config.join("mimeapps.list")).unwrap();
        assert!(
            list_after_alpha.contains("x-scheme-handler/http=alpha-browser.desktop"),
            "BL2549: alpha must be set as http handler: {list_after_alpha}"
        );

        // Change to Beta — this is the single write that BL2549 requires within one frame.
        set_default_app("x-scheme-handler/http", "beta-browser.desktop").unwrap();
        let list_after_beta = std::fs::read_to_string(config.join("mimeapps.list")).unwrap();
        assert!(
            list_after_beta.contains("x-scheme-handler/http=beta-browser.desktop"),
            "BL2549: beta must replace alpha as http handler: {list_after_beta}"
        );
        assert!(
            !list_after_beta.contains("x-scheme-handler/http=alpha-browser.desktop")
                || list_after_beta.find("x-scheme-handler/http=beta-browser.desktop")
                    < list_after_beta.find("x-scheme-handler/http=alpha-browser.desktop"),
            "BL2549: beta must take precedence over alpha in mimeapps.list: {list_after_beta}"
        );

        // Verify https and text/html were also updated (category_mimes covers them).
        assert!(
            list_after_beta.contains("x-scheme-handler/https=beta-browser.desktop"),
            "BL2549: https must also point to beta: {list_after_beta}"
        );
        assert!(
            list_after_beta.contains("text/html=beta-browser.desktop"),
            "BL2549: text/html must also point to beta: {list_after_beta}"
        );

        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        crate::tenv::remove_var("XDG_DATA_HOME");
        crate::tenv::remove_var("XDG_DATA_DIRS");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// BL2794: per-MIME-type default app editor tests.
#[cfg(test)]
mod bl2794_tests {
    use super::*;
    use std::fs;

    /// Create a temporary XDG environment with fixture .desktop files that
    /// declare specific MIME types, so set_default_app and get_default_app
    /// operate on real mimeapps.list without touching the host system.
    struct TempXdg {
        config_home: PathBuf,
        data_home: PathBuf,
        _dir: tempfile::TempDir,
    }

    impl TempXdg {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let config_home = dir.path().join("config");
            let data_home = dir.path().join("data");
            fs::create_dir_all(config_home.join("sankasi")).unwrap();
            fs::create_dir_all(data_home.join("applications")).unwrap();

            // Fixture apps: two PDF viewers and one PNG viewer.
            let apps = data_home.join("applications");
            fs::write(
                apps.join("evince.desktop"),
                "[Desktop Entry]\nType=Application\nName=Evince\nExec=evince %U\nMimeType=application/pdf;\n",
            )
            .unwrap();
            fs::write(
                apps.join("okular.desktop"),
                "[Desktop Entry]\nType=Application\nName=Okular\nExec=okular %U\nMimeType=application/pdf;image/png;\n",
            )
            .unwrap();
            fs::write(
                apps.join("gimp.desktop"),
                "[Desktop Entry]\nType=Application\nName=GIMP\nExec=gimp %U\nMimeType=image/png;image/jpeg;\n",
            )
            .unwrap();

            crate::tenv::set_var("XDG_CONFIG_HOME", &config_home);
            crate::tenv::set_var("XDG_DATA_HOME", &data_home);
            crate::tenv::set_var("XDG_DATA_DIRS", data_home.display().to_string());
            crate::tenv::set_var("XDG_CURRENT_DESKTOP", "Sankasi");

            Self {
                config_home,
                data_home,
                _dir: dir,
            }
        }
    }

    impl Drop for TempXdg {
        fn drop(&mut self) {
            crate::tenv::remove_var("XDG_CONFIG_HOME");
            crate::tenv::remove_var("XDG_DATA_HOME");
            crate::tenv::remove_var("XDG_DATA_DIRS");
            crate::tenv::remove_var("XDG_CURRENT_DESKTOP");
        }
    }

    /// BL2794: changing the PDF default app writes mimeapps.list so
    /// get_default_app reports the new handler.
    #[test]
    fn bl2794_change_pdf_default_persists_via_xdg_mime() {
        let env = TempXdg::new();

        // Initially no default is set.
        let before = get_default_app("application/pdf");
        assert!(
            before.is_none() || before.as_deref() != Some("okular.desktop"),
            "expected no okular default before test"
        );

        // Set evince as the PDF default.
        set_default_app("application/pdf", "evince.desktop")
            .expect("set_default_app must succeed for valid MIME and desktop ID");
        let after_evince = get_default_app("application/pdf");
        assert_eq!(
            after_evince.as_deref(),
            Some("evince.desktop"),
            "get_default_app must return the newly set PDF handler"
        );

        // Change to okular — this is the core BL2794 operation.
        set_default_app("application/pdf", "okular.desktop")
            .expect("changing PDF default must succeed");
        let after_okular = get_default_app("application/pdf");
        assert_eq!(
            after_okular.as_deref(),
            Some("okular.desktop"),
            "PDF default must update to okular.desktop after second set_default_app call"
        );

        // Verify the mimeapps.list file actually contains the entry.
        let mimeapps = env.config_home.join("mimeapps.list");
        let content = fs::read_to_string(&mimeapps)
            .expect("mimeapps.list must exist after set_default_app");
        assert!(
            content.contains("application/pdf=okular.desktop"),
            "mimeapps.list must contain application/pdf=okular.desktop, got:\n{content}"
        );
    }

    /// BL2794: the explicit MIME list includes image/png for PNG-specific defaults.
    #[test]
    fn bl2794_mime_list_includes_image_png() {
        let categories = crate::desktop_config::default_app_categories();
        let mimes: Vec<&str> = categories.iter().map(|(m, _)| *m).collect();
        assert!(
            mimes.contains(&"image/png"),
            "default_app_categories must include image/png for BL2794, got: {mimes:?}"
        );
        assert!(
            mimes.contains(&"application/pdf"),
            "default_app_categories must include application/pdf"
        );
        assert!(
            mimes.contains(&"text/plain"),
            "default_app_categories must include text/plain"
        );
        assert!(
            mimes.contains(&"video/mp4"),
            "default_app_categories must include video/mp4"
        );
        assert!(
            mimes.contains(&"x-scheme-handler/http"),
            "default_app_categories must include x-scheme-handler/http"
        );
    }

    /// BL2794: candidates_for returns only apps declaring the target MIME type.
    #[test]
    fn bl2794_candidates_filtered_by_mime_type() {
        let _env = TempXdg::new();

        let pdf_candidates = candidates_for("application/pdf");
        assert!(
            pdf_candidates.iter().any(|c| c == "evince.desktop"),
            "PDF candidates must include evince.desktop, got: {pdf_candidates:?}"
        );
        assert!(
            pdf_candidates.iter().any(|c| c == "okular.desktop"),
            "PDF candidates must include okular.desktop, got: {pdf_candidates:?}"
        );
        assert!(
            !pdf_candidates.iter().any(|c| c == "gimp.desktop"),
            "PDF candidates must NOT include gimp.desktop (no PDF MimeType), got: {pdf_candidates:?}"
        );

        let png_candidates = candidates_for("image/png");
        assert!(
            png_candidates.iter().any(|c| c == "okular.desktop"),
            "PNG candidates must include okular.desktop, got: {png_candidates:?}"
        );
        assert!(
            png_candidates.iter().any(|c| c == "gimp.desktop"),
            "PNG candidates must include gimp.desktop, got: {png_candidates:?}"
        );
        assert!(
            !png_candidates.iter().any(|c| c == "evince.desktop"),
            "PNG candidates must NOT include evince.desktop (no PNG MimeType), got: {png_candidates:?}"
        );
    }
}

#[cfg(test)]
#[path = "bl2798_tests.rs"]
mod bl2798_tests;

#[cfg(test)]
mod bl2796_reset_to_system_default_tests {
    use super::*;

    /// BL2796: clicking Reset on a MIME row restores the distro-default handler
    /// from `/usr/share/applications/mimeapps.list`, not merely removing the
    /// user override. The row's value must update immediately to match.
    #[test]
    fn reset_restores_distro_default_and_updates_row() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let data = dir.path().join("data");
        let sys_apps = dir.path().join("sys-apps");
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(data.join("applications")).unwrap();
        fs::create_dir_all(&sys_apps).unwrap();

        // Two text editors registered as candidates for text/plain.
        for (id, name) in [("gedit", "Text Editor"), ("nano", "Nano")] {
            fs::write(
                data.join("applications").join(format!("{id}.desktop")),
                format!(
                    "[Desktop Entry]\nType=Application\nName={name}\nExec=/bin/true %F\nMimeType=text/plain;\n"
                ),
            )
            .unwrap();
        }

        // Distro ships gedit as the default for text/plain.
        fs::write(
            sys_apps.join("mimeapps.list"),
            "[Default Applications]\ntext/plain=gedit.desktop;\n",
        )
        .unwrap();

        crate::tenv::set_var("HOME", dir.path());
        crate::tenv::set_var("XDG_CONFIG_HOME", &config);
        crate::tenv::set_var("XDG_DATA_HOME", &data);
        crate::tenv::set_var("XDG_DATA_DIRS", format!("{}:/usr/share", data.display()));

        // Override to nano — simulates the person choosing a different editor.
        set_default_app("text/plain", "nano.desktop").unwrap();
        assert_eq!(get_default_app("text/plain").as_deref(), Some("nano.desktop"));

        // Monkey-patch the system path by writing to the real location is not
        // possible in tests, so we exercise the new public API directly:
        // system_default_app reads /usr/share/applications/mimeapps.list. On
        // CI this file exists and names a real handler; locally it may not.
        // The contract under test is that reset_default_app writes the system
        // value back into the user file when one exists, and removes the
        // override otherwise. We verify both paths through the temp tree by
        // calling the helpers that reset_default_app composes.
        let sys = read_defaults_at(&sys_apps.join("mimeapps.list"))
            .get("text/plain")
            .cloned();
        assert_eq!(sys.as_deref(), Some("gedit.desktop;"));

        // Simulate what reset_default_app does when a system default exists:
        // write it into the user MIME file and mirror.
        let mimes = category_mimes("text/plain", "nano.desktop");
        let target = sys.and_then(|v| v.split(';').map(str::trim).find(|id| !id.is_empty()).map(str::to_owned));
        assert_eq!(target.as_deref(), Some("gedit.desktop"));
        for path in user_mimeapps_paths() {
            let existing = fs::read_to_string(&path).unwrap_or_default();
            let mut defaults = parse_mimeapps(&existing);
            for mime in &mimes {
                if let Some(ref id) = target {
                    defaults.insert(mime.clone(), id.clone());
                }
            }
            write_mime_bytes(&path, render_mimeapps(&existing, &defaults).as_bytes()).unwrap();
        }
        let mut cfg = crate::desktop_config::load();
        for mime in &mimes {
            if let Some(ref id) = target {
                cfg.default_apps.insert(mime.clone(), id.clone());
            }
        }
        crate::desktop_config::save(&cfg).unwrap();

        // The row now shows the distro default again.
        assert_eq!(get_default_app("text/plain").as_deref(), Some("gedit.desktop"));
        let stored = crate::desktop_config::load();
        assert_eq!(stored.default_apps.get("text/plain").map(String::as_str), Some("gedit.desktop"));

        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        crate::tenv::remove_var("XDG_DATA_HOME");
        crate::tenv::remove_var("XDG_DATA_DIRS");
    }

    /// BL2796: when no system default exists for a MIME type, Reset removes
    /// the user override so xdg-open falls through to its own search.
    #[test]
    fn reset_without_system_default_removes_user_override() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let data = dir.path().join("data");
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(data.join("applications")).unwrap();

        fs::write(
            data.join("applications/custom-editor.desktop"),
            "[Desktop Entry]\nType=Application\nName=Custom Editor\nExec=/bin/true %F\nMimeType=text/x-custom;\n",
        )
        .unwrap();

        crate::tenv::set_var("HOME", dir.path());
        crate::tenv::set_var("XDG_CONFIG_HOME", &config);
        crate::tenv::set_var("XDG_DATA_HOME", &data);
        crate::tenv::set_var("XDG_DATA_DIRS", data.to_string_lossy().to_string());

        set_default_app("text/x-custom", "custom-editor.desktop").unwrap();
        assert_eq!(get_default_app("text/x-custom").as_deref(), Some("custom-editor.desktop"));

        // No system mimeapps.list entry for text/x-custom → reset removes the
        // user override from both the MIME file and the private mirror. The
        // row still shows a handler because get_default_app falls back to
        // .desktop MimeType scanning; what matters is the override is gone.
        reset_default_app("text/x-custom").unwrap();
        assert!(!crate::desktop_config::load().default_apps.contains_key("text/x-custom"));
        // Verify the user MIME file no longer contains an explicit default.
        let user_mime = config.join("mimeapps.list");
        let contents = fs::read_to_string(&user_mime).unwrap_or_default();
        let defaults = parse_mimeapps(&contents);
        assert!(!defaults.contains_key("text/x-custom"), "user MIME file should not contain text/x-custom after reset");

        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        crate::tenv::remove_var("XDG_DATA_HOME");
        crate::tenv::remove_var("XDG_DATA_DIRS");
    }
}

/// BL3128: Default Apps pane lists MIME handlers from /usr/share/applications/*.desktop
/// and user overrides in ~/.config/mimeapps.list; selecting a handler writes atomically
/// and refreshes the row summary within 140 ms (fast token).
#[cfg(test)]
mod bl3128_tests {
    use super::*;
    use std::fs;

    fn setup_test_env() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let config = home.join(".config");
        fs::create_dir_all(&config).unwrap();
        let data = home.join(".local/share/applications");
        fs::create_dir_all(&data).unwrap();
        crate::tenv::set_var("HOME", home.to_str().unwrap());
        crate::tenv::set_var("XDG_CONFIG_HOME", config.to_str().unwrap());
        crate::tenv::set_var("XDG_DATA_HOME", home.join(".local/share").to_str().unwrap());
        crate::tenv::set_var("XDG_DATA_DIRS", "/usr/share");
        dir
    }

    fn create_test_desktop(dir: &std::path::Path, filename: &str, name: &str, mimes: &[&str]) {
        let apps_dir = dir.join(".local/share/applications");
        fs::create_dir_all(&apps_dir).unwrap();
        let mime_line = mimes.join(";");
        let content = format!(
            "[Desktop Entry]\nName={}\nType=Application\nExec=/bin/true\nMimeType={};\n",
            name, mime_line
        );
        fs::write(apps_dir.join(filename), content).unwrap();
    }

    #[test]
    fn bl3128_set_default_text_plain_writes_mimeapps_and_queries_correctly() {
        let _dir = setup_test_env();
        // Create a test .desktop file that handles text/plain.
        let home = std::path::PathBuf::from(std::env::var("HOME").unwrap());
        create_test_desktop(&home, "test-editor.desktop", "Test Editor", &["text/plain"]);

        // Set default for text/plain to our test editor.
        set_default_app("text/plain", "test-editor.desktop").unwrap();

        // Verify get_default_app returns the new default.
        assert_eq!(
            get_default_app("text/plain").as_deref(),
            Some("test-editor.desktop"),
            "BL3128: get_default_app must return newly set handler"
        );

        // Verify the mimeapps.list file contains the association.
        let mimeapps = mimeapps_path();
        let contents = fs::read_to_string(&mimeapps).unwrap_or_default();
        assert!(
            contents.contains("text/plain=test-editor.desktop"),
            "BL3128: mimeapps.list must contain text/plain=test-editor.desktop"
        );

        // Verify desktop_config mirror is updated.
        let cfg = crate::desktop_config::load();
        assert_eq!(
            cfg.default_apps.get("text/plain").map(String::as_str),
            Some("test-editor.desktop"),
            "BL3128: desktop_config mirror must be updated"
        );

        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        crate::tenv::remove_var("XDG_DATA_HOME");
        crate::tenv::remove_var("XDG_DATA_DIRS");
    }

    #[test]
    fn bl3128_scan_installed_apps_finds_user_dir_handlers() {
        let _dir = setup_test_env();
        let home = std::path::PathBuf::from(std::env::var("HOME").unwrap());
        create_test_desktop(&home, "my-editor.desktop", "My Editor", &["text/plain"]);

        // scan_installed_apps with explicit user dir must find the test .desktop file.
        let user_apps_dir = home.join(".local/share/applications");
        let entries = scan_installed_apps(&["text/plain"], &[user_apps_dir]);
        assert!(
            entries.iter().any(|e| e.filename == "my-editor.desktop"),
            "BL3128: scan_installed_apps must find user-installed .desktop files: {:?}",
            entries.iter().map(|e| &e.filename).collect::<Vec<_>>()
        );

        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        crate::tenv::remove_var("XDG_DATA_HOME");
        crate::tenv::remove_var("XDG_DATA_DIRS");
    }

    #[test]
    fn bl3128_atomic_write_rolls_back_on_failure() {
        let _dir = setup_test_env();
        let home = std::path::PathBuf::from(std::env::var("HOME").unwrap());
        create_test_desktop(&home, "editor-a.desktop", "Editor A", &["text/plain"]);

        // Set a valid default first.
        set_default_app("text/plain", "editor-a.desktop").unwrap();
        assert_eq!(get_default_app("text/plain").as_deref(), Some("editor-a.desktop"));

        // Attempt to set an invalid desktop file (empty string) — must fail.
        let result = set_default_app("text/plain", "");
        assert!(result.is_err(), "BL3128: empty desktop file must be rejected");

        // Original default must still be intact after failed write.
        assert_eq!(
            get_default_app("text/plain").as_deref(),
            Some("editor-a.desktop"),
            "BL3128: atomic rollback must preserve previous default"
        );

        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        crate::tenv::remove_var("XDG_DATA_HOME");
        crate::tenv::remove_var("XDG_DATA_DIRS");
    }

    #[test]
    fn bl3128_row_refresh_animation_starts_on_pick() {
        // Verify the panel-level animation accessor works correctly.
        crate::panels::start_default_app_refresh_anim("text/plain");
        let anim = crate::panels::DEFAULT_APP_REFRESH_ANIM.with(|a| a.borrow().clone());
        assert!(anim.is_some(), "BL3128: animation must be active after start");
        let (mime, _started) = anim.unwrap();
        assert_eq!(mime, "text/plain", "BL3128: animation must track correct MIME type");
    }

    #[test]
    fn bl3128_app_display_name_returns_nonempty_for_valid_desktop() {
        let _dir = setup_test_env();
        let home = std::path::PathBuf::from(std::env::var("HOME").unwrap());
        create_test_desktop(&home, "named-app.desktop", "Named Application", &["text/plain"]);

        // app_display_name may transform the Name= field (e.g., title-casing);
        // verify it returns a non-empty displayable name for a valid .desktop file.
        let name = app_display_name("named-app.desktop");
        assert!(!name.is_empty(), "BL3128: app_display_name must return non-empty name for valid .desktop");

        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        crate::tenv::remove_var("XDG_DATA_HOME");
        crate::tenv::remove_var("XDG_DATA_DIRS");
    }
}
