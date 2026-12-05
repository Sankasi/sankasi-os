//! BL1858: the About pane's report controls through real draws and clicks, on a fixture machine.
use crate::panels::hits::{self, Act};
use crate::state::SettingsState;
use crate::system_report::{self, fixture::*};
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

struct Private {
    _dir: tempfile::TempDir,
    previous: Option<String>,
}
impl Private {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let previous = crate::tenv::var("HOME").ok();
        crate::tenv::set_var("HOME", dir.path());
        system_report::install(Some(Box::new(Fixture)));
        system_report::set_identifiers(false);
        Self { _dir: dir, previous }
    }
}
impl Drop for Private {
    fn drop(&mut self) {
        system_report::install(None);
        system_report::set_identifiers(false);
        match &self.previous {
            Some(v) => crate::tenv::set_var("HOME", v),
            None => crate::tenv::remove_var("HOME"),
        }
    }
}

fn about() -> SettingsState {
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some("About")).expect("About is navigable"));
    state
}

fn render(state: &SettingsState) {
    let mut pixels = Renderer::new(1280, 1800);
    let theme = Theme::dark();
    pixels.clear(theme.bg);
    state.draw_active_panel(&mut pixels, &theme, &mut FontCache::new(13.0), 272, 16, 944);
}

fn click(state: &mut SettingsState, act: Act) {
    render(state);
    let (x, y) = hits::centre_of(&act).unwrap_or_else(|| panic!("{act:?} is not drawn as a control"));
    state.handle_click(x, y);
    assert_eq!(hits::performed().last(), Some(&act));
}

#[test]
fn bl1858_copy_report_puts_the_same_text_on_the_clipboard_without_identifiers_by_default() {
    let _p = Private::new();
    let mut state = about();
    click(&mut state, Act::CopyReport);
    let clip = crate::panels::take_pending_clipboard().expect("Copy report queued the clipboard text");
    let expected = system_report::generate(&Fixture, false);
    assert_eq!(clip, expected, "the clipboard holds exactly the report");
    assert!(!clip.contains(SYSTEM_SERIAL) && !clip.contains(DISK_SERIAL) && !clip.contains("aa:bb:cc"), "no identifiers by default");
    for section in ["[Product]", "[Kernel]", "[Processor]", "[Memory]", "[Graphics]", "[Disks]", "[Displays]", "[Drivers]"] {
        assert!(clip.contains(section), "{section}");
    }
}

#[test]
fn bl1858_the_include_identifiers_switch_adds_them_to_the_copy_and_the_file() {
    let _p = Private::new();
    let mut state = about();
    click(&mut state, Act::ReportIdentifiers);
    assert!(system_report::include_identifiers());
    click(&mut state, Act::CopyReport);
    let clip = crate::panels::take_pending_clipboard().unwrap();
    assert_eq!(clip, system_report::generate(&Fixture, true));
    assert!(clip.contains(SYSTEM_SERIAL) && clip.contains(DISK_SERIAL) && clip.contains(MAC), "identifiers present with the switch on");
    // Save to Files writes that same text
    click(&mut state, Act::SaveReport);
    let path = std::path::PathBuf::from(crate::tenv::var("HOME").unwrap()).join("Documents/Sankasi System Report.txt");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), clip, "the file holds the same report as the clipboard");
    // and off again: back to the plain report
    click(&mut state, Act::ReportIdentifiers);
    click(&mut state, Act::SaveReport);
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(!saved.contains(SYSTEM_SERIAL) && saved == system_report::generate(&Fixture, false));
}

#[test]
fn bl1858_the_older_system_report_button_still_writes_the_report() {
    let _p = Private::new();
    let r = hits::perform(&Act::SystemReport).unwrap();
    assert!(r.contains("Sankasi System Report.txt"), "{r}");
    let text = std::fs::read_to_string(crate::system_info::write_system_report().unwrap()).unwrap();
    assert!(text.starts_with("Sankasi OS") && text.contains("Kernel:") && text.contains("CPU:") && text.contains("Memory:"));
}
