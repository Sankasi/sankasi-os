//! The crash dialog's accessibility tree: an alert dialog named by its title and described by its body, the checkbox with its state, the link,
//! the three buttons, and the preview as a region with a status line that says when the redaction toggle changes.

use crate::ui::{CrashUi, Focus, WIN};
use sankasi_a11y::provider::Request;
use sankasi_a11y::{Node, Tree};
use sankasi_toolkit::focus::Role;

impl CrashUi {
    pub fn a11y_tree(&self, h: i32) -> Tree {
        let top = (WIN.1 as i32 - h) / 2;
        let mut nodes = vec![Node { key: "dialog".into(), role: Role::Alert, name: format!("{}. {}", self.dlg.title(), crate::model::BODY_TEXT), bounds: sankasi_toolkit::Rect { x: 0.0, y: top as f32, w: 400.0, h: h as f32 }, enabled: true, focused: false, parent: None, selected: false, text: None, value: None }];
        for (r, id) in self.hits.0.iter() {
            let (role, name) = match id.as_str() {
                "check" => (Role::CheckBox, format!("{}{}", crate::model::CONSENT_LABEL, if self.dlg.consent { ", checked" } else { ", not checked" })),
                "link" => (Role::Link, crate::model::PRIVACY_LABEL.to_string()),
                "btn:dont" => (Role::Button, "Don't Send".into()),
                "btn:preview" => (Role::Button, if self.panel_open { "Hide report preview".into() } else { "Preview Report".into() }),
                "btn:send" => (Role::Button, "Send Report".into()),
                "toggle" => (Role::Button, self.dlg.redacted_label().to_string()),
                "code" => (Role::Label, "Crash report preview".into()),
                _ => continue,
            };
            let focused = match (self.focus, id.as_str()) {
                (Focus::Check, "check") | (Focus::Link, "link") | (Focus::Dont, "btn:dont") | (Focus::Preview, "btn:preview") | (Focus::Send, "btn:send") | (Focus::Toggle, "toggle") | (Focus::Code, "code") => true,
                _ => false,
            };
            nodes.push(Node { key: id.clone(), role, name, bounds: sankasi_toolkit::Rect { x: r.0 as f32, y: (r.1 + top) as f32, w: r.2 as f32, h: r.3 as f32 }, enabled: true, focused, parent: Some("dialog".into()), selected: id == "check" && self.dlg.consent, text: None, value: None });
        }
        if self.panel_open {
            let msg = if self.dlg.show_redacted { "Sensitive information is now visible" } else { "Sensitive information is hidden" };
            nodes.push(Node { key: "status".into(), role: Role::Status, name: msg.into(), bounds: sankasi_toolkit::Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }, enabled: true, focused: false, parent: Some("dialog".into()), selected: false, text: None, value: None });
        }
        Tree::new("sankasi-crash-dialog", "Crash report", nodes)
    }

    pub fn a11y_request(&mut self, req: Request) -> bool {
        match req {
            Request::Activate(k) => self.act(&k),
            Request::Focus(k) => {
                self.focus = match k.as_str() {
                    "check" => Focus::Check,
                    "link" => Focus::Link,
                    "btn:dont" => Focus::Dont,
                    "btn:preview" => Focus::Preview,
                    "btn:send" => Focus::Send,
                    "toggle" => Focus::Toggle,
                    "code" => Focus::Code,
                    _ => return false,
                };
                true
            }
            _ => false,
        }
    }
}
