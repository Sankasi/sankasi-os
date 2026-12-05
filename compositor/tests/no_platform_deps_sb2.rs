//! SB2: the lock file carries no engine, VS Code port, AI control, workflow or metadata crate. The compositor must stay
//! buildable without the big platform.

#[test]
fn cargo_lock_has_no_engine_code_or_ai_control_package() {
    let lock = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../Cargo.lock")).unwrap();
    let banned = |n: &str| {
        n == "sankasi-ui"
            || n == "sankasi-engine"
            || n.starts_with("sankasi-code-")
            || n.starts_with("sankasi-ai")
            || n.contains("ai-control")
            || n == "sankasi-workflow-engine"
            || n == "sankasi-metadata-registry"
            || n == "command-plan"
    };
    let bad: Vec<&str> = lock
        .lines()
        .filter_map(|l| l.strip_prefix("name = \"")?.strip_suffix('"'))
        .filter(|n| banned(n))
        .collect();
    assert!(bad.is_empty(), "platform packages in Cargo.lock: {bad:?}");
}
