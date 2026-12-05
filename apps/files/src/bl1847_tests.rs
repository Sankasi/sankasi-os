//! BL1847: Connect to Server with history, Remember password and inline errors, over the fake gvfs of the BL1205 tests.
use super::bl1205_tests::{Service, Window};
use crate::{controls::Act, dialogs::ActiveDialog, network};
use sankasi_ui::theme::Theme;

fn dialog(w: &Window) -> network::ConnectDialog {
    match &w.model.active_dialog {
        Some(ActiveDialog::Network(d)) => d.clone(),
        _ => panic!("the Connect dialog should be open"),
    }
}

fn connect(w: &mut Window, uri: &str) {
    w.open(uri);
    w.click(&Act::NetworkSubmit);
    w.settle();
}

fn history_file() -> String {
    std::fs::read_to_string(network::history_path()).unwrap_or_default()
}

#[test]
fn every_scheme_the_row_names_is_accepted_and_a_password_in_the_address_is_not() {
    for ok in ["smb://nas.example/docs", "sftp://ann@host.example/p", "ftp://files.example/pub", "dav://files.example/dav", "davs://files.example/dav"] {
        assert!(network::normalize(ok).is_ok(), "{ok}");
    }
    assert!(network::normalize("ftp://ann:secret@files.example/pub").is_err(), "no password in an address, so none in the history");
    assert!(network::normalize("gopher://x/y").is_err());
}

#[test]
fn two_connections_make_a_newest_first_history_with_no_password_in_the_file() {
    let service = Service::new();
    network::ISOLATED_SECRETS.with(|s| *s.borrow_mut() = Some(std::sync::Arc::new(std::sync::Mutex::new(Vec::new()))));
    let mut w = Window::new(Theme::dark(), 1.0);
    connect(&mut w, "smb://nas.example/docs");
    assert!(w.model.active_dialog.is_none(), "connected");
    connect(&mut w, "sftp://ann@host.example/projects");
    assert_eq!(network::history(), ["sftp://ann@host.example/projects", "smb://nas.example/docs"], "newest first");
    // a third connection, to a server that wants a password
    std::fs::write(service.root_path().join("password"), "hunter2\n").unwrap();
    w.open("dav://files.example/dav");
    w.click(&Act::NetworkSubmit);
    w.settle();
    assert!(dialog(&w).needs_credentials);
    assert!(crate::handle_text(&mut w.model, "ann"));
    assert!(network::key(&mut w.model, 28, None));
    assert!(crate::handle_text(&mut w.model, "hunter2"));
    w.click(&Act::NetworkSubmit);
    w.settle();
    assert!(w.model.active_dialog.is_none(), "connected with the password");
    assert_eq!(network::history()[0], "dav://files.example/dav");
    assert_eq!(network::history().len(), 3);
    let file = history_file();
    assert!(!file.contains("hunter2") && !file.contains("password"), "no password in the history file: {file}");
    assert!(file.contains("dav://files.example/dav"));
    // reconnecting to an old address moves it to the top instead of repeating it
    network::push_history("smb://nas.example/docs");
    assert_eq!(network::history()[0], "smb://nas.example/docs");
    assert_eq!(network::history().len(), 3);
}

#[test]
fn remember_password_is_offered_defaults_to_the_secret_service_and_can_be_switched_off() {
    let service = Service::new();
    std::fs::write(service.root_path().join("password"), "s3cret\n").unwrap();
    for (remember, want) in [(true, 1usize), (false, 0usize)] {
        let sink = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        network::ISOLATED_SECRETS.with(|s| *s.borrow_mut() = Some(sink.clone()));
        let mut w = Window::new(Theme::dark(), 1.0);
        let uri = if remember { "dav://one.example/dav" } else { "dav://two.example/dav" };
        w.open(uri);
        w.click(&Act::NetworkSubmit);
        w.settle();
        assert!(dialog(&w).needs_credentials);
        assert!(!dialog(&w).forget_password, "remembering is the default");
        assert!(crate::controls::centre_of(&Act::NetworkRemember).is_some(), "the box is a painted control");
        if !remember {
            w.click(&Act::NetworkRemember);
            assert!(dialog(&w).forget_password);
        }
        assert!(crate::handle_text(&mut w.model, "ann"));
        assert!(network::key(&mut w.model, 28, None));
        assert!(crate::handle_text(&mut w.model, "s3cret"));
        w.click(&Act::NetworkSubmit);
        w.settle();
        assert!(w.model.active_dialog.is_none());
        let stored: Vec<_> = sink.lock().unwrap().clone();
        assert_eq!(stored.len(), want, "remember = {remember}: {stored:?}");
        if remember {
            assert_eq!(stored[0], ("one.example".to_string(), "ann".to_string(), "s3cret".to_string()));
        }
        assert!(!history_file().contains("s3cret"));
    }
}

