/// BL2519: Region & Language pane shows input method framework status (IBus/Fcitx) with active
/// engine indicator; adding a language installs missing locale packages via PackageKit with progress.
/// Test: add Japanese input method, verify ibus-mozc installs and engine appears in active list.
use super::*;

/// BL2519 part 1: ImFramework detection returns a valid variant and label.
#[test]
fn bl2519_im_framework_detect_returns_valid_label() {
 let fw = ImFramework::detect();
 let label = fw.label();
 assert!(
 matches!(label, "IBus" | "Fcitx" | "None"),
 "BL2519: framework label must be IBus, Fcitx or None, got '{label}'"
 );
}

/// BL2519 part 2: parse_ibus_engines correctly parses `ibus list-engine` output format.
#[test]
fn bl2519_parse_ibus_engines_extracts_engine_entries() {
 let sample_output = "\
language: Japanese
===
mozc-jp : Japanese - Mozc
anthy : Japanese - Anthy
skk : Japanese - SKK
";
 let engines = parse_ibus_engines(sample_output);
 assert_eq!(engines.len(), 3, "BL2519: must parse 3 engines from sample output");
 assert_eq!(engines[0].id, "mozc-jp");
 assert_eq!(engines[0].name, "Japanese - Mozc");
 assert_eq!(engines[0].framework, ImFramework::IBus);
 assert_eq!(engines[1].id, "anthy");
 assert_eq!(engines[2].id, "skk");
}

/// BL2519 part 3: parse_ibus_engines handles empty/malformed input gracefully.
#[test]
fn bl2519_parse_ibus_engines_handles_empty_input() {
 assert!(parse_ibus_engines("").is_empty(), "BL2519: empty input must produce no engines");
 assert!(parse_ibus_engines("garbage line\n").is_empty(), "BL2519: malformed lines must be skipped");
 // Lines without colon separator are skipped.
 let partial = "mozc-jp\nanthy : Japanese - Anthy\n";
 let engines = parse_ibus_engines(partial);
 assert_eq!(engines.len(), 1, "BL2519: only well-formed lines produce engines");
 assert_eq!(engines[0].id, "anthy");
}

/// BL2519 part 4: locale_packages_for_language returns correct packages for Japanese.
#[test]
fn bl2519_locale_packages_for_japanese_includes_ibus_mozc() {
 let pkgs = locale_packages_for_language("ja_JP");
 assert!(
 pkgs.contains(&"locales".to_string()),
 "BL2519: Japanese must include 'locales' package"
 );
 assert!(
 pkgs.contains(&"ibus-mozc".to_string()),
 "BL2519: Japanese must include 'ibus-mozc' package, got {:?}",
 pkgs
 );
 assert!(
 pkgs.contains(&"fonts-noto-cjk".to_string()),
 "BL2519: Japanese must include CJK fonts, got {:?}",
 pkgs
 );
}

/// BL2519 part 5: locale_packages_for_language returns base packages for unknown languages.
#[test]
fn bl2519_locale_packages_for_unknown_language_returns_base_only() {
 let pkgs = locale_packages_for_language("xx_YY");
 assert_eq!(pkgs, vec!["locales"], "BL2519: unknown language must return only 'locales'");
}

/// BL2519 part 6: install_locale_packages succeeds in simulated mode and returns package count.
#[test]
fn bl2519_install_locale_packages_simulated_mode_succeeds() {
 crate::tenv::set_var("SANKASI_SIMULATE_INSTALL", "1");
 let result = install_locale_packages(&["ibus-mozc".into(), "fonts-noto-cjk".into()]);
 crate::tenv::remove_var("SANKASI_SIMULATE_INSTALL");
 assert!(result.is_ok(), "BL2519: simulated install must succeed");
 assert_eq!(result.unwrap(), 2, "BL2519: simulated install must return correct package count");
}

/// BL2519 part 7: install_locale_packages with empty list returns Ok(0).
#[test]
fn bl2519_install_locale_packages_empty_list_returns_zero() {
 let result = install_locale_packages(&[]);
 assert_eq!(result, Ok(0), "BL2519: empty package list must return Ok(0)");
}

/// BL2519 part 8: ImEngine struct carries correct framework association.
#[test]
fn bl2519_im_engine_carries_framework_association() {
 let engine = ImEngine {
 id: "mozc-jp".into(),
 name: "Japanese - Mozc".into(),
 framework: ImFramework::IBus,
 };
 assert_eq!(engine.framework, ImFramework::IBus);
 assert_eq!(engine.id, "mozc-jp");

 let fcitx_engine = ImEngine {
 id: "pinyin".into(),
 name: "Chinese - Pinyin".into(),
 framework: ImFramework::Fcitx,
 };
 assert_eq!(fcitx_engine.framework, ImFramework::Fcitx);
}

/// BL2519 part 9: locale_packages_for_language handles Chinese and Korean correctly.
#[test]
fn bl2519_locale_packages_for_cjk_languages() {
 let zh_pkgs = locale_packages_for_language("zh_CN");
 assert!(zh_pkgs.contains(&"ibus-libpinyin".into()), "BL2519: Chinese must include ibus-libpinyin");
 assert!(zh_pkgs.contains(&"fonts-noto-cjk".into()), "BL2519: Chinese must include CJK fonts");

 let ko_pkgs = locale_packages_for_language("ko_KR");
 assert!(ko_pkgs.contains(&"ibus-hangul".into()), "BL2519: Korean must include ibus-hangul");
 assert!(ko_pkgs.contains(&"fonts-noto-cjk".into()), "BL2519: Korean must include CJK fonts");
}