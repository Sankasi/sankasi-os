//! BL2180: Installer accessibility tree — pure model, no rendering dependency.
//!
//! Mirrors the Welcome a11y pattern (apps/welcome/src/a11y.rs): a tree of typed
//! nodes with role, label, value, actions and children. The Installer is a headless
//! pixel renderer with no runtime a11y API; this module builds the semantic tree
//! from the step metadata so screen-reader coverage can be tested without a live
//! compositor or AT-SPI bridge.
//!
//! Each screen (language, keyboard, timezone, disk, network, account, progress, done)
//! exposes headings, named controls, the selected list item, the progress value and
//! error text.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::state::{InstallerState, KeyboardLayoutEntry, Step};
use sankasi_a11y::{Node, TextContent, Tree};
use sankasi_toolkit::focus::Role as AtRole;
use sankasi_toolkit::Rect;

/// Accessible role for an Installer node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// A page heading (the step title).
    Heading,
    /// A named interactive control (button, toggle, selection card, field).
    Button,
    /// A text input field.
    TextField,
    /// A checkbox or toggle.
    CheckBox,
    /// A progress indicator showing installation progress.
    Progress,
    /// A live-region announcement (completion, error).
    Announcement,
    /// An informative illustration (carries meaning beyond decoration).
    Image,
    /// A container grouping child nodes.
    Group,
    /// A list of selectable items.
    List,
    /// A single item in a list.
    ListItem,
}

/// A single node in the Installer accessibility tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct A11yNode {
    pub role: Role,
    pub label: String,
    pub value: Option<String>,
    pub actions: Vec<&'static str>,
    pub children: Vec<A11yNode>,
}

/// BL3513: the summary's accessible name.
pub const SUMMARY_TITLE: &str = "Review installation";

/// BL3513: what a screen reader says when the summary appears: the title, then every section with its rows, then the two buttons.
pub fn summary_announcement(state: &InstallerState) -> String {
    let mut t = format!("{SUMMARY_TITLE}.");
    for (title, _, rows) in crate::screens::summary_cards(state) {
        let r: Vec<String> = rows.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("{k} {v}")).collect();
        t.push_str(&format!(" {title}: {}.", r.join(", ")));
    }
    t.push_str(" Buttons: Back, Install. Install has the focus.");
    t
}

/// BL3513: the tree the window publishes to AT-SPI (`sankasi-a11y`) for the current step: the step's title, Back and Next, and on the
/// summary a dialog named "Review installation" with a group for each section (disk, installation, account, language and region) whose
/// rows are its labels, the Back and Install buttons (Install has the focus), and an alert holding the whole summary so that it is
/// announced when the page appears.
pub fn window_tree(state: &InstallerState, size: (u32, u32)) -> Tree {
    let b = Rect { x: 0.0, y: 0.0, w: size.0 as f32, h: size.1 as f32 };
    let node = |key: &str, role: AtRole, name: &str, parent: Option<&str>, focused: bool, text: Option<TextContent>| Node {
        key: key.into(), role, name: name.into(), bounds: b, enabled: true, focused, text, parent: parent.map(str::to_string), selected: false, value: None,
    };
    let mut nodes = Vec::new();
    if state.step == Step::Summary {
        nodes.push(node("summary", AtRole::Dialog, SUMMARY_TITLE, None, false, None));
        for (i, (title, _, rows)) in crate::screens::summary_cards(state).iter().enumerate() {
            let values: Vec<String> = rows.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("{k} {v}")).collect();
            let key = format!("group-{i}");
            nodes.push(node(&key, AtRole::Group, &format!("{title}: {}", values.join(", ")), Some("summary"), false, None));
            for (j, line) in values.iter().enumerate() {
                nodes.push(node(&format!("{key}-row-{j}"), AtRole::Label, line, Some(&key), false, None));
            }
        }
        nodes.push(node("summary-back", AtRole::Button, "Back", Some("summary"), false, None));
        nodes.push(node("summary-install", AtRole::Button, "Install", Some("summary"), true, None));
        let say = summary_announcement(state);
        nodes.push(node("summary-announcement", AtRole::Alert, &say, Some("summary"), false, Some(TextContent { text: say.clone(), caret: 0, selection: None })));
    } else {
        nodes.push(node("step-title", AtRole::Label, state.step.title(), None, false, None));
        if state.step != Step::Welcome && state.step != Step::Done && !state.installing {
            nodes.push(node("step-back", AtRole::Button, "Back", None, false, None));
        }
        let next = match state.step {
            Step::Done => "Restart",
            Step::Progress => "Continue",
            _ => "Next",
        };
        nodes.push(node("step-next", AtRole::Button, next, None, true, None));
    }
    Tree::new("sankasi-installer", "Install Sankasi OS", nodes)
}

