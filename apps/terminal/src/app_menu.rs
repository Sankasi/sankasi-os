//! BL2977: the Terminal's application menu for the top bar: File (New Window, New Tab, Close Tab), Edit (Copy, Paste, Select All) and
//! View (Zoom In, Zoom Out, Reset Zoom), published as a model; the commands that come back are the terminal's own action ids (the ones the
//! keymap and the command palette run), so a menu item does what its shortcut does, in the active tab's focused pane (the pane last
//! focused).

use crate::keymap::Keymap;
use sankasi_appmenu::{Group, Item, Model};

pub const APP_ID: &str = "sankasi-terminal";
/// The one command that is not an action of the window: another Terminal process.
pub const NEW_WINDOW: &str = "new_window";

/// BL3202: Help menu command ids (not window actions — handled specially in main.rs).
pub const HELP_SHORTCUTS: &str = "help_shortcuts";
pub const HELP_USER_GUIDE: &str = "help_user_guide";
pub const HELP_ABOUT: &str = "help_about";

pub fn model(keymap: &Keymap) -> Model {
    let item = |label: &str, command: &str| Item { label: label.into(), command: command.into(), shortcut: keymap.combo_for(command).map(|c| c.to_text()), separator: false, enabled: true };
    Model {
        groups: vec![
            Group { title: "File".into(), items: vec![item("New Window", NEW_WINDOW), item("New Tab", "new_tab"), item("Close Tab", "close_tab")] },
            Group { title: "Edit".into(), items: vec![item("Copy", "copy"), item("Paste", "paste"), item("Select All", "select_all")] },
            Group { title: "View".into(), items: vec![item("Zoom In", "zoom_in"), item("Zoom Out", "zoom_out"), item("Reset Zoom", "zoom_reset")] },
            // BL3202: Help menu (rightmost) with Keyboard Shortcuts, User Guide, About.
            Group { title: "Help".into(), items: vec![
                item("Keyboard Shortcuts", HELP_SHORTCUTS),
                item("User Guide", HELP_USER_GUIDE),
                item("About", HELP_ABOUT),
            ]},
        ],
    }
}

/// BL3202: AppInfo for the Terminal's About dialog.
pub fn app_info() -> sankasi_appui::help_menu::AppInfo {
    sankasi_appui::help_menu::AppInfo {
        app_id: APP_ID,
        app_name: "Terminal",
        version: env!("CARGO_PKG_VERSION"),
        credits: "Sankasi OS Team",
    }
}

/// Another Terminal window: the same program again.
pub fn new_window() {
    match std::env::current_exe().and_then(|exe| std::process::Command::new(exe).spawn()) {
        Ok(_) => {}
        Err(e) => eprintln!("sankasi-terminal: new window: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_has_file_edit_and_view_with_the_keymaps_shortcuts() {
        let m = model(&Keymap::defaults());
        let titles: Vec<&str> = m.groups.iter().map(|g| g.title.as_str()).collect();
        // BL3202: Help menu added as rightmost group.
        assert_eq!(titles, ["File", "Edit", "View", "Help"]);
        let labels = |g: usize| m.groups[g].items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>();
        assert_eq!(labels(0), ["New Window", "New Tab", "Close Tab"]);
        assert_eq!(labels(1), ["Copy", "Paste", "Select All"]);
        assert_eq!(labels(2), ["Zoom In", "Zoom Out", "Reset Zoom"]);
        assert_eq!(labels(3), ["Keyboard Shortcuts", "User Guide", "About"]);
        let sc = |l: &str| m.groups.iter().flat_map(|g| &g.items).find(|i| i.label == l).unwrap().shortcut.clone();
        assert!(sc("New Tab").is_some_and(|s| s.contains("T")), "the keymap's shortcut for New Tab: {:?}", sc("New Tab"));
        assert!(sc("Copy").is_some());
        assert_eq!(sc("New Window"), None);
    }

    #[test]
    fn menu_commands_run_in_the_window_as_their_shortcuts_do() {
        use crate::config::TermConfig;
        use crate::tabs::TabManager;
        struct NoClip;
        impl crate::shortcuts::ClipboardIo for NoClip {
            fn set_text(&mut self, _: &str) {}
            fn read_text(&mut self) -> Option<String> {
                None
            }
        }
        let d = tempfile::tempdir().unwrap();
        let mut config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let mut prefs = crate::PrefsDialog::default();
        // the terminal publishes its menu and listens; the top bar reads the model and sends New Tab, then Close Tab
        sankasi_appmenu::publish(d.path(), APP_ID, &model(&Keymap::defaults())).unwrap();
        let mut inbox = sankasi_appmenu::Inbox::create(d.path(), APP_ID).unwrap();
        let m = sankasi_appmenu::load(d.path(), "sankasi-terminal.desktop").unwrap();
        let command = |l: &str| m.groups.iter().flat_map(|g| &g.items).find(|i| i.label == l).unwrap().command.clone();
        assert!(sankasi_appmenu::send(d.path(), "sankasi-terminal.desktop", &command("New Tab")));
        let ran = crate::run_menu_commands(&mut inbox, &mut config, &mut font, &mut tabs, &mut NoClip, (800, 600), &mut prefs);
        assert_eq!((ran, tabs.len()), (1, 2), "New Tab made a tab");
        sankasi_appmenu::send(d.path(), "sankasi-terminal", &command("Close Tab"));
        sankasi_appmenu::send(d.path(), "sankasi-terminal", &command("Select All"));
        sankasi_appmenu::send(d.path(), "sankasi-terminal", &command("Zoom In"));
        sankasi_appmenu::send(d.path(), "sankasi-terminal", "no_such_command");
        let before = config.font_size;
        let ran = crate::run_menu_commands(&mut inbox, &mut config, &mut font, &mut tabs, &mut NoClip, (800, 600), &mut prefs);
        assert_eq!(ran, 3, "three known commands ran, the unknown one was dropped");
        assert_eq!(tabs.len(), 1, "Close Tab closed one");
        assert!(config.font_size >= before, "Zoom In did not shrink the text");
    }
}
