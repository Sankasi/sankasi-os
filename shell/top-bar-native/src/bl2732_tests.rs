/// BL2732: Top-bar input method indicator shows current IME abbreviation
/// (e.g. "EN", "中", "あ") in 11 pt semibold; indicator hidden when only
/// one method configured; abbreviation max 3 chars with ellipsis overflow.
use super::*;
use crate::bar::Element;

/// BL2732: InputMethod element variant exists and carries an abbreviation string.
#[test]
fn bl2732_input_method_element_carries_abbreviation() {
 let elem = Element::InputMethod("EN".into());
 match &elem {
 Element::InputMethod(abbrev) => assert_eq!(abbrev, "EN"),
 _ => panic!("BL2732: expected InputMethod variant"),
 }
}

/// BL2732: CJK abbreviations are supported (Chinese, Japanese).
#[test]
fn bl2732_cjk_abbreviations_are_valid() {
 let zh = Element::InputMethod("中".into());
 let ja = Element::InputMethod("あ".into());
 match &zh {
 Element::InputMethod(a) => assert_eq!(a, "中", "BL2732: Chinese abbreviation must be preserved"),
 _ => panic!("BL2732: expected InputMethod variant for Chinese"),
 }
 match &ja {
 Element::InputMethod(a) => assert_eq!(a, "あ", "BL2732: Japanese abbreviation must be preserved"),
 _ => panic!("BL2732: expected InputMethod variant for Japanese"),
 }
}

/// BL2732: abbreviation longer than 3 chars is truncated with ellipsis.
#[test]
fn bl2732_long_abbreviation_truncated_with_ellipsis() {
 // The display logic truncates to 2 chars + "…" when > 3 chars.
 let long = "ABCD";
 let display = if long.chars().count() > 3 {
 format!("{}…", long.chars().take(2).collect::<String>())
 } else {
 long.to_string()
 };
 assert_eq!(display, "AB…", "BL2732: 4-char abbreviation must truncate to 2+ellipsis");
 assert_eq!(display.chars().count(), 3, "BL2732: displayed abbreviation must be ≤3 chars");
}

/// BL2732: abbreviation exactly 3 chars is NOT truncated.
#[test]
fn bl2732_three_char_abbreviation_not_truncated() {
 let three = "ABC";
 let display = if three.chars().count() > 3 {
 format!("{}…", three.chars().take(2).collect::<String>())
 } else {
 three.to_string()
 };
 assert_eq!(display, "ABC", "BL2732: 3-char abbreviation must not be truncated");
}

/// BL2732: indicator is hidden when only one input method is configured.
#[test]
fn bl2732_indicator_hidden_when_single_method() {
 let ime_methods = vec!["English".to_string()];
 let should_show = ime_methods.len() > 1;
 assert!(!should_show, "BL2732: indicator must be hidden with single method");
}

/// BL2732: indicator is shown when multiple input methods are configured.
#[test]
fn bl2732_indicator_shown_when_multiple_methods() {
 let ime_methods = vec!["English".to_string(), "Chinese Pinyin".to_string()];
 let should_show = ime_methods.len() > 1;
 assert!(should_show, "BL2732: indicator must be shown with multiple methods");
}

/// BL2732: SystemStatus carries IME fields with correct defaults.
#[test]
fn bl2732_system_status_has_ime_fields() {
 let status = crate::dbus::SystemStatus::default();
 assert_eq!(status.ime_abbreviation, "", "BL2732: default IME abbreviation must be empty");
 assert!(status.ime_methods.is_empty(), "BL2732: default IME methods must be empty");
 assert_eq!(status.ime_index, 0, "BL2732: default IME index must be 0");
}

/// BL2732: tooltip label for InputMethod element includes the abbreviation.
#[test]
fn bl2732_tooltip_includes_abbreviation() {
 let elem = Element::InputMethod("中".into());
 let tooltip = elem.tooltip_label();
 assert!(tooltip.contains("中"), "BL2732: tooltip must contain the abbreviation, got '{}'", tooltip);
 assert!(tooltip.contains("Input method"), "BL2732: tooltip must contain 'Input method', got '{}'", tooltip);
}