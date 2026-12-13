#![allow(dead_code)] // the Startup panel (BL573) is the caller
//! BL655: enable/disable of XDG autostart entries, persisted in the desktop files themselves (the compositor's
//! `autostart.rs` reads them at session start): switching an entry off writes `Hidden=true` into the user's copy
//! (`~/.config/autostart/<id>.desktop`, made from the system entry if there is none yet), switching it on removes the
//! key again. The settings UI (BL573) calls `set_enabled`.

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

/// The user's autostart directory: `$XDG_CONFIG_HOME/autostart`, else `~/.config/autostart`.
pub fn user_dir() -> PathBuf {
    crate::tenv::var("XDG_CONFIG_HOME")
        .ok().filter(|c| Path::new(c).is_absolute())
        .map(|c| PathBuf::from(c).join("autostart"))
        .unwrap_or_else(|| PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/root".into())).join(".config/autostart"))
}

/// System autostart directories, as the compositor scans them.
pub fn system_dirs() -> Vec<PathBuf> {
    let dirs = crate::tenv::var("XDG_CONFIG_DIRS").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/etc/xdg".into());
    std::env::split_paths(&dirs).filter(|p| p.is_absolute()).map(|p| p.join("autostart")).collect()
}

fn desktop_key(text: &str, key: &str) -> Option<String> {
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

fn is_hidden(text: &str) -> bool {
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

/// `list_in` for this user.
pub fn list() -> Vec<AutostartItem> {
    list_in(&user_dir(), &system_dirs())
}

/// `set_enabled_in` for this user.
pub fn set_enabled(id: &str, enabled: bool) -> io::Result<()> {
    set_enabled_in(&user_dir(), &system_dirs(), id, enabled)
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

pub fn add_custom(name: &str, command: &str) -> io::Result<PathBuf> {
    add_custom_in(&user_dir(), &system_dirs(), name, command)
}

pub fn add_custom_delayed(name: &str, command: &str, delay_secs: u32) -> io::Result<PathBuf> {
    add_custom_delayed_in(&user_dir(), &system_dirs(), name, command, delay_secs)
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

pub fn remove(id: &str) -> io::Result<()> {
    remove_in(&user_dir(), &system_dirs(), id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs(tag: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("bl655-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (u, s) = (root.join("user"), root.join("system"));
        std::fs::create_dir_all(&u).unwrap();
        std::fs::create_dir_all(&s).unwrap();
        (u, s)
    }

    const ENTRY: &str = "[Desktop Entry]\nType=Application\nName=Sync\nExec=/usr/bin/sync-tool --quiet\n# keep me\nX-Custom=1\n\n[Desktop Action x]\nName=Other\n";

    #[test]
    fn bl655_off_writes_hidden_true_and_on_removes_it_in_the_users_file() {
        let (u, s) = dirs("roundtrip");
        std::fs::write(u.join("sync.desktop"), ENTRY).unwrap();
        // off
        set_enabled_in(&u, &[s.clone()], "sync", false).unwrap();
        let t = std::fs::read_to_string(u.join("sync.desktop")).unwrap();
        assert_eq!(t.matches("Hidden=true").count(), 1, "{t}");
        assert!(t.contains("# keep me") && t.contains("X-Custom=1") && t.contains("[Desktop Action x]\nName=Other"));
        // the Hidden key is inside [Desktop Entry], before the next section
        assert!(t.find("Hidden=true").unwrap() < t.find("[Desktop Action x]").unwrap());
        assert!(!list_in(&u, &[s.clone()])[0].enabled);
        // off twice does not duplicate
        set_enabled_in(&u, &[s.clone()], "sync", false).unwrap();
        assert_eq!(std::fs::read_to_string(u.join("sync.desktop")).unwrap().matches("Hidden").count(), 1);
        // on
        set_enabled_in(&u, &[s.clone()], "sync", true).unwrap();
        let t = std::fs::read_to_string(u.join("sync.desktop")).unwrap();
        assert!(!t.contains("Hidden"), "{t}");
        assert!(t.contains("Exec=/usr/bin/sync-tool --quiet") && t.contains("X-Custom=1"));
        assert!(list_in(&u, &[s])[0].enabled);
    }

    #[test]
    fn bl655_turning_off_a_system_entry_makes_a_user_copy_and_on_restores_it() {
        let (u, s) = dirs("system");
        std::fs::write(s.join("vpn.desktop"), ENTRY.replace("Sync", "VPN")).unwrap();
        let items = list_in(&u, &[s.clone()]);
        assert_eq!((items.len(), items[0].enabled, items[0].name.as_str()), (1, true, "VPN"));
        // on while already on through the system entry: nothing written
        set_enabled_in(&u, &[s.clone()], "vpn", true).unwrap();
        assert!(!u.join("vpn.desktop").exists());
        // off: a user copy with Hidden=true; the system file is untouched
        set_enabled_in(&u, &[s.clone()], "vpn", false).unwrap();
        assert!(std::fs::read_to_string(u.join("vpn.desktop")).unwrap().contains("Hidden=true"));
        assert!(!std::fs::read_to_string(s.join("vpn.desktop")).unwrap().contains("Hidden"));
        let items = list_in(&u, &[s.clone()]);
        assert_eq!(items.len(), 1, "the user's copy shadows the system entry");
        assert!(!items[0].enabled);
        // on again
        set_enabled_in(&u, &[s.clone()], "vpn", true).unwrap();
        assert!(list_in(&u, &[s])[0].enabled);
    }

    #[test]
    fn bl655_a_hidden_system_entry_can_be_turned_on_by_the_user() {
        let (u, s) = dirs("hiddensys");
        std::fs::write(s.join("old.desktop"), format!("{ENTRY}").replace("Type=Application\n", "Type=Application\nHidden=true\n")).unwrap();
        assert!(!list_in(&u, &[s.clone()])[0].enabled);
        set_enabled_in(&u, &[s.clone()], "old", true).unwrap();
        assert!(list_in(&u, &[s])[0].enabled);
    }

    #[test]
    fn bl655_unknown_entry_is_an_error_and_the_compositor_reads_the_result() {
        let (u, s) = dirs("unknown");
        assert!(set_enabled_in(&u, &[s.clone()], "nothing", false).is_err());
        // what we write is what the compositor's parser understands: Hidden=true (case-insensitive true)
        std::fs::write(u.join("a.desktop"), ENTRY).unwrap();
        set_enabled_in(&u, &[s], "a", false).unwrap();
        let t = std::fs::read_to_string(u.join("a.desktop")).unwrap();
        assert_eq!(desktop_key(&t, "Hidden").as_deref(), Some("true"));
    }

    #[test]
    fn bl655_with_hidden_keeps_files_without_a_trailing_newline_and_with_the_key_in_the_middle() {
        let t = with_hidden("[Desktop Entry]\nName=A\nHidden=false\nExec=a", true);
        assert_eq!(t, "[Desktop Entry]\nName=A\nExec=a\nHidden=true\n");
        assert_eq!(with_hidden(&t, false), "[Desktop Entry]\nName=A\nExec=a\n");
    }
}

#[cfg(test)]
mod bl573_tests {
    use super::*;
    #[test]
    fn bl573_custom_entries_preserve_commands_and_never_replace_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let (user, system) = (dir.path().join("user"), dir.path().join("system"));
        std::fs::create_dir_all(&system).unwrap();
        let original = "[Desktop Entry]\nName=Existing\nExec=existing\n";
        std::fs::write(system.join("sankasi-custom-1.desktop"), original).unwrap();
        let command = r#"/usr/bin/helper --title "my task" --path '/a/b'"#;
        let a = add_custom_in(&user, &[system.clone()], "../../Custom", command).unwrap();
        let b = add_custom_in(&user, &[system.clone()], "../../Custom", command).unwrap();
        assert_ne!(a, b);
        assert_eq!(a.parent(), Some(user.as_path()));
        assert_eq!(a.file_name().unwrap(), "sankasi-custom-2.desktop");
        assert_eq!(std::fs::read_to_string(system.join("sankasi-custom-1.desktop")).unwrap(), original);
        let items = list_in(&user, &[]);
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|i| i.name == "../../Custom" && i.exec == command && i.enabled));
        for (name, cmd) in [("", "app"), ("name", " "), ("evil\nHidden=true", "app"), ("name", "app\nHidden=true"), ("name", "app\0evil")] {
            assert_eq!(add_custom_in(&user, &[], name, cmd).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        }
        assert_eq!(list_in(&user, &[]).len(), 2);
    }
}

#[cfg(test)]
#[test]
fn bl573_xdg_directories_match_session_lookup() {
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("HOME", dir.path());
    for value in ["", "relative"] {
        crate::tenv::set_var("XDG_CONFIG_HOME", value);
        assert_eq!(user_dir(), dir.path().join(".config/autostart"));
    }
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.path().join("config"));
    assert_eq!(user_dir(), dir.path().join("config/autostart"));
    crate::tenv::set_var("XDG_CONFIG_DIRS", "/one:relative:/two");
    assert_eq!(system_dirs(), vec![PathBuf::from("/one/autostart"), PathBuf::from("/two/autostart")]);
    crate::tenv::set_var("XDG_CONFIG_DIRS", "");
    assert_eq!(system_dirs(), vec![PathBuf::from("/etc/xdg/autostart")]);
    crate::tenv::remove_var("HOME");
    crate::tenv::remove_var("XDG_CONFIG_HOME");
    crate::tenv::remove_var("XDG_CONFIG_DIRS");
}

#[cfg(test)]
mod bl573_followup_tests {
    use super::*;
    #[test]
    fn hidden_only_overrides_stay_disabled_and_reenable_from_the_first_system_directory() {
        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("user");
        let first = root.path().join("first");
        let second = root.path().join("second");
        for p in [&user, &first, &second] {
            std::fs::create_dir_all(p).unwrap();
        }
        let base="[Desktop Entry]\nType=Application\nName=System sync\nExec=/usr/bin/sync-tool --quiet\nX-Keep=yes\n";
        std::fs::write(first.join("sync.desktop"), base).unwrap();
        std::fs::write(
            second.join("sync.desktop"),
            base.replace("sync-tool", "wrong-command"),
        )
        .unwrap();
        std::fs::write(user.join("sync.desktop"), "[Desktop Entry]\nHidden=true\n").unwrap();
        let dirs = [first.clone(), second];
        let items = list_in(&user, &dirs);
        assert_eq!(items.len(), 1);
        assert!(!items[0].enabled);
        assert_eq!(items[0].exec, "/usr/bin/sync-tool --quiet");
        assert_eq!(items[0].name, "System sync");
        set_enabled_in(&user, &dirs, "sync", true).unwrap();
        assert!(list_in(&user, &dirs)[0].enabled);
        assert_eq!(
            std::fs::read_to_string(user.join("sync.desktop")).unwrap(),
            base
        );
        assert_eq!(
            std::fs::read_to_string(first.join("sync.desktop")).unwrap(),
            base
        );
    }
}

#[cfg(test)]
mod bl573_override_tests {
    use super::*;
    #[test]
    fn bl573_hidden_only_override_is_listed_off_and_enable_restores_a_command() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("user");
        let system = dir.path().join("system");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&system).unwrap();
        let entry="[Desktop Entry]\nType=Application\nName=Masked Sync\nExec=/usr/bin/masked --quiet\nOnlyShowIn=Sankasi;GNOME;\nX-Sankasi-Phase=Late\n";
        std::fs::write(system.join("masked.desktop"), entry).unwrap();
        let mask="[Desktop Entry]\nHidden=true\n# user comment\nX-User=retained\n[Desktop Action extra]\nExec=/bin/false\n";
        let path = user.join("masked.desktop");
        std::fs::write(&path, mask).unwrap();
        let items = list_in(&user, &[system.clone()]);
        assert_eq!(items.len(), 1);
        assert!(
            !items[0].enabled,
            "the session's Hidden-only override must not look enabled"
        );
        assert_eq!(items[0].name, "Masked Sync");
        assert_eq!(items[0].exec, "/usr/bin/masked --quiet");
        assert_eq!(items[0].path, path);
        set_enabled_in(&user, &[system.clone()], "masked", true).unwrap();
        let enabled = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            desktop_key(&enabled, "Exec").as_deref(),
            Some("/usr/bin/masked --quiet")
        );
        assert_eq!(
            desktop_key(&enabled, "Name").as_deref(),
            Some("Masked Sync")
        );
        assert_eq!(
            desktop_key(&enabled, "Type").as_deref(),
            Some("Application")
        );
        assert!(
            enabled.contains("# user comment")
                && enabled.contains("X-User=retained")
                && enabled.contains("[Desktop Action extra]\nExec=/bin/false")
        );
        assert_eq!(
            desktop_key(&enabled, "OnlyShowIn").as_deref(),
            Some("Sankasi;GNOME;")
        );
        assert_eq!(
            desktop_key(&enabled, "X-Sankasi-Phase").as_deref(),
            Some("Late")
        );
        assert!(!is_hidden(&enabled));
        assert!(list_in(&user, &[system.clone()])[0].enabled);
        assert_eq!(
            std::fs::read_to_string(system.join("masked.desktop")).unwrap(),
            entry
        );
        set_enabled_in(&user, &[system.clone()], "masked", false).unwrap();
        assert!(!list_in(&user, &[system])[0].enabled);
    }
    #[test]
    fn bl573_invalid_user_entry_still_masks_a_system_program() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("user");
        let system = dir.path().join("system");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&system).unwrap();
        std::fs::write(
            system.join("masked.desktop"),
            "[Desktop Entry]\nName=System\nExec=/bin/false\n",
        )
        .unwrap();
        std::fs::write(
            user.join("masked.desktop"),
            "[Desktop Entry]\nName=No command\n",
        )
        .unwrap();
        assert!(
            list_in(&user, &[system]).is_empty(),
            "invalid higher-priority files must not make the masked system entry appear enabled"
        );
    }
}
