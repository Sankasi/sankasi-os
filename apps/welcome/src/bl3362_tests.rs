//! BL3362: Welcome app persists completed step index to XDG_STATE_DIR with
//! JSON schema version; after reboot resumes at next incomplete step; if all
//! steps done, Welcome does not launch.

use crate::{WelcomeStep, STATE_SCHEMA_VERSION};

/// Tests that set XDG_STATE_HOME run one at a time to avoid env-var races.
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// BL3362: schema version constant is 1.
#[test]
fn bl3362_schema_version_is_1() {
    assert_eq!(STATE_SCHEMA_VERSION, 1, "BL3362: initial schema version must be 1");
}

/// BL3362: save_resume_state writes JSON with schema_version, step, and completed_step.
#[test]
fn bl3362_save_writes_schema_and_completed_step() {
    let _lock = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join("bl3362_save_test");
    let _ = std::fs::create_dir_all(&dir);
    std::env::set_var("XDG_STATE_HOME", &dir);

    // Save at step 3 (Appearance) — completed_step should be 2 (Keyboard done).
    crate::save_resume_state(WelcomeStep::Appearance);

    let path = dir.join(crate::RESUME_STATE_FILE);
    let data = std::fs::read_to_string(&path).expect("state file must exist");

    assert!(data.contains("\"schema_version\":1"), "BL3362: must contain schema_version:1, got: {}", data);
    assert!(data.contains("\"step\":2"), "BL3362: must contain step:2 (Appearance index), got: {}", data);
    assert!(data.contains("\"completed_step\":1"), "BL3362: must contain completed_step:1 (Keyboard), got: {}", data);

    let _ = std::fs::remove_dir_all(&dir);
    std::env::remove_var("XDG_STATE_HOME");
}

/// BL3362: load_resume_state returns completed_step + 1 when schema matches.
#[test]
fn bl3362_load_resumes_at_completed_plus_one() {
    let _lock = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join("bl3362_load_test");
    let _ = std::fs::create_dir_all(&dir);
    std::env::set_var("XDG_STATE_HOME", &dir);

    // Write a state file: completed steps 0,1,2 (Language, Keyboard, Appearance done).
    let json = "{\"schema_version\":1,\"step\":3,\"completed_step\":2}";
    std::fs::write(dir.join(crate::RESUME_STATE_FILE), json).unwrap();

    let resumed = crate::load_resume_state();
    assert_eq!(resumed, Some(WelcomeStep::Wallpaper),
        "BL3362: must resume at step 3 (Wallpaper = completed_step 2 + 1), got {:?}", resumed);

    let _ = std::fs::remove_dir_all(&dir);
    std::env::remove_var("XDG_STATE_HOME");
}

/// BL3362: load_resume_state falls back to legacy "step" field when no schema_version.
#[test]
fn bl3362_load_falls_back_to_legacy_format() {
    let _lock = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join("bl3362_legacy_test");
    let _ = std::fs::create_dir_all(&dir);
    std::env::set_var("XDG_STATE_HOME", &dir);

    // Legacy format (pre-BL3362): only "step" field.
    let json = "{\"step\":4}";
    std::fs::write(dir.join(crate::RESUME_STATE_FILE), json).unwrap();

    let resumed = crate::load_resume_state();
    assert_eq!(resumed, Some(WelcomeStep::Accessibility),
        "BL3362: legacy format must fall back to step field, got {:?}", resumed);

    let _ = std::fs::remove_dir_all(&dir);
    std::env::remove_var("XDG_STATE_HOME");
}

/// BL3362: load_resume_state returns None for unknown schema version.
#[test]
fn bl3362_load_rejects_unknown_schema_version() {
    let _lock = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join("bl3362_unknown_schema_test");
    let _ = std::fs::create_dir_all(&dir);
    std::env::set_var("XDG_STATE_HOME", &dir);

    let json = "{\"schema_version\":99,\"step\":2,\"completed_step\":1}";
    std::fs::write(dir.join(crate::RESUME_STATE_FILE), json).unwrap();

    let resumed = crate::load_resume_state();
    assert_eq!(resumed, None, "BL3362: unknown schema version must return None, got {:?}", resumed);

    let _ = std::fs::remove_dir_all(&dir);
    std::env::remove_var("XDG_STATE_HOME");
}

/// BL3362: load_resume_state returns None when state file is missing.
#[test]
fn bl3362_load_returns_none_when_missing() {
    let _lock = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join("bl3362_missing_test");
    let _ = std::fs::create_dir_all(&dir);
    std::env::set_var("XDG_STATE_HOME", &dir);

    let resumed = crate::load_resume_state();
    assert_eq!(resumed, None, "BL3362: missing state file must return None");

    let _ = std::fs::remove_dir_all(&dir);
    std::env::remove_var("XDG_STATE_HOME");
}

