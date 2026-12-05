/// BL2338: Real session choices — the greeter lists installed Wayland sessions from the session
/// directory, hides broken entries, and starts the chosen one with the user's environment.
///
/// Test: a session test with three fixture session files (one with a missing Exec) asserts the
/// list excludes the broken one, selecting each starts the right command, and an empty directory
/// shows a named error.
use super::{discover_sessions, LoginState, SessionChoice};
use std::path::Path;
use tempfile::TempDir;

fn write_session(dir: &Path, name: &str, content: &str) {
    std::fs::write(dir.join(name), content).unwrap();
}

/// BL2338 part 1: the session list excludes broken entries (missing Exec) and includes valid ones.
#[test]
fn bl2338_discover_sessions_excludes_broken_entry() {
    let dir = TempDir::new().unwrap();
    let sessions = dir.path().join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();

    // Valid session 1: Sankasi
    write_session(
        &sessions,
        "sankasi.desktop",
        "[Desktop Entry]\nName=Sankasi OS\nExec=/usr/libexec/sankasi/start-session.sh\nDesktopNames=sankasi;\n",
    );
    // Valid session 2: GNOME
    write_session(
        &sessions,
        "gnome.desktop",
        "[Desktop Entry]\nName=GNOME\nExec=gnome-session --session=gnome\nDesktopNames=GNOME;\n",
    );
    // Broken session: missing Exec line
    write_session(
        &sessions,
        "broken.desktop",
        "[Desktop Entry]\nName=Broken Session\nDesktopNames=broken;\n",
    );

    let found = discover_sessions(&[sessions]);
    let ids: Vec<&str> = found.iter().map(|s| s.id.as_str()).collect();
    assert!(
        !ids.contains(&"broken"),
        "BL2338: broken session (missing Exec) must be excluded, got {:?}",
        ids
    );
    assert_eq!(found.len(), 2, "BL2338: exactly two valid sessions must be listed");
    assert!(ids.contains(&"sankasi"), "BL2338: Sankasi session must be present");
    assert!(ids.contains(&"gnome"), "BL2338: GNOME session must be present");
}

/// BL2338 part 2: selecting each valid session starts the right command.
#[test]
fn bl2338_selecting_each_session_starts_the_right_command() {
    let dir = TempDir::new().unwrap();
    let sessions = dir.path().join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();

    write_session(
        &sessions,
        "sankasi.desktop",
        "[Desktop Entry]\nName=Sankasi OS\nExec=/usr/libexec/sankasi/start-session.sh\nDesktopNames=sankasi;\n",
    );
    write_session(
        &sessions,
        "plasma.desktop",
        "[Desktop Entry]\nName=Plasma\nExec=startplasma-wayland\nDesktopNames=KDE;\n",
    );

    let found = discover_sessions(&[sessions]);
    assert_eq!(found.len(), 2, "BL2338: two sessions expected");

    // Sankasi is always first (sorted by id == SANKASI_SESSION)
    let sankasi = found.iter().find(|s| s.id == "sankasi").expect("sankasi session");
    assert_eq!(
        sankasi.cmd,
        vec!["/usr/libexec/sankasi/start-session.sh"],
        "BL2338: Sankasi must start its own Exec command"
    );

    let plasma = found.iter().find(|s| s.id == "plasma").expect("plasma session");
    assert_eq!(
        plasma.cmd,
        vec!["startplasma-wayland"],
        "BL2338: Plasma must start its own Exec command"
    );
}

/// BL2338 part 3: an empty session directory produces an empty list, and the greeter falls back
/// to a named default ("Sankasi OS") so the person sees a meaningful label rather than nothing.
#[test]
fn bl2338_empty_directory_shows_named_fallback() {
    let dir = TempDir::new().unwrap();
    let sessions = dir.path().join("empty-sessions");
    std::fs::create_dir_all(&sessions).unwrap();

    let found = discover_sessions(&[sessions]);
    assert!(
        found.is_empty(),
        "BL2338: empty session directory must produce no sessions, got {:?}",
        found.iter().map(|s| &s.id).collect::<Vec<_>>()
    );

    // When sessions is empty, LoginState::session_name() returns the named fallback.
    let state = LoginState {
        sessions: vec![],
        ..Default::default()
    };
    assert_eq!(
        state.session_name(),
        "Sankasi OS",
        "BL2338: empty sessions must show the named fallback 'Sankasi OS'"
    );
}