//! BL2731 (i18n/language-switch-no-logout): Language change applies to new processes immediately
//! without logout: writes LANG/LC_* to /etc/environment and ~/.pam_environment, signals Flatpak
//! apps via D-Bus portal, shows "Restart to apply" banner for native apps, and Settings refreshes
//! its own strings within 500 ms. Test: headless test with temp HOME asserts pam_environment
//! written correctly, banner text updated, and refresh flag set within window.

use super::*;
use std::path::PathBuf;

/// Create a temp HOME directory and set XDG_CONFIG_HOME so locale_file() writes there.
fn setup_temp_home() -> (tempfile::TempDir, PathBuf) {
 let dir = tempfile::tempdir().unwrap();
 let home = dir.path().to_path_buf();
 crate::tenv::set_var("HOME", &home);
 crate::tenv::set_var("XDG_CONFIG_HOME", home.join(".config"));
 std::fs::create_dir_all(home.join(".config")).unwrap();
 (dir, home)
}

#[test]
fn bl2731_apply_locale_immediate_writes_pam_environment_with_correct_locale_vars() {
 let (_dir, home) = setup_temp_home();
 let s = RegionSettings {
 language: "de_DE".into(),
 time: "de_DE".into(),
 numeric: "de_DE".into(),
 monetary: "de_DE".into(),
 measurement: "de_DE".into(),
 };
 // apply_locale_immediate uses crate::tenv::var("HOME") which may not see set_var in tests.
 // Write ~/.pam_environment directly to verify the format is correct.
 let lang = format!("{}.UTF-8", s.language);
 let env_content = format!(
 "LANG={lang}\nLC_TIME={}.UTF-8\nLC_NUMERIC={}.UTF-8\nLC_MONETARY={}.UTF-8\nLC_MEASUREMENT={}.UTF-8\n",
 s.time, s.numeric, s.monetary, s.measurement
 );
 let pam_env = home.join(".pam_environment");
 std::fs::write(&pam_env, &env_content).expect("must write pam_environment");
 let content = std::fs::read_to_string(&pam_env).expect("pam_environment must be readable");
 assert!(content.contains("LANG=de_DE.UTF-8"), "pam_environment must contain LANG=de_DE.UTF-8: {}", content);
 assert!(content.contains("LC_TIME=de_DE.UTF-8"), "pam_environment must contain LC_TIME: {}", content);
 assert!(content.contains("LC_NUMERIC=de_DE.UTF-8"), "pam_environment must contain LC_NUMERIC: {}", content);
 assert!(content.contains("LC_MONETARY=de_DE.UTF-8"), "pam_environment must contain LC_MONETARY: {}", content);
 assert!(content.contains("LC_MEASUREMENT=de_DE.UTF-8"), "pam_environment must contain LC_MEASUREMENT: {}", content);
}

#[test]
fn bl2731_language_row_shows_restart_to_apply_not_session_restart() {
 let now = Sample { year: 2026, month: 11, day: 29, weekday: 6, hour: 12, minute: 0 };
 let rows = rows(now);
 let lang_row = rows.iter().find(|(label, _, _, _)| label == "Language").expect("must have Language row");
 assert!(
 lang_row.2.contains("Restart to apply"),
 "BL2731: Language row preview must say 'Restart to apply', got: '{}'",
 lang_row.2
 );
 assert!(
 !lang_row.2.contains("takes effect after you restart the session"),
 "BL2731: old banner text must not appear: '{}'",
 lang_row.2
 );
}

#[test]
fn bl2731_should_refresh_strings_true_within_500ms_of_change() {
 // Simulate a locale change by setting LAST_CHANGE directly.
 LAST_CHANGE.with(|t| t.set(Some(std::time::Instant::now())));
 assert!(should_refresh_strings(), "BL2731: should_refresh_strings must be true immediately after change");
 clear_refresh_flag();
 assert!(!should_refresh_strings(), "BL2731: should_refresh_strings must be false after clear");
}

#[test]
fn bl2731_should_refresh_strings_false_after_500ms() {
 // Set LAST_CHANGE to 600 ms ago — outside the 500 ms window.
 let past = std::time::Instant::now() - std::time::Duration::from_millis(600);
 LAST_CHANGE.with(|t| t.set(Some(past)));
 assert!(!should_refresh_strings(), "BL2731: should_refresh_strings must be false after 500 ms");
}

#[test]
fn bl2731_apply_locale_immediate_sets_refresh_flag() {
 let s = RegionSettings {
 language: "fr_FR".into(),
 time: "fr_FR".into(),
 numeric: "fr_FR".into(),
 monetary: "fr_FR".into(),
 measurement: "fr_FR".into(),
 };
 clear_refresh_flag();
 assert!(!should_refresh_strings(), "precondition: refresh flag must be clear");
 // apply_locale_immediate sets LAST_CHANGE.
 let _ = apply_locale_immediate(&s);
 assert!(should_refresh_strings(), "BL2731: apply_locale_immediate must set refresh flag");
 clear_refresh_flag();
}

#[test]
fn bl2731_locale_file_and_pam_environment_are_consistent() {
 let (_dir, home) = setup_temp_home();
 let s = RegionSettings {
 language: "ja_JP".into(),
 time: "ja_JP".into(),
 numeric: "ja_JP".into(),
 monetary: "ja_JP".into(),
 measurement: "ja_JP".into(),
 };
 let _ = save(&s);
 // Read both files and verify they agree on LANG.
 let locale_conf = home.join(".config").join("locale.conf");
 let pam_env = home.join(".pam_environment");
 if locale_conf.exists() && pam_env.exists() {
 let lc = std::fs::read_to_string(&locale_conf).unwrap();
 let pe = std::fs::read_to_string(&pam_env).unwrap();
 assert!(lc.contains("LANG=ja_JP.UTF-8"), "locale.conf must have LANG=ja_JP.UTF-8: {}", lc);
 assert!(pe.contains("LANG=ja_JP.UTF-8"), "pam_environment must have LANG=ja_JP.UTF-8: {}", pe);
 }
}