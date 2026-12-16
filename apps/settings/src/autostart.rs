#![allow(dead_code)] // the Startup panel (BL573) is the caller
//! BL655: enable/disable of XDG autostart entries, persisted in the desktop files themselves (the compositor's
//! `autostart.rs` reads them at session start): switching an entry off writes `Hidden=true` into the user's copy
//! (`~/.config/autostart/<id>.desktop`, made from the system entry if there is none yet), switching it on removes the
//! key again. The settings UI (BL573) calls `set_enabled`.
//! The files are read and written by `sankasi_app_discovery::autostart`, shared with the top bar (BL9940); here are this user's
//! folders (through `tenv`, which the tests set).

pub use sankasi_app_discovery::autostart::{AutostartItem, MAX_DELAY_SECS, add_app_in, add_custom_delayed_in, add_custom_in, list_in, remove_in, set_enabled_in, with_hidden, write_entry};
use std::io;
use std::path::{Path, PathBuf};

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

/// `list_in` for this user.
pub fn list() -> Vec<AutostartItem> {
    list_in(&user_dir(), &system_dirs())
}

/// `set_enabled_in` for this user.
pub fn set_enabled(id: &str, enabled: bool) -> io::Result<()> {
    set_enabled_in(&user_dir(), &system_dirs(), id, enabled)
}

pub fn add_custom(name: &str, command: &str) -> io::Result<PathBuf> {
    add_custom_in(&user_dir(), &system_dirs(), name, command)
}

pub fn add_custom_delayed(name: &str, command: &str, delay_secs: u32) -> io::Result<PathBuf> {
    add_custom_delayed_in(&user_dir(), &system_dirs(), name, command, delay_secs)
}

pub fn remove(id: &str) -> io::Result<()> {
    remove_in(&user_dir(), &system_dirs(), id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_app_discovery::autostart::{desktop_key, is_hidden};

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
    use sankasi_app_discovery::autostart::{desktop_key, is_hidden};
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
