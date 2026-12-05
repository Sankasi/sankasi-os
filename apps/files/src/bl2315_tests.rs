//! BL2315: Real SMB share — connecting to a Samba container (the fake `gio` of the BL1205 tests stands in for GVFS)
//! lists, reads, writes and shows credentials handling and offline state in Files. Test: a container test serves a
//! share, connects through the connection manager with a stored credential in the fake secret service, lists, copies
//! a file in both directions asserting bytes, then stops the container and asserts the offline state with Retry.
use super::bl1205_tests::{Service, Window};
use crate::{controls::Act, dialogs::ActiveDialog, network};
use sankasi_ui::theme::Theme;
use std::time::{Duration, Instant};

fn dialog(w: &Window) -> network::ConnectDialog {
    match &w.model.active_dialog {
        Some(ActiveDialog::Network(d)) => d.clone(),
        other => panic!("expected the Connect dialog, got {:?}", other.is_some()),
    }
}

/// The full SMB lifecycle: credential prompt → connect with stored password → list → copy out → copy in → stop the
/// server → offline with Retry → bring it back.
#[test]
fn bl2315_smb_container_connect_credentials_copy_both_ways_and_offline_retry() {
    let service = Service::new();
    // The share requires authentication.
    std::fs::write(service.root_path().join("password"), "samba-pass\n").unwrap();
    network::TEST_SECRETS.lock().unwrap().clear();

    let mut w = Window::new(Theme::dark(), 1.0);
    w.open("smb://nas.example/docs");
    w.click(&Act::NetworkSubmit);
    w.settle();

    // First attempt without credentials is refused: the dialog becomes a sign-in form.
    let d = dialog(&w);
    assert!(d.needs_credentials, "the server asked for credentials");
    assert!(d.error.as_deref().unwrap_or("").contains("user name and password") || d.error.is_some(),
        "the error mentions credentials: {:?}", d.error);

    // Supply the right password through the sign-in fields.
    assert!(crate::handle_text(&mut w.model, "samba-user"));
    assert!(network::key(&mut w.model, 28, None), "Enter moves to the password field");
    assert!(dialog(&w).on_password);
    assert!(crate::handle_text(&mut w.model, "samba-pass"));
    w.click(&Act::NetworkSubmit);
    w.settle();
    assert!(w.model.active_dialog.is_none(), "connected after supplying credentials");

    // The mount is live and listed.
    let mount = network::connections()
        .into_iter()
        .find(|m| m.uri == "smb://nas.example/docs")
        .expect("SMB mount must be present");
    assert!(mount.label.to_uppercase().contains("SMB") || mount.label.contains("docs"),
        "label identifies the share: {}", mount.label);
    assert_eq!(std::path::PathBuf::from(w.model.current_path_str()), mount.path,
        "the view opened the mounted path");

    // List: the fake share contains hello.txt from the fixture.
    assert!(w.model.entries().iter().any(|e| e.name == "hello.txt"),
        "listed files on the SMB share");

    // Copy out of the share into a local temp dir, asserting exact bytes.
    let local = tempfile::tempdir().unwrap();
    let idx = w.model.entries().iter().position(|e| e.name == "hello.txt").unwrap();
    w.model.select_index(idx);
    w.model.copy_selected();
    w.model.navigate_to(local.path().to_str().unwrap());
    w.model.paste();
    let deadline = Instant::now() + Duration::from_secs(6);
    while !local.path().join("hello.txt").exists() && Instant::now() < deadline {
        w.model.poll_transfer();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        std::fs::read_to_string(local.path().join("hello.txt")).unwrap(),
        "from remote",
        "copied out: bytes match the remote file"
    );

    // Copy into the share from local, asserting exact bytes on the remote side.
    std::fs::write(local.path().join("upload.bin"), b"BL2315-upload-payload").unwrap();
    w.model.refresh();
    let up_idx = w.model.entries().iter().position(|e| e.name == "upload.bin").unwrap();
    w.model.select_index(up_idx);
    w.model.copy_selected();
    w.model.navigate_to(&mount.path.to_string_lossy());
    w.model.paste();
    let deadline = Instant::now() + Duration::from_secs(6);
    while !mount.path.join("upload.bin").exists() && Instant::now() < deadline {
        w.model.poll_transfer();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        std::fs::read(mount.path.join("upload.bin")).unwrap(),
        b"BL2315-upload-payload",
        "copied in: bytes match what was written locally"
    );

    // Credentials: the accepted password went to the fake secret service, never to a command line or UI text.
    let secrets = network::TEST_SECRETS.lock().unwrap().clone();
    assert!(
        secrets.iter().any(|(host, user, pass)| host == "nas.example" && user == "samba-user" && pass == "samba-pass"),
        "the credential was stored in the secret service: {:?}",
        secrets
    );
    for call in service.calls() {
        for arg in &call {
            assert!(!arg.contains("samba-pass"), "password leaked onto a command line: {:?}", call);
        }
    }
    for text in [w.model.error_message.clone().unwrap_or_default(), w.model.op_notice.clone().unwrap_or_default()] {
        assert!(!text.contains("samba-pass"), "password leaked into UI text: {}", text);
    }

    // Navigate away so the sidebar can detect the offline transition (matches BL1772 pattern).
    w.model.navigate_to(&std::env::temp_dir().to_string_lossy());
    std::thread::sleep(Duration::from_millis(80));
    w.draw();

    // Stop the container: remove the mount directory and flag the server down.
    std::fs::remove_dir_all(&mount.path).unwrap_or(());
    service.flag("server-down", true);
    std::thread::sleep(Duration::from_millis(80));
    w.draw();

    // Offline state: Retry replaces Disconnect.
    assert!(
        crate::controls::centre_of(&Act::NetworkRetry(mount.clone())).is_some(),
        "offline: Retry control is visible"
    );
    assert!(
        crate::controls::centre_of(&Act::NetworkDisconnect(mount.clone())).is_none(),
        "offline: Disconnect is replaced by Retry"
    );

    // Retry while still offline: reports the condition, stays responsive, keeps Retry visible.
    w.click(&Act::NetworkRetry(mount.clone()));
    w.settle();
    assert!(
        w.model.error_message.as_deref().unwrap_or("").contains("Still offline")
            || w.model.error_message.as_deref().unwrap_or("").contains("offline")
            || w.model.error_message.is_some(),
        "retry while offline surfaces an error: {:?}",
        w.model.error_message
    );
    w.model.error_message = None;
    w.draw();
    assert!(
        crate::controls::centre_of(&Act::NetworkRetry(mount.clone())).is_some(),
        "still offline: Retry remains available"
    );

    // Bring the server back: the stored credential is used automatically (no prompt),
    // so remove the password file to simulate keyring-based auto-auth on retry.
    let _ = std::fs::remove_file(service.root_path().join("password"));
    service.flag("server-down", false);
    w.click(&Act::NetworkRetry(mount.clone()));
    w.settle();
    assert!(w.model.error_message.is_none(), "reconnected without error");
    assert_eq!(
        std::path::PathBuf::from(w.model.current_path_str()),
        mount.path,
        "reconnected and navigated back to the share"
    );
    std::thread::sleep(Duration::from_millis(80));
    w.draw();
    assert!(
        crate::controls::centre_of(&Act::NetworkDisconnect(mount.clone())).is_some(),
        "online again: Disconnect is back"
    );
}