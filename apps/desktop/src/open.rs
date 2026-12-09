//! Opening, trashing and renaming: thin calls, the same ones Files makes.
//!
//! * open: the default handler through `xdg-open` (Files' `open_with_default` falls back to exactly this when no .desktop
//!   handler matches; it is not a reusable crate, so this is the thin call the row allows).
//! * trash: `gio trash`, the freedesktop trash Files' trash implements (BL671) so the item shows up in Files' Trash.
//! * test seam: `SANKASI_DESKTOP_OPEN_LOG=<file>` appends "open <path>" / "trash <path>" lines instead of starting anything,
//!   so a headless test can assert the request without launching an application.

use std::io::Write;
use std::path::Path;

fn log_request(verb: &str, path: &Path) -> bool {
    let Some(log) = std::env::var_os("SANKASI_DESKTOP_OPEN_LOG") else { return false };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log) {
        let _ = writeln!(f, "{verb} {}", path.display());
    }
    true
}

/// Open `path` with its default application (a folder opens in Files).
pub fn open(path: &Path) {
    if log_request("open", path) {
        return;
    }
    let _ = std::process::Command::new("xdg-open")
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// BL4949: launch an installed application by name (the weather card's one clear setup
/// action). The test seam logs "launch <app>" instead of starting anything.
pub fn launch(app: &str) {
    if log_request("launch", std::path::Path::new(app)) {
        return;
    }
    let _ = std::process::Command::new(app)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// Move `path` to the trash.
pub fn trash(path: &Path) {
    if log_request("trash", path) {
        return;
    }
    let _ = std::process::Command::new("gio")
        .args(["trash", "--"])
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// Rename `from` to `new_name` in its own folder. Refuses empty names, path separators and an existing target.
pub fn rename(from: &Path, new_name: &str) -> Result<std::path::PathBuf, String> {
    let name = new_name.trim();
    if name.is_empty() || name.contains('/') || name == "." || name == ".." {
        return Err("not a valid name".into());
    }
    let to = from.with_file_name(name);
    if to.exists() {
        return Err("a file with that name exists".into());
    }
    std::fs::rename(from, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_refuses_bad_names_and_existing_targets() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a.txt");
        std::fs::write(&a, "x").unwrap();
        std::fs::write(d.path().join("b.txt"), "y").unwrap();
        assert!(rename(&a, "").is_err());
        assert!(rename(&a, "x/y").is_err());
        assert!(rename(&a, "..").is_err());
        assert!(rename(&a, "b.txt").is_err());
        let to = rename(&a, "c.txt").unwrap();
        assert!(to.exists() && !a.exists());
    }
}
