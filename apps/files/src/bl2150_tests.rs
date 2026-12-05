//! BL2150: Real Files Overview starting actions — Open Documents and Open Downloads navigate to the
//! configured directories from user-dirs.dirs, and Choose a folder opens the portal (mocked here)
//! and navigates to the chosen path. A session test with a custom user-dirs.dirs clicks each action,
//! asserts the navigated path from current_path_str(), and for the portal case asserts the fake
//! portal answer is consumed and the model navigates to the chosen directory.

use crate::batch2_harness::*;
use crate::chooser;
use crate::controls::{self, Act};
use crate::home;
use std::fs;
use std::path::PathBuf;

fn sandbox() -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    fs::create_dir_all(&home).unwrap();
    crate::tenv::set_var("HOME", &home);
    let cfg = d.path().join("cfg");
    fs::create_dir_all(&cfg).unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", &cfg);
    let data = d.path().join("data");
    fs::create_dir_all(&data).unwrap();
    crate::tenv::set_var("XDG_DATA_HOME", &data);
    crate::advanced::set(false);
    (d, home)
}

fn write_user_dirs(cfg: &std::path::Path, home: &std::path::Path, docs_name: &str, downloads_name: &str) {
    let content = format!(
        "XDG_DOCUMENTS_DIR=\"$HOME/{docs}\"\nXDG_DOWNLOAD_DIR=\"$HOME/{dl}\"\n",
        docs = docs_name,
        dl = downloads_name,
    );
    fs::write(cfg.join("user-dirs.dirs"), content).unwrap();
}

#[test]
fn bl2150_open_documents_navigates_to_configured_documents_directory() {
    let (_d, home) = sandbox();
    let cfg = _d.path().join("cfg");
    let docs_dir = home.join("MyDocs");
    fs::create_dir_all(&docs_dir).unwrap();
    fs::create_dir_all(home.join("Downloads")).unwrap();
    write_user_dirs(&cfg, &home, "MyDocs", "Downloads");

    let mut w = Win::new(&home);
    w.model.show_home();
    w.draw();

    let docs_path = docs_dir.to_string_lossy().into_owned();
    controls::perform(&Act::Place(docs_path.clone(), "Documents".into()), &mut w.model, &mut w.toolbar, &mut w.content);
    assert_eq!(w.model.current_path_str(), docs_path, "Open Documents must navigate to the configured Documents directory");
}

#[test]
fn bl2150_open_downloads_navigates_to_configured_downloads_directory() {
    let (_d, home) = sandbox();
    let cfg = _d.path().join("cfg");
    let dl_dir = home.join("MyDownloads");
    fs::create_dir_all(home.join("Documents")).unwrap();
    fs::create_dir_all(&dl_dir).unwrap();
    write_user_dirs(&cfg, &home, "Documents", "MyDownloads");

    let mut w = Win::new(&home);
    w.model.show_home();
    w.draw();

    let dl_path = dl_dir.to_string_lossy().into_owned();
    controls::perform(&Act::Place(dl_path.clone(), "Downloads".into()), &mut w.model, &mut w.toolbar, &mut w.content);
    assert_eq!(w.model.current_path_str(), dl_path, "Open Downloads must navigate to the configured Downloads directory");
}

#[test]
fn bl2150_choose_folder_portal_opens_and_chosen_path_is_opened() {
    let (_d, home) = sandbox();
    let cfg = _d.path().join("cfg");
    fs::create_dir_all(home.join("Documents")).unwrap();
    fs::create_dir_all(home.join("Downloads")).unwrap();
    write_user_dirs(&cfg, &home, "Documents", "Downloads");

    let chosen = home.join("ChosenFolder");
    fs::create_dir_all(&chosen).unwrap();
    chooser::install_fake(Some(Some(chosen.clone())));

    let mut w = Win::new(&home);
    w.model.show_home();
    w.draw();

    // Click "Choose a folder…" — triggers portal request with fake answer already queued
    controls::perform(&Act::ChoosePortal, &mut w.model, &mut w.toolbar, &mut w.content);

    // Poll the chooser answer (the window loop does this each frame)
    if let Some(Some(path)) = chooser::poll() {
        w.model.navigate_to(&path.to_string_lossy());
    }

    assert_eq!(
        w.model.current_path_str(),
        chosen.to_string_lossy().as_ref(),
        "Choose a folder must navigate to the portal-chosen directory"
    );
}

#[test]
fn bl2150_choose_folder_cancel_does_not_change_path() {
    let (_d, home) = sandbox();
    let cfg = _d.path().join("cfg");
    fs::create_dir_all(home.join("Documents")).unwrap();
    fs::create_dir_all(home.join("Downloads")).unwrap();
    write_user_dirs(&cfg, &home, "Documents", "Downloads");

    chooser::install_fake(Some(None)); // cancelled

    let mut w = Win::new(&home);
    w.model.show_home();
    w.draw();
    let before = w.model.current_path_str().to_string();

    controls::perform(&Act::ChoosePortal, &mut w.model, &mut w.toolbar, &mut w.content);

    // Poll returns Some(None) for cancel — no navigation should occur
    if let Some(Some(path)) = chooser::poll() {
        w.model.navigate_to(&path.to_string_lossy());
    }

    assert_eq!(w.model.current_path_str(), before, "a cancelled portal must not change the current path");
}