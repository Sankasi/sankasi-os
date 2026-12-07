//! BL1217: regression coverage against the shared live NetworkManager wizard.
use super::*;
use crate::network_setup::{self as network, Request, Security, Target};

fn configured_state() -> InstallerState {
    let mut state = demo_state();
    state.step = Step::Network;
    state.network.early_setup = false;
    let target = Target::Wifi { interface: "wlan0".into(), ssid: "Home Wi-Fi".into(), security: Security::Personal };
    state.network.selected = Some(target.clone());
    state.network.apply(network::run(Request::Connect(target, "fixture-private-secret".into()), true), true);
    assert!(state.network.snapshot.connected());
    assert_eq!(state.network.profiles.len(), 1);
    state
}

#[test]
fn bl1217_offline_after_successful_wifi_omits_credentials_from_install_handoff() {
    let mut state = configured_state();
    assert_eq!(state.to_install_config().unwrap().network_profiles.len(), 1);
    assert_eq!(state.apply_hit(interact::Hit::NetworkOffline), interact::Outcome::Moved);
    assert!(state.offline);
    assert!(state.to_install_config().unwrap().network_profiles.is_empty(),
        "an explicit offline choice must not carry previously configured credentials into the target");
}

#[test]
fn bl1217_rescan_reordering_preserves_the_selected_network_identity() {
    let mut state = configured_state();
    let target = state.network.selected.clone();
    let mut snapshot = state.network.snapshot.clone();
    snapshot.access_points.reverse();
    for ap in &mut snapshot.access_points { ap.signal = 100 - ap.signal; }
    state.network.apply(Ok(network::Update { snapshot, profile: None }), false);
    assert_eq!(state.network.selected, target);
    assert!(state.network.snapshot.target_connected(target.as_ref().unwrap()));
}

#[test]
fn bl1217_busy_network_actions_are_not_exposed_as_clickable_targets() {
    let mut state = configured_state();
    state.network.busy = true;
    state.network.connecting = true;
    let mut frame = sankasi_toolkit::render::Renderer::new(960, 800);
    draw_frame(&mut frame, &Theme::dark(), &mut FontCache::new(16.0), &state);
    let hits = interact::dump_json("Network", (0.0, 0.0));
    for action in ["NetworkRefresh", "NetworkConnect", "NetworkOffline", "NetworkSelect"] {
        assert!(!hits.contains(action), "busy action {action} must not be clickable");
    }
    assert_eq!(state.apply_hit(interact::Hit::NetworkOffline), interact::Outcome::None);
    assert!(!state.advance());
}

#[test]
fn bl1217_offline_choice_survives_review_and_explicit_connect_reenables_online_setup() {
    let mut state = configured_state();
    state.apply_hit(interact::Hit::NetworkOffline);
    state.go_back();
    state.go_back(); // BL4741: the keyboard sits between the account and the network
    assert_eq!(state.step, Step::Network);
    assert!(state.advance());
    assert!(state.offline, "a still-active live adapter must not override the offline choice");
    assert!(state.to_install_config().unwrap().network_profiles.is_empty());
    state.go_back();
    state.network.password = "replacement-fixture-secret".into();
    state.apply_hit(interact::Hit::NetworkConnect);
    assert!(state.network.connecting);
    assert!(!state.offline, "an explicit new connection request reverses the offline preference");
}

#[test]
fn bl1217_real_profile_writer_is_private_before_secret_input_and_dry_run_omits_secrets() {
    use std::{io::Write, os::unix::fs::PermissionsExt, process::{Command, Stdio}, time::{Duration, Instant}};
    let state = configured_state();
    let profile = &state.network.profiles[0];
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("network profiles");
    std::fs::create_dir(&directory).unwrap();
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = directory.join(format!("sankasi-{}.nmconnection", profile.uuid()));
    std::fs::write(&path, "old contents").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let script = install::network_profile_script(&directory, profile.uuid()).unwrap();
    assert!(!script.contains("fixture-private-secret"));
    let mut child = Command::new("sh").args(["-c", &script]).stdin(Stdio::piped()).spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    let private = loop {
        if std::fs::metadata(&path).unwrap().permissions().mode() & 0o777 == 0o600 { break true; }
        if Instant::now() >= deadline { break false; }
        std::thread::sleep(Duration::from_millis(5));
    };
    if !private { let _ = child.kill(); let _ = child.wait(); }
    assert!(private, "the existing file must be private while the writer waits for the password-bearing stdin");
    child.stdin.take().unwrap().write_all(profile.keyfile().as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), profile.keyfile());
    assert_eq!(std::fs::metadata(&directory).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    let mut runner = install::Runner::new(true);
    install::configure_network_profiles(&mut runner, &state.network.profiles).unwrap();
    assert!(runner.log().iter().any(|line| line.contains("system-connections/sankasi-")));
    assert!(runner.log().iter().all(|line| !line.contains("fixture-private-secret")));
}

