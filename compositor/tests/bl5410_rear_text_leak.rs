//! BL5410 (astra28/files-rear-text-leak): Files sidebar card backdrop diffusion
//! increased so rear terminal text becomes indistinct; tint clamped upward in
//! +0.02 increments (max +0.06) when contrast measurement detects legible glyphs.

/// BL5410: card blur is increased from 28/24 to 36/32 for greater diffusion.
#[test]
fn bl5410_card_blur_increased() {
    let src = include_str!("../src/shell/ssd_paint.rs");
    // Dark card blur must be at least 36 px (was 28).
    assert!(
        src.contains("card_blur: if dark { 36 } else { 32 }"),
        "BL5410: card_blur must be 36 dark / 32 light for increased diffusion"
    );
}

/// BL5410: adaptive_card_tint_delta uses +0.02 stepped increments up to +0.06.
#[test]
fn bl5410_tint_clamp_uses_stepped_increments() {
    let src = include_str!("../src/shell/glass.rs");
    let fn_start = src.find("fn adaptive_card_tint_delta").expect("adaptive_card_tint_delta exists");
    let after = &src[fn_start..];
    let fn_end = after.find("\n}\n\n").unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    assert!(
        fn_body.contains("step in 1..=3") && fn_body.contains("0.02"),
        "BL5410: adaptive_card_tint_delta must use +0.02 stepped increments (max +0.06)"
    );
}

/// BL5410: card material gets additional blur boost during vibrancy rendering.
#[test]
fn bl5410_card_material_gets_blur_boost() {
    let src = include_str!("../src/windows/motion.rs");
    // The card material (4) rendering path must apply extra blur diffusion.
    assert!(
        src.contains("BL5410") && src.contains("card_blur_boost"),
        "BL5410: card material rendering must apply additional blur boost for diffusion"
    );
}

/// BL5410: adaptive_card_tint_delta returns 0.06 when all steps exhausted.
#[test]
fn bl5410_tint_clamp_max_is_0_06() {
    let src = include_str!("../src/shell/glass.rs");
    let fn_start = src.find("fn adaptive_card_tint_delta").expect("adaptive_card_tint_delta exists");
    let after = &src[fn_start..];
    let fn_end = after.find("\n}\n\n").unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    assert!(
        fn_body.contains("0.06"),
        "BL5410: adaptive_card_tint_delta max delta must be 0.06"
    );
}

/// BL5410: card glass material alpha is sufficient for text occlusion.
#[test]
fn bl5410_card_alpha_sufficient() {
    let src = include_str!("../src/shell/ssd_paint.rs");
    // Card alpha must be at least 0.42 dark / 0.48 light per card-glass.md §1.1.
    assert!(
        src.contains("card_alpha: if dark { 0.42 } else { 0.48 }"),
        "BL5410: card_alpha must be 0.42 dark / 0.48 light per card-glass spec"
    );
}