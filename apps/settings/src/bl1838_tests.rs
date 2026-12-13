//! BL1838: Default applications by category: a chooser of installed handlers with Reset to default, written to mimeapps.list and
//! honoured by xdg-open at once.
use crate::pane_clicks::{click, open, redraw};
use crate::panels::hits::{self, Act};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const BROWSER: &str = "x-scheme-handler/http";

/// A private session: XDG folders in `dir`, two fixture browsers whose launchers record their URL.
fn fixture(dir: &Path) {
    let apps = dir.join("data/applications");
    let bin = dir.join("bin");
    std::fs::create_dir_all(&apps).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(dir.join("cfg")).unwrap();
    for (id, name) in [("aaa-browser", "Aaa Browser"), ("fixture-browser", "Fixture Browser")] {
        let script = bin.join(id);
        std::fs::write(&script, format!("#!/bin/sh\necho \"{id} $@\" >> {}/launched\n", dir.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(
            apps.join(format!("{id}.desktop")),
            format!(
                "[Desktop Entry]\nType=Application\nName={name}\nExec={} %u\nMimeType=x-scheme-handler/http;x-scheme-handler/https;text/html;\n",
                script.display()
            ),
        )
        .unwrap();
    }
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
    crate::tenv::set_var("XDG_DATA_HOME", dir.join("data"));
    crate::tenv::set_var("XDG_DATA_DIRS", dir.join("data"));
    crate::tenv::set_var("XDG_CURRENT_DESKTOP", "GNOME");
}

fn mimeapps(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("cfg/mimeapps.list")).unwrap_or_default()
}

#[test]
fn bl1838_the_chooser_lists_installed_handlers_picks_one_and_resets() {
    let dir = std::env::temp_dir().join(format!("bl1838-chooser-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    fixture(&dir);
    hits::set_note(None);
    let mut s = open("Default Apps");
    // the chooser is closed: no handler rows yet
    assert!(hits::centre_of(&Act::DefaultAppPick(BROWSER.into(), "fixture-browser.desktop".into())).is_none());
    assert!(click(&mut s, &Act::DefaultAppChooser(BROWSER.into())), "each category has a chooser control");
    redraw(&s);
    for id in ["aaa-browser.desktop", "fixture-browser.desktop"] {
        assert!(hits::centre_of(&Act::DefaultAppPick(BROWSER.into(), id.into())).is_some(), "{id} is listed");
    }
    assert!(hits::centre_of(&Act::DefaultAppReset(BROWSER.into())).is_some(), "Reset to default is offered");
    // choosing a handler writes mimeapps.list for the whole browser category
    assert!(click(&mut s, &Act::DefaultAppPick(BROWSER.into(), "fixture-browser.desktop".into())));
    let list = mimeapps(&dir);
    for mime in ["x-scheme-handler/http", "x-scheme-handler/https", "text/html"] {
        assert!(list.contains(&format!("{mime}=fixture-browser.desktop")), "{mime} in {list}");
    }
    assert_eq!(crate::default_apps::get_default_app(BROWSER).as_deref(), Some("fixture-browser.desktop"));
    redraw(&s);
    assert!(hits::centre_of(&Act::DefaultAppPick(BROWSER.into(), "fixture-browser.desktop".into())).is_none(), "the chooser closes after a choice");
    // (BL2796 added a standing 28 px reset button on a row whose app was changed: it is not the chooser's 'Reset to default' row)
    let reset = hits::all().into_iter().find(|h| h.act == Act::DefaultAppReset(BROWSER.into())).expect("the changed row has its reset button");
    assert_eq!((reset.w, reset.h), (28, 28));
    // it is a real target: a click at its centre reaches Reset (it sat under the chevron zone and every click opened the chooser instead)
    let (rx, ry) = hits::centre_of(&Act::DefaultAppReset(BROWSER.into())).unwrap();
    assert_eq!(hits::at(rx, ry), Some(Act::DefaultAppReset(BROWSER.into())));
    // Reset to default forgets the choice everywhere
    assert!(click(&mut s, &Act::DefaultAppChooser(BROWSER.into())));
    redraw(&s);
    assert!(click(&mut s, &Act::DefaultAppReset(BROWSER.into())));
    let list = mimeapps(&dir);
    for mime in ["x-scheme-handler/http", "x-scheme-handler/https", "text/html"] {
        assert!(!list.contains(&format!("{mime}=")), "{mime} still set after Reset: {list}");
    }
    assert!(!crate::desktop_config::load().default_apps.contains_key(BROWSER), "and in the private mirror");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The choice reaches the real xdg-open at once: the fixture browser is launched with the URL.
#[test]
fn bl1838_xdg_open_launches_the_browser_chosen_in_settings() {
    let dir = std::env::temp_dir().join(format!("bl1838-xdg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    fixture(&dir);
    let mut s = open("Default Apps");
    assert!(click(&mut s, &Act::DefaultAppChooser(BROWSER.into())));
    redraw(&s);
    assert!(click(&mut s, &Act::DefaultAppPick(BROWSER.into(), "fixture-browser.desktop".into())));

    let launched = dir.join("launched");
    // BL9057: its own process group, killed at the end with everything xdg-open started (the fixture browser)
    use std::os::unix::process::CommandExt;
    let mut child = std::process::Command::new("xdg-open")
        .process_group(0)
        .arg("https://example.test")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &dir)
        .env("XDG_CONFIG_HOME", dir.join("cfg"))
        .env("XDG_DATA_HOME", dir.join("data"))
        .env("XDG_DATA_DIRS", dir.join("data"))
        .env("XDG_CURRENT_DESKTOP", "GNOME")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("xdg-open is installed");
    let group = crate::external_open::GroupGuard(child.id() as i32);
    let t = std::time::Instant::now();
    while !launched.exists() && t.elapsed() < sankasi_test_timing::scaled(std::time::Duration::from_secs(15)) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    drop(group);
    let _ = child.kill();
    let _ = child.wait();
    let text = std::fs::read_to_string(&launched).unwrap_or_default();
    assert_eq!(text.trim(), "fixture-browser https://example.test", "xdg-open launched the chosen handler: {text:?}");
    // the other fixture browser was not touched
    assert!(!text.contains("aaa-browser"));
    let _ = std::fs::remove_dir_all(&dir);
}
