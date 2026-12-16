//! BL655: enable/disable of XDG autostart entries, persisted in the desktop files themselves (the compositor's `autostart.rs` reads
//! them at session start): switching an entry off writes `Hidden=true` into the user's copy (`~/.config/autostart/<id>.desktop`, made
//! from the system entry if there is none yet), switching it on removes the key again. Settings' Startup list and the top bar's Open at
//! Login (BL9940) both use this.

use std::io;
use std::path::{Path, PathBuf};

/// One autostart entry as the Startup list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutostartItem {
    pub id: String,
    pub name: String,
    pub exec: String,
    pub enabled: bool,
    /// The file that decides (the user's copy when there is one).
    pub path: PathBuf,
    /// BL1839: seconds to wait after the session starts (X-GNOME-Autostart-Delay), 0 to 60.
    pub delay_secs: u32,
    /// BL1839: the person made this entry (a file in their autostart folder with no system entry of the same id): only these can be removed.
    pub user_created: bool,
}

/// BL9005: write one autostart entry file (the Windows VM pane's start-at-login entry goes through here, so panes never write files themselves).
pub fn write_entry(path: &Path, content: &str) -> io::Result<()> {
    std::fs::write(path, content)
}

pub fn desktop_key(text: &str, key: &str) -> Option<String> {
    let mut in_entry = false;
    for line in text.lines() {
        let l = line.trim();
        if l == "[Desktop Entry]" {
            in_entry = true;
        } else if l.starts_with('[') {
            in_entry = false;
        } else if in_entry {
            if let Some((k, v)) = l.split_once('=') {
                if k.trim() == key {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    None
}

pub fn is_hidden(text: &str) -> bool {
    desktop_key(text, "Hidden").map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(false)
}

// Keep the switch consistent with the compositor's current session filters.
const CURRENT_DE: &str = "Sankasi";

fn desktops(value: &str) -> Vec<&str> {
    value.split(';').map(str::trim).filter(|name| !name.is_empty()).collect()
}

fn entry_enabled(text: &str) -> bool {
    let only = desktop_key(text, "OnlyShowIn").unwrap_or_default();
    let not = desktop_key(text, "NotShowIn").unwrap_or_default();
    let only = desktops(&only);
    !is_hidden(text)
        && (only.is_empty() || only.contains(&CURRENT_DE))
        && !desktops(&not).contains(&CURRENT_DE)
        && ["X-Sankasi-Autostart", "X-Sankasi-Enabled"].iter().all(|key| {
            !desktop_key(text, key).is_some_and(|v| !v.eq_ignore_ascii_case("true"))
        })
}

/// Apply the person's choice to the user override, preserving other sections.
fn with_enabled(text: &str, enabled: bool) -> String {
    let text = with_hidden(text, !enabled);
    if !enabled { return text; }
    let mut in_entry = false;
    let lines: Vec<_> = text.lines().filter_map(|line| {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_entry = trimmed == "[Desktop Entry]";
        }
        if in_entry {
            if let Some((key, value)) = trimmed.split_once('=') {
                if matches!(key.trim(), "X-Sankasi-Autostart" | "X-Sankasi-Enabled")
                    && !value.trim().eq_ignore_ascii_case("true") {
                    return None;
                }
                // An explicit enable adds this DE to an allow-list or removes
                // it from a deny-list; other desktops and sections stay intact.
                if key.trim() == "OnlyShowIn" {
                    let mut names = desktops(value);
                    if !names.is_empty() && !names.contains(&CURRENT_DE) {
                        names.push(CURRENT_DE);
                        return Some(format!("OnlyShowIn={};", names.join(";")));
                    }
                }
                if key.trim() == "NotShowIn" {
                    let mut names = desktops(value);
                    if names.contains(&CURRENT_DE) {
                        names.retain(|name| *name != CURRENT_DE);
                        return (!names.is_empty()).then(|| format!("NotShowIn={};", names.join(";")));
                    }
                }
            }
        }
        Some(line.to_string())
    }).collect();
    lines.join("\n") + "\n"
}

/// `text` with every `Hidden=` line of the `[Desktop Entry]` section removed and, when `hidden`, `Hidden=true` added at
/// the end of that section. Everything else, other sections and comments included, is kept as it was.
pub fn with_hidden(text: &str, hidden: bool) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut in_entry = false;
    let mut inserted = !hidden;
    let mut last_entry_line: Option<usize> = None;
    for line in text.lines() {
        let l = line.trim();
        if l == "[Desktop Entry]" {
            in_entry = true;
            out.push(line.to_string());
            last_entry_line = Some(out.len() - 1);
            continue;
        }
        if l.starts_with('[') {
            if in_entry && !inserted {
                let at = last_entry_line.map(|i| i + 1).unwrap_or(out.len());
                out.insert(at, "Hidden=true".to_string());
                inserted = true;
            }
            in_entry = false;
            out.push(line.to_string());
            continue;
        }
        if in_entry {
            if let Some((k, _)) = l.split_once('=') {
                if k.trim() == "Hidden" {
                    continue;
                }
            }
            if !l.is_empty() && !l.starts_with('#') {
                out.push(line.to_string());
                last_entry_line = Some(out.len() - 1);
                continue;
            }
        }
        out.push(line.to_string());
    }
    if !inserted {
        let at = last_entry_line.map(|i| i + 1).unwrap_or(out.len());
        out.insert(at, "Hidden=true".to_string());
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}

fn system_text(system: &[PathBuf], id: &str) -> Option<String> {
    let path = system
        .iter()
        .map(|d| d.join(format!("{id}.desktop")))
        .find(|p| p.is_file())?;
    std::fs::read_to_string(path).ok()
}

fn inherit_command(text: &str, source: &str) -> io::Result<String> {
    let mut lines: Vec<_> = text.lines().map(str::to_owned).collect();
    let header = lines
        .iter()
        .position(|line| line.trim() == "[Desktop Entry]")
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "Startup entry has no Desktop Entry section.",
            )
        })?;
    let mut missing = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut in_entry = false;
    for line in source.lines() {
        let line = line.trim();
        if line == "[Desktop Entry]" {
            in_entry = true;
            continue;
        }
        if line.starts_with('[') {
            in_entry = false;
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim();
            if desktop_key(text, key).is_none() && seen.insert(key.to_owned()) {
                missing.push(format!("{key}={}", value.trim()));
            }
        }
    }
    if desktop_key(text, "Type").is_none() && !seen.contains("Type") {
        missing.push("Type=Application".into());
    }
    lines.splice(header + 1..header + 1, missing);
    Ok(lines.join("\n") + "\n")
}

