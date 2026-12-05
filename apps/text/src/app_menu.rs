//! BL3491 to BL3493: the editor's menu in the top bar (the app menu protocol, `sankasi-appmenu`): File (Open, Save, Save As), Open Recent (the last
//! ten files, or "No recent files"), and View (Split Right or Unsplit, Word Wrap, Line Numbers). A command from the bar arrives on the app's
//! inbox as one id per line; [`parse`] turns it into a [`Cmd`] for `App::menu_command`.

use crate::recent::{self, Recent};
use sankasi_appmenu::{Group, Item, Model};

pub const APP_ID: &str = "sankasi-text";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cmd {
    Open,
    Save,
    SaveAs,
    OpenRecent(usize),
    SplitRight,
    Unsplit,
    WordWrap,
    LineNumbers,
}

pub fn parse(id: &str) -> Option<Cmd> {
    let id = id.trim();
    if let Some(n) = id.strip_prefix("open-recent:") {
        return n.parse().ok().map(Cmd::OpenRecent);
    }
    Some(match id {
        "open" => Cmd::Open,
        "save" => Cmd::Save,
        "save-as" => Cmd::SaveAs,
        "split-right" => Cmd::SplitRight,
        "unsplit" => Cmd::Unsplit,
        "word-wrap" => Cmd::WordWrap,
        "line-numbers" => Cmd::LineNumbers,
        _ => return None,
    })
}

fn item(label: &str, command: &str, shortcut: Option<&str>) -> Item {
    Item { label: label.into(), command: command.into(), shortcut: shortcut.map(String::from), separator: false, enabled: true }
}

/// The checked state of a toggle, as the menu can say it: a leading tick.
fn toggle(label: &str, on: bool) -> String {
    format!("{}{label}", if on { "\u{2713} " } else { "" })
}

/// The menu for the editor as it is now.
pub fn model(recent: &Recent, wrap: bool, split: bool, line_numbers: bool) -> Model {
    let mut open_recent: Vec<Item> = recent.shown().iter().enumerate().map(|(i, p)| item(&recent::label(p), &format!("open-recent:{i}"), None)).collect();
    if open_recent.is_empty() {
        // the empty state: one row that does nothing, in the muted ink
        open_recent.push(Item { label: recent::EMPTY_LABEL.into(), command: String::new(), shortcut: None, separator: false, enabled: false });
    }
    Model {
        groups: vec![
            Group { title: "File".into(), items: vec![item("Open\u{2026}", "open", Some("Ctrl+O")), item("Save", "save", Some("Ctrl+S")), item("Save As\u{2026}", "save-as", Some("Ctrl+Shift+S"))] },
            Group { title: "Open Recent".into(), items: open_recent },
            Group {
                title: "View".into(),
                items: vec![
                    if split { item("Unsplit", "unsplit", None) } else { item("Split Right", "split-right", None) },
                    item(&toggle("Word Wrap", wrap), "word-wrap", None),
                    item(&toggle("Line Numbers", line_numbers), "line-numbers", Some("Ctrl+Shift+L")),
                ],
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn commands_round_trip() {
        for (id, c) in [("open", Cmd::Open), ("save", Cmd::Save), ("save-as", Cmd::SaveAs), ("split-right", Cmd::SplitRight), ("unsplit", Cmd::Unsplit), ("word-wrap", Cmd::WordWrap), ("line-numbers", Cmd::LineNumbers), ("open-recent:3", Cmd::OpenRecent(3))] {
            assert_eq!(parse(id), Some(c));
        }
        assert_eq!(parse("nonsense"), None);
        assert_eq!(parse("open-recent:x"), None);
    }

    #[test]
    fn the_empty_recent_menu_says_so_in_one_row_that_does_nothing() {
        let m = model(&Recent::in_memory(), false, false, true);
        let g = m.groups.iter().find(|g| g.title == "Open Recent").unwrap();
        assert_eq!(g.items.len(), 1);
        assert_eq!(g.items[0].label, "No recent files");
        assert!(!g.items[0].enabled && g.items[0].command.is_empty());
    }

    #[test]
    fn the_view_menu_names_what_a_click_does_and_ticks_what_is_on() {
        let off = model(&Recent::in_memory(), false, false, false);
        let v = off.groups.iter().find(|g| g.title == "View").unwrap();
        assert_eq!(v.items[0].label, "Split Right");
        assert_eq!(v.items[1].label, "Word Wrap");
        let on = model(&Recent::in_memory(), true, true, true);
        let v = on.groups.iter().find(|g| g.title == "View").unwrap();
        assert_eq!(v.items[0].label, "Unsplit");
        assert_eq!(v.items[1].label, "\u{2713} Word Wrap");
        assert_eq!(v.items[2].label, "\u{2713} Line Numbers");
        let _ = PathBuf::new();
    }
}
