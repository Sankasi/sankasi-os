/// BL2524: Greeter session selector offers Wayland, Xorg fallback, and recovery options;
/// selected session persists per-user with its session type. Test: select Xorg session,
/// verify XDG_SESSION_TYPE=x11 is passed and session type stored in Remembered.
use super::*;
use std::path::PathBuf;

fn sessions_dir_with_wayland() -> (tempfile::TempDir, PathBuf) {
 let dir = tempfile::tempdir().unwrap();
 let sessions = dir.path().join("wayland-sessions");
 std::fs::create_dir_all(&sessions).unwrap();
 std::fs::write(
 sessions.join("sankasi.desktop"),
 "[Desktop Entry]\nName=Sankasi OS\nExec=/usr/libexec/sankasi/start-session.sh\nDesktopNames=sankasi;\n",
 )
 .unwrap();
 (dir, sessions)
}

/// BL2524 part 1: session_choices always includes Xorg and recovery options alongside
/// discovered Wayland sessions.
#[test]
fn bl2524_session_choices_includes_xorg_and_recovery_options() {
 let (_dir, sessions) = sessions_dir_with_wayland();
 let found = session_choices(&[sessions]);

 let ids: Vec<&str> = found.iter().map(|s| s.id.as_str()).collect();
 assert!(ids.contains(&"sankasi"), "BL2524: Wayland session must be present");
 assert!(
 ids.contains(&"sankasi-xorg"),
 "BL2524: Xorg fallback session must be present, got {:?}",
 ids
 );
 assert!(
 ids.contains(&"sankasi-recovery"),
 "BL2524: Recovery session must be present, got {:?}",
 ids
 );

 // Verify session types are correct.
 let xorg = found.iter().find(|s| s.id == "sankasi-xorg").unwrap();
 assert_eq!(xorg.session_type, SessionType::Xorg);
 assert_eq!(xorg.session_type.xdg_value(), "x11");

 let recovery = found.iter().find(|s| s.id == "sankasi-recovery").unwrap();
 assert_eq!(recovery.session_type, SessionType::Recovery);
 assert_eq!(recovery.session_type.xdg_value(), "tty");

 let wayland = found.iter().find(|s| s.id == "sankasi").unwrap();
 assert_eq!(wayland.session_type, SessionType::Wayland);
 assert_eq!(wayland.session_type.xdg_value(), "wayland");
}

/// BL2524 part 2: selecting an Xorg session stores the session type per-user in Remembered
/// and the session choice carries the correct XDG_SESSION_TYPE value.
#[test]
fn bl2524_xorg_session_persists_type_and_sets_xdg_env() {
 let (_dir, sessions) = sessions_dir_with_wayland();
 let state_dir = tempfile::tempdir().unwrap();
 let remembered_file = state_dir.path().join("greeter-state.json");

 // Discover sessions from our test directory (includes synthetic Xorg/recovery).
 let discovered = session_choices(&[sessions]);
 let xorg_idx = discovered
 .iter()
 .position(|s| s.id == "sankasi-xorg")
 .expect("BL2524: Xorg session must be discovered");

 // Construct a minimal LoginState with the discovered sessions and our remembered file.
 let mut login = LoginState {
 sessions: discovered,
 selected_session: xorg_idx,
 remembered_file: Some(remembered_file.clone()),
 ..Default::default()
 };

 let chosen = login.selected_session_choice().expect("must have a selected session");
 assert_eq!(chosen.session_type, SessionType::Xorg);
 assert_eq!(chosen.session_type.xdg_value(), "x11");

 // Persist the selection for "testuser".
 login.remember_login("testuser");

 // Verify the session type was persisted.
 let mem = Remembered::load(&remembered_file);
 assert_eq!(
 mem.sessions.get("testuser").map(String::as_str),
 Some("sankasi-xorg"),
 "BL2524: session id must be remembered"
 );
 assert_eq!(
 mem.session_types.get("testuser").map(String::as_str),
 Some("x11"),
 "BL2524: session type must be remembered as 'x11'"
 );
}

/// BL2524 part 3: restoring a remembered user selects the correct session type.
#[test]
fn bl2524_restore_remembered_selects_correct_session_type() {
 let (_dir, sessions) = sessions_dir_with_wayland();
 let state_dir = tempfile::tempdir().unwrap();
 let remembered_path = state_dir.path().join("greeter-state.json");

 // Pre-populate the remembered state with an Xorg session for "alice".
 let mem = Remembered {
 last_user: Some("alice".into()),
 sessions: [("alice".into(), "sankasi-xorg".into())].into_iter().collect(),
 session_types: [("alice".into(), "x11".into())].into_iter().collect(),
 };
 mem.save(&remembered_path);

 // Set env vars BEFORE constructing LoginState so session_choices finds our test sessions.
 std::env::set_var("SANKASI_SESSIONS_DIRS", sessions.to_str().unwrap());
 std::env::set_var("SANKASI_GREETER_STATE", remembered_path.to_str().unwrap());

 // Create a login state — this discovers sessions and restores remembered state.
 let mut login = LoginState::new();
 // Ensure "alice" is in the user list (enumerate_users may not find her in CI).
 if !login.users.iter().any(|u| u.name == "alice") {
 login.users.push(crate::login::GreeterUser {
 name: "alice".into(),
 uid: 1000,
 avatar_path: None,
 });
 }
 login.restore_remembered();

 let chosen = login.selected_session_choice().expect("must have a selected session");
 assert_eq!(
 chosen.id, "sankasi-xorg",
 "BL2524: restored session must be the Xorg session"
 );
 assert_eq!(
 chosen.session_type,
 SessionType::Xorg,
 "BL2524: restored session type must be Xorg"
 );

 std::env::remove_var("SANKASI_SESSIONS_DIRS");
 std::env::remove_var("SANKASI_GREETER_STATE");
}

/// BL2524 part 4: SessionType round-trips through string serialization.
#[test]
fn bl2524_session_type_round_trips_through_strings() {
 assert_eq!(SessionType::from_str("x11"), SessionType::Xorg);
 assert_eq!(SessionType::from_str("xorg"), SessionType::Xorg);
 assert_eq!(SessionType::from_str("tty"), SessionType::Recovery);
 assert_eq!(SessionType::from_str("recovery"), SessionType::Recovery);
 assert_eq!(SessionType::from_str("wayland"), SessionType::Wayland);
 assert_eq!(SessionType::from_str("unknown"), SessionType::Wayland);

 assert_eq!(SessionType::Xorg.as_str(), "x11");
 assert_eq!(SessionType::Recovery.as_str(), "tty");
 assert_eq!(SessionType::Wayland.as_str(), "wayland");
}