/// Entries in `user` and `system` dirs, the user's copy shadowing a system entry of the same id; sorted by name.
pub fn list_in(user: &Path, system: &[PathBuf]) -> Vec<AutostartItem> {
    let mut seen = std::collections::BTreeMap::new();
    let mut ids = std::collections::HashSet::new();
    for dir in std::iter::once(user.to_path_buf()).chain(system.iter().cloned()) {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("desktop") {
                continue;
            }
            let Some(id) = p.file_stem().and_then(|s| s.to_str()).map(str::to_string) else {
                continue;
            };
            if !ids.insert(id.clone()) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&p) else {
                continue;
            };
            let metadata = if desktop_key(&text, "Exec").is_none() && is_hidden(&text) {
                system_text(system, &id).unwrap_or_else(|| text.clone())
            } else {
                text.clone()
            };
            let Some(exec) = desktop_key(&metadata, "Exec") else {
                continue;
            };
            seen.insert(
                id.clone(),
                AutostartItem {
                    name: desktop_key(&metadata, "Name").unwrap_or_else(|| id.clone()),
                    user_created: p.starts_with(user) && system_text(system, &id).is_none(),
                    id,
                    exec,
                    enabled: entry_enabled(&text),
                    delay_secs: desktop_key(&metadata, "X-GNOME-Autostart-Delay").and_then(|v| v.parse().ok()).unwrap_or(0),
                    path: p,
                },
            );
        }
    }
    let mut v: Vec<_> = seen.into_values().collect();
    v.sort_by_key(|a| a.name.to_lowercase());
    v
}

