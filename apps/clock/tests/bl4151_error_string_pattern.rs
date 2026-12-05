//! BL4151 (ux-apps/clock, P2): error strings in the clock validator must match
//! the "{Problem}. {Action}." pattern per docs/design/ux-audit-apps-2dec.md.

/// BL4151: the time validation error uses "{Problem}. {Action}." format.
#[test]
fn bl4151_time_error_matches_problem_action_pattern() {
    let src = include_str!("../src/ui.rs");
    // Find the error assignment in the save handler validation block.
    let save_block = src.find("\"save\" =>")
        .expect("BL4151: save handler must exist in ui.rs");
    let block_end = src[save_block..].find("e.error = None")
        .map(|i| save_block + i)
        .expect("BL4151: e.error = None must exist after save handler");
    let block = &src[save_block..block_end];

    // The error string must contain a period-separated problem and action.
    assert!(
        block.contains("is not a valid time. Choose"),
        "BL4151: error must use '{{Problem}}. {{Action}}.' pattern"
    );
    // Must end with a period (the action sentence terminates).
    assert!(
        block.contains("23:59.\""),
        "BL4151: error action must end with a period"
    );
}

/// BL4151: no error strings use the old colon-separated format.
#[test]
fn bl4151_no_colon_separated_error_format() {
    let src = include_str!("../src/ui.rs");
    // The old format was "Invalid time: ..." — must not appear in error assignments.
    let error_assignments: Vec<&str> = src.lines()
        .filter(|l| l.contains("e.error = Some"))
        .collect();
    for line in &error_assignments {
        assert!(
            !line.contains("Invalid time:"),
            "BL4151: old colon-separated error format must be removed: {line}"
        );
    }
}

/// BL4151: all error strings in the validator end with a period.
#[test]
fn bl4151_all_errors_end_with_period() {
    let src = include_str!("../src/ui.rs");
    let error_lines: Vec<&str> = src.lines()
        .filter(|l| l.contains("e.error = Some"))
        .collect();
    assert!(!error_lines.is_empty(), "BL4151: at least one error assignment must exist");
    for line in &error_lines {
        // Extract the string literal content between the outermost quotes.
        if let Some(start) = line.find('"') {
            if let Some(end) = line.rfind('"') {
                let content = &line[start+1..end];
                assert!(
                    content.ends_with('.'),
                    "BL4151: error string must end with period: {content}"
                );
            }
        }
    }
}