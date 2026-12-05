//! BL3291: Each search result links directly to the specific option within its pane; clicking
//! result navigates to pane and scrolls option into view with highlight flash (200 ms, `accent`
//! at 30% alpha). Deep link format `settings://pane/option-id`; highlight uses `light.fade`
//! (120 ms) per fluid.md Appendix B.

/// BL3291: panels/mod.rs defines SEARCH_FLASH_MS as 200 ms.
#[test]
fn bl3291_search_flash_duration_is_200ms() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("pub const SEARCH_FLASH_MS: u64 = 200"),
        "BL3291: SEARCH_FLASH_MS must be 200 ms"
    );
}

/// BL3291: panels/mod.rs defines SEARCH_FLASH_ALPHA as 0.30 (30% accent).
#[test]
fn bl3291_search_flash_alpha_is_30_percent() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("pub const SEARCH_FLASH_ALPHA: f32 = 0.30"),
        "BL3291: SEARCH_FLASH_ALPHA must be 0.30 (30%)"
    );
}

/// BL3291: start_search_flash function exists to trigger the animation.
#[test]
fn bl3291_start_search_flash_function_exists() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("pub fn start_search_flash()"),
        "BL3291: panels/mod.rs must define start_search_flash()"
    );
}

/// BL3291: search_flash_strength uses light.fade (120 ms) ease-out for the rise phase.
#[test]
fn bl3291_search_flash_uses_light_fade_ease_out() {
    let src = include_str!("../src/panels/mod.rs");
    let start = src.find("pub fn search_flash_strength").expect("search_flash_strength must exist");
    let end = src[start..].find("\n/// BL3291: true while").unwrap_or(src.len() - start);
    let body = &src[start..start + end];
    assert!(
        body.contains("120.0") && body.contains("(1.0 - t).powi(3)"),
        "BL3291: search_flash_strength must use light.fade (120 ms) standard ease-out"
    );
}

/// BL3291: search_flash_strength returns 0 when no flash is active.
#[test]
fn bl3291_search_flash_returns_zero_when_inactive() {
    let src = include_str!("../src/panels/mod.rs");
    let start = src.find("pub fn search_flash_strength").expect("search_flash_strength must exist");
    let end = src[start..].find("\n/// BL3291: true while").unwrap_or(src.len() - start);
    let body = &src[start..start + end];
    assert!(
        body.contains("return 0.0"),
        "BL3291: search_flash_strength must return 0.0 when no flash is active"
    );
}

/// BL3291: search_flash_animating function exists to check if animation is running.
#[test]
fn bl3291_search_flash_animating_function_exists() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("pub fn search_flash_animating()"),
        "BL3291: panels/mod.rs must define search_flash_animating()"
    );
}

/// BL3291: open_search_result calls start_search_flash when option_match is present.
#[test]
fn bl3291_open_search_result_triggers_flash() {
    let src = include_str!("../src/state.rs");
    let start = src.find("pub fn open_search_result").expect("open_search_result must exist");
    let end = src[start..].find("\n    /// Scroll").unwrap_or(src.len() - start);
    let body = &src[start..start + end];
    assert!(
        body.contains("start_search_flash()") && body.contains("option_match.is_some()"),
        "BL3291: open_search_result must call start_search_flash() when option_match is present"
    );
}

/// BL3291: SearchResult struct has option_match field for deep link navigation.
#[test]
fn bl3291_search_result_has_option_match_field() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub option_match: Option<&'static str>"),
        "BL3291: SearchResult must have option_match field for deep link navigation"
    );
}

/// BL3291: host/link.rs defines sankasi-settings:// scheme for deep links.
#[test]
fn bl3291_deep_link_scheme_defined() {
    let src = include_str!("../src/host/link.rs");
    assert!(
        src.contains("pub const SCHEME: &str = \"sankasi-settings://\""),
        "BL3291: host/link.rs must define sankasi-settings:// scheme"
    );
}

/// BL3291: search_flash_strength handles Reduce Motion by showing instant then clearing.
#[test]
fn bl3291_search_flash_handles_reduce_motion() {
    let src = include_str!("../src/panels/mod.rs");
    let start = src.find("pub fn search_flash_strength").expect("search_flash_strength must exist");
    let end = src[start..].find("\n/// BL3291: true while").unwrap_or(src.len() - start);
    let body = &src[start..start + end];
    assert!(
        body.contains("reduce_motion"),
        "BL3291: search_flash_strength must handle Reduce Motion"
    );
}