/// Switch entry `id` on or off. Off: `Hidden=true` in the user's copy (created from the system entry if needed). On:
/// `Hidden` and non-enabling Sankasi keys removed from the user's copy; a disabled system entry gets an enabled
/// user override so the person's choice wins. Explicit enable also allows Sankasi in desktop filters while retaining
/// the other desktop names. Errors if there is no such entry.
pub fn set_enabled_in(user: &Path, system: &[PathBuf], id: &str, enabled: bool) -> io::Result<()> {
    let user_file = user.join(format!("{id}.desktop"));
    let existing = if user_file.is_file() {
        Some(std::fs::read_to_string(&user_file)?)
    } else {
        None
    };
    let mut base = match existing {
        Some(t) => t,
        None => {
            let sys = system
                .iter()
                .map(|d| d.join(format!("{id}.desktop")))
                .find(|p| p.is_file());
            match sys {
                Some(p) => {
                    let t = std::fs::read_to_string(&p)?;
                    if enabled && entry_enabled(&t) {
                        return Ok(()); // already on through the system entry
                    }
                    t
                }
                None => {
                    return Err(io::Error::new(
                        io::ErrorKind::NotFound,
                        format!("no autostart entry {id}"),
                    ))
                }
            }
        }
    };
    if enabled && desktop_key(&base, "Exec").is_none() {
        let source = system_text(system, id)
            .filter(|t| desktop_key(t, "Exec").is_some())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "No command exists for this startup entry",
                )
            })?;
        base = inherit_command(&base, &source)?;
    }
    std::fs::create_dir_all(user)?;
    std::fs::write(&user_file, with_enabled(&base, enabled))
}

/// Add an enabled entry without replacing any existing user or system entry.
/// Fields are single desktop-file lines; commands are saved, never run by Settings.
pub fn add_custom_in(user: &Path, system: &[PathBuf], name: &str, command: &str) -> io::Result<PathBuf> {
    add_custom_delayed_in(user, system, name, command, 0)
}

/// The longest start-up delay an entry may ask for.
pub const MAX_DELAY_SECS: u32 = 60;

/// BL1839: `add_custom_in` with a start-up delay of 0 to 60 seconds (`X-GNOME-Autostart-Delay`, which the compositor honours).
pub fn add_custom_delayed_in(user: &Path, system: &[PathBuf], name: &str, command: &str, delay_secs: u32) -> io::Result<PathBuf> {
    use std::io::Write;
    if delay_secs > MAX_DELAY_SECS {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "The delay is 0 to 60 seconds."));
    }
    let (name, command) = (name.trim(), command.trim());
    if name.is_empty() || command.is_empty() || name.chars().chain(command.chars()).any(char::is_control) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Enter a name and a single-line command."));
    }
    std::fs::create_dir_all(user)?;
    for n in 1..=10000 {
        let filename = format!("sankasi-custom-{n}.desktop");
        if system.iter().any(|d| d.join(&filename).exists()) { continue; }
        let path = user.join(filename);
        let mut file = match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let delay = if delay_secs > 0 { format!("X-GNOME-Autostart-Delay={delay_secs}\n") } else { String::new() };
        let text = format!("[Desktop Entry]\nType=Application\nName={name}\nExec={command}\nTerminal=false\n{delay}");
        if let Err(e) = file.write_all(text.as_bytes()).and_then(|_| file.sync_all()) {
            let _ = std::fs::remove_file(&path);
            return Err(e);
        }
        return Ok(path);
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "Too many custom startup entries."))
}

