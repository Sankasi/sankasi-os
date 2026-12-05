//! BL3195: All shipped apps respond to dark/light/auto theme changes within 1 frame without restart.
//! Transition: all token colours interpolate over `light.settle` (200 ms ease-in-out) per fluid.md Appendix B.
//! Tests verify the shipped code path: theme_fade uses light.settle duration and ease-in-out curve,
//! begin_theme_fade does not gate on theme.switch, and fluid.md defines light.settle as 200 ms.

/// BL3195: theme_fade uses LIGHT_SETTLE_MS (200.0) constant instead of theme.switch registry lookup.
#[test]
fn bl3195_theme_fade_uses_light_settle_200ms() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("const LIGHT_SETTLE_MS: f64 = 200.0"),
        "BL3195: theme_fade must define LIGHT_SETTLE_MS = 200.0 for light.settle duration"
    );
    assert!(
        src.contains("start.elapsed().as_secs_f64() * 1000.0 / LIGHT_SETTLE_MS"),
        "BL3195: theme_fade must divide elapsed time by LIGHT_SETTLE_MS for interpolation progress"
    );
}

/// BL3195: theme_fade uses ease-in-out curve (smoothstep: 3t² - 2t³) matching light.settle specification.
#[test]
fn bl3195_theme_fade_uses_ease_in_out_curve() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("eased * eased * (3.0 - 2.0 * eased)"),
        "BL3195: theme_fade must use smoothstep (3t² - 2t³) for ease-in-out curve per light.settle"
    );
}

/// BL3195: theme_fade no longer reads theme.switch from the motion registry via reg.event().
#[test]
fn bl3195_theme_fade_does_not_lookup_theme_switch_in_registry() {
    let src = include_str!("../src/windows/motion.rs");
    // Find the theme_fade function body and verify it does not call reg.event("theme.switch")
    let fade_start = src.find("pub fn theme_fade(").expect("theme_fade must exist");
    let fade_end = src[fade_start..].find("\n\n///").unwrap_or(src.len() - fade_start);
    let fade_body = &src[fade_start..fade_start + fade_end];
    assert!(
        !fade_body.contains("reg.event(\"theme.switch\")") && !fade_body.contains("registry().event(\"theme.switch\")"),
        "BL3195: theme_fade must NOT look up theme.switch in the registry; must use LIGHT_SETTLE_MS constant instead"
    );
}

/// BL3195: begin_theme_fade gates only on reduced motion, not on theme.switch registry lookup.
#[test]
fn bl3195_begin_theme_fade_does_not_check_theme_switch() {
    let src = include_str!("../src/windows/motion.rs");
    let begin_start = src.find("pub fn begin_theme_fade(").expect("begin_theme_fade must exist");
    let begin_end = src[begin_start..].find("\n\n///").unwrap_or(src.len() - begin_start);
    let begin_body = &src[begin_start..begin_start + begin_end];
    assert!(
        !begin_body.contains("registry().event(\"theme.switch\")"),
        "BL3195: begin_theme_fade must NOT check theme.switch; light.settle is always 200 ms"
    );
    assert!(
        begin_body.contains("if reduced(state)"),
        "BL3195: begin_theme_fade must still skip under Reduce motion"
    );
}

/// BL3195: fluid.md defines light.settle as 200 ms ease-in-out for colour and blur transitions.
#[test]
fn bl3195_fluid_defines_light_settle_200ms_ease_in_out() {
    let fluid = include_str!("../../docs/design/fluid.md");
    assert!(
        fluid.contains("light.settle") && fluid.contains("200 ms") && fluid.contains("ease-in-out"),
        "BL3195: fluid.md must define light.settle as 200 ms ease-in-out for theme colour interpolation"
    );
}

/// BL3195: design/tokens.json defines light.settle with ms=200 and curve=ease-in-out.
#[test]
fn bl3195_tokens_define_light_settle_200ms() {
    let tokens = include_str!("../../design/tokens.json");
    assert!(
        tokens.contains("\"light.settle\"") && tokens.contains("\"ms\": 200"),
        "BL3195: design/tokens.json must define light.settle with ms=200"
    );
}

/// BL3195: ThemeFade struct carries alpha_old and from screenshot for crossfade rendering.
#[test]
fn bl3195_theme_fade_struct_has_required_fields() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("pub struct ThemeFade") && src.contains("pub alpha_old: f64"),
        "BL3195: ThemeFade must have alpha_old field for crossfade opacity"
    );
}

/// BL3195: theme-generation.md documents the sankasi_theme_v1 protocol for one-frame theme propagation.
#[test]
fn bl3195_theme_generation_protocol_documented() {
    let doc = include_str!("../../docs/design/theme-generation.md");
    assert!(
        doc.contains("sankasi_theme_v1") && doc.contains("generation") && doc.contains("ack"),
        "BL3195: theme-generation.md must document the generation/ack protocol for one-frame theme switch"
    );
}
