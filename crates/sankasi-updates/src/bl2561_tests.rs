/// BL2561: Metered connection toggle suppresses automatic updates when enabled
/// and resumes them when disabled. Tests verify the system-wide policy via
/// `check_allowed()` which gates background update checks on metered state.
///
/// The NetworkManager integration (toggle in network popover, persistence in
/// connection profile) is exercised through the same `check_allowed` contract:
/// metered=true + metered_allowed=false → deferred; metered=false → resumes.
use crate::{check_allowed, Schedule};

const DAY: u64 = 24 * 3600;

/// BL2561: auto-update check is deferred when connection is metered and user
/// has not opted in (metered_allowed=false). Even though the schedule interval
/// has elapsed, check_allowed returns false.
#[test]
fn bl2561_metered_connection_defers_auto_update_check() {
    let schedule = Schedule::Daily;
    let last_check_v = 1_000_000u64;
    let last_check = Some(last_check_v);
    let now = last_check_v + DAY + 3600; // well past daily interval

    // Metered connection, user has NOT opted in to metered updates.
    let allowed = check_allowed(schedule, last_check, now, true, false, false);
    assert!(
        !allowed,
        "BL2561: auto-update must be deferred on metered connection when metered_allowed=false"
    );
}

/// BL2561: auto-update check resumes when metered is disabled, even if
/// metered_allowed remains false. The metered flag alone gates deferral.
#[test]
fn bl2561_disabling_metered_resumes_auto_update_check() {
    let schedule = Schedule::Daily;
    let last_check_v = 1_000_000u64;
    let last_check = Some(last_check_v);
    let now = last_check_v + DAY + 3600; // well past daily interval

    // Connection is no longer metered.
    let allowed = check_allowed(schedule, last_check, now, false, false, false);
    assert!(
        allowed,
        "BL2561: auto-update must resume when metered=false, regardless of metered_allowed"
    );
}

/// BL2561: auto-update proceeds on metered connection when user has explicitly
/// opted in (metered_allowed=true). The opt-in overrides the metered deferral.
#[test]
fn bl2561_metered_allowed_opt_in_overrides_deferral() {
    let schedule = Schedule::Daily;
    let last_check_v = 1_000_000u64;
    let last_check = Some(last_check_v);
    let now = last_check_v + DAY + 3600;

    // Metered but user opted in.
    let allowed = check_allowed(schedule, last_check, now, true, true, false);
    assert!(
        allowed,
        "BL2561: auto-update must proceed on metered connection when metered_allowed=true"
    );
}

/// BL2561: --force flag bypasses metered deferral entirely. Manual update
/// checks must always run regardless of connection state.
#[test]
fn bl2561_force_flag_bypasses_metered_deferral() {
    let schedule = Schedule::Daily;
    let last_check_v = 1_000_000u64;
    let last_check = Some(last_check_v);
    let now = last_check_v + 100; // NOT past interval

    // Metered, not opted in, but forced.
    let allowed = check_allowed(schedule, last_check, now, true, false, true);
    assert!(
        allowed,
        "BL2561: --force must bypass metered deferral and schedule interval"
    );
}

/// BL2561: manual schedule never triggers background check, even on unmetered
/// connection. Only explicit user action (--force or UI trigger) runs checks.
#[test]
fn bl2561_manual_schedule_never_triggers_background_check() {
    let schedule = Schedule::Manual;
    let last_check_v = 1_000_000u64;
    let last_check = Some(last_check_v);
    let now = last_check_v + DAY * 30; // a month later

    let allowed = check_allowed(schedule, last_check, now, false, false, false);
    assert!(
        !allowed,
        "BL2561: manual schedule must never trigger background check without --force"
    );
}

/// BL2561: first-ever check (no previous timestamp) runs immediately on
/// unmetered connection. The absence of a last-check time means "never checked".
#[test]
fn bl2561_first_check_runs_immediately_on_unmetered() {
    let schedule = Schedule::Daily;
    let now = 1_000_000u64;

    let allowed = check_allowed(schedule, None, now, false, false, false);
    assert!(
        allowed,
        "BL2561: first check (last=None) must run immediately on unmetered connection"
    );
}

/// BL2561: first-ever check is deferred on metered connection unless opted in.
/// Even with no previous check, metered policy takes precedence.
#[test]
fn bl2561_first_check_deferred_on_metered_without_opt_in() {
    let schedule = Schedule::Daily;
    let now = 1_000_000u64;

    let allowed = check_allowed(schedule, None, now, true, false, false);
    assert!(
        !allowed,
        "BL2561: first check must be deferred on metered connection without opt-in"
    );
}

/// BL2561: weekly schedule respects metered deferral. The schedule type does
/// not affect metered policy — all schedules defer on metered without opt-in.
#[test]
fn bl2561_weekly_schedule_respects_metered_deferral() {
    let schedule = Schedule::Weekly;
    let last_check_v = 1_000_000u64;
    let last_check = Some(last_check_v);
    let now = last_check_v + DAY * 8; // past weekly interval

    let allowed = check_allowed(schedule, last_check, now, true, false, false);
    assert!(
        !allowed,
        "BL2561: weekly schedule must defer on metered connection without opt-in"
    );
}

/// BL2561: preferences module persists and loads metered_allowed correctly.
/// Verifies the round-trip through save_metered_allowed / load_metered_allowed
/// using a temporary file.
#[test]
fn bl2561_preferences_persist_metered_allowed() {
    use crate::preferences::{load_metered_allowed, save_metered_allowed};

    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("update-preferences.json");

    // Default is false when file doesn't exist.
    assert!(
        !load_metered_allowed(&path),
        "BL2561: default metered_allowed must be false when no config exists"
    );

    // Save true, verify it loads back.
    save_metered_allowed(&path, true).expect("save true");
    assert!(
        load_metered_allowed(&path),
        "BL2561: metered_allowed must persist as true after save"
    );

    // Save false, verify it loads back.
    save_metered_allowed(&path, false).expect("save false");
    assert!(
        !load_metered_allowed(&path),
        "BL2561: metered_allowed must persist as false after save"
    );
}

/// BL2561: preferences save preserves unrelated fields in the JSON config.
/// Writing metered_allowed must not clobber other preferences like schedule.
#[test]
fn bl2561_preferences_save_preserves_unrelated_fields() {
    use crate::preferences::save_metered_allowed;

    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("update-preferences.json");

    // Write an initial config with a schedule field.
    std::fs::write(&path, r#"{"schedule":"weekly"}"#).expect("initial write");

    // Save metered_allowed; the schedule field must survive.
    save_metered_allowed(&path, true).expect("save metered");
    let content = std::fs::read_to_string(&path).expect("read back");
    let value: serde_json::Value = serde_json::from_str(&content).expect("parse json");

    assert_eq!(
        value.get("schedule").and_then(|v| v.as_str()),
        Some("weekly"),
        "BL2561: save_metered_allowed must preserve existing 'schedule' field"
    );
    assert_eq!(
        value.get("metered").and_then(|v| v.as_bool()),
        Some(true),
        "BL2561: metered field must be present after save"
    );
}