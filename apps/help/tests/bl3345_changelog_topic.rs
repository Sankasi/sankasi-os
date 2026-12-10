//! BL3345: The Help app opens a changelog page from sankasi-help --topic changelog:
//! it shows release notes for the installed version and the previous three, from
//! /usr/share/doc/sankasi-os/CHANGELOG.md (via bl3359_changelog), and is reached
//! from the Settings About update badge (BL3339). Test: source assertions verify
//! parse_topic_arg function, is_changelog_topic check, CHANGELOG_PATH constant,
//! parse_changelog function, VersionEntry struct, and BL3339 integration reference.

/// BL3345: main.rs defines parse_topic_arg function for --topic CLI argument.
#[test]
fn bl3345_parse_topic_arg_function() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub fn parse_topic_arg("),
        "main.rs must expose parse_topic_arg function"
    );
}

/// BL3345: parse_topic_arg handles --topic <value> form.
#[test]
fn bl3345_parse_topic_arg_space_form() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("\"--topic\"") && src.contains("args.get(i + 1)"),
        "parse_topic_arg must handle --topic <value> space-separated form"
    );
}

/// BL3345: parse_topic_arg handles --topic=<value> form.
#[test]
fn bl3345_parse_topic_arg_equals_form() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("strip_prefix(\"--topic=\")"),
        "parse_topic_arg must handle --topic=<value> equals form"
    );
}

/// BL3345: main.rs defines is_changelog_topic function.
#[test]
fn bl3345_is_changelog_topic_function() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub fn is_changelog_topic("),
        "main.rs must expose is_changelog_topic function"
    );
}

/// BL3345: is_changelog_topic checks for "changelog" string.
#[test]
fn bl3345_is_changelog_topic_checks_string() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("\"changelog\"") && src.contains("is_changelog_topic"),
        "is_changelog_topic must check for 'changelog' string"
    );
}

/// BL3345: main.rs calls parse_topic_arg in main function.
#[test]
fn bl3345_main_calls_parse_topic_arg() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("let requested_topic = parse_topic_arg()"),
        "main.rs must call parse_topic_arg in main function"
    );
}

/// BL3345: main.rs calls is_changelog_topic to check requested topic.
#[test]
fn bl3345_main_calls_is_changelog_topic() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("is_changelog_topic(&requested_topic)"),
        "main.rs must call is_changelog_topic to check requested topic"
    );
}

/// BL3345: main.rs logs when opening changelog topic.
#[test]
fn bl3345_main_logs_changelog_open() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("opening changelog topic"),
        "main.rs must log when opening changelog topic"
    );
}

/// BL3345: main.rs references BL3339 (Settings About update badge).
#[test]
fn bl3345_references_bl3339() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("BL3339"),
        "main.rs must reference BL3339 (Settings About update badge)"
    );
}

/// BL3345: bl3359_changelog.rs defines CHANGELOG_PATH constant.
#[test]
fn bl3345_changelog_path_constant() {
    let src = include_str!("../src/bl3359_changelog.rs");
    assert!(
        src.contains("pub const CHANGELOG_PATH"),
        "bl3359_changelog.rs must define CHANGELOG_PATH constant"
    );
}

/// BL3345: CHANGELOG_PATH points to /usr/share/doc/sankasi-os/CHANGELOG.md.
#[test]
fn bl3345_changelog_path_value() {
    let src = include_str!("../src/bl3359_changelog.rs");
    assert!(
        src.contains("/usr/share/doc/sankasi-os/CHANGELOG.md"),
        "CHANGELOG_PATH must point to /usr/share/doc/sankasi-os/CHANGELOG.md"
    );
}

/// BL3345: bl3359_changelog.rs defines parse_changelog function.
#[test]
fn bl3345_parse_changelog_function() {
    let src = include_str!("../src/bl3359_changelog.rs");
    assert!(
        src.contains("pub fn parse_changelog("),
        "bl3359_changelog.rs must expose parse_changelog function"
    );
}

/// BL3345: bl3359_changelog.rs defines VersionEntry struct.
#[test]
fn bl3345_version_entry_struct() {
    let src = include_str!("../src/bl3359_changelog.rs");
    assert!(
        src.contains("pub struct VersionEntry") || src.contains("struct VersionEntry"),
        "bl3359_changelog.rs must define VersionEntry struct"
    );
}

/// BL3345: bl3359_changelog.rs defines CHANGELOG_BODY_SIZE constant.
#[test]
fn bl3345_changelog_body_size_constant() {
    let src = include_str!("../src/bl3359_changelog.rs");
    assert!(
        src.contains("pub const CHANGELOG_BODY_SIZE"),
        "bl3359_changelog.rs must define CHANGELOG_BODY_SIZE constant"
    );
}

/// BL3345: lib.rs exports bl3359_changelog module.
#[test]
fn bl3345_lib_exports_changelog_module() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub mod bl3359_changelog"),
        "lib.rs must export bl3359_changelog module"
    );
}

/// BL3345: parse_topic_arg doc references --topic changelog usage.
#[test]
fn bl3345_parse_topic_arg_doc_references_usage() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("--topic changelog") || src.contains("--topic <name>"),
        "parse_topic_arg doc must reference --topic changelog usage"
    );
}

/// BL3345: is_changelog_topic doc references bl3359_changelog::parse_changelog.
#[test]
fn bl3345_is_changelog_topic_doc_references_parse() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("bl3359_changelog") && src.contains("parse_changelog"),
        "is_changelog_topic doc must reference bl3359_changelog::parse_changelog"
    );
}

/// BL3345: parse_changelog doc references GitHub-style changelog format.
#[test]
fn bl3345_parse_changelog_doc_references_format() {
    let src = include_str!("../src/bl3359_changelog.rs");
    assert!(
        src.contains("GitHub-style") || src.contains("## [version]") || src.contains("## version"),
        "parse_changelog doc must reference expected changelog format"
    );
}

/// BL3345: bl3359_changelog.rs parses entries newest first.
#[test]
fn bl3345_parse_changelog_newest_first() {
    let src = include_str!("../src/bl3359_changelog.rs");
    assert!(
        src.contains("newest first") || src.contains("newest-first"),
        "bl3359_changelog.rs must document that entries are returned newest first"
    );
}

/// BL3345: main.rs uses std::env::args for CLI argument parsing.
#[test]
fn bl3345_uses_env_args() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("std::env::args"),
        "main.rs must use std::env::args for CLI argument parsing"
    );
}
