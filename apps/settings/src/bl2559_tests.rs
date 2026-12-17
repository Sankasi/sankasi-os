//! BL2559: choosing a WPA-Enterprise network in Settings opens the enterprise dialog with that network; a network that only needs a
//! password still gets the password line.
use crate::network::{self, Snapshot, WifiNetwork};
use crate::panels::hits::{perform, Act};
use std::os::unix::fs::PermissionsExt;

fn net(ssid: &str) -> WifiNetwork {
    WifiNetwork { ssid: ssid.into(), signal_strength: 80, secured: true, connected: false, key_mgmt: 0 }
}

#[test]
fn bl2559_an_enterprise_network_opens_the_dialog_with_its_name_and_a_password_network_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("args");
    let program = dir.path().join("dialog");
    std::fs::write(&program, format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > {}\n", out.display())).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    network::set_enterprise_dialog_program(Some(program));
    // BL9883: the join path asks the Wi-Fi view, so the snapshot is pinned inside it.
    let snap = Snapshot { networks: vec![net("Corp WiFi"), net("Home")], enterprise: vec!["Corp WiFi".into()], adapter: true, available: true, ..Default::default() };
    network::set_test_wifi_info(Some(crate::network::wifi_data::WifiInfo { snap: snap.clone(), ..Default::default() }));
    network::join::cancel();
    // the enterprise network: the dialog gets --ssid and the name; no password line opens
    let note = perform(&Act::WifiJoin("Corp WiFi".into())).unwrap();
    assert!(note.contains("Corp WiFi"), "{note}");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::fs::read_to_string(&out).unwrap_or_default().lines().count() < 2 {
        assert!(std::time::Instant::now() < end, "the dialog program was not run");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "--ssid\nCorp WiFi\n");
    assert!(network::join::display().is_none(), "no password line for an enterprise network");
    // a network with a password: the password line, no dialog
    std::fs::remove_file(&out).unwrap();
    perform(&Act::WifiJoin("Home".into())).unwrap();
    assert_eq!(network::join::display().map(|d| d.0), Some("Home".to_string()));
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(!out.exists());
    network::join::cancel();
    network::set_test_wifi_info(None);
    network::set_enterprise_dialog_program(None);
}
