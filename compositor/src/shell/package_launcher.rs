//! App launcher: resolves app_ids to executables via .desktop files and spawns them directly.
//!
//! Previously used `sankasi-open --run APP_ID` which does not exist in Sankasi OS (FB21).
//! Now parses `/usr/share/applications/*.desktop` and the workspace `apps/*/sankasi-*.desktop`
//! to find the Exec line for a given app_id, then spawns the binary directly.
//!
//! The launcher overlay (org.sankasi.launcher) is still toggled through the shared helper;
//! only regular app launching goes through the .desktop resolver.

use super::package_surfaces::{self as ps, Surface};

/// Package id of the launcher.
pub const APP_ID: &str = "org.sankasi.launcher";

/// Directories to search for .desktop files, in priority order.
const DESKTOP_SEARCH_DIRS: &[&str] = &[
    "/usr/share/applications",
    "/usr/local/share/applications",
];

/// Start the launcher if it is not running, stop it if it is (through the shared helper, so the top bar's Apps item
/// toggles the same one). Returns false only when the helper could not run.
pub fn toggle() -> bool {
    ps::toggle(Surface::Launcher)
}

/// Resolve an app_id to its Exec command by searching .desktop files.
///
/// The app_id can be either the bare name (e.g. "sankasi-files") or a
/// org.sankasi.* style id (e.g. "org.sankasi.home" → "sankasi-home").
/// Returns the full command string with field codes (%U, %F, etc.) stripped.
pub fn resolve_desktop_exec(app_id: &str) -> Option<String> {
    // Map org.sankasi.* ids to sankasi-* equivalents.
    let candidates = desktop_candidates(app_id);

    // Search installed .desktop dirs first, then workspace apps/ for dev builds.
    let mut search_dirs: Vec<std::path::PathBuf> = DESKTOP_SEARCH_DIRS
        .iter()
        .map(std::path::PathBuf::from)
        .collect();

    // Flathub apps installed by the Store
    for share in sankasi_app_discovery::flatpak_export_dirs() {
        search_dirs.push(share.join("applications"));
    }

    // Add workspace apps/ directories for development/testing.
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let workspace_root = std::path::PathBuf::from(&manifest);
        // compositor/ is one level below workspace root
        if let Some(root) = workspace_root.parent() {
            if let Ok(entries) = std::fs::read_dir(root.join("apps")) {
                for entry in entries.flatten() {
                    if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                        search_dirs.push(entry.path());
                    }
                }
            }
        }
    }

    for dir in &search_dirs {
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
            let content = match std::fs::read_to_string(&path) {
                Ok(c) => c,
                Err(_) => continue,
            };
            // Check if this .desktop file matches any of our candidate names.
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let matches = candidates.iter().any(|c| {
                stem.eq_ignore_ascii_case(c)
                    || content.contains(&format!("StartupWMClass={}", c))
            });
            if !matches {
                continue;
            }
            // Extract Exec= line.
            for line in content.lines() {
                let trimmed = line.trim();
                if let Some(exec) = trimmed.strip_prefix("Exec=") {
                    let exec = exec.trim();
                    if !exec.is_empty() {
                        return Some(strip_field_codes(exec));
                    }
                }
            }
        }
    }
    None
}

/// Whether the Home app (the bottom Ask Sankasi composer, `org.sankasi.home`) is installed. Sankasi OS does not ship it, and asking
/// `open_app` for it anyway logged "FB21: no .desktop file found" on every Super tap, Super+Escape and Ctrl+Space.
pub fn home_available() -> bool {
    #[cfg(test)]
    if let Some(v) = HOME_FOR_TESTS.with(|c| c.get()) {
        return v;
    }
    resolve_desktop_exec("org.sankasi.home").is_some()
}