#[test]
fn the_dialog_lists_the_last_ten_removable_one_by_one_and_clear_all() {
    let _service = Service::new();
    for i in 0..12 {
        network::push_history(&format!("smb://host{i}.example/share"));
    }
    let h = network::history();
    assert_eq!(h.len(), 10, "only the last ten");
    assert_eq!(h[0], "smb://host11.example/share");
    assert_eq!(h[9], "smb://host2.example/share");
    let mut w = Window::new(Theme::dark(), 1.0);
    w.click(&Act::NetworkOpen);
    assert_eq!(dialog(&w).history.len(), 10);
    for i in 0..10 {
        assert!(crate::controls::centre_of(&Act::NetworkHistory(i)).is_some(), "row {i} is a painted control");
        assert!(crate::controls::centre_of(&Act::NetworkHistoryRemove(i)).is_some());
    }
    assert!(crate::controls::centre_of(&Act::NetworkHistoryClear).is_some());
    // choosing an entry fills the address
    w.click(&Act::NetworkHistory(3));
    assert_eq!(dialog(&w).address, "smb://host8.example/share");
    // remove one by one
    w.click(&Act::NetworkHistoryRemove(0));
    assert_eq!(dialog(&w).history.len(), 9);
    assert_eq!(dialog(&w).history[0], "smb://host10.example/share");
    assert!(!network::history().contains(&"smb://host11.example/share".to_string()), "gone from the file too");
    w.click(&Act::NetworkHistoryRemove(0));
    assert_eq!(network::history().len(), 8);
    // clear all
    w.click(&Act::NetworkHistoryClear);
    assert!(dialog(&w).history.is_empty());
    assert!(network::history().is_empty());
    assert!(crate::controls::centre_of(&Act::NetworkHistoryClear).is_none(), "nothing left to clear");
    assert_eq!(history_file().trim(), "[]");
}

#[test]
fn a_failed_mount_shows_an_inline_error_with_the_reason_and_is_not_remembered() {
    let service = Service::new();
    service.flag("server-down", true);
    let mut w = Window::new(Theme::dark(), 1.0);
    connect(&mut w, "smb://down.example/docs");
    let d = dialog(&w);
    assert!(d.error.as_deref().unwrap_or("").contains("Connection refused"), "the reason is shown inline: {:?}", d.error);
    assert!(!d.busy);
    assert!(network::history().is_empty(), "an address that did not connect is not remembered");
    assert!(network::connections().is_empty());
    // the dialog stays open and usable: a second try once the server is back works and is remembered
    service.flag("server-down", false);
    w.click(&Act::NetworkSubmit);
    w.settle();
    assert!(w.model.active_dialog.is_none());
    assert_eq!(network::history(), ["smb://down.example/docs"]);
}

#[test]
fn an_address_typed_into_the_location_bar_with_ctrl_l_connects() {
    let _service = Service::new();
    let mut w = Window::new(Theme::dark(), 1.0);
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 38, false, true, false); // Ctrl+L
    assert!(w.model.path_edit.is_some(), "the location bar is editing");
    w.model.path_edit_fresh = true;
    for ch in "ftp://files.example/pub".chars() {
        w.model.path_edit_type(ch);
    }
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 28, false, false, false); // Enter
    w.settle();
    assert!(w.model.active_dialog.is_none(), "connected through the dialog");
    assert!(w.model.path_edit.is_none());
    assert_eq!(network::history(), ["ftp://files.example/pub"]);
    assert!(w.model.current_path_str().contains("/gvfs/"), "now browsing the mount: {}", w.model.current_path_str());
    assert!(w.model.entries().iter().any(|e| e.name == "hello.txt"));
}
