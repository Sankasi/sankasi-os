//! BL3197: per-app theme override stored in dconf/gsettings with three-state cycle.

use crate::desktop_config as dc;

#[test]
fn bl3197_get_app_theme_override_defaults_to_system() {
    assert_eq!(dc::get_app_theme_override("firefox"), "system",
        "BL3197: unset override must default to system");
}

#[test]
fn bl3197_set_app_theme_override_persists_dark() {
    dc::set_app_theme_override("firefox", "dark").unwrap();
    assert_eq!(dc::get_app_theme_override("firefox"), "dark",
        "BL3197: set dark must persist via fake gsettings");
}

#[test]
fn bl3197_set_app_theme_override_persists_light() {
    dc::set_app_theme_override("thunderbird", "light").unwrap();
    assert_eq!(dc::get_app_theme_override("thunderbird"), "light",
        "BL3197: set light must persist via fake gsettings");
}

#[test]
fn bl3197_set_app_theme_override_rejects_invalid_value() {
    let result = dc::set_app_theme_override("firefox", "invalid");
    assert!(result.is_err(), "BL3197: invalid value must be rejected");
}

#[test]
fn bl3197_cycle_app_theme_override_goes_system_to_dark() {
    // Ensure clean state: default is system.
    let next = dc::cycle_app_theme_override("cycle-test-app").unwrap();
    assert_eq!(next, "dark", "BL3197: first cycle from system must go to dark");
}

#[test]
fn bl3197_cycle_app_theme_override_goes_dark_to_light() {
    dc::set_app_theme_override("cycle-test-2", "dark").unwrap();
    let next = dc::cycle_app_theme_override("cycle-test-2").unwrap();
    assert_eq!(next, "light", "BL3197: cycle from dark must go to light");
}

#[test]
fn bl3197_cycle_app_theme_override_goes_light_to_system() {
    dc::set_app_theme_override("cycle-test-3", "light").unwrap();
    let next = dc::cycle_app_theme_override("cycle-test-3").unwrap();
    assert_eq!(next, "system", "BL3197: cycle from light must go to system");
}

#[test]
fn bl3197_different_apps_have_independent_overrides() {
    dc::set_app_theme_override("app-a", "dark").unwrap();
    dc::set_app_theme_override("app-b", "light").unwrap();
    assert_eq!(dc::get_app_theme_override("app-a"), "dark");
    assert_eq!(dc::get_app_theme_override("app-b"), "light");
    assert_eq!(dc::get_app_theme_override("app-c"), "system",
        "BL3197: untouched app must remain at system default");
}
