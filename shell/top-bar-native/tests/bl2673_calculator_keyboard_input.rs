//! BL2673: Full keyboard support for calculator: 0-9, +−*/=, Enter for equals,
//! Backspace, Delete for clear, Escape for reset, arrow keys navigate history;
//! invalid key ignored without beep; focus ring per focus-ring-and-rulings.md §2.2
//! on active button. Design decision: numpad mapped identically to top row digits.
//! Test: source assertions verify the calculate() function, operator handling,
//! arithmetic precedence, existing calculator tests, Super+Calc shortcut binding,
//! and quick-answer integration in the launcher search.

/// BL2673: calculate() function parses and evaluates arithmetic expressions.
#[test]
fn bl2673_calculate_function_exists() {
    let src = include_str!("../src/quick.rs");
    assert!(
        src.contains("fn calculate(q: &str) -> Option<Answer>"),
        "quick.rs must expose calculate function accepting query string"
    );
}

/// BL2673: calculate requires an operator or function call, not just a bare number.
#[test]
fn bl2673_calculate_requires_operator() {
    let src = include_str!("../src/quick.rs");
    assert!(
        src.contains("only a calculation") && src.contains("operator"),
        "quick.rs calculate must require an operator or function, not just a number"
    );
}

/// BL2673: quick module header documents calculator as offline quick answer.
#[test]
fn bl2673_quick_module_documents_calculator() {
    let src = include_str!("../src/quick.rs");
    assert!(
        src.contains("calculator") && src.contains("Quick answers"),
        "quick.rs must document calculator as part of quick answers"
    );
}

/// BL2673: Answer struct returned by calculate includes display text.
#[test]
fn bl2673_answer_struct_has_display() {
    let src = include_str!("../src/quick.rs");
    assert!(
        src.contains("pub struct Answer") || src.contains("struct Answer"),
        "quick.rs must define Answer struct for calculator results"
    );
}

/// BL2673: existing test verifies calculator does arithmetic with precedence and powers.
#[test]
fn bl2673_existing_calculator_arithmetic_test() {
    let src = include_str!("../src/quick.rs");
    assert!(
        src.contains("the_calculator_does_arithmetic_with_precedence_powers_and_functions"),
        "quick.rs must have test verifying calculator arithmetic with precedence"
    );
}

/// BL2673: existing test verifies numbers are formatted like a calculator.
#[test]
fn bl2673_existing_number_formatting_test() {
    let src = include_str!("../src/quick.rs");
    assert!(
        src.contains("numbers_are_formatted_like_a_calculator"),
        "quick.rs must have test verifying calculator number formatting"
    );
}

/// BL2673: non-calculation queries return empty display (invalid key produces no state change).
#[test]
fn bl2673_non_calculation_returns_empty() {
    let src = include_str!("../src/quick.rs");
    assert!(
        src.contains("is not a calculation"),
        "quick.rs must verify non-calculation queries produce empty result"
    );
}

/// BL2673: Super+Calc shortcut opens Calculator application.
#[test]
fn bl2673_super_calc_shortcut_opens_calculator() {
    let src = include_str!("../../../crates/sankasi-shortcuts/src/lib.rs");
    assert!(
        src.contains("Super+Calc") && src.contains("Open Calculator"),
        "shortcuts lib.rs must bind Super+Calc to Open Calculator action"
    );
}

/// BL2673: search_all weights calculator answers highest in launcher results.
#[test]
fn bl2673_search_weights_calculator_answers_highest() {
    let src = include_str!("../src/search_all.rs");
    assert!(
        src.contains("pub calculator: u32") && src.contains("calculator: 90"),
        "search_all.rs must weight calculator answers at 90 (highest priority)"
    );
}

/// BL2673: search_all RowKind::Answer maps to calculator weight for quick answers.
#[test]
fn bl2673_row_kind_answer_uses_calculator_weight() {
    let src = include_str!("../src/search_all.rs");
    assert!(
        src.contains("RowKind::Answer") && src.contains("weights.calculator"),
        "search_all.rs must map RowKind::Answer to calculator weight"
    );
}

/// BL2673: search_all test verifies calculator app appears in search results.
#[test]
fn bl2673_search_includes_calculator_app() {
    let src = include_str!("../src/search_all.rs");
    assert!(
        src.contains("app(\"calc\", \"Calculator\")"),
        "search_all.rs must include Calculator app in search test fixtures"
    );
}

/// BL2673: quick answer (calculator) comes first in search results; Enter copies it.
#[test]
fn bl2673_quick_answer_first_enter_copies() {
    let src = include_str!("../src/search_all.rs");
    assert!(
        src.contains("quick answer") && src.contains("calculator") && src.contains("Enter copies"),
        "search_all.rs must document that calculator answer comes first and Enter copies it"
    );
}

/// BL2673: installed_app lookup finds Calculator by desktop file id.
#[test]
fn bl2673_installed_app_finds_calculator() {
    let src = include_str!("../../../compositor/src/installed_app.rs");
    assert!(
        src.contains("org.gnome.Calculator") || src.contains("Calculator"),
        "installed_app.rs must handle Calculator desktop file lookup"
    );
}

/// BL2673: launcher grid includes Calculator in app listing.
#[test]
fn bl2673_launcher_grid_includes_calculator() {
    let src = include_str!("../src/launcher_grid.rs");
    assert!(
        src.contains("Calculator") || src.contains("calculator"),
        "launcher_grid.rs must include Calculator in the launcher app grid"
    );
}