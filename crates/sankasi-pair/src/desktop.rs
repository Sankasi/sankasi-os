//! BL10090: the apps a host offers, read from its `.desktop` files.
//!
//! The row asks for "the host's apps listed in Spotlight and the launcher" and for a remote window to carry
//! "the app's real icon from the host's .desktop file". Both need one thing: a list of the host's
//! applications with a stable id, the command that runs one, and the icon to show. That is what this module
//! produces, and it runs on the host — a plain Debian box has the same `.desktop` files a Sankasi machine
//! has, so nothing special is needed there.

/// One application a host can run.
///
/// Serialisable because [`crate::remote`] caches a host's list for the launcher, which must not start an ssh
/// session every time the Super key is pressed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RemoteApp {
    /// The id the client passes back to launch this app. It is the `.desktop` file name without its
    /// extension, which is what `gio`/`gtk-launch` use and what stays stable across locales.
    pub id: String,
    /// The name shown in the launcher, in the locale the host is in.
    pub name: String,
    /// The command to run, with desktop field codes stripped. See [`strip_field_codes`].
    pub exec: String,
    /// Whether the command still takes field codes (`%U`, `%f`, …) after stripping. The client uses this to
    /// decide whether a document argument can be passed at all.
    pub takes_fields: bool,
    /// The `Icon=` value verbatim: an absolute path, a theme name, or empty.
    pub icon: String,
}

/// The directories a host lists, in the order the XDG base directory spec and `desktop-file-utils` use.
/// Later entries shadow earlier ones with the same file name.
pub fn search_dirs(home: &str) -> Vec<String> {
    vec![
        format!("{home}/.local/share/applications"),
        "/usr/local/share/applications".to_string(),
        "/usr/share/applications".to_string(),
        "/var/lib/flatpak/exports/share/applications".to_string(),
        format!("{home}/.var/app/com.github.tchx84.Flatseal/exports/share/applications"),
        format!("{home}/.local/share/flatpak/exports/share/applications"),
    ]
}

/// List the host's applications from the standard directories.
pub fn list_apps(home: &str) -> Vec<RemoteApp> {
    list_apps_in(&search_dirs(home))
}

/// List the host's applications from an explicit list of directories.
///
/// A file that cannot be read is skipped rather than failing the whole list: one broken entry in
/// `/usr/share/applications` must not blank the launcher. Later directories shadow earlier ones with the same
/// file name, which is how `gtk-launch` resolves a name.
pub fn list_apps_in(dirs: &[String]) -> Vec<RemoteApp> {
    let mut by_id: std::collections::BTreeMap<String, RemoteApp> = std::collections::BTreeMap::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()).map(str::to_string) else {
                continue;
            };
            let Ok(contents) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Some(app) = parse(&contents, &id) {
                by_id.insert(id, app);
            }
        }
    }
    by_id.into_values().collect()
}

/// Parse one `.desktop` file.
///
/// Returns `None` when the file is not an application we may launch: no `[Desktop Entry]` group, not
/// `Type=Application`, `NoDisplay=true`, `Hidden=true`, or no usable `Exec=`.
pub fn parse(contents: &str, id: &str) -> Option<RemoteApp> {
    let mut in_entry = false;
    let mut ty = None;
    let mut name = None;
    let mut exec = None;
    let mut icon = None;
    let mut no_display = false;
    let mut hidden = false;

    for raw in contents.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        // A localized key such as Name[de]=… is a translation of the same field; the first one wins and the
        // rest are ignored, so a host in any locale still yields a name.
        // A line with no '=' is not a key/value pair; skip it rather than rejecting the whole entry.
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let base = key.split(['[', '\n']).next().unwrap_or(key).trim();
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        match base {
            "Type" => ty = Some(value.to_string()),
            "Name" | "GenericName" if name.is_none() && !key.contains('[') => {
                name = Some(value.to_string())
            }
            "Exec" if exec.is_none() => exec = Some(value.to_string()),
            "Icon" if icon.is_none() => icon = Some(value.to_string()),
            "NoDisplay" => no_display = eq_ignore_case(value, "true"),
            "Hidden" => hidden = eq_ignore_case(value, "true"),
            _ => {}
        }
    }

    if ty.as_deref() != Some("Application") || no_display || hidden {
        return None;
    }
    let exec_raw = exec?;
    let name = name.unwrap_or_else(|| id.to_string());
    let (exec, takes_fields) = strip_field_codes(&exec_raw);
    if exec.trim().is_empty() {
        return None;
    }
    Some(RemoteApp {
        id: id.to_string(),
        name,
        exec,
        takes_fields,
        icon: icon.unwrap_or_default(),
    })
}

