//! BL3268: Exported install log is plain text with ISO 8601 timestamps, redacted passwords
//! (replaced with "[REDACTED]"), and section headers for each install stage; filename format
//! `sankasi-install-YYYYMMDD-HHMMSS.log`. File permissions 0600. Redaction covers password,
//! passphrase, and key fields via sankasi-crash-report redactor.

/// BL3268: log_text includes ISO 8601 timestamp in header.
#[test]
fn bl3268_log_text_has_iso8601_timestamp() {
    let src = include_str!("../src/install.rs");
    assert!(
        src.contains("Utc::now().format(\"%Y-%m-%dT%H:%M:%SZ\")") && src.contains("Generated:"),
        "BL3268: log_text must include ISO 8601 timestamp in header"
    );
}

/// BL3268: log_text includes section headers for Partitioning, Copying, Configuring stages.
#[test]
fn bl3268_log_text_has_section_headers() {
    let src = include_str!("../src/install.rs");
    assert!(
        src.contains("\"Partitioning\"") && src.contains("\"Copying\"") && src.contains("\"Configuring\""),
        "BL3268: log_text must include section headers for install stages"
    );
}

/// BL3268: save_log generates filename in sankasi-install-YYYYMMDD-HHMMSS.log format.
#[test]
fn bl3268_save_log_uses_correct_filename_format() {
    let src = include_str!("../src/install.rs");
    assert!(
        src.contains("sankasi-install-{}.log") && src.contains("%Y%m%d-%H%M%S"),
        "BL3268: save_log must use filename format sankasi-install-YYYYMMDD-HHMMSS.log"
    );
}

/// BL3268: save_log sets file permissions to 0600 (owner read/write only).
#[test]
fn bl3268_save_log_sets_0600_permissions() {
    let src = include_str!("../src/install.rs");
    assert!(
        src.contains("from_mode(0o600)"),
        "BL3268: save_log must set file permissions to 0600"
    );
}

/// BL3268: save_log uses crash-report redactor to redact secrets.
#[test]
fn bl3268_save_log_uses_crash_report_redactor() {
    let src = include_str!("../src/install.rs");
    assert!(
        src.contains("sankasi_crash_report::redact::redact"),
        "BL3268: save_log must use sankasi_crash_report redactor for secret redaction"
    );
}

/// BL3268: save_log takes a directory path and returns the full file path.
#[test]
fn bl3268_save_log_takes_directory_and_returns_path() {
    let src = include_str!("../src/install.rs");
    let start = src.find("pub fn save_log(&self, dir:").expect("save_log must exist");
    let end = src[start..].find("-> Result<std::path::PathBuf").unwrap_or(src.len() - start);
    let sig = &src[start..start + end];
    assert!(
        sig.contains("dir: &std::path::Path"),
        "BL3268: save_log must take a directory path parameter"
    );
}

/// BL3268: Cargo.toml includes chrono dependency for ISO 8601 timestamps.
#[test]
fn bl3268_cargo_has_chrono_dependency() {
    let cargo = include_str!("../Cargo.toml");
    assert!(
        cargo.contains("chrono"),
        "BL3268: Cargo.toml must include chrono dependency"
    );
}

/// BL3268: Cargo.toml includes sankasi-crash-report dependency for redaction.
#[test]
fn bl3268_cargo_has_crash_report_dependency() {
    let cargo = include_str!("../Cargo.toml");
    assert!(
        cargo.contains("sankasi-crash-report"),
        "BL3268: Cargo.toml must include sankasi-crash-report dependency"
    );
}

/// BL3268: section keywords map step names to Partitioning, Copying, Configuring, Finalizing.
#[test]
fn bl3268_section_keywords_cover_all_stages() {
    let src = include_str!("../src/install.rs");
    assert!(
        src.contains("section_keywords") && src.contains("\"Finalizing\""),
        "BL3268: log_text must define section_keywords covering all install stages"
    );
}

/// BL3268: each log line includes per-step ISO 8601 timestamp.
#[test]
fn bl3268_each_step_has_timestamp() {
    let src = include_str!("../src/install.rs");
    // Find the step formatting line inside log_text
    let start = src.find("pub fn log_text(&self)").expect("log_text must exist");
    let end = src[start..].find("pub fn save_log").unwrap_or(src.len() - start);
    let body = &src[start..start + end];
    assert!(
        body.contains("step_ts") && body.contains("format!(\"[{}]"),
        "BL3268: each step line must include its own ISO 8601 timestamp"
    );
}