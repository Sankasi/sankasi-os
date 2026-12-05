//! BL577: real pane clicks and MIME storage, without a separate test-only setter.
use crate::{default_apps as apps, desktop_config as dc, panels::hits::Act};

fn environment() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.path().join("config"));
    crate::tenv::set_var("XDG_DATA_HOME", dir.path().join("data"));
    crate::tenv::set_var("XDG_DATA_DIRS", dir.path().join("system"));
    crate::tenv::set_var("XDG_CURRENT_DESKTOP", "Sankasi:GNOME");
    std::fs::create_dir_all(dir.path().join("config")).unwrap();
    let desktop = dir.path().join("data/applications");
    std::fs::create_dir_all(&desktop).unwrap();
    let mimes = "x-scheme-handler/http;x-scheme-handler/https;text/html;x-scheme-handler/mailto;text/calendar;audio/mpeg;video/mp4;image/jpeg;";
    for (id, name) in [("aaa.desktop", "Aaa"), ("bbb.desktop", "Bbb")] {
        std::fs::write(desktop.join(id), format!("[Desktop Entry]\nType=Application\nName={name}\nExec=/bin/false\nMimeType={mimes}\n")).unwrap();
    }
    dir
}

#[test]
fn bl577_real_drawn_rows_write_live_mime_defaults_for_every_required_category() {
    let dir = environment();
    let path = dir.path().join("config/mimeapps.list");
    std::fs::write(&path, "[Default Applications]\napplication/x-unrelated=keep.desktop;fallback.desktop;\n[Added Associations]\napplication/x-unrelated=keep.desktop;\n").unwrap();
    let mut state = crate::pane_clicks::open("Default Apps");
    for mime in [
        "x-scheme-handler/http",
        "x-scheme-handler/mailto",
        "text/calendar",
        "audio/mpeg",
        "video/mp4",
        "image/jpeg",
    ] {
        crate::pane_clicks::redraw(&state);
        assert!(crate::pane_clicks::click(
            &mut state,
            &Act::DefaultApp(mime.into())
        ));
        let selected = dc::load().default_apps[mime].clone();
        assert_eq!(
            apps::read_mimeapps_list().get(mime),
            Some(&selected),
            "the actual row click must persist the XDG default, not only the Settings mirror"
        );
        assert_eq!(apps::get_default_app(mime), Some(selected.clone()));
        if mime == "x-scheme-handler/http" {
            for alias in ["x-scheme-handler/https", "text/html"] {
                assert_eq!(apps::read_mimeapps_list().get(alias), Some(&selected));
                assert_eq!(dc::load().default_apps.get(alias), Some(&selected));
            }
        }
    }
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains("application/x-unrelated=keep.desktop;fallback.desktop;"));
    assert!(text.contains("[Added Associations]\napplication/x-unrelated=keep.desktop;"));
}

#[test]
fn bl577_external_user_mime_edits_override_the_private_settings_mirror_immediately() {
    let dir = environment();
    dc::update(|c| {
        c.default_apps
            .insert("image/jpeg".into(), "old-private.desktop".into());
    })
    .unwrap();
    let path = dir.path().join("config/mimeapps.list");
    std::fs::write(
        &path,
        "[Default Applications]\nimage/jpeg=aaa.desktop;bbb.desktop;\n",
    )
    .unwrap();
    assert_eq!(
        apps::get_default_app("image/jpeg").as_deref(),
        Some("aaa.desktop")
    );
    std::fs::write(
        &path,
        "[Default Applications]\nimage/jpeg=bbb.desktop;aaa.desktop;\n",
    )
    .unwrap();
    assert_eq!(
        apps::get_default_app("image/jpeg").as_deref(),
        Some("bbb.desktop")
    );
}

