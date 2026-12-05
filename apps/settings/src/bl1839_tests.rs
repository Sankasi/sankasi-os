//! BL1839: Startup applications: add from the installed apps or by command with a 0 to 60 s delay, switch, and remove only what
//! the person added. (The compositor honouring the delay is tested in compositor/src/autostart.rs, through this same API.)
use crate::pane_clicks::{click, open, redraw};
use crate::panels::hits::{self, Act};

fn session(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bl1839-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("cfg/autostart")).unwrap();
    std::fs::create_dir_all(dir.join("sys/autostart")).unwrap();
    std::fs::create_dir_all(dir.join("data/applications")).unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
    crate::tenv::set_var("XDG_CONFIG_DIRS", dir.join("sys"));
    crate::tenv::set_var("XDG_DATA_HOME", dir.join("data"));
    crate::tenv::set_var("XDG_DATA_DIRS", dir.join("data"));
    dir
}

fn type_into(field: usize, text: &str) {
    crate::panels::startup::focus(field);
    for ch in text.chars() {
        assert!(crate::panels::startup::typing(ch));
    }
}

#[test]
fn bl1839_add_by_command_with_a_delay_from_the_installed_apps_and_remove_only_your_own() {
    let dir = session("ui");
    std::fs::write(dir.join("sys/autostart/vendor.desktop"), "[Desktop Entry]\nType=Application\nName=Vendor Thing\nExec=vendor-thing\n").unwrap();
    std::fs::write(dir.join("data/applications/fixture.desktop"), "[Desktop Entry]\nType=Application\nName=Fixture App\nExec=fixture-app %u\n").unwrap();
    let mut s = open("Startup");

    // a custom command with a 2 s delay, through the editor
    assert!(click(&mut s, &Act::StartupAdd));
    type_into(0, "Fixture command");
    type_into(1, "/bin/true");
    type_into(2, "2");
    redraw(&s);
    assert!(click(&mut s, &Act::StartupSave));
    let custom = crate::autostart::list().into_iter().find(|i| i.name == "Fixture command").expect("the custom entry is listed");
    assert_eq!(custom.delay_secs, 2);
    assert!(custom.user_created && custom.enabled);
    let text = std::fs::read_to_string(&custom.path).unwrap();
    assert!(text.contains("X-GNOME-Autostart-Delay=2"), "{text}");

    // the delay is 0 to 60: more is refused with the reason and nothing is written
    redraw(&s);
    assert!(click(&mut s, &Act::StartupAdd));
    type_into(0, "Too slow");
    type_into(1, "/bin/true");
    type_into(2, "61");
    assert!(crate::panels::startup::save().is_err());
    assert!(!crate::autostart::list().iter().any(|i| i.name == "Too slow"));
    crate::panels::startup::cancel();

    // an installed app, from the list
    redraw(&s);
    assert!(click(&mut s, &Act::StartupAddApp));
    redraw(&s);
    assert!(click(&mut s, &Act::StartupPickApp("fixture.desktop".into())));
    let app = crate::autostart::list().into_iter().find(|i| i.id == "fixture").expect("the installed app is listed");
    assert!(app.user_created && app.exec.starts_with("fixture-app"));

    // Remove: offered for the entries the person made, not for a system one
    redraw(&s);
    assert!(hits::centre_of(&Act::StartupRemove(custom.id.clone())).is_some());
    assert!(hits::centre_of(&Act::StartupRemove("fixture".into())).is_some());
    assert!(hits::centre_of(&Act::StartupRemove("vendor".into())).is_none(), "a system entry has no Remove");
    assert!(hits::perform(&Act::StartupRemove("vendor".into())).is_err(), "and it is refused if asked");
    assert!(click(&mut s, &Act::StartupRemove(custom.id.clone())));
    assert!(!crate::autostart::list().iter().any(|i| i.id == custom.id), "removed from the list and from disk");
    assert!(!custom.path.exists());
    // a system entry still switches off
    redraw(&s);
    assert!(click(&mut s, &Act::Autostart("vendor".into())));
    assert!(!crate::autostart::list().into_iter().find(|i| i.id == "vendor").unwrap().enabled);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bl1839_an_installed_app_that_already_starts_is_not_added_twice() {
    let dir = session("dup");
    std::fs::write(dir.join("data/applications/fixture.desktop"), "[Desktop Entry]\nType=Application\nName=Fixture App\nExec=fixture-app\n").unwrap();
    crate::panels::startup::add_app("fixture.desktop").unwrap();
    assert!(crate::panels::startup::add_app("fixture.desktop").is_err());
    assert!(crate::panels::startup::add_app("nothing.desktop").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
