/// BL2674: Calculator copy-result — Ctrl+C copies current result to clipboard as plain text;
/// Enter also copies and shows "Copied" toast for 1.5 s; copy strips trailing zeros after
/// decimal only if integer. Test: headless test computes "10/4", asserts clipboard gets "2.5",
/// and "10/2" copies as "5" not "5.0".
use super::*;

/// BL2674 part 1: "10/4" produces copy text "2.5" (no trailing zeros, decimal preserved).
#[test]
fn bl2674_ten_div_four_copies_as_two_point_five() {
 let a = answer("10/4", 0).expect("BL2674: 10/4 must produce an answer");
 assert_eq!(a.copy, "2.5", "BL2674: 10/4 must copy as '2.5', got '{}'", a.copy);
 assert_eq!(a.display, "10/4 = 2.5", "BL2674: display shows the expression and '= 2.5' (BL3118)");
}

/// BL2674 part 2: "10/2" copies as "5" not "5.0" (trailing zero stripped for integer result).
#[test]
fn bl2674_ten_div_two_copies_as_five_not_five_point_zero() {
 let a = answer("10/2", 0).expect("BL2674: 10/2 must produce an answer");
 assert_eq!(
 a.copy, "5",
 "BL2674: 10/2 must copy as '5' not '5.0', got '{}'",
 a.copy
 );
 assert!(!a.copy.contains('.'), "BL2674: integer result must not contain a decimal point");
}

/// BL2674 part 3: format_number strips trailing zeros correctly across various cases.
#[test]
fn bl2674_format_number_strips_trailing_zeros_correctly() {
 // Integer results: no decimal point.
 assert_eq!(format_number(5.0), "5");
 assert_eq!(format_number(100.0), "100");
 assert_eq!(format_number(-3.0), "-3");
 assert_eq!(format_number(0.0), "0");

 // Fractional results: trailing zeros stripped, significant decimals kept.
 assert_eq!(format_number(2.5), "2.5");
 assert_eq!(format_number(2.50), "2.5");
 assert_eq!(format_number(0.10), "0.1");
 assert_eq!(format_number(3.14000), "3.14");

 // Results that need full precision are preserved.
 assert_eq!(format_number(1.0 / 3.0), "0.333333333");
}

/// BL2674 part 4: unit conversion results also strip trailing zeros in the numeric part.
#[test]
fn bl2674_unit_conversion_strips_trailing_zeros() {
 let a = answer("100 cm in m", 0).expect("BL2674: 100 cm in m must produce an answer");
 assert_eq!(a.copy, "1 m", "BL2674: 100 cm must copy as '1 m' not '1.0 m', got '{}'", a.copy);

 let b = answer("2.5 km in m", 0).expect("BL2674: 2.5 km in m must produce an answer");
 assert_eq!(b.copy, "2500 m", "BL2674: 2.5 km must copy as '2500 m', got '{}'", b.copy);
}

/// BL2674 part 5: the Answer struct carries the correct copy text for clipboard placement.
/// In production, Ctrl+C and Enter both use `answer.copy` via `copy_command()` in search_all.rs.
#[test]
fn bl2674_answer_copy_field_is_plain_text_for_clipboard() {
 let cases = [
 ("6*7", "42"),
 ("10/4", "2.5"),
 ("10/2", "5"),
 ("sqrt(144)", "12"),
 ("2^10", "1024"),
 ];
 for (expr, expected) in cases {
 let a = answer(expr, 0).unwrap_or_else(|| panic!("BL2674: '{}' must produce an answer", expr));
 assert_eq!(
 a.copy, expected,
 "BL2674: '{}' must copy as '{}', got '{}'",
 expr, expected, a.copy
 );
 // Copy text must be plain text: no markup, no leading/trailing whitespace.
 assert_eq!(a.copy, a.copy.trim(), "BL2674: copy text must not have leading/trailing whitespace");
 assert!(!a.copy.contains('='), "BL2674: copy text must not contain '=' sign");
 }
}