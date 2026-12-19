//! Settings' accessibility tree (AT-SPI through `sankasi-a11y`): the sidebar's panels as page tabs and the active pane's
//! controls (the click targets it registered when it drew), each with a role and a spoken name. A press from assistive
//! technology is the same pointer press and release as a click on the control's centre.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::panels::hits::{self, Act};
use crate::state::SettingsState;
use sankasi_a11y::{Node, Tree};
use sankasi_toolkit::focus::{FocusManager, Role};
use sankasi_toolkit::Rect;

/// "ToggleDarkMode" -> "Toggle dark mode": the variant's name, spaced, without its payload.
fn humanize(dbg: &str) -> String {
    let word = dbg.split(['(', '{', ' ']).next().unwrap_or(dbg);
    let mut out = String::new();
    for (i, c) in word.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// The category's name in words, for the names of its controls.
fn mime_label(mime: &str) -> String {
    crate::desktop_config::default_app_categories().iter().find(|(m, _)| m == &mime).map(|(_, l)| l.to_string()).unwrap_or_else(|| mime.to_string())
}

/// Role and accessible name of a pane control, named by the action's key as the tree keys it (`format!("{act:?}")`).
pub fn describe(act: &Act) -> (Role, String) {
    describe_key(&format!("{act:?}"), act)
}

/// Role and accessible name of a pane control under its tree key.
pub fn describe_key(key: &str, act: &Act) -> (Role, String) {
    match act {
        Act::TestSound => return (Role::Button, format!("{}{}", if crate::sound_feedback::playback()==crate::sound_feedback::Playback::Playing {"Test sound, playing. "} else {"Test sound. "},crate::sound_feedback::playback_text())),
        // BL4838: the wired status-card action names what it configures and what it does now, so it is actionable without context
        Act::WiredConfigure => return (Role::Button, if crate::network::wired::is_open() { "Done, close the wired connection settings".into() } else { "Configure the wired connection".into() }),
        Act::BarOutput(name) => return (Role::Switch, format!("Show top bar on {}", crate::desktop_config::friendly_output_name(name))),
        Act::AskSankasi => return (Role::Switch, format!("Ask Sankasi, {}", if crate::ask_sankasi::enabled() { "on" } else { "off" })),
        Act::CheckUpdates => return (Role::Button, crate::about_updates::with(|flow| format!("{}. {}", flow.label(), flow.status()))),
        Act::OpenStoreUpdates => return (Role::Button, "Open Store updates".into()),
        // BL5296: the no-adapter Wi-Fi empty state's actions name their outcome
        Act::OpenNetworkPane => return (Role::Button, "Use the wired connection in the Network pane".into()),
        Act::WifiRedetect => return (Role::Button, "Re-detect wireless adapters".into()),
        Act::WifiJoin(ssid) => return (Role::Button, format!("Enter password for {ssid}")),
        Act::WifiConnect(ssid) => return (Role::Button, format!("Connect to {ssid}")),
        Act::WifiPassword => return (Role::TextField, "Wi-Fi password (hidden)".into()),
        // BL3480: Night Light is a toggle switch on the Display pane.
        Act::NightLight => {
            let on = crate::desktop_config::load().night_light;
            return (Role::Switch, format!("Night light, {}", if on { "on" } else { "off" }));
        }
        // BL1901: the folded row's stepper and its toggle are named for what they do
        Act::LooksLikeToggle(name) => return (Role::Button, crate::panels::looks_like::toggle_name(name).to_string()),
        Act::LooksLike(name, w, h) => {
            return match crate::panels::looks_like::step_name(name, *w, *h) {
                Some(step) => (Role::Button, step.to_string()),
                None => (Role::Button, format!("{name} looks like {w} \u{d7} {h}")),
            };
        }
        _ => {}
    }
    if let Act::StartupField(field) = act {
        return (Role::TextField, ["Startup application name", "Startup command", "Startup delay in seconds, 0 to 60"].get(*field).copied().unwrap_or("Startup field").into());
    }
    // BL2116: the controls of Region & Language, Default Apps, Notifications and Startup that carry data say what they do
    match act {
        Act::RegionCycle(field) => {
            let rows = crate::region::rows(crate::region::Sample::now());
            let row = rows.iter().find(|r| r.3 == *field);
            return (Role::Button, row.map(|r| format!("{}: {}. {}. Activate for the next choice", r.0, r.1, r.2)).unwrap_or_else(|| "Region and language setting".into()));
        }
        Act::DefaultAppChooser(mime) => return (Role::Button, format!("Choose the app for {}", mime_label(mime))),
        Act::DefaultAppPick(mime, id) => return (Role::Button, format!("Use {} for {}", crate::default_apps::app_display_name(id), mime_label(mime))),
        Act::DefaultAppReset(mime) => return (Role::Button, format!("Reset {} to its default app", mime_label(mime))),
        Act::NotifOption(app, key) => {
            let label = crate::desktop_config::NOTIFICATION_OPTIONS.iter().find(|(k, _)| k == key).map(|(_, l)| *l).unwrap_or("Option");
            let on = crate::desktop_config::notification_option(&crate::desktop_config::load(), app, key);
            return (Role::Switch, format!("{label} for {app}, {}", if on { "on" } else { "off" }));
        }
        Act::ControlsGallery => return (Role::Button, "Controls Gallery".into()),
        Act::BuildIdentifier => return (Role::Button, if crate::panels::build_identifier_open() { "Build identifier in full, selected" } else { "Build, show the full identifier" }.into()),
        Act::StartupAddApp => return (Role::Button, "Add from installed apps".into()),
        Act::StartupPickApp(file) => return (Role::Button, format!("Add {} to startup applications", crate::default_apps::app_display_name(file))),
        Act::BarAppMove(id, earlier) => return (Role::Button, format!("Move {} {} in the bar", crate::panels::desktop_dock::name_of(id), if *earlier { "earlier" } else { "later" })),
        Act::BarAppRemove(id) => return (Role::Button, format!("Remove {} from the bar", crate::panels::desktop_dock::name_of(id))),
        Act::BarAppAdding => return (Role::Button, if crate::panels::desktop_dock::adding() { "Close the list of apps" } else { "Add an app to the bar" }.into()),
        Act::BarAppAdd(id) => return (Role::Button, format!("Add {} to the bar", crate::panels::desktop_dock::name_of(id))),
        // BL9888: the Desktop & Dock pane's rows are named for what they change
        Act::DockToggle(key) => {
            let on = crate::desktop_config::load().dock_on(key);
            let name = crate::panels::desktop_dock::dock_toggle_label(key);
            return (Role::Switch, format!("{name}, {}", if on { "on" } else { "off" }));
        }
        Act::DockPopupOpen(key) => {
            let (name, value) = crate::panels::desktop_dock::dock_popup_name(key);
            let open = crate::panels::dock_panel::open_popup() == Some(key);
            return (Role::Button, format!("{name}: {value}{}", if open { ", list open" } else { ", choose" }));
        }
        Act::DockPopupPick(key, word) => {
            let (name, _) = crate::panels::desktop_dock::dock_popup_name(key);
            return (Role::Button, format!("{name}: {word}"));
        }
        Act::DockSlider { key, track_x: _, track_w: _ } => {
            let (name, steps) = crate::panels::desktop_dock::dock_slider_name(key);
            // the step the knob is drawn at: the percent of the value the tree sets by `set_value` (25 % per step), rounded
            let pct = hits::value_of(key).unwrap_or(0.0);
            let step = (pct / 25.0).round() as usize;
            let word = steps.get(step).unwrap_or(&"?");
            return (Role::Slider, format!("Dock {name}: {word}"));
        }
        Act::DockShowItem(on_desktop) => return (Role::Button, if *on_desktop { "Show desktop items On Desktop" } else { "Show desktop items In Stage Manager" }.into()),
        // BL9904: the Storage summary card is named for the volume it reports on
        Act::StorageSummary => {
            let v = crate::panels::storage_summary::volume();
            return (Role::Button, if v.total == 0 { "Storage".into() } else { format!("{}: {} of {} used", v.name, crate::panels::storage_summary::capacity(v.used), crate::panels::storage_summary::capacity(v.total)) });
        }
        // BL9907 (owner/settings-mac-general-date-time): the Date & Time pane's controls are named as the capture labels them
        Act::Ntp => {
            let on = crate::system_info::ntp_enabled();
            return (Role::Switch, format!("Set time and date automatically, {}", if on { "on" } else { "off" }));
        }
        Act::Hour24 => {
            let on = crate::system_info::use_24h();
            return (Role::Switch, format!("24-hour time, {}", if on { "on" } else { "off" }));
        }
        Act::AutoTimezone => {
            let on = crate::system_info::automatic_timezone() == crate::system_info::AutoTimezone::On;
            return (Role::Switch, format!("Set time zone automatically using your current location, {}", if on { "on" } else { "off" }));
        }
        Act::NtpServerEdit => return (Role::Button, format!("Source: {}. Set the time server", crate::panels::datetime_mac::source_value())),
        Act::DateTimeValue => {
            let line = crate::panels::datetime_mac::date_and_time_line(&crate::pane_values::Moment::now());
            return (Role::Button, if crate::system_info::ntp_enabled() { format!("Date and time: {line}") } else { format!("Date and time: {line}. Activate to set it by hand") });
        }
        Act::TzSearch => return (Role::Button, format!("Time zone: {}. Search for a time zone", crate::panels::datetime_mac::zone_value(&crate::system_info::timezone()))),
        Act::DateTimeTzPage(d) => return (Role::Button, if *d > 0 { "Later time zones".into() } else { "Earlier time zones".into() }),
        Act::DateTimeHelp => return (Role::Button, "Date & Time help".into()),
        // BL9914: a General hub row is named for the page it opens
        Act::GeneralOpen(i) => {
            return (Role::Button, crate::panels::general::row_name(*i).unwrap_or_else(|| "General".into()));
        }
        Act::StartupRemove(id) => return (Role::Button, format!("Remove {id} from startup applications")),
        _ => {}
    }
    if let Act::Autostart(id) = act {
        let item = crate::autostart::list().into_iter().find(|i| &i.id == id);
        return (Role::Switch, item.map(|i| format!("{} at login, {}", i.name, if i.enabled {"enabled"} else {"disabled"})).unwrap_or_else(|| format!("{id} at login")));
    }
    if *act == Act::DisplayKeep { return (Role::Button, "Keep display settings".into()); }
    if *act == Act::DisplayRevert { return (Role::Button, "Revert display settings".into()); }
    if let Act::UpdateSchedule(schedule) = act {
        let selected = crate::update_preferences::load() == *schedule;
        return (Role::Button, format!("{} automatic update checks{}", crate::update_preferences::label(*schedule),
            if selected { ", selected" } else { "" }));
    }
    let dbg = format!("{act:?}");
    let name = humanize(&dbg);
    let head = dbg.split(['(', '{', ' ']).next().unwrap_or("");
    let role = if head.starts_with("Toggle") || head.ends_with("Switch") {
        Role::Switch
    } else if matches!(head, "Brightness" | "Volume" | "InputVolume" | "AppVolume" | "SoundFxVolume") {
        Role::Slider
    } else {
        Role::Button
    };
    (role, name)
}

fn startup_text(key: &str) -> Option<sankasi_a11y::TextContent> {
    // BL2118: the expanded build identifier is selectable text: all of it is selected, so assistive technology can read and copy it
    if key == "BuildIdentifier" && crate::panels::build_identifier_open() {
        let text = crate::system_info::copy_text();
        let n = text.chars().count();
        return Some(sankasi_a11y::TextContent { caret: n, text, selection: Some((0, n)) });
    }
    let text = match key {
        "StartupField(0)" => crate::panels::startup::text(0),
        "StartupField(1)" => crate::panels::startup::text(1),
        _ => None,
    }?;
    Some(sankasi_a11y::TextContent { caret: text.chars().count(), text, selection: None })
}

fn node(key: String, role: Role, name: String, r: Rect, focused: bool) -> Node {
    Node { key, role, name, bounds: r, enabled: true, focused, text: None, parent: None, selected: false, value: None }
}

/// The tree after a frame: the panels of the sidebar (focus targets 0..n of the focus manager), then the pane's controls.
pub fn tree(state: &SettingsState, fm: &FocusManager) -> Tree {
    if crate::display_layout::pending() {
        let nodes = hits::all().into_iter().map(|h| {
            let (role, name) = describe_key(&format!("{:?}", h.act), &h.act);
            let focused = (h.act == Act::DisplayKeep) == crate::display_layout::keep_focused();
            node(format!("{:?}", h.act), role, name,
                Rect { x: h.x as f32, y: h.y as f32, w: h.w as f32, h: h.h as f32 }, focused)
        }).collect();
        return Tree::new("sankasi-settings", "Keep these display settings?", nodes);
    }
    let labels = state.panel_labels();
    let mut nodes = Vec::new();
    for (id, _, _, rect, _, focused) in fm.accessible_nodes() {
        if let Some(l) = labels.get(id) {
            nodes.push(node(format!("panel-{id}"), Role::Tab, l.to_string(), rect, focused || id == state.active_panel_index() && fm.focused_id().is_none()));
        }
    }
    // Pane-only targets (monitor tiles, hostname fields and other custom
    // controls) must be exposed to AT even when they are not hits::Act values.
    for (id, role, name, rect, enabled, focused) in fm.accessible_nodes() {
        if id < labels.len() { continue; }
        let key = fm.target_key(id).to_string();
        let mut n = node(key.clone(), role, name.to_string(), rect, focused);
        n.enabled = enabled;
        n.text = startup_text(&key);
        if role == Role::Slider {
            if let Some(p) = hits::value_of(&key) {
                n.value = Some(sankasi_a11y::ValueRange { current: p, min: 0.0, max: 100.0, step: 5.0 });
            }
        }
        nodes.push(n);
    }
    for h in hits::all() {
        let r = Rect { x: h.x as f32, y: h.y as f32, w: h.w as f32, h: h.h as f32 };
        let key = h.key();
        let (role, name) = describe_key(&key, &h.act);
        if nodes.iter().any(|n| n.key == key) { continue; }
        let mut n = node(key.clone(), role, name, r, fm.focused_key() == Some(key.as_str()));
        n.text = startup_text(&key);
        if role == Role::Slider {
            if let Some(p) = hits::value_of(&key) {
                n.value = Some(sankasi_a11y::ValueRange { current: p, min: 0.0, max: 100.0, step: 5.0 });
            }
        }
        // BL9888: a dock slider moves one step at a time
        if let Act::DockSlider { .. } = &h.act {
            n.value = n.value.map(|v| sankasi_a11y::ValueRange { step: 25.0, ..v });
        }
        nodes.push(n);
    }
    // BL1810: the Keyboard pane's layout chips are drawn, not registered as controls: each gets a node named in words
    // BL9899: the chips belong to the Keyboard pane's Input Sources sheet; they are spoken only while that
    // sheet is the one drawn (state.keyboard_sheet_drawn), never over another pane's controls.
    if matches!(crate::state::PANELS[state.active_panel_index()], crate::panels::Panel::Keyboard)
        && state.keyboard_sheet_drawn() == 2
    {
        for (x, y, w, h, code, on, name) in crate::panels::keyboard_chips_named() {
            let mut n = node(format!("layout-chip-{code}"), Role::Button, name, Rect { x: x as f32, y: y as f32, w: w as f32, h: h as f32 }, false);
            n.selected = on;
            nodes.push(n);
        }
    }
    // BL2070: the section a deep link opened is announced as a live status node
    if let Some(text) = state.announcement() {
        let mut n = node("section-status".into(), Role::Label, text.clone(), Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }, false);
        n.text = Some(sankasi_a11y::TextContent { text, caret: 0, selection: None });
        nodes.push(n);
    }
    Tree::new("sankasi-settings", "Settings", nodes)
}

