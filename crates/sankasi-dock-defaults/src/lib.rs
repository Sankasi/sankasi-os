//! BL2947: Default dock pin order on first login.
//!
//! Default dock pin order: Files, Browser, Terminal, Mail, Calendar, Settings
//! — in that exact sequence, left to right; persisted in gsettings/dconf.
//! Spec: specs/desktop-sheaf.md §Dock Defaults.

/// GSettings schema for dock favourites.
pub const DOCK_SCHEMA: &str = "org.sankasi.dock";

/// GSettings key for dock favourites list.
pub const DOCK_FAVOURITES_KEY: &str = "favourites";

/// Full dconf path for the dock favourites key.
pub const DOCK_FAVOURITES_PATH: &str = "/org/sankasi/dock/favourites";

/// Default dock pin order on first login (left to right).
pub const DEFAULT_DOCK_ORDER: &[&str] = &[
    "Files",
    "Browser",
    "Terminal",
    "Mail",
    "Calendar",
    "Settings",
];

/// Number of default dock items.
pub const DEFAULT_DOCK_COUNT: usize = 6;

/// Desktop file IDs corresponding to the default dock order.
/// These are the .desktop file basenames used by the launcher.
pub const DEFAULT_DOCK_DESKTOP_IDS: &[&str] = &[
    "org.sankasi.Files.desktop",
    "org.sankasi.Browser.desktop",
    "org.sankasi.Terminal.desktop",
    "org.sankasi.Mail.desktop",
    "org.sankasi.Calendar.desktop",
    "org.sankasi.Settings.desktop",
];

/// Validate that a dock favourites list matches the default order exactly.
pub fn validate_dock_order(favourites: &[&str]) -> Result<(), &'static str> {
    if favourites.len() != DEFAULT_DOCK_ORDER.len() {
        return Err("dock favourites count mismatch");
    }
    for (i, expected) in DEFAULT_DOCK_ORDER.iter().enumerate() {
        if favourites[i] != *expected {
            return Err("dock favourites order mismatch");
        }
    }
    Ok(())
}

/// Validate that desktop file IDs match the default dock order.
pub fn validate_desktop_ids(desktop_ids: &[&str]) -> Result<(), &'static str> {
    if desktop_ids.len() != DEFAULT_DOCK_DESKTOP_IDS.len() {
        return Err("desktop IDs count mismatch");
    }
    for (i, expected) in DEFAULT_DOCK_DESKTOP_IDS.iter().enumerate() {
        if desktop_ids[i] != *expected {
            return Err("desktop IDs order mismatch");
        }
    }
    Ok(())
}

/// Build the gsettings value string for the default dock order.
/// Format: ['Files', 'Browser', 'Terminal', 'Mail', 'Calendar', 'Settings']
pub fn gsettings_default_value() -> String {
    let items: Vec<String> = DEFAULT_DOCK_ORDER
        .iter()
        .map(|s| format!("'{}'", s))
        .collect();
    format!("[{}]", items.join(", "))
}

