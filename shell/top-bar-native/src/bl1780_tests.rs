//! BL1780: the default pinned apps of an installed system resolve to their own colour icons. The layout is the shipped
//! package's: `<data dir>/applications/sankasi-files.desktop` ... and `<data dir>/icons/hicolor/48x48/apps/<name>.png`.
use super::*;
use crate::app_icons::IconCache;
use crate::state::{pinned_from_installed, PinnedApp};

/// The process-wide icon search path is read from the environment: the test that changes it and the tests that render
/// unresolved icons must not overlap.
static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

const ACCENT: Rgb = [0x3A, 0x7B, 0xD5];
const WARN: Rgb = [0xE0, 0xA0, 0x20];

/// The five apps the real default bar pins, each with a distinct colour so the bitmaps can be told apart.
// (the icon names are unique to this test: a machine with the real firefox-esr or sankasi-* icons installed in /usr/share/icons
// must not decide which artwork the cache finds)
const APPS: [(&str, &str, &str, [u8; 3], &str); 5] = [
    ("sankasi-files", "Files", "bl1780-files", [0xE8, 0xA3, 0x17], "Utility;FileManager;"),
    ("sankasi-terminal", "Terminal", "bl1780-terminal", [0x2E, 0x7D, 0x32], "System;TerminalEmulator;"),
    ("sankasi-settings", "Settings", "bl1780-settings", [0x75, 0x75, 0x75], "Settings;"),
    ("sankasi-store", "App Store", "bl1780-store", [0x7B, 0x1F, 0xA2], "System;PackageManager;"),
    ("firefox-esr", "Firefox ESR", "bl1780-firefox-esr", [0x1E, 0x88, 0xE5], "Network;WebBrowser;"),
];

fn install(root: &std::path::Path) {
    let apps = root.join("applications");
    let icons = root.join("icons/hicolor/48x48/apps");
    // BL4927: discovery drops entries whose Exec program is not on the PATH, so the
    // fixture stubs each app's binary in root/bin (the test puts it first on PATH).
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&apps).unwrap();
    std::fs::create_dir_all(&icons).unwrap();
    for (id, name, icon, rgb, cats) in APPS {
        let stub = bin.join(id);
        std::fs::write(&stub, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::fs::write(apps.join(format!("{id}.desktop")), format!("[Desktop Entry]\nType=Application\nName={name}\nExec={id}\nIcon={icon}\nCategories={cats}\n")).unwrap();
        let mut pm = Pixmap::new(48, 48).unwrap();
        let mut paint = Paint::default();
        paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
        let mut pb = PathBuilder::new();
        pb.push_rect(tiny_skia::Rect::from_xywh(4.0, 4.0, 40.0, 40.0).unwrap());
        pm.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);
        pm.save_png(icons.join(format!("{icon}.png"))).unwrap();
    }
}

