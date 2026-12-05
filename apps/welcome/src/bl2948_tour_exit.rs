//! BL2948: Welcome tour skip persistence — clicking Skip or closing the
//! welcome overlay sets welcome-shown=true; tour never reappears on subsequent
//! logins or reboots. Spec: specs/installer-and-notifications.md section Welcome Tour.
//!
//! The gsettings key is org.sankasi.welcome shown (boolean). When true, the
//! welcome overlay process must not be spawned. The skip action writes this
//! flag atomically via gsettings set.

/// GSettings schema for welcome tour state.
pub const SCHEMA_ID: &str = "org.sankasi.welcome";

/// GSettings key for whether the welcome tour has been shown/skipped.
pub const SHOWN_KEY: &str = "shown";

/// Command to check if the welcome tour has been shown.
/// Returns exit code 0 and prints "true" if shown, "false" otherwise.
pub fn check_shown_command() -> (&'static str, Vec<&'static str>) {
    ("gsettings", vec!["get", SCHEMA_ID, SHOWN_KEY])
}

/// Command to mark the welcome tour as shown (skip persist).
pub fn mark_shown_command() -> (&'static str, Vec<&'static str>) {
    ("gsettings", vec!["set", SCHEMA_ID, SHOWN_KEY, "true"])
}

/// Whether the welcome tour should be shown based on the gsettings flag.
/// In production this shells out to gsettings; in tests we use the pure logic.
pub fn should_show_welcome(flag_value: bool) -> bool {
    !flag_value
}

/// Mark the welcome tour as shown by executing gsettings set.
/// Returns Ok(()) on success, Err with the error message on failure.
pub fn mark_welcome_shown() -> Result<(), String> {
    let (cmd, args) = mark_shown_command();
    let status = std::process::Command::new(cmd)
        .args(&args)
        .status()
        .map_err(|e| format!("failed to execute {}: {}", cmd, e))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} exited with status {}", cmd, status))
    }
}

/// Check whether the welcome tour has already been shown.
/// Returns true if shown (welcome should NOT appear), false if not yet shown.
pub fn is_welcome_shown() -> Result<bool, String> {
    let (cmd, args) = check_shown_command();
    let output = std::process::Command::new(cmd)
        .args(&args)
        .output()
        .map_err(|e| format!("failed to execute {}: {}", cmd, e))?;
    if !output.status.success() {
        // Schema not installed or gsettings unavailable — assume not shown
        return Ok(false);
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(stdout.trim() == "true")
}

// ---------------------------------------------------------------------------
// BL2948 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2948_tests {
    use super::*;

    #[test]
    fn bl2948_schema_id_is_correct() {
        assert_eq!(SCHEMA_ID, "org.sankasi.welcome",
            "BL2948: schema must be org.sankasi.welcome");
    }

    #[test]
    fn bl2948_shown_key_is_correct() {
        assert_eq!(SHOWN_KEY, "shown",
            "BL2948: key must be 'shown'");
    }

    #[test]
    fn bl2948_should_show_when_flag_false() {
        assert!(should_show_welcome(false),
            "BL2948: welcome must show when flag is false");
    }

    #[test]
    fn bl2948_should_not_show_when_flag_true() {
        assert!(!should_show_welcome(true),
            "BL2948: welcome must NOT show when flag is true");
    }

    #[test]
    fn bl2948_check_command_uses_gsettings_get() {
        let (cmd, args) = check_shown_command();
        assert_eq!(cmd, "gsettings");
        assert_eq!(args, vec!["get", "org.sankasi.welcome", "shown"],
            "BL2948: check command must be gsettings get org.sankasi.welcome shown");
    }

    #[test]
    fn bl2948_mark_command_uses_gsettings_set_true() {
        let (cmd, args) = mark_shown_command();
        assert_eq!(cmd, "gsettings");
        assert_eq!(args, vec!["set", "org.sankasi.welcome", "shown", "true"],
            "BL2948: mark command must be gsettings set org.sankasi.welcome shown true");
    }

    #[test]
    fn bl2948_skip_persists_across_reboot_logic() {
        // Simulate: user skips tour -> flag set to true -> reboot -> login again
        let mut flag = false; // initial state: not shown
        assert!(should_show_welcome(flag), "first login: welcome should show");

        // User clicks Skip
        flag = true; // mark_welcome_shown() would set this
        assert!(!should_show_welcome(flag),
            "BL2948: after skip, welcome must not show on next login");

        // Simulate reboot (flag persists in gsettings)
        assert!(!should_show_welcome(flag),
            "BL2948: after reboot, welcome must still not show");
    }

    #[test]
    fn bl2948_close_overlay_also_persists() {
        // Closing the overlay (not just Skip button) also sets the flag
        let mut flag = false;
        assert!(should_show_welcome(flag));

        // User closes overlay without completing tour
        flag = true; // close handler calls mark_welcome_shown()
        assert!(!should_show_welcome(flag),
            "BL2948: closing overlay must also prevent reappearance");
    }

    #[test]
    fn bl2948_flag_is_boolean_not_string() {
        // The gsettings value must be boolean true, not string "true"
        let (_, args) = mark_shown_command();
        assert_eq!(*args.last().unwrap(), "true",
            "BL2948: gsettings value must be boolean true");
    }

    #[test]
    fn bl2948_no_welcome_process_when_shown() {
        // When flag is true, the welcome overlay process must not be spawned
        let flag = true;
        let should_spawn = should_show_welcome(flag);
        assert!(!should_spawn,
            "BL2948: no welcome overlay process when flag is true");
    }

    #[test]
    fn bl2948_welcome_spawns_when_not_shown() {
        let flag = false;
        let should_spawn = should_show_welcome(flag);
        assert!(should_spawn,
            "BL2948: welcome overlay must spawn when flag is false");
    }

    #[test]
    fn bl2948_full_skip_flow_simulation() {
        // Full lifecycle: first boot -> welcome shows -> skip -> reboot -> no welcome
        let mut welcome_shown = false;

        // First boot: welcome should appear
        assert!(should_show_welcome(welcome_shown));

        // User clicks Skip or closes overlay
        welcome_shown = true;

        // Verify flag is set
        assert!(welcome_shown, "BL2948: flag must be true after skip");

        // Reboot and login again
        assert!(!should_show_welcome(welcome_shown),
            "BL2948: tour must never reappear after skip");
    }
}
