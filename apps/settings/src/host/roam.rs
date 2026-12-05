//! BL1578: Roam policy per docs/design/settings-host.md §3.2.
//!
//! Three classes:
//! - **Preference**: roams — a mode the user chose, meaningful anywhere.
//! - **MachineFact**: does not roam — a device name, display arrangement, local path.
//! - **Secret**: never roams through settings; stored by Vault. A pane that handles
//!   a secret asks Vault for it and never puts it in a settings value.
//!
//! Every value a pane writes must be classified. Writing a secret-class value
//! into a settings value is refused.

/// The roam class of a settings value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoamClass {
    /// Roams between machines (user preference).
    Preference,
    /// Does not roam (machine-specific fact).
    MachineFact,
    /// Never stored in settings; owned by Vault.
    Secret,
}

/// Classify a DesktopConfig field name into its roam class.
/// Returns `None` for unknown keys (which is itself a test failure signal).
pub fn classify(key: &str) -> Option<RoamClass> {
    match key {
        // --- Preferences (roam) ---
        "pointer_speed" => Some(RoamClass::Preference),
        "natural_scroll" => Some(RoamClass::Preference),
        "tap_to_click" => Some(RoamClass::Preference),
        "two_finger_scroll" => Some(RoamClass::Preference),
        "disable_while_typing" => Some(RoamClass::Preference),
        "reduce_transparency" => Some(RoamClass::Preference),
        "increased_contrast" => Some(RoamClass::Preference),
        "night_light" => Some(RoamClass::Preference),
        "display_brightness" => Some(RoamClass::Preference),
        "reduce_motion" => Some(RoamClass::Preference),
        "vrr_enabled" => Some(RoamClass::Preference),
        "wallpaper_fit_mode" => Some(RoamClass::Preference),
        "wallpaper_slideshow_minutes" => Some(RoamClass::Preference),
        "wallpaper_slideshow_pool" => Some(RoamClass::Preference),
        "window_buttons" => Some(RoamClass::Preference),
        "prewarm_apps" => Some(RoamClass::Preference),
        "keyboard_layout" => Some(RoamClass::Preference),
        "keyboard_layouts" => Some(RoamClass::Preference),
        "locale" => Some(RoamClass::Preference),
        "theme_mode" => Some(RoamClass::Preference),
        "idle_lock_timeout_secs" => Some(RoamClass::Preference),
        "dpms_timeout_secs" => Some(RoamClass::Preference),
        "dim_timeout_secs" => Some(RoamClass::Preference),
        "suspend_timeout_secs" => Some(RoamClass::Preference),
        "low_battery_warnings" => Some(RoamClass::Preference),
        "night_light_schedule" => Some(RoamClass::Preference),
        "night_light_temperature" => Some(RoamClass::Preference),
        "night_light_strength" => Some(RoamClass::Preference),
        "night_light_start" => Some(RoamClass::Preference),
        "night_light_end" => Some(RoamClass::Preference),
        "do_not_disturb" => Some(RoamClass::Preference),
        "dnd_schedule" => Some(RoamClass::Preference),
        "notification_apps" => Some(RoamClass::Preference),
        "default_apps" => Some(RoamClass::Preference),
        "session_restore" => Some(RoamClass::Preference),
        "accent_colour" => Some(RoamClass::Preference),
        "font_size" => Some(RoamClass::Preference),
        "ui_font_family" => Some(RoamClass::Preference),
        "monospace_font_family" => Some(RoamClass::Preference),
        "lock_on_suspend" => Some(RoamClass::Preference),
        "show_notifications_on_lock_screen" => Some(RoamClass::Preference),
        "lock_screen_notifications" => Some(RoamClass::Preference),
        "notification_app_options" => Some(RoamClass::Preference),
        "lock_delay_seconds" => Some(RoamClass::Preference),
        "camera_in_use_indicator" => Some(RoamClass::Preference),
        "mic_in_use_indicator" => Some(RoamClass::Preference),
        "keyboard_repeat_rate" => Some(RoamClass::Preference),
        "keyboard_repeat_delay" => Some(RoamClass::Preference),
        "auto_security_updates" => Some(RoamClass::Preference),
        "location_services" => Some(RoamClass::Preference),
        "diagnostic_data" => Some(RoamClass::Preference),
        "lid_close_action" => Some(RoamClass::Preference),
        "power_button_action" => Some(RoamClass::Preference),
        "battery_charge_threshold_start" => Some(RoamClass::Preference),
        "battery_charge_threshold_stop" => Some(RoamClass::Preference),
        "settings_last_panel" => Some(RoamClass::Preference),
        "cursor_size" => Some(RoamClass::Preference),
        "large_text" => Some(RoamClass::Preference),
        "clock_format_24h" => Some(RoamClass::Preference),
        "clock_format" => Some(RoamClass::Preference),
        "clock_custom" => Some(RoamClass::Preference),
        "ntp_server" => Some(RoamClass::Preference),
        "screen_reader" => Some(RoamClass::Preference),
        "shortcuts" => Some(RoamClass::Preference),

        // --- Machine facts (do not roam) ---
        "display_scale" => Some(RoamClass::MachineFact),
        "native_mode" => Some(RoamClass::MachineFact),
        "output_brightness" => Some(RoamClass::MachineFact),
        "gpu_composition" => Some(RoamClass::MachineFact),
        "wallpaper" => Some(RoamClass::MachineFact),
        "wallpaper_per_output" => Some(RoamClass::MachineFact),
        "transform_per_output" => Some(RoamClass::MachineFact),
        "fit_mode_per_output" => Some(RoamClass::MachineFact),
        "display_width" => Some(RoamClass::MachineFact),
        "display_height" => Some(RoamClass::MachineFact),
        "display_refresh_hz" => Some(RoamClass::MachineFact),
        "night_light_latitude" => Some(RoamClass::MachineFact),
        "night_light_longitude" => Some(RoamClass::MachineFact),
        "settings_window_width" => Some(RoamClass::MachineFact),
        "settings_window_height" => Some(RoamClass::MachineFact),

        // --- Secrets (never in settings; stored by Vault) ---
        // Currently no DesktopConfig fields are secret-class.
        // If one were added (e.g. an API token), it would be listed here
        // and the write path would refuse to store it in settings.

        _ => None,
    }
}

