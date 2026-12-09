//! BL2570: launching an application that is not there. A `.desktop` entry (or a command line) whose program cannot be found gives the
//! "App Not Found" dialog instead of a silent failure. This module is the detection and the words; the dialog (centred, 400 x 200,
//! popover material, no focus theft when launched in the background) is drawn by the shell.

use crate::Action;
use std::path::{Path, PathBuf};

pub const TITLE: &str = "App Not Found";
// BL4927 (Slack #sankasi-os, 8 Dec): ONE friendly dialog — "Install" opens the Store on that app,
// "Cancel" closes it. The old "Find in Software"/"Dismiss" pair said nothing about installing.
pub const PRIMARY: &str = "Install";
pub const SECONDARY: &str = "Cancel";

/// The dialog body: "'AppName' is not installed or has been removed."
pub fn body(app_name: &str) -> String {
    format!("'{app_name}' is not installed or has been removed.")
}

/// Split an `Exec=` line into words the way the desktop entry spec asks: double quotes group, a backslash escapes inside them.
fn words(exec: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            '\\' if quoted => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The program an `Exec=` line starts: past `env` and `NAME=value` words, field codes (`%f`, `%U`...) never count.
pub fn exec_program(exec: &str) -> Option<String> {
    let mut ws = words(exec).into_iter().filter(|w| !(w.len() == 2 && w.starts_with('%')));
    let mut first = ws.next()?;
    if first == "env" {
        first = ws.next()?;
    }
    while first.contains('=') && !first.starts_with('/') && !first.starts_with('=') {
        first = ws.next()?;
    }
    Some(first)
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

/// Whether `program` can be run: an absolute or relative path must exist and be executable, a bare name must be in one of `path_dirs`.
pub fn is_installed(program: &str, path_dirs: &[PathBuf]) -> bool {
    if program.contains('/') {
        return is_executable(Path::new(program));
    }
    path_dirs.iter().any(|d| is_executable(&d.join(program)))
}

/// The directories of the `PATH` variable.
pub fn path_dirs() -> Vec<PathBuf> {
    std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default()
}

/// The line the launcher sends the compositor's launch socket to have the dialog shown: `missing-app fg|bg <name>`.
pub fn request_line(app_name: &str, foreground: bool) -> String {
    let name: String = app_name.chars().filter(|c| !c.is_control()).collect();
    format!("missing-app {} {}\n", if foreground { "fg" } else { "bg" }, name.trim())
}

/// Whether a launcher refusal (`launch_command`'s reason) says the program is not installed.
pub fn is_not_installed_reason(reason: &str) -> bool {
    reason.ends_with(" is not installed")
}

/// A launch whose program is missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingApp {
    pub app_name: String,
    pub program: String,
}

/// `Some` when the `Exec=` line `exec` of the app called `app_name` starts a program that is not installed.
pub fn check(app_name: &str, exec: &str, path_dirs: &[PathBuf]) -> Option<MissingApp> {
    let program = exec_program(exec)?;
    (!is_installed(&program, path_dirs)).then(|| MissingApp { app_name: app_name.to_string(), program })
}

/// What the dialog says and does, for the shell to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dialog {
    pub title: &'static str,
    pub body: String,
    /// The accent button and what it does.
    pub primary: (&'static str, Action),
    /// The ghost button and what it does.
    pub secondary: (&'static str, Action),
    /// A dialog raised while another window has the focus never takes it.
    pub takes_focus: bool,
}

/// The dialog for a missing app. `launched_in_foreground` is true when the launch came from a window the person is using.
pub fn dialog(m: &MissingApp, launched_in_foreground: bool) -> Dialog {
    Dialog {
        title: TITLE,
        body: body(&m.app_name),
        primary: (PRIMARY, Action::FindInSoftware { query: m.app_name.clone() }),
        secondary: (SECONDARY, Action::Dismiss),
        takes_focus: launched_in_foreground,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn bin(dir: &Path, name: &str, mode: u32) {
        let p = dir.join(name);
        std::fs::write(&p, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn the_dialog_words_are_exact() {
        assert_eq!(TITLE, "App Not Found");
        assert_eq!(body("Sound Recorder"), "'Sound Recorder' is not installed or has been removed.");
        assert_eq!((PRIMARY, SECONDARY), ("Install", "Cancel"));
    }

    #[test]
    fn exec_lines_give_their_program() {
        for (exec, want) in [
            ("gimp %U", "gimp"),
            ("/usr/bin/gimp-2.10 %F", "/usr/bin/gimp-2.10"),
            ("env GDK_BACKEND=wayland firefox %u", "firefox"),
            ("FOO=1 BAR=2 myapp --flag", "myapp"),
            ("\"/opt/My App/run\" --x %f", "/opt/My App/run"),
            ("%f vlc", "vlc"),
        ] {
            assert_eq!(exec_program(exec).as_deref(), Some(want), "{exec}");
        }
        assert_eq!(exec_program(""), None);
        assert_eq!(exec_program("   %U"), None);
    }

    #[test]
    fn a_removed_binary_is_missing_and_an_installed_one_is_not() {
        let d = tempfile::tempdir().unwrap();
        bin(d.path(), "recorder", 0o755);
        bin(d.path(), "not-executable", 0o644);
        let path = vec![d.path().to_path_buf()];
        assert_eq!(check("Sound Recorder", "recorder %f", &path), None, "installed");
        let m = check("Sound Recorder", "ghost-binary %f", &path).expect("a program that is not on PATH");
        assert_eq!(m, MissingApp { app_name: "Sound Recorder".into(), program: "ghost-binary".into() });
        assert!(check("X", "not-executable", &path).is_some(), "present but not executable counts as missing");
        // by path
        let abs = d.path().join("recorder");
        assert_eq!(check("R", &format!("{} --x", abs.display()), &[]), None);
        std::fs::remove_file(&abs).unwrap();
        assert!(check("R", &format!("{} --x", abs.display()), &[]).is_some(), "the binary was removed");
        // an entry with no command is not "missing"
        assert_eq!(check("Empty", "", &path), None);
    }

    #[test]
    fn the_launch_socket_line_and_the_launcher_reason_are_exact() {
        assert_eq!(request_line("Sound Recorder", true), "missing-app fg Sound Recorder\n");
        assert_eq!(request_line("X\ny", false), "missing-app bg Xy\n");
        assert!(is_not_installed_reason("recorder is not installed"));
        assert!(!is_not_installed_reason("it has no command to run"));
    }

    #[test]
    fn the_dialog_finds_the_app_in_software_and_does_not_steal_focus_in_the_background() {
        let m = MissingApp { app_name: "Sound Recorder".into(), program: "recorder".into() };
        let fg = dialog(&m, true);
        assert_eq!(fg.title, "App Not Found");
        assert_eq!(fg.body, "'Sound Recorder' is not installed or has been removed.");
        assert_eq!(fg.primary, ("Install", Action::FindInSoftware { query: "Sound Recorder".into() }));
        assert_eq!(fg.secondary, ("Cancel", Action::Dismiss));
        assert!(fg.takes_focus);
        assert!(!dialog(&m, false).takes_focus, "launched in the background: the focus stays where it is");
    }
}
