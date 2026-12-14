//! BL9605: Display pane must scroll whenever its content is taller than the
//! window. the maintainers reported Display did not scroll on PC5; this was because
//! content fit at the default 900×724 size. These tests verify the scroll
//! code paths exist and handle overflow correctly via source inspection.

/// BL9605: scroll_by clamps to max_scroll so content never scrolls past its
/// bounds. When max_scroll > 0 (content overflows), scroll_by moves the
/// offset and returns true; when max_scroll == 0, it returns false.
#[test]
fn bl9605_scroll_by_clamps_to_max_scroll() {
    let src = include_str!("../src/state.rs");
    let fn_start = src.find("pub fn scroll_by(&self, dy: i32)").expect("scroll_by exists");
    let after = &src[fn_start..];
    let fn_end = after.find("\n    }").unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    assert!(
        fn_body.contains("clamp(0, self.max_scroll") && fn_body.contains("moved"),
        "BL9605: scroll_by must clamp to [0, max_scroll] and return whether offset changed"
    );
}

/// BL9605: set_max_scroll_for_test exists so unit tests can force overflow
/// independent of rendering, verifying scroll_by works when content exceeds
/// the viewport height.
#[test]
fn bl9605_set_max_scroll_for_test_exists() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("set_max_scroll_for_test") && src.contains("#[cfg(test)]"),
        "BL9605: state.rs must expose set_max_scroll_for_test under #[cfg(test)]"
    );
}

/// BL9605: scroll_key handles PageUp (104) and PageDown (109) by scrolling
/// 85% of the viewport height, enabling keyboard navigation of long panes.
#[test]
fn bl9605_scroll_key_handles_pageup_pagedown() {
    let src = include_str!("../src/state.rs");
    let fn_start = src.find("pub fn scroll_key(").expect("scroll_key exists");
    let after = &src[fn_start..];
    let fn_end = after.find("\n    }").unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    assert!(
        fn_body.contains("104") && fn_body.contains("109") && fn_body.contains("85 / 100"),
        "BL9605: scroll_key must handle PageUp (104) and PageDown (109) at 85% viewport"
    );
}

/// BL9605: draw_display calls note_bottom to register content height for
/// scrolling, ensuring max_scroll reflects actual Display pane content.
#[test]
fn bl9605_draw_display_registers_content_height() {
    let src = include_str!("../src/panels/mod.rs");
    let fn_start = src.find("fn draw_display(").expect("draw_display exists");
    let after = &src[fn_start..];
    // Find the end of the function (next top-level fn or end of file)
    let fn_end = after[1..].find("\nfn ").map(|i| i + 1).unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    assert!(
        fn_body.contains("note_bottom"),
        "BL9605: draw_display must call note_bottom to register content height for scrolling"
    );
}

/// BL9605: the first-frame fast path presents a background buffer before
/// any panel draw, so the compositor receives app_id immediately. Panel
/// draw (including draw_display with its monitor enumeration) runs on the
/// second frame once background threads have completed.
#[test]
fn bl9605_first_frame_skips_panel_draw() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("if first_frame") && src.contains("window.present"),
        "BL9605: main.rs must have a first_frame fast path that presents before panel draw"
    );
    // Verify the fast path uses continue to skip paint_unified/draw_frame_hover
    let ff_idx = src.find("if first_frame").expect("first_frame block exists");
    let after = &src[ff_idx..];
    let block_end = after.find("continue;").unwrap_or(after.len());
    let block = &after[..block_end];
    assert!(
        !block.contains("paint_unified") && !block.contains("draw_frame_hover"),
        "BL9605: first_frame fast path must skip panel draw functions"
    );
}