#[cfg(test)]
thread_local! {
    static HOME_FOR_TESTS: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Tests: pretend the Home app is (or is not) installed on this thread; None goes back to looking.
#[cfg(test)]
pub fn set_home_available_for_tests(v: Option<bool>) {
    HOME_FOR_TESTS.with(|c| c.set(v));
}

/// Generate candidate .desktop file stems for an app_id.
fn desktop_candidates(app_id: &str) -> Vec<String> {
    let mut candidates = Vec::new();
    // Direct match: "sankasi-files" → "sankasi-files"
    candidates.push(app_id.to_string());
    // org.sankasi.X → sankasi-X
    if let Some(suffix) = app_id.strip_prefix("org.sankasi.") {
        candidates.push(format!("sankasi-{}", suffix));
    }
    // Also try without prefix dots: org.sankasi.notification-centre → sankasi-notifications
    // (some apps have slightly different naming)
    candidates
}

/// The app ids the key bindings asked for since the last call: the Terminal (`pending_terminal_launch`: Ctrl+Alt+T,
/// Super+T) and whatever `pending_app_launch` names (Super+E: Files). WN6: `pending_app_launch` was set by the key
/// path and never read, so Super+E opened nothing. Clears both.
pub fn take_pending_launches(state: &mut crate::state::CompositorState) -> Vec<String> {
    let mut v = Vec::new();
    if std::mem::take(&mut state.pending_terminal_launch) {
        v.push("org.sankasi.terminal".to_string());
    }
    if let Some(id) = state.pending_app_launch.take() {
        v.push(id);
    }
    v
}

/// Strip freedesktop field codes (%U, %F, %u, %f, %i, %c, %k, %%) from an Exec value.
pub(crate) fn strip_field_codes(exec: &str) -> String {
    let mut result = String::with_capacity(exec.len());
    let mut chars = exec.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '%' {
            match chars.peek() {
                Some('U') | Some('F') | Some('u') | Some('f') | Some('i')
                | Some('c') | Some('k') => {
                    chars.next(); // consume the field code letter
                }
                Some('%') => {
                    result.push('%');
                    chars.next();
                }
                _ => {
                    result.push(ch);
                }
            }
        } else {
            result.push(ch);
        }
    }
    result.trim().to_string()
}

/// Open a specific app by resolving its .desktop Exec and spawning directly.
/// Returns true when the process was spawned successfully.
pub fn open_app(app_id: &str) -> bool {
    open_app_in(app_id, None)
}

/// BL5595: `~/Desktop` when it exists, else the home directory: where "Open Terminal Here" on the desktop starts.
pub fn desktop_dir() -> Option<std::path::PathBuf> {
    Some(desktop_dir_of(std::path::Path::new(&std::env::var_os("HOME")?)))
}

/// `desktop_dir` for a given home directory.
pub fn desktop_dir_of(home: &std::path::Path) -> std::path::PathBuf {
    let desk = home.join("Desktop");
    if desk.is_dir() { desk } else { home.to_path_buf() }
}

/// BL5595: the command that launches `exec` (a .desktop Exec line) in `dir`, with the Wayland environment inherited.
pub fn exec_command(exec: &str, dir: Option<&std::path::Path>) -> Option<std::process::Command> {
    let parts: Vec<&str> = exec.split_whitespace().collect();
    if parts.is_empty() {
        return None;
    }
    let mut cmd = std::process::Command::new(parts[0]);
    if parts.len() > 1 {
        cmd.args(&parts[1..]);
    }
    cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    for k in ["WAYLAND_DISPLAY", "DISPLAY", "XDG_RUNTIME_DIR", "HOME", "PATH"] {
        if let Ok(v) = std::env::var(k) {
            cmd.env(k, v);
        }
    }
    Some(cmd)
}

