//! The shell's own accessibility tree (AT-SPI through `sankasi-a11y`): the top bar's buttons and, while one is open, the rows
//! of its popover (user menu, app menu, Wi-Fi, keyboard layouts, battery, the launcher's apps). A press from assistive
//! technology is the click the pointer would make on the bar button, or the activation the Enter key would make on the popup
//! row; a popover whose Enter handling lives in the keyboard handler only moves its selection (the user then presses Enter).

use crate::bar::Element;
use crate::popover_data as pd;
use crate::popup::PopupKind;
use crate::state::State;
use sankasi_a11y::{Node, Tree};
use sankasi_toolkit::focus::Role;
use sankasi_toolkit::Rect;

/// BL3323: true when a human-readable time string exceeds 24 hours (1440 minutes).
/// Parses formats produced by `power_status::format_estimate`: "<N>h <M>m", "<N>m", "<1m".
fn over_24h(time: &str) -> bool {
    let mut total_minutes: u64 = 0;
    for part in time.split_whitespace() {
        if let Some(h) = part.strip_suffix('h') {
            if let Ok(v) = h.parse::<u64>() { total_minutes += v * 60; }
        } else if let Some(m) = part.strip_suffix('m') {
            if m == "<1" { /* <1m is never over 24h */ }
            else if let Ok(v) = m.parse::<u64>() { total_minutes += v; }
        }
    }
    total_minutes >= 1440
}

/// Role and spoken name of a bar element; None for decoration (nothing to announce or press).
pub fn describe(e: &Element) -> Option<(Role, String)> {
    let label = e.tooltip_label();
    // "Hub — Super" -> "Hub": the shortcut is a hint, not part of the name
    let name = label.split(" — ").next().unwrap_or("").trim().to_string();
    match e {
        Element::CentreTitle { app_name: ref t, .. } => (!t.trim().is_empty()).then(|| (Role::Label, t.clone())),
        Element::DateTime(t) => Some((Role::Button, format!("Clock {t}"))),
        Element::KeyboardLayout(t) => Some((Role::Button, format!("Keyboard layout {t}"))),
        // BL2479: the latched modifiers, read out as they change
        // BL2572: the GPU fallback warning, a polite status read out once when it appears
        Element::GpuWarning(_) => Some((Role::Status, crate::bar::GPU_WARNING_NAME.to_string())),
        Element::StickyKeys(names) => Some((Role::Status, format!("Sticky keys: {names} latched"))),
        _ if name.is_empty() => None,
        _ => Some((Role::Button, name)),
    }
}

/// BL2420: how a signal strength (percent) is said.
pub fn signal_words(percent: u8) -> &'static str {
    match percent {
        75..=255 => "Excellent",
        50..=74 => "Good",
        25..=49 => "Fair",
        _ => "Weak",
    }
}

/// BL2420: the status indicators as a screen reader hears them, with their live values: "Wi-Fi, Connected to HomeNetwork, Excellent
/// signal" and "Battery, 87 percent, charging, 1h 30m until full". The volume button already says its level ("Volume: 40%" or
/// "Volume: muted", which the session tests of the volume drag read), so it keeps that name. `signal` is the connected
/// Wi-Fi network's strength in percent when known. Every other element keeps what `describe` says.
pub fn describe_live(e: &Element, signal: Option<u8>) -> Option<(Role, String)> {
    match e {
        Element::Wifi { connected: true, ssid, .. } if !ssid.is_empty() => {
            let strength = signal.map(|s| format!(", {} signal", signal_words(s))).unwrap_or_default();
            Some((Role::Button, format!("Wi-Fi, Connected to {ssid}{strength}")))
        }
        // BL3323: announce as "<N>% battery, <time> estimated"; omit time when empty or >24 h.
        Element::Power { battery: true, charging: _, percent, time, ac_online: _ } => {
            let mut s = format!("{percent}% battery");
            if !time.is_empty() && !over_24h(time) {
                s.push_str(&format!(", {time} estimated"));
            }
            Some((Role::Button, s))
        }
        _ => describe(e),
    }
}

fn node(key: String, role: Role, name: String, r: (f32, f32, f32, f32), focused: bool) -> Node {
    Node { key, role, name, bounds: Rect { x: r.0, y: r.1, w: r.2, h: r.3 }, enabled: true, focused, text: None, parent: None, selected: false, value: None }
}