/// BL3513: what assistive technology asked: press Install or Back (the same calls as Enter and Escape). True when it was handled.
pub fn activate(state: &mut InstallerState, key: &str) -> bool {
    match key {
        "summary-install" if state.step == Step::Summary => {
            state.try_advance();
            true
        }
        "step-next" if !state.installing => {
            if state.step == Step::Done {
                return false;
            }
            state.try_advance();
            true
        }
        "summary-back" | "step-back" if !state.installing => {
            state.try_back();
            true
        }
        _ => false,
    }
}

/// Build the full accessibility tree for the current Installer step.
pub fn step_tree(state: &InstallerState) -> A11yNode {
    let mut children = Vec::new();

    // Every page has a heading (the step title).
    children.push(A11yNode {
        role: Role::Heading,
        label: state.step.title().to_string(),
        value: None,
        actions: Vec::new(),
        children: Vec::new(),
    });

    match state.step {
        Step::Intro => {}
        Step::Welcome => {
            // Language selection list.
            let mut lang_children = Vec::new();
            for (i, (code, name, _flag, _greeting)) in crate::interact::LANGUAGES.iter().enumerate() {
                let selected = state.locale == *code;
                lang_children.push(A11yNode {
                    role: Role::ListItem,
                    label: format!("{name} ({code})"),
                    value: if selected { Some("selected".into()) } else { None },
                    actions: vec!["Select"],
                    children: Vec::new(),
                });
                let _ = i;
            }
            children.push(A11yNode {
                role: Role::List,
                label: "Language".into(),
                value: None,
                actions: Vec::new(),
                children: lang_children,
            });
        }
        Step::DiskSelect => {
            // Disk selection list.
            let mut disk_children = Vec::new();
            for (i, disk) in state.disks.iter().enumerate() {
                let selected = state.selected_disk == Some(i);
                disk_children.push(A11yNode {
                    role: Role::ListItem,
                    label: format!("{} {} ({})", disk.device, disk.model, disk.size_label()),
                    value: if selected { Some("selected".into()) } else { None },
                    actions: vec!["Select"],
                    children: Vec::new(),
                });
            }
            children.push(A11yNode {
                role: Role::List,
                label: "Installation disk".into(),
                value: None,
                actions: Vec::new(),
                children: disk_children,
            });
        }
        Step::PartitionMode => {
            children.push(A11yNode {
                role: Role::Button,
                label: "Erase and install".into(),
                value: None,
                actions: vec!["Select"],
                children: Vec::new(),
            });
            children.push(A11yNode {
                role: Role::Button,
                label: "Install alongside existing system".into(),
                value: None,
                actions: vec!["Select"],
                children: Vec::new(),
            });
            children.push(A11yNode {
                role: Role::Button,
                label: "Manual partitioning".into(),
                value: None,
                actions: vec!["Select"],
                children: Vec::new(),
            });
        }
        Step::ConfirmErase => {
            children.push(A11yNode {
                role: Role::CheckBox,
                label: "Encrypt disk with LUKS2".into(),
                value: if state.encrypt { Some("checked".into()) } else { Some("unchecked".into()) },
                actions: vec!["Toggle"],
                children: Vec::new(),
            });
            children.push(A11yNode {
                role: Role::Button,
                label: "Confirm erase".into(),
                value: None,
                actions: vec!["Activate"],
                children: Vec::new(),
            });
        }
        Step::LuksPassphrase => {
            children.push(A11yNode {
                role: Role::TextField,
                label: "Passphrase".into(),
                value: if state.user.password_plain.is_empty() { None } else { Some("entered".into()) },
                actions: vec!["Edit"],
                children: Vec::new(),
            });
            children.push(A11yNode {
                role: Role::TextField,
                label: "Confirm passphrase".into(),
                value: None,
                actions: vec!["Edit"],
                children: Vec::new(),
            });
            if let Some(err) = &state.error_message {
                children.push(A11yNode {
                    role: Role::Announcement,
                    label: err.clone(),
                    value: None,
                    actions: Vec::new(),
                    children: Vec::new(),
                });
            }
        }
        Step::UserSetup => {
            children.push(A11yNode {
                role: Role::TextField,
                label: "Full name".into(),
                value: if state.user.full_name.is_empty() { None } else { Some(state.user.full_name.clone()) },
                actions: vec!["Edit"],
                children: Vec::new(),
            });
            children.push(A11yNode {
                role: Role::TextField,
                label: "Username".into(),
                value: if state.user.username.is_empty() { None } else { Some(state.user.username.clone()) },
                actions: vec!["Edit"],
                children: Vec::new(),
            });
            if let Some(e) = crate::state::username_error(&state.user.username) {
                children.push(A11yNode { role: Role::Announcement, label: e.into(), value: None, actions: Vec::new(), children: Vec::new() });
            }
            children.push(A11yNode {
                role: Role::TextField,
                label: "Password".into(),
                value: if state.user.password_plain.is_empty() { None } else { Some("entered".into()) },
                actions: vec!["Edit"],
                children: Vec::new(),
            });
            children.push(A11yNode {
                role: Role::TextField,
                label: "Confirm password".into(),
                value: if state.user.password_confirm.is_empty() { None } else { Some("entered".into()) },
                actions: vec!["Edit"],
                children: Vec::new(),
            });
            children.push(A11yNode {
                role: Role::TextField,
                label: "Computer name".into(),
                value: if state.user.hostname.is_empty() { None } else { Some(state.user.hostname.clone()) },
                actions: vec!["Edit"],
                children: Vec::new(),
            });
            children.push(A11yNode {
                role: Role::CheckBox,
                label: "Sign in automatically".into(),
                value: if state.user.autologin { Some("checked".into()) } else { Some("unchecked".into()) },
                actions: vec!["Toggle"],
                children: Vec::new(),
            });
        }
        Step::Privacy => {
            children.push(A11yNode {
                role: Role::CheckBox,
                label: "Share anonymous usage statistics".into(),
                value: Some(if state.telemetry_on() { "checked" } else { "unchecked" }.into()),
                actions: vec!["Toggle"],
                children: Vec::new(),
            });
        }
        Step::KeyboardLayout => {
            // Keyboard layout list.
            let layouts = KeyboardLayoutEntry::all();
            let mut kb_children = Vec::new();
            for layout in &layouts {
                let selected = state.user.keyboard_layout == layout.code;
                kb_children.push(A11yNode {
                    role: Role::ListItem,
                    label: format!("{} ({})", layout.name, layout.code.to_uppercase()),
                    value: if selected { Some("selected".into()) } else { None },
                    actions: vec!["Select"],
                    children: Vec::new(),
                });
            }
            children.push(A11yNode {
                role: Role::List,
                label: "Keyboard layout".into(),
                value: None,
                actions: Vec::new(),
                children: kb_children,
            });
            children.push(A11yNode {
                role: Role::TextField,
                label: "Search layouts".into(),
                value: None,
                actions: vec!["Edit"],
                children: Vec::new(),
            });
        }
        Step::Timezone => {
            // BL4457: the search field, then the zone list: the chosen zone selected, its city, country and offset in its name
            children.push(A11yNode { role: Role::TextField, label: "Search time zones".into(), value: Some(state.timezone_search.clone()), actions: vec!["Edit"], children: Vec::new() });
            for (_, row) in crate::timezone_screen::visible_rows(state) {
                if let crate::zone_list::Row::Zone(z) = row {
                    children.push(A11yNode {
                        role: Role::ListItem,
                        label: format!("{}, {}, {}", z.city, z.country, crate::zone_list::offset_label(&z.id)),
                        value: Some(z.id.clone()),
                        actions: vec!["Select"],
                        children: Vec::new(),
                    });
                }
            }
        }
        Step::Network => {
            children.push(A11yNode {
                role: Role::ListItem,
                label: "Ethernet".into(),
                value: if state.network_enabled { Some("connected".into()) } else { Some("disconnected".into()) },
                actions: Vec::new(),
                children: Vec::new(),
            });
            children.push(A11yNode {
                role: Role::ListItem,
                label: "Wi-Fi".into(),
                value: Some("not available in installer mode".into()),
                actions: Vec::new(),
                children: Vec::new(),
            });
            if let Some(err) = &state.error_message {
                children.push(A11yNode {
                    role: Role::Announcement,
                    label: err.clone(),
                    value: None,
                    actions: Vec::new(),
                    children: Vec::new(),
                });
            }
            children.push(A11yNode {
                role: Role::Button,
                label: "Continue without network".into(),
                value: None,
                actions: vec!["Activate"],
                children: Vec::new(),
            });
        }
        Step::Look => {
            for look in crate::setup::Look::ALL {
                children.push(A11yNode {
                    role: Role::ListItem,
                    label: look.label().into(),
                    value: (state.look == look).then(|| "selected".to_string()),
                    actions: vec!["Select"],
                    children: Vec::new(),
                });
            }
        }
        Step::Summary => {
            // Summary cards as groups.
            let disk = state.selected_disk.and_then(|i| state.disks.get(i));
            // BL4839: an edit action identifies its scope — the step it goes back to,
            // the same "Edit <step title>" wording the card's link announces.
            children.push(A11yNode {
                role: Role::Group,
                label: "Disk".into(),
                value: disk.map(|d| format!("{} {}", d.device, d.model)),
                actions: vec!["Edit Choose where to install"],
                children: Vec::new(),
            });
            children.push(A11yNode {
                role: Role::Group,
                label: "Installation".into(),
                value: Some(if state.encrypt { "Encrypted".into() } else { "Not encrypted".into() }),
                actions: vec!["Edit Installation type"],
                children: Vec::new(),
            });
            children.push(A11yNode {
                role: Role::Group,
                label: "Account".into(),
                value: Some(format!("{} ({})", state.user.full_name, state.user.username)),
                actions: vec!["Edit Create your account"],
                children: Vec::new(),
            });
            children.push(A11yNode {
                role: Role::Group,
                label: "Language and region".into(),
                value: Some(format!("{}, {}, {}", state.locale, state.user.keyboard_layout, state.user.timezone)),
                actions: vec!["Edit Keyboard Layout"],
                children: Vec::new(),
            });
        }
        Step::Progress => {
            children.push(A11yNode {
                role: Role::Progress,
                label: "Installation progress".into(),
                value: Some(format!("{}%", state.progress_percent)),
                actions: Vec::new(),
                children: Vec::new(),
            });
            children.push(A11yNode {
                role: Role::Announcement,
                label: state.progress_status.clone(),
                value: None,
                actions: Vec::new(),
                children: Vec::new(),
            });
            if let Some(err) = &state.error_message {
                children.push(A11yNode {
                    role: Role::Announcement,
                    label: err.clone(),
                    value: None,
                    actions: Vec::new(),
                    children: Vec::new(),
                });
            }
        }
        Step::Done => {
            children.push(A11yNode {
                role: Role::Announcement,
                label: "Installation complete. Restart your computer to start using Sankasi OS.".into(),
                value: None,
                actions: Vec::new(),
                children: Vec::new(),
            });
            children.push(A11yNode {
                role: Role::Button,
                label: "Restart now".into(),
                value: None,
                actions: vec!["Activate"],
                children: Vec::new(),
            });
        }
        // Steps handled generically above or not yet implemented.
        // BL4481: ConfirmManual is a read-only review screen with no interactive elements beyond Next/Back.
        Step::InstallAlongside | Step::ManualPartition | Step::ConfirmManual => {}
    }

    // Footer buttons present on every page except Done.
    if state.step != Step::Done && state.step != Step::Progress {
        children.push(A11yNode {
            role: Role::Button,
            label: "Next".into(),
            value: None,
            actions: vec!["Activate"],
            children: Vec::new(),
        });
        if state.step != Step::Welcome {
            children.push(A11yNode {
                role: Role::Button,
                label: "Back".into(),
                value: None,
                actions: vec!["Activate"],
                children: Vec::new(),
            });
        }
    }

    A11yNode {
        role: Role::Group,
        label: format!("Installer - {}", state.step.title()),
        value: None,
        actions: Vec::new(),
        children,
    }
}

