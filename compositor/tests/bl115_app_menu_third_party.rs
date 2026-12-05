//! BL115: app menu for third-party apps — .desktop Name and Actions parsing.
//!
//! Verifies that `sankasi_app_discovery::lookup_by_id` correctly parses
//! `.desktop` files for real third-party apps (Firefox, GTK3 apps) and
//! returns Name, Exec, and Actions fields used by the top bar app menu.
//!
//! The bar uses these fields to:
//! - Show the focused app's name as the menu header
//! - Conditionally show "New Window" when Actions= exists
//! - Launch new instances via Exec=
//! - Close the focused window via xdg_toplevel.close (Quit)

#[test]
fn bl115_firefox_desktop_has_name_and_actions() {
    // Firefox ESR is installed on standard Sankasi/Debian systems.
    let app = sankasi_app_discovery::lookup_by_id("firefox-esr")
        .or_else(|| sankasi_app_discovery::lookup_by_id("firefox"));

    if let Some(app) = app {
        assert!(
            !app.name.is_empty(),
            "BL115 FAIL: Firefox .desktop Name= must not be empty.\n\
             The bar will show a blank header in the app menu."
        );
        assert!(
            !app.exec.is_empty(),
            "BL115 FAIL: Firefox .desktop Exec= must not be empty.\n\
             New Window and About actions will not work."
        );
        // Firefox may or may not define Actions= depending on version/packaging.
        // The bar handles both cases correctly (conditionally shows New Window).
        if !app.actions.is_empty() {
            eprintln!("Firefox has {} actions: {:?}", app.actions.len(), app.actions);
        }
    }
    // If Firefox isn't installed, this test passes silently — it's best-effort.
}

#[test]
fn bl115_gtk3_app_desktop_parses_correctly() {
    // Try common GTK3 apps that ship with Debian/Sankasi.
    let app = sankasi_app_discovery::lookup_by_id("org.gnome.Calculator")
        .or_else(|| sankasi_app_discovery::lookup_by_id("gnome-calculator"))
        .or_else(|| sankasi_app_discovery::lookup_by_id("org.gnome.TextEditor"))
        .or_else(|| sankasi_app_discovery::lookup_by_id("gedit"));

    if let Some(app) = app {
        assert!(
            !app.name.is_empty(),
            "BL115 FAIL: GTK3 app .desktop Name= must not be empty.\n\
             Got app_id with empty name: {}",
            app.app_id
        );
        assert!(
            !app.exec.is_empty(),
            "BL115 FAIL: GTK3 app .desktop Exec= must not be empty.\n\
             Got app_id: {}",
            app.app_id
        );
        // Most simple GTK3 apps don't have Actions=, which is fine —
        // the bar just won't show "New Window" for them.
    }
    // If no GTK3 app is found, this test passes silently.
}

#[test]
fn bl115_synthetic_desktop_with_actions() {
    use std::io::Write;

    let t = tempfile::tempdir().unwrap();
    let apps_dir = t.path().join("applications");
    std::fs::create_dir_all(&apps_dir).unwrap();

    // Write a synthetic .desktop with Actions=
    let desktop_path = apps_dir.join("com.test.bl115app.desktop");
    let mut f = std::fs::File::create(&desktop_path).unwrap();
    writeln!(f, "[Desktop Entry]").unwrap();
    writeln!(f, "Type=Application").unwrap();
    writeln!(f, "Name=BL115 Test App").unwrap();
    writeln!(f, "Exec=/usr/bin/bl115test %U").unwrap();
    writeln!(f, "Actions=new-window;preferences;").unwrap();
    drop(f);

    // Point discovery at our temp directory
    std::env::set_var("XDG_DATA_HOME", t.path());
    std::env::set_var("XDG_DATA_DIRS", "");

    let app = sankasi_app_discovery::lookup_by_id("com.test.bl115app");

    std::env::remove_var("XDG_DATA_HOME");
    std::env::remove_var("XDG_DATA_DIRS");

    let app = app.expect("BL115 FAIL: must find synthetic .desktop file");
    assert_eq!(app.name, "BL115 Test App");
    assert_eq!(app.exec, "/usr/bin/bl115test %U");
    assert_eq!(
        app.actions,
        vec!["new-window", "preferences"],
        "BL115 FAIL: Actions= must be parsed as semicolon-separated list"
    );
}

#[test]
fn bl115_synthetic_desktop_without_actions() {
    use std::io::Write;

    let t = tempfile::tempdir().unwrap();
    let apps_dir = t.path().join("applications");
    std::fs::create_dir_all(&apps_dir).unwrap();

    // Write a synthetic .desktop WITHOUT Actions=
    let desktop_path = apps_dir.join("com.test.bl115simple.desktop");
    let mut f = std::fs::File::create(&desktop_path).unwrap();
    writeln!(f, "[Desktop Entry]").unwrap();
    writeln!(f, "Type=Application").unwrap();
    writeln!(f, "Name=Simple App").unwrap();
    writeln!(f, "Exec=/usr/bin/simple").unwrap();
    drop(f);

    std::env::set_var("XDG_DATA_HOME", t.path());
    std::env::set_var("XDG_DATA_DIRS", "");

    let app = sankasi_app_discovery::lookup_by_id("com.test.bl115simple");

    std::env::remove_var("XDG_DATA_HOME");
    std::env::remove_var("XDG_DATA_DIRS");

    let app = app.expect("BL115 FAIL: must find synthetic .desktop without Actions");
    assert_eq!(app.name, "Simple App");
    assert!(
        app.actions.is_empty(),
        "BL115 FAIL: app without Actions= must have empty actions vec,\n\
         got: {:?}. The bar would incorrectly show 'New Window'.",
        app.actions
    );
}