//! BL3532: Greeter software-mode render budget. When the compositor draws on the CPU (no DRM
//! device), the first drawn frame must appear within 500 ms. The boot fade (220 ms) is a
//! separate visual transition after the first frame and does NOT count toward this budget.

/// BL3532: SOFTWARE_BUDGET_MS constant is 500 ms for software mode.
#[test]
fn bl3532_software_budget_is_500ms() {
    let src = include_str!("../src/render_budget.rs");
    assert!(
        src.contains("pub const SOFTWARE_BUDGET_MS: u64 = 500"),
        "BL3532: SOFTWARE_BUDGET_MS must be 500 ms"
    );
}

/// BL3532: within_software_budget method exists on RenderBudgetProbe.
#[test]
fn bl3532_within_software_budget_method_exists() {
    let src = include_str!("../src/render_budget.rs");
    assert!(
        src.contains("pub fn within_software_budget(&self) -> bool"),
        "BL3532: within_software_budget method must exist"
    );
}

/// BL3532: within_software_budget checks against SOFTWARE_BUDGET_MS.
#[test]
fn bl3532_within_software_budget_uses_constant() {
    let src = include_str!("../src/render_budget.rs");
    let idx = src.find("pub fn within_software_budget").expect("method must exist");
    let end = src[idx..].find("\n    }").unwrap_or(300);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("SOFTWARE_BUDGET_MS"),
        "BL3532: within_software_budget must check against SOFTWARE_BUDGET_MS"
    );
}

/// BL3532: segment_summary method exists for milestone breakdown logging.
#[test]
fn bl3532_segment_summary_method_exists() {
    let src = include_str!("../src/render_budget.rs");
    assert!(
        src.contains("pub fn segment_summary(&self) -> String"),
        "BL3532: segment_summary method must exist"
    );
}

/// BL3532: segment_summary formats milestone transitions with millisecond durations.
#[test]
fn bl3532_segment_summary_formats_transitions() {
    let src = include_str!("../src/render_budget.rs");
    let idx = src.find("pub fn segment_summary").expect("method must exist");
    let end = src[idx..].find("\n    }").unwrap_or(500);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("ms") && body.contains("windows(2)"),
        "BL3532: segment_summary must format transitions between consecutive milestones"
    );
}

/// BL3532: SOFTWARE_BUDGET_MS comment documents that boot fade does not count.
#[test]
fn bl3532_software_budget_excludes_boot_fade() {
    let src = include_str!("../src/render_budget.rs");
    let idx = src.find("SOFTWARE_BUDGET_MS").expect("constant must exist");
    let context_start = idx.saturating_sub(500);
    let context = &src[context_start..idx + 100];
    assert!(
        context.contains("boot fade") && (context.contains("does NOT count") || context.contains("not count")),
        "BL3532: SOFTWARE_BUDGET_MS must document that boot fade is excluded"
    );
}

/// BL3532: main.rs logs segment summary for milestone breakdown.
#[test]
fn bl3532_main_logs_segment_summary() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("segment_summary") && src.contains("BL3532"),
        "BL3532: main.rs must log segment_summary for milestone breakdown"
    );
}

/// BL3532: main.rs checks software budget when in software mode.
#[test]
fn bl3532_main_checks_software_budget() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("within_software_budget") && src.contains("software_at_start"),
        "BL3532: main.rs must check within_software_budget when in software mode"
    );
}

/// BL3532: main.rs software budget warning mentions boot fade exclusion.
#[test]
fn bl3532_main_software_warning_mentions_boot_fade() {
    let src = include_str!("../src/main.rs");
    let idx = src.find("within_software_budget").expect("software budget check must exist");
    let context_end = (idx + 400).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("boot fade"),
        "BL3532: software budget warning must mention boot fade exclusion"
    );
}

/// BL3532: RENDER_BUDGET_MS remains 800 ms (general budget unchanged).
#[test]
fn bl3532_general_budget_unchanged() {
    let src = include_str!("../src/render_budget.rs");
    assert!(
        src.contains("pub const RENDER_BUDGET_MS: u64 = 800"),
        "BL3532: general RENDER_BUDGET_MS must remain 800 ms"
    );
}

/// BL3532: render_budget.rs documents BL3532 in software budget code.
#[test]
fn bl3532_documented_in_render_budget() {
    let src = include_str!("../src/render_budget.rs");
    assert!(
        src.matches("BL3532").count() >= 3,
        "BL3532: render_budget.rs must document BL3532 (found {} references)",
        src.matches("BL3532").count()
    );
}

/// BL3532: main.rs documents BL3532 in software budget logging.
#[test]
fn bl3532_documented_in_main() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.matches("BL3532").count() >= 2,
        "BL3532: main.rs must document BL3532 (found {} references)",
        src.matches("BL3532").count()
    );
}