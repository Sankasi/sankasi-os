//! BL1798: the sankasi-text package: the launcher entry is visible, handles text/plain, and is the default for it.
use std::path::{Path, PathBuf};
use std::process::Command;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn desktop() -> String {
    std::fs::read_to_string(crate_dir().join("sankasi-text.desktop")).unwrap()
}

#[test]
fn the_desktop_file_is_visible_lists_text_plain_and_opens_a_file_argument() {
    let text = desktop();
    assert!(!text.lines().any(|l| l.trim_start().starts_with("NoDisplay")), "no NoDisplay line:\n{text}");
    assert!(text.lines().any(|l| l.starts_with("MimeType=") && l.contains("text/plain")), "lists text/plain");
    assert!(text.lines().any(|l| l.trim() == "Exec=/usr/bin/sankasi-text %f"), "Exec=/usr/bin/sankasi-text %f (every Sankasi entry names its program by absolute path; sankasi-app-discovery checks it)");
    assert!(text.lines().any(|l| l.trim() == "Type=Application"));
}

#[test]
fn the_deb_ships_the_desktop_file_and_the_default_handler() {
    let script = std::fs::read_to_string(crate_dir().join("../../image/build-deb.sh")).unwrap();
    let start = script.find("=== Packaging sankasi-text ===").expect("the sankasi-text stanza");
    let block = &script[start..start + script[start..].find("build_dbgsym \"sankasi-text\"").expect("end of the stanza")];
    assert!(block.contains("apps/text/sankasi-text.desktop\" \"$STG/usr/share/applications/"), "the desktop file is packaged");
    assert!(block.contains("apps/text/mimeapps.list\" \"$STG/etc/xdg/mimeapps.list"), "the default-handler list is packaged");
    assert!(!block.contains("NoDisplay"), "the package text does not say the launcher entry is hidden");
}

#[test]
fn xdg_mime_resolves_text_plain_to_the_editor_with_the_shipped_files() {
    if Command::new("xdg-mime").arg("--version").output().is_err() {
        eprintln!("SKIPPED: xdg-mime is not installed on this host");
        return;
    }
    // the layout the deb installs: /usr/share/applications/sankasi-text.desktop and /etc/xdg/mimeapps.list
    let root = tempfile::tempdir().unwrap();
    let apps = root.path().join("usr/share/applications");
    let etc = root.path().join("etc/xdg");
    std::fs::create_dir_all(&apps).unwrap();
    std::fs::create_dir_all(&etc).unwrap();
    std::fs::copy(crate_dir().join("sankasi-text.desktop"), apps.join("sankasi-text.desktop")).unwrap();
    std::fs::copy(crate_dir().join("mimeapps.list"), etc.join("mimeapps.list")).unwrap();
    let home = root.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let out = Command::new("xdg-mime")
        .args(["query", "default", "text/plain"])
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_CONFIG_DIRS", &etc.parent().unwrap())
        .env("XDG_DATA_DIRS", root.path().join("usr/share"))
        .env_remove("XDG_CURRENT_DESKTOP")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "sankasi-text.desktop", "{}", String::from_utf8_lossy(&out.stderr));
    let _ = Path::new("");
}
