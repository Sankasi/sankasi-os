//! BL3436: Files on a private accessibility bus: the real tree of the Files home window read by a python3-gi Atspi client (what Orca does).
use crate::batch2_harness::*;
use std::fs;

fn files_tree() -> sankasi_a11y::Tree {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    fs::create_dir_all(home.join("Documents")).unwrap();
    crate::tenv::set_var("HOME", &home);
    crate::tenv::set_var("XDG_CONFIG_HOME", d.path().join("cfg"));
    crate::tenv::set_var("XDG_DATA_HOME", d.path().join("data"));
    fs::create_dir_all(d.path().join("data")).unwrap();
    let mut w = Win::new(&home);
    w.model.show_home();
    w.draw();
    let content = crate::view::ContentView::new();
    let mut focus = crate::focusnav::FilesFocus::new();
    focus.sync();
    crate::a11y_tree::tree(&w.model, &content, &focus, (W, H), &crate::sidebar::Sidebar::new())
}

/// The app half: serves the real tree (run by the driver below).
#[test]
#[ignore]
fn serve_atspi_for_the_headless_test() {
    sankasi_a11y::testing::serve("sankasi-files", &files_tree(), 40);
}

#[test]
fn bl3436_a_screen_reader_reads_the_files_window_on_a_private_accessibility_bus() {
    use sankasi_a11y::testing::{run_headless, Outcome};
    let exe = std::env::current_exe().unwrap();
    let args = ["--ignored", "--exact", "bl3436_a11y_e2e::serve_atspi_for_the_headless_test", "--nocapture"];
    match run_headless("sankasi-files", &exe, &args, &[("entry", "Search"), ("entry", "Path"), ("button", "Back"), ("button", "New folder")], Some(("New folder", "Activate"))) {
        Outcome::Skipped(why) => eprintln!("SKIP: {why}"),
        Outcome::Passed(text) => eprintln!("{text}"),
        Outcome::Failed(text) => panic!("AT-SPI session failed:\n{text}"),
    }
}
