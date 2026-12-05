//! The Logs Viewer's accessibility tree: the controls and the visible rows, with their names and states (docs/design/logs-viewer.md
//! 3.2: the priority dot has no text, so a row's name carries its level).

use crate::ui::{level_name, time_cell, Focus, LogsUi, LEVELS};
use sankasi_a11y::provider::Request;
use sankasi_a11y::{Node, Tree};
use sankasi_toolkit::focus::Role;

impl LogsUi {
    fn a11y_name(&self, id: &str) -> Option<(Role, String, bool)> {
        Some(match id {
            "search" => (Role::TextField, "Search logs".into(), false),
            "clear" => (Role::Button, "Clear search".into(), false),
            "range" => (Role::ComboBox, format!("Time range, {}", crate::model::TIME_RANGES[self.model.range].0), false),
            "app" => (Role::ComboBox, format!("App, {}", self.model.app.and_then(|i| self.model.apps.get(i)).map_or("All Apps".to_string(), |a| a.display_name.clone())), false),
            "follow" => (Role::Switch, "Follow new entries".into(), self.model.follow),
            "level" => (Role::ComboBox, format!("Level, {}", crate::ui::level_filter_label(self.model.filter.at_or_above)), false),
            "copy" => (Role::Button, crate::ui::COPY_MESSAGE_LABEL.into(), false),
            "detail:msg" => (Role::Label, self.selected_message().unwrap_or_default(), false),
            "export" => (Role::Button, "Export".into(), false),
            "overflow" => (Role::Button, "More filters".into(), self.overflow_open),
            "lvl:all" => (Role::Button, "Show all priorities".into(), self.model.filter.at_or_above.is_none()),
            "full" => (Role::Button, sankasi_logs_viewer::OPEN_FULL_LOG_LABEL.into(), false),
            "perm:user" => (Role::Button, "Show User Journal Only".into(), false),
            "perm:unlock" => (Role::Button, "Unlock System Logs".into(), false),
            // BL3540: the dialogs' controls
            "dlg:from" => (Role::TextField, "From date, YYYY-MM-DD".into(), false),
            "dlg:to" => (Role::TextField, "To date, YYYY-MM-DD".into(), false),
            "dlg:name" => (Role::TextField, "File name".into(), false),
            "dlg:fmt:0" => (Role::RadioButton, "Plain text (.txt)".into(), self.model.export_dialog.format == crate::bl3540_leftovers::ExportDialogFormat::Text),
            "dlg:fmt:1" => (Role::RadioButton, "JSON (.json)".into(), self.model.export_dialog.format == crate::bl3540_leftovers::ExportDialogFormat::Json),
            "dlg:cancel" => (Role::Button, "Cancel".into(), false),
            "dlg:ok" => (Role::Button, if self.modal() == crate::dialogs::Modal::Range { "Apply" } else { "Save" }.into(), false),
            _ => {
                if let Some(i) = id.strip_prefix("lvl:").and_then(|n| n.parse::<usize>().ok()) {
                    let (label, _) = crate::ui::LEVEL_MENU.get(i)?;
                    (Role::CheckBox, label.to_string(), crate::ui::level_menu_index(self.model.filter.at_or_above) == i)
                } else if let Some(i) = id.strip_prefix("hdr:").and_then(|n| n.parse::<usize>().ok()) {
                    (Role::ColumnHeader, ["Time", "Level", "Source", "Message"].get(i)?.to_string(), false)
                } else {
                    let i: usize = id.strip_prefix("row:")?.parse().ok()?;
                    let e = self.model.view().get(i)?.clone();
                    (Role::Row, format!("{}, {}, {}, {}", time_cell(&e.timestamp), level_name(e.priority), e.source, e.message), self.model.selected == Some(i))
                }
            }
        })
    }

    pub fn a11y_tree(&self) -> Tree {
        let mut nodes = Vec::new();
        let focus_id = self.focused_id();
        for (r, id) in self.hits.0.iter() {
            let Some((role, name, selected)) = self.a11y_name(id) else { continue };
            nodes.push(Node { key: id.clone(), role, name, bounds: sankasi_toolkit::Rect { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32 }, enabled: true, focused: focus_id.as_deref() == Some(id.as_str()), parent: None, selected, text: None, value: None });
        }
        let at = |y: i32, h: i32| sankasi_toolkit::Rect { x: 0.0, y: y as f32, w: self.size.0 as f32, h: h as f32 };
        if self.model.perm == crate::model::Perm::Prompt {
            nodes.push(Node { key: "permission".into(), role: Role::Alert, name: "System logs require permission. Your user journal is shown below. To view system-wide logs, grant access through the authentication prompt.".into(), bounds: at(crate::ui::TOOLBAR_H, crate::ui::PERM_H), enabled: true, focused: false, parent: None, selected: false, text: None, value: None });
        }
        if self.model.loading {
            nodes.push(Node { key: "loading".into(), role: Role::Status, name: "Loading journal".into(), bounds: at(crate::ui::TOOLBAR_H, 40), enabled: true, focused: false, parent: None, selected: false, text: None, value: None });
        } else if self.model.view().is_empty() && self.model.error.is_none() {
            nodes.push(Node { key: "empty".into(), role: Role::Status, name: "No matching log entries".into(), bounds: at(crate::ui::TOOLBAR_H, 40), enabled: true, focused: false, parent: None, selected: false, text: None, value: None });
        }
        let m = self.modal();
        if m != crate::dialogs::Modal::None {
            let (x, y, w, h) = self.modal_rect();
            nodes.push(Node { key: "dialog".into(), role: Role::Dialog, name: if m == crate::dialogs::Modal::Range { "Custom date range" } else { "Export logs" }.into(), bounds: sankasi_toolkit::Rect { x: x as f32, y: y as f32, w: w as f32, h: h as f32 }, enabled: true, focused: false, parent: None, selected: false, text: None, value: None });
        }
        Tree::new("sankasi-logs-viewer", "Logs Viewer", nodes)
    }

    fn focused_id(&self) -> Option<String> {
        match self.modal() {
            crate::dialogs::Modal::Range => return Some(["dlg:from", "dlg:to", "dlg:cancel", "dlg:ok"][self.modal_focus.min(3)].into()),
            crate::dialogs::Modal::Export => return Some(["dlg:name", "dlg:fmt:0", "dlg:fmt:1", "dlg:cancel", "dlg:ok"][self.modal_focus.min(4)].into()),
            crate::dialogs::Modal::None => {}
        }
        match self.focus {
            Focus::None => None,
            Focus::Search => Some("search".into()),
            Focus::Level(i) => Some(format!("lvl:{i}")),
            Focus::Range => Some("range".into()),
            Focus::App => Some("app".into()),
            Focus::Follow => Some("follow".into()),
            Focus::Overflow => Some("overflow".into()),
            Focus::Export => Some("export".into()),
            Focus::Perm(0) => Some("perm:user".into()),
            Focus::Perm(_) => Some("perm:unlock".into()),
            Focus::Rows => self.model.selected.map(|i| format!("row:{i}")),
        }
    }

    pub fn a11y_request(&mut self, req: Request) -> bool {
        match req {
            Request::Activate(k) if k.starts_with("dlg:") => self.modal_act(&k),
            Request::Activate(k) => self.act(&k),
            Request::Focus(k) => match k.as_str() {
                "search" => {
                    self.focus = Focus::Search;
                    true
                }
                _ if k.starts_with("dlg:") => self.modal_act(&k),
                _ if k.starts_with("row:") => self.act(&k),
                _ => false,
            },
            _ => false,
        }
    }
}
