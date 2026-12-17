//! BL5618 (defect/51-typing-launcher, P0) loop #24: the reviews of 2026-12-15-2228 and 2026-12-16-0033 still kept the typed query
//! state on the list ("the search field smoky", "update results without moving the caret or dropping fallback content"). The next
//! step a query that matched nothing offers — searching the App Store for it — is the panel's one action, so it must be readable
//! whole and named to a screen reader the same way it is drawn.
//!
//! 1. the accessible name of the next step is read from `search_all::no_results`, the rows the shipped result list answers a query
//!    that matched nothing with: the whole next step with the query in quotes at its end, the only selectable row, and the same row
//!    `build_rows` puts on screen (same title, same command);
//! 2. that accessible name measures, at the size result labels are drawn at (`SEARCH_BODY_METRICS`, 13 px / 18 px), inside the
//!    width `draw_search_list` gives a label on the 440 px panel (`search_label_text_w`), so the next step is named in full and
//!    never truncated before the keycap.
//!
//! The tests print the measured widths (run with `--nocapture`).
use super::super::{
    draw::{SEARCH_BODY_METRICS, search_label_text_w},
    search_all as sa,
    text::TextRenderer,
};

/// The name a screen reader reads for the next step: its title, then its role, from the shared no-results rows.
fn accessible_name(query: &str) -> String {
    let rows = sa::no_results(query, 0);
    assert_eq!(rows.iter().filter(|r| r.item.is_some()).count(), 1, "one selectable next step: {rows:?}");
    let action = rows.iter().find(|r| r.item.is_some()).expect("the next step");
    assert_eq!(action.kind, sa::RowKind::Action);
    assert!(action.title.starts_with("Search the App Store for \u{201C}"), "{}", action.title);
    assert!(action.title.ends_with('\u{201D}'), "{}", action.title);
    format!("{} button", action.title)
}

#[test]
fn bl5618_loop24_next_step_is_named_to_a_screen_reader() {
    let name = accessible_name("typed-ok");
    assert_eq!(name, "Search the App Store for \u{201C}typed-ok\u{201D} button");
    // the name the screen reader reads is the row the shipped list draws
    let drawn = sa::build_rows(&[], "typed-ok", &[], &[], &[], 0);
    let drawn_action = drawn.iter().find(|r| r.item.is_some()).expect("the drawn next step");
    assert_eq!(drawn_action.title, name.strip_suffix(" button").unwrap());
    assert_eq!(drawn_action.cmd, sa::STORE_SEARCH_ACTION, "the row the bar runs for the next step");
    // the header states what matched nothing, with the query in it
    let header = &sa::no_results("typed-ok", 0)[0];
    assert_eq!((header.kind, header.title.as_str()), (sa::RowKind::Header, "No results for \u{201C}typed-ok\u{201D}"));
}

#[test]
fn bl5618_loop24_named_next_step_fits_the_drawn_row_width() {
    let (size, line) = SEARCH_BODY_METRICS;
    let mut text = TextRenderer::new(size);
    text.metrics = cosmic_text::Metrics::new(size, line);
    let text_w = search_label_text_w(sa::SEARCH_W as f32);
    let measured = text.measure_width(&accessible_name("typed-ok"));
    assert!(
        measured <= text_w,
        "the named next step {:.1} px must fit the {:.1} px a result label is given",
        measured,
        text_w
    );
    // and the quoted query alone stays a readable share of it (BL5618 loop #23 measured "typed-ok" at 232 px)
    let mut query_text = TextRenderer::new(size);
    let q = query_text.measure_width("\u{201C}typed-ok\u{201D}");
    assert!(q <= text_w / 2.0, "the quoted query {:.1} px", q);
    eprintln!("BL5618 loop #24: next step {:.1} px, quoted query {:.1} px, label room {:.1} px", measured, q, text_w);
}
