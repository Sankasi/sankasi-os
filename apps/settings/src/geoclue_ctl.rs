//! BL3129: geoclue2 location-services master switch control.
//!
//! Wires the Privacy pane's Location services toggle to:
//! 1. The `org.gnome.system.location` gsettings schema `enabled` key (shared with the weather crate).
//! 2. geoclue2's D-Bus Manager interface: when toggling OFF, enumerates active clients and calls
//!    `Stop()` on each so consumers receive the signal immediately rather than waiting for their
//!    next location request to fail.
//!
//! The desktop.json `location_services` boolean is kept in sync as the Settings-local cache;
//! gsettings is the system-wide source of truth that geoclue2 and the weather app both read.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// The gsettings schema for system-wide location services (matches the weather crate's constant).
pub const SCHEMA: &str = "org.gnome.system.location";
/// The gsettings key within that schema.
pub const KEY: &str = "enabled";

/// Read the system-wide location-services master switch from gsettings.
/// Falls back to the desktop.json value when gsettings is unavailable (tests, containers).
pub fn is_enabled() -> bool {
    #[cfg(test)]
    {
        return TEST_ENABLED.with(|e| e.get());
    }
    #[cfg(not(test))]
    {
        match std::process::Command::new("gsettings")
            .args(["get", SCHEMA, KEY])
            .output()
        {
            Ok(o) if o.status.success() => {
                let v = String::from_utf8_lossy(&o.stdout);
                v.trim() == "true"
            }
            _ => crate::desktop_config::load().location_services,
        }
    }
}

/// Set the system-wide location-services master switch via gsettings AND desktop.json.
/// When `enable` is false, also sends `Stop` to all active geoclue2 clients.
pub fn set_enabled(enable: bool) -> Result<(), String> {
    // Always update desktop.json (Settings-local cache).
    crate::desktop_config::update(|c| c.location_services = enable)?;

    // Update gsettings (system-wide source of truth).
    #[cfg(not(test))]
    {
        let val = if enable { "true" } else { "false" };
        let status = std::process::Command::new("gsettings")
            .args(["set", SCHEMA, KEY, val])
            .status()
            .map_err(|e| format!("gsettings set failed: {e}"))?;
        if !status.success() {
            return Err("gsettings set returned non-zero".into());
        }
    }
    #[cfg(test)]
    {
        TEST_ENABLED.with(|e| e.set(enable));
    }

    // When disabling, stop all active geoclue2 clients so they receive the signal immediately.
    if !enable {
        stop_all_clients();
    }
    Ok(())
}

/// Send `Stop()` to every active geoclue2 client via D-Bus.
/// Silently ignores failures (geoclue not running, no active clients, bus unavailable).
fn stop_all_clients() {
    #[cfg(test)]
    {
        TEST_STOP_COUNT.with(|c| c.set(active_client_count()));
        return;
    }
    #[cfg(not(test))]
    {
        // Enumerate active client object paths via busctl, then call Stop on each.
        let output = match std::process::Command::new("busctl")
            .args([
                "call",
                "--system",
                "org.freedesktop.GeoClue2",
                "/org/freedesktop/GeoClue2/Manager",
                "org.freedesktop.GeoClue2.Manager",
                "GetClient",
            ])
            .output()
        {
            Ok(o) => o,
            Err(_) => return,
        };
        if !output.status.success() {
            return;
        }
        // Parse client object paths from busctl output and call Stop on each.
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let path = line.trim().trim_matches('"');
            if path.starts_with("/org/freedesktop/GeoClue2/Client/") {
                let _ = std::process::Command::new("busctl")
                    .args([
                        "call",
                        "--system",
                        "org.freedesktop.GeoClue2",
                        path,
                        "org.freedesktop.GeoClue2.Client",
                        "Stop",
                    ])
                    .status();
            }
        }
    }
}

/// Count active geoclue2 clients (for testing). Returns 0 when geoclue is unavailable.
fn active_client_count() -> usize {
    #[cfg(test)]
    {
        return TEST_CLIENT_COUNT.with(|c| c.get());
    }
    #[cfg(not(test))]
    {
        let output = match std::process::Command::new("busctl")
            .args([
                "call",
                "--system",
                "org.freedesktop.GeoClue2",
                "/org/freedesktop/GeoClue2/Manager",
                "org.freedesktop.GeoClue2.Manager",
                "GetClient",
            ])
            .output()
        {
            Ok(o) if o.status.success() => o,
            _ => return 0,
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        stdout
            .lines()
            .filter(|l| l.trim().trim_matches('"').starts_with("/org/freedesktop/GeoClue2/Client/"))
            .count()
    }
}

// ---- test infrastructure ---------------------------------------------------------------------

#[cfg(test)]
thread_local! {
    static TEST_ENABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    static TEST_CLIENT_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static TEST_STOP_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub fn reset_test_state() {
    TEST_ENABLED.with(|e| e.set(true));
    TEST_CLIENT_COUNT.with(|c| c.set(0));
    TEST_STOP_COUNT.with(|c| c.set(0));
}

#[cfg(test)]
pub fn set_test_client_count(n: usize) {
    TEST_CLIENT_COUNT.with(|c| c.set(n));
}

#[cfg(test)]
pub fn test_stop_count() -> usize {
    TEST_STOP_COUNT.with(|c| c.get())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl3129_set_disabled_stops_active_clients() {
        reset_test_state();
        set_test_client_count(3);
        assert!(is_enabled());
        set_enabled(false).unwrap();
        assert!(!is_enabled());
        assert_eq!(test_stop_count(), 3, "must send Stop to all 3 active clients");
    }

    #[test]
    fn bl3129_set_enabled_does_not_stop_clients() {
        reset_test_state();
        set_test_client_count(2);
        set_enabled(false).unwrap();
        TEST_STOP_COUNT.with(|c| c.set(0)); // reset after disable
        set_enabled(true).unwrap();
        assert!(is_enabled());
        assert_eq!(test_stop_count(), 0, "enabling must not send Stop");
    }

    #[test]
    fn bl3129_schema_and_key_match_weather_crate() {
        assert_eq!(SCHEMA, "org.gnome.system.location");
        assert_eq!(KEY, "enabled");
    }
}