/// BL3362: load_resume_state returns None for corrupt JSON.
#[test]
fn bl3362_load_returns_none_for_corrupt_json() {
    let _lock = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join("bl3362_corrupt_test");
    let _ = std::fs::create_dir_all(&dir);
    std::env::set_var("XDG_STATE_HOME", &dir);

    std::fs::write(dir.join(crate::RESUME_STATE_FILE), "not valid json {{{").unwrap();

    let resumed = crate::load_resume_state();
    assert_eq!(resumed, None, "BL3362: corrupt JSON must return None, got {:?}", resumed);

    let _ = std::fs::remove_dir_all(&dir);
    std::env::remove_var("XDG_STATE_HOME");
}

/// BL3362: completed_step at step 0 (Language) is 0 (saturating_sub).
#[test]
fn bl3362_first_step_completed_is_zero() {
    let _lock = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join("bl3362_first_step_test");
    let _ = std::fs::create_dir_all(&dir);
    std::env::set_var("XDG_STATE_HOME", &dir);

    crate::save_resume_state(WelcomeStep::Language);

    let path = dir.join(crate::RESUME_STATE_FILE);
    let data = std::fs::read_to_string(&path).unwrap();
    assert!(data.contains("\"completed_step\":0"),
        "BL3362: first step completed_step must be 0, got: {}", data);

    let _ = std::fs::remove_dir_all(&dir);
    std::env::remove_var("XDG_STATE_HOME");
}

/// BL3362: round-trip save then load preserves completed_step + 1 semantics.
#[test]
fn bl3362_round_trip_preserves_resume_semantics() {
    let _lock = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join("bl3362_roundtrip_test");
    let _ = std::fs::create_dir_all(&dir);
    std::env::set_var("XDG_STATE_HOME", &dir);

    // Simulate completing steps 0,1,2 (Language, Keyboard, Appearance).
    // After advancing to Wallpaper (step 3), save_resume_state records completed_step=2.
    crate::save_resume_state(WelcomeStep::Wallpaper);

    // Reload: should resume at Wallpaper (step 3 = completed_step 2 + 1).
    let resumed = crate::load_resume_state();
    assert_eq!(resumed, Some(WelcomeStep::Wallpaper),
        "BL3362: round-trip must resume at Wallpaper, got {:?}", resumed);

    let _ = std::fs::remove_dir_all(&dir);
    std::env::remove_var("XDG_STATE_HOME");
}

/// BL3362: clear_resume_state removes the state file.
#[test]
fn bl3362_clear_removes_state_file() {
    let _lock = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join("bl3362_clear_test");
    let _ = std::fs::create_dir_all(&dir);
    std::env::set_var("XDG_STATE_HOME", &dir);

    crate::save_resume_state(WelcomeStep::Keyboard);
    assert!(dir.join(crate::RESUME_STATE_FILE).exists(), "state file must exist before clear");

    crate::clear_resume_state();
    assert!(!dir.join(crate::RESUME_STATE_FILE).exists(), "state file must be removed after clear");

    let _ = std::fs::remove_dir_all(&dir);
    std::env::remove_var("XDG_STATE_HOME");
}

/// BL3362: state file uses XDG_STATE_HOME when set.
#[test]
fn bl3362_state_path_uses_xdg_state_home() {
    let _lock = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join("bl3362_xdg_test");
    let _ = std::fs::create_dir_all(&dir);
    std::env::set_var("XDG_STATE_HOME", &dir);

    let path = crate::state_path();
    assert_eq!(path.parent().unwrap(), dir.as_path(),
        "BL3362: state_path must use XDG_STATE_HOME");

    std::env::remove_var("XDG_STATE_HOME");
}

/// BL3362: WelcomeStep has 9 variants (Language through Done).
#[test]
fn bl3362_welcome_step_count() {
    // Language=0, Keyboard=1, Appearance=2, Wallpaper=3, Accessibility=4,
    // Privacy=5, Wifi=6, Account=7, Done=8
    assert_eq!(WelcomeStep::Done.index(), 8, "BL3362: Done must be step index 8");
    assert_eq!(WelcomeStep::Language.index(), 0, "BL3362: Language must be step index 0");
}

/// BL3362: from_index returns None for out-of-range values.
#[test]
fn bl3362_from_index_out_of_range() {
    assert_eq!(WelcomeStep::from_index(99), None, "BL3362: index 99 must return None");
    assert_eq!(WelcomeStep::from_index(9), None, "BL3362: index 9 must return None");
}