#[test]
fn bl577_desktop_specific_user_defaults_precede_the_generic_user_file() {
    let dir = environment();
    std::fs::write(
        dir.path().join("config/mimeapps.list"),
        "[Default Applications]\nimage/jpeg=aaa.desktop;\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("config/gnome-mimeapps.list"),
        "[Default Applications]\nimage/jpeg=bbb.desktop;\n",
    )
    .unwrap();
    assert_eq!(
        apps::get_default_app("image/jpeg").as_deref(),
        Some("bbb.desktop")
    );
    std::fs::write(
        dir.path().join("config/sankasi-mimeapps.list"),
        "[Default Applications]\nimage/jpeg=aaa.desktop;\n",
    )
    .unwrap();
    assert_eq!(
        apps::get_default_app("image/jpeg").as_deref(),
        Some("aaa.desktop")
    );
    apps::set_default_app("image/jpeg", "bbb.desktop").unwrap();
    assert_eq!(
        apps::get_default_app("image/jpeg").as_deref(),
        Some("bbb.desktop")
    );
    for name in [
        "mimeapps.list",
        "sankasi-mimeapps.list",
        "gnome-mimeapps.list",
    ] {
        assert!(
            std::fs::read_to_string(dir.path().join("config").join(name))
                .unwrap()
                .contains("image/jpeg=bbb.desktop")
        );
    }
}

#[test]
fn bl577_a_failed_mime_write_cannot_publish_a_false_private_default() {
    let dir = environment();
    dc::update(|c| {
        c.default_apps
            .insert("image/jpeg".into(), "aaa.desktop".into());
    })
    .unwrap();
    let path = dir.path().join("config/sankasi/desktop.json");
    let before = std::fs::read(&path).unwrap();
    std::fs::create_dir(dir.path().join("config/mimeapps.list")).unwrap();
    assert!(apps::set_default_app("image/jpeg", "bbb.desktop").is_err());
    assert!(
        std::fs::read(path).unwrap() == before,
        "failed XDG writes must not change the Settings default"
    );
}

#[test]
fn bl577_a_failed_private_write_restores_the_original_mime_file_bytes() {
    let dir = environment();
    let path = dir.path().join("config/mimeapps.list");
    let original = b"# preserve exact bytes\n[Default Applications]\nimage/jpeg=aaa.desktop;\n";
    std::fs::write(&path, original).unwrap();
    std::fs::create_dir_all(dir.path().join("config/sankasi/desktop.json")).unwrap();
    assert!(apps::set_default_app("image/jpeg", "bbb.desktop").is_err());
    assert_eq!(std::fs::read(path).unwrap(), original);
}

#[test]
fn bl577_readonly_desktop_override_rolls_back_an_already_written_generic_file() {
    use std::os::unix::fs::PermissionsExt;
    let dir = environment();
    let generic = dir.path().join("config/mimeapps.list");
    let specific = dir.path().join("config/sankasi-mimeapps.list");
    let original = b"# exact original\n[Default Applications]\nimage/jpeg=aaa.desktop;\n";
    std::fs::write(&generic, original).unwrap();
    std::fs::write(&specific, original).unwrap();
    std::fs::set_permissions(&specific, std::fs::Permissions::from_mode(0o444)).unwrap();
    assert!(apps::set_default_app("image/jpeg", "bbb.desktop").is_err());
    assert_eq!(std::fs::read(generic).unwrap(), original);
    assert_eq!(std::fs::read(&specific).unwrap(), original);
    assert!(!dir.path().join("config/sankasi/desktop.json").exists());
    std::fs::set_permissions(specific, std::fs::Permissions::from_mode(0o644)).unwrap();
}

#[test]
fn bl577_invalid_mime_or_desktop_ids_cannot_inject_extra_defaults() {
    let dir = environment();
    for (mime, id) in [
        ("image/jpeg\ntext/plain", "aaa.desktop"),
        ("image/jpeg", "aaa.desktop;bbb.desktop"),
        ("image/jpeg", "aaa.desktop\ntext/plain=bbb.desktop"),
    ] {
        assert!(apps::set_default_app(mime, id).is_err());
    }
    assert!(!dir.path().join("config/mimeapps.list").exists());
    assert!(!dir.path().join("config/sankasi/desktop.json").exists());
}