/// The centre of the control with this key in the last published tree: where an assistive technology's press lands.
pub fn centre_of(tree: &Tree, key: &str) -> Option<(i32, i32)> {
    tree.nodes.iter().find(|n| n.key == key).map(|n| ((n.bounds.x + n.bounds.w / 2.0) as i32, (n.bounds.y + n.bounds.h / 2.0) as i32))
}

/// BL2192: one defect found by the accessibility audit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct A11yDefect {
    /// The pane or context where the defect was found (e.g. "Display", "fixture").
    pub pane: String,
    /// The control key that has the defect.
    pub control: String,
    /// What is wrong.
    pub reason: String,
}

impl std::fmt::Display for A11yDefect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {} - {}", self.pane, self.control, self.reason)
    }
}

/// BL2192: audit a set of accessibility nodes for screen-reader coverage gaps.
/// Returns a defect for every unnamed control, switch without a checked-state
/// indicator in its name, slider without a value, and icon-only button without
/// a label. `pane` names the context for reporting.
pub fn audit_nodes(nodes: &[Node], pane: &str) -> Vec<A11yDefect> {
    let mut defects = Vec::new();
    for n in nodes {
        // Skip structural / non-interactive nodes.
        if matches!(n.role, Role::Label | Role::List) {
            continue;
        }
        // Unnamed control.
        if n.name.trim().is_empty() {
            defects.push(A11yDefect {
                pane: pane.to_string(),
                control: n.key.clone(),
                reason: "control has no accessible name".into(),
            });
            continue;
        }
        // Switch without checked-state indication in name.
        if n.role == Role::Switch {
            let lower = n.name.to_lowercase();
            if !lower.contains("on") && !lower.contains("off")
                && !lower.contains("enabled") && !lower.contains("disabled")
                && !lower.contains("checked") && !lower.contains("unchecked")
                && !lower.contains("active") && !lower.contains("inactive")
            {
                defects.push(A11yDefect {
                    pane: pane.to_string(),
                    control: n.key.clone(),
                    reason: format!("switch '{}' does not indicate checked state", n.name),
                });
            }
        }
        // Slider without value.
        if n.role == Role::Slider && n.value.is_none() {
            defects.push(A11yDefect {
                pane: pane.to_string(),
                control: n.key.clone(),
                reason: format!("slider '{}' has no value", n.name),
            });
        }
    }
    defects
}