#[test]
fn bl1217_profile_identity_is_retained_and_invalid_filename_identifiers_are_rejected() {
    let state = configured_state();
    let profile = &state.network.profiles[0];
    assert!(profile.keyfile().contains(&format!("uuid={}", profile.uuid())));
    let root = tempfile::tempdir().unwrap();
    for invalid in ["../../etc/shadow", "12345678-1234-1234-1234-123456789abz", "not-a-uuid"] {
        assert!(install::network_profile_script(root.path(), invalid).is_err());
    }
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

#[test]
fn bl1217_real_command_adapter_does_not_expose_child_errors_or_password_arguments() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let script = root.path().join("nmcli-fixture");
    std::fs::write(&script, r#"#!/bin/sh
printf '%s\n' "$@" > "$(dirname "$0")/argv"
printf '%s\n' 'refused fixture-private-secret' >&2
exit 1
"#).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let secret_file = root.path().join("private-password-file");
    std::fs::write(&secret_file, "802-11-wireless-security.psk:fixture-private-secret\n").unwrap();
    let args: Vec<String> = ["connection", "up", "uuid", "00000000-0000-4000-8000-000000000001", "passwd-file", secret_file.to_str().unwrap()]
        .iter().map(|s| s.to_string()).collect();
    let error = network::SystemCommands::run_program(&script, &args).unwrap_err();
    assert!(!error.contains("fixture-private-secret"));
    let argv = std::fs::read_to_string(root.path().join("argv")).unwrap();
    assert!(!argv.contains("fixture-private-secret"));
    assert!(argv.contains("passwd-file"));
    assert!(argv.contains(secret_file.to_str().unwrap()));
}

#[test]
fn bl1217_completed_network_worker_is_applied_without_another_input_event() {
    let mut state = configured_state();
    state.network.pending = None;
    state.network.busy = true;
    state.network.connecting = true;
    let (sender, receiver) = std::sync::mpsc::channel();
    let mut job = Some(receiver);
    assert!(!poll_network(&mut state, &mut job));
    assert!(job.is_some());
    let target = state.network.selected.clone().unwrap();
    sender.send(network::run(Request::Connect(target, "fixture-private-secret".into()), true)).unwrap();
    assert!(poll_network(&mut state, &mut job));
    assert!(job.is_none());
    assert!(!state.network.busy);
    assert!(!state.network.connecting);
    assert!(state.network.snapshot.connected());
    assert!(state.advance());
    // BL4741: the keyboard layout is asked before the account
    assert_eq!(state.step, Step::KeyboardLayout);
}

/// BL4408 (owner on the test laptop: "why wifi connection is not available in login screen"): the Wi-Fi the installer joined is copied into the
/// installed system as a system connection: no per-user permissions, its secret stored in the file (psk-flags 0), connecting by itself, so
/// the installed machine is on the network at the login screen, before anyone logs in.
#[test]
fn bl4408_the_installers_wifi_is_copied_into_the_target_as_a_system_connection() {
    let state = configured_state();
    let profile = &state.network.profiles[0];
    let keyfile = profile.keyfile();
    assert!(!keyfile.lines().any(|l| l.starts_with("permissions=") && l.trim() != "permissions="), "no per-user permissions: {keyfile}");
    assert!(keyfile.contains("autoconnect=true"), "it connects by itself at boot");
    assert!(keyfile.contains("psk-flags=0"), "the secret is stored with the connection, not in a user's keyring");
    assert!(keyfile.contains("type=wifi") && keyfile.contains("key-mgmt=wpa-psk"));
    assert!(!keyfile.contains("interface-name="), "not pinned to the live session's adapter name: {keyfile}");
    // the install writes it to the target's system connections, through the chroot, from stdin (the secret never on a command line)
    let mut runner = install::Runner::new(true);
    install::configure_network_profiles(&mut runner, &state.network.profiles).unwrap();
    let line = runner.log().iter().find(|l| l.contains("/etc/NetworkManager/system-connections")).cloned().expect("the copy into the target");
    assert!(line.contains("chroot") && line.contains("/mnt/sankasi"), "into the installed system: {line}");
    assert!(runner.log().iter().all(|l| !l.contains("fixture-private-secret")), "the password is not on any command line");
}
