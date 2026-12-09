// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! Real Flatpak support through the `flatpak` command, always in the user's own installation (`--user`), so no
//! administrator password is needed: Flathub is added as a user remote, its AppStream is refreshed by flatpak itself,
//! installs and removals stream their percentage, and an app's permissions are read from the remote before install.

use crate::store_core::flatpak::{FlatpakError, FlatpakResult};
use std::io::Read;
use std::process::{Command, Stdio};

pub const FLATHUB_REMOTE: &str = "flathub";
pub const FLATHUB_REPO_URL: &str = "https://dl.flathub.org/repo/flathub.flatpakrepo";

/// Is the `flatpak` command there at all?
pub fn available() -> bool {
    Command::new("flatpak").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// Add Flathub as a user remote when it is not one already. Idempotent.
pub fn ensure_flathub() -> FlatpakResult<()> {
    run(&["remote-add", "--user", "--if-not-exists", FLATHUB_REMOTE, FLATHUB_REPO_URL]).map(|_| ())
}

/// Ask flatpak to refresh the remote's AppStream (it writes `appstream.xml.gz` under the user installation).
pub fn update_appstream() -> FlatpakResult<()> {
    run(&["update", "--user", "--appstream", FLATHUB_REMOTE]).map(|_| ())
}

/// Where flatpak keeps the refreshed AppStream of the Flathub user remote.
pub fn appstream_path() -> std::path::PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|_| std::env::var("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|_| std::path::PathBuf::from("/tmp"));
    base.join("flatpak/appstream").join(FLATHUB_REMOTE).join("x86_64/active/appstream.xml.gz")
}

/// The ids of the apps installed in the user installation.
pub fn installed_app_ids() -> Vec<String> {
    run(&["list", "--user", "--app", "--columns=application"])
        .map(|out| out.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
        .unwrap_or_default()
}

/// `application<TAB>name<TAB>version` for each app of the user installation (empty when flatpak is missing).
pub fn installed_apps_listing() -> String {
    run(&["list", "--user", "--app", "--columns=application,name,version"]).unwrap_or_default()
}

fn run(args: &[&str]) -> FlatpakResult<String> {
    let out = Command::new("flatpak")
        .args(args)
        .output()
        .map_err(|e| FlatpakError::ConnectionError(format!("flatpak: {e}")))?;
    if !out.status.success() {
        return Err(FlatpakError::classify_flatpak_output(&String::from_utf8_lossy(&out.stderr), &String::from_utf8_lossy(&out.stdout)));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Install `app_id` from Flathub (user installation), reporting every percentage flatpak prints.
pub fn install(app_id: &str, on: &dyn Fn(Option<u8>, String)) -> FlatpakResult<()> {
    ensure_flathub()?;
    stream(&["install", "--user", "-y", "--noninteractive", FLATHUB_REMOTE, app_id], "Installing", on)
}

/// Remove `app_id` from the user installation.
pub fn remove(app_id: &str, on: &dyn Fn(Option<u8>, String)) -> FlatpakResult<()> {
    stream(&["uninstall", "--user", "-y", "--noninteractive", app_id], "Removing", on)
}

/// BL2325: Update `app_id` to the latest version available in its remote.
pub fn update(app_id: &str, on: &dyn Fn(Option<u8>, String)) -> FlatpakResult<()> {
    stream(&["update", "--user", "-y", "--noninteractive", app_id], "Updating", on)
}

fn stream(args: &[&str], verb: &str, on: &dyn Fn(Option<u8>, String)) -> FlatpakResult<()> {
    let mut child = Command::new("flatpak")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| FlatpakError::ConnectionError(format!("flatpak: {e}")))?;
    // Both pipes must be drained together: diagnostics can fill stderr while
    // stdout is still open. Callbacks stay on the caller's thread.
    let (tx, rx) = std::sync::mpsc::sync_channel(16);
    let readers = [
        drain_output(child.stdout.take().expect("piped stdout"), 0, tx.clone()),
        drain_output(child.stderr.take().expect("piped stderr"), 1, tx.clone()),
    ];
    drop(tx);
    let mut diagnostic = [Vec::new(), Vec::new()];
    let mut lines = [Vec::new(), Vec::new()];
    let mut read_error = None;
    for message in rx {
        match message {
            Ok((which, bytes)) => {
                append_tail(&mut diagnostic[which], &bytes, 64 * 1024);
                let mut start = 0;
                for (i, byte) in bytes.iter().enumerate() {
                    if *byte == b'\r' || *byte == b'\n' {
                        append_tail(&mut lines[which], &bytes[start..i], 4096);
                        report_line(&mut lines[which], verb, on);
                        start = i + 1;
                    }
                }
                append_tail(&mut lines[which], &bytes[start..], 4096);
            }
            Err(error) => read_error = Some(error),
        }
    }
    for reader in readers {
        let _ = reader.join();
    }
    for line in &mut lines {
        report_line(line, verb, on);
    }
    let all = String::from_utf8_lossy(&diagnostic[0]);
    let err = String::from_utf8_lossy(&diagnostic[1]);
    let status = child
        .wait()
        .map_err(|e| FlatpakError::ConnectionError(format!("flatpak wait: {e}")))?;
    if !status.success() {
        return Err(FlatpakError::classify_flatpak_output(&err, &all));
    }
    if let Some(error) = read_error {
        return Err(FlatpakError::ConnectionError(error));
    }
    on(Some(100), "Finished".into());
    Ok(())
}

type OutputChunk = Result<(usize, Vec<u8>), String>;
fn drain_output<R: Read + Send + 'static>(
    mut pipe: R,
    which: usize,
    tx: std::sync::mpsc::SyncSender<OutputChunk>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut bytes = [0; 2048];
        loop {
            match pipe.read(&mut bytes) {
                Ok(0) => break,
                Ok(n) => {
                    if tx.send(Ok((which, bytes[..n].to_vec()))).is_err() {
                        break;
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    let _ = tx.send(Err(format!("flatpak output: {error}")));
                    break;
                }
            }
        }
    })
}
fn append_tail(buffer: &mut Vec<u8>, bytes: &[u8], limit: usize) {
    buffer.extend_from_slice(bytes);
    if buffer.len() > limit {
        buffer.drain(..buffer.len() - limit);
    }
}
fn report_line(line: &mut Vec<u8>, verb: &str, on: &dyn Fn(Option<u8>, String)) {
    if let Some(percent) = parse_percent(&String::from_utf8_lossy(line)) {
        on(Some(percent), verb.to_string());
    }
    line.clear();
}

/// The last "NN%" in a line of flatpak's progress output ("Installing… ████ 45%"), 0..=100.
pub fn parse_percent(line: &str) -> Option<u8> {
    let idx = line.rfind('%')?;
    let digits: String = line[..idx].chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
    digits.parse::<u16>().ok().filter(|p| *p <= 100).map(|p| p as u8)
}

/// The permissions an app asks for, read from the remote's metadata before install, as plain sentences.
pub fn permissions(app_id: &str) -> FlatpakResult<Vec<String>> {
    let out = run(&["remote-info", "--user", "--show-permissions", FLATHUB_REMOTE, app_id])?;
    Ok(describe_permissions(&out))
}

/// Turn flatpak's `[Context]` key file into readable lines; unknown entries are shown as they are.
pub fn describe_permissions(keyfile: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut section = String::new();
    for line in keyfile.lines() {
        let line = line.trim();
        if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = s.to_string();
            continue;
        }
        let Some((key, val)) = line.split_once('=') else { continue };
        let items: Vec<&str> = val.split(';').map(str::trim).filter(|v| !v.is_empty()).collect();
        if section != "Context" {
            continue;
        }
        for item in items {
            let (neg, item) = match item.strip_prefix('!') {
                Some(i) => (true, i),
                None => (false, item),
            };
            if neg {
                continue;
            }
            let text = match (key, item) {
                ("shared", "network") => "Network access".to_string(),
                ("shared", "ipc") => "Shares memory with other apps (IPC)".to_string(),
                ("sockets", "x11") | ("sockets", "fallback-x11") => "Shows windows through X11".to_string(),
                ("sockets", "wayland") => "Shows windows through Wayland".to_string(),
                ("sockets", "pulseaudio") => "Plays and records sound".to_string(),
                ("sockets", "session-bus") => "Talks to every app on your session bus".to_string(),
                ("sockets", "system-bus") => "Talks to system services".to_string(),
                ("sockets", "ssh-auth") => "Uses your SSH keys".to_string(),
                ("sockets", "gpg-agent") => "Uses your GPG keys".to_string(),
                ("sockets", "cups") => "Prints".to_string(),
                ("devices", "all") => "Access to all devices".to_string(),
                ("devices", "dri") => "Uses the graphics card".to_string(),
                ("devices", d) => format!("Device access: {d}"),
                ("filesystems", "host") | ("filesystems", "host-os") | ("filesystems", "host-etc") => "Access to all your files".to_string(),
                ("filesystems", "home") => "Access to your home folder".to_string(),
                ("filesystems", f) => format!("Access to folder: {f}"),
                ("features", "devel") => "Debugging features (ptrace)".to_string(),
                (k, i) => format!("{k}: {i}"),
            };
            if !out.contains(&text) {
                out.push(text);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages_come_out_of_flatpaks_progress_lines() {
        assert_eq!(parse_percent("Installing… ████████▏   45%  1.2 MB/s"), Some(45));
        assert_eq!(parse_percent("Installing 100%"), Some(100));
        assert_eq!(parse_percent("Looking for matches…"), None);
        assert_eq!(parse_percent("Installing 250%"), None);
    }

    #[test]
    fn permissions_read_as_plain_sentences() {
        let kf = "[Context]\nshared=network;ipc;\nsockets=x11;wayland;pulseaudio;\nfilesystems=home;xdg-download;!host;\ndevices=dri;\n\n[Session Bus Policy]\norg.x=talk\n";
        let p = describe_permissions(kf);
        assert!(p.contains(&"Network access".to_string()));
        assert!(p.contains(&"Access to your home folder".to_string()));
        assert!(p.contains(&"Access to folder: xdg-download".to_string()));
        assert!(!p.iter().any(|l| l.contains("all your files")), "a negated entry is not a permission");
        assert!(!p.iter().any(|l| l.contains("org.x")), "only the Context section is described");
    }
}
