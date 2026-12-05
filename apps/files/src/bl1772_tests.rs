//! BL1772: NFS and WebDAV places through the live "Connect to server" path (the fake `gio` of the BL1205 tests stands in
//! for GVFS): browse, copy in and out, a wrong password turns the dialog into a sign-in without leaving the secret
//! anywhere, a server that stops answering shows Offline with Retry. NFS options are covered by `providers` tests.
use super::bl1205_tests::{Service, Window};
use crate::{controls::Act, dialogs::ActiveDialog, network};
use sankasi_ui::theme::Theme;

fn dialog(w: &Window) -> crate::network::ConnectDialog {
    match &w.model.active_dialog {
        Some(ActiveDialog::Network(d)) => d.clone(),
        other => panic!("expected the Connect dialog, got {:?}", other.is_some()),
    }
}

#[test]
fn addresses_for_all_four_providers_are_accepted_and_credentials_in_urls_are_not() {
    for ok in ["smb://nas.example/docs", "sftp://ann@host.example/p", "nfs://srv.example/export", "dav://files.example/dav", "davs://files.example:8443/dav"] {
        assert!(network::normalize(ok).is_ok(), "{ok}");
    }
    assert!(network::normalize("nfs://ann:pw@srv.example/export").is_err(), "no password in the address");
    assert!(network::normalize("gopher://srv.example/x").unwrap_err().contains("NFS or WebDAV"), "the message names every provider (FTP is accepted since BL1847)");
    assert!(network::normalize("dav:///nohost").is_err());
}

#[test]
fn webdav_wrong_password_prompts_for_credentials_leaves_no_secret_behind_then_browses_and_copies() {
    let service = Service::new();
    std::fs::write(service.root_path().join("password"), "right\n").unwrap();
    network::TEST_SECRETS.lock().unwrap().clear();
    let mut w = Window::new(Theme::dark(), 1.0);
    w.open("dav://files.example/dav");
    w.click(&Act::NetworkSubmit);
    w.settle();
    // the first try, without credentials, was refused: the dialog is now a sign-in
    let d = dialog(&w);
    assert!(d.needs_credentials && d.error.as_deref().unwrap().contains("The server needs a user name and password"), "{:?}", d.error);
    assert!(crate::controls::centre_of(&Act::NetworkField(false)).is_some() && crate::controls::centre_of(&Act::NetworkField(true)).is_some(), "user and password fields are painted controls");
    // a wrong password: refused again, the field is cleared, nothing about it shows or is stored
    assert!(crate::handle_text(&mut w.model, "ann"));
    assert!(network::key(&mut w.model, 28, None), "Enter moves to the password field");
    assert!(dialog(&w).on_password);
    assert!(crate::handle_text(&mut w.model, "wrongpw"));
    assert!(!dialog(&w).password.is_empty());
    w.click(&Act::NetworkSubmit);
    w.settle();
    let d = dialog(&w);
    assert!(d.needs_credentials && d.password.is_empty(), "a refused password is not kept");
    assert!(!d.error.as_deref().unwrap_or("").contains("wrongpw"));
    assert!(network::connections().is_empty());
    // the right password connects
    assert!(crate::handle_text(&mut w.model, "right"));
    w.click(&Act::NetworkSubmit);
    w.settle();
    assert!(w.model.active_dialog.is_none(), "connected");
    let mount = network::connections().pop().unwrap();
    assert_eq!(mount.uri, "dav://files.example/dav");
    assert!(mount.label.contains("(DAV)") || mount.label.to_uppercase().contains("DAV"), "{}", mount.label);
    assert!(w.model.entries().iter().any(|e| e.name == "hello.txt"), "browse the share");
    // copy out of the share and back in again, through the app's own copy and paste
    let local = tempfile::tempdir().unwrap();
    let i = w.model.entries().iter().position(|e| e.name == "hello.txt").unwrap();
    w.model.select_index(i);
    w.model.copy_selected();
    w.model.navigate_to(local.path().to_str().unwrap());
    w.model.paste();
    assert_eq!(std::fs::read_to_string(local.path().join("hello.txt")).unwrap(), "from remote", "copied out");
    std::fs::write(local.path().join("upload.txt"), "to remote").unwrap();
    w.model.refresh();
    let j = w.model.entries().iter().position(|e| e.name == "upload.txt").unwrap();
    w.model.select_index(j);
    w.model.copy_selected();
    w.model.navigate_to(&mount.path.to_string_lossy());
    w.model.paste();
    assert_eq!(std::fs::read_to_string(mount.path.join("upload.txt")).unwrap(), "to remote", "copied in");
    // the password is in the secret store only; no command line, no message, no dialog text carries it
    let secrets = network::TEST_SECRETS.lock().unwrap().clone();
    assert_eq!(secrets, [("files.example".to_string(), "ann".to_string(), "right".to_string())], "the accepted password went to the secret service, the refused one nowhere");
    for call in service.calls() {
        for arg in &call {
            assert!(!arg.contains("right") && !arg.contains("wrongpw"), "password on a command line: {call:?}");
        }
    }
    for text in [w.model.error_message.clone().unwrap_or_default(), w.model.op_notice.clone().unwrap_or_default()] {
        assert!(!text.contains("right") && !text.contains("wrongpw"), "{text}");
    }
}

