//! BL2221: the lock screen as a screen reader reads it. The lock frame is drawn by the compositor itself (no client surface), so
//! this is its accessibility tree: the locked user, the password field as a protected input (how many characters, never which),
//! the Unlock button, and what is announced: the line under the field (an assertive alert, e.g. "Incorrect password") and Caps Lock
//! (a polite status). The tree is part of the inspection report (`session_lock.a11y`) and is built from the same state the frame is.
use crate::state::CompositorState;
use sankasi_toolkit::login_mac::BottomAction;
use serde_json::{json, Value};

/// What the card says it is for: the locked user's name, or "Locked" when none is known (as the frame draws it).
pub fn locked_for(state: &CompositorState) -> String {
    if state.active_user.is_empty() { "Locked".to_string() } else { state.active_user.clone() }
}

/// The lock screen's accessibility tree: window -> card group (named by the locked user) -> password field, Unlock, and the
/// announcements that are currently true. Nothing typed is in it, only how many characters there are.
pub fn tree(state: &CompositorState) -> Value {
    let typed = state.lock_prompt.dots();
    let mut card = vec![
        json!({
            "role": "textbox", "name": "Password", "protected": true, "focused": !state.lock_prompt.switch_focus && state.lock_prompt.power_focus.is_none(),
            "description": if typed == 1 { "1 character typed".to_string() } else { format!("{typed} characters typed") },
        }),
        json!({"role": "button", "name": "Unlock", "enabled": typed > 0}),
    ];
    // BL2221 (docs/design/lock-switch-user.md): Switch User is the last control of the card, after the field and Unlock
    if super::lock_switch::visible(state) {
        let n = state.lock_prompt.user_count;
        let mut b = json!({"role": "button", "name": "Switch User", "enabled": true, "focused": state.lock_prompt.switch_focus});
        if n > 1 {
            b["description"] = json!(format!("{n} users available"));
        }
        card.push(b);
    }
    // BL10025: the rest of the bottom row
    for a in [BottomAction::Sleep, BottomAction::Restart, BottomAction::ShutDown] {
        card.push(json!({"role": "button", "name": a.label(), "enabled": true, "focused": state.lock_prompt.power_focus == Some(a)}));
    }
    if let Some(q) = state.lock_prompt.power_question() {
        card.push(json!({"role": "alert", "live": "assertive", "name": q}));
    }
    if !state.lock_prompt.message.is_empty() {
        card.push(json!({"role": "alert", "live": "assertive", "name": state.lock_prompt.message}));
    }
    if state.lock_prompt.caps_lock {
        card.push(json!({"role": "status", "live": "polite", "name": "Caps Lock is on"}));
    }
    // BL3335: clock heading (time + date) announced by screen reader.
    let clock_time = super::lock_screen::format_clock();
    let clock_date = super::lock_screen::format_date();
    let mut children: Vec<Value> = vec![json!({
        "role": "heading", "level": 1, "name": format!("{}, {}", clock_time, clock_date),
    })];

    // BL3076: the user picker (docs/design/user-picker.md): a list of the people, the Guest session and Other user, the focused one marked
    if state.lock_prompt.picker.is_open() {
        let sel = state.lock_prompt.picker.selected();
        let tiles: Vec<Value> = state
            .lock_prompt
            .picker
            .users()
            .iter()
            .enumerate()
            .map(|(i, u)| json!({"role": "button", "name": if u.signed_in { format!("{}, signed in", u.display) } else { u.display.clone() }, "focused": i == sel}))
            .collect();
        children.push(json!({"role": "list", "name": "Switch user", "children": tiles}));
    }

    // BL3335: notification cards as alert list items when enabled.
    if state.show_notifications_on_lock_screen && !state.lock_notifications.is_empty() {
        let notifs: Vec<Value> = state.lock_notifications.iter()
            .map(|n| json!({"role": "alert", "name": n}))
            .collect();
        children.push(json!({"role": "list", "name": "Notifications", "children": notifs}));
    }

    // BL3335: media controls group with track info and button states.
    if !state.mpris_title.is_empty() {
        let playing = state.mpris_playback_status == "Playing";
        let play_label = if playing { "Pause" } else { "Play" };
        let track = if state.mpris_artist.is_empty() {
            state.mpris_title.clone()
        } else {
            format!("{}, {}", state.mpris_title, state.mpris_artist)
        };
        children.push(json!({
            "role": "group", "name": "Media controls",
            "children": [
                {"role": "static", "name": format!("Now playing: {}", track)},
                {"role": "push_button", "name": "Previous"},
                {"role": "push_button", "name": play_label, "pressed": playing},
                {"role": "push_button", "name": "Next"},
            ],
        }));
    }

    // BL3335: battery indicator announces percentage and charging state.
    if let Some(bat) = &state.lock_battery {
        if bat.present {
            let status = if bat.charging {
                format!("Battery {}%, charging", bat.percent)
            } else if bat.on_ac {
                format!("Battery {}%, on AC power", bat.percent)
            } else {
                format!("Battery {}%", bat.percent)
            };
            children.push(json!({"role": "status_bar", "name": status}));
        }
    }

    // Existing login card group.
    children.push(json!({"role": "group", "name": format!("Locked: {}", locked_for(state)), "children": card}));

    json!({
        "role": "window", "name": "Lock screen",
        "children": children,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::OutputConfig;

    fn find<'a>(v: &'a Value, role: &str, name: &str) -> Option<&'a Value> {
        if v["role"] == role && v["name"] == name {
            return Some(v);
        }
        v["children"].as_array()?.iter().find_map(|c| find(c, role, name))
    }

    fn locked_state() -> CompositorState {
        let mut state = CompositorState::new(OutputConfig { name: "BL2221".into(), physical_size: (1280, 720), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
        state.active_user = "robin".into();
        crate::session::idle_lock::lock_now(&mut state);
        state
    }

    /// BL2221: the card names the locked user, the password field is a protected input that reports a count and never a character,
    /// Unlock is a button, and no node anywhere carries what was typed.
    #[test]
    fn bl2221_the_tree_names_the_user_the_protected_field_and_unlock_without_any_password_character() {
        let mut state = locked_state();
        let t = tree(&state);
        assert_eq!(t["role"], "window");
        assert!(find(&t, "group", "Locked: robin").is_some(), "the card names the locked user: {t}");
        let pw = find(&t, "textbox", "Password").expect("password field");
        assert_eq!(pw["protected"], true, "a protected input");
        assert_eq!(pw["description"], "0 characters typed");
        assert_eq!(find(&t, "button", "Unlock").unwrap()["enabled"], false, "nothing typed yet");
        for c in "hunter2!".chars() {
            state.lock_prompt.type_char(c);
        }
        let t = tree(&state);
        let pw = find(&t, "textbox", "Password").unwrap();
        assert_eq!(pw["description"], "8 characters typed");
        assert!(pw.get("value").is_none() && pw.get("text").is_none());
        assert_eq!(find(&t, "button", "Unlock").unwrap()["enabled"], true);
        let text = t.to_string();
        assert!(!text.contains("hunter"), "{text}");
        for ch in "hunter2!".chars().filter(|c| !c.is_ascii_alphabetic()) {
            // "2" and "!" appear nowhere as a node text, name or value (the only digit is the count, in a sentence)
            let quoted = format!("\"{ch}\"");
            assert!(!text.contains(&quoted), "{ch:?} is a node text: {text}");
        }
        state.lock_prompt.type_char('\u{e9}');
        assert_eq!(find(&tree(&state), "textbox", "Password").unwrap()["description"], "9 characters typed");
    }

    /// BL2221: the wrong-password line is an assertive alert that appears with the message and goes with it, and Caps Lock is a polite
    /// status that follows the key.
    #[test]
    fn bl2221_wrong_password_and_caps_lock_are_announced_and_cleared() {
        let mut state = locked_state();
        let t = tree(&state);
        assert!(t.to_string().find("alert").is_none() && t.to_string().find("Caps Lock").is_none(), "nothing is announced at rest: {t}");
        state.lock_prompt.set_message("Incorrect password");
        state.lock_prompt.caps_lock = true;
        let t = tree(&state);
        let alert = find(&t, "alert", "Incorrect password").expect("the wrong password is announced");
        assert_eq!(alert["live"], "assertive");
        let caps = find(&t, "status", "Caps Lock is on").expect("Caps Lock is announced");
        assert_eq!(caps["live"], "polite");
        state.lock_prompt.set_message("");
        state.lock_prompt.caps_lock = false;
        let t = tree(&state);
        assert!(find(&t, "alert", "Incorrect password").is_none() && find(&t, "status", "Caps Lock is on").is_none());
    }

    // ---- BL3335: lock screen accessibility semantic roles ----

    fn locked_state_with_extras() -> CompositorState {
        let mut s = locked_state();
        s.show_notifications_on_lock_screen = true;
        s.lock_battery = Some(crate::session::battery_notify::BatteryInfo {
            present: true, percent: 42, charging: false, on_ac: false,
        });
        s
    }

    #[test]
    fn bl3335_clock_heading_present_when_locked() {
        let s = locked_state();
        let t = tree(&s);
        let clock = find(&t, "heading", "").or_else(|| {
            t["children"].as_array()?.iter().find(|c| c["role"] == "heading")
        }).expect("BL3335: clock heading must be present");
        assert_eq!(clock["level"], 1, "BL3335: clock must be level 1 heading");
        let name = clock["name"].as_str().unwrap_or("");
        assert!(!name.is_empty(), "BL3335: clock name must contain time and date");
    }

    #[test]
    fn bl3335_notification_cards_as_alert_list() {
        let mut s = locked_state_with_extras();
        s.lock_notifications = vec![
            "Message from Alice".to_string(),
            "Calendar: Meeting at 3pm".to_string(),
        ];
        let t = tree(&s);
        let notif_list = t["children"].as_array().unwrap().iter()
            .find(|c| c["role"] == "list" && c["name"] == "Notifications")
            .expect("BL3335: notification list must be present");
        let items = notif_list["children"].as_array().unwrap();
        assert_eq!(items.len(), 2, "BL3335: must expose both notifications");
        assert_eq!(items[0]["role"], "alert", "BL3335: notification must be alert role");
        assert_eq!(items[0]["name"], "Message from Alice");
    }

    #[test]
    fn bl3335_no_notifications_when_disabled() {
        let mut s = locked_state_with_extras();
        s.show_notifications_on_lock_screen = false;
        s.lock_notifications = vec!["Hidden".to_string()];
        let t = tree(&s);
        let has_notif_list = t["children"].as_array().unwrap().iter()
            .any(|c| c["role"] == "list" && c["name"] == "Notifications");
        assert!(!has_notif_list, "BL3335: no notification list when disabled");
    }

    #[test]
    fn bl3335_media_controls_with_track_and_buttons() {
        let mut s = locked_state_with_extras();
        s.mpris_title = "Blue in Green".into();
        s.mpris_artist = "Miles Davis".into();
        s.mpris_playback_status = "Playing".into();
        let t = tree(&s);
        let media = t["children"].as_array().unwrap().iter()
            .find(|c| c["role"] == "group" && c["name"] == "Media controls")
            .expect("BL3335: media group must be present");
        let items = media["children"].as_array().unwrap();
        assert_eq!(items.len(), 4, "BL3335: track + 3 buttons");
        assert!(items[0]["name"].as_str().unwrap().contains("Blue in Green"));
        assert!(items[0]["name"].as_str().unwrap().contains("Miles Davis"));
        assert_eq!(items[2]["name"], "Pause", "BL3335: playing shows Pause button");
        assert_eq!(items[2]["pressed"], true, "BL3335: Pause button pressed when playing");
    }

    #[test]
    fn bl3335_media_play_button_when_paused() {
        let mut s = locked_state_with_extras();
        s.mpris_title = "So What".into();
        s.mpris_playback_status = "Paused".into();
        let t = tree(&s);
        let media = t["children"].as_array().unwrap().iter()
            .find(|c| c["role"] == "group" && c["name"] == "Media controls").unwrap();
        let items = media["children"].as_array().unwrap();
        assert_eq!(items[2]["name"], "Play", "BL3335: paused shows Play button");
        assert_eq!(items[2]["pressed"], false);
    }

    #[test]
    fn bl3335_battery_percentage_announced() {
        let s = locked_state_with_extras();
        let t = tree(&s);
        let bat = t["children"].as_array().unwrap().iter()
            .find(|c| c["role"] == "status_bar")
            .expect("BL3335: battery status_bar must be present");
        assert!(bat["name"].as_str().unwrap().contains("42%"), "BL3335: must announce percentage");
    }

    #[test]
    fn bl3335_battery_charging_state() {
        let mut s = locked_state_with_extras();
        s.lock_battery = Some(crate::session::battery_notify::BatteryInfo {
            present: true, percent: 85, charging: true, on_ac: true,
        });
        let t = tree(&s);
        let bat = t["children"].as_array().unwrap().iter()
            .find(|c| c["role"] == "status_bar").unwrap();
        assert!(bat["name"].as_str().unwrap().contains("charging"), "BL3335: must announce charging");
    }

    #[test]
    fn bl3335_coordinator_scenario_full_lock_screen() {
        let mut s = locked_state_with_extras();
        s.lock_notifications = vec!["New email from Bob".to_string()];
        s.mpris_title = "Take Five".into();
        s.mpris_artist = "Dave Brubeck".into();
        s.mpris_playback_status = "Playing".into();
        s.lock_battery = Some(crate::session::battery_notify::BatteryInfo {
            present: true, percent: 73, charging: false, on_ac: false,
        });
        let t = tree(&s);
        assert_eq!(t["role"], "window", "BL3335: root must be window");
        assert_eq!(t["name"], "Lock screen");
        let children = t["children"].as_array().unwrap();
        // Clock + notifications + media + battery + login card = 5 children.
        assert_eq!(children.len(), 5, "BL3335: all five sections must be present");
        assert_eq!(children[0]["role"], "heading", "BL3335: first child is clock");
        assert_eq!(children[1]["role"], "list", "BL3335: second child is notifications");
        assert_eq!(children[2]["role"], "group", "BL3335: third child is media");
        assert_eq!(children[3]["role"], "status_bar", "BL3335: fourth child is battery");
        assert_eq!(children[4]["role"], "group", "BL3335: fifth child is login card");
    }
}
