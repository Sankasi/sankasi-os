//! BL2183: Welcome app accessibility tree — pure model, no rendering dependency.
//!
//! Mirrors the sheaf a11y pattern (desktop-actions/src/sheaf/a11y.rs): a tree of
//! typed nodes with role, label, value, actions and children. The Welcome app is
//! a headless pixel renderer with no runtime a11y API; this module builds the
//! semantic tree from the step metadata so screen-reader coverage can be tested
//! without a live compositor or AT-SPI bridge.

use crate::{WelcomeStep, ACCENTS, KEYBOARD_LAYOUTS, WALLPAPERS, PRIVACY};

/// Accessible role for a Welcome node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// BL3364: the Welcome window as a dialog; aria-labelledby points to the step title.
    Dialog,
    /// A page heading (the step title).
    Heading,
    /// A named interactive control (button, toggle, selection card).
    Button,
    /// A progress indicator showing current step of total.
    Progress,
    /// A live-region announcement (task completion, error).
    Announcement,
    /// A decorative image that carries no information.
    Decorative,
    /// An informative illustration (carries meaning beyond decoration).
    Image,
    /// A container grouping child nodes.
    Group,
    /// BL2452: a transient status message (e.g. "Connecting…").
    Status,
    /// BL2452: an error or warning alert requiring user attention.
    Alert,
}

/// A single node in the Welcome accessibility tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct A11yNode {
    pub role: Role,
    pub label: String,
    pub value: Option<String>,
    pub actions: Vec<&'static str>,
    pub children: Vec<A11yNode>,
}

