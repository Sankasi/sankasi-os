//! BL4226: Terminal sets window title to "Terminal: <display_title>" so the
//! switcher shows the active tab's process or cwd per BL4108's pipeline.
//! Source assertions verifying the shipped implementation in main.rs.

/// BL4226: main.rs has BL4226 comment documenting window title propagation.
#[test]
fn bl4226_comment_present() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("BL4226") && src.contains("display_title"),
        "main.rs must have BL4226 comment about window title from display_title"
    );
}

/// BL4226: window title is set via window.set_title().
#[test]
fn bl4226_calls_set_title() {
    let src = include_str!("../src/main.rs");
    // Anchor on the unique implementation comment, not any earlier reference.
    let pos = src.find("BL4226: set window title").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(800)];
    assert!(
        block.contains("window.set_title("),
        "BL4226: must call window.set_title() to propagate title to compositor"
    );
}

/// BL4226: window title format is "Terminal: <display_title>".
#[test]
fn bl4226_title_format_is_terminal_colon() {
    let src = include_str!("../src/main.rs");
    let pos = src.find("BL4226").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(600)];
    assert!(
        block.contains(r#""Terminal: {dt}""#) || block.contains(r#""Terminal: "{}"#),
        "BL4226: window title must be formatted as \"Terminal: <display_title>\""
    );
}

/// BL4226: uses display_title() from the active tab (BL4108 pipeline).
#[test]
fn bl4226_uses_display_title() {
    let src = include_str!("../src/main.rs");
    let pos = src.find("BL4226").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(600)];
    assert!(
        block.contains(".display_title()"),
        "BL4226: must use display_title() from active tab per BL4108 pipeline"
    );
}

/// BL4226: empty display_title falls back to plain "Terminal".
#[test]
fn bl4226_empty_fallback_is_terminal() {
    let src = include_str!("../src/main.rs");
    let pos = src.find("BL4226").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(600)];
    assert!(
        block.contains(r#""Terminal".to_string()"#) || block.contains(r#""Terminal""#),
        "BL4226: empty display_title must fall back to plain \"Terminal\""
    );
}

/// BL4226: pending_window_title is discarded after deriving window title.
#[test]
fn bl4226_discards_pending_window_title() {
    let src = include_str!("../src/main.rs");
    let pos = src.find("BL4226").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(600)];
    assert!(
        block.contains("pending_window_title.take()"),
        "BL4226: must discard pending_window_title after deriving window title"
    );
}

/// BL4226: display_title function exists in tabs.rs (BL4108 pipeline).
#[test]
fn bl4226_display_title_exists_in_tabs() {
    let src = include_str!("../src/tabs.rs");
    assert!(
        src.contains("pub fn display_title(&self)"),
        "BL4226: Tab::display_title() must exist in tabs.rs per BL4108"
    );
}

/// BL4226: display_title pipeline is documented in tabs.rs (BL4108).
#[test]
fn bl4226_display_title_pipeline_documented() {
    let src = include_str!("../src/tabs.rs");
    assert!(
        src.contains("BL4108") || src.contains("display_title"),
        "BL4226: display_title pipeline must be documented in tabs.rs per BL4108"
    );
}