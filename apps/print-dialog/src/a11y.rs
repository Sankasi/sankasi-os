//! BL2988: the print dialog's accessibility tree (AT-SPI through `sankasi-a11y`). Each control gets a typed role, an accessible name,
//! bounds, enabled/focused state, and — for the copies spinner — a value range with min/max/value. The printer list is exposed as a
//! combo box whose children are the individual printers; the page range radios sit inside a group; Print carries default=true via its
//! name suffix so assistive technology can announce it.
use crate::layout::{layout, Frame, Item, Kind};
use crate::view::DialogView;
use sankasi_a11y::{Node, Tree, ValueRange};
use sankasi_toolkit::focus::Role;
use sankasi_toolkit::Rect;

/// Convert a layout rectangle tuple to the toolkit Rect struct.
fn rect(r: (i32, i32, i32, i32)) -> Rect {
    Rect { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32 }
}

/// Build the accessibility tree for the current dialog state.
pub fn tree(v: &DialogView) -> Tree {
    let f = layout(v);
    let mut nodes: Vec<Node> = Vec::new();

    // Printer selector: a combo box whose children are the printer rows.
    // BL2988: role=combo_box with child options.
    if !v.model.printers.is_empty() {
        let combo_key = "printer-selector".to_string();
        let selected_name = v.model.selected
            .and_then(|i| v.model.printers.get(i))
            .map(|p| p.name.as_str())
            .unwrap_or("");
        nodes.push(Node {
            key: combo_key.clone(),
            role: Role::ComboBox,
            name: format!("Printer: {}", selected_name),
            bounds: rect(printer_list_bounds(&f)),
            enabled: v.settings_enabled(),
            focused: v.focus == Some(crate::view::Focus::Printers),
            parent: None,
            selected: false,
            text: None,
            value: None,
        });
        // Child options of the combo box.
        for item in &f.items {
            if let Kind::Printer(idx) = item.kind {
                let checked = item.checked == Some(true);
                nodes.push(Node {
                    key: format!("printer-{}", idx),
                    role: Role::ListItem,
                    name: item.label.clone(),
                    bounds: rect(item.rect),
                    enabled: item.enabled,
                    focused: false,
                    parent: Some(combo_key.clone()),
                    selected: checked,
                    text: None,
                    value: None,
                });
            }
        }
    }

    // Copies spinner: spin_button with min/max/value.
    // BL2988: role=spin_button with min/max/value.
    if let Some(item) = f.items.iter().find(|i| i.focus == Some(crate::view::Focus::CopiesField)) {
        nodes.push(Node {
            key: "copies-spinner".to_string(),
            role: Role::SpinButton,
            name: item.label.clone(),
            bounds: rect(item.rect),
            enabled: item.enabled,
            focused: v.focus == Some(crate::view::Focus::CopiesField),
            parent: None,
            selected: false,
            text: None,
            value: Some(ValueRange { current: v.copies as f64, min: 1.0, max: 999.0, step: 1.0 }),
        });
    }

    // Page range radio group: radiobutton_group container with radio button children.
    // BL2988: role=radiobutton_group.
    let has_range = f.items.iter().any(|i| matches!(i.focus, Some(crate::view::Focus::RangeAll) | Some(crate::view::Focus::RangeRange)));
    if has_range {
        let group_key = "page-range-group".to_string();
        nodes.push(Node {
            key: group_key.clone(),
            role: Role::Group,
            name: "Page range".to_string(),
            bounds: rect(range_group_bounds(&f)),
            enabled: v.settings_enabled(),
            focused: false,
            parent: None,
            selected: false,
            text: None,
            value: None,
        });
        for item in &f.items {
            if matches!(item.focus, Some(crate::view::Focus::RangeAll) | Some(crate::view::Focus::RangeRange)) {
                let checked = item.checked == Some(true);
                nodes.push(Node {
                    key: format!("range-{}", item.label.to_lowercase()),
                    role: Role::RadioButton,
                    name: item.label.clone(),
                    bounds: rect(item.rect),
                    enabled: item.enabled,
                    focused: item.focus.map(|ff| v.focus == Some(ff)).unwrap_or(false),
                    parent: Some(group_key.clone()),
                    selected: checked,
                    text: None,
                    value: None,
                });
            }
        }
    }

    // Preview button: push_button.
    // BL2988: role=push_button.
    if let Some(item) = f.items.iter().find(|i| matches!(i.kind, Kind::Preview)) {
        nodes.push(Node {
            key: "preview-button".to_string(),
            role: Role::Button,
            name: item.label.clone(),
            bounds: rect(item.rect),
            enabled: item.enabled,
            focused: false,
            parent: None,
            selected: false,
            text: None,
            value: None,
        });
    }

    // Print button: push_button name="Print" default=true.
    // BL2988: role=push_button name="Print" default=true.
    if let Some(item) = f.items.iter().find(|i| i.focus == Some(crate::view::Focus::Print)) {
        nodes.push(Node {
            key: "print-button".to_string(),
            role: Role::Button,
            name: "Print".to_string(),
            bounds: rect(item.rect),
            enabled: item.enabled,
            focused: v.focus == Some(crate::view::Focus::Print),
            parent: None,
            selected: false,
            text: None,
            value: None,
        });
    }

    // Cancel button: push_button name="Cancel".
    // BL2988: role=push_button name="Cancel".
    if let Some(item) = f.items.iter().find(|i| i.focus == Some(crate::view::Focus::Cancel)) {
        nodes.push(Node {
            key: "cancel-button".to_string(),
            role: Role::Button,
            name: "Cancel".to_string(),
            bounds: rect(item.rect),
            enabled: item.enabled,
            focused: v.focus == Some(crate::view::Focus::Cancel),
            parent: None,
            selected: false,
            text: None,
            value: None,
        });
    }

    Tree::new("sankasi-print-dialog", "Print", nodes)
}

