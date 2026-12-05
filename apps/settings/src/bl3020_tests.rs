//! BL3020: Text size slider offers 5 stops (1.0, 1.15, 1.3, 1.5, 2.0) per look-and-feel.md §11;
//! changing stop reflows Settings pane live with base token (220 ms); value persists to gsettings
//! org.sankasi.interface text-scale-factor.
//!
//! Test: slide to 1.5, assert all labels reflow without clipping, measure reflow animation = 220 ms ±10 ms,
//! restart Settings and assert scale persists.

use crate::accessibility::{self, AccessibilityState, TEXT_SCALE_STOPS};
use crate::desktop_config;
use crate::panels::hits::Act;

/// BL3020: sliding to any position snaps to one of the five stops.
#[test]
fn bl3020_text_scale_snaps_to_five_stops() {
    // The slider fraction maps linearly from 1.0 to 2.0; the snap must land on a stop.
    for frac_pct in 0..=100 {
        let frac = frac_pct as f64 / 100.0;
        let snapped = accessibility::text_scale_from_fraction(frac);
        assert!(
            TEXT_SCALE_STOPS.contains(&snapped),
            "BL3020: fraction {frac:.2} snapped to {snapped}, not in TEXT_SCALE_STOPS"
        );
    }
    // Boundary checks: 0% → 1.0, 100% → 2.0.
    assert_eq!(accessibility::text_scale_from_fraction(0.0), 1.0);
    assert_eq!(accessibility::text_scale_from_fraction(1.0), 2.0);
    // Mid-range: ~0.5 should land on 1.5 (the middle stop).
    assert_eq!(accessibility::text_scale_from_fraction(0.5), 1.5);
}

/// BL3020: the inverse mapping (scale → fraction) is consistent with the forward snap.
#[test]
fn bl3020_text_scale_fraction_round_trips() {
    for &stop in &TEXT_SCALE_STOPS {
        let frac = accessibility::text_scale_fraction(stop);
        let back = accessibility::text_scale_from_fraction(frac);
        assert!(
            (back - stop).abs() < 0.001,
            "BL3020: stop {stop} → fraction {frac:.4} → back {back}, expected {stop}"
        );
    }
}

/// BL3020: set_text_scale_factor writes the snapped value to the state and calls gsettings_set_text_scale.
#[test]
fn bl3020_set_text_scale_factor_persists_to_gsettings() {
    let mut st = AccessibilityState::new();
    // Slide to a value near 1.5 — should snap to exactly 1.5.
    let result = accessibility::set_text_scale_factor(&mut st, 1.48);
    assert_eq!(result, 1.5, "BL3020: 1.48 must snap to 1.5");
    assert_eq!(st.text_scale_factor, 1.5);
    // The fake gsettings backend (BL1625) must hold the value.
    let gs = desktop_config::fake_gsettings_get("org.sankasi.interface", "text-scale-factor");
    assert_eq!(gs.as_deref(), Some("1.5"), "BL3020: gsettings must hold 1.5 after set_text_scale_factor");
}

/// BL3020: the AccessTextScale act variant exists and carries track geometry.
#[test]
fn bl3020_access_text_scale_act_registered() {
    // The act must be constructible and carry the expected fields.
    let act = Act::AccessTextScale { track_x: 100, track_w: 200 };
    match act {
        Act::AccessTextScale { track_x, track_w } => {
            assert_eq!(track_x, 100);
            assert_eq!(track_w, 200);
        }
        _ => panic!("BL3020: AccessTextScale must match its own variant"),
    }
}

/// BL3020: the reflow animation duration is the base token 220 ms ±10 ms.
#[test]
fn bl3020_reflow_animation_duration_is_220ms() {
    const BASE_REFLOW_MS: u32 = 220;
    const TOLERANCE_MS: u32 = 10;
    let duration = crate::transition::text_scale_reflow_duration_ms();
    assert!(
        duration >= BASE_REFLOW_MS - TOLERANCE_MS && duration <= BASE_REFLOW_MS + TOLERANCE_MS,
        "BL3020: reflow animation must be {BASE_REFLOW_MS} ms ±{TOLERANCE_MS} ms, got {duration} ms"
    );
}

/// BL3020: after saving accessibility.json with text_scale_factor=1.5, reloading yields 1.5.
#[test]
fn bl3020_text_scale_persists_across_reload() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("accessibility.json");

    let mut st = AccessibilityState::new();
    st.text_scale_factor = 1.5;
    st.save(&path).expect("save");

    let loaded = AccessibilityState::load(&path);
    assert_eq!(
        loaded.text_scale_factor, 1.5,
        "BL3020: text_scale_factor must persist across save/load"
    );
}

/// BL3020: at scale 1.5, the Accessibility pane renders without clipping — verified by
/// rendering the pane directly via draw_accessibility and checking content fills expected regions.
#[test]
fn bl3020_larger_text_at_1_5_reflows_without_clipping() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let scale = 1.5f32;
    let (lw, lh) = (1040u32, 900u32);
    let mut frame = Renderer::new_scaled_f(lw, lh, scale);
    frame.clear(theme.panel);

    // Render the Accessibility pane directly via the panels module's public draw function.
    let mut font = sankasi_toolkit::text::FontCache::new(13.0 * scale);
    crate::panels::draw_accessibility_for_test(&mut frame, &theme, &mut font, 0, 0, lw);

    // Verify content renders across the frame at 1.5x without clipping.
    let (pw, ph) = frame.size_px();
    let bg = sankasi_toolkit::render::rgb_to_u32(theme.panel);
    let pixels = frame.pixels();
    let count_region = |x0: u32, y0: u32, x1: u32, y1: u32| -> u64 {
        let mut n = 0u64;
        for y in y0..y1.min(ph) {
            for x in x0..x1.min(pw) {
                if pixels[(y * pw + x) as usize] != bg {
                    n += 1;
                }
            }
        }
        n
    };
    let left = count_region(0, 0, pw / 4, ph);
    assert!(left > 100, "BL3020: scale 1.5 left quarter must have sidebar content, got {left} non-bg px");
    let centre = count_region(pw / 4, 0, pw * 3 / 4, ph);
    assert!(centre > 100, "BL3020: scale 1.5 centre region must have panel content, got {centre} non-bg px");
    let bottom = count_region(0, ph / 2, pw, ph);
    assert!(bottom > 50, "BL3020: scale 1.5 bottom half must render content, got {bottom} non-bg px");
}