#[test]
fn nfs_places_mount_and_browse_like_any_other_and_a_stopped_server_shows_offline_with_retry() {
    let service = Service::new();
    let mut w = Window::new(Theme::dark(), 1.0);
    w.open("nfs://srv.example/export");
    w.click(&Act::NetworkSubmit);
    w.settle();
    let mount = network::connections().pop().expect("mounted");
    assert_eq!(mount.uri, "nfs://srv.example/export");
    assert!(w.model.entries().iter().any(|e| e.name == "hello.txt"));
    w.click(&Act::Place(mount.path.to_string_lossy().into_owned(), mount.label.clone()));
    w.model.navigate_to(&std::env::temp_dir().to_string_lossy());
    std::thread::sleep(std::time::Duration::from_millis(80));
    w.draw();
    assert!(crate::controls::centre_of(&Act::NetworkDisconnect(mount.clone())).is_some(), "online: Disconnect");
    assert!(crate::controls::centre_of(&Act::NetworkRetry(mount.clone())).is_none());
    // the server stops: the share's folder disappears and mounting again is refused
    std::fs::remove_dir_all(&mount.path).unwrap();
    service.flag("server-down", true);
    std::thread::sleep(std::time::Duration::from_millis(80));
    w.draw();
    assert!(crate::controls::centre_of(&Act::NetworkRetry(mount.clone())).is_some(), "offline: Retry replaces Disconnect");
    assert!(crate::controls::centre_of(&Act::NetworkDisconnect(mount.clone())).is_none());
    // Retry while it is still down: says so, stays offline, the app stays responsive
    w.click(&Act::NetworkRetry(mount.clone()));
    w.settle();
    assert!(w.model.error_message.as_deref().unwrap_or("").contains("Still offline"), "{:?}", w.model.error_message);
    w.model.error_message = None; // the notice has been read; the banner would cover the sidebar's lower rows
    w.draw();
    assert!(crate::controls::centre_of(&Act::NetworkRetry(mount.clone())).is_some(), "still offline: Retry is still there: {:?} err={:?}", crate::controls::all().iter().filter(|h| matches!(h.act, Act::NetworkRetry(_) | Act::NetworkDisconnect(_) | Act::NetworkOpen)).map(|h| (h.act.clone(), h.y)).collect::<Vec<_>>(), w.model.current_path_str());
    // the server comes back: Retry mounts it again and opens it
    service.flag("server-down", false);
    w.click(&Act::NetworkRetry(mount.clone()));
    w.settle();
    assert!(w.model.error_message.is_none());
    assert_eq!(std::path::PathBuf::from(w.model.current_path_str()), mount.path, "reconnected and opened");
    std::thread::sleep(std::time::Duration::from_millis(80));
    w.draw();
    assert!(crate::controls::centre_of(&Act::NetworkDisconnect(mount.clone())).is_some(), "online again");
}