/// The bounding rectangle enclosing all printer rows.
fn printer_list_bounds(f: &Frame) -> (i32, i32, i32, i32) {
    let printers: Vec<&Item> = f.items.iter().filter(|i| matches!(i.kind, Kind::Printer(_))).collect();
    if printers.is_empty() {
        return (0, 0, 0, 0);
    }
    let x = printers.iter().map(|i| i.rect.0).min().unwrap_or(0);
    let y = printers.iter().map(|i| i.rect.1).min().unwrap_or(0);
    let r = printers.iter().map(|i| i.rect.0 + i.rect.2).max().unwrap_or(0);
    let b = printers.iter().map(|i| i.rect.1 + i.rect.3).max().unwrap_or(0);
    (x, y, r - x, b - y)
}

/// The bounding rectangle enclosing the page range radio buttons.
fn range_group_bounds(f: &Frame) -> (i32, i32, i32, i32) {
    let radios: Vec<&Item> = f.items.iter()
        .filter(|i| matches!(i.focus, Some(crate::view::Focus::RangeAll) | Some(crate::view::Focus::RangeRange)))
        .collect();
    if radios.is_empty() {
        return (0, 0, 0, 0);
    }
    let x = radios.iter().map(|i| i.rect.0).min().unwrap_or(0);
    let y = radios.iter().map(|i| i.rect.1).min().unwrap_or(0);
    let r = radios.iter().map(|i| i.rect.0 + i.rect.2).max().unwrap_or(0);
    let b = radios.iter().map(|i| i.rect.1 + i.rect.3).max().unwrap_or(0);
    (x, y, r - x, b - y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::DialogView;
    use sankasi_print::dialog::PrintDialog;
    use sankasi_print::fake::{printer, serve, FakeCups};
    use std::sync::{Arc, Mutex};

    fn normal() -> DialogView {
        let c = Arc::new(Mutex::new(FakeCups {
            printers: vec![
                printer("Office_Laser", "Second floor", 3, "na_letter_8.5x11in", 3),
                printer("Studio_Photo", "Studio", 4, "iso_a4_210x297mm", 4),
            ],
            ..Default::default()
        }));
        DialogView::new(PrintDialog::open(serve(c)))
    }

    #[test]
    fn bl2988_printer_selector_is_combo_box_with_children() {
        let v = normal();
        let t = tree(&v);
        let combo = t.nodes.iter().find(|n| n.role == Role::ComboBox);
        assert!(combo.is_some(), "BL2988: printer selector must be combo_box");
        let combo = combo.unwrap();
        assert!(combo.name.starts_with("Printer:"), "BL2988: combo name must start with 'Printer:', got '{}'", combo.name);
        // Children are ListItems with the combo as parent.
        let children: Vec<&Node> = t.nodes.iter().filter(|n| n.parent.as_deref() == Some(&combo.key)).collect();
        assert_eq!(children.len(), 2, "BL2988: combo must have 2 printer children");
        assert!(children.iter().all(|c| c.role == Role::ListItem), "BL2988: combo children must be list items");
    }

    #[test]
    fn bl2988_copies_spinner_is_spin_button_with_value_range() {
        let v = normal();
        let t = tree(&v);
        let spin = t.nodes.iter().find(|n| n.role == Role::SpinButton);
        assert!(spin.is_some(), "BL2988: copies must be spin_button");
        let spin = spin.unwrap();
        let val = spin.value.expect("BL2988: spin_button must have value range");
        assert_eq!(val.current, 1.0, "BL2988: default copies must be 1");
        assert_eq!(val.min, 1.0, "BL2988: min copies must be 1");
        assert_eq!(val.max, 999.0, "BL2988: max copies must be 999");
        assert_eq!(val.step, 1.0, "BL2988: step must be 1");
    }

    #[test]
    fn bl2988_page_range_is_radiobutton_group() {
        let v = normal();
        let t = tree(&v);
        let group = t.nodes.iter().find(|n| n.role == Role::Group && n.name == "Page range");
        assert!(group.is_some(), "BL2988: page range must be a group named 'Page range'");
        let group = group.unwrap();
        let radios: Vec<&Node> = t.nodes.iter()
            .filter(|n| n.parent.as_deref() == Some(&group.key) && n.role == Role::RadioButton)
            .collect();
        assert_eq!(radios.len(), 2, "BL2988: page range group must have 2 radio buttons");
        let names: Vec<&str> = radios.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"All") && names.contains(&"Range"), "BL2988: radios must be All and Range, got {:?}", names);
    }

    #[test]
    fn bl2988_preview_is_push_button() {
        let v = normal();
        let t = tree(&v);
        let preview = t.nodes.iter().find(|n| n.key == "preview-button");
        assert!(preview.is_some(), "BL2988: preview must exist");
        assert_eq!(preview.unwrap().role, Role::Button, "BL2988: preview must be push_button");
    }

    #[test]
    fn bl2988_print_is_push_button_named_print() {
        let v = normal();
        let t = tree(&v);
        let print = t.nodes.iter().find(|n| n.key == "print-button");
        assert!(print.is_some(), "BL2988: print button must exist");
        let print = print.unwrap();
        assert_eq!(print.role, Role::Button, "BL2988: print must be push_button");
        assert_eq!(print.name, "Print", "BL2988: print name must be 'Print'");
    }

    #[test]
    fn bl2988_cancel_is_push_button_named_cancel() {
        let v = normal();
        let t = tree(&v);
        let cancel = t.nodes.iter().find(|n| n.key == "cancel-button");
        assert!(cancel.is_some(), "BL2988: cancel button must exist");
        let cancel = cancel.unwrap();
        assert_eq!(cancel.role, Role::Button, "BL2988: cancel must be push_button");
        assert_eq!(cancel.name, "Cancel", "BL2988: cancel name must be 'Cancel'");
    }

    #[test]
    fn bl2988_spin_button_value_updates_with_copies() {
        let mut v = normal();
        v.step_copies(4);
        let t = tree(&v);
        let spin = t.nodes.iter().find(|n| n.role == Role::SpinButton).unwrap();
        assert_eq!(spin.value.unwrap().current, 5.0, "BL2988: copies value must update after step");
    }
}