/// `open_app`, starting the app in `dir` (BL5595).
pub fn open_app_in(app_id: &str, dir: Option<&std::path::Path>) -> bool {
    // BL4357: the login screen and the installer kiosk run as the greeter user, whose shell is nologin ("This account is currently not available"
    // in a loop): a terminal there is the live image's root terminal over the installer, or none at all.
    if is_terminal_app(app_id) && std::env::var_os("SANKASI_GREETER_MODE").is_some() {
        return match kiosk_terminal(std::path::Path::new(KIOSK_TERMINAL_WRAPPER).exists()) {
            KioskTerminal::Root(wrapper) => spawn_kiosk_terminal(wrapper),
            KioskTerminal::None => {
                tracing::info!("BL4357: no terminal on this login screen (no root terminal wrapper on this system)");
                false
            }
        };
    }
    // Overlay surfaces are still managed through the shared helper.
    if app_id.eq_ignore_ascii_case(APP_ID) {
        return ps::open_if_closed(Surface::Launcher);
    }
    if app_id.eq_ignore_ascii_case(Surface::NotificationCentre.app_id()) {
        return ps::open_if_closed(Surface::NotificationCentre);
    }
    if app_id.eq_ignore_ascii_case(Surface::Overview.app_id()) {
        return ps::open_if_closed(Surface::Overview);
    }

    // BL9790: a Sankasi web app (YouTube, Teams) launches single-instance in its own Chrome profile.
    // A second launch raises the running window through the activation request instead of spawning a
    // new browser instance (the owner's "open again it runs new instance"). The browser holds the
    // debounce lock for its lifetime, so this matches the engine-app single-instance shape.
    if let Some(web) = sankasi_app_discovery::webapps::by_id(app_id) {
        use sankasi_app_discovery::webapps::Launch;
        return match sankasi_app_discovery::webapps::launch_from_env(web) {
            Launch::Raised | Launch::Spawned => true,
            Launch::NoBrowser => {
                tracing::error!(app_id = %app_id, "BL9790: no browser installed for web app");
                false
            }
        };
    }

    // Resolve via .desktop file.
    let exec = match resolve_desktop_exec(app_id) {
        Some(e) => e,
        None => {
            tracing::error!(app_id = %app_id, "FB21: no .desktop file found for app_id");
            return false;
        }
    };

    let Some(mut cmd) = exec_command(&exec, dir) else {
        tracing::error!(app_id = %app_id, "FB21: empty Exec in .desktop file");
        return false;
    };

    match cmd.spawn() {
        Ok(_child) => {
            tracing::info!(app_id = %app_id, exec = %exec, "launched app via .desktop Exec");
            true
        }
        Err(e) => {
            tracing::error!(app_id = %app_id, exec = %exec, error = %e, "FB21: failed to spawn app from .desktop");
            false
        }
    }
}

/// BL3583: launch sankasi-settings with SANKASI_SETTINGS_PANEL set so it opens
/// directly to the requested pane (wallpaper, displays, etc.). Returns true
/// when the process was spawned successfully.
pub fn open_settings_panel(panel: &str) -> bool {
    let exec = match resolve_desktop_exec("sankasi-settings") {
        Some(e) => e,
        None => {
            tracing::error!("BL3583: no .desktop file found for sankasi-settings");
            return false;
        }
    };

    let parts: Vec<&str> = exec.split_whitespace().collect();
    if parts.is_empty() {
        tracing::error!("BL3583: empty Exec in sankasi-settings .desktop file");
        return false;
    }

    let mut cmd = std::process::Command::new(parts[0]);
    if parts.len() > 1 {
        cmd.args(&parts[1..]);
    }
    cmd.stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());

    // Inherit environment so the child can connect to Wayland.
    for k in ["WAYLAND_DISPLAY", "DISPLAY", "XDG_RUNTIME_DIR", "HOME", "PATH"] {
        if let Ok(v) = std::env::var(k) {
            cmd.env(k, v);
        }
    }
    // BL3583: set SANKASI_SETTINGS_PANEL so Settings opens the right pane.
    cmd.env("SANKASI_SETTINGS_PANEL", panel);

    match cmd.spawn() {
        Ok(_child) => {
            tracing::info!(panel = %panel, "BL3583: launched sankasi-settings with panel env");
            true
        }
        Err(e) => {
            tracing::error!(panel = %panel, error = %e, "BL3583: failed to spawn sankasi-settings");
            false
        }
    }
}