/// Text dump of the tree, one node per line, children indented.
pub fn dump(node: &A11yNode) -> String {
    fn go(n: &A11yNode, depth: usize, out: &mut String) {
        out.push_str(&format!(
            "{}{:?} \"{}\"{}{}\n",
            "  ".repeat(depth),
            n.role,
            n.label,
            n.value.as_ref().map(|v| format!(" value=\"{v}\"")).unwrap_or_default(),
            if n.actions.is_empty() { String::new() } else { format!(" actions=[{}]", n.actions.join(",")) },
        ));
        for c in &n.children {
            go(c, depth + 1, out);
        }
    }
    let mut s = String::new();
    go(node, 0, &mut s);
    s
}

/// Collect all nodes matching a predicate, depth-first.
pub fn find_all<F: Fn(&A11yNode) -> bool>(node: &A11yNode, pred: F) -> Vec<&A11yNode> {
    let mut out = Vec::new();
    fn walk<'a, F: Fn(&A11yNode) -> bool>(n: &'a A11yNode, pred: &F, out: &mut Vec<&'a A11yNode>) {
        if pred(n) { out.push(n); }
        for c in &n.children { walk(c, pred, out); }
    }
    walk(node, &pred, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::InstallerState;

    /// BL2180: every installer screen exposes a heading and at least one named interactive element.
    #[test]
    fn bl2180_every_screen_has_heading_and_named_controls() {
        let mut state = InstallerState::new(true);
        // Populate minimal state for screens that need data.
        state.disks = vec![crate::state::DiskInfo {
            device: "/dev/sda".into(),
            model: "Test Disk".into(),
            size_bytes: 500_000_000_000,
            is_removable: false,
            partitions: Vec::new(),
            is_live_system: false,
            detected_oses: Vec::new(),
        }];
        state.selected_disk = Some(0);
        state.user.full_name = "Test User".into();
        state.user.username = "testuser".into();
        state.user.hostname = "test-pc".into();
        state.user.timezone = "Europe/London".into();
        state.user.keyboard_layout = "gb".into();
        state.locale = "en_GB.UTF-8".into();

        // Walk every reachable step.
        let steps = [
            Step::Welcome, Step::DiskSelect, Step::PartitionMode, Step::ConfirmErase,
            Step::LuksPassphrase, Step::UserSetup, Step::KeyboardLayout, Step::Timezone,
            Step::Network, Step::Summary, Step::Progress, Step::Done,
        ];
        for step in steps {
            state.step = step;
            let tree = step_tree(&state);
            // Every screen must have a heading.
            let headings = find_all(&tree, |n| n.role == Role::Heading);
            assert!(!headings.is_empty(), "BL2180: {step:?} must expose a heading");
            assert_eq!(headings[0].label, step.title(), "BL2180: heading must match step title for {step:?}");

            // Every screen must have at least one named interactive element (Button, TextField, CheckBox, ListItem, or Progress).
            let interactives = find_all(&tree, |n| matches!(n.role, Role::Button | Role::TextField | Role::CheckBox | Role::ListItem | Role::Progress));
            assert!(!interactives.is_empty(), "BL2180: {step:?} must expose at least one named interactive element");
            // Every interactive element must have a non-empty label.
            for node in &interactives {
                assert!(!node.label.is_empty(), "BL2180: {step:?} interactive {:?} must have a name", node.role);
            }
        }
    }

    /// BL2180: the progress screen exposes a changing value and announces completion.
    #[test]
    fn bl2180_progress_screen_exposes_value_and_announces_completion() {
        let mut state = InstallerState::new(true);
        state.step = Step::Progress;
        state.progress_percent = 42;
        state.progress_status = "Copying files…".into();

        let tree = step_tree(&state);
        let progress_nodes = find_all(&tree, |n| n.role == Role::Progress);
        assert_eq!(progress_nodes.len(), 1, "BL2180: Progress screen must have exactly one Progress node");
        assert_eq!(progress_nodes[0].value.as_deref(), Some("42%"), "BL2180: Progress value must reflect current percent");

        // Change the value and verify it updates.
        state.progress_percent = 87;
        state.progress_status = "Configuring system…".into();
        let tree2 = step_tree(&state);
        let progress2 = find_all(&tree2, |n| n.role == Role::Progress);
        assert_eq!(progress2[0].value.as_deref(), Some("87%"), "BL2180: Progress value must update when percent changes");

        // Announcements carry the status text.
        let announcements = find_all(&tree2, |n| n.role == Role::Announcement);
        assert!(announcements.iter().any(|a| a.label.contains("Configuring")), "BL2180: Progress screen must announce current status");
    }

    /// BL2180: an error on the network screen is announced.
    #[test]
    fn bl2180_network_error_is_announced() {
        let mut state = InstallerState::new(true);
        state.step = Step::Network;
        state.error_message = Some("Failed to connect to mirror.example.com".into());

        let tree = step_tree(&state);
        let announcements = find_all(&tree, |n| n.role == Role::Announcement);
        assert!(!announcements.is_empty(), "BL2180: Network error must produce an Announcement node");
        assert!(announcements.iter().any(|a| a.label.contains("mirror.example.com")),
            "BL2180: Network error announcement must contain the error text");
    }

    /// BL2180: selected list items are marked with value="selected".
    #[test]
    fn bl2180_selected_list_items_are_marked() {
        let mut state = InstallerState::new(true);
        state.step = Step::Welcome;
        state.locale = "de_DE.UTF-8".into();

        let tree = step_tree(&state);
        let list_items = find_all(&tree, |n| n.role == Role::ListItem);
        let selected = list_items.iter().filter(|n| n.value.as_deref() == Some("selected")).collect::<Vec<_>>();
        assert_eq!(selected.len(), 1, "BL2180: exactly one language must be selected");
        assert!(selected[0].label.contains("German") || selected[0].label.contains("de_DE"),
            "BL2180: selected language must match locale");
    }
}