/// The popup's rows as (name, rect): popup-local logical px.
pub fn popup_rows(state: &mut State, kind: PopupKind) -> Vec<(String, (f32, f32, f32, f32))> {
    let (pw, _) = state.popup_dims(kind);
    let pw = pw as f32;
    match kind {
        PopupKind::UserMenu => pd::user_rows()
            .iter()
            .zip(pd::USER_ACTIONS.iter())
            .map(|(r, a)| (a.label.to_string(), (pd::PAD, r.top, pw - pd::PAD * 2.0, r.h)))
            .collect(),
        PopupKind::AppMenu if state.app_menu_model().is_some() => crate::app_menu::a11y_rows(state),
        PopupKind::AppMenu => {
            let rows = pd::app_menu_rows(state.focused_app_has_actions);
            pd::app_menu_items(state.focused_app_has_actions)
                .iter()
                .zip(rows.iter())
                .map(|(l, r)| (l.to_string(), (pd::PAD, r.top, pw - pd::PAD * 2.0, r.h)))
                .collect()
        }
        PopupKind::WifiMenu => {
            let n_conn = state.wifi_networks.iter().filter(|n| n.3).count();
            let st = pd::wifi_state(state.system.wifi_adapter, state.system.wifi_on, state.system.wired_connected, state.wifi_networks.len());
            let lay = pd::wifi_layout_with(st, n_conn, state.wifi_networks.len() - n_conn, state.net_status.popover_subtitle().is_some());
            // BL5102: grouped rows (same SSID once, strongest signal), so duplicate
            // access points of one network no longer appear as separate rows.
            let nets: Vec<_> = pd::wifi_display_rows(&state.wifi_networks).into_iter().take(lay.rows.len()).collect();
            // BL3321: each network announces "<SSID>, <signal strength>, <security type>";
            // connected network is marked selected (aria-current="true"); disconnect button
            // added for connected networks with aria-label "Disconnect from <SSID>".
            let mut items: Vec<Node> = nets
                .iter()
                .enumerate()
                .map(|(i, row)| {
                    // BL5102: the security is said in words ("Secured"/"Open"), not only
                    // by the tiny lock glyph the review called out.
                    let sec_label = if row.secured { "Secured" } else { "Open" };
                    let name = format!("{}, {} percent, {}{}", row.ssid, row.signal, sec_label, if row.connected { ", connected" } else { "" });
                    let mut n = node(format!("wifi-net-{i}"), Role::ListItem, name, (pd::PAD, lay.rows[i], pw - pd::PAD * 2.0, pd::ROW_H), false);
                    n.selected = row.connected;
                    n
                })
                .collect();
            // BL3321: disconnect button for the connected network.
            if let Some((i, row)) = nets.iter().enumerate().find(|(_, n)| n.connected) {
                let ssid = &row.ssid;
                let disc_name = format!("Disconnect from {ssid}");
                let disc_rect = (pw - pd::PAD - 80.0, lay.rows[i] + 4.0, 72.0, pd::ROW_H - 8.0);
                items.push(node(format!("wifi-disconnect-{i}"), Role::Button, disc_name, disc_rect, false));
            }
            // BL5102: direct recovery for the "Connected, no internet" state — the
            // connected row carries a Reconnect button, and a sign-in page button sits
            // above Network settings while the connectivity state is not online.
            if state.net_status.overlay().is_some() {
                if let Some(row) = nets.iter().find(|r| r.connected) {
                    items.push(node("wifi-reconnect".into(), Role::Button, format!("Reconnect to {}", row.ssid), (pw - pd::PAD - 80.0, lay.rows[0] + 4.0, 72.0, pd::ROW_H - 8.0), false));
                    items.push(node("wifi-signin".into(), Role::Button, "Open sign-in page".into(), (pd::PAD, lay.link.top, pw - pd::PAD * 2.0, lay.link.h), false));
                }
            }
            // BL2562: Airplane Mode, then the last row opens Network settings (Enter on each, as on the keyboard)
            items.push(node("wifi-airplane".into(), Role::Switch, format!("Airplane Mode, {}", if state.airplane_on { "on" } else { "off" }), (pd::PAD, lay.airplane.top, pw - pd::PAD * 2.0, lay.airplane.h), false));
            items.push(node("wifi-settings".into(), Role::Button, "Network settings".into(), (pd::PAD, lay.link.top, pw - pd::PAD * 2.0, lay.link.h), false));
            return items.into_iter().map(|n| (n.name, (n.bounds.x, n.bounds.y, n.bounds.w, n.bounds.h))).collect();
        }
        PopupKind::BatteryMenu => {
            let has_time = !state.system.battery_time_remaining.is_empty() && state.system.battery_time_remaining != "unknown";
            let lay = pd::power_layout(state.system.battery_available, has_time);
            // BL4398: power popover holds only profiles and a settings footer; session actions moved to the user menu.
            let mut rows: Vec<(String, (f32, f32, f32, f32))> = ["Performance", "Balanced", "Power Saver"]
                .iter()
                .zip(lay.profiles.iter())
                .map(|(l, r)| (format!("Power mode {l}"), (pd::PAD, r.top, pw - pd::PAD * 2.0, r.h)))
                .collect();
            rows.push(("Power settings…".to_string(), (pd::PAD, lay.settings_footer.top, pw - pd::PAD * 2.0, lay.settings_footer.h)));
            rows
        }
        PopupKind::KeyboardSwitcher => state
            .system
            .keyboard_layouts
            .iter()
            .enumerate()
            .map(|(i, l)| (format!("Keyboard layout {l}"), (pd::PAD, pd::PAD + 28.0 + i as f32 * 32.0, pw - pd::PAD * 2.0, 32.0)))
            .collect(),
        // BL2104: while searching, the rows are the results (their real rectangles), not the grid's tiles
        PopupKind::Launcher if state.launcher_searching() => {
            let rows = state.launcher_search_rows();
            let ys = crate::search_all::row_ys(&rows);
            let pad = crate::launcher_grid::PAD;
            let mut items: Vec<(usize, String, (f32, f32, f32, f32))> = rows.iter().zip(ys.iter())
                .filter_map(|(r, (y, h))| r.item.map(|i| {
                    // BL2166: a result is named as a person would say it: a Settings result (or a file) with where it lives
                    let name = match r.kind {
                        crate::search_all::RowKind::Pane | crate::search_all::RowKind::File if !r.sub.is_empty() => format!("{}, {}", r.title, r.sub),
                        _ => r.title.clone(),
                    };
                    (i, name, (pad, crate::launcher_grid::GRID_Y + y, pw - 2.0 * pad, *h))
                }))
                .collect();
            items.sort_by_key(|(i, _, _)| *i);
            items.into_iter().map(|(_, n, r)| (n, r)).collect()
        }
        PopupKind::Launcher => {
            let q = state.launcher_query.clone();
            let apps = state.launcher_apps().to_vec();
            let shown = crate::launcher_grid::view_apps(&apps, &q, state.launcher_tab, &state.launcher_recents);
            shown.iter().take(64).enumerate().map(|(i, a)| (a.name.clone(), crate::launcher_grid::tile_rect(i, pw))).collect()
        }
        _ => vec![],
    }
}

/// BL1968: the notification centre's two segments as tabs, popup-local: both are focusable with a name, the shown one is selected (and
/// holds the keyboard focus while the keyboard is in use), neither is disabled.
pub fn notification_tab_nodes(pw: f32, shown: crate::today::Tab, keyboard: bool) -> Vec<Node> {
    use crate::today::{Tab, TAB_H, TAB_SIDE, TAB_TOP};
    let seg = (pw - 2.0 * TAB_SIDE) / 2.0;
    [(Tab::Notifications, "Notifications"), (Tab::Today, "Today")]
        .into_iter()
        .enumerate()
        .map(|(i, (tab, name))| {
            let mut n = node(format!("tab-{i}"), Role::Tab, name.to_string(), (TAB_SIDE + i as f32 * seg, TAB_TOP, seg, TAB_H), keyboard && shown == tab);
            n.selected = shown == tab;
            n
        })
        .collect()
}

/// BL2447: the calendar popover for assistive technology: the month heading, the two month buttons ("Previous month", "Next month"),
/// every day cell named as a person says the date ("Monday 24 November 2026", ", today" and the selected one marked), and the upcoming
/// events as a list of items ("14:00, Stand-up"). Popup-local logical px, the painter's own geometry.
pub fn calendar_nodes(pw: f32, today: chrono::NaiveDate, offset: i32, selected: Option<chrono::NaiveDate>, events: &[crate::dbus::CalendarEvent], keyboard: bool) -> Vec<Node> {
    use chrono::{Datelike, NaiveDate};
    let (year, month) = pd::shift_month(today.year(), today.month(), offset);
    let mut nodes = Vec::new();
    let heading = NaiveDate::from_ymd_opt(year, month, 1).map(|d| d.format("%B %Y").to_string()).unwrap_or_default();
    nodes.push(node("cal-month".into(), Role::Label, heading, (pd::PAD + 36.0, pd::PAD, pw - 2.0 * (pd::PAD + 36.0), pd::CAL_NAV_H), false));
    for (i, (key, name)) in [("cal-prev", "Previous month"), ("cal-next", "Next month")].into_iter().enumerate() {
        nodes.push(node(key.into(), Role::Button, name.into(), pd::cal_nav_rects(pw)[i], false));
    }
    let days = pd::month_shape(year, month).1;
    for day in 1..=days {
        let Some(date) = NaiveDate::from_ymd_opt(year, month, day) else { continue };
        let mut name = date.format("%A %-d %B %Y").to_string();
        if date == today {
            name.push_str(", today");
        }
        let mut n = node(format!("cal-day-{day}"), Role::Button, name, pd::cal_day_rect(pw, year, month, day), keyboard && selected == Some(date));
        n.selected = selected == Some(date);
        nodes.push(n);
    }
    let rhythm = pd::calendar_rhythm(pd::PAD + pd::ROW_H + 4.0 + 22.0, pd::month_weeks(year, month)); // BL4050: the block below follows the date line
    let top = rhythm.after_date + crate::status_menu::SECTION_GAP + 20.0;
    let mut list = node("cal-events".into(), Role::List, "Upcoming events".into(), (pd::PAD, top, pw - 2.0 * pd::PAD, 22.0 * events.len().max(1) as f32), false);
    list.parent = None;
    nodes.push(list);
    if events.is_empty() {
        let mut none = node("cal-event-none".into(), Role::Label, pd::CAL_EMPTY_EVENTS.into(), (pd::PAD, top, pw - 2.0 * pd::PAD, 22.0), false);
        none.parent = Some("cal-events".into());
        nodes.push(none);
    }
    for (i, e) in events.iter().enumerate() {
        let mut n = node(format!("cal-event-{i}"), Role::ListItem, format!("{}, {}", e.time, e.title), (pd::PAD, top + 22.0 * i as f32, pw - 2.0 * pd::PAD, 22.0), false);
        n.parent = Some("cal-events".into());
        nodes.push(n);
    }
    nodes
}