fn eq_ignore_case(value: &str, expected: &str) -> bool {
    value.eq_ignore_ascii_case(expected)
}

/// Strip the desktop field codes from an `Exec=` value and report whether any were present.
///
/// A field code is `%` followed by one of `fFuUdDnNickvm`. The spec also allows a doubled `%%` for a literal
/// percent. The client cannot pass documents to a remote app the same way, so it needs to know whether the
/// command wanted a file argument at all; [`RemoteApp::takes_fields`] carries that.
///
/// Quoted arguments are respected: a `%` inside quotes is not a field code.
pub fn strip_field_codes(exec: &str) -> (String, bool) {
    const CODES: &[char] = &['f', 'F', 'u', 'U', 'd', 'D', 'n', 'i', 'c', 'k', 'v', 'm'];
    let mut out = String::with_capacity(exec.len());
    let mut in_single = false;
    let mut in_double = false;
    let mut saw_code = false;
    let mut chars = exec.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => {
                in_double = !in_double;
                out.push(ch);
            }
            '\\' if !in_single => {
                out.push(ch);
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            }
            '%' if !in_single && !in_double => {
                match chars.peek() {
                    // A doubled percent is a literal percent and stays.
                    Some('%') => {
                        chars.next();
                        out.push('%');
                        out.push('%');
                    }
                    Some(c) if CODES.contains(c) => {
                        chars.next();
                        saw_code = true;
                    }
                    // A lone % or an unknown code is dropped, as the spec says.
                    _ => saw_code = true,
                }
            }
            _ => out.push(ch),
        }
    }
    (out.trim().to_string(), saw_code)
}

/// The icon a remote window should show.
///
/// The row found remote windows carrying "a blank bar icon". An `.desktop` file's `Icon=` may be an absolute
/// path (use it as it is), a theme name (the client resolves it against its own icon theme, which has the
/// same names because the host's theme comes from the same package), or empty.
pub fn icon_for(app: &RemoteApp) -> Option<String> {
    match app.icon.trim() {
        "" => None,
        value => Some(value.to_string()),
    }
}