/// BL1839: add an installed app (its desktop entry: `name`, `exec`) to the session's startup applications. An app that
/// already starts, in the person's folder or a system one, is not added twice.
pub fn add_app_in(user: &Path, system: &[PathBuf], app_filename: &str, name: &str, exec: &str, delay_secs: u32) -> io::Result<PathBuf> {
    use std::io::Write;
    if delay_secs > MAX_DELAY_SECS {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "The delay is 0 to 60 seconds."));
    }
    let stem = app_filename.trim_end_matches(".desktop");
    if stem.is_empty() || stem.contains('/') || stem.chars().any(char::is_control) || exec.trim().is_empty() || exec.chars().any(char::is_control) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "That application cannot be added."));
    }
    let filename = format!("{stem}.desktop");
    if user.join(&filename).exists() || system.iter().any(|d| d.join(&filename).exists()) {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "That application already starts with your session."));
    }
    std::fs::create_dir_all(user)?;
    let path = user.join(&filename);
    let delay = if delay_secs > 0 { format!("X-GNOME-Autostart-Delay={delay_secs}\n") } else { String::new() };
    let text = format!("[Desktop Entry]\nType=Application\nName={}\nExec={}\nTerminal=false\n{delay}", name.trim(), exec.trim());
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
    file.write_all(text.as_bytes()).and_then(|_| file.sync_all())?;
    Ok(path)
}

/// BL1839: remove a startup entry the person made. A system entry (or the person's override of one) is not theirs to
/// delete: it can only be switched off.
pub fn remove_in(user: &Path, system: &[PathBuf], id: &str) -> io::Result<()> {
    if id.is_empty() || id.contains('/') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Not a startup entry."));
    }
    let path = user.join(format!("{id}.desktop"));
    if !path.is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "There is no such startup entry of yours to remove."));
    }
    if system.iter().any(|d| d.join(format!("{id}.desktop")).exists()) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "A system startup entry cannot be removed; switch it off instead."));
    }
    std::fs::remove_file(path)
}

/// The user's autostart directory: `$XDG_CONFIG_HOME/autostart`, else `~/.config/autostart`.
pub fn user_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|c| c.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/root".into())).join(".config"))
        .join("autostart")
}

/// System autostart directories, as the compositor scans them.
pub fn system_dirs() -> Vec<PathBuf> {
    let dirs = std::env::var_os("XDG_CONFIG_DIRS").filter(|s| !s.is_empty()).unwrap_or_else(|| "/etc/xdg".into());
    std::env::split_paths(&dirs).filter(|p| p.is_absolute()).map(|p| p.join("autostart")).collect()
}

/// BL9940: whether the app `id` starts with the session.
pub fn app_starts_in(user: &Path, system: &[PathBuf], id: &str) -> bool {
    list_in(user, system).iter().any(|i| i.id == id && i.enabled)
}

/// BL9940: the top bar's Open at Login: on adds the app, or switches on the entry there is (its delay and command kept); off switches
/// it off, so Settings still lists it.
pub fn set_app_in(user: &Path, system: &[PathBuf], id: &str, name: &str, exec: &str, on: bool) -> io::Result<()> {
    if list_in(user, system).iter().any(|i| i.id == id) {
        set_enabled_in(user, system, id, on)
    } else if on {
        add_app_in(user, system, id, name, exec, 0).map(|_| ())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl9940_open_at_login_adds_the_app_once_and_keeps_its_entry_when_off() {
        let root = tempfile::tempdir().unwrap();
        let (user, system) = (root.path().join("user"), [root.path().join("system")]);
        let starts = || app_starts_in(&user, &system, "notes");
        assert!(!starts());
        set_app_in(&user, &system, "notes", "Notes", "notes %U", false).unwrap();
        assert!(!user.exists(), "switching off what was never on writes nothing");
        set_app_in(&user, &system, "notes", "Notes", "notes %U", true).unwrap();
        assert!(starts());
        let file = user.join("notes.desktop");
        std::fs::write(&file, std::fs::read_to_string(&file).unwrap() + "X-GNOME-Autostart-Delay=20\n").unwrap();
        set_app_in(&user, &system, "notes", "Notes", "notes %U", false).unwrap();
        assert!(!starts() && file.exists());
        set_app_in(&user, &system, "notes", "Notes", "notes %U", true).unwrap();
        assert!(starts() && std::fs::read_to_string(&file).unwrap().contains("Delay=20"), "the person's delay is kept");
        assert_eq!(list_in(&user, &system).len(), 1);
    }
}