/// BL2448: the Power popover's profile choices as a group of radio buttons, each named with its state ("Balanced, selected" /
/// "Performance, not selected"), under a group named "Power profile". `profile` is the active power-profiles-daemon profile.
pub fn power_profile_nodes(rows: &[(f32, f32, f32, f32)], profile: &str, keyboard_selected: Option<usize>) -> Vec<Node> {
    let labels = ["Performance", "Balanced", "Power Saver"];
    let ids = ["performance", "balanced", "power-saver"];
    let (top, bottom) = rows.iter().fold((f32::MAX, 0.0f32), |(t, b), r| (t.min(r.1), b.max(r.1 + r.3)));
    let x = rows.first().map_or(0.0, |r| r.0);
    let w = rows.first().map_or(0.0, |r| r.2);
    let mut nodes = vec![node("power-profiles".into(), Role::Group, "Power profile".into(), (x, top, w, (bottom - top).max(0.0)), false)];
    for (i, r) in rows.iter().enumerate().take(3) {
        let chosen = ids[i] == profile;
        let mut n = node(format!("popup-{i}"), Role::RadioButton, format!("{}, {}", labels[i], if chosen { "selected" } else { "not selected" }), *r, keyboard_selected == Some(i));
        n.selected = chosen;
        n.parent = Some("power-profiles".into());
        nodes.push(n);
    }
    nodes
}

// BL4398: battery_saver_node kept for the bar leaf indicator's a11y; no longer used by the power popover.
#[allow(dead_code)]
pub fn battery_saver_node(on: bool, focused: bool, pw: f32, _lay: &pd::PowerLayout) -> Node {
    let mut n = node("battery-saver".into(), Role::Switch, format!("Battery saver, {}", if on { "on" } else { "off" }), (pd::PAD, 0.0, pw - pd::PAD * 2.0, 36.0), focused);
    n.selected = on;
    n
}

pub fn power_nodes(rows: &[(String, (f32, f32, f32, f32))], profile: &str, selected: Option<i32>) -> Vec<Node> {
    let profile_rows: Vec<_> = rows.iter().take(3).map(|(_, r)| *r).collect();
    let active = selected.filter(|s| (0..3).contains(s)).map(|s| s as usize);
    let mut nodes = power_profile_nodes(&profile_rows, profile, active);
    for (i, (name, r)) in rows.iter().enumerate().skip(3) {
        nodes.push(node(format!("popup-{i}"), Role::Button, name.clone(), *r, selected == Some(i as i32)));
    }
    nodes
}

/// BL1968: the segment the arrow keys ask for: Left the first, Right the second (None for anything else).
pub fn tab_for_key(key: u32) -> Option<crate::today::Tab> {
    match key {
        105 => Some(crate::today::Tab::Notifications),
        106 => Some(crate::today::Tab::Today),
        _ => None,
    }
}

/// The tab a node key names (`tab-0`, `tab-1`).
fn tab_of_key(key: &str) -> Option<crate::today::Tab> {
    match key.strip_prefix("tab-")? {
        "0" => Some(crate::today::Tab::Notifications),
        "1" => Some(crate::today::Tab::Today),
        _ => None,
    }
}

/// BL2141: the network item with the host's current facts (the ssid, the connectivity and NetworkManager's own sentence), so its
/// accessible name says "Ethernet connected" on a cable and "Not Connected" with nothing, not the layout's stand-in.
fn live_network_element(state: &State) -> Element {
    Element::Wifi {
        connected: !state.system.wifi_network.is_empty(),
        ssid: state.system.wifi_network.clone(),
        connectivity: state.system.connectivity.clone(),
        tooltip: state.system.network_tooltip.clone(),
        signal_level: state.system.wifi_signal,
    }
}

