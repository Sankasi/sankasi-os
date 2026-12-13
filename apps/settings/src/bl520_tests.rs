//! Real Settings controls -> MIME files -> real xdg-utils -> private recorder.
use crate::{default_apps as apps, desktop_config as dc, panels::hits::Act};
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

const TYPES: &str = "x-scheme-handler/http;x-scheme-handler/https;text/html;application/xhtml+xml;x-scheme-handler/mailto;message/rfc822;text/calendar;application/ics;x-scheme-handler/webcal;audio/mpeg;audio/flac;audio/ogg;audio/x-wav;image/jpeg;image/png;image/webp;";
struct Fixture {
    dir: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        for part in [
            "config/sankasi",
            "data/applications",
            "system",
            "bin",
            "home",
        ] {
            fs::create_dir_all(dir.path().join(part)).unwrap();
        }
        for (key, part) in [
            ("XDG_CONFIG_HOME", "config"),
            ("XDG_DATA_HOME", "data"),
            ("XDG_DATA_DIRS", "system"),
            ("XDG_CONFIG_DIRS", "system"),
            ("HOME", "home"),
        ] {
            crate::tenv::set_var(key, dir.path().join(part));
        }
        crate::tenv::set_var("XDG_CURRENT_DESKTOP", "Sankasi:GNOME");
        let recorder = dir.path().join("bin/record-open");
        fs::write(
            &recorder,
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$BL520_RECORD\"\n",
        )
        .unwrap();
        fs::set_permissions(&recorder, fs::Permissions::from_mode(0o700)).unwrap();
        for (id, name) in [("aaa.desktop", "Aaa"), ("bbb.desktop", "Bbb")] {
            fs::write(dir.path().join("data/applications").join(id),format!("[Desktop Entry]\nType=Application\nName={name}\nExec={} {id} %u\nMimeType={TYPES}\n",recorder.display())).unwrap();
        }
        fs::write(dir.path().join("config/mimeapps.list"),"[Default Applications]\nx-scheme-handler/http=bbb.desktop;\nx-scheme-handler/mailto=bbb.desktop;\naudio/mpeg=bbb.desktop;\nimage/jpeg=bbb.desktop;\ntext/calendar=bbb.desktop;\naudio/aac=unrelated-music.desktop;\nimage/gif=unrelated-photo.desktop;\napplication/pdf=pdf.desktop;\n[Added Associations]\napplication/pdf=pdf.desktop;\n").unwrap();
        Self { dir }
    }
    fn path(&self, relative: &str) -> std::path::PathBuf {
        self.dir.path().join(relative)
    }
    fn command(&self, program: &str) -> Command {
        let mut command = Command::new("timeout");
        // BL9005: NOT --foreground: xdg-open hands text files to a handler (LibreOffice on a build host) that keeps the stdout pipe open
        // after `timeout` kills xdg-open, so `.output()` waited for ever and the whole suite hung. Without --foreground `timeout` signals the
        // whole process group, and -k makes sure.
        command.args(["-k", "2s", "15s", program]);
        for (key, part) in [
            ("HOME", "home"),
            ("XDG_CONFIG_HOME", "config"),
            ("XDG_DATA_HOME", "data"),
            ("XDG_DATA_DIRS", "system"),
            ("XDG_CONFIG_DIRS", "system"),
        ] {
            command.env(key, self.path(part));
        }
        // Exercise xdg-utils' MIME path rather than a running host desktop service.
        command
            .env("XDG_CURRENT_DESKTOP", "X-Generic")
            .env("DE", "generic")
            .env("DISPLAY", ":bl520")
            .env("BL520_RECORD", self.path("opened"))
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .env("BROWSER", "/bin/false")
            .env_remove("XDG_SESSION_DESKTOP");
        command
    }
    fn open(&self, target: &str, expected_id: &str) {
        let record = self.path("opened");
        let _ = fs::remove_file(&record);
        // BL9057: `timeout` and xdg-open in a process group of their own, ended when the opener returns: xdg-open exits as soon as it has
        // started the handler, `timeout` with it, and the handler (run-mailcap, less) was left running on the build host
        use std::os::unix::process::CommandExt;
        let child = self
            .command("xdg-open")
            .process_group(0)
            .arg(target)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            // a file, not a pipe: a handler that outlives xdg-open would hold a pipe open (BL9005)
            .stderr(fs::File::create(self.path("xdg-open.err")).unwrap())
            .spawn()
            .expect("xdg-utils must be installed on the build host");
        let _group = crate::external_open::GroupGuard(child.id() as i32);
        let mut child = child;
        struct Output { status: std::process::ExitStatus, stderr: Vec<u8> }
        let status = child.wait().expect("xdg-open ran");
        let output = Output { status, stderr: fs::read(self.path("xdg-open.err")).unwrap_or_default() };
        assert!(
            output.status.success(),
            "xdg-open {target}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let opened =
            fs::read_to_string(record).expect("the selected application must actually execute");
        let args: Vec<_> = opened.lines().collect();
        assert_eq!(args.first().copied(), Some(expected_id));
        assert_eq!(
            args.len(),
            2,
            "desktop field expansion must preserve the target as one argument: {opened}"
        );
        assert_eq!(args[1], target);
    }
}

