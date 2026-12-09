//! The Calendar's application menu: the model the top bar shows for the focused app (look-and-feel 2.3), written in the same file form as
//! Files' (`$XDG_RUNTIME_DIR/sankasi/app-menus/<app>.json`). Items carry a command id; the window runs the same commands from its keys.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub label: &'static str,
    pub command: &'static str,
    pub shortcut: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub title: &'static str,
    pub items: Vec<Item>,
}

pub fn app_menu() -> Vec<Group> {
    let it = |label, command, shortcut| Item { label, command, shortcut };
    vec![
        Group { title: "File", items: vec![it("New Event", "calendar.new-event", Some("Ctrl+N")), it("Import\u{2026}", "calendar.import", Some("Ctrl+I")), it("Close Window", "calendar.close", Some("Ctrl+W"))] },
        Group {
            title: "View",
            items: vec![it("Month", "calendar.view-month", Some("Ctrl+1")), it("Week", "calendar.view-week", Some("Ctrl+2")), it("Day", "calendar.view-day", Some("Ctrl+3")), it("Today", "calendar.today", Some("Ctrl+T")), it("Previous", "calendar.prev", None), it("Next", "calendar.next", None)],
        },
    ]
}

/// The menu as the top bar's model (`sankasi-appmenu`).
pub fn model() -> sankasi_appmenu::Model {
    sankasi_appmenu::Model {
        groups: app_menu()
            .into_iter()
            .map(|g| sankasi_appmenu::Group {
                title: g.title.to_string(),
                items: g.items.into_iter().map(|i| sankasi_appmenu::Item { label: i.label.to_string(), command: i.command.to_string(), shortcut: i.shortcut.map(String::from), separator: false, enabled: true }).collect(),
            })
            .collect(),
    }
}

/// Hand the menu to the top bar: one file in the runtime folder.
pub fn publish(runtime_dir: &Path) -> std::io::Result<PathBuf> {
    sankasi_appmenu::publish(runtime_dir, "sankasi-calendar", &model())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_menu_has_import_with_its_shortcut_and_the_model_is_published() {
        let m = app_menu();
        assert_eq!(m[0].title, "File");
        let import = m[0].items.iter().find(|i| i.command == "calendar.import").unwrap();
        assert_eq!((import.label, import.shortcut), ("Import\u{2026}", Some("Ctrl+I")));
        let d = tempfile::tempdir().unwrap();
        let f = publish(d.path()).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap();
        assert_eq!(v["app"], "sankasi-calendar");
        assert_eq!(v["menu"][0]["items"][1]["label"], "Import\u{2026}");
        assert_eq!(sankasi_appmenu::load(d.path(), "sankasi-calendar"), Some(model()), "the top bar reads back what was published");
    }
}