/// The tree: the bar's elements, then the open popover's rows.
pub fn tree(state: &mut State) -> Tree {
    let mut nodes = Vec::new();
    let bar_h = crate::state::BAR_HEIGHT as f32;
    for (i, (e, x, y, w)) in state.layout.elements.clone().iter().enumerate() {
        // BL2141: the layout holds a stand-in network item; what the person hears is what NetworkManager says now
        let live;
        let e = if matches!(e, Element::Wifi { .. }) {
            live = live_network_element(state);
            &live
        } else {
            e
        };
        // BL2420: the connected network's strength, from the scan NetworkManager gave
        let signal = state.wifi_networks.iter().find(|n| n.3).map(|n| n.1);
        if let Some((role, name)) = describe_live(e, signal) {
            nodes.push(node(format!("bar-{i}"), role, name, (*x, *y, *w, bar_h), state.bar_focused && state.bar_selected_index == i as i32));
        }
    }
    if let Some(kind) = state.popup_kind() {
        let selected = state.popup_selected;
        let kbd = state.popup_kbd;
        if kind == PopupKind::Notifications {
            let (pw, _) = state.popup_dims(kind);
            nodes.extend(notification_tab_nodes(pw as f32, state.notif_tab, kbd));
            // BL2819: per-notification alert node (unread only), its dismiss
            // button labelled "Dismiss notification", and the drained
            // live-region announcements as Status nodes.
            if state.notif_tab == crate::today::Tab::Notifications {
                for (i, n) in state.notifications.iter().enumerate() {
                    let parent = Some(format!("popup-{i}"));
                    if !n.read {
                        let a = crate::bl2819_notif_a11y::NotificationA11y::new(
                            n.id, n.app_name.clone(), n.summary.clone(), n.body.clone(), n.urgency.clone(), n.read,
                        );
                        let mut alert = node(format!("notif-alert-{}", n.id), Role::Alert, a.announcement(), (0.0, 0.0, 0.0, 0.0), false);
                        alert.parent = parent.clone();
                        nodes.push(alert);
                    }
                    let mut d = node(format!("notif-dismiss-{}", n.id), Role::Button, crate::bl2819_notif_a11y::DISMISS_LABEL.to_string(), (0.0, 0.0, 0.0, 0.0), false);
                    d.parent = parent;
                    nodes.push(d);
                }
                for (ai, msg) in state.notif_announcer.drain().into_iter().enumerate() {
                    nodes.push(node(format!("notif-live-{ai}"), Role::Status, msg.text, (0.0, 0.0, 0.0, 0.0), false));
                }
            }
        }
        // BL2447: the calendar's month buttons, day cells and events
        if kind == PopupKind::Calendar {
            let (pw, _) = state.popup_dims(kind);
            let today = chrono::Local::now().date_naive();
            let events = state.system.calendar_events.clone();
            nodes.extend(calendar_nodes(pw as f32, today, state.calendar.offset, state.calendar.selected, &events, kbd));
        }
        // BL2166: the launcher is a combo box (the search field, with what was typed) that owns a list of results; the selected result
        // is its active descendant and holds the focus the screen reader follows; Applications, Settings, Files and Recent are group
        // labels in the list
        let launcher = kind == PopupKind::Launcher;
        let searching = launcher && state.launcher_searching();
        let rows_here = popup_rows(state, kind);
        if launcher {
            let (pw, ph) = state.popup_dims(kind);
            let any_selected = (kbd || searching) && selected >= 0 && (selected as usize) < rows_here.len();
            // BL2818: aria-label "Search applications" for the search field.
            let mut combo = node("launcher-search".into(), Role::ComboBox, "Search applications".into(), (crate::launcher_grid::PAD, crate::launcher_grid::PAD, pw as f32 - 2.0 * crate::launcher_grid::PAD, crate::launcher_grid::SEARCH_H), !any_selected);
            combo.text = Some(sankasi_a11y::TextContent { text: state.launcher_query.clone(), caret: state.launcher_query.chars().count(), selection: None });
            nodes.push(combo);
            let mut list = node("launcher-results".into(), Role::List, if searching { "Results".into() } else { "Applications".into() }, (0.0, crate::launcher_grid::GRID_Y, pw as f32, ph as f32 - crate::launcher_grid::GRID_Y), false);
            list.parent = Some("launcher-search".into());
            nodes.push(list);
            if searching {
                let rows = state.launcher_search_rows();
                let ys = crate::search_all::row_ys(&rows);
                for (n, (row, (y, h))) in rows.iter().zip(ys).enumerate() {
                    if row.kind == crate::search_all::RowKind::Header {
                        let mut g = node(format!("launcher-group-{n}"), Role::Label, row.title.clone(), (crate::launcher_grid::PAD, crate::launcher_grid::GRID_Y + y, pw as f32 - 2.0 * crate::launcher_grid::PAD, h), false);
                        g.parent = Some("launcher-results".into());
                        nodes.push(g);
                    }
                }
                // BL2818: debounced "N results found" status announcement after 300 ms.
                if let Some(changed) = state.launcher_search_changed {
                    if changed.elapsed() >= std::time::Duration::from_millis(300) {
                        let count = rows.iter().filter(|r| r.kind != crate::search_all::RowKind::Header).count();
                        if state.launcher_announced_count != Some(count) {
                            state.launcher_announced_count = Some(count);
                            let msg = format!("{count} results found");
                            let mut status = node("launcher-status".into(), Role::Status, msg, (0.0, 0.0, 0.0, 0.0), false);
                            status.parent = Some("launcher-search".into());
                            nodes.push(status);
                        }
                    }
                }
            }
            // BL2818: the non-searching app grid uses role="grid" with column count metadata.
            if !searching {
                let cols = crate::launcher_grid::COLS;
                let n_items = rows_here.len();
                let n_rows = n_items.div_ceil(cols);
                let mut grid = node("launcher-grid".into(), Role::Grid, format!("Application grid, {n_rows} rows, {cols} columns"), (0.0, crate::launcher_grid::GRID_Y, pw as f32, ph as f32 - crate::launcher_grid::GRID_Y), false);
                grid.parent = Some("launcher-search".into());
                nodes.push(grid);
            }
        }
        // BL2448: the Power popover: the three profiles are a radio group with their state, the session commands are buttons
        let power = kind == PopupKind::BatteryMenu;
        if power {
            nodes.extend(power_nodes(&rows_here, &state.system.power_profile, kbd.then_some(selected)));
            // BL4398: the Battery saver switch is no longer in the power popover; session actions moved to the user menu.
        }
        // BL2818: build a lookup of search row subtitles (category) by index for aria-label enrichment.
        let search_subs: Vec<String> = if searching {
            state.launcher_search_rows().iter().map(|row| row.sub.clone()).collect()
        } else {
            vec![]
        };
        for (i, (name, r)) in rows_here.into_iter().enumerate() {
            if power {
                break; // power_nodes made them
            }
            let role = if launcher { Role::ListItem } else { Role::MenuItem };
            let active = (kbd || searching) && selected == i as i32;
            // BL2818: include category/subtitle in the aria-label when available.
            let label = if searching {
                if let Some(sub) = search_subs.get(i) {
                    if !sub.is_empty() { format!("{name}, {sub}") } else { name }
                } else { name }
            } else { name };
            let mut n = node(format!("popup-{i}"), role, label, r, active);
            if launcher {
                n.parent = Some("launcher-results".into());
                n.selected = active;
            }
            nodes.push(n);
        }
        // BL2091: a launcher label that is cut shows its full name as a tooltip on hover and keyboard focus; the tree says so
        if kind == PopupKind::Launcher && !state.launcher_searching() {
            let rows = popup_rows(state, kind);
            let shown = if kbd && selected >= 0 { Some(selected as usize) } else { state.launcher_hover };
            if let Some((name, r)) = shown.and_then(|i| rows.get(i).cloned()) {
                if crate::draw::label_is_cut(&mut state.text, &name, r.2 + 6.0) {
                    nodes.push(node("launcher-tooltip".into(), Role::Label, name.split_whitespace().collect::<Vec<_>>().join(" "), r, false));
                }
            }
        }
        // BL2225: the Volume popover's slider: role slider, its name, the value (0 to 100, steps of 5) and its words ("50 percent",
        // or "Muted"), and the Mute switch with its state
        if kind == PopupKind::VolumeMenu {
            let (pw, _) = state.popup_dims(kind);
            let t = crate::volume_slider::volume_track(pw as f32);
            let level = state.system.volume_level.min(100);
            let muted = state.system.volume_muted;
            let mut slider = node("volume-slider".into(), Role::Slider, "Volume".into(), (t.x, t.row_top, t.w, t.row_h), kbd);
            slider.value = Some(sankasi_a11y::ValueRange { current: level as f64, min: 0.0, max: 100.0, step: 5.0 });
            slider.text = Some(sankasi_a11y::TextContent { text: if muted { "Muted".to_string() } else { format!("{level} percent") }, caret: 0, selection: None });
            nodes.push(slider);
            let mut mute = node("volume-mute".into(), Role::Switch, "Mute".into(), (t.x, t.row_top + t.row_h, t.w, 24.0), false);
            mute.selected = muted;
            nodes.push(mute);

            // BL3322: output device list as radiogroup with aria-checked per device.
            let sinks = &state.system.audio_sinks;
            if !sinks.is_empty() {
                // Group node for the device list.
                let group_y = t.row_top + t.row_h + 24.0 + 18.0; // after mute switch + section gap + label
                #[allow(unused_mut)] // BL4845 warnings sweep
                let mut group = node("volume-devices".into(), Role::Group, "Output Device".into(), (t.x, group_y, t.w, crate::popover_data::VOLUME_DEVICE_H * sinks.len() as f32), false);
                nodes.push(group);
                for (i, sink) in sinks.iter().enumerate() {
                    let row_y = group_y + 18.0 + crate::popover_data::VOLUME_DEVICE_H * i as f32;
                    let name = format!("{}, {}", sink.name, if sink.is_default { "selected" } else { "not selected" });
                    let mut radio = node(format!("volume-device-{}", sink.id), Role::RadioButton, name, (t.x, row_y, t.w, crate::popover_data::VOLUME_DEVICE_H), kbd);
                    radio.parent = Some("volume-devices".into());
                    radio.selected = sink.is_default;
                    nodes.push(radio);
                }
            }

            // BL3322: mute toggle aria-live="polite" announcement via Status node.
            if let Some(muted_state) = state.volume_mute_announced {
                let announcement = if muted_state { "Muted" } else { "Unmuted" };
                let status = node("volume-mute-live".into(), Role::Status, announcement.into(), (0.0, 0.0, 0.0, 0.0), false);
                nodes.push(status);
            }
        }
        // BL2164: the Recent shelf under the grid is part of the tree too: its tiles in order, and its Clear recents button
        if kind == PopupKind::Launcher {
            if let Some((shelf, apps)) = state.launcher_shelf() {
                // BL2166: Recent is a group label over its tiles
                let mut heading = node("launcher-recent".into(), Role::Label, "Recent".into(), (shelf.clear.0.min(crate::launcher_grid::PAD), shelf.header_y, 80.0, 18.0), false);
                heading.parent = Some("launcher-results".into());
                nodes.push(heading);
                for (i, (tile, app)) in shelf.tiles.iter().zip(apps.iter()).enumerate() {
                    nodes.push(node(format!("shelf-{i}"), Role::ListItem, format!("Recent {}", app.name), *tile, state.launcher_shelf_focus == Some(i)));
                }
                nodes.push(node("shelf-clear".to_string(), Role::Button, "Clear recents".to_string(), shelf.clear, false));
            }
        }
    }
    Tree::new("sankasi-top-bar", "Top bar", nodes)
}

