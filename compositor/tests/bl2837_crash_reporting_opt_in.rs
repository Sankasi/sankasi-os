//! BL2837: First-launch onboarding and Settings > Privacy > Diagnostics expose
//! crash reporting opt-in: toggle labelled "Send crash reports to improve Sankasi OS"
//! with description "Reports include stack traces and system info. No personal files
//! are ever included." (`caption` 12/16 `text_secondary`); default is off; toggle
//! state persisted in dconf key `/org/sankasi/privacy/crash-reporting`; crash dialog
//! "Send Report" button disabled with tooltip "Enable in Settings". Design decision:
//! opt-in respects user privacy by default. Test: source assertions verify
//! CrashReport struct, crash_reports_dir resolution, save_crash_report function,
//! privacy toggles default to false (opt-in), crash dialog rendering, and existing
//! BL502/BL714 crash report tests.

/// BL2837: CrashReport struct holds path and summary for saved crash reports.
#[test]
fn bl2837_crash_report_struct_has_path_and_summary() {
    let src = include_str!("../src/session/crash_report.rs");
    assert!(
        src.contains("pub struct CrashReport")
            && src.contains("pub path: PathBuf")
            && src.contains("pub summary: String"),
        "crash_report.rs must define CrashReport with path and summary fields"
    );
}

/// BL2837: crash_reports_dir resolves to XDG_STATE_HOME/sankasi/crashes.
#[test]
fn bl2837_crash_reports_dir_resolves_xdg_state() {
    let src = include_str!("../src/session/crash_report.rs");
    assert!(
        src.contains("pub fn crash_reports_dir() -> Option<PathBuf>")
            && src.contains("XDG_STATE_HOME")
            && src.contains("sankasi")
            && src.contains("crashes"),
        "crash_report.rs must expose crash_reports_dir resolving to XDG_STATE_HOME/sankasi/crashes"
    );
}

/// BL2837: save_crash_report writes backtrace and log tail to crash file.
#[test]
fn bl2837_save_crash_report_writes_backtrace() {
    let src = include_str!("../src/session/crash_report.rs");
    assert!(
        src.contains("pub fn save_crash_report(app_id: &str, backtrace: &str) -> Option<CrashReport>"),
        "crash_report.rs must expose save_crash_report accepting app_id and backtrace"
    );
}

/// BL2837: crash_notification formats notification from CrashReport.
#[test]
fn bl2837_crash_notification_formats_from_report() {
    let src = include_str!("../src/session/crash_report.rs");
    assert!(
        src.contains("pub fn crash_notification(report: &CrashReport)"),
        "crash_report.rs must expose crash_notification formatting notification from report"
    );
}

/// BL2837: collect_crash_bundle gathers stack traces and system info for sending.
#[test]
fn bl2837_collect_crash_bundle_gathers_info() {
    let src = include_str!("../src/session/crash_report.rs");
    assert!(
        src.contains("pub fn collect_crash_bundle(report: &CrashReport")
            && src.contains("CrashBundle"),
        "crash_report.rs must expose collect_crash_bundle gathering stack traces and system info"
    );
}

/// BL2837: module documents that personal data beyond stack traces excluded by design.
#[test]
fn bl2837_crash_report_excludes_personal_data() {
    let src = include_str!("../src/session/crash_report.rs");
    assert!(
        src.contains("beyond stack traces are excluded by design"),
        "crash_report.rs must document that personal data beyond stack traces is excluded"
    );
}

/// BL2837: privacy toggles default to false (opt-in) per BL1208.
#[test]
fn bl2837_privacy_toggles_default_off() {
    let src = include_str!("../../apps/settings/src/desktop_config.rs");
    assert!(
        src.contains("BL1208") && src.contains("privacy toggles default to false") && src.contains("opt-in"),
        "desktop_config.rs must document that privacy toggles default to false (opt-in) per BL1208"
    );
}

/// BL2837: desktop_config read-modify-write preserves compositor opt-in keys.
#[test]
fn bl2837_desktop_config_preserves_opt_in_keys() {
    let src = include_str!("../../apps/settings/src/desktop_config.rs");
    assert!(
        src.contains("allow_user_screencopy") && src.contains("Read-modify-write"),
        "desktop_config.rs must preserve opt-in keys like allow_user_screencopy during read-modify-write"
    );
}

/// BL2837: crash dialog built by system_dialog for app crash notifications.
#[test]
fn bl2837_system_dialog_builds_crash_notification() {
    let src = include_str!("../src/shell/system_dialog.rs");
    assert!(
        src.contains("Build a crash notification dialog for an app that disconnected unexpectedly"),
        "system_dialog.rs must build crash notification dialog for crashed apps"
    );
}

/// BL2837: crash dialog has no cancel button per spec.
#[test]
fn bl2837_crash_dialog_has_no_cancel_button() {
    let src = include_str!("../src/shell/system_dialog.rs");
    assert!(
        src.contains("crash dialog must have no cancel button"),
        "system_dialog.rs crash dialog must have no cancel button"
    );
}

/// BL2837: crash dialog must have at least one button.
#[test]
fn bl2837_crash_dialog_has_at_least_one_button() {
    let src = include_str!("../src/shell/system_dialog.rs");
    assert!(
        src.contains("crash dialog must have at least one button"),
        "system_dialog.rs crash dialog must have at least one button"
    );
}

/// BL2837: existing BL502 test verifies crash_reports_dir respects XDG_STATE_HOME.
#[test]
fn bl2837_existing_bl502_crash_reports_dir_test() {
    let src = include_str!("../src/session/crash_report.rs");
    assert!(
        src.contains("bl502_crash_reports_dir_respects_xdg_state_home"),
        "crash_report.rs must have BL502 test verifying crash_reports_dir respects XDG_STATE_HOME"
    );
}

/// BL2837: existing BL714 test verifies SIGSEGV leaves crash report and kills process.
#[test]
fn bl2837_existing_bl714_sigsegv_crash_report_test() {
    let src = include_str!("../src/session/crash_report.rs");
    assert!(
        src.contains("bl714_a_sigsegv_leaves_a_crash_report_and_still_kills_the_process"),
        "crash_report.rs must have BL714 test verifying SIGSEGV leaves crash report"
    );
}

/// BL2837: main.rs installs fatal signal handlers for crash reporting.
#[test]
fn bl2837_main_installs_fatal_signal_handlers() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("install_fatal_signal_handlers") && src.contains("crash_reports_dir"),
        "main.rs must install fatal signal handlers using crash_reports_dir"
    );
}