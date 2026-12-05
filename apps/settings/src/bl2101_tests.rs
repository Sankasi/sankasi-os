//! BL2101: a settings link opened through the desktop opener from another application reaches the same pane for a
//! current and a previous identity, and an uninstalled pane shows a named error window.
use crate::host::declaration::PaneSet;
use crate::host::link;
use crate::state::{SettingsState, PANELS};
use sankasi_toolkit::{focus::FocusManager, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

/// What the desktop opener runs for `url`: the handler entry's Exec line with %u/%U filled in.
fn opener_args(url: &str) -> Vec<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("sankasi-settings.desktop");
    let text = std::fs::read_to_string(path).unwrap();
    assert!(
        text.lines().any(|l| l.starts_with("MimeType=") && l.contains("x-scheme-handler/sankasi-settings;")),
        "the desktop entry registers the sankasi-settings scheme"
    );
    let exec = text.lines().find_map(|l| l.strip_prefix("Exec=")).expect("an Exec line");
    exec.split_whitespace().map(|w| if w == "%u" || w == "%U" { url.to_string() } else { w.to_string() }).collect()
}

/// The window as the app starts it for the opener's command line (main's startup path), against `set`.
fn start(set: &PaneSet, url: &str) -> SettingsState {
    let args = opener_args(url);
    let mut state = SettingsState::new();
    if link::url_of(&args).is_some() {
        match link::cli_in(set, &args) {
            Some(Ok(_)) => {
                if let Err(e) = link::open_in_set(set, &mut state, &link::url_of(&args).unwrap()) {
                    state.show_link_failure(link::failure_of(&e));
                }
            }
            Some(Err(e)) => state.show_link_failure(link::failure_of(&e)),
            None => {}
        }
    }
    state
}

/// Pixels of the detail area (right of the sidebar, below the title row) that differ from its background.
fn ink(state: &SettingsState) -> usize {
    let mut buf = Renderer::new(1040, 700);
    crate::draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(sankasi_toolkit::BODY_SIZE), &mut crate::IconCache::new(), state, &mut FocusManager::new());
    let bg = buf.pixels()[600 * 1040 + 900];
    (40..200usize).flat_map(|y| (272..1000usize).map(move |x| (x, y))).filter(|&(x, y)| buf.pixels()[y * 1040 + x] != bg).count()
}

#[test]
fn bl2101_the_opener_reaches_a_current_and_a_previous_pane_and_names_a_missing_one() {
    // Display, which used to be called "screen"
    let set = PaneSet::parse("[[pane]]\nid = \"display\"\nprevious = \"screen\"\nroam = []\nvocabulary = \"vocab/display.toml\"\nsymbol = \"desktop\"\n").unwrap();
    let cur = start(&set, "sankasi-settings://display");
    assert!(cur.link_failure().is_none());
    assert!(matches!(PANELS[cur.active_panel_index()], crate::panels::Panel::Display), "the current id opens Display");
    let prev = start(&set, "sankasi-settings://screen");
    assert!(prev.link_failure().is_none(), "the previous identity resolves");
    assert_eq!(prev.active_panel_index(), cur.active_panel_index(), "the previous identity opens the same pane");
    // an unknown pane: a named error window, no pane
    let bad = start(&set, "sankasi-settings://no-such-pane");
    let f = bad.link_failure().expect("the error is shown");
    assert!(f.message.contains("no-such-pane") && f.message.contains("missing"), "names the missing component: {}", f.message);
    assert!(crate::host::failure::failure_lines(&f).iter().any(|l| l.contains("no-such-pane") && l.contains("missing")), "the window text names the pane and what is missing");
    assert!(ink(&bad) > 300, "the error is painted in the detail area");
    assert!(crate::panels::hits::all().is_empty(), "no pane controls are drawn");
    // choosing a pane leaves the error
    let mut bad = bad;
    bad.set_active_panel(0);
    assert!(bad.link_failure().is_none());
}
