//! BL3419: Launcher search returns Settings panels by name and keyword.
//!
//! Typing "bluetooth" returns Settings → Bluetooth; typing "night light"
//! returns Settings → Displays → Night Light; panel results show gear icon
//! and breadcrumb path. Motion: result list updates at instant token (80 ms)
//! per look-and-feel.md §9.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// BL3419: result list update animation duration (`instant` token per
/// look-and-feel.md §9).
pub const SETTINGS_RESULT_UPDATE_MS: u128 = 80;

/// BL3419: deep link prefix for opening a Settings panel.
pub const SETTINGS_DEEP_LINK_PREFIX: &str = "settings://pane/";

/// BL3419: a Settings panel that can appear in launcher search results.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsPanel {
    /// Display name shown as the result title (e.g. "Bluetooth").
    pub name: &'static str,
    /// Breadcrumb path shown below the title (e.g. "Settings → Displays → Night Light").
    pub breadcrumb: &'static str,
    /// Deep link to open this panel (e.g. "settings://pane/bluetooth").
    pub deep_link: &'static str,
    /// Keywords that match this panel beyond its name (lowercase).
    pub keywords: &'static [&'static str],
}

/// BL3419: all searchable Settings panels. This is the canonical index that
/// the launcher queries when the user types a search string.
pub const PANELS: &[SettingsPanel] = &[
    SettingsPanel {
        name: "Bluetooth",
        breadcrumb: "Settings → Bluetooth",
        deep_link: "settings://pane/bluetooth",
        keywords: &["bt", "wireless", "pair", "device"],
    },
    SettingsPanel {
        name: "Wi-Fi",
        breadcrumb: "Settings → Wi-Fi",
        deep_link: "settings://pane/wifi",
        keywords: &["wifi", "wireless", "network", "internet"],
    },
    SettingsPanel {
        name: "Night Light",
        breadcrumb: "Settings → Displays → Night Light",
        deep_link: "settings://pane/night-light",
        keywords: &["blue light", "colour temperature", "warm", "display"],
    },
    SettingsPanel {
        name: "Appearance",
        breadcrumb: "Settings → Appearance",
        deep_link: "settings://pane/appearance",
        keywords: &["dark mode", "light mode", "theme", "accent", "colour"],
    },
    SettingsPanel {
        name: "Sound",
        breadcrumb: "Settings → Sound",
        deep_link: "settings://pane/sound",
        keywords: &["volume", "audio", "output", "input", "microphone", "speaker"],
    },
    SettingsPanel {
        name: "Notifications",
        breadcrumb: "Settings → Notifications",
        deep_link: "settings://pane/notifications",
        keywords: &["alert", "banner", "do not disturb", "dnd"],
    },
    SettingsPanel {
        name: "Power",
        breadcrumb: "Settings → Power",
        deep_link: "settings://pane/power",
        keywords: &["battery", "suspend", "sleep", "lid", "brightness"],
    },
    SettingsPanel {
        name: "Keyboard",
        breadcrumb: "Settings → Keyboard",
        deep_link: "settings://pane/keyboard",
        keywords: &["shortcut", "keybind", "input", "typing"],
    },
    SettingsPanel {
        name: "Mouse & Touchpad",
        breadcrumb: "Settings → Mouse & Touchpad",
        deep_link: "settings://pane/mouse",
        keywords: &["pointer", "trackpad", "scroll", "click", "cursor"],
    },
    SettingsPanel {
        name: "Displays",
        breadcrumb: "Settings → Displays",
        deep_link: "settings://pane/displays",
        keywords: &["monitor", "resolution", "scale", "refresh", "screen"],
    },
    SettingsPanel {
        name: "Users",
        breadcrumb: "Settings → Users",
        deep_link: "settings://pane/users",
        keywords: &["account", "password", "login", "avatar"],
    },
    SettingsPanel {
        name: "Network",
        breadcrumb: "Settings → Network",
        deep_link: "settings://pane/network",
        keywords: &["ethernet", "vpn", "proxy", "firewall"],
    },
    SettingsPanel {
        name: "Privacy",
        breadcrumb: "Settings → Privacy",
        deep_link: "settings://pane/privacy",
        keywords: &["location", "camera", "microphone", "permissions"],
    },
    SettingsPanel {
        name: "Accessibility",
        breadcrumb: "Settings → Accessibility",
        deep_link: "settings://pane/accessibility",
        keywords: &["screen reader", "high contrast", "zoom", "a11y"],
    },
    SettingsPanel {
        name: "Date & Time",
        breadcrumb: "Settings → Date & Time",
        deep_link: "settings://pane/datetime",
        keywords: &["timezone", "clock", "ntp", "automatic"],
    },
    SettingsPanel {
        name: "Region & Language",
        breadcrumb: "Settings → Region & Language",
        deep_link: "settings://pane/locale",
        keywords: &["language", "locale", "format", "currency"],
    },
];

/// BL3419: search settings panels by query. Returns panels whose name or
/// keywords contain the query as a case-insensitive substring, ordered by
/// relevance (name match first, then keyword match).
pub fn search_settings_panels(query: &str) -> Vec<&'static SettingsPanel> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }

    let mut name_matches = Vec::new();
    let mut keyword_matches = Vec::new();

    for panel in PANELS {
        if panel.name.to_lowercase().contains(&q) {
            name_matches.push(panel);
        } else if panel.keywords.iter().any(|kw| kw.contains(&q)) {
            keyword_matches.push(panel);
        }
    }

    name_matches.extend(keyword_matches);
    name_matches
}

// ---------------------------------------------------------------------------
// BL3419 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3419_tests {
    use super::*;

    /// BL3419: result list update uses instant token (80 ms).
    #[test]
    fn bl3419_result_update_ms_is_instant_token() {
        assert_eq!(
            SETTINGS_RESULT_UPDATE_MS, 80,
            "BL3419: result list update must use instant token (80 ms)"
        );
    }

    /// BL3419: searching "bluetooth" returns Bluetooth panel.
    #[test]
    fn bl3419_search_bluetooth_returns_panel() {
        let results = search_settings_panels("bluetooth");
        assert!(!results.is_empty(), "BL3419: 'bluetooth' must return results");
        assert_eq!(results[0].name, "Bluetooth");
        assert_eq!(results[0].breadcrumb, "Settings → Bluetooth");
    }

    /// BL3419: searching "night light" returns Night Light panel.
    #[test]
    fn bl3419_search_night_light_returns_panel() {
        let results = search_settings_panels("night light");
        assert!(!results.is_empty(), "BL3419: 'night light' must return results");
        assert_eq!(results[0].name, "Night Light");
        assert_eq!(
            results[0].breadcrumb, "Settings → Displays → Night Light",
            "BL3419: breadcrumb must show full path"
        );
    }

    /// BL3419: searching "dark mode" returns Appearance panel via keyword.
    #[test]
    fn bl3419_search_dark_mode_returns_appearance() {
        let results = search_settings_panels("dark mode");
        assert!(!results.is_empty(), "BL3419: 'dark mode' must return results");
        assert_eq!(results[0].name, "Appearance");
    }

    /// BL3419: empty query returns no results.
    #[test]
    fn bl3419_empty_query_returns_nothing() {
        assert!(search_settings_panels("").is_empty());
        assert!(search_settings_panels("   ").is_empty());
    }

    /// BL3419: search is case-insensitive.
    #[test]
    fn bl3419_search_case_insensitive() {
        let lower = search_settings_panels("bluetooth");
        let upper = search_settings_panels("BLUETOOTH");
        let mixed = search_settings_panels("BlueTooth");
        assert_eq!(lower.len(), upper.len());
        assert_eq!(lower.len(), mixed.len());
        assert_eq!(lower[0].name, upper[0].name);
    }

    /// BL3419: name matches rank before keyword matches.
    #[test]
    fn bl3419_name_match_ranks_before_keyword() {
        // "network" matches both "Network" (name) and Wi-Fi (keyword "network")
        let results = search_settings_panels("network");
        assert!(!results.is_empty());
        assert_eq!(
            results[0].name, "Network",
            "BL3419: name match must come before keyword match"
        );
    }

    /// BL3419: all panels have non-empty breadcrumb paths.
    #[test]
    fn bl3419_all_panels_have_breadcrumbs() {
        for panel in PANELS {
            assert!(
                !panel.breadcrumb.is_empty(),
                "BL3419: panel '{}' must have a breadcrumb",
                panel.name
            );
            assert!(
                panel.breadcrumb.starts_with("Settings →"),
                "BL3419: breadcrumb must start with 'Settings →': {}",
                panel.breadcrumb
            );
        }
    }

    /// BL3419: all panels have valid deep links.
    #[test]
    fn bl3419_all_panels_have_deep_links() {
        for panel in PANELS {
            assert!(
                panel.deep_link.starts_with(SETTINGS_DEEP_LINK_PREFIX),
                "BL3419: deep link must start with '{}': {}",
                SETTINGS_DEEP_LINK_PREFIX,
                panel.deep_link
            );
        }
    }

    /// BL3419: partial match works ("blue" matches Bluetooth and Night Light).
    #[test]
    fn bl3419_partial_match_works() {
        let results = search_settings_panels("blue");
        assert!(
            results.len() >= 2,
            "BL3419: 'blue' must match at least Bluetooth and Night Light, got {}",
            results.len()
        );
        let names: Vec<&str> = results.iter().map(|p| p.name).collect();
        assert!(names.contains(&"Bluetooth"));
        assert!(names.contains(&"Night Light"));
    }

    /// BL3419: panel count is sufficient for comprehensive coverage.
    #[test]
    fn bl3419_panel_count_sufficient() {
        assert!(
            PANELS.len() >= 10,
            "BL3419: must have at least 10 searchable panels, got {}",
            PANELS.len()
        );
    }

    /// BL3419: keyword match works for "volume" → Sound.
    #[test]
    fn bl3419_keyword_volume_returns_sound() {
        let results = search_settings_panels("volume");
        assert!(!results.is_empty(), "BL3419: 'volume' must return results");
        assert_eq!(results[0].name, "Sound");
    }

    /// BL3419: keyword match works for "screen reader" → Accessibility.
    #[test]
    fn bl3419_keyword_screen_reader_returns_accessibility() {
        let results = search_settings_panels("screen reader");
        assert!(!results.is_empty());
        assert_eq!(results[0].name, "Accessibility");
    }
}