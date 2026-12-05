//! The Settings producer and the real session consumer must agree on startup.
#[path = "../../apps/settings/src/autostart.rs"]
mod settings_autostart;
#[path = "../../apps/settings/src/tenv.rs"]
mod tenv;
use sankasi_compositor::autostart as session;
use std::{
    ffi::OsString,
    time::{Duration, Instant},
};

struct Environment(Vec<(&'static str, Option<OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (name, value) in &self.0 {
            if let Some(value) = value {
                std::env::set_var(name, value);
            } else {
                std::env::remove_var(name);
            }
        }
    }
}
#[test]
fn bl573_settings_filters_and_custom_command_reach_the_real_session_launcher() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config");
    let system = root.path().join("system");
    let user = config.join("autostart");
    let system_entries = system.join("autostart");
    std::fs::create_dir_all(&system_entries).unwrap();
    let _environment = Environment(
        ["XDG_CONFIG_HOME", "XDG_CONFIG_DIRS"]
            .into_iter()
            .map(|name| (name, std::env::var_os(name)))
            .collect(),
    );
    std::env::set_var("XDG_CONFIG_HOME", &config);
    std::env::set_var("XDG_CONFIG_DIRS", &system);
    let script = root.path().join("record startup.sh");
    let marker = root.path().join("launched");
    std::fs::write(
        &script,
        "printf '%s %s %s %s\\n' \"$$\" \"$PPID\" \"$#\" \"$1\" >>\"$2\"\n",
    )
    .unwrap();
    let command = |name: &str| {
        format!(
            "/bin/sh \"{}\" \"{name}\" \"{}\" %f %U",
            script.display(),
            marker.display()
        )
    };
    let mut originals = Vec::new();
    for (id, filter) in [
        ("allow", "OnlyShowIn=GNOME;"),
        ("deny", "NotShowIn=Sankasi;GNOME;"),
    ] {
        let text = format!("[Desktop Entry]\nType=Application\nName={id}\nExec={}\n{filter}\n# metadata stays\nX-Custom=yes\n", command(id));
        let path = system_entries.join(format!("{id}.desktop"));
        std::fs::write(&path, &text).unwrap();
        originals.push((path, text));
    }
    let initial = settings_autostart::list_in(&user, &[system_entries.clone()]);
    assert!(
        initial.iter().all(|item| !item.enabled),
        "Settings must agree with the session's desktop filters"
    );
    assert_eq!(session::launch_autostart_entries(), 0);
    assert!(!marker.exists());
    for id in ["allow", "deny"] {
        settings_autostart::set_enabled_in(&user, &[system_entries.clone()], id, true).unwrap();
    }
    let custom = settings_autostart::add_custom_in(
        &user,
        &[system_entries.clone()],
        "Custom recorder",
        &command("custom  task"),
    )
    .unwrap();
    assert!(
        !marker.exists(),
        "Settings must save commands without executing them"
    );
    let entries = session::collect_autostart_entries();
    assert_eq!(entries.len(), 3);
    assert!(entries.iter().all(|entry| entry.should_launch()));
    assert_eq!(session::launch_autostart_entries(), 3);
    let deadline = Instant::now() + Duration::from_secs(3);
    let lines = loop {
        let text = std::fs::read_to_string(&marker).unwrap_or_default();
        if text.lines().count() == 3 {
            break text;
        }
        assert!(
            Instant::now() < deadline,
            "actual startup processes did not finish: {text}"
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    let mut labels = Vec::new();
    for line in lines.lines() {
        let mut words = line.splitn(4, ' ');
        let pid: u32 = words.next().unwrap().parse().unwrap();
        let parent: u32 = words.next().unwrap().parse().unwrap();
        assert_eq!(
            words.next().unwrap(),
            "2",
            "file field codes must not become arguments"
        );
        labels.push(words.next().unwrap());
        // The launcher may exec its command or use an outer sh. Reap only
        // the direct child identified by our private fixture's process chain.
        let child = if parent == std::process::id() {
            pid
        } else {
            parent
        };
        let mut status = 0;
        assert_eq!(
            unsafe { libc::waitpid(child as i32, &mut status, 0) },
            child as i32
        );
        assert!(libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0);
    }
    labels.sort_unstable();
    assert_eq!(labels, ["allow", "custom  task", "deny"]);
    for id in [
        "allow",
        "deny",
        custom.file_stem().unwrap().to_str().unwrap(),
    ] {
        settings_autostart::set_enabled_in(&user, &[system_entries.clone()], id, false).unwrap();
    }
    assert_eq!(session::launch_autostart_entries(), 0);
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), lines);
    for (path, text) in originals {
        assert_eq!(std::fs::read_to_string(path).unwrap(), text);
    }
}
