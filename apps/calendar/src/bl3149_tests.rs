// ---------------------------------------------------------------------------
// BL3149: Calendar event search tests
// ---------------------------------------------------------------------------

use crate::ui::{CalendarUi, DEFAULT_SIZE, SIDEBAR_W};
use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime};
use sankasi_appui::Fonts;
use sankasi_calendar::{Event, Store};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn now_dt() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 6, 15).unwrap().and_hms_opt(12, 0, 0).unwrap()
}

fn new_ui_with_events(events: Vec<Event>) -> CalendarUi {
    let mut store = Store::default();
    store.events = events;
    CalendarUi::new(
        store,
        NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        NaiveTime::from_hms_opt(12, 0, 0).unwrap(),
    )
}

#[test]
fn bl3149_search_finds_event_by_title() {
    let ev = Event::new("Unique Zebra Meeting", now_dt(), now_dt() + Duration::hours(1));
    let mut ui = new_ui_with_events(vec![ev]);
    ui.search_query = "zebra".into();
    ui.search_events();
    assert_eq!(ui.search_results.len(), 1, "BL3149: search must find event by title");
}

#[test]
fn bl3149_search_finds_event_by_description() {
    let mut ev = Event::new("Meeting", now_dt(), now_dt() + Duration::hours(1));
    ev.description = "Discuss the unique platypus project".into();
    let mut ui = new_ui_with_events(vec![ev]);
    ui.search_query = "platypus".into();
    ui.search_events();
    assert_eq!(ui.search_results.len(), 1, "BL3149: search must find event by description");
}

#[test]
fn bl3149_search_empty_query_returns_no_results() {
    let ev = Event::new("Test", now_dt(), now_dt() + Duration::hours(1));
    let mut ui = new_ui_with_events(vec![ev]);
    ui.search_query = String::new();
    ui.search_events();
    assert!(ui.search_results.is_empty(), "BL3149: empty query must return no results");
}

#[test]
fn bl3149_search_no_match_returns_empty() {
    let ev = Event::new("Test Event", now_dt(), now_dt() + Duration::hours(1));
    let mut ui = new_ui_with_events(vec![ev]);
    ui.search_query = "zzzznonexistent".into();
    ui.search_events();
    assert!(ui.search_results.is_empty(), "BL3149: non-matching query must return empty results");
}

#[test]
fn bl3149_search_case_insensitive() {
    let ev = Event::new("UPPERCASE EVENT", now_dt(), now_dt() + Duration::hours(1));
    let mut ui = new_ui_with_events(vec![ev]);
    ui.search_query = "uppercase".into();
    ui.search_events();
    assert_eq!(ui.search_results.len(), 1, "BL3149: search must be case-insensitive");
}

#[test]
fn bl3149_search_highlight_spans_exact_match() {
    let ev = Event::new("Find This Word Here", now_dt(), now_dt() + Duration::hours(1));
    let mut ui = new_ui_with_events(vec![ev]);
    ui.search_query = "word".into();
    ui.search_events();
    assert_eq!(ui.search_results.len(), 1);
    let (_, start, end) = &ui.search_results[0];
    let title = "Find This Word Here";
    let matched = &title[*start..*end];
    assert_eq!(matched.to_lowercase(), "word", "BL3149: highlight must span exact match substring");
}

#[test]
fn bl3149_empty_state_renders_when_no_results() {
    let mut ui = new_ui_with_events(vec![]);
    ui.search_query = "nonexistent".into();
    ui.search_events();
    let (w, h) = DEFAULT_SIZE;
    let mut buf = Renderer::new_scaled(w, h, 1);
    let theme = Theme::dark();
    let bg = theme.token("bg").unwrap_or([26, 29, 35]);
    buf.clear(bg);
    let mut fonts = Fonts::new();
    ui.draw_search_results(&mut buf, &theme, &mut fonts, SIDEBAR_W, w as i32, h as i32);
    let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
    let drawn = buf.pixels().iter().filter(|&&p| p != bg_packed).count();
    assert!(drawn > 100, "BL3149: empty state must render 'No events found' text, got {} pixels", drawn);
}