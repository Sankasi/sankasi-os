//! BL4185: "Step N of M" progress label format verification.

/// BL4185: draw_progress uses "Step {} of {}" format with explicit "Step " prefix.
#[test]
fn bl4185_step_label_has_step_prefix() {
    let src = include_str!("lib.rs");
    // Find the draw_progress function and verify it uses "Step {} of {}".
    let fn_start = src.find("fn draw_progress").expect("draw_progress must exist");
    let fn_chunk = &src[fn_start..(fn_start + 2000).min(src.len())];
    assert!(
        fn_chunk.contains(r#""Step {} of {}""#),
        "BL4185: draw_progress must use \"Step {{}} of {{}}\" format with explicit Step prefix"
    );
}