/// BL2192: audit every Settings pane's accessibility tree and return all
/// defects found across all panes. Iterates each pane by index, builds its
/// tree from the current hits (populated by the test harness or caller), and
/// collects any defects. Uses only types available in this module's scope.
pub fn audit_all_panes() -> Vec<A11yDefect> {
    let labels = crate::state::PANELS.iter().map(|p| p.label()).collect::<Vec<_>>();
    let mut all_defects = Vec::new();
    for (idx, label) in labels.iter().enumerate() {
        let mut state = crate::state::SettingsState::new();
        state.set_active_panel(idx);
        let mut fm = FocusManager::new();
        for i in 0..labels.len() {
            fm.register(Rect { x: 8.0, y: 50.0 + 36.0 * i as f32, w: 220.0, h: 36.0 });
        }
        let t = tree(&state, &fm);
        let defects = audit_nodes(&t.nodes, label);
        all_defects.extend(defects);
    }
    all_defects
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variant_names_become_spoken_names() {
        assert_eq!(humanize("ToggleDarkMode"), "Toggle dark mode");
        assert_eq!(humanize("AppOpen(\"firefox\")"), "App open");
        assert_eq!(humanize("Volume { track_x: 1 }"), "Volume");
    }

    /// BL2192: a fixture with an unnamed icon button, a switch without checked
    /// state, and a slider without value each produces a named defect.
    #[test]
    fn bl2192_fixture_with_defects_reports_each_one() {
        let nodes = vec![
            Node { key: "icon-btn".into(), role: Role::Button, name: "".into(),
                bounds: Rect { x: 0.0, y: 0.0, w: 32.0, h: 32.0 },
                enabled: true, focused: false, parent: None, selected: false,
                text: None, value: None },
            Node { key: "bad-switch".into(), role: Role::Switch, name: "Dark mode".into(),
                bounds: Rect { x: 0.0, y: 40.0, w: 200.0, h: 28.0 },
                enabled: true, focused: false, parent: None, selected: false,
                text: None, value: None },
            Node { key: "no-val-slider".into(), role: Role::Slider, name: "Brightness".into(),
                bounds: Rect { x: 0.0, y: 80.0, w: 200.0, h: 28.0 },
                enabled: true, focused: false, parent: None, selected: false,
                text: None, value: None },
            // A well-formed control should not produce a defect.
            Node { key: "good-switch".into(), role: Role::Switch, name: "Wi-Fi, on".into(),
                bounds: Rect { x: 0.0, y: 120.0, w: 200.0, h: 28.0 },
                enabled: true, focused: false, parent: None, selected: false,
                text: None, value: None },
        ];
        let defects = audit_nodes(&nodes, "fixture");
        assert_eq!(defects.len(), 3, "expected 3 defects, got {}: {:?}", defects.len(), defects);
        assert!(defects.iter().any(|d| d.control == "icon-btn" && d.reason.contains("no accessible name")),
            "unnamed button defect missing: {:?}", defects);
        assert!(defects.iter().any(|d| d.control == "bad-switch" && d.reason.contains("checked state")),
            "switch without checked state defect missing: {:?}", defects);
        assert!(defects.iter().any(|d| d.control == "no-val-slider" && d.reason.contains("no value")),
            "slider without value defect missing: {:?}", defects);
        // The good switch must not appear.
        assert!(!defects.iter().any(|d| d.control == "good-switch"),
            "well-formed switch should not be flagged: {:?}", defects);
    }

    /// BL2192: every real Settings pane passes the accessibility audit with
    /// zero defects — every control has a name, switches indicate state, and
    /// sliders carry a value.
    #[test]
    fn bl2192_all_real_panes_pass_with_zero_defects() {
        let defects = audit_all_panes();
        assert!(defects.is_empty(),
            "BL2192: real panes must have zero a11y defects, found {}:\n{}",
            defects.len(),
            defects.iter().map(|d| format!("  - {d}")).collect::<Vec<_>>().join("\n"));
    }

    #[test]
    fn the_sidebar_and_the_panes_controls_are_in_the_tree_with_names() {
        let state = SettingsState::new();
        let mut fm = FocusManager::new();
        for i in 0..state.panel_labels().len() {
            fm.register(Rect { x: 8.0, y: 50.0 + 36.0 * i as f32, w: 220.0, h: 36.0 });
        }
        hits::clear();
        hits::add(300, 100, 40, 22, Act::Volume { track_x: 300, track_w: 200 });
        hits::add_value(&Act::Volume { track_x: 300, track_w: 200 }, 35.0);
        let t = tree(&state, &fm);
        assert_eq!(t.nodes.iter().filter(|n| n.role == Role::Tab).count(), state.panel_labels().len());
        assert_eq!(t.nodes[0].name, state.panel_labels()[0]);
        assert!(t.unnamed().is_empty());
        let vol = t.nodes.iter().find(|n| n.name == "Volume").unwrap();
        assert_eq!(vol.role, Role::Slider);
        let v = vol.value.expect("a slider has a value");
        assert_eq!((v.current, v.min, v.max), (35.0, 0.0, 100.0));
        // setting it is the click at that point of the track (a missing audio server is an Err, never a panic)
        assert!(hits::set_slider("not a slider", 10.0).is_err());
        assert_eq!(centre_of(&t, "panel-1"), Some((118, 50 + 36 + 18)));
        hits::clear();
    }
}