/// Build the full accessibility tree for a single Welcome step.
///
/// `selected_language`, `selected_keyboard`, `theme_dark`, `selected_accent`,
/// `selected_wallpaper`, `privacy_toggles`, `full_name`, `username` are the
/// current user selections used to populate labels and values.
pub fn step_tree(
    step: WelcomeStep,
    selected_language: usize,
    selected_keyboard: usize,
    theme_dark: bool,
    selected_accent: usize,
    selected_wallpaper: usize,
    privacy_toggles: &[bool],
    full_name: &str,
    username: &str,
    wifi_networks: &[crate::backends::WifiNetwork],
    wifi_selected: Option<usize>,
    wifi_connecting: &bool,
    wifi_error: &Option<String>,
) -> A11yNode {
    let mut children = Vec::new();

    // Every page has a heading (the step title).
    children.push(A11yNode {
        role: Role::Heading,
        label: step.title().to_string(),
        value: None,
        actions: Vec::new(),
        children: Vec::new(),
    });

    // Progress indicator on every page.
    children.push(A11yNode {
        role: Role::Progress,
        label: format!("{} of {}", step.index() + 1, WelcomeStep::COUNT),
        value: Some(step.title().to_string()),
        actions: Vec::new(),
        children: Vec::new(),
    });

    match step {
        WelcomeStep::Language => {
            // Each language option is a named button.
            let languages = crate::LANGUAGES;
            for (i, lang) in languages.iter().enumerate() {
                children.push(A11yNode {
                    role: Role::Button,
                    label: format!("{} ({})", lang.0, lang.1),
                    value: if i == selected_language { Some("selected".into()) } else { None },
                    actions: vec!["Select"],
                    children: Vec::new(),
                });
            }
        }
        WelcomeStep::Keyboard => {
            for (i, (code, name)) in KEYBOARD_LAYOUTS.iter().enumerate() {
                children.push(A11yNode {
                    role: Role::Button,
                    label: format!("{name} ({code})"),
                    value: if i == selected_keyboard { Some("selected".into()) } else { None },
                    actions: vec!["Select"],
                    children: Vec::new(),
                });
            }
        }
        WelcomeStep::Appearance => {
            children.push(A11yNode {
                role: Role::Button,
                label: "Light theme".into(),
                value: if !theme_dark { Some("selected".into()) } else { None },
                actions: vec!["Select"],
                children: Vec::new(),
            });
            children.push(A11yNode {
                role: Role::Button,
                label: "Dark theme".into(),
                value: if theme_dark { Some("selected".into()) } else { None },
                actions: vec!["Select"],
                children: Vec::new(),
            });
            for (i, (_, accent_label, _)) in ACCENTS.iter().enumerate() {
                children.push(A11yNode {
                    role: Role::Button,
                    label: format!("Accent colour: {accent_label}"),
                    value: if i == selected_accent { Some("selected".into()) } else { None },
                    actions: vec!["Select"],
                    children: Vec::new(),
                });
            }
        }
        WelcomeStep::Wallpaper => {
            for (i, (_id, wp_label, _, _)) in WALLPAPERS.iter().enumerate() {
                children.push(A11yNode {
                    role: Role::Button,
                    label: wp_label.to_string(),
                    value: if i == selected_wallpaper { Some("selected".into()) } else { None },
                    actions: vec!["Select"],
                    children: Vec::new(),
                });
            }
            // Wallpaper preview thumbnails are decorative unless they carry unique info.
            children.push(A11yNode {
                role: Role::Decorative,
                label: "Wallpaper preview thumbnail".into(),
                value: None,
                actions: Vec::new(),
                children: Vec::new(),
            });
        }
        // BL2620: accessibility toggle rows identical to privacy step.
        WelcomeStep::Accessibility => {
            for (i, a11y_item) in crate::A11Y_SWITCHES.iter().enumerate() {
                let on = privacy_toggles.get(i).copied().unwrap_or(false);
                children.push(A11yNode {
                    role: Role::Button,
                    label: a11y_item.1.to_string(),
                    value: Some(if on { "on" } else { "off" }.into()),
                    actions: vec!["Toggle"],
                    children: Vec::new(),
                });
            }
        }
        WelcomeStep::Privacy => {
            for (i, priv_item) in PRIVACY.iter().enumerate() {
                let on = privacy_toggles.get(i).copied().unwrap_or(false);
                // BL4700: the accessible name carries the concise what-is-sent line so the
                // privacy choice's details are reachable without seeing the panel.
                children.push(A11yNode {
                    role: Role::Button,
                    label: format!("{} - {}", priv_item.1, crate::PRIVACY_DATA_SENT[i]),
                    value: Some(if on { "on" } else { "off" }.into()),
                    actions: vec!["Toggle"],
                    children: Vec::new(),
                });
            }
            // BL4719: the explicit sharing choice is exposed to assistive technology too.
            children.push(A11yNode {
                role: Role::Status,
                label: crate::PRIVACY_CHOICE_NOTE.to_string(),
                value: None,
                actions: Vec::new(),
                children: Vec::new(),
            });
        }
        WelcomeStep::Wifi => {
            // BL2452: Wi-Fi network list with selection state.
            for (i, net) in wifi_networks.iter().enumerate() {
                let sel = wifi_selected == Some(i);
                children.push(A11yNode {
                    role: Role::Button,
                    label: format!("{} (signal {}{})", net.ssid, net.signal_strength, if net.secured { ", secured" } else { "" }),
                    value: if sel { Some("selected".into()) } else { None },
                    actions: vec!["Select"],
                    children: Vec::new(),
                });
            }
            if *wifi_connecting {
                children.push(A11yNode {
                    role: Role::Status,
                    label: "Connecting…".into(),
                    value: None,
                    actions: Vec::new(),
                    children: Vec::new(),
                });
            }
            if let Some(err) = wifi_error {
                children.push(A11yNode {
                    role: Role::Alert,
                    label: err.clone(),
                    value: None,
                    actions: Vec::new(),
                    children: Vec::new(),
                });
            }
        }
        WelcomeStep::Windows => {
            // Windows setup page: informational card with VM explanation.
            children.push(A11yNode {
                role: Role::Group,
                label: "Set up Windows virtual machine".into(),
                value: Some("Run Windows apps alongside Sankasi".into()),
                actions: vec!["Set up"],
                children: Vec::new(),
            });
        }
        WelcomeStep::Account => {
            // Account page shows the user's identity — informational, not interactive.
            children.push(A11yNode {
                role: Role::Group,
                label: "Account information".into(),
                value: Some(format!("{full_name} (@{username})")),
                actions: Vec::new(),
                children: Vec::new(),
            });
            // Avatar circle is decorative (the name already identifies the user).
            children.push(A11yNode {
                role: Role::Decorative,
                label: "User avatar".into(),
                value: None,
                actions: Vec::new(),
                children: Vec::new(),
            });
        }
        WelcomeStep::Done => {
            // Summary rows: each is a labelled value pair.
            let summary_items = [
                ("Language", crate::LANGUAGES.get(selected_language).map(|l| format!("{} ({})", l.0, l.1)).unwrap_or_default()),
                ("Keyboard", KEYBOARD_LAYOUTS.get(selected_keyboard).map(|(_, n)| n.to_string()).unwrap_or_default()),
                ("Appearance", format!("{} · {}", if theme_dark { "Dark" } else { "Light" }, ACCENTS.get(selected_accent).map(|a| a.1).unwrap_or(""))),
                ("Wallpaper", WALLPAPERS.get(selected_wallpaper).map(|w| w.1.to_string()).unwrap_or_default()),
                ("Privacy", if privacy_toggles.first().copied().unwrap_or(false) { "Screen capture allowed".into() } else { "Apps ask before capturing your screen".into() }),
                ("Account", format!("{full_name} (@{username})")),
            ];
            for (key, val) in &summary_items {
                children.push(A11yNode {
                    role: Role::Group,
                    label: key.to_string(),
                    value: Some(val.clone()),
                    actions: Vec::new(),
                    children: Vec::new(),
                });
            }
            // Completion announcement for screen readers.
            children.push(A11yNode {
                role: Role::Announcement,
                label: "Setup complete. Click Finish to start using Sankasi OS.".into(),
                value: None,
                actions: Vec::new(),
                children: Vec::new(),
            });
            // Success checkmark icon is decorative (the announcement carries the info).
            children.push(A11yNode {
                role: Role::Decorative,
                label: "Success checkmark".into(),
                value: None,
                actions: Vec::new(),
                children: Vec::new(),
            });
        }
    }

    // Footer buttons present on every page.
    let next_label = if step == WelcomeStep::Done { "Finish" } else { "Next" };
    children.push(A11yNode {
        role: Role::Button,
        label: next_label.into(),
        value: None,
        actions: vec!["Activate"],
        children: Vec::new(),
    });
    if step != WelcomeStep::Language {
        children.push(A11yNode {
            role: Role::Button,
            label: "Back".into(),
            value: None,
            actions: vec!["Activate"],
            children: Vec::new(),
        });
    }

    // BL3364: screen reader announces step number and total on entry.
    children.push(A11yNode {
        role: Role::Announcement,
        label: format!("Step {} of {}", step.index() + 1, WelcomeStep::COUNT),
        value: None,
        actions: Vec::new(),
        children: Vec::new(),
    });

    // BL3364: root node is a dialog with aria-labelledby pointing to the step title.
    A11yNode {
        role: Role::Dialog,
        label: step.title().to_string(),
        value: Some(format!("Step {} of {}", step.index() + 1, WelcomeStep::COUNT)),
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
/// BL3037: the tree the window publishes to AT-SPI (`sankasi-a11y`): the step title, Back and Next with their real rectangles, and on the Wi-Fi
/// step the network list (a list item per network: name, signal, secured or open, the chosen one selected), the password entry (only while it is
/// open: its name says how many characters are typed, never the characters), Show/Hide password, Connect and Skip for now, and a status or alert
/// line for connecting, failure and success. Bounds are the same rectangles the pointer hits.
pub fn window_tree(state: &crate::WelcomeState, size: (u32, u32)) -> sankasi_a11y::Tree {
    use sankasi_a11y::{Node, Tree};
    use sankasi_toolkit::focus::Role as AtRole;
    use sankasi_toolkit::Rect;
    let l = crate::Layout::new(size.0, size.1);
    let (cx, cy, k, cw) = state.content_geometry(size.0, size.1); // BL4467: item rectangles are in the step's virtual space, k px per virtual px
    let sc = |v: i32| (v as f32 * k).round() as i32;
    let scu = |v: u32| (v as f32 * k).round() as u32;
    let rect = |x: i32, y: i32, w: u32, h: u32| Rect { x: x as f32, y: y as f32, w: w as f32, h: h as f32 };
    let mk = |key: &str, role: AtRole, name: &str, bounds: Rect, parent: Option<&str>, enabled: bool, focused: bool, selected: bool| Node {
        key: key.into(), role, name: name.into(), bounds, enabled, focused, parent: parent.map(str::to_string), selected, text: None, value: None,
    };
    let step = state.step;
    let mut nodes = Vec::new();
    nodes.push(mk("step-title", AtRole::Label, step.title(), rect(cx, cy, scu(cw), scu(100)), None, true, false, false));
    if step == WelcomeStep::Wifi {
        let items = state.items(step, cw);
        let rows: Vec<_> = items.iter().filter(|i| matches!(i.action, crate::Action::Wifi(_))).collect();
        if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
            let h = (last.y + last.h as i32 - first.y) as u32;
            nodes.push(mk("wifi-list", AtRole::List, "Wi-Fi networks", rect(cx + sc(first.x), cy + sc(first.y), scu(first.w), scu(h)), None, true, false, false));
        }
        for (idx, it) in items.iter().enumerate() {
            let b = rect(cx + sc(it.x), cy + sc(it.y), scu(it.w), scu(it.h));
            let focused = state.focus == idx;
            match it.action {
                crate::Action::Wifi(i) => {
                    let Some(n) = state.wifi_networks.get(i) else { continue };
                    let name = format!("{}, signal {} percent, {}", n.ssid, n.signal_strength, if n.secured { "secured" } else { "open" });
                    nodes.push(mk(&format!("wifi-row-{i}"), AtRole::ListItem, &name, b, Some("wifi-list"), true, focused, state.wifi_selected == Some(i)));
                }
                crate::Action::WifiShow => {
                    let name = if state.wifi_screen.password_visibility == sankasi_oobe::PasswordVisibility::Visible { "Hide password" } else { "Show password" };
                    nodes.push(mk("wifi-show", AtRole::Button, name, b, None, true, focused, false));
                }
                crate::Action::WifiConnect => nodes.push(mk("wifi-connect", AtRole::Button, "Connect", b, None, true, focused, false)),
                crate::Action::WifiSkip => nodes.push(mk("wifi-skip", AtRole::Button, "Skip for now", b, None, true, focused, false)),
                _ => {}
            }
        }
        let py = state.wifi_panel_y();
        if state.wifi_entering() {
            let name = format!("Wi-Fi password, {} characters typed", state.wifi_screen.password.chars().count());
            nodes.push(mk("wifi-password", AtRole::TextField, &name, rect(cx + sc(60), cy + sc(py), scu(240), scu(32)), None, true, true, false));
        } else {
            let ssid = state.wifi_selected.and_then(|i| state.wifi_networks.get(i)).map(|n| n.ssid.as_str()).unwrap_or("");
            let status = if state.wifi_connecting {
                Some((AtRole::Status, format!("Connecting to {ssid}")))
            } else if let Some(e) = &state.wifi_error {
                Some((AtRole::Alert, e.clone()))
            } else if state.wifi_selected.is_some() && !state.wifi_skipped {
                Some((AtRole::Status, if state.wifi_ipv4_assigned { format!("Connected to {ssid}, IPv4 assigned") } else { format!("Connected to {ssid}, waiting for an address") }))
            } else {
                None
            };
            if let Some((role, text)) = status {
                nodes.push(mk("wifi-status", role, &text, rect(cx + sc(60), cy + sc(py), scu(400), scu(32)), None, true, false, false));
            }
        }
    }
    // BL4819: the Appearance step's choices are reachable by assistive technology —
    // the two theme previews with their selected state, the fourteen accents, and the
    // stated interaction (Space previews, Enter keeps and continues).
    if step == WelcomeStep::Appearance {
        for (idx, it) in state.items(step, cw).iter().enumerate() {
            let b = rect(cx + sc(it.x), cy + sc(it.y), scu(it.w), scu(it.h));
            let focused = state.focus == idx;
            match it.action {
                crate::Action::Dark(dark) => {
                    let name = if dark { "Dark theme: Obsidian Black" } else { "Light theme: Sankasi Silver" };
                    nodes.push(mk(&format!("appearance-theme-{}", usize::from(dark)), AtRole::Button, name, b, None, true, focused, state.theme_dark == dark));
                }
                crate::Action::Accent(i) => {
                    let name = format!("Accent colour: {}", crate::ACCENTS[i.min(crate::ACCENTS.len() - 1)].1);
                    nodes.push(mk(&format!("appearance-accent-{i}"), AtRole::Button, &name, b, None, true, focused, state.selected_accent == i));
                }
                _ => {}
            }
        }
        nodes.push(mk("appearance-hint", AtRole::Label, crate::APPEARANCE_HINT,
            rect(cx + sc(60), cy + sc(112 + crate::ACCENT_ROW_DY + 44 + 38), scu(state.items(step, cw).first().map(|it| it.w).unwrap_or(600)), scu(24)),
            None, true, false, false));
    }
    // BL4700: the privacy switches, each named with its concise what-is-sent detail and
    // its on/off value, so the details are reachable by assistive technology too.
    if step == WelcomeStep::Privacy {
        for (i, item) in PRIVACY.iter().enumerate() {
            let name = format!("{} - {}", item.1, crate::PRIVACY_DATA_SENT[i]);
            nodes.push(mk(&format!("privacy-toggle-{i}"), AtRole::Switch, &name,
                rect(cx + sc(60), cy + sc(112 + i as i32 * 96), scu(state.items(step, cw).first().map(|it| it.w).unwrap_or(600)), scu(88)),
                None, true, state.focus == i, false));
        }
        // BL4719: the explicit sharing choice is exposed to assistive technology too.
        nodes.push(mk("privacy-choice-note", AtRole::Label, crate::PRIVACY_CHOICE_NOTE,
            rect(cx + sc(60), cy + sc(112 + PRIVACY.len() as i32 * 96 + 26), scu(state.items(step, cw).first().map(|it| it.w).unwrap_or(600)), scu(24)),
            None, true, false, false));
    }
    if step.index() > 0 {
        let (x, y, w, h) = l.back_rect();
        nodes.push(mk("step-back", AtRole::Button, "Back", rect(x, y, w, h), None, true, false, false));
    }
    let (x, y, w, h) = l.next_rect();
    let next_enabled = match step {
        WelcomeStep::Wifi => true, // BL4454: the footer button is Next once a network is joined and Continue offline until then
        WelcomeStep::Language => state.language_touched,
        _ => true,
    };
    // BL4454: the Account step's avatar colours, each named, the chosen one selected
    if step == WelcomeStep::Account {
        for (idx, it) in state.items(step, cw).iter().enumerate() {
            if let crate::Action::Avatar(i) = it.action {
                let name = format!("Avatar colour {}", crate::AVATAR_NAMES[i.min(crate::AVATAR_NAMES.len() - 1)]);
                nodes.push(mk(&format!("avatar-{i}"), AtRole::Button, &name, rect(cx + sc(it.x), cy + sc(it.y), scu(it.w), scu(it.h)), None, true, state.focus == idx, state.selected_avatar == i));
            }
        }
    }
    // BL4450: the Accessibility shortcut, wherever it is shown
    if state.a11y_shortcut_shown() {
        let (x, y, w, h) = l.a11y_shortcut_rect();
        nodes.push(mk("open-accessibility", AtRole::Button, "Accessibility settings", rect(x, y, w, h), None, true, false, false));
    }
    let name = if step == WelcomeStep::Done { "Finish" } else if state.wifi_offline_footer() { "Continue offline" } else { "Next" };
    nodes.push(mk("step-next", AtRole::Button, name, rect(x, y, w, h), None, next_enabled, false, false));
    Tree::new("sankasi-welcome", "Welcome to Sankasi OS", nodes)
}

/// BL3037: what assistive technology asked (the Activate action of a node): the same calls as a click. True when the window changed.
pub fn activate(state: &mut crate::WelcomeState, key: &str) -> bool {
    if let Some(i) = key.strip_prefix("wifi-row-").and_then(|n| n.parse::<usize>().ok()) {
        state.wifi_pick(i);
        return true;
    }
    match key {
        "open-accessibility" => return state.open_accessibility(),
        "wifi-show" if state.wifi_entering() => state.apply(crate::Action::WifiShow),
        "wifi-connect" => return state.wifi_submit(),
        "wifi-skip" if state.step == WelcomeStep::Wifi => state.wifi_skip(),
        k if k.starts_with("avatar-") => {
            let Some(i) = k["avatar-".len()..].parse::<usize>().ok() else { return false };
            state.apply(crate::Action::Avatar(i));
        }
        "step-next" if state.step != WelcomeStep::Done => return state.advance(),
        "step-back" => return state.prev_step(),
        _ => return false,
    }
    true
}
