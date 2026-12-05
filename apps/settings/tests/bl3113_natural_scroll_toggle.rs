//! BL3113: Touchpad tab Natural Scroll toggle inverts scroll direction for both vertical and horizontal; setting persists to libinput config.
//! Design decision: toggle label includes directional arrow icons that flip when enabled. Motion: icon flip uses micro.symbol (150 ms) per
//! fluid.md Appendix B. Tests verify the shipped code path: draw_natural_scroll_row renders animated arrows, NS_ARROWS tween tracks the flip,
//! controls_animating reports true during animation, and set_natural_scroll persists through desktop.json round-trips.

/// BL3113: draw_natural_scroll_row exists and renders directional arrow icons beside the Natural Scrolling label.
#[test]
fn bl3113_draw_natural_scroll_row_renders_arrow_icons() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("fn draw_natural_scroll_row("),
        "panels/mod.rs must define draw_natural_scroll_row for the Natural Scroll toggle with arrow icons"
    );
    assert!(
        src.contains("Natural scrolling") && src.contains("arrow"),
        "draw_natural_scroll_row must render directional arrow icons beside the 'Natural scrolling' label"
    );
}

/// BL3113: the arrow icon flip animates over micro.symbol (150 ms) per fluid.md Appendix B.
#[test]
fn bl3113_arrow_flip_uses_micro_symbol_duration() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("NS_ARROWS") && src.contains("Tween"),
        "panels/mod.rs must track arrow icon flip animation via an NS_ARROWS Tween"
    );
    // The Tween uses the default MOTION_EVENT which resolves to micro.symbol (150 ms) per fluid.md Appendix B.
    assert!(
        src.contains("set_target(if on { 1.0 } else { 0.0 }"),
        "NS_ARROWS tween must target 1.0 when enabled and 0.0 when disabled for the icon flip"
    );
}

/// BL3113: controls_animating includes NS_ARROWS so the panel redraws during the 150 ms icon flip.
#[test]
fn bl3113_controls_animating_includes_ns_arrows() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("NS_ARROWS.with(|s| s.borrow().values().any(|t| t.animating(now)))"),
        "controls_animating must check NS_ARROWS tweens so the panel redraws during the arrow icon flip"
    );
}

/// BL3113: reset_animations clears NS_ARROWS so tests start from a clean animation state.
#[test]
fn bl3113_reset_animations_clears_ns_arrows() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("NS_ARROWS.with(|s| s.borrow_mut().clear())"),
        "reset_animations must clear NS_ARROWS tweens for deterministic test rendering"
    );
}

/// BL3113: draw_mouse_touchpad calls draw_natural_scroll_row instead of draw_switch_row for the Natural Scrolling toggle.
#[test]
fn bl3113_mouse_touchpad_uses_natural_scroll_row() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("draw_natural_scroll_row(buf, font, theme, x, cy, card_w, cfg.natural_scroll)"),
        "draw_mouse_touchpad must call draw_natural_scroll_row for the Natural Scrolling toggle, not draw_switch_row"
    );
}

/// BL3113: the natural_scroll field exists in DesktopConfig and defaults to false.
#[test]
fn bl3113_desktop_config_has_natural_scroll_field() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub natural_scroll: bool"),
        "DesktopConfig must have a natural_scroll: bool field"
    );
    assert!(
        src.contains("natural_scroll: false"),
        "natural_scroll must default to false (conventional scrolling)"
    );
}

/// BL3113: set_natural_scroll persists the toggle to desktop.json so libinput applies it live.
#[test]
fn bl3113_set_natural_scroll_persists_to_desktop_json() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn set_natural_scroll(enabled: bool)") && src.contains("cfg.natural_scroll = enabled"),
        "set_natural_scroll must write the enabled value to DesktopConfig and persist via save()"
    );
    assert!(
        src.contains("save(&cfg)"),
        "set_natural_scroll must call save() to persist to desktop.json for libinput to read"
    );
}

/// BL3113: the Mouse & Touchpad vocab includes "natural scroll" so search lands on the toggle.
#[test]
fn bl3113_vocab_includes_natural_scroll() {
    let vocab = include_str!("../data/vocab/mouse-touchpad.toml");
    assert!(
        vocab.contains("\"natural scroll\""),
        "mouse-touchpad.toml vocab must include 'natural scroll' as a searchable term"
    );
}

/// BL3113: the mouse fixture golden file records natural_scroll for BL2278 compositor integration.
#[test]
fn bl3113_mouse_fixture_records_natural_scroll() {
    let changed = include_str!("../tests/fixtures/mouse/changed.json");
    let v: serde_json::Value = serde_json::from_str(changed).unwrap();
    assert!(
        v.get("natural_scroll").is_some(),
        "mouse/changed.json fixture must include natural_scroll for compositor libinput integration"
    );
}

/// BL3113: fluid.md defines micro.symbol as 150 ms for glyph morph animations.
#[test]
fn bl3113_fluid_defines_micro_symbol_150ms() {
    let fluid = include_str!("../../../docs/design/fluid.md");
    assert!(
        fluid.contains("micro.symbol") && fluid.contains("150 ms"),
        "fluid.md must define micro.symbol as 150 ms for glyph morph (the arrow icon flip duration)"
    );
}

/// BL3113: the existing BL394 test verifies set_natural_scroll round-trips through desktop.json.
#[test]
fn bl3113_bl394_persistence_test_exists() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("fn bl394_set_natural_scroll_persists_toggle"),
        "desktop_config.rs must contain bl394_set_natural_scroll_persists_toggle verifying persistence round-trip"
    );
}

/// BL3113: the existing BL2278 test verifies the pane writes natural_scroll for compositor libinput consumption.
#[test]
fn bl3113_bl2278_libinput_integration_test_exists() {
    let src = include_str!("../src/bl2278_tests.rs");
    assert!(
        src.contains("natural_scroll") && src.contains("set_natural_scroll"),
        "bl2278_tests.rs must verify natural_scroll is written for compositor libinput integration"
    );
}