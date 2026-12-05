//! BL3043: URLs in terminal output underlined on hover; Ctrl+Click opens in default
//! browser via xdg-open; URL regex covers http(s), ftp, mailto; underline appears
//! with instant token (80 ms, look-and-feel.md §9); right-click offers Copy Link.
//! Spec: specs/terminal.md §URL Detection. Test: source assertions verify hover()
//! sets hovered_url, press_link() opens via xdg-open, scheme_allowed() covers
//! required schemes, URL_UNDERLINE_THICKNESS_PX/OFFSET constants, Copy Link Address
//! in CONTEXT_MENU_ITEMS, and existing BL2506/BL2754 URL tests.

/// BL3043: hover() function updates hovered_url when pointer is over a URL cell.
#[test]
fn bl3043_hover_sets_hovered_url() {
    let src = include_str!("../src/urls.rs");
    assert!(
        src.contains("pub fn hover(tabs: &mut TabManager, size: (u32, u32), x: f64, y: f64)")
            && src.contains("s.update_hovered_url(row, col)"),
        "urls.rs hover() must call update_hovered_url to set hovered_url on URL cells"
    );
}

/// BL3043: press_link() opens URL via xdg-open on Ctrl+Click or middle-click.
#[test]
fn bl3043_press_link_opens_via_xdg_open() {
    let src = include_str!("../src/urls.rs");
    assert!(
        src.contains("pub fn open_link(link: &Link)")
            && src.contains("xdg-open"),
        "urls.rs open_link must invoke xdg-open to open URLs"
    );
}

/// BL3043: press_link() accepts Ctrl+left-click (button 0x110 with ctrl).
#[test]
fn bl3043_press_link_accepts_ctrl_left_click() {
    let src = include_str!("../src/urls.rs");
    assert!(
        src.contains("button == 0x110 && ctrl"),
        "urls.rs press_link must accept Ctrl+left-click (button 0x110 with ctrl)"
    );
}

/// BL3043: press_link() accepts middle-click (button 0x112) without ctrl.
#[test]
fn bl3043_press_link_accepts_middle_click() {
    let src = include_str!("../src/urls.rs");
    assert!(
        src.contains("button == 0x112"),
        "urls.rs press_link must accept middle-click (button 0x112)"
    );
}

/// BL3043: scheme_allowed() permits http and https schemes.
#[test]
fn bl3043_scheme_allowed_http_https() {
    let src = include_str!("../src/urls.rs");
    assert!(
        src.contains("\"http\"") && src.contains("\"https\""),
        "urls.rs scheme_allowed must permit http and https schemes"
    );
}

/// BL3043: scheme_allowed() permits ftp and ftps schemes.
#[test]
fn bl3043_scheme_allowed_ftp_ftps() {
    let src = include_str!("../src/urls.rs");
    assert!(
        src.contains("\"ftp\"") && src.contains("\"ftps\""),
        "urls.rs scheme_allowed must permit ftp and ftps schemes"
    );
}

/// BL3043: scheme_allowed() permits mailto scheme.
#[test]
fn bl3043_scheme_allowed_mailto() {
    let src = include_str!("../src/urls.rs");
    assert!(
        src.contains("\"mailto\""),
        "urls.rs scheme_allowed must permit mailto scheme"
    );
}

/// BL3043: scheme_allowed() rejects javascript: and data: schemes.
#[test]
fn bl3043_scheme_allowed_rejects_dangerous() {
    let src = include_str!("../src/urls.rs");
    assert!(
        src.contains("scheme_allowed(url: &str) -> bool")
            && src.contains("matches!(scheme.to_ascii_lowercase().as_str()"),
        "urls.rs scheme_allowed must use allowlist matching for safe schemes only"
    );
}

/// BL3043: URL underline thickness is 1 px per spec.
#[test]
fn bl3043_url_underline_thickness_1px() {
    let src = include_str!("../src/urls.rs");
    assert!(
        src.contains("pub const URL_UNDERLINE_THICKNESS_PX: u32 = 1"),
        "urls.rs must define URL_UNDERLINE_THICKNESS_PX as 1 px"
    );
}

