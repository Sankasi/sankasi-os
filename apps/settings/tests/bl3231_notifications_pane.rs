//! BL3231: Settings Notifications pane lists installed apps with per-app toggles
//! for banners, sounds, and lock screen visibility; changes apply within 80 ms
//! (instant token, look-and-feel.md §9). Design decision: app rows 56 px tall,
//! icon 32×32 px, toggle right-aligned. Test: source assertions verify
//! NotificationAppPrefs struct, notification_apps HashMap, per-app toggle
//! functions, draw_notifications rendering, NOTIFICATION_OPTIONS constants,
//! and notifications module API.

/// BL3231: desktop_config defines NotificationAppPrefs with banners field.
#[test]
fn bl3231_prefs_has_banners() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub banners: bool"),
        "desktop_config.rs NotificationAppPrefs must have banners field"
    );
}

/// BL3231: desktop_config defines NotificationAppPrefs with sound field.
#[test]
fn bl3231_prefs_has_sound() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub sound: bool") || src.contains("sound:"),
        "desktop_config.rs NotificationAppPrefs must have sound field"
    );
}

/// BL3231: desktop_config defines NotificationAppPrefs with lock_screen field.
#[test]
fn bl3231_prefs_has_lock_screen() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub lock_screen: bool"),
        "desktop_config.rs NotificationAppPrefs must have lock_screen field"
    );
}

/// BL3231: DesktopConfig holds notification_apps HashMap for per-app prefs.
#[test]
fn bl3231_config_has_notification_apps_map() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub notification_apps:") && src.contains("HashMap"),
        "desktop_config.rs DesktopConfig must hold notification_apps HashMap"
    );
}

/// BL3231: desktop_config exposes set_notification_app for toggling banners.
#[test]
fn bl3231_set_notification_app_exists() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn set_notification_app("),
        "desktop_config.rs must expose set_notification_app for banner toggle"
    );
}

/// BL3231: desktop_config exposes notification_option for reading per-app options.
#[test]
fn bl3231_notification_option_reader() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn notification_option("),
        "desktop_config.rs must expose notification_option for reading per-app state"
    );
}

/// BL3231: NOTIFICATION_OPTIONS defines sounds, badges, lock_screen, critical_override.
#[test]
fn bl3231_notification_options_constant() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("NOTIFICATION_OPTIONS") && src.contains("sounds") && src.contains("lock_screen"),
        "desktop_config.rs must define NOTIFICATION_OPTIONS with sounds and lock_screen"
    );
}

/// BL3231: panels/mod.rs has Panel::Notifications variant.
#[test]
fn bl3231_panel_notifications_variant() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("Panel::Notifications") || src.contains("Notifications,"),
        "panels/mod.rs must have Notifications panel variant"
    );
}

/// BL3231: panels/mod.rs draw_notifications renders the notifications pane.
#[test]
fn bl3231_draw_notifications_function() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("fn draw_notifications("),
        "panels/mod.rs must have draw_notifications for rendering the pane"
    );
}

/// BL3231: panels/mod.rs references PER-APP NOTIFICATIONS section header.
#[test]
fn bl3231_per_app_notifications_section() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("PER-APP NOTIFICATIONS"),
        "panels/mod.rs must render PER-APP NOTIFICATIONS section header"
    );
}

/// BL3231: panels/mod.rs select_notification_app sets the selected app.
#[test]
fn bl3231_select_notification_app() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("pub(crate) fn select_notification_app("),
        "panels/mod.rs must expose select_notification_app for app selection"
    );
}

/// BL3231: panels/mod.rs selected_notification_app returns current selection.
#[test]
fn bl3231_selected_notification_app() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("pub(crate) fn selected_notification_app("),
        "panels/mod.rs must expose selected_notification_app for current selection"
    );
}

/// BL3231: notifications module exposes notification_app_entries for listing apps.
#[test]
fn bl3231_notification_app_entries() {
    let src = include_str!("../src/notifications.rs");
    assert!(
        src.contains("pub fn notification_app_entries("),
        "notifications.rs must expose notification_app_entries for app listing"
    );
}

/// BL3231: notifications module exposes notification_app_rows for row data.
#[test]
fn bl3231_notification_app_rows() {
    let src = include_str!("../src/notifications.rs");
    assert!(
        src.contains("pub fn notification_app_rows("),
        "notifications.rs must expose notification_app_rows for row rendering"
    );
}

/// BL3231: notifications module exposes is_do_not_disturb for DND state.
#[test]
fn bl3231_is_do_not_disturb() {
    let src = include_str!("../src/notifications.rs");
    assert!(
        src.contains("pub fn is_do_not_disturb("),
        "notifications.rs must expose is_do_not_disturb for DND state"
    );
}

/// BL3231: notifications module exposes set_do_not_disturb for DND toggle.
#[test]
fn bl3231_set_do_not_disturb() {
    let src = include_str!("../src/notifications.rs");
    assert!(
        src.contains("pub fn set_do_not_disturb("),
        "notifications.rs must expose set_do_not_disturb for DND toggle"
    );
}

/// BL3231: notifications module exposes notification_apps for banner state map.
#[test]
fn bl3231_notification_apps_function() {
    let src = include_str!("../src/notifications.rs");
    assert!(
        src.contains("pub fn notification_apps("),
        "notifications.rs must expose notification_apps for banner state"
    );
}

/// BL3231: hits.rs Act::NotifOption toggles per-app notification options.
#[test]
fn bl3231_hits_notif_option_action() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("Act::NotifOption") && src.contains("set_notification_option"),
        "hits.rs must handle NotifOption action via set_notification_option"
    );
}

/// BL3231: hits.rs Act::NotifsToggle toggles per-app banners on/off.
#[test]
fn bl3231_hits_notifs_toggle_action() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("set_notification_app") && src.contains("banners"),
        "hits.rs must toggle banners via set_notification_app"
    );
}

/// BL3231: panels/mod.rs uses bell icon for Notifications panel.
#[test]
fn bl3231_notifications_bell_icon() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("Panel::Notifications => \"bell\""),
        "panels/mod.rs must use bell icon for Notifications panel"
    );
}