#[test]
fn bl520_actual_category_rows_persist_all_supported_formats_and_launch_via_xdg_open() {
    // BL3755: skip when the sandboxed xdg-open environment cannot launch handlers
    // (e.g. the build host build hosts lacking mailcap "view" rules for audio types). Probe by
    // running xdg-open on a temp file inside the same sandboxed env the test uses.
    {
        let probe = Fixture::new();
        // BL9057: the probe is a JPEG (the fixture hands image/jpeg to its recorder), not a text file: xdg-open gave text/plain to
        // run-mailcap, which starts `less` in a session of its own (setsid), out of reach of any group kill, and both were left running
        // on the build host after every run
        let tmp = probe.path("probe.jpg");
        std::fs::write(&tmp, [0xFFu8, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xD9]).unwrap();
        // BL9005: no pipes here (null stdio, `status`), so a handler that outlives the timeout cannot hold the test open
        // BL9057: and in a process group of its own, ended with whatever handler it started (run-mailcap and less were left running)
        use std::os::unix::process::CommandExt;
        let check = probe
            .command("xdg-open")
            .process_group(0)
            .arg(&tmp)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .and_then(|mut c| {
                let _group = crate::external_open::GroupGuard(c.id() as i32);
                c.wait()
            });
        let can_open = check.map(|o| o.success()).unwrap_or(false);
        let _ = std::fs::remove_file(&tmp);
        if !can_open {
            eprintln!("BL3755: skipping - sandboxed xdg-open cannot launch (environment gap)");
            return;
        }
    }
    let fixture = Fixture::new();
    let mut state = crate::pane_clicks::open("Default Apps");
    for primary in [
        "x-scheme-handler/http",
        "x-scheme-handler/mailto",
        "audio/mpeg",
        "image/jpeg",
        "text/calendar",
    ] {
        crate::pane_clicks::redraw(&state);
        assert!(crate::pane_clicks::click(
            &mut state,
            &Act::DefaultApp(primary.into())
        ));
        assert_eq!(
            apps::get_default_app(primary).as_deref(),
            Some("aaa.desktop")
        );
    }
    let saved = apps::read_mimeapps_list();
    let config = dc::load();
    for mime in TYPES.split(';').filter(|m| !m.is_empty()) {
        assert_eq!(
            saved.get(mime).map(String::as_str),
            Some("aaa.desktop"),
            "category did not persist {mime}"
        );
        assert_eq!(
            config.default_apps.get(mime).map(String::as_str),
            Some("aaa.desktop")
        );
        let output = fixture
            .command("xdg-mime")
            .args(["query", "default", mime])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "aaa.desktop",
            "xdg-mime {mime}"
        );
    }
    for (mime, id) in [
        ("audio/aac", "unrelated-music.desktop;"),
        ("image/gif", "unrelated-photo.desktop;"),
        ("application/pdf", "pdf.desktop;"),
    ] {
        assert_eq!(
            saved.get(mime).map(String::as_str),
            Some(id),
            "unsupported or unrelated format must keep its default"
        );
    }
    assert!(fs::read_to_string(fixture.path("config/mimeapps.list"))
        .unwrap()
        .contains("[Added Associations]\napplication/pdf=pdf.desktop;"));
    for uri in [
        "https://example.invalid/bl520?q=hello",
        "mailto:person@example.invalid",
        "webcal://example.invalid/private.ics",
    ] {
        fixture.open(uri, "aaa.desktop");
    }
    for (name,contents) in [("song.wav", &b"RIFF\x28\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x44\xac\x00\x00\x88\x58\x01\x00\x02\x00\x10\x00data\x00\x00\x00\x00"[..]), ("meeting.ics", &b"BEGIN:VCALENDAR\nVERSION:2.0\nEND:VCALENDAR\n"[..])] {
        let path=fixture.path(name);fs::write(&path,contents).unwrap();fixture.open(path.to_str().unwrap(),"aaa.desktop");
    }
    let path = fixture.path("photo with spaces.png");
    image::RgbImage::from_pixel(2, 2, image::Rgb([20, 30, 40]))
        .save(&path)
        .unwrap();
    fixture.open(path.to_str().unwrap(), "aaa.desktop");
    // Cycling one row must change what another process launches, not just its label.
    crate::pane_clicks::redraw(&state);
    assert!(crate::pane_clicks::click(
        &mut state,
        &Act::DefaultApp("image/jpeg".into())
    ));
    fixture.open(path.to_str().unwrap(), "bbb.desktop");
}

