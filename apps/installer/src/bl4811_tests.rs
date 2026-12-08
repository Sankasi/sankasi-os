//! BL4811 (design loop 8, installer time zone): the active selection is identifiable before Next and the orphan country label is gone — a group heading whose zones fall outside the list viewport must not be drawn standing alone.

use super::*;
use crate::state::InstallerState;
use crate::timezone_screen::{self, visible_rows};
use crate::zone_list::{self, Row};

/// BL4811: the chosen zone is on screen (its row inside the viewport) before Next.
#[test]
fn bl4811_the_chosen_zone_row_is_in_the_viewport_before_next() {
    for id in ["Asia/Tokyo", "Europe/Berlin", "America/New_York", "UTC"] {
        let mut state = InstallerState::new(true);
        state.locale = "en_US.UTF-8".into();
        state.user.timezone = id.into();
        state.timezone_scroll = 0;
        state.timezone_scroll_to_selection();
        let shown: Vec<String> = visible_rows(&state)
            .into_iter()
            .filter_map(|(_, r)| if let Row::Zone(z) = r { Some(z.id) } else { None })
            .collect();
        assert!(shown.iter().any(|s| s == id),
            "BL4811: the chosen zone {id} must be visible before Next, showed {shown:?}");
    }
}

/// BL4811: no scroll position of the zone list ever ends its viewport on a bare
/// country heading — the orphan label the review screenshot showed.
#[test]
fn bl4811_no_orphan_country_heading_at_any_scroll_position() {
    for query in ["", "A", "S", "New", "land", "United"] {
        let mut state = InstallerState::new(true);
        state.locale = "en_US.UTF-8".into();
        state.timezone_search = query.into();
        let rows = zone_list::rows(query, "en_US.UTF-8");
        for scroll in 0..rows.len() {
            state.timezone_scroll = scroll;
            let visible = visible_rows(&state);
            if let Some((_, last)) = visible.last() {
                assert!(!matches!(last, Row::Heading(_)),
                    "BL4811: query {query:?} at scroll {scroll} leaves an orphan country heading at the viewport bottom");
            }
        }
    }
}

/// BL4811: the drawn screen for a filtered list keeps the heading only when one of
/// its zones is drawn right under it (spot check through the real painter's rows).
#[test]
fn bl4811_drawn_rows_pair_every_heading_with_a_zone() {
    let mut state = InstallerState::new(true);
    state.locale = "en_US.UTF-8".into();
    state.timezone_search = "New York".into();
    state.timezone_scroll = 0;
    state.timezone_scroll_to_selection();
    let visible = visible_rows(&state);
    assert!(matches!(visible.last(), Some((_, Row::Zone(_)))),
        "BL4811: the viewport must not end on a heading");
    assert!(visible.iter().any(|(_, r)| matches!(r, Row::Zone(z) if z.id == "America/New_York")),
        "BL4811: the chosen zone stays visible under its heading after filtering");
}
