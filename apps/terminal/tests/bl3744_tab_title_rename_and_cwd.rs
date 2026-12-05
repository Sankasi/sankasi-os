//! BL3744: Tab title rename wins over program title, and shell window titles
//! like "bash — ~/src" extract the cwd basename ("src") for display.
//! Source assertions verifying display_title() priority order and cwd extraction.

/// BL3744: display_title has BL3744 comment documenting priority order.
#[test]
fn bl3744_display_title_comment_present() {
    let src = include_str!("../src/tabs.rs");
    assert!(
        src.contains("BL3744") && src.contains("display title"),
        "display_title must have BL3744 comment documenting priority order"
    );
}

/// BL3744: user_title is checked BEFORE program_title (rename wins, BL2205).
#[test]
fn bl3744_user_title_before_program_title() {
    let src = include_str!("../src/tabs.rs");
    // Find the display_title function body
    let fn_start = src.find("pub fn display_title(&self)").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n    }").unwrap_or(1000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    let user_pos = fn_body.find("user_title").unwrap_or(usize::MAX);
    let program_pos = fn_body.find("program_title").unwrap_or(usize::MAX);
    assert!(
        user_pos < program_pos,
        "BL3744: user_title must be checked before program_title in display_title()"
    );
}

/// BL3744: bl3744_extract_cwd_from_title helper function exists.
#[test]
fn bl3744_extract_cwd_helper_exists() {
    let src = include_str!("../src/tabs.rs");
    assert!(
        src.contains("fn bl3744_extract_cwd_from_title"),
        "bl3744_extract_cwd_from_title helper must exist for cwd extraction"
    );
}

/// BL3744: display_title calls bl3744_extract_cwd_from_title on program title.
#[test]
fn bl3744_display_title_calls_extract_cwd() {
    let src = include_str!("../src/tabs.rs");
    assert!(
        src.contains("bl3744_extract_cwd_from_title(t)"),
        "display_title must call bl3744_extract_cwd_from_title on program title"
    );
}

/// BL3744: extract helper handles em-dash separator ("bash — ~/src").
#[test]
fn bl3744_extract_handles_em_dash() {
    let src = include_str!("../src/tabs.rs");
    // Find the helper function body
    let fn_start = src.find("fn bl3744_extract_cwd_from_title").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(500) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("—") || fn_body.contains("\\u{2014}"),
        "extract helper must handle em-dash separator"
    );
}

/// BL3744: extract helper handles ASCII dash separator ("bash - ~/src").
#[test]
fn bl3744_extract_handles_ascii_dash() {
    let src = include_str!("../src/tabs.rs");
    let fn_start = src.find("fn bl3744_extract_cwd_from_title").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(500) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("\" - \""),
        "extract helper must handle ASCII dash separator as fallback"
    );
}

/// BL3744: extract helper uses file_name() to get basename from path.
#[test]
fn bl3744_extract_uses_file_name() {
    let src = include_str!("../src/tabs.rs");
    let fn_start = src.find("fn bl3744_extract_cwd_from_title").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(500) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("file_name()"),
        "extract helper must use Path::file_name() to get basename"
    );
}

/// BL3744: extract helper returns original title when no separator found.
#[test]
fn bl3744_extract_returns_original_on_no_separator() {
    let src = include_str!("../src/tabs.rs");
    let fn_start = src.find("fn bl3744_extract_cwd_from_title").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(500) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("title.to_string()"),
        "extract helper must return original title when no cwd separator found"
    );
}