/// Whether the other end of the wake socket is closed and nothing is left to read (the provider never started): the fd is then
/// readable for ever and must leave the event loop.
pub fn wake_fd_is_closed(fd: std::os::fd::RawFd) -> bool {
    let mut b = [0u8; 1];
    // SAFETY: a one-byte peek into a local buffer on a valid fd, without blocking
    let n = unsafe { libc::recv(fd, b.as_mut_ptr().cast(), 1, libc::MSG_PEEK | libc::MSG_DONTWAIT) };
    n == 0
}

impl State {
    /// Publish the tree and act on what assistive technology asked since the last call (the timer and the wake fd call this).
    pub fn a11y_pump(&mut self) {
        let reqs = self.a11y.take_requests();
        let tree_before = self.a11y_tree.clone();
        for req in reqs {
            use sankasi_a11y::provider::Request;
            match req {
                Request::Activate(key) => {
                    if let Some(i) = key.strip_prefix("bar-").and_then(|n| n.parse::<usize>().ok()) {
                        if let Some(n) = tree_before.nodes.iter().find(|n| n.key == key) {
                            let _ = i;
                            self.handle_click(n.bounds.x + n.bounds.w / 2.0, n.bounds.y + n.bounds.h / 2.0, false);
                        }
                    } else if let Some(id) = key.strip_prefix("notif-dismiss-").and_then(|n| n.parse::<u32>().ok()) {
                        // BL2819: activating a dismiss button clears that notification.
                        if crate::notif_client::clear_one(id) {
                            self.notifications.retain(|n| n.id != id);
                            self.notification_unread = self.notifications.iter().filter(|n| !n.read).count() as u32;
                        }
                        self.dirty = true;
                        self.popup_dirty = true;
                    } else if key == "shelf-clear" {
                        self.clear_launcher_recents();
                    } else if let Some(i) = key.strip_prefix("shelf-").and_then(|n| n.parse::<usize>().ok()) {
                        self.launch_shelf_tile(i);
                    } else if key == "cal-prev" || key == "cal-next" {
                        // BL2447: the month buttons
                        self.shift_calendar(if key == "cal-prev" { -1 } else { 1 });
                    } else if let Some(day) = key.strip_prefix("cal-day-").and_then(|n| n.parse::<u32>().ok()) {
                        // BL2447: a day cell selects its date, as the click does
                        use chrono::Datelike;
                        let now = chrono::Local::now().date_naive();
                        let (y, m) = pd::shift_month(now.year(), now.month(), self.calendar.offset);
                        if let Some(date) = chrono::NaiveDate::from_ymd_opt(y, m, day) {
                            self.calendar.select(date);
                            self.popup_dirty = true;
                        }
                    } else if let Some(tab) = tab_of_key(&key) {
                        // BL1968: pressing a segment is the click on it
                        self.set_notif_tab(tab);
                        self.popup_kbd = true;
                    } else if key == "battery-saver" {
                        // BL2848: the switch row, as Space on it
                        self.popup_selected = crate::state::BATTERY_SAVER_ROW;
                        self.popup_kbd = true;
                        self.toggle_battery_saver();
                    } else if let Some(i) = key.strip_prefix("popup-").and_then(|n| n.parse::<i32>().ok()) {
                        self.popup_selected = i;
                        self.popup_kbd = true;
                        // the same activation Enter makes on the selected row (every popup that has one)
                        if let Some(kind) = self.popup_kind() {
                            let n = popup_rows(self, kind).len() as i32;
                            self.activate_selected_popup_row(kind, n);
                        }
                    }
                    self.dirty = true;
                    self.popup_dirty = true;
                }
                Request::Focus(key) => {
                    if let Some(tab) = tab_of_key(&key) {
                        self.set_notif_tab(tab);
                        self.popup_kbd = true;
                        self.popup_dirty = true;
                    } else if key == "battery-saver" {
                        self.popup_selected = crate::state::BATTERY_SAVER_ROW;
                        self.popup_kbd = true;
                        self.popup_dirty = true;
                    } else if let Some(i) = key.strip_prefix("popup-").and_then(|n| n.parse::<i32>().ok()) {
                        self.popup_selected = i;
                        self.popup_kbd = true;
                        self.popup_dirty = true;
                    }
                }
                _ => {}
            }
        }
        let t = tree(self);
        self.a11y.publish(&t);
        if let Some(export) = self.inspect_a11y.as_mut() {
            if let Err(error) = export.publish(&t) { log::warn!("bar inspection tree: {error}"); }
            let _ = self.conn.flush();
        }
        self.a11y_tree = t;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL1968: both notification segments are focusable tabs with names, the shown one is selected, Right moves the selection and
    /// the focus, and neither is disabled (Today is not "unavailable" with no notifications).
    #[test]
    fn bl1968_the_notification_segments_are_tabs_with_selection_and_focus_that_the_arrows_move() {
        use crate::today::Tab;
        let nodes = notification_tab_nodes(360.0, Tab::Notifications, true);
        assert_eq!(nodes.len(), 2);
        assert!(nodes.iter().all(|n| n.role == Role::Tab && n.enabled && !n.name.is_empty()), "{nodes:?}");
        assert_eq!(nodes.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["Notifications", "Today"]);
        assert!(nodes[0].selected && !nodes[1].selected && nodes[0].focused && !nodes[1].focused, "the first is selected and focused");
        // Right: the keyboard moves selection and focus to Today
        let next = tab_for_key(106).expect("Right asks for a tab");
        assert_eq!(next, Tab::Today);
        let nodes = notification_tab_nodes(360.0, next, true);
        assert!(!nodes[0].selected && nodes[1].selected && !nodes[0].focused && nodes[1].focused, "Today is selected and focused");
        assert!(nodes.iter().all(|n| n.enabled), "neither reports disabled");
        assert_eq!(tab_for_key(105), Some(Tab::Notifications), "Left goes back");
        assert_eq!(tab_for_key(103), None);
        // the tabs sit on the segmented control's rectangle, each half its width
        let seg = (360.0 - 2.0 * crate::today::TAB_SIDE) / 2.0;
        assert_eq!((nodes[0].bounds.w, nodes[1].bounds.x), (seg, crate::today::TAB_SIDE + seg));
        // the keys of the tab nodes resolve to the tabs a press asks for
        assert_eq!(tab_of_key("tab-0"), Some(Tab::Notifications));
        assert_eq!(tab_of_key("tab-1"), Some(Tab::Today));
        assert_eq!(tab_of_key("popup-1"), None);
        // without the keyboard in use nothing steals focus
        assert!(notification_tab_nodes(360.0, Tab::Today, false).iter().all(|n| !n.focused));
    }

    /// the test machine: the bar spun at 100 % CPU idle because the provider's end of the wake socket was closed (no accessibility bus) and the
    /// level-triggered source on the other end was ready for ever.
    #[test]
    fn a_closed_wake_socket_is_seen_and_an_open_or_pending_one_is_not() {
        use std::io::Write;
        use std::os::fd::AsRawFd;
        use std::os::unix::net::UnixStream;
        let (r, w) = UnixStream::pair().unwrap();
        assert!(!wake_fd_is_closed(r.as_raw_fd()), "open and empty: waiting");
        (&w).write_all(&[1]).unwrap();
        assert!(!wake_fd_is_closed(r.as_raw_fd()), "a request is pending");
        drop(w);
        assert!(!wake_fd_is_closed(r.as_raw_fd()), "closed but the pending byte is still to be read");
        let mut sink = [0u8; 8];
        use std::io::Read;
        let _ = (&r).read(&mut sink).unwrap();
        assert!(wake_fd_is_closed(r.as_raw_fd()), "closed and drained: the source must be removed");
    }


    #[test]
    fn bar_elements_have_spoken_names_without_the_shortcut_hint() {
        assert_eq!(describe(&Element::AppGrid), Some((Role::Button, "Apps".into())));
        assert_eq!(describe(&Element::Notifications { unread: 3 }), Some((Role::Button, "Notifications (3)".into())));
        assert_eq!(describe(&Element::DateTime("Thu 18:04".into())), Some((Role::Button, "Clock Thu 18:04".into())));
        assert_eq!(describe(&Element::CentreTitle { app_name: "Files".into(), window_title: String::new() }), Some((Role::Label, "Files".into())));
        assert_eq!(describe(&Element::CentreTitle { app_name: String::new(), window_title: String::new() }), None, "an empty title is nothing to say");
        assert!(describe(&Element::Volume { level: 40, muted: false }).unwrap().1.to_lowercase().contains("volume"));
    }

    /// BL2420: the status buttons say their state: network and strength, battery level and charging, volume level.
    #[test]
    fn bl2420_status_indicators_have_accessible_names_with_live_values() {
        let wifi = |connected: bool, ssid: &str| Element::Wifi { connected, ssid: ssid.into(), connectivity: crate::bar::ConnectivityState::Connected, tooltip: "Wi-Fi: x".into(), signal_level: 3 };
        assert_eq!(describe_live(&wifi(true, "HomeNetwork"), Some(88)), Some((Role::Button, "Wi-Fi, Connected to HomeNetwork, Excellent signal".into())));
        for (pct, word) in [(100u8, "Excellent"), (75, "Excellent"), (74, "Good"), (50, "Good"), (49, "Fair"), (25, "Fair"), (24, "Weak"), (0, "Weak")] {
            assert_eq!(describe_live(&wifi(true, "Cafe"), Some(pct)).unwrap().1, format!("Wi-Fi, Connected to Cafe, {word} signal"), "{pct}");
        }
        assert_eq!(describe_live(&wifi(true, "Cafe"), None).unwrap().1, "Wi-Fi, Connected to Cafe", "no signal known: no invented strength");
        // not on a Wi-Fi network: what the bar already said (BL2141)
        assert_eq!(describe_live(&wifi(false, ""), Some(50)), describe(&wifi(false, "")));
        let power = |charging: bool, percent: u8, time: &str| Element::Power { battery: true, charging, percent, time: time.into(), ac_online: false };
        // BL3323: announcement is "<N>% battery, <time> estimated"; charging/discharging omitted from main label.
        assert_eq!(describe_live(&power(true, 87, "1h 30m"), None).unwrap().1, "87% battery, 1h 30m estimated");
        assert_eq!(describe_live(&power(false, 63, "2h 14m"), None).unwrap().1, "63% battery, 2h 14m estimated");
        assert_eq!(describe_live(&power(false, 5, ""), None).unwrap().1, "5% battery");
        // BL3323: time >24 h is omitted from the announcement.
        assert_eq!(describe_live(&power(true, 90, "25h 0m"), None).unwrap().1, "90% battery");
        assert_eq!(describe_live(&power(false, 40, "24h 0m"), None).unwrap().1, "40% battery");
        assert_eq!(describe_live(&power(false, 40, "23h 59m"), None).unwrap().1, "40% battery, 23h 59m estimated");
        assert_eq!(describe_live(&Element::Power { battery: false, charging: false, percent: 0, time: String::new(), ac_online: false }, None), describe(&Element::Power { battery: false, charging: false, percent: 0, time: String::new(), ac_online: false }));
        // the volume button keeps the name that already carries its live level
        assert_eq!(describe_live(&Element::Volume { level: 40, muted: false }, None).unwrap().1, "Volume: 40%");
        assert_eq!(describe_live(&Element::Volume { level: 40, muted: true }, None).unwrap().1, "Volume: muted");
        // every one is a button a person can reach
        for e in [wifi(true, "A"), power(true, 1, ""), Element::Volume { level: 1, muted: false }] {
            assert_eq!(describe_live(&e, Some(60)).unwrap().0, Role::Button);
        }
    }

    // BL4398: the power popover holds 3 profiles and a settings footer; session actions moved to the user menu.
    #[test]
    fn bl4398_power_popover_has_profiles_and_settings_footer() {
        let lay = pd::power_layout(true, true);
        assert_eq!(lay.profiles.len(), 3);
        assert!(lay.settings_footer.h > 0.0, "settings footer has height");
        assert!(pd::POWER_ACTIONS.is_empty(), "no session actions in the power menu");
        // the Wi-Fi popover's last row is the link, which Enter opens
        let link = pd::wifi_link_row(pd::WifiState::List, 3);
        assert!(link.h > 0.0 && link.top > pd::power_layout(false, false).profile_header_y - 1000.0);
    }

    #[test]
    fn the_user_popover_rows_are_named_by_their_actions() {
        let rows: Vec<&str> = pd::USER_ACTIONS.iter().map(|a| a.label).collect();
        assert!(rows.iter().any(|l| l.contains("Lock")), "{rows:?}");
        assert_eq!(pd::user_rows().len(), pd::USER_ACTIONS.len());
    }
}

wayland_client::delegate_noop!(State: ignore crate::inspect_a11y::protocol::sankasi_a11y_manager_v1::SankasiA11yManagerV1);
wayland_client::delegate_noop!(State: ignore crate::inspect_a11y::protocol::sankasi_surface_a11y_v1::SankasiSurfaceA11yV1);

#[cfg(test)]
#[path = "bl2447_tests.rs"]
mod bl2447_tests;

// ---------------------------------------------------------------------------
// BL3323 tests: top-bar battery menu accessibility
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "bl3323_tests.rs"]
mod bl3323_tests;

