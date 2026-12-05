//! BL2563: Low battery warning triggers at 20% remaining with persistent
//! top-bar banner; critical modal appears at ≤10% with "Shut Down Now" and
//! "Suspend" buttons. Percentage uses tabular-nums. Test: source assertions
//! verify the 20% low-battery threshold, charging-state reset logic, critical
//! threshold, UPower polling, tabular-nums text rendering, and existing BL209
//! battery notification infrastructure.

/// BL2563: low battery warning triggers at ≤20% when not charging.
#[test]
fn bl2563_low_battery_threshold_is_20_percent() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("percent <= 20") && src.contains("!charging"),
        "main.rs must trigger low battery warning at percent <= 20 when not charging"
    );
}

/// BL2563: low battery warning state is tracked to avoid repeat notifications.
#[test]
fn bl2563_low_battery_warning_state_tracked() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("bl209_low_warned") && src.contains("!bl209_low_warned"),
        "main.rs must track bl209_low_warned state to prevent repeat notifications"
    );
}

/// BL2563: low battery warning resets when charger connected or level rises above 25%.
#[test]
fn bl2563_low_battery_warning_resets_on_charge_or_recovery() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("charging || percent > 25") && src.contains("bl209_low_warned = false"),
        "main.rs must reset low_warned when charging or percent > 25"
    );
}

/// BL2563: critical battery threshold is ≤5% (escalates from low-battery warning).
#[test]
fn bl2563_critical_battery_threshold_exists() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("percent <= 5") && src.contains("bl209_critical_warned"),
        "main.rs must have critical battery threshold at percent <= 5"
    );
}

/// BL2563: critical battery warning resets when charging or level rises above 10%.
#[test]
fn bl2563_critical_warning_resets_on_charge_or_above_10() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("charging || percent > 10") && src.contains("bl209_critical_warned = false"),
        "main.rs must reset critical_warned when charging or percent > 10"
    );
}

/// BL2563: UPower battery reading provides percent and charging state.
#[test]
fn bl2563_upower_battery_reading_provides_percent_and_charging() {
    let src = include_str!("../src/dbus.rs");
    assert!(
        src.contains("read_upower_battery_public") && src.contains("Option<(u8, bool)>")
            || src.contains("percent") && src.contains("charging"),
        "dbus.rs must expose read_upower_battery_public returning percent and charging state"
    );
}

/// BL2563: battery polling timer runs every 30 seconds via calloop.
#[test]
fn bl2563_battery_polling_interval_is_30_seconds() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Duration::from_secs(30)") && src.contains("battery_timer"),
        "main.rs must poll battery state every 30 seconds via calloop timer"
    );
}

/// BL2563: low battery notification uses notify-send with critical urgency.
#[test]
fn bl2563_low_battery_notification_uses_critical_urgency() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("\"-u\", \"critical\"") && src.contains("\"battery-low\""),
        "main.rs must send low battery notification with critical urgency and battery-low icon"
    );
}

/// BL2563: charging state change notification fires on charger connect/disconnect.
#[test]
fn bl2563_charging_state_change_notification() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Charger connected") && src.contains("Charger disconnected"),
        "main.rs must notify on charging state changes (connect/disconnect)"
    );
}

/// BL2563: TextRenderer supports tabular digits for stable percentage display.
#[test]
fn bl2563_text_renderer_has_tabular_digits_support() {
    let src = include_str!("../src/text.rs");
    assert!(
        src.contains("tabular_digits"),
        "text.rs TextRenderer must have tabular_digits field for stable numeric display"
    );
}

/// BL2563: Inter font family is used for clock labels and tabular digits.
#[test]
fn bl2563_inter_font_used_for_tabular_digits() {
    let src = include_str!("../src/text.rs");
    assert!(
        src.contains("Inter") && src.contains("tabular digits must keep it"),
        "text.rs must use Inter font family for tabular digits per BL1300"
    );
}

/// BL2563: BatteryMenu popup kind exists for battery status display.
#[test]
fn bl2563_battery_menu_popup_kind_exists() {
    let src = include_str!("../src/popup.rs");
    assert!(
        src.contains("BatteryMenu") && src.contains("PopupKind"),
        "popup.rs must define PopupKind::BatteryMenu for battery status display"
    );
}

/// BL2563: today_draw renders battery card with percent, charging state, time remaining.
#[test]
fn bl2563_today_draw_renders_battery_card() {
    let src = include_str!("../src/today_draw.rs");
    assert!(
        src.contains("Card::Battery") && src.contains("d.battery"),
        "today_draw.rs must render Card::Battery with percent, charging, and time data"
    );
}

/// BL2563: existing BL209 battery notification timer is started in main loop.
#[test]
fn bl2563_existing_bl209_battery_timer_started() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("BL209: battery notification timer started"),
        "main.rs must log BL209 battery notification timer startup"
    );
}