#[cfg(test)]
mod bl5595_tests {
    /// BL5595: "Open Terminal Here" starts in ~/Desktop (the home directory when there is none), and the spawned command carries that directory.
    #[test]
    fn bl5595_the_terminal_starts_in_the_desktop_folder() {
        let tmp = std::env::temp_dir().join(format!("bl5595-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        assert_eq!(super::desktop_dir_of(&tmp), tmp, "no Desktop folder: the home directory");
        std::fs::create_dir_all(tmp.join("Desktop")).unwrap();
        let dir = super::desktop_dir_of(&tmp);
        assert_eq!(dir, tmp.join("Desktop"), "with a Desktop folder: ~/Desktop");
        let cmd = super::exec_command("/usr/bin/sankasi-terminal %U", Some(&dir)).unwrap();
        assert_eq!(cmd.get_current_dir(), Some(dir.as_path()), "the terminal command starts in ~/Desktop");
        assert!(super::exec_command("   ", Some(&dir)).is_none(), "an empty Exec spawns nothing");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn wn6_pending_launches_are_drained_once() {
        use crate::state::{CompositorState, OutputConfig};
        let mut state = CompositorState::new(OutputConfig {
            name: "T".into(),
            physical_size: (800, 600),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        assert!(take_pending_launches(&mut state).is_empty());
        state.pending_terminal_launch = true;
        state.pending_app_launch = Some("org.sankasi.files".into());
        assert_eq!(take_pending_launches(&mut state), vec!["org.sankasi.terminal".to_string(), "org.sankasi.files".to_string()]);
        assert!(take_pending_launches(&mut state).is_empty(), "taken");
        // org.sankasi.files resolves to the Files launcher
        assert!(desktop_candidates("org.sankasi.files").contains(&"sankasi-files".to_string()));
    }

    use super::*;

    #[test]
    fn the_launcher_is_always_the_package() {
        use crate::config::LayoutConfig;
        use crate::shell::package_surfaces::Surface;
        for layout in [
            serde_json::json!({"schema": 1}),
            serde_json::json!({"schema": 1, "app_grid": {"use_package_launcher": false}}),
        ] {
            let l: LayoutConfig = serde_json::from_value(layout).unwrap();
            assert!(Surface::Launcher.enabled_in(&l));
        }
        assert_eq!(super::APP_ID, Surface::Launcher.app_id());
    }

    #[test]
    fn strip_field_codes_removes_percent_tokens() {
        assert_eq!(strip_field_codes("sankasi-files %U"), "sankasi-files");
        assert_eq!(strip_field_codes("sankasi-terminal"), "sankasi-terminal");
        assert_eq!(strip_field_codes("/usr/bin/app %F %U"), "/usr/bin/app");
        assert_eq!(strip_field_codes("app %%literal"), "app %literal");
        assert_eq!(strip_field_codes("app %i %c %k"), "app");
    }

    #[test]
    fn desktop_candidates_maps_the_app_id_to_sankasi() {
        let c = desktop_candidates("org.sankasi.home");
        assert!(c.contains(&"org.sankasi.home".to_string()));
        assert!(c.contains(&"sankasi-home".to_string()));
    }

    #[test]
    fn desktop_candidates_preserves_bare_names() {
        let c = desktop_candidates("sankasi-files");
        assert!(c.contains(&"sankasi-files".to_string()));
    }

    #[test]
    fn resolve_finds_workspace_desktop_files() {
        // This test works in the workspace where apps/*/sankasi-*.desktop exist.
        // In CI or installed systems, /usr/share/applications would be used instead.
        let exec = resolve_desktop_exec("sankasi-files");
        assert!(
            exec.is_some(),
            "should resolve sankasi-files from workspace apps/files/sankasi-files.desktop"
        );
        let exec = exec.unwrap();
        assert!(
            exec.contains("sankasi-files"),
            "resolved exec should contain 'sankasi-files', got: {}",
            exec
        );
    }

    #[test]
    fn resolve_maps_the_terminal_id_to_sankasi_terminal() {
        let exec = resolve_desktop_exec("org.sankasi.terminal");
        assert!(
            exec.is_some(),
            "should resolve org.sankasi.terminal → sankasi-terminal"
        );
        assert!(exec.unwrap().contains("sankasi-terminal"));
    }

    #[test]
    fn resolve_returns_none_for_unknown_app() {
        let exec = resolve_desktop_exec("com.nonexistent.app");
        assert!(exec.is_none());
    }
}


/// BL4357: the root terminal of the installer kiosk (a live-image file; the installed system has none).
pub const KIOSK_TERMINAL_WRAPPER: &str = "/usr/libexec/sankasi/installer-terminal";

#[derive(Debug, PartialEq, Eq)]
pub enum KioskTerminal {
    /// start the terminal as root through the one sudo rule of the live image
    Root(&'static str),
    /// no usable shell for this user: offer no terminal
    None,
}

/// Whether `app_id` is the Terminal.
pub fn is_terminal_app(app_id: &str) -> bool {
    matches!(app_id, "org.sankasi.terminal" | "sankasi-terminal") || app_id.ends_with(".terminal")
}

/// BL4357: what Ctrl+Alt+T gives on a login screen or kiosk: the root terminal when the wrapper exists, otherwise nothing (never the greeter user's nologin shell).
pub fn kiosk_terminal(wrapper_exists: bool) -> KioskTerminal {
    if wrapper_exists { KioskTerminal::Root(KIOSK_TERMINAL_WRAPPER) } else { KioskTerminal::None }
}

/// BL4357: the file the compositor creates to ask the kiosk's session script for the root terminal. The compositor runs with no-new-privileges (OR12), under
/// which `sudo` refuses to start (found in QEMU: the compositor said it started the terminal and sudo never ran), so it cannot start the root terminal itself:
/// the session script, which is not confined, watches for this file and starts the wrapper through its sudo rule.
pub const ROOT_TERMINAL_REQUEST: &str = "open-root-terminal";

/// Ask for the root terminal by creating the request file in `dir` (the compositor's runtime directory `sankasi`). True when the request was made.
pub fn request_root_terminal(dir: &std::path::Path) -> bool {
    std::fs::create_dir_all(dir).is_ok() && std::fs::write(dir.join(ROOT_TERMINAL_REQUEST), b"1").is_ok()
}

fn spawn_kiosk_terminal(wrapper: &str) -> bool {
    let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR") else {
        tracing::error!("BL4357: no XDG_RUNTIME_DIR: cannot ask for the root terminal");
        return false;
    };
    let ok = request_root_terminal(&std::path::Path::new(&rt).join("sankasi"));
    tracing::info!(wrapper, ok, "BL4357: root terminal requested from the session script");
    ok
}

#[cfg(test)]
mod bl4357_tests {
    use super::*;

    #[test]
    fn a_kiosk_terminal_is_the_root_wrapper_or_nothing() {
        assert_eq!(kiosk_terminal(true), KioskTerminal::Root("/usr/libexec/sankasi/installer-terminal"));
        assert_eq!(kiosk_terminal(false), KioskTerminal::None, "an installed system's login screen offers no terminal (its user has no shell)");
    }

    #[test]
    fn the_root_terminal_is_asked_for_through_a_file_the_session_script_watches() {
        let dir = std::env::temp_dir().join(format!("sk-root-term-{}", std::process::id())).join("sankasi");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        assert!(!dir.join(ROOT_TERMINAL_REQUEST).exists());
        assert!(request_root_terminal(&dir), "the request is made (the directory is created)");
        assert!(dir.join(ROOT_TERMINAL_REQUEST).exists());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn the_terminal_app_ids_are_recognised() {
        assert!(is_terminal_app("org.sankasi.terminal") && is_terminal_app("sankasi-terminal"));
        assert!(!is_terminal_app("sankasi-files") && !is_terminal_app("org.sankasi.launcher"));
    }
}