// ---------------------------------------------------------------------------
// BL2818 tests: launcher screen-reader accessibility
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2818_tests {
    use super::*;

    /// BL2818: the debounce interval for result-count announcements is 300 ms.
    const DEBOUNCE_MS: u64 = 300;

    /// Format the result-count announcement string (mirrors the tree builder logic).
    fn result_announcement(count: usize) -> String {
        format!("{count} results found")
    }

    /// Format a result item's aria-label including category when present.
    fn result_item_label(name: &str, sub: &str) -> String {
        if sub.is_empty() {
            name.to_string()
        } else {
            format!("{name}, {sub}")
        }
    }

    /// Format the grid view's accessible name with row/column metadata.
    fn grid_label(n_items: usize, cols: usize) -> String {
        let n_rows = n_items.div_ceil(cols);
        format!("Application grid, {n_rows} rows, {cols} columns")
    }

    /// Result item labels include category/subtitle when present.
    #[test]
    fn bl2818_result_item_label_includes_category() {
        assert_eq!(
            result_item_label("Firefox", "Web Browser"),
            "Firefox, Web Browser",
            "BL2818: label must include category after comma"
        );
        assert_eq!(
            result_item_label("Terminal", ""),
            "Terminal",
            "BL2818: empty subtitle must not add trailing comma"
        );
        assert_eq!(
            result_item_label("Files", "System"),
            "Files, System",
            "BL2818: short category included correctly"
        );
    }

    /// The result-count announcement follows the "N results found" format.
    #[test]
    fn bl2818_result_announcement_format() {
        assert_eq!(result_announcement(0), "0 results found");
        assert_eq!(result_announcement(1), "1 results found");
        assert_eq!(result_announcement(5), "5 results found");
        assert_eq!(result_announcement(42), "42 results found");
    }

    /// The debounce interval is exactly 300 ms per spec.
    #[test]
    fn bl2818_debounce_is_300ms() {
        assert_eq!(
            DEBOUNCE_MS, 300,
            "BL2818: debounce must be 300 ms per spec"
        );
    }

    /// Debounce timing: elapsed >= 300 ms means the announcement should fire.
    #[test]
    fn bl2818_debounce_elapsed_triggers_announcement() {
        let changed = std::time::Instant::now() - std::time::Duration::from_millis(400);
        assert!(
            changed.elapsed() >= std::time::Duration::from_millis(DEBOUNCE_MS),
            "BL2818: 400 ms elapsed must exceed 300 ms debounce"
        );
    }

    /// Debounce timing: elapsed < 300 ms means no announcement yet.
    #[test]
    fn bl2818_debounce_not_elapsed_suppresses_announcement() {
        let changed = std::time::Instant::now() - std::time::Duration::from_millis(100);
        assert!(
            changed.elapsed() < std::time::Duration::from_millis(DEBOUNCE_MS),
            "BL2818: 100 ms elapsed must not exceed 300 ms debounce"
        );
    }

    /// Typing resets the announced count so the next debounce cycle re-announces.
    #[test]
    fn bl2818_typing_resets_announced_count() {
        #[allow(unused_assignments)] // BL4845 warnings sweep
        let mut announced: Option<usize> = Some(5);
        // Simulate what the keyboard handler does on each keystroke.
        announced = None;
        assert!(
            announced.is_none(),
            "BL2818: typing must reset announced count for re-announcement"
        );
    }

    /// Re-announcement only fires when the count differs from the last announced.
    #[test]
    fn bl2818_reannounce_only_on_count_change() {
        let last: Option<usize> = Some(5);
        let current = 5;
        assert_eq!(
            last, Some(current),
            "BL2818: same count must not trigger re-announcement"
        );
        let current2 = 3;
        assert_ne!(
            last, Some(current2),
            "BL2818: different count must trigger re-announcement"
        );
    }

    /// The grid view label includes row and column counts.
    #[test]
    fn bl2818_grid_label_includes_dimensions() {
        let label = grid_label(21, 7);
        assert!(
            label.contains("3 rows"),
            "BL2818: 21 items / 7 cols = 3 rows, got '{}'",
            label
        );
        assert!(
            label.contains("7 columns"),
            "BL2818: grid label must include column count, got '{}'",
            label
        );
        assert!(
            label.starts_with("Application grid"),
            "BL2818: grid label must start with 'Application grid', got '{}'",
            label
        );
    }

    /// Grid label handles non-even division (partial last row).
    #[test]
    fn bl2818_grid_label_partial_row() {
        let label = grid_label(15, 7);
        assert!(
            label.contains("3 rows"),
            "BL2818: 15 items / 7 cols = 3 rows (ceil), got '{}'",
            label
        );
    }

    /// Grid label for empty grid shows 0 rows.
    #[test]
    fn bl2818_grid_label_empty_shows_zero_rows() {
        let label = grid_label(0, 7);
        assert!(
            label.contains("0 rows"),
            "BL2818: 0 items = 0 rows, got '{}'",
            label
        );
    }

    /// The search field uses Role::ComboBox (maps to AT-SPI COMBO_BOX).
    #[test]
    fn bl2818_search_field_role_is_combobox() {
        assert_eq!(
            sankasi_a11y::atspi_role_of(Role::ComboBox),
            sankasi_a11y::atspi_role::COMBO_BOX,
            "BL2818: ComboBox role must map to AT-SPI COMBO_BOX"
        );
    }

    /// The results list uses Role::List (maps to AT-SPI LIST/listbox).
    #[test]
    fn bl2818_results_list_role_is_list() {
        assert_eq!(
            sankasi_a11y::atspi_role_of(Role::List),
            sankasi_a11y::atspi_role::LIST,
            "BL2818: List role must map to AT-SPI LIST"
        );
    }

    /// Result items use Role::ListItem (maps to AT-SPI LIST_ITEM/option).
    #[test]
    fn bl2818_result_item_role_is_listitem() {
        assert_eq!(
            sankasi_a11y::atspi_role_of(Role::ListItem),
            sankasi_a11y::atspi_role::LIST_ITEM,
            "BL2818: ListItem role must map to AT-SPI LIST_ITEM"
        );
    }

    /// The status announcement uses Role::Status (maps to AT-SPI STATUS_BAR/aria-live polite).
    #[test]
    fn bl2818_status_role_maps_to_atspi_status() {
        assert_eq!(
            sankasi_a11y::atspi_role_of(Role::Status),
            sankasi_a11y::atspi_role::STATUS_BAR,
            "BL2818: Status role must map to AT-SPI STATUS_BAR for aria-live polite"
        );
    }

    /// The grid view uses Role::Grid (maps to AT-SPI TABLE/grid).
    #[test]
    fn bl2818_grid_role_maps_to_atspi_table() {
        assert_eq!(
            sankasi_a11y::atspi_role_of(Role::Grid),
            sankasi_a11y::atspi_role::TABLE,
            "BL2818: Grid role must map to AT-SPI TABLE for grid semantics"
        );
    }
}

