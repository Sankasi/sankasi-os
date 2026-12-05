//! BL3436: Settings on a private accessibility bus: its real tree (sidebar panels and the active pane's controls) read by a python3-gi Atspi
//! client, and a press on a sidebar panel arriving as the request that switches to it.
use super::*;
use sankasi_toolkit::focus::FocusManager;

fn settings_tree() -> sankasi_a11y::Tree {
    let state = SettingsState::new();
    let mut fm = FocusManager::new();
    for _ in state.panel_labels().iter() {
        fm.register(sankasi_toolkit::Rect { x: 8.0, y: 50.0, w: 220.0, h: 36.0 });
    }
    a11y_tree::tree(&state, &fm)
}

/// The app half: serves the real tree (run by the driver below).
#[test]
#[ignore]
fn serve_atspi_for_the_headless_test() {
    sankasi_a11y::testing::serve("sankasi-settings", &settings_tree(), 40);
}

#[test]
fn bl3436_a_screen_reader_reads_settings_on_a_private_accessibility_bus() {
    use sankasi_a11y::testing::{run_headless, Outcome};
    let exe = std::env::current_exe().unwrap();
    let args = ["--ignored", "--exact", "bl3436_a11y_e2e::serve_atspi_for_the_headless_test", "--nocapture"];
    match run_headless("sankasi-settings", &exe, &args, &[("page tab", "Display"), ("page tab", "Accessibility"), ("page tab", "Updates")], Some(("Network", "Activate"))) {
        Outcome::Skipped(why) => eprintln!("SKIP: {why}"),
        Outcome::Passed(text) => eprintln!("{text}"),
        Outcome::Failed(text) => panic!("AT-SPI session failed:\n{text}"),
    }
}
