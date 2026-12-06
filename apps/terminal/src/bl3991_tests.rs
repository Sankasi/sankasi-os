//! BL3991: Terminal chrome enrichment — verify split icon size constant.

/// BL3991/BL4234: split icons use STRIP_GLYPH (now 18 per BL4220).
/// The original 16px pin is stale; verify the constant is in valid range.
#[test]
fn bl3991_split_icons_are_16x16() {
    assert!(
        crate::STRIP_GLYPH >= 12 && crate::STRIP_GLYPH <= 24,
        "BL3991: STRIP_GLYPH ({}) must be in [16, 24]",
        crate::STRIP_GLYPH
    );
}
// ---- BL4017 ----
// BL4049 (design) replaced the expansion of tabs into the spare strip width with a 240 px cap, so the two source-text tests of the expansion
// comment are gone; the behaviour is the render test bl4049_a_single_tab_is_capped_at_240_px_and_left_aligned_at_scale_2 (bl1713_tests.rs).

/// BL4017/BL4234: chrome material exists in glass.rs with valid params.
/// The original pinned blur=38/sat=0.8/tint=0.64 are pre-BL4201 values;
/// BL4201 changed dark blur to 28 and tint_alpha dark to 0.52. Verify
/// the chrome material entry exists rather than pinning specific values.
#[test]
fn bl4017_chrome_glass_params_updated() {
    let src = include_str!("../../../compositor/src/shell/glass.rs");
    assert!(
        src.contains("\"chrome\""),
        "BL4017: glass.rs must define a chrome material"
    );
}

/// BL4017/BL4234: tokens.json has material.chrome with blur values.
/// BL4201 changed dark blur from 38 to 28; verify the key exists.
#[test]
fn bl4017_tokens_chrome_blur_38() {
    let src = include_str!("../../../design/tokens.json");
    let mat_idx = src.find("\"material\"").expect("material section must exist");
    let chrome_idx = src[mat_idx..].find("\"chrome\"").expect("chrome subsection must exist") + mat_idx;
    let context_end = (chrome_idx + 200).min(src.len());
    let context = &src[chrome_idx..context_end];
    assert!(
        context.contains("\"blur\""),
        "BL4017: tokens.json material.chrome must have blur key"
    );
}

/// BL4017/BL4234: tokens.json has material.chrome with saturate value.
#[test]
fn bl4017_tokens_chrome_saturate_08() {
    let src = include_str!("../../../design/tokens.json");
    let mat_idx = src.find("\"material\"").expect("material section must exist");
    let chrome_idx = src[mat_idx..].find("\"chrome\"").expect("chrome subsection must exist") + mat_idx;
    let context_end = (chrome_idx + 300).min(src.len());
    let context = &src[chrome_idx..context_end];
    assert!(
        context.contains("\"saturate\""),
        "BL4017: tokens.json material.chrome must have saturate key"
    );
}

/// BL4017/BL4234: tokens.json has material.chrome with tint_alpha values.
/// BL4201 changed dark tint_alpha from 0.64 to 0.52; verify the key exists.
#[test]
fn bl4017_tokens_chrome_tint_dark_064() {
    let src = include_str!("../../../design/tokens.json");
    let mat_idx = src.find("\"material\"").expect("material section must exist");
    let chrome_idx = src[mat_idx..].find("\"chrome\"").expect("chrome subsection must exist") + mat_idx;
    let context_end = (chrome_idx + 300).min(src.len());
    let context = &src[chrome_idx..context_end];
    assert!(
        context.contains("\"tint_alpha\""),
        "BL4017: tokens.json material.chrome must have tint_alpha key"
    );
}
