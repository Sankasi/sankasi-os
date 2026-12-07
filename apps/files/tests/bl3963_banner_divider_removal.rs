//! BL3963: Files banner divider removal — source assertions verifying that
//! redundant bottom-edge dividers between toolbar, recovery banner, headings,
//! and footer are removed; spacing alone provides section separation.

/// BL3963: draw() (Trash banner) has no bottom-edge divider fill_rect.
#[test]
fn bl3963_trash_banner_no_divider() {
    let src = include_str!("../src/banner.rs");
    // Find the draw function (Trash banner)
    let fn_start = src.find("pub fn draw(buf: &mut Renderer").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n/// BL1765").unwrap_or(1000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        !fn_body.contains("fill_rect(x, y + HEIGHT - 1"),
        "Trash banner draw() must NOT draw bottom-edge divider"
    );
}

/// BL3963: draw_auth() has no bottom-edge divider fill_rect.
#[test]
fn bl3963_auth_banner_no_divider() {
    let src = include_str!("../src/banner.rs");
    let fn_start = src.find("pub fn draw_auth(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n/// BL1917").unwrap_or(1000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        !fn_body.contains("fill_rect(x, y + HEIGHT - 1"),
        "Auth banner draw_auth() must NOT draw bottom-edge divider"
    );
}

/// BL3963: draw_root() has no bottom-edge divider fill_rect.
#[test]
fn bl3963_root_banner_no_divider() {
    let src = include_str!("../src/banner.rs");
    let fn_start = src.find("pub fn draw_root(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n/// BL1909").unwrap_or(1000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        !fn_body.contains("fill_rect(x, y + HEIGHT - 1"),
        "Root banner draw_root() must NOT draw bottom-edge divider"
    );
}

/// BL3963: draw_session() has no bottom-edge divider fill_rect.
#[test]
fn bl3963_session_banner_no_divider() {
    let src = include_str!("../src/banner.rs");
    let fn_start = src.find("pub fn draw_session(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n#[cfg(test)]").unwrap_or(1000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        !fn_body.contains("fill_rect(x, y + HEIGHT - 1"),
        "Session banner draw_session() must NOT draw bottom-edge divider"
    );
}

/// BL3963: no theme.token("divider") calls remain in banner.rs draw functions.
#[test]
fn bl3963_no_divider_token_in_draw_functions() {
    let src = include_str!("../src/banner.rs");
    // Count divider token references outside of tests
    let test_start = src.find("#[cfg(test)]").unwrap_or(src.len());
    let non_test = &src[..test_start];
    assert!(
        !non_test.contains("theme.token(\"divider\")"),
        "No divider token lookups should remain in banner draw functions"
    );
}

/// BL3963: BL3963 comment documents divider removal in draw().
#[test]
fn bl3963_comment_in_trash_draw() {
    let src = include_str!("../src/banner.rs");
    let fn_start = src.find("pub fn draw(buf: &mut Renderer").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n/// BL1765").unwrap_or(1000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("BL3963"),
        "Trash banner draw() must have BL3963 comment documenting divider removal"
    );
}

/// BL3963: BL3963 comment documents divider removal in draw_auth().
#[test]
fn bl3963_comment_in_auth_draw() {
    let src = include_str!("../src/banner.rs");
    let fn_start = src.find("pub fn draw_auth(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n/// BL1917").unwrap_or(1000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("BL3963"),
        "Auth banner draw_auth() must have BL3963 comment"
    );
}

/// BL3963: BL3963 comment documents divider removal in draw_root().
#[test]
fn bl3963_comment_in_root_draw() {
    let src = include_str!("../src/banner.rs");
    let fn_start = src.find("pub fn draw_root(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n/// BL1909").unwrap_or(1000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("BL3963"),
        "Root banner draw_root() must have BL3963 comment"
    );
}

/// BL3963: BL3963 comment documents divider removal in draw_session().
#[test]
fn bl3963_comment_in_session_draw() {
    let src = include_str!("../src/banner.rs");
    let fn_start = src.find("pub fn draw_session(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n#[cfg(test)]").unwrap_or(1000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("BL3963"),
        "Session banner draw_session() must have BL3963 comment"
    );
}

/// BL3963: banner surface fill_rect still present (background, not divider).
#[test]
fn bl3963_surface_fill_preserved() {
    let src = include_str!("../src/banner.rs");
    // BL4513: the banner band is drawn with band_bg (the glass tint on the acrylic), which replaced
    // the plain surface fill; the band must still be filled with a themed background.
    assert!(
        src.contains("fill_rect(x, y, w, HEIGHT as u32, crate::layout::band_bg(theme))")
            || src.contains("buf.fill_rect(x, y, w, HEIGHT as u32, surface)"),
        "Banner background fill must be preserved"
    );
}

/// BL3963: HEIGHT tracks the compact banner (BL4513 set it to 36; it was 38 at BL3963 time, 48 before that).
#[test]
fn bl3963_height_unchanged() {
    let src = include_str!("../src/banner.rs");
    assert!(
        src.contains("pub const HEIGHT: i32 = 36"),
        "Banner HEIGHT must stay at the BL4513 compact value of 36 px"
    );
}

/// BL3963: comment references spacing as replacement for dividers.
#[test]
fn bl3963_comment_references_spacing() {
    let src = include_str!("../src/banner.rs");
    assert!(
        src.contains("BL3963") && src.contains("spacing"),
        "BL3963 comments must reference spacing as the replacement for dividers"
    );
}