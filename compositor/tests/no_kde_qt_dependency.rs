//! Verifies blueprint row 434: Zero runtime dependency on KScreen, KDE frameworks or Qt.
//!
//! Parses compositor/Cargo.toml and asserts no dependency on kscreen, kde-frameworks,
//! qt5, qt6, plasma, or any KDE/Qt crate family exists.

#[test]
fn compositor_has_zero_kde_qt_runtime_dependency() {
    let cargo_toml = include_str!("../Cargo.toml");

    let forbidden_patterns = [
        "kscreen",
        "kde-frameworks",
        "kf5",
        "kf6",
        "qt5",
        "qt6",
        "plasma",
        "kwayland",
        "layer-shell-qt",
    ];

    let mut violations = vec![];
    for line in cargo_toml.lines() {
        let lower = line.to_lowercase();
        // Only check dependency lines (skip comments)
        if lower.trim_start().starts_with('#') {
            continue;
        }
        for pattern in &forbidden_patterns {
            if lower.contains(pattern) {
                violations.push(format!(
                    "Found forbidden dependency pattern '{}' in: {}",
                    pattern,
                    line.trim()
                ));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Compositor must have zero runtime dependency on KScreen, KDE frameworks or Qt.\n\
         Found {} violation(s):\n{}",
        violations.len(),
        violations.join("\n")
    );
}