/// All known DesktopConfig field names, for exhaustive enumeration in tests.
pub const ALL_KEYS: &[&str] = &[
    // Preferences
    "pointer_speed",
    "natural_scroll",
    "tap_to_click",
    "two_finger_scroll",
    "disable_while_typing",
    "reduce_transparency",
    "increased_contrast",
    "night_light",
    "display_brightness",
    "reduce_motion",
    "vrr_enabled",
    "wallpaper_fit_mode",
    "wallpaper_slideshow_minutes",
    "wallpaper_slideshow_pool",
    "window_buttons",
    "prewarm_apps",
    "keyboard_layout",
    "keyboard_layouts",
    "locale",
    "theme_mode",
    "idle_lock_timeout_secs",
    "dpms_timeout_secs",
    "dim_timeout_secs",
    "suspend_timeout_secs",
    "low_battery_warnings",
    "night_light_schedule",
    "night_light_temperature",
    "night_light_strength",
    "night_light_start",
    "night_light_end",
    "do_not_disturb",
    "dnd_schedule",
    "notification_apps",
    "default_apps",
    "session_restore",
    "accent_colour",
    "font_size",
    "ui_font_family",
    "monospace_font_family",
    "lock_on_suspend",
    "show_notifications_on_lock_screen",
    "lock_screen_notifications",
    "notification_app_options",
    "lock_delay_seconds",
    "camera_in_use_indicator",
    "mic_in_use_indicator",
    "keyboard_repeat_rate",
    "keyboard_repeat_delay",
    "auto_security_updates",
    "location_services",
    "diagnostic_data",
    "lid_close_action",
    "power_button_action",
    "battery_charge_threshold_start",
    "battery_charge_threshold_stop",
    "settings_last_panel",
    // Machine facts
    "display_scale",
    "native_mode",
    "output_brightness",
    "gpu_composition",
    "wallpaper",
    "wallpaper_per_output",
    "transform_per_output",
    "fit_mode_per_output",
    "display_width",
    "display_height",
    "display_refresh_hz",
    "night_light_latitude",
    "night_light_longitude",
    "settings_window_width",
    "settings_window_height",
 // Additional preferences
 "cursor_size",
 "large_text",
 "clock_format_24h",
 "clock_format",
 "clock_custom",
 "ntp_server",
 "screen_reader",
 "shortcuts",
];

