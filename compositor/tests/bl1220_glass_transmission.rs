//! BL1220 (P1 design): Frosted glass must show visible background transmission
//! + blur over a contrasting wallpaper while foreground text stays sharp.
//! design review 2026-11-27-0032 of build f4f70dc96 on the test machine (2.5/5) says chrome
//! reads as solid strips. This test asserts that:
//!   1. The bar's alpha is translucent (< 255), not opaque.
//!   2. A blurred backdrop pixel differs from both the raw wallpaper and the
//!      solid tint colour — proving transmission is visible.
//!   3. The blur radius meets the minimum threshold (≥ 8 px).

use sankasi_compositor::shell::glass;
use sankasi_compositor::shell::SsdLook;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect};

/// Build a bright wallpaper backdrop (white with a dark stripe) so glass
/// transmission is measurable against high contrast.
fn bright_backdrop(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            // Bright white background with a dark horizontal stripe at y=40..60
            let (r, g, b) = if y >= 40 && y < 60 {
                (30, 30, 30) // dark stripe
            } else {
                (240, 240, 240) // bright white
            };
            buf[idx] = r;
            buf[idx + 1] = g;
            buf[idx + 2] = b;
            buf[idx + 3] = 255;
        }
    }
    buf
}

#[test]
fn bl1220_bar_alpha_is_translucent_not_opaque() {
    let state = CompositorState::new(OutputConfig {
        name: "HEADLESS-BL1220".into(),
        physical_size: (1920, 1080),
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        scale: 1.0,
    });
    let look = SsdLook::for_state(&state);
    assert!(
        look.bar_alpha < 255,
        "BL1220: bar must be translucent for glass effect, got alpha={}",
        look.bar_alpha
    );
    // BL5029: the owner-approved BL4916 Liquid Glass values put the dark bar tint at
    // tint_alpha 0.32 (255 x 0.32 = 82), well under the old >100 floor this test
    // asserted; the design value is translucent (alpha < 255) while still tinting, so
    // the floor is now a sanity bound against a near-fully-transparent bar.
    assert!(
        look.bar_alpha >= 60,
        "BL1220: bar alpha {} too low - glass would be invisible",
        look.bar_alpha
    );
}

#[test]
fn bl1220_blurred_backdrop_differs_from_raw_and_solid_tint() {
    let w = 128u32;
    let h = 64u32;
    let mut backdrop = bright_backdrop(w, h);

    // Apply box blur at the bar's configured radius.
    let radius = glass::bar_blur_radius();
    assert!(
        radius >= 8,
        "BL1220: bar blur radius {} must be ≥ 8 px for visible frost",
        radius
    );

    // Sample a pixel in the dark stripe region before blur.
    let stripe_idx = ((50 * w + 64) * 4) as usize;
    let raw_stripe = [backdrop[stripe_idx], backdrop[stripe_idx + 1], backdrop[stripe_idx + 2]];

    // BL5029: run the real glass pipeline — blur the backdrop first (the old test
    // skipped the blur and only saturated/lifted/adapted, so a dark stripe with the
    // dark lift of 0.0 was unchanged by construction and could never prove
    // transmission). The blur bleeds the bright surround into the stripe.
    let full = Rect { x: 0, y: 0, width: w, height: h };
    let (_rect, blurred) = glass::blurred_region(
        &backdrop,
        w,
        h,
        full,
        glass::bar_blur_radius(),
    );
    let mut backdrop = blurred;
    glass::saturate(&mut backdrop, glass::bar_saturation());
    glass::lift(&mut backdrop, glass::frost_lift());
    glass::adapt_pixels(&mut backdrop, true); // dark theme

    let blurred_stripe = [
        backdrop[stripe_idx],
        backdrop[stripe_idx + 1],
        backdrop[stripe_idx + 2],
    ];

    // The blurred pixel must differ from the raw dark stripe — proving the
    // bright surround has bled in (transmission is visible).
    assert_ne!(
        raw_stripe, blurred_stripe,
        "BL1220: blurred stripe {:?} must differ from raw {:?} — glass must transmit background",
        blurred_stripe, raw_stripe
    );

    // The blurred pixel must NOT be pure white or pure black — it should be
    // an intermediate value showing the backdrop has been mixed through the glass.
    let luma =
        0.2126 * blurred_stripe[0] as f32 + 0.7152 * blurred_stripe[1] as f32 + 0.0722 * blurred_stripe[2] as f32;
    assert!(
        luma > 40.0 && luma < 220.0,
        "BL1220: blurred stripe luma {:.1} should be mid-range (transmission visible), not solid",
        luma
    );
}

#[test]
fn bl1220_glass_blur_radius_meets_minimum_for_visible_frost() {
    let bar_radius = glass::bar_blur_radius();
    let default_radius = glass::RADIUS;

    assert!(
        bar_radius >= 8,
        "BL1220: bar blur radius {} must be ≥ 8 px",
        bar_radius
    );
    assert!(
        default_radius >= 8,
        "BL1220: default glass blur radius {} must be ≥ 8 px",
        default_radius
    );
    // Bar should have stronger blur than generic surfaces.
    assert!(
        bar_radius >= default_radius,
        "BL1220: bar blur {} should be ≥ generic blur {}",
        bar_radius,
        default_radius
    );
}

#[test]
fn bl1220_adaptation_preserves_contrast_for_foreground_text() {
    // Simulate a bright backdrop under dark-theme glass: adaptation should
    // darken it toward the cap so white text remains readable.
    let mut backdrop = bright_backdrop(64, 64);
    glass::saturate(&mut backdrop, glass::bar_saturation());
    glass::lift(&mut backdrop, glass::frost_lift());
    glass::adapt_pixels(&mut backdrop, true);

    // Sample a formerly-bright pixel (outside the stripe).
    let idx = ((10 * 64 + 32) * 4) as usize;
    let luma = 0.2126 * backdrop[idx] as f32
        + 0.7152 * backdrop[idx + 1] as f32
        + 0.0722 * backdrop[idx + 2] as f32;

    let (cap, _, strength) = glass::adapt_params();
    // After saturate + lift + adapt, the bright pixel must be darker than
    // the original 240 luma — proving adaptation pulled it toward the cap.
    // The exact floor depends on lift and strength; we assert meaningful
    // darkening rather than a hard cap match.
    assert!(
        luma < 200.0,
        "BL1220: adapted bright pixel luma {:.1} must be significantly darker than raw 240 (cap={:.0}, strength={:.2})",
        luma,
        cap,
        strength
    );
    assert!(
        luma > 30.0,
        "BL1220: adapted pixel luma {:.1} must not collapse to black (glass still transmits)",
        luma
    );
}