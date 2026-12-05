//! BL2273: toggling an application in Autostart writes the real XDG autostart files (the fixtures under tests/fixtures/autostart are
//! what the compositor's session start reads in its own test, compositor/tests/bl2273_autostart.rs): the toggled entry gets a user
//! copy with Hidden=true, the others are left alone, and the list the pane shows says the same.
use crate::autostart;
use std::path::Path;

fn fixtures() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/autostart")
}

#[test]
fn bl2273_toggling_an_entry_off_writes_the_user_copy_the_session_start_reads() {
    let dir = std::env::temp_dir().join(format!("bl2273-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (user, system) = (dir.join("config/autostart"), dir.join("etc/autostart"));
    std::fs::create_dir_all(&system).unwrap();
    for e in std::fs::read_dir(fixtures().join("system")).unwrap().flatten() {
        std::fs::copy(e.path(), system.join(e.file_name())).unwrap();
    }
    let sys = [system.clone()];
    let on = |id: &str| autostart::list_in(&user, &sys).into_iter().find(|i| i.id == id).map(|i| i.enabled);
    assert_eq!(on("a-enabled"), Some(true));
    assert_eq!(on("b-toggled"), Some(true));
    // the pane switches B off
    autostart::set_enabled_in(&user, &sys, "b-toggled", false).unwrap();
    assert_eq!(on("b-toggled"), Some(false), "the pane's list follows the files");
    assert_eq!(on("a-enabled"), Some(true));
    // the files on disk: exactly one user copy, and it is the fixture the compositor test launches from
    let mut written: Vec<_> = std::fs::read_dir(&user).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    written.sort();
    assert_eq!(written, ["b-toggled.desktop"], "only the toggled entry is written");
    assert_eq!(std::fs::read_to_string(user.join("b-toggled.desktop")).unwrap(), std::fs::read_to_string(fixtures().join("user/b-toggled.desktop")).unwrap());
    // the system entries are untouched
    for e in std::fs::read_dir(fixtures().join("system")).unwrap().flatten() {
        assert_eq!(std::fs::read_to_string(system.join(e.file_name())).unwrap(), std::fs::read_to_string(e.path()).unwrap());
    }
    // and back on: the user copy no longer hides it
    autostart::set_enabled_in(&user, &sys, "b-toggled", true).unwrap();
    assert_eq!(on("b-toggled"), Some(true));
    let _ = std::fs::remove_dir_all(&dir);
}
