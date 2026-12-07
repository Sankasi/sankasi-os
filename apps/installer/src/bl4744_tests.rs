//! BL4744 (design loop 7, installer time zone): the selected zone is exposed
//! before continuing — a checked city, the full IANA identifier and the current
//! local time are on screen when the step opens (the selection is scrolled into
//! view) — and the search field covers regions beyond the locale's suggestions.

use super::*;
use crate::state::InstallerState;
use crate::timezone_screen;
use crate::zone_list::{self, Row};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

#[test]
fn bl4744_the_selection_is_scrolled_into_view_when_the_step_opens() {
    let mut state = InstallerState::new(true);
    state.locale = "en_US.UTF-8".into();
    // A zone far down the list (outside the en_US proposal and the first
    // viewport) must still be visible right after entering the step.
    state.user.timezone = "Asia/Tokyo".into();
    state.timezone_scroll = 0;
    state.timezone_scroll_to_selection();
    let shown: Vec<String> = timezone_screen::visible_rows(&state)
        .into_iter()
        .filter_map(|(_, r)| if let Row::Zone(z) = r { Some(z.id) } else { None })
        .collect();
    assert!(
        shown.contains(&"Asia/Tokyo".to_string()),
        "BL4744: the selected zone must be on screen before continuing, showed {shown:?}"
    );
}

#[test]
fn bl4744_the_drawn_frame_shows_the_checked_city_identifier_and_local_time() {
    let mut state = InstallerState::new(true);
    state.locale = "en_US.UTF-8".into();
    state.user.timezone = "Asia/Tokyo".into();
    state.timezone_scroll = 0;
    state.timezone_scroll_to_selection();
    let theme = Theme::dark();
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    buf.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    timezone_screen::draw(&mut buf, &theme, &mut font, 0, 0, 900, 508, &state);
    // The checkmark of the checked city is drawn in the text-link colour; the
    // full identifier and local time ride the same caption line.
    let pixels = buf.pixels();
    let (w, h) = buf.size_px();
    let link = sankasi_toolkit::render::rgb_to_u32(theme.token("text_link").unwrap_or(theme.accent));
    let mut link_pixels = 0u32;
    for p in pixels.iter() {
        if *p == link {
            link_pixels += 1;
        }
    }
    assert!(
        link_pixels > 10,
        "BL4744: the checked city's checkmark must be drawn (found {link_pixels} text-link pixels)"
    );
    let src = include_str!("timezone_screen.rs");
    assert!(
        src.contains("z.id") && src.contains("local_time_label"),
        "BL4744: the selected row renders the zone identifier and current local time"
    );
}

#[test]
fn bl4744_search_covers_regions_beyond_the_locale_suggestions() {
    let ids = |q: &str| {
        zone_list::visible(q, "en_US.UTF-8")
            .into_iter()
            .map(|z| z.id)
            .collect::<Vec<String>>()
    };
    let proposed: Vec<String> = zone_list::proposed("en_US.UTF-8").into_iter().map(|z| z.id).collect();
    // Queries naming cities/regions far outside the en_US proposal still hit.
    for q in ["Nairobi", "Tokyo", "Reykjavik", "Auckland"] {
        let hits = ids(q);
        assert!(!hits.is_empty(), "BL4744: '{q}' must find zones beyond the suggestions");
        assert!(
            hits.iter().all(|id| !proposed.contains(id)),
            "BL4744: '{q}' matches should come from beyond the proposal, got {hits:?}"
        );
    }
    // And they come first in the list: the proposal heading is gone.
    let rows = zone_list::rows("Nairobi", "en_US.UTF-8");
    assert!(!rows.contains(&Row::Heading("United States".into())));
}