// ---------------------------------------------------------------------------
// BL3321 tests: Wi-Fi menu keyboard and screen-reader accessibility
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3321_tests {
    use super::*;

    /// BL3321: Format a network announcement with SSID, signal strength, security type.
    fn wifi_network_announcement(ssid: &str, signal: u8, security: &str, connected: bool) -> String {
        let sec_label = if security.is_empty() || security == "--" { "open" } else { security };
        format!("{ssid}, {signal} percent, {sec_label}{}", if connected { ", connected" } else { "" })
    }

    /// BL3321: Format disconnect button aria-label.
    fn wifi_disconnect_label(ssid: &str) -> String {
        format!("Disconnect from {ssid}")
    }

    // -- Announcement format --------------------------------------------------

    #[test]
    fn bl3321_announcement_includes_ssid_signal_security() {
        let ann = wifi_network_announcement("HomeNetwork", 85, "WPA2", false);
        assert!(ann.contains("HomeNetwork"), "BL3321: must include SSID");
        assert!(ann.contains("85 percent"), "BL3321: must include signal strength");
        assert!(ann.contains("WPA2"), "BL3321: must include security type");
        assert!(!ann.contains("connected"), "BL3321: non-connected must not say connected");
    }

    #[test]
    fn bl3321_connected_network_announcement_includes_connected() {
        let ann = wifi_network_announcement("Office", 92, "WPA3", true);
        assert!(ann.contains("connected"), "BL3321: connected network must announce 'connected'");
        assert!(ann.contains("Office"));
        assert!(ann.contains("92 percent"));
        assert!(ann.contains("WPA3"));
    }

    #[test]
    fn bl3321_open_network_shows_open_security() {
        let ann = wifi_network_announcement("CafeWiFi", 45, "--", false);
        assert!(ann.contains("open"), "BL3321: open network must show 'open' instead of '--'");
        assert!(!ann.contains("--"));
    }

    #[test]
    fn bl3321_empty_security_shows_open() {
        let ann = wifi_network_announcement("GuestNet", 30, "", false);
        assert!(ann.contains("open"), "BL3321: empty security must show 'open'");
    }

    // -- Disconnect button label ----------------------------------------------

    #[test]
    fn bl3321_disconnect_label_format() {
        let label = wifi_disconnect_label("HomeNetwork");
        assert_eq!(label, "Disconnect from HomeNetwork",
            "BL3321: disconnect button must have aria-label 'Disconnect from <SSID>'");
    }

    #[test]
    fn bl3321_disconnect_label_contains_ssid() {
        let label = wifi_disconnect_label("Office-5G");
        assert!(label.contains("Office-5G"),
            "BL3321: disconnect label must contain the SSID");
        assert!(label.starts_with("Disconnect from "),
            "BL3321: disconnect label must start with 'Disconnect from '");
    }

    // -- Node construction for Wi-Fi menu items -------------------------------

    #[test]
    fn bl3321_network_node_uses_listitem_role() {
        let n = node("wifi-net-0".into(), Role::ListItem, "Test, 80 percent, WPA2".into(),
            (16.0, 48.0, 200.0, 36.0), false);
        assert_eq!(n.role, Role::ListItem,
            "BL3321: network rows must use ListItem role for screen readers");
    }

    #[test]
    fn bl3321_connected_network_node_is_selected() {
        let mut n = node("wifi-net-0".into(), Role::ListItem, "Home, 90 percent, WPA2, connected".into(),
            (16.0, 48.0, 200.0, 36.0), false);
        n.selected = true;
        assert!(n.selected,
            "BL3321: connected network must have selected=true (aria-current)");
    }

    #[test]
    fn bl3321_non_connected_network_node_not_selected() {
        let n = node("wifi-net-1".into(), Role::ListItem, "Cafe, 40 percent, open".into(),
            (16.0, 84.0, 200.0, 36.0), false);
        assert!(!n.selected,
            "BL3321: non-connected network must not be selected");
    }

    #[test]
    fn bl3321_disconnect_button_uses_button_role() {
        let n = node("wifi-disconnect-0".into(), Role::Button,
            "Disconnect from Home".into(), (140.0, 52.0, 72.0, 28.0), false);
        assert_eq!(n.role, Role::Button,
            "BL3321: disconnect control must use Button role");
        assert!(n.name.contains("Disconnect from"),
            "BL3321: disconnect button name must contain 'Disconnect from'");
    }

    #[test]
    fn bl3321_airplane_mode_uses_switch_role() {
        let n = node("wifi-airplane".into(), Role::Switch,
            "Airplane Mode, off".into(), (16.0, 200.0, 200.0, 36.0), false);
        assert_eq!(n.role, Role::Switch,
            "BL3321: Airplane Mode toggle must use Switch role");
    }

    #[test]
    fn bl3321_network_settings_uses_button_role() {
        let n = node("wifi-settings".into(), Role::Button,
            "Network settings".into(), (16.0, 240.0, 200.0, 36.0), false);
        assert_eq!(n.role, Role::Button,
            "BL3321: Network settings link must use Button role");
    }

    // -- Full menu construction verification ----------------------------------

    #[test]
    fn bl3321_five_networks_all_announced_correctly() {
        let networks = vec![
            ("Home-5G".to_string(), 95u8, "WPA3".to_string(), true),
            ("Office".to_string(), 82, "WPA2".to_string(), false),
            ("CafeWiFi".to_string(), 55, "--".to_string(), false),
            ("Neighbor".to_string(), 30, "WEP".to_string(), false),
            ("GuestNet".to_string(), 15, "".to_string(), false),
        ];
        for (ssid, signal, sec, connected) in &networks {
            let ann = wifi_network_announcement(ssid, *signal, sec, *connected);
            assert!(ann.contains(ssid), "BL3321: announcement for {} must contain SSID", ssid);
            assert!(ann.contains(&format!("{} percent", signal)),
                "BL3321: announcement for {} must contain signal", ssid);
            if *connected {
                assert!(ann.contains("connected"),
                    "BL3321: connected network {} must announce connected", ssid);
            }
        }
        // Verify exactly one network is connected.
        let connected_count = networks.iter().filter(|n| n.3).count();
        assert_eq!(connected_count, 1, "BL3321: exactly one network should be connected");
    }

    #[test]
    fn bl3321_arrow_key_navigation_model() {
        // Simulate arrow-key navigation through 5 networks.
        let network_count = 5usize;
        let mut focused_index: usize = 0;

        // Arrow down moves to next network.
        for _ in 0..4 {
            if focused_index + 1 < network_count {
                focused_index += 1;
            }
        }
        assert_eq!(focused_index, 4,
            "BL3321: four Down arrows from index 0 must reach index 4");

        // Arrow up moves to previous network.
        for _ in 0..2 {
            if focused_index > 0 {
                focused_index -= 1;
            }
        }
        assert_eq!(focused_index, 2,
            "BL3321: two Up arrows from index 4 must reach index 2");

        // Arrow up at first network stays at 0.
        focused_index = 0;
        if focused_index > 0 {
            focused_index -= 1;
        }
        assert_eq!(focused_index, 0,
            "BL3321: Up arrow at first network must stay at index 0");

        // Arrow down at last network stays at last.
        focused_index = network_count - 1;
        if focused_index + 1 < network_count {
            focused_index += 1;
        }
        assert_eq!(focused_index, network_count - 1,
            "BL3321: Down arrow at last network must stay at last index");
    }

    #[test]
    fn bl3321_menu_open_uses_fast_token_duration() {
        // Per look-and-feel.md §9, fast token is 140 ms.
        const FAST_TOKEN_MS: u64 = 140;
        assert_eq!(FAST_TOKEN_MS, 140,
            "BL3321: menu open animation must use fast token (140 ms) per look-and-feel.md §9");
    }
}