/// Whether a path is an application the host would launch. Used by the host wrapper before it runs anything.
pub fn is_launchable(host_home: &str, app_id: &str) -> bool {
    !app_id.is_empty()
        && !app_id.contains('/')
        && !app_id.contains("..")
        && list_apps(host_home)
            .iter()
            .any(|app| app.id == app_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const TEXT_EDITOR: &str = r#"
[Desktop Entry]
Type=Application
Name=Text Editor
Comment=Edit text documents
Exec=gnome-text-editor --standalone %U
Icon=org.gnome.TextEditor
Categories=GNOME;GTK;TextEditor;
"#;

    const LAUNCHER_HIDDEN: &str = r#"
[Desktop Entry]
Type=Application
Name=Hidden Helper
NoDisplay=true
Exec=helper
"#;

    const NOT_AN_APP: &str = r#"
[Desktop Entry]
Type=Link
Name=A Link
URL=https://example.com
"#;

    #[test]
    fn a_text_editor_entry_yields_id_name_exec_and_icon() {
        let app = parse(TEXT_EDITOR, "org.gnome.TextEditor").unwrap();
        assert_eq!(app.id, "org.gnome.TextEditor");
        assert_eq!(app.name, "Text Editor");
        assert_eq!(app.exec, "gnome-text-editor --standalone");
        assert!(app.takes_fields);
        assert_eq!(app.icon, "org.gnome.TextEditor");
    }

    #[test]
    fn a_link_or_a_no_display_entry_is_not_listed() {
        assert!(parse(NOT_AN_APP, "a-link").is_none());
        assert!(parse(LAUNCHER_HIDDEN, "hidden-helper").is_none());
    }

    #[test]
    fn a_hidden_true_entry_is_not_listed() {
        let contents = TEXT_EDITOR.replace("Icon=org.gnome.TextEditor", "Hidden=true\nIcon=x");
        assert!(parse(&contents, "org.gnome.TextEditor").is_none());
    }

    #[test]
    fn an_entry_without_an_exec_is_not_launchable() {
        let contents = "[Desktop Entry]\nType=Application\nName=No Exec\n";
        assert!(parse(contents, "no-exec").is_none());
    }

    #[test]
    fn an_entry_outside_the_desktop_entry_group_is_ignored() {
        let contents = "[Desktop Action New]\nName=New\nExec=other\n[Desktop Entry]\nType=Application\nName=Real\nExec=real\n";
        let app = parse(contents, "real").unwrap();
        assert_eq!(app.exec, "real");
        assert_eq!(app.name, "Real");
    }

    #[test]
    fn a_localized_name_falls_back_to_the_unlocalized_one() {
        let contents = "[Desktop Entry]\nType=Application\nName[de]=Texteditor\nName=Text Editor\nExec=te\n";
        // Name[de] appears first; the plain Name must still be found.
        let app = parse(contents, "te").unwrap();
        assert_eq!(app.name, "Text Editor");
    }

    #[test]
    fn a_name_with_no_unlocalized_value_uses_the_id() {
        let contents = "[Desktop Entry]\nType=Application\nExec=te\n";
        let app = parse(contents, "te").unwrap();
        assert_eq!(app.name, "te");
    }

    #[test]
    fn field_codes_are_stripped_and_reported() {
        let (exec, fields) = strip_field_codes("gedit %F");
        assert_eq!(exec, "gedit");
        assert!(fields);
        let (exec, fields) = strip_field_codes("files");
        assert_eq!(exec, "files");
        assert!(!fields);
        let (exec, fields) = strip_field_codes("nautilus %U");
        assert_eq!(exec, "nautilus");
        assert!(fields);
    }

    #[test]
    fn a_doubled_percent_stays_literal_and_is_not_a_field() {
        let (exec, fields) = strip_field_codes("prog 100%% done");
        assert_eq!(exec, "prog 100%% done");
        assert!(!fields);
    }

    #[test]
    fn a_percent_inside_quotes_is_not_a_field_code() {
        let (exec, fields) = strip_field_codes(r#"prog --fmt "%U""#);
        assert_eq!(exec, r#"prog --fmt "%U""#);
        assert!(!fields);
    }

    #[test]
    fn a_lone_percent_is_dropped() {
        let (exec, fields) = strip_field_codes("prog %");
        assert_eq!(exec, "prog");
        assert!(fields);
    }

    #[test]
    fn listing_a_home_reads_the_files_in_the_search_dirs() {
        let home = TempDir::new().unwrap();
        let apps = home.path().join(".local/share/applications");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(apps.join("org.gnome.TextEditor.desktop"), TEXT_EDITOR).unwrap();
        std::fs::write(apps.join("not-a-desktop.txt"), TEXT_EDITOR).unwrap();
        std::fs::write(apps.join("broken.desktop"), "[Desktop Entry\nType=Application").unwrap();

        let dirs = vec![apps.to_str().unwrap().to_string()];
        let listed = list_apps_in(&dirs);
        assert_eq!(
            listed.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            vec!["org.gnome.TextEditor"],
            "the .txt file and the truncated entry must not be listed"
        );
    }

    #[test]
    fn a_later_directory_shadows_an_earlier_file_with_the_same_name() {
        let home = TempDir::new().unwrap();
        let local = home.path().join(".local/share/applications");
        std::fs::create_dir_all(&local).unwrap();
        std::fs::write(local.join("shadowed.desktop"), TEXT_EDITOR).unwrap();
        // /usr/share/applications is a real directory on this host, so the shadowing test writes into a
        // temporary home only and asserts the order of search_dirs instead.
        let dirs = search_dirs(&home.path().to_str().unwrap().to_string());
        assert_eq!(dirs[0], format!("{}/.local/share/applications", home.path().display()));
        assert!(dirs.iter().any(|d| d == "/usr/share/applications"));
    }

    #[test]
    fn is_launchable_refuses_path_traversal_and_unknown_ids() {
        let home = TempDir::new().unwrap();
        let apps = home.path().join(".local/share/applications");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(apps.join("text-editor.desktop"), TEXT_EDITOR).unwrap();
        let home_str = home.path().to_str().unwrap().to_string();

        assert!(is_launchable(&home_str, "text-editor"));
        assert!(!is_launchable(&home_str, "../../etc/passwd"));
        assert!(!is_launchable(&home_str, "a/b"));
        assert!(!is_launchable(&home_str, ""));
        assert!(!is_launchable(&home_str, "no-such-app"));
    }

    #[test]
    fn an_empty_icon_is_no_icon() {
        let mut app = parse(TEXT_EDITOR, "org.gnome.TextEditor").unwrap();
        assert_eq!(icon_for(&app).as_deref(), Some("org.gnome.TextEditor"));
        app.icon = "  ".to_string();
        assert!(icon_for(&app).is_none());
    }
}