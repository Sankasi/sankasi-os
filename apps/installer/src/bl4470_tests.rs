//! BL4470 (design loop 5 Dec): the timezone screen's tour sample state uses the
//! locale-derived proposal (America/New_York for en_US) so a row is selected,
//! and the selected row shows a checkmark, the full IANA identifier and the
//! current local time — making the chosen zone obvious before Next.

use super::*;
use crate::state::InstallerState;
use crate::timezone_screen;
use crate::zone_list;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

#[test]
fn bl4470_tour_default_timezone_is_the_locale_proposal_not_utc() {
    let state = InstallerState::new(true);
    assert_eq!(
        state.user.timezone, "America/New_York",
        "BL4470: the tour's sample state must use the en_US proposal so a row is selected"
    );
}

#[test]
fn bl4470_local_time_label_returns_hhmm_for_valid_zones() {
    let t = zone_list::local_time_label("America/New_York");
    assert!(
        t.len() == 5 && t.contains(':'),
        "BL4470: local_time_label must return HH:MM for a valid IANA zone, got '{t}'"
    );
    // UTC is also valid.
    let u = zone_list::local_time_label("UTC");
    assert!(
        u.len() == 5 && u.contains(':'),
        "BL4470: local_time_label must handle UTC, got '{u}'"
    );
    // Invalid zones return empty.
    assert_eq!(
        zone_list::local_time_label("Not/A_Zone"), "",
        "BL4470: invalid zones must return an empty string"
    );
}

#[test]
fn bl4470_selected_row_draws_checkmark_and_full_identifier_with_local_time() {
    let mut state = InstallerState::new(true);
    state.user.timezone = "America/New_York".into();
    let theme = Theme::dark();
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    buf.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    timezone_screen::draw(&mut buf, &theme, &mut font, 0, 0, 900, 508, &state);
    // The selected row must contain the checkmark glyph and the full IANA id.
    let pixels = buf.pixels();
    let (w, h) = buf.size_px();
    let accent = sankasi_toolkit::render::rgb_to_u32(theme.accent);
    // Scan for the checkmark: at least one accent-coloured pixel in the left
    // portion of the list area where the selected row sits.
    let mut accent_pixels = 0u32;
    for y in 0..h {
        for x in 0..(w / 3) {
            if pixels[(y * w + x) as usize] == accent {
                accent_pixels += 1;
            }
        }
    }
    assert!(
        accent_pixels > 10,
        "BL4470: the selected row must draw an accent checkmark (found {accent_pixels} accent pixels)"
    );
    // Source-level check: the draw path formats the full id and local time.
    let src = include_str!("timezone_screen.rs");
    assert!(
        src.contains("z.id") && src.contains("local_time_label"),
        "BL4470: the selected row must render the full IANA identifier and local time"
    );
    assert!(
        src.contains("\\u{2713}"),
        "BL4470: the selected row must render a checkmark glyph"
    );
}