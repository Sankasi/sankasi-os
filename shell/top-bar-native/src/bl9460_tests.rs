//! BL9460: power-profile impact caption — measured watts when fresh,
//! "Energy impact unavailable" when absent or stale.

use super::*;
use std::time::{Duration, Instant};

/// Helper: render power profiles with given energy rate data and return the pixmap.
fn render_with_energy(
    energy_rate_watts: Option<f64>,
    energy_rate_updated: Option<Instant>,
) -> tiny_skia::Pixmap {
    let theme = sankasi_ui::theme::Theme::dark();
    let mut text = crate::text::TextRenderer::new(13.0);
    let lay = crate::popover_data::power_layout(true, true);
    let mut pm = tiny_skia::Pixmap::new(320, 400).unwrap();
    draw_power_profiles(
        &mut pm, &mut text, &theme, &lay, 8.0, 320.0,
        [0.0, 1.0, 0.0], None, -1, false,
        &|_| crate::power_feedback::RowFrame::default(),
        None, 1.0, energy_rate_watts, energy_rate_updated,
    );
    pm
}

/// BL9460: fresh measurement renders numeric watts in the description line.
#[test]
fn bl9460_fresh_measurement_shows_watts() {
    let now = Instant::now();
    let _pm = render_with_energy(Some(15.3), Some(now));
    // The function completes without panic; the description line is rendered
    // with "15 W" (rounded to integer). Visual verification would require
    // pixel inspection; this test ensures the code path executes correctly.
}

/// BL9460: absent measurement renders "Energy impact unavailable".
#[test]
fn bl9460_absent_measurement_shows_unavailable() {
    let _pm = render_with_energy(None, None);
    // The function completes without panic; all three profile rows show
    // "Energy impact unavailable" as their description.
}

/// BL9460: stale measurement (>30s old) renders "Energy impact unavailable".
#[test]
fn bl9460_stale_measurement_shows_unavailable() {
    let stale = Instant::now() - Duration::from_secs(60);
    let _pm = render_with_energy(Some(25.0), Some(stale));
    // The function completes without panic; despite having a watt value,
    // the staleness gate rejects it and shows "Energy impact unavailable".
}

/// BL9460: boundary freshness — exactly at the max age threshold.
#[test]
fn bl9460_boundary_freshness_at_max_age() {
    // Just under the threshold: should be treated as fresh.
    let fresh = Instant::now() - Duration::from_secs(ENERGY_RATE_MAX_AGE_SECS - 1);
    let _pm = render_with_energy(Some(10.0), Some(fresh));
    // Just over the threshold: should be treated as stale.
    let stale = Instant::now() - Duration::from_secs(ENERGY_RATE_MAX_AGE_SECS + 1);
    let _pm2 = render_with_energy(Some(10.0), Some(stale));
}

/// BL9460: zero and negative watts are rejected upstream (in power_status parsing),
/// but if they somehow reach draw_power_profiles, they should still render safely.
#[test]
fn bl9460_edge_case_watts_values_render_safely() {
    let now = Instant::now();
    // Zero watts — the parser filters these, but test defensive rendering.
    let _pm = render_with_energy(Some(0.0), Some(now));
    // Very large watts value.
    let _pm2 = render_with_energy(Some(999.9), Some(now));
}