fn render(icons: &mut IconCache, p: &PinnedApp, scale: f32) -> Pixmap {
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut pm = Pixmap::new((28.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
    paint_app_icon(icons, &mut text, ACCENT, WARN, &mut pm, 0.0, 0.0, 28.0, 28.0, &p.id, &p.label, &p.icon, false, false, false, scale);
    pm
}

#[test]
fn bl1780_the_five_default_pins_of_an_installed_system_draw_five_different_own_icons() {
    let _guard = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    install(dir.path());
    // hermetic: the icon lookup reads the process environment, so both data variables name only the temp layout (the host's
    // /usr/share is never searched), and discovery gets the explicit applications directory
    let (old_dirs, old_home, old_path) = (std::env::var_os("XDG_DATA_DIRS"), std::env::var_os("XDG_DATA_HOME"), std::env::var_os("PATH"));
    std::env::set_var("XDG_DATA_DIRS", dir.path());
    std::env::set_var("XDG_DATA_HOME", dir.path().join("empty-data-home"));
    // BL4927: the launchability probe runs each Exec program against the PATH; the stubbed
    // binaries in root/bin are the only ones guaranteed present.
    std::env::set_var("PATH", dir.path().join("bin"));

    let installed = sankasi_app_discovery::all_apps_in(&[dir.path().join("applications")], &[]);
    assert_eq!(installed.len(), 5, "the five desktop entries are found: {installed:?}");
    let pins = pinned_from_installed(&installed);
    let ids: Vec<&str> = pins.iter().map(|p| p.id.as_str()).collect();
    // BL2947 (specs/desktop-sheaf.md Dock Defaults): Files, Browser, Terminal, Mail, Calendar, Settings, in that order; Mail and Calendar are
    // not installed in this fixture and the Store is not a default
    assert_eq!(ids, ["sankasi-files", "firefox-esr", "sankasi-terminal", "sankasi-settings"],
        "every default pin is the installed app (org.sankasi.* names do not exist on a real system)");
    assert_eq!(pins[0].label, "Files");
    assert_eq!(pins[1].label, "Firefox ESR", "the browser pin is whichever WebBrowser is installed");

    for scale in [1.0f32, 2.0] {
        let mut icons = IconCache::default();
        let drawn: Vec<Pixmap> = pins.iter().map(|p| render(&mut icons, p, scale)).collect();
        assert!(icons.missing_logged.is_empty(), "every pin found its own icon, none fell back: {:?}", icons.missing_logged);
        for (i, a) in drawn.iter().enumerate() {
            // the icon's own colour is on screen
            let want = APPS.iter().find(|x| x.0 == pins[i].id).unwrap().3;
            let own = a.pixels().iter().filter(|p| p.alpha() == 255 && [p.red(), p.green(), p.blue()] == want).count();
            assert!(own > 100, "{} shows its own colour {want:?}: {own} px @{scale}x", pins[i].id);
            for (j, b) in drawn.iter().enumerate().skip(i + 1) {
                assert_ne!(a.data(), b.data(), "{} and {} draw the same bitmap @{scale}x", pins[i].id, pins[j].id);
            }
        }
    }
    // BL5136: restore PATH too — leaving it pointed at the deleted temp dir breaks
    // any later test that spawns a process (e.g. network_status_tests' mock nmcli).
    for (k, v) in [("XDG_DATA_DIRS", old_dirs), ("XDG_DATA_HOME", old_home), ("PATH", old_path)] {
        match v {
            Some(v) => std::env::set_var(k, v),
            None => std::env::remove_var(k),
        }
    }
}

#[test]
fn bl1780_fallback_tiles_take_the_first_letter_of_the_display_name_not_the_id_prefix() {
    // unresolvable icons: tiles must differ by the app's own name, not all show the "C" of org.sankasi.
    let _guard = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut icons = IconCache::default();
    let pins = [
        ("org.sankasi.files", "Files"), ("org.sankasi.terminal", "Terminal"), ("org.sankasi.settings", "Settings"),
        ("org.sankasi.store", "App Store"), ("org.sankasi.browser", "Browser"),
    ];
    let tiles: Vec<Pixmap> = pins.iter().map(|(id, name)| {
        render(&mut icons, &PinnedApp { id: id.to_string(), label: name.to_string(), icon: "no-such-icon-xyzzy".into() }, 2.0)
    }).collect();
    for (i, a) in tiles.iter().enumerate() {
        for (j, b) in tiles.iter().enumerate().skip(i + 1) {
            assert_ne!(a.data(), b.data(), "{} and {} tiles must not show the same letter", pins[i].1, pins[j].1);
        }
    }
    // with no display name the key without its vendor prefix is used: "zzqq" -> Z, never the "c" of com.sankasi
    let pin = |id: &str| PinnedApp { id: id.into(), label: String::new(), icon: "no-such-icon-xyzzy".into() };
    let named = render(&mut icons, &pin("org.sankasi.zzqq"), 2.0);
    let by_key = render(&mut icons, &pin("zzqq"), 2.0);
    assert_eq!(named.data(), by_key.data());
    let other = render(&mut icons, &pin("org.sankasi.yyww"), 2.0);
    assert_ne!(named.data(), other.data(), "different keys show different letters");
}
