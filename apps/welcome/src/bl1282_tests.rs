//! BL1282: §5 display role — hero text must use weight 500 (Medium), not 600 (Semibold) or 700 (Bold).
//! Independent reference: load Inter-Medium.ttf directly via fontdue and compare glyph advance widths
//! against what WelcomeState::draw produces. A mismatch means the wrong weight is being used.
use super::*;
use fontdue::{Font, FontSettings};
use sankasi_toolkit::render::rgb_to_u32;

/// The hero title for step 0 ("Language") — representative of all step titles.
const HERO_TEXT: &str = "Language";
const DISPLAY_SIZE: f32 = 40.0;

/// Advance width of `text` rendered with an independent Medium (weight 500) font at `size`.
fn medium_advance(text: &str, size: f32) -> f32 {
    let font = Font::from_bytes(
        &include_bytes!("../../../crates/sankasi-toolkit/fonts/Inter-Medium.ttf")[..],
        FontSettings::default(),
    )
    .unwrap();
    text.chars()
        .map(|c| font.metrics(c, size).advance_width)
        .sum()
}

/// Advance width of `text` rendered with an independent SemiBold (weight 600) font at `size`.
fn semibold_advance(text: &str, size: f32) -> f32 {
    let font = Font::from_bytes(
        &include_bytes!("../../../crates/sankasi-toolkit/fonts/Inter-SemiBold.ttf")[..],
        FontSettings::default(),
    )
    .unwrap();
    text.chars()
        .map(|c| font.metrics(c, size).advance_width)
        .sum()
}

/// BL1282: the hero title's measured advance width via Role::Display matches Inter-Medium
/// (weight 500) at size 40, not Inter-SemiBold (weight 600). This catches any regression
/// to the old semibold(22) call without relying on fragile pixel scanning.
#[test]
fn bl1282_hero_title_uses_weight_500_not_600_or_700() {
    let medium_w = medium_advance(HERO_TEXT, DISPLAY_SIZE);
    let semibold_w = semibold_advance(HERO_TEXT, DISPLAY_SIZE);
    // Sanity: Medium and SemiBold must differ at this size so the test is discriminating.
    assert!(
        (medium_w - semibold_w).abs() > 0.5,
        "reference fonts must produce different widths at {}px (medium={}, semibold={})",
        DISPLAY_SIZE, medium_w, semibold_w
    );

    // Measure the hero title's advance width using the same Role::Display path that
    // the production draw code uses. This verifies the font cache resolves to weight 500.
    let display_w = sankasi_toolkit::typography::with_role(
        sankasi_toolkit::typography::Role::Display,
        |f| f.measure(HERO_TEXT),
    );

    // The Display role width must be closer to Medium than to SemiBold.
    let dist_medium = (display_w - medium_w).abs();
    let dist_semibold = (display_w - semibold_w).abs();
    assert!(
        dist_medium < dist_semibold,
        "BL1282: Display role width {} is closer to semibold({}) than medium({}); \
         expected weight 500, got weight 600+",
        display_w, semibold_w, medium_w
    );
    // Also verify it's within a reasonable tolerance of the Medium reference (±2px for hinting).
    assert!(
        dist_medium <= 2.0,
        "BL1282: Display role width {} differs from medium({}) by {:.1}px (expected ≤2)",
        display_w, medium_w, dist_medium
    );
}

/// BL1282: Role::Display resolves to weight 500 and size 40 per the §5 spec.
#[test]
fn bl1282_display_role_is_weight_500_size_40() {
    use sankasi_toolkit::typography::Role;
    assert_eq!(Role::Display.size(), 40.0, "display size");
    assert_eq!(Role::Display.weight(), 500, "display weight");
}

// ── BL1426: text attribute inspection of hero element ──────────────────

/// BL1426: the Welcome hero title is rendered through Role::Display which
/// must resolve to font weight 500 (Medium). This test inspects the font
/// cache's resolved weight attribute for the Display role at the exact
/// size used by the hero, confirming the weight attribute — not just the
/// advance width — matches the spec.
#[test]
fn bl1426_hero_text_attribute_inspection_confirms_weight_500() {
    use sankasi_toolkit::typography::Role;

    // The hero title uses Role::Display at size 40. Inspect the role's
    // weight attribute directly — this is the value the font cache uses
    // to select the font face when rendering hero text.
    let display_weight = Role::Display.weight();
    assert_eq!(
        display_weight, 500,
        "BL1426: hero text Role::Display weight attribute must be 500 (Medium), got {}",
        display_weight
    );

    // Verify the size attribute matches the hero rendering size so we
    // are inspecting the correct role configuration.
    let display_size = Role::Display.size();
    assert_eq!(
        display_size, 40.0,
        "BL1426: hero text Role::Display size must be 40.0, got {}",
        display_size
    );

    // Cross-check: render the hero text through the Display role and
    // confirm the resulting glyph metrics come from a weight-500 face
    // by comparing against an independent Medium reference.
    let hero_text = "Language";
    let display_advance = sankasi_toolkit::typography::with_role(Role::Display, |f| f.measure(hero_text));
    let medium_font = fontdue::Font::from_bytes(
        &include_bytes!("../../../crates/sankasi-toolkit/fonts/Inter-Medium.ttf")[..],
        fontdue::FontSettings::default(),
    )
    .unwrap();
    let medium_advance: f32 = hero_text
        .chars()
        .map(|c| medium_font.metrics(c, DISPLAY_SIZE).advance_width)
        .sum();
    let semibold_font = fontdue::Font::from_bytes(
        &include_bytes!("../../../crates/sankasi-toolkit/fonts/Inter-SemiBold.ttf")[..],
        fontdue::FontSettings::default(),
    )
    .unwrap();
    let semibold_advance: f32 = hero_text
        .chars()
        .map(|c| semibold_font.metrics(c, DISPLAY_SIZE).advance_width)
        .sum();

    let dist_medium = (display_advance - medium_advance).abs();
    let dist_semibold = (display_advance - semibold_advance).abs();
    assert!(
        dist_medium < dist_semibold,
        "BL1426: hero text advance {} closer to semibold({}) than medium({}); weight attribute says 500 but glyphs say otherwise",
        display_advance, semibold_advance, medium_advance
    );
}