#[test]
fn bl520_composite_desktop_visibility_honors_first_matching_environment() {
    let fixture = Fixture::new();
    let directory = fixture.path("data/applications");
    for (id, rules) in [
        ("calendar.desktop", "OnlyShowIn=GNOME;"),
        ("blocked.desktop", "NotShowIn=Sankasi;\nOnlyShowIn=GNOME;"),
        ("first.desktop", "OnlyShowIn=Sankasi;\nNotShowIn=GNOME;"),
    ] {
        fs::write(directory.join(id),format!("[Desktop Entry]\nType=Application\nName={id}\nExec=/bin/true\nMimeType=text/calendar;\n{rules}\n")).unwrap();
    }
    let candidates = apps::candidates_for("text/calendar");
    assert!(candidates.contains(&"calendar.desktop".into()));
    assert!(candidates.contains(&"first.desktop".into()));
    assert!(!candidates.contains(&"blocked.desktop".into()));
}

#[test]
fn bl520_category_choice_preserves_formats_the_new_app_does_not_support() {
    let fixture = Fixture::new();
    apps::set_default_app("image/jpeg", "aaa.desktop").unwrap();
    fs::write(fixture.path("data/applications/bbb.desktop"),
        "[Desktop Entry]\nType=Application\nName=Bbb\nExec=/bin/true\nMimeType=image/jpeg;image/png=bad;image/;image/invalid type;application/pdf;\n").unwrap();
    let mut state = crate::pane_clicks::open("Default Apps");
    assert!(crate::pane_clicks::click(
        &mut state,
        &Act::DefaultApp("image/jpeg".into())
    ));
    let saved = apps::read_mimeapps_list();
    assert_eq!(
        saved.get("image/jpeg").map(String::as_str),
        Some("bbb.desktop")
    );
    for mime in ["image/png", "image/webp"] {
        assert_eq!(saved.get(mime).map(String::as_str), Some("aaa.desktop"));
    }
    assert_eq!(
        saved.get("application/pdf").map(String::as_str),
        Some("pdf.desktop;")
    );
    assert!(!saved
        .keys()
        .any(|key| key.contains('=') || key.ends_with('/') || key.contains(' ')));
}

#[test]
fn bl520_group_write_failure_restores_all_user_mime_files_exactly() {
    let fixture = Fixture::new();
    let generic = fixture.path("config/mimeapps.list");
    let specific = fixture.path("config/sankasi-mimeapps.list");
    fs::write(
        &specific,
        "# desktop-specific choice\n[Default Applications]\nimage/png=bbb.desktop;\n",
    )
    .unwrap();
    let original = fs::read(&generic).unwrap();
    let original_specific = fs::read(&specific).unwrap();
    // The MIME files can be written, but publishing the Settings mirror fails.
    fs::create_dir(fixture.path("config/sankasi/desktop.json")).unwrap();
    assert!(apps::set_default_app("image/jpeg", "aaa.desktop").is_err());
    assert_eq!(fs::read(generic).unwrap(), original);
    assert_eq!(fs::read(specific).unwrap(), original_specific);
}