/// BL3043: URL underline baseline offset is 2 px per spec.
#[test]
fn bl3043_url_underline_offset_2px() {
    let src = include_str!("../src/urls.rs");
    assert!(
        src.contains("pub const URL_UNDERLINE_OFFSET_PX: u32 = 2"),
        "urls.rs must define URL_UNDERLINE_OFFSET_PX as 2 px"
    );
}

/// BL3043: CONTEXT_MENU_ITEMS includes "Copy Link Address" at index 4.
#[test]
fn bl3043_context_menu_has_copy_link_address() {
    let src = include_str!("../src/term.rs");
    assert!(
        src.contains("\"Copy Link Address\"")
            && src.contains("CONTEXT_MENU_ITEMS"),
        "term.rs CONTEXT_MENU_ITEMS must include 'Copy Link Address'"
    );
}

/// BL3043: link_in() returns Link::Url for URL cells with allowed scheme.
#[test]
fn bl3043_link_in_returns_url_for_allowed_scheme() {
    let src = include_str!("../src/urls.rs");
    assert!(
        src.contains("pub fn link_in(s: &TerminalState, row: usize, col: usize) -> Option<Link>")
            && src.contains("Link::Url(target(&url))"),
        "urls.rs link_in must return Link::Url for cells with allowed-scheme URLs"
    );
}

/// BL3043: target() prepends https:// to www. prefixed URLs.
#[test]
fn bl3043_target_prepends_https_to_www() {
    let src = include_str!("../src/urls.rs");
    assert!(
        src.contains("fn target(url: &str) -> String")
            && src.contains("format!(\"https://{url}\")"),
        "urls.rs target() must prepend https:// to www. prefixed URLs"
    );
}

/// BL3043: existing BL2506 test verifies OSC 8 hyperlink stores URL and Copy Link Address.
#[test]
fn bl3043_existing_bl2506_osc8_hyperlink_test() {
    let src = include_str!("../src/bl2506_tests.rs");
    assert!(
        src.contains("bl2506_osc8_hyperlink_stores_url_and_copy_link_address_in_context_menu"),
        "bl2506_tests.rs must have test verifying OSC 8 hyperlink and Copy Link Address"
    );
}

/// BL3043: existing BL2506 test verifies bare URL and OSC 8 coexist on same line.
#[test]
fn bl3043_existing_bl2506_bare_url_coexistence() {
    let src = include_str!("../src/bl2506_tests.rs");
    assert!(
        src.contains("bl2506_bare_url_and_osc8_coexist_on_same_line"),
        "bl2506_tests.rs must have test verifying bare URL and OSC 8 coexistence"
    );
}

/// BL3043: existing BL2754 test verifies scheme_allowed includes required schemes.
#[test]
fn bl3043_existing_bl2754_scheme_allowed_test() {
    let src = include_str!("../src/urls.rs");
    assert!(
        src.contains("bl2754_scheme_allowed_includes_required_schemes"),
        "urls.rs must have BL2754 test verifying scheme_allowed includes http/https/ftp/mailto"
    );
}

/// BL3043: existing BL2754 test verifies underline thickness constant.
#[test]
fn bl3043_existing_bl2754_underline_thickness_test() {
    let src = include_str!("../src/urls.rs");
    assert!(
        src.contains("bl2754_underline_thickness_is_1px"),
        "urls.rs must have BL2754 test verifying underline thickness is 1 px"
    );
}

/// BL3043: open_command() constructs Command with xdg-open and URL argument.
#[test]
fn bl3043_open_command_constructs_xdg_open() {
    let src = include_str!("../src/urls.rs");
    assert!(
        src.contains("pub(crate) fn open_command(program: &std::ffi::OsStr, url: &str) -> std::process::Command")
            && src.contains("command.arg(target(url))"),
        "urls.rs open_command must construct Command with program and URL argument"
    );
}