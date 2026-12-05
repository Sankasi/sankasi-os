//! The System Monitor's accessibility tree: the tabs, the search, the End Process button, the table (its headings and the visible rows
//! with their cells in the name), the graphs as described values, and the confirmation. Press and focus requests from assistive
//! technology go through the same `act` a click does.

use crate::ui::{Focus, MonitorUi};
use sankasi_a11y::provider::Request;
use sankasi_a11y::{Node, Tree};
use sankasi_toolkit::focus::Role;

impl MonitorUi {
    pub fn a11y_name(&self, id: &str) -> Option<(Role, String)> {
        if let Some(i) = id.strip_prefix("tab:").and_then(|i| i.parse::<usize>().ok()) {
            return crate::model::Tab::ALL.get(i).map(|t| (Role::Tab, t.label().to_string()));
        }
        if let Some(c) = id.strip_prefix("hdr:").and_then(crate::model::Col::from_id) {
            let dir = if self.mon.sort == c { if self.mon.ascending { ", sorted ascending" } else { ", sorted descending" } } else { "" };
            return Some((Role::ColumnHeader, format!("{}{}", c.label(), dir)));
        }
        if let Some(pid) = id.strip_prefix("row:").and_then(|p| p.parse::<u32>().ok()) {
            let r = self.mon.rows.iter().find(|r| r.pid == pid)?;
            let energy = r.energy_uw.map(|uw| format!(", {} microwatts", crate::energy::group_digits(uw))).unwrap_or_default();
            return Some((Role::Row, format!("{}, PID {}, CPU {:.1} percent, memory {}{}", r.name, r.pid, r.cpu_pct, crate::ui::fmt_mem(r.rss_bytes), energy)));
        }
        Some(match id {
            "search" => (Role::TextField, "Search processes".into()),
            "search:clear" => (Role::Button, "Clear search".into()),
            "end" => (Role::Button, self.end_button_label().into()),
            "menu:end" => (Role::MenuItem, "End Process".into()),
            "menu:kill" => (Role::MenuItem, "Kill Process".into()),
            "dlg:cancel" => (Role::Button, "Cancel".into()),
            "dlg:confirm" => (Role::Button, self.mon.confirm.as_ref().map(|c| c.confirm_label().to_string()).unwrap_or_else(|| "End Process".into())),
            "net:log" => (Role::Button, "Logarithmic network scale".into()),
            "chart:0" => (Role::Image, format!("CPU history, {}", self.badge_text(0))),
            "chart:1" => (Role::Image, format!("Memory history, {}", self.badge_text(1))),
            "chart:2" => (Role::Image, format!("Disk history, {}", self.badge_text(2))),
            "chart:3" => (Role::Image, format!("Network history, {}", self.badge_text(3))),
            _ => return None,
        })
    }

    pub fn a11y_tree(&self) -> Tree {
        let mut nodes = Vec::new();
        if let Some(c) = &self.mon.confirm {
            nodes.push(Node { key: "dialog".into(), role: Role::Dialog, name: format!("{}. {}", c.title(), c.body()), bounds: sankasi_toolkit::Rect { x: 320.0, y: 216.0, w: 320.0, h: 180.0 }, enabled: true, focused: false, parent: None, selected: false, text: None, value: None });
        }
        let focus_id = self.focused_id();
        for (r, id) in self.hits.0.iter() {
            let Some((role, name)) = self.a11y_name(id) else { continue };
            let parent = if id.starts_with("dlg:") { Some("dialog".to_string()) } else { None };
            let selected = id.strip_prefix("row:").and_then(|p| p.parse::<u32>().ok()) == self.mon.selected && id.starts_with("row:");
            let is_tab = id.strip_prefix("tab:").and_then(|i| i.parse::<usize>().ok()).and_then(|i| crate::model::Tab::ALL.get(i)) == Some(&self.mon.tab);
            nodes.push(Node { key: id.clone(), role, name, bounds: sankasi_toolkit::Rect { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32 }, enabled: true, focused: focus_id.as_deref() == Some(id.as_str()), parent, selected: selected || is_tab, text: None, value: None });
        }
        Tree::new("sankasi-system-monitor", "System Monitor", nodes)
    }

    fn focused_id(&self) -> Option<String> {
        if self.mon.confirm.is_some() {
            return Some(if self.dlg_focus == 0 { "dlg:cancel" } else { "dlg:confirm" }.to_string());
        }
        match self.focus {
            Focus::None => None,
            Focus::Tabs => Some(format!("tab:{}", self.mon.tab.index())),
            Focus::Search => Some("search".into()),
            Focus::EndBtn => Some("end".into()),
            Focus::Rows => self.mon.selected.map(|p| format!("row:{p}")),
        }
    }

    pub fn a11y_request(&mut self, req: Request) -> bool {
        match req {
            Request::Activate(k) => self.act(&k),
            Request::Focus(k) => {
                match k.as_str() {
                    "search" => self.focus = Focus::Search,
                    "end" => self.focus = Focus::EndBtn,
                    _ if k.starts_with("tab:") => self.focus = Focus::Tabs,
                    _ if k.starts_with("row:") => {
                        self.focus = Focus::Rows;
                        if let Some(pid) = k[4..].parse().ok() {
                            self.mon.select(Some(pid));
                        }
                    }
                    _ => return false,
                }
                true
            }
            _ => false,
        }
    }
}