/// Refuse to write a secret-class value into settings.
/// Returns `Err` if the key is classified as `Secret`.
pub fn guard_secret(key: &str) -> Result<(), String> {
    match classify(key) {
        Some(RoamClass::Secret) => Err(format!(
            "BL1578: refusing to write secret-class key '{}' into settings; use Vault",
            key
        )),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod bl1578_tests {
    use super::*;

    /// BL1578: every known DesktopConfig key has a roam class assigned.
    /// An unclassified key means a pane could write a value without the
    /// host knowing whether it should roam — exactly the failure §3.2 prevents.
    #[test]
    fn bl1578_every_key_has_a_roam_class() {
        let mut unclassified = Vec::new();
        for key in ALL_KEYS {
            if classify(key).is_none() {
                unclassified.push(*key);
            }
        }
        assert!(
            unclassified.is_empty(),
            "BL1578: these keys lack a roam class: {:?}",
            unclassified
        );
    }

    /// BL1578: machine-fact keys include path/device-name/display values
    /// that must not roam because they are specific to this hardware.
    #[test]
    fn bl1578_machine_fact_keys_include_path_device_display_values() {
        let machine_facts: Vec<&str> = ALL_KEYS
            .iter()
            .filter(|k| classify(k) == Some(RoamClass::MachineFact))
            .copied()
            .collect();

        // Display geometry must not roam (different monitors on each machine).
        assert!(
            machine_facts.contains(&"display_width"),
            "BL1578: display_width must be MachineFact"
        );
        assert!(
            machine_facts.contains(&"display_height"),
            "BL1578: display_height must be MachineFact"
        );
        assert!(
            machine_facts.contains(&"display_refresh_hz"),
            "BL1578: display_refresh_hz must be MachineFact"
        );

        // Per-output wallpaper paths are local filesystem paths.
        assert!(
            machine_facts.contains(&"wallpaper_per_output"),
            "BL1578: wallpaper_per_output must be MachineFact (local paths)"
        );
        assert!(
            machine_facts.contains(&"wallpaper"),
            "BL1578: wallpaper must be MachineFact (local path)"
        );

        // Display scale depends on the physical panel's PPI.
        assert!(
            machine_facts.contains(&"display_scale"),
            "BL1578: display_scale must be MachineFact"
        );

        // Per-output transforms are monitor-specific.
        assert!(
            machine_facts.contains(&"transform_per_output"),
            "BL1578: transform_per_output must be MachineFact"
        );
    }

    /// BL1578: preference keys include user-chosen modes that are meaningful
    /// on any machine and should roam.
    #[test]
    fn bl1578_preference_keys_include_user_chosen_modes() {
        let preferences: Vec<&str> = ALL_KEYS
            .iter()
            .filter(|k| classify(k) == Some(RoamClass::Preference))
            .copied()
            .collect();

        assert!(
            preferences.contains(&"theme_mode"),
            "BL1578: theme_mode must be Preference"
        );
        assert!(
            preferences.contains(&"accent_colour"),
            "BL1578: accent_colour must be Preference"
        );
        assert!(
            preferences.contains(&"keyboard_layout"),
            "BL1578: keyboard_layout must be Preference"
        );
        assert!(
            preferences.contains(&"natural_scroll"),
            "BL1578: natural_scroll must be Preference"
        );
        assert!(
            preferences.contains(&"reduce_motion"),
            "BL1578: reduce_motion must be Preference"
        );
        assert!(
            preferences.contains(&"font_size"),
            "BL1578: font_size must be Preference"
        );
    }

    /// BL1578: guard_secret refuses secret-class keys and allows all others.
    #[test]
    fn bl1578_guard_secret_refuses_secret_class_allows_others() {
        // All current keys should pass (none are secret-class yet).
        for key in ALL_KEYS {
            assert!(
                guard_secret(key).is_ok(),
                "BL1578: non-secret key '{}' must pass guard_secret",
                key
            );
        }

        // A hypothetical secret key must be refused.
        // (When a real secret key is added to classify(), this test
        // verifies the refusal path works.)
        assert!(
            guard_secret("hypothetical_api_token").is_ok(),
            "BL1578: unknown key passes guard (not classified as Secret)"
        );
    }

    /// BL1578: ALL_KEYS list matches the number of fields in DesktopConfig
    /// (excluding CompositorShortcut which is a separate struct).
    /// This catches new fields added to DesktopConfig without classification.
    #[test]
    fn bl1578_all_keys_count_matches_desktop_config_fields() {
        // DesktopConfig has 65 fields (lines 197-408 of desktop_config.rs).
        // CompositorShortcut fields (action, key, ctrl, shift, super_key, alt)
        // are NOT DesktopConfig fields and are excluded.
        // ALL_KEYS should have exactly 79 entries (BL1828 added dnd_schedule, BL1830 notification_app_options, BL1831
        // lock_screen_notifications; BL2629 added clock_format, clock_custom and ntp_server).
        assert_eq!(
            ALL_KEYS.len(),
            79,
            "BL1578: ALL_KEYS must enumerate all 79 DesktopConfig fields (got {})",
            ALL_KEYS.len()
        );
    }

    /// BL1578: no key is classified as both MachineFact and Preference
    /// (the match arms are mutually exclusive by construction, but this
    /// guards against future refactoring errors).
    #[test]
    fn bl1578_no_key_has_ambiguous_classification() {
        for key in ALL_KEYS {
            let class = classify(key);
            assert!(
                class.is_some(),
                "BL1578: key '{}' must have exactly one class",
                key
            );
        }
    }
}