// ---------------------------------------------------------------------------
// BL2947: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2947_tests {
    use super::*;

    #[test]
    fn bl2947_default_dock_count_is_6() {
        assert_eq!(
            DEFAULT_DOCK_COUNT, 6,
            "BL2947: default dock must have exactly 6 items"
        );
        assert_eq!(DEFAULT_DOCK_ORDER.len(), DEFAULT_DOCK_COUNT);
    }

    #[test]
    fn bl2947_dock_order_exact_sequence() {
        assert_eq!(DEFAULT_DOCK_ORDER[0], "Files", "BL2947: position 1 must be Files");
        assert_eq!(DEFAULT_DOCK_ORDER[1], "Browser", "BL2947: position 2 must be Browser");
        assert_eq!(DEFAULT_DOCK_ORDER[2], "Terminal", "BL2947: position 3 must be Terminal");
        assert_eq!(DEFAULT_DOCK_ORDER[3], "Mail", "BL2947: position 4 must be Mail");
        assert_eq!(DEFAULT_DOCK_ORDER[4], "Calendar", "BL2947: position 5 must be Calendar");
        assert_eq!(DEFAULT_DOCK_ORDER[5], "Settings", "BL2947: position 6 must be Settings");
    }

    #[test]
    fn bl2947_gsettings_schema_and_key() {
        assert_eq!(DOCK_SCHEMA, "org.sankasi.dock");
        assert_eq!(DOCK_FAVOURITES_KEY, "favourites");
        assert_eq!(DOCK_FAVOURITES_PATH, "/org/sankasi/dock/favourites");
    }

    #[test]
    fn bl2947_validate_correct_order_passes() {
        let correct = vec!["Files", "Browser", "Terminal", "Mail", "Calendar", "Settings"];
        assert!(validate_dock_order(&correct).is_ok());
    }

    #[test]
    fn bl2947_validate_wrong_order_fails() {
        let wrong = vec!["Browser", "Files", "Terminal", "Mail", "Calendar", "Settings"];
        assert!(validate_dock_order(&wrong).is_err());
    }

    #[test]
    fn bl2947_validate_wrong_count_fails() {
        let too_few = vec!["Files", "Browser", "Terminal"];
        assert!(validate_dock_order(&too_few).is_err());

        let too_many = vec!["Files", "Browser", "Terminal", "Mail", "Calendar", "Settings", "Extra"];
        assert!(validate_dock_order(&too_many).is_err());
    }

    #[test]
    fn bl2947_validate_empty_fails() {
        let empty: Vec<&str> = vec![];
        assert!(validate_dock_order(&empty).is_err());
    }

    #[test]
    fn bl2947_desktop_ids_match_order() {
        assert_eq!(DEFAULT_DOCK_DESKTOP_IDS.len(), DEFAULT_DOCK_COUNT);
        assert!(DEFAULT_DOCK_DESKTOP_IDS[0].contains("Files"));
        assert!(DEFAULT_DOCK_DESKTOP_IDS[1].contains("Browser"));
        assert!(DEFAULT_DOCK_DESKTOP_IDS[2].contains("Terminal"));
        assert!(DEFAULT_DOCK_DESKTOP_IDS[3].contains("Mail"));
        assert!(DEFAULT_DOCK_DESKTOP_IDS[4].contains("Calendar"));
        assert!(DEFAULT_DOCK_DESKTOP_IDS[5].contains("Settings"));
    }

    #[test]
    fn bl2947_validate_desktop_ids_correct_passes() {
        assert!(validate_desktop_ids(DEFAULT_DOCK_DESKTOP_IDS).is_ok());
    }

    #[test]
    fn bl2947_validate_desktop_ids_wrong_fails() {
        let wrong = vec![
            "org.sankasi.Browser.desktop",
            "org.sankasi.Files.desktop",
            "org.sankasi.Terminal.desktop",
            "org.sankasi.Mail.desktop",
            "org.sankasi.Calendar.desktop",
            "org.sankasi.Settings.desktop",
        ];
        assert!(validate_desktop_ids(&wrong).is_err());
    }

    #[test]
    fn bl2947_gsettings_default_value_format() {
        let value = gsettings_default_value();
        assert!(value.starts_with('['));
        assert!(value.ends_with(']'));
        assert!(value.contains("'Files'"));
        assert!(value.contains("'Browser'"));
        assert!(value.contains("'Terminal'"));
        assert!(value.contains("'Mail'"));
        assert!(value.contains("'Calendar'"));
        assert!(value.contains("'Settings'"));
        // Verify order in the serialized string
        let files_pos = value.find("'Files'").unwrap();
        let browser_pos = value.find("'Browser'").unwrap();
        let terminal_pos = value.find("'Terminal'").unwrap();
        let mail_pos = value.find("'Mail'").unwrap();
        let calendar_pos = value.find("'Calendar'").unwrap();
        let settings_pos = value.find("'Settings'").unwrap();
        assert!(files_pos < browser_pos);
        assert!(browser_pos < terminal_pos);
        assert!(terminal_pos < mail_pos);
        assert!(mail_pos < calendar_pos);
        assert!(calendar_pos < settings_pos);
    }

    #[test]
    fn bl2947_all_desktop_ids_have_sankasi_prefix() {
        for id in DEFAULT_DOCK_DESKTOP_IDS {
            assert!(
                id.starts_with("org.sankasi."),
                "BL2947: desktop ID {} must have org.sankasi prefix",
                id
            );
            assert!(
                id.ends_with(".desktop"),
                "BL2947: desktop ID {} must end with .desktop",
                id
            );
        }
    }

    #[test]
    fn bl2947_no_duplicate_entries() {
        let mut seen = std::collections::HashSet::new();
        for item in DEFAULT_DOCK_ORDER {
            assert!(
                seen.insert(*item),
                "BL2947: duplicate entry '{}' in default dock order",
                item
            );
        }
    }
}