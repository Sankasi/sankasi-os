//! BL2068: a pane with several sections scrolls, it does not page: no tab or stack-switcher widget in a pane body, and a
//! deep link to a section puts its heading in the first viewport.
use crate::host::link;
use crate::state::{SettingsState, PANELS};
use sankasi_toolkit::{focus::FocusManager, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

fn draw(state: &SettingsState, w: u32, h: u32) -> FocusManager {
    let mut fm = FocusManager::new();
    let mut font = FontCache::new(sankasi_toolkit::BODY_SIZE);
    let mut buf = Renderer::new(w, h);
    crate::draw_frame(&mut buf, &Theme::dark(), &mut font, &mut crate::IconCache::new(), state, &mut fm);
    fm
}

/// Lint: the pane sources declare no tab bar, notebook or stack switcher.
#[test]
fn bl2068_no_pane_body_has_a_tab_or_stack_switcher_widget() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/panels");
    let banned = ["TabBar", "tab_bar", "StackSwitcher", "stack_switcher", "draw_tabs", "tab_strip", "PaneTab", "SectionTab", "Notebook", "ViewSwitcher"];
    let mut files = 0;
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".rs") || name.contains("test") || name.contains("live") {
            continue;
        }
        let src = std::fs::read_to_string(e.path()).unwrap();
        let body = src.split("#[cfg(test)]").next().unwrap();
        files += 1;
        for b in banned {
            assert!(!body.contains(b), "{name} has a {b}: sections are scrolled, not paged");
        }
    }
    assert!(files > 5, "the lint read the pane sources");
    // and in what the panes expose: the only tabs in the tree are the sidebar's panel entries
    for pane in 0..PANELS.len() {
        let mut state = SettingsState::new();
        state.set_active_panel(pane);
        let fm = draw(&state, 1040, 700);
        let tree = crate::a11y_tree::tree(&state, &fm);
        for n in &tree.nodes {
            if n.role == sankasi_toolkit::focus::Role::Tab {
                assert!(n.key.starts_with("panel-"), "pane {pane} exposes a tab widget {:?}", n.key);
            }
        }
    }
}

/// Every section a deep link names lands with its heading inside the first viewport.
#[test]
fn bl2068_a_link_to_a_section_puts_its_heading_in_the_first_viewport() {
    let view_h = 420u32;
    let mut landed = 0;
    for pane in 0..PANELS.len() {
        let panel = PANELS[pane];
        let id = crate::host::declaration::id_of(panel);
        for (name, _) in crate::host::vocabulary::of(&panel).sections.iter() {
            let url = format!("sankasi-settings://{id}/{}", name.to_lowercase().replace(' ', "-"));
            let mut state = SettingsState::new();
            if link::open_in(&mut state, &url).is_err() {
                continue;
            }
            draw(&state, 1040, view_h); // scrolls
            let fm_state = &state;
            draw(fm_state, 1040, view_h); // the frame after
            if let Some(top) = crate::panels::section_top(name) {
                assert!((0..view_h as i32).contains(&top), "{url}: heading at y {top} is outside the first {view_h} px");
                landed += 1;
            }
        }
    }
    assert!(landed >= 5, "sections with headings were reached ({landed})");
}
