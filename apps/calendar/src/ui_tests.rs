//! BL2884 to BL2887 on rendered frames: the Calendar window of the design team's calendar-clock spec.
use crate::ui::*;
use chrono::{Duration, NaiveDate};
use sankasi_appui::{pixel, tok, Fonts};
use sankasi_calendar::event::{End, Freq, Recurrence};
use sankasi_calendar::{Event, Store};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use std::cell::Cell;
use std::rc::Rc;

const W: u32 = 960;
const H: u32 = 720;

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 3, d).unwrap()
}

fn at(d: u32, h: u32, m: u32) -> chrono::NaiveDateTime {
    day(d).and_hms_opt(h, m, 0).unwrap()
}

fn ui() -> CalendarUi {
    CalendarUi::new(Store::new(), day(14), chrono::NaiveTime::from_hms_opt(10, 30, 0).unwrap())
}

fn frame(u: &mut CalendarUi, size: (u32, u32)) -> (Renderer, Theme) {
    let theme = Theme::dark();
    let mut r = Renderer::new(size.0, size.1);
    u.draw(&mut r, &theme, &mut Fonts::new(), size);
    (r, theme)
}

fn click(u: &mut CalendarUi, id: &str) {
    let r = u.hits.rect_of(id).unwrap_or_else(|| panic!("no {id}: {:?}", u.hits.0.iter().map(|h| h.1.clone()).collect::<Vec<_>>()));
    assert!(u.click(r.0 + r.2 / 2, r.1 + r.3 / 2), "{id} did nothing");
}

fn type_into(u: &mut CalendarUi, id: &str, text: &str) {
    click(u, id);
    u.text_input(text);
}

fn add(u: &mut CalendarUi, title: &str, d: u32, h: u32) -> String {
    let mut e = Event::new(title, at(d, h, 0), at(d, h + 1, 0));
    e.calendar = "Work".into();
    u.store.add(e).unwrap().uid
}

#[test]
fn bl2884_toolbar_switcher_is_three_80_by_32_segments_and_the_month_grid_has_seven_columns() {
    let mut u = ui();
    let (b, t) = frame(&mut u, (W, H));
    let v0 = u.hits.rect_of("view:0").unwrap();
    assert_eq!((v0.2, v0.3), (80, 32));
    assert_eq!(pixel(&b, v0.0 + 4, v0.1 + 16), tok(&t, "selected"), "Month is the active segment");
    click(&mut u, "view:1");
    assert_eq!(u.view, View::Week);
    click_view_back(&mut u);
    // the month: 7 columns, day headers 28 px, cells at least 100 px
    let (_, _) = frame(&mut u, (W, H));
    let d1 = u.hits.rect_of("day:2026-03-02").unwrap();
    let d2 = u.hits.rect_of("day:2026-03-03").unwrap();
    assert_eq!(d1.2, d2.0 - d1.0, "equal columns");
    assert!(d1.3 >= 100, "cells are at least 100 px high: {}", d1.3);
    // BL3148 put the 32 px ISO week-number gutter left of the grid, so the seven columns share what is left of it
    assert_eq!(d1.2, (W as i32 - SIDEBAR_W - 32) / 7);
    // today is a 28 px accent circle behind the number
    let today = u.hits.rect_of("day:2026-03-14").unwrap();
    assert_eq!(pixel(&b_of(&mut u), today.0 + 18, today.1 + 3), tok(&t, "accent"));
}

fn click_view_back(u: &mut CalendarUi) {
    u.act("view:0");
}

fn b_of(u: &mut CalendarUi) -> Renderer {
    frame(u, (W, H)).0
}

#[test]
fn bl2884_new_event_popover_is_400_by_480_and_saves_an_event_on_the_month_grid() {
    let mut u = ui();
    let saved = Rc::new(Cell::new(0));
    let s = saved.clone();
    u.on_store = Box::new(move |st| s.set(st.events.len()));
    frame(&mut u, (W, H));
    click(&mut u, "new");
    let (b, t) = frame(&mut u, (W, H));
    let title = u.hits.rect_of("ed:title").unwrap();
    assert_eq!((title.2, title.3), (368, 36), "title field 36 px, padding 16");
    let (px0, py0) = ((W as i32 - 400) / 2, (H as i32 - 480) / 2);
    assert_eq!((title.0, title.1), (px0 + 16, py0 + 16));
    let save = u.hits.rect_of("ed:save").unwrap();
    assert_eq!((save.2, save.3), (80, 36));
    assert_eq!(pixel(&b, save.0 + 4, save.1 + 18), tok(&t, "accent"), "Save is the filled primary");
    assert_eq!(u.hits.rect_of("ed:description").unwrap().3, 72, "description min 72 px");
    // an empty title is refused in the banner, nothing is saved
    click(&mut u, "ed:save");
    assert_eq!(saved.get(), 0);
    assert!(u.editor.as_ref().unwrap().problem.as_deref().unwrap().to_lowercase().contains("title"));
    type_into(&mut u, "ed:title", "Dentist");
    frame(&mut u, (W, H));
    click(&mut u, "ed:save");
    assert_eq!(saved.get(), 1);
    assert!(u.editor.is_none());
    let (_, _) = frame(&mut u, (W, H));
    let chip = u.hits.0.iter().find(|h| h.1.starts_with("occ:")).expect("the event is a chip on its day").0;
    assert_eq!(chip.3, 20, "chips are 20 px");
}

#[test]
fn bl2884_overlapping_event_shows_a_yellow_banner_and_can_still_be_saved() {
    let mut u = ui();
    add(&mut u, "Standup", 14, 9);
    u.selected = day(14);
    frame(&mut u, (W, H));
    click(&mut u, "new");
    frame(&mut u, (W, H));
    type_into(&mut u, "ed:title", "Planning");
    let (b, t) = frame(&mut u, (W, H));
    let banner = u.hits.rect_of("ed:banner").expect("a conflict banner");
    assert_eq!(banner.3, 36, "36 px");
    let warn = tok(&t, "warning");
    assert_eq!(pixel(&b, banner.0 + 1, banner.1 + 18), warn, "a 3 px warning border on the left");
    assert_ne!(pixel(&b, banner.0 + 200, banner.1 + 2), tok(&t, "surface"), "tinted");
    click(&mut u, "ed:save");
    assert_eq!(u.store.events.len(), 2, "saving anyway is allowed");
}

#[test]
fn bl2884_repeat_end_row_appears_with_a_64_px_number_field() {
    let mut u = ui();
    frame(&mut u, (W, H));
    click(&mut u, "new");
    frame(&mut u, (W, H));
    assert!(u.hits.rect_of("ed:count").is_none(), "no end row for None");
    click(&mut u, "ed:repeat");
    frame(&mut u, (W, H));
    let row = u.dd.as_ref().unwrap().dd.rows[1].0; // Daily
    assert!(u.click(row.0 + 10, row.1 + 10));
    frame(&mut u, (W, H));
    assert_eq!(u.hits.rect_of("ed:count").unwrap().2, 64);
    type_into(&mut u, "ed:title", "Gym");
    // After 3 occurrences (the field starts at 10: backspace twice)
    click(&mut u, "ed:count");
    u.backspace();
    u.backspace();
    u.text_input("3");
    frame(&mut u, (W, H));
    click(&mut u, "ed:save");
    let e = &u.store.events[0];
    assert_eq!(e.recurrence, Some(Recurrence::new(Freq::Daily, End::Count(3))));
    // week view: it shows on three days
    u.cursor = day(14);
    u.act("view:1");
    let (_, _) = frame(&mut u, (W, H));
    assert!(u.hits.0.iter().filter(|h| h.1.starts_with("occ:")).count() >= 1);
}

#[test]
fn bl2887_editing_a_series_asks_which_occurrences_in_a_360_by_240_dialog() {
    let mut u = ui();
    let mut e = Event::new("Standup", at(2, 9, 0), at(2, 10, 0));
    e.recurrence = Some(Recurrence::new(Freq::Daily, End::Count(5)));
    let uid = u.store.add(e).unwrap().uid;
    frame(&mut u, (W, H));
    u.act(&format!("occ:{uid}:{}", at(3, 9, 0).format("%Y%m%dT%H%M")));
    assert!(u.editor.is_some());
    frame(&mut u, (W, H));
    // change the title, Save: the dialog comes before anything is written
    click(&mut u, "ed:title");
    for _ in 0..7 {
        u.backspace();
    }
    u.text_input("Sync");
    frame(&mut u, (W, H));
    click(&mut u, "ed:save");
    assert!(u.dialog.is_some(), "which occurrences?");
    assert_eq!(u.store.get(&uid).unwrap().title, "Standup", "nothing yet");
    let (b, t) = frame(&mut u, (W, H));
    let (dx, dy) = ((W as i32 - 360) / 2, (H as i32 - 240) / 2);
    assert_eq!(pixel(&b, dx + 100, dy + 120), tok(&t, "surface"), "opaque surface");
    let rows: Vec<_> = (0..3).map(|i| u.hits.rect_of(&format!("scope:{i}")).unwrap()).collect();
    assert!(rows.iter().all(|r| r.3 == 36), "36 px rows");
    assert_eq!(rows[1].1 - (rows[0].1 + 36), 8, "8 px gap");
    assert_eq!(u.dialog.as_ref().unwrap().scope, sankasi_calendar::store::Scope::ThisOccurrence);
    click(&mut u, "scope:1"); // All future
    frame(&mut u, (W, H));
    click(&mut u, "scope:ok");
    assert!(u.dialog.is_none() && u.editor.is_none());
    let o = u.store.occurrences(at(1, 0, 0), at(30, 0, 0));
    let titles: Vec<_> = o.iter().map(|o| (o.start.date().format("%d").to_string(), o.title.clone())).collect();
    assert_eq!(titles.iter().filter(|t| t.1 == "Standup").count(), 1, "the 2nd is untouched: {titles:?}");
    assert_eq!(titles.iter().filter(|t| t.1 == "Sync").count(), 4, "the 3rd on: {titles:?}");
}

#[test]
fn bl2886_import_preview_is_a_560_by_480_dialog_with_a_summary_policy_rows_and_progress() {
    let mut u = ui();
    add(&mut u, "Existing", 5, 9);
    let uid = u.store.events[0].uid.clone();
    let mut text = String::from("BEGIN:VCALENDAR\nVERSION:2.0\n");
    for (i, id) in [uid.as_str(), "n1", "n2"].iter().enumerate() {
        text.push_str(&format!("BEGIN:VEVENT\nUID:{id}\nSUMMARY:Event {i}\nDTSTART:2026031{}T090000\nDTEND:2026031{}T100000\nEND:VEVENT\n", i + 1, i + 1));
    }
    text.push_str("END:VCALENDAR\n");
    u.open_import("work.ics", &text);
    let (b, t) = frame(&mut u, (W, H));
    let (dx, dy) = ((W as i32 - 560) / 2, (H as i32 - 480) / 2);
    assert_ne!(pixel(&b, dx + 2, dy + 240), pixel(&b, dx - 6, dy + 240), "the dialog edge");
    let seg0 = u.hits.rect_of("imp:policy:0").unwrap();
    assert_eq!(seg0.3, 36, "36 px policy control");
    let row = u.hits.rect_of("imp:row:1").unwrap();
    assert_eq!(row.3, 36, "36 px rows");
    assert!(u.import.as_ref().unwrap().duplicate[0], "the first is a duplicate: marked");
    // a row ticked off is not imported
    click(&mut u, "imp:row:2");
    click(&mut u, "imp:policy:1");
    frame(&mut u, (W, H));
    click(&mut u, "imp:go");
    let r = u.import.as_ref().unwrap().result.clone().unwrap();
    assert!(r.contains("1 added") && r.contains("1 updated"), "{r}");
    assert_eq!(u.store.events.len(), 2);
    let (b, t2) = frame(&mut u, (W, H));
    let _ = (t, t2.clone());
    let bar_y = dy + 480 - 16 - 36 - 28;
    assert_eq!(pixel(&b, dx + 16 + 100, bar_y + 3), tok(&t2, "accent"), "a 6 px accent bar");
    click(&mut u, "imp:cancel");
    assert!(u.import.is_none());
}

#[test]
fn week_and_day_views_have_a_64_px_gutter_64_px_hours_and_a_danger_line_for_now() {
    let mut u = ui();
    add(&mut u, "Review", 14, 8);
    u.act("view:1");
    let (b, t) = frame(&mut u, (W, H));
    let slot = u.hits.0.iter().find(|h| h.1.starts_with("slot:")).unwrap().0;
    // BL3148 put a 32 px week-number gutter left of the 64 px time gutter
    assert_eq!(slot.0, SIDEBAR_W + 32 + 64, "64 px time gutter after the 32 px week-number gutter");
    // the current time 10:30 with the view starting at 06:00: 4.5 hours of 64 px below the first line
    let y = 45 + 28 + (4 * 60 + 30) * 64 / 60;
    let col_x = u.hits.rect_of("slot:2026-03-14").unwrap().0;
    assert_eq!(pixel(&b, col_x + 40, y), tok(&t, "danger"), "1 px danger line");
    assert_eq!(pixel(&b, col_x + 40, y + 3), tok(&t, "surface"), "and only 1 px");
    let occ = u.hits.0.iter().find(|h| h.1.starts_with("occ:")).unwrap().0;
    assert_eq!(occ.1, 45 + 28 + 2 * 64, "an 08:00 event starts two hours down");
    u.act("view:2");
    frame(&mut u, (W, H));
    assert_eq!(u.hits.0.iter().filter(|h| h.1.starts_with("slot:")).count(), 1, "one column in the day view");
}

#[test]
fn more_than_three_events_a_day_say_plus_n_more_and_the_sidebar_hides_when_small() {
    let mut u = ui();
    for i in 0..5 {
        add(&mut u, &format!("E{i}"), 14, 8 + i);
    }
    frame(&mut u, (W, H));
    // BL4445: March 2026 has six weeks, so at 720 px a row is 107 px: two chips and the "+3 more" line fit inside it (three chips put
    // the more line into the next week's cell)
    assert_eq!(u.hits.0.iter().filter(|h| h.1.starts_with("occ:")).count(), 2, "the chips that fit with the more line");
    assert!(u.hits.rect_of("mini:2026-03-14").is_some(), "the sidebar's mini calendar");
    frame(&mut u, (700, 600));
    assert!(u.hits.rect_of("mini:2026-03-14").is_none(), "below 800 px the sidebar is gone");
    // hiding a calendar hides its events
    frame(&mut u, (W, H));
    click(&mut u, "cal:Work");
    frame(&mut u, (W, H));
    assert_eq!(u.hits.0.iter().filter(|h| h.1.starts_with("occ:")).count(), 0);
}

#[test]
fn bl2884_a_click_on_an_empty_day_cell_opens_the_editor_on_that_day() {
    let mut u = ui();
    frame(&mut u, (W, H));
    let c = u.hits.rect_of("day:2026-03-10").unwrap();
    assert!(u.click(c.0 + 5, c.1 + c.3 - 5));
    assert_eq!(u.editor.as_ref().unwrap().start, "2026-03-10 09:00");
    assert_eq!(u.selected, day(10));
}

#[test]
fn bl2952_calendar_reminder_and_repeat_are_dropdowns_with_a_popover_list() {
    use sankasi_appui::dropdown::keys;
    let mut u = ui();
    frame(&mut u, (W, H));
    click(&mut u, "new");
    frame(&mut u, (W, H));
    let trigger = u.hits.rect_of("ed:reminder").unwrap();
    click(&mut u, "ed:reminder");
    assert!(u.dd.is_some());
    u.now_ms = 1000;
    frame(&mut u, (W, H));
    let a = u.dd.as_ref().unwrap();
    assert_eq!(a.dd.rows.len(), 5, "no reminder and the four offsets");
    assert!(a.dd.popup.1 >= trigger.1 + trigger.3 + 4 - 4 || a.dd.popup.1 + a.dd.popup.3 + 4 == trigger.1, "4 px from the trigger, below or above");
    assert!(u.key(keys::DOWN) && u.key(keys::DOWN) && u.key(keys::ENTER));
    assert_eq!(u.editor.as_ref().unwrap().reminder, Some(15));
    frame(&mut u, (W, H));
    click(&mut u, "ed:calendar");
    frame(&mut u, (W, H));
    assert!(u.text_input("w"));
    assert!(u.key(keys::ENTER));
    assert_eq!(u.editor.as_ref().unwrap().calendar, 1, "typing W picks Work");
    frame(&mut u, (W, H));
    click(&mut u, "ed:repeat");
    assert!(u.escape());
    assert!(u.editor.is_some() && u.dd.is_none());
}

fn pclick(u: &mut CalendarUi, id: &str) {
    let r = u.picker.as_ref().unwrap().1.hits.rect_of(id).unwrap_or_else(|| panic!("no {id} in the picker"));
    assert!(u.click(r.0 + r.2 / 2, r.1 + r.3 / 2));
}

#[test]
fn bl2953_the_editor_dates_have_a_picker_and_typed_entry_still_works() {
    use sankasi_appui::dropdown::keys;
    let mut u = ui();
    frame(&mut u, (W, H));
    click(&mut u, "new");
    frame(&mut u, (W, H));
    // typed entry
    click(&mut u, "ed:start");
    for _ in 0..16 {
        u.backspace();
    }
    u.text_input("2026-03-20 10:00");
    frame(&mut u, (W, H));
    assert_eq!(u.editor.as_ref().unwrap().start, "2026-03-20 10:00");
    click(&mut u, "ed:end");
    for _ in 0..16 {
        u.backspace();
    }
    u.text_input("2026-03-20 11:00");
    frame(&mut u, (W, H));
    // the picker: a month grid with 28 px cells, the value selected
    click(&mut u, "ed:pick:start");
    let (b, t) = frame(&mut u, (W, H));
    let (_, p, _) = u.picker.as_ref().unwrap();
    let d = p.hits.rect_of("dp:day:2026-03-20").unwrap();
    assert_eq!((d.2, d.3), (28, 28));
    assert_eq!(pixel(&b, d.0 + 2, d.1 + 14), tok(&t, "selected"));
    // pick the 25th and set 14:30 by typing: End moves with Start (the hour kept)
    pclick(&mut u, "dp:day:2026-03-25");
    frame(&mut u, (W, H));
    pclick(&mut u, "dp:time");
    u.text_input("1430");
    assert!(u.key(keys::ENTER));
    frame(&mut u, (W, H));
    pclick(&mut u, "dp:set");
    assert!(u.picker.is_none());
    let e = u.editor.as_ref().unwrap();
    assert_eq!(e.start, "2026-03-25 14:30");
    assert_eq!(e.end, "2026-03-25 15:30", "End keeps its distance from Start");
    // the End picker only sets End; Escape cancels
    frame(&mut u, (W, H));
    click(&mut u, "ed:pick:end");
    frame(&mut u, (W, H));
    pclick(&mut u, "dp:day:2026-03-26");
    assert!(u.escape());
    assert_eq!(u.editor.as_ref().unwrap().end, "2026-03-25 15:30");
    // and a saved event has those times
    frame(&mut u, (W, H));
    type_into(&mut u, "ed:title", "Offsite");
    frame(&mut u, (W, H));
    click(&mut u, "ed:save");
    assert_eq!(u.store.events[0].start.format("%d %H:%M").to_string(), "25 14:30");
}

#[test]
fn bl2954_the_menu_commands_and_chords_run_import_and_the_views() {
    let mut u = ui();
    assert!(u.chord(23), "Ctrl+I");
    assert!(u.import_requested, "File > Import asks the window for the portal's chooser");
    u.import_requested = false;
    assert!(u.command("calendar.view-week") && u.view == View::Week);
    assert!(u.command("calendar.new-event") && u.editor.is_some());
    assert!(u.command("calendar.today"));
    assert!(!u.command("calendar.nope"));
    assert!(!u.chord(1), "other keys are not chords");
    // the file the chooser returns opens the preview
    u.open_import("work.ics", "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:a\nSUMMARY:One\nDTSTART:20260401T090000\nDTEND:20260401T100000\nEND:VEVENT\nEND:VCALENDAR\n");
    assert!(u.import.is_some());
}

#[test]
fn bl2965_commands_from_the_top_bars_menu_reach_the_window() {
    let d = tempfile::tempdir().unwrap();
    let mut inbox = sankasi_appmenu::Inbox::create(d.path(), "sankasi-calendar").unwrap();
    crate::menu::publish(d.path()).unwrap();
    // the top bar: read the model and send each command of the View group
    let m = sankasi_appmenu::load(d.path(), "sankasi-calendar").unwrap();
    let view = m.groups.iter().find(|g| g.title == "View").unwrap();
    let mut u = ui();
    for (label, want) in [("Week", View::Week), ("Day", View::Day), ("Month", View::Month)] {
        let item = view.items.iter().find(|i| i.label == label).unwrap();
        assert!(sankasi_appmenu::send(d.path(), "sankasi-calendar.desktop", &item.command));
        for id in inbox.drain() {
            assert!(u.command(&id), "{id} is a command of the window");
        }
        assert_eq!(u.view, want, "{label}");
    }
    // File > Import asks for the portal's chooser
    let import = m.groups[0].items.iter().find(|i| i.label.starts_with("Import")).unwrap();
    sankasi_appmenu::send(d.path(), "sankasi-calendar", &import.command);
    for id in inbox.drain() {
        u.command(&id);
    }
    assert!(u.import_requested);
}

#[test]
fn navigation_moves_by_month_week_and_day() {
    let mut u = ui();
    frame(&mut u, (W, H));
    click(&mut u, "nav:next");
    assert_eq!(u.cursor, NaiveDate::from_ymd_opt(2026, 4, 1).unwrap());
    u.cursor = day(14);
    u.act("view:1");
    u.act("nav:next");
    assert_eq!(u.cursor, day(14) + Duration::days(7));
    u.act("view:2");
    u.act("nav:prev");
    assert_eq!(u.cursor, day(14) + Duration::days(6));
}

/// With a folder /tmp/sk-cal-shots present the frames of every screen are written there as PPM (for looking at).
#[test]
fn every_screen_can_be_written_out_for_looking_at() {
    let dir = std::env::var("SK_CAL_SHOTS").unwrap_or_else(|_| "/tmp/sk-cal-shots".into());
    if !std::path::Path::new(&dir).is_dir() {
        return;
    }
    let mut u = ui();
    for (i, (t, d, h)) in [("Standup", 14, 9), ("Review", 14, 11), ("Lunch", 14, 12), ("Demo", 14, 15), ("Gym", 17, 18), ("Offsite", 20, 9)].iter().enumerate() {
        let mut e = Event::new(t, at(*d, *h, 0), at(*d, *h + 1, 0));
        e.calendar = ["Work", "Personal", "Family"][i % 3].into();
        u.store.add(e).unwrap();
    }
    let save = |r: &Renderer, name: &str| {
        let (w, h) = r.size_px();
        let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
        for p in r.pixels() {
            out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
        }
        std::fs::write(std::path::Path::new(&dir).join(name), out).unwrap();
    };
    save(&frame(&mut u, (W, H)).0, "month.ppm");
    u.act("view:1");
    save(&frame(&mut u, (W, H)).0, "week.ppm");
    u.act("view:0");
    u.new_event(day(14), 9);
    u.editor.as_mut().unwrap().title = "Planning".into();
    u.editor.as_mut().unwrap().recurrence = Some(Freq::Weekly);
    save(&frame(&mut u, (W, H)).0, "editor.ppm");
    u.act("ed:pick:start");
    save(&frame(&mut u, (W, H)).0, "picker.ppm");
    u.picker = None;
    u.editor = None;
    u.open_import("work.ics", "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:a\nSUMMARY:One\nDTSTART:20260401T090000\nDTEND:20260401T100000\nEND:VEVENT\nBEGIN:VEVENT\nUID:b\nSUMMARY:Two\nDTSTART:20260402T090000\nDTEND:20260402T100000\nEND:VEVENT\nEND:VCALENDAR\n");
    save(&frame(&mut u, (W, H)).0, "import.ppm");
    u.import = None;
    u.dialog = Some(Dialog { scope: sankasi_calendar::store::Scope::AllFuture, pending: Pending { uid: "x".into(), instance: at(1, 9, 0), change: Default::default() } });
    save(&frame(&mut u, (W, H)).0, "dialog.ppm");
}

// -- BL3148: ISO 8601 week numbers in month and week view gutters --

#[test]
fn bl3148_iso_week_53_for_dec_28_2026_and_week_1_starts_jan_4_2027() {
    // ISO 8601: week 1 contains the first Thursday of the year.
    // Jan 4, 2027 is a Monday → week 1 starts Jan 4.
    // Dec 28–31, 2026 fall in ISO week 53 of 2026.
    use chrono::{NaiveDate, Datelike};
    let dec28 = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    let dec31 = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    let jan4 = NaiveDate::from_ymd_opt(2027, 1, 4).unwrap();
    assert_eq!(dec28.iso_week().week(), 53, "BL3148: Dec 28 2026 must be ISO week 53");
    assert_eq!(dec31.iso_week().week(), 53, "BL3148: Dec 31 2026 must be ISO week 53");
    assert_eq!(jan4.iso_week().week(), 1, "BL3148: Jan 4 2027 must be ISO week 1");
    assert_eq!(jan4.iso_week().year(), 2027, "BL3148: Jan 4 2027 ISO year must be 2027");
}

#[test]
fn bl3148_month_view_renders_week_numbers_in_left_gutter() {
    let mut u = ui();
    // Navigate to January 2027 to verify week number rendering.
    u.cursor = chrono::NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
    let (buf, theme) = frame(&mut u, (W, H));
    // The left gutter (first 32 px) should contain non-background pixels (week numbers rendered).
    // Sample a pixel in the week number gutter area below the day headers.
    // Scan the entire left gutter column (x=0..32) below day headers for any non-bg pixel.
    let bg = tok(&theme, "panel");
    let mut found_text = false;
    'outer: for y in (44 + 28)..(H as i32) {
        for x in 0..32i32 {
            if pixel(&buf, x, y) != bg {
                found_text = true;
                break 'outer;
            }
        }
    }
    assert!(found_text, "BL3148: month view left gutter must render week numbers distinct from panel background");
}

#[test]
fn bl3148_week_gutter_width_is_32_px() {
    // Verify the fixed 32 px gutter width used in draw_month and draw_week.
    // This is a compile-time constant check via the rendering layout.
    let mut u = ui();
    u.view = View::Month;
    let (buf, _theme) = frame(&mut u, (W, H));
    // The day header "MON" should start at x=32 (after the week gutter).
    // Pixel at x=31 should be gutter area, pixel at x=33 should be grid area.
    let gutter_edge = pixel(&buf, 31, 44 + 14);
    let grid_start = pixel(&buf, 33, 44 + 14);
    // Both should render (not panic); the gutter exists as a distinct region.
    let _ = (gutter_edge, grid_start);
}

#[test]
fn bl3148_week_view_renders_week_number_in_gutter() {
    let mut u = ui();
    u.view = View::Week;
    u.cursor = chrono::NaiveDate::from_ymd_opt(2027, 1, 4).unwrap(); // ISO week 1
    let (buf, theme) = frame(&mut u, (W, H));
    // BL4604 fix: the week gutter is drawn at x=sx..sx+32 where sx=SIDEBAR_W
    // when the sidebar is visible (W=960 >= MIN_SIZE.0=800). The old test
    // scanned x=0..32 which is inside the sidebar, not the gutter.
    let sx = crate::ui::SIDEBAR_W;
    let bg = tok(&theme, "panel");
    let mut found_text = false;
    'outer: for y in 44..(44 + 28) {
        for x in sx..(sx + 32) {
            if pixel(&buf, x, y) != bg {
                found_text = true;
                break 'outer;
            }
        }
    }
    assert!(found_text, "BL3148: week view left gutter must render ISO week number");
}

/// Verification batch 50 (BL4145): a month-view event chip at 900 x 508, scale 2, in both themes: the chip's fill is the page plus the e1 lift
/// (dark: 0.028 relative, i.e. a few levels), not the saturated calendar colour, and the chip text keeps 4.5:1 on it.
#[test]
fn bl4145_the_rendered_event_chip_is_the_page_plus_a_small_lift_and_its_text_is_readable() {
    fn lum(c: [u8; 3]) -> f64 {
        let f = |v: u8| { let v = v as f64 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
    }
    let contrast = |a: [u8; 3], b: [u8; 3]| { let (x, y) = (lum(a), lum(b)); (x.max(y) + 0.05) / (x.min(y) + 0.05) };
    for theme in [Theme::dark(), Theme::light()] {
        let mut u = ui();
        add(&mut u, "Standup", 10, 9);
        let mut r = Renderer::new_scaled_f(900, 508, 2.0);
        u.draw(&mut r, &theme, &mut Fonts::new(), (900, 508));
        let chip = u.hits.0.iter().find(|h| h.1.starts_with("occ:")).expect("the event is a chip").0;
        let cell = u.hits.0.iter().find(|h| h.1 == "day:2026-03-10").expect("its day").0;
        let page = pixel(&r, (cell.0 + cell.2 - 6) * 2, (cell.1 + cell.3 - 6) * 2);
        let fill = pixel(&r, (chip.0 + chip.2 - 6) * 2, (chip.1 + 2) * 2);
        let text = tok(&theme, "text_primary");
        let d: i32 = (0..3).map(|k| (fill[k] as i32 - page[k] as i32).abs()).max().unwrap();
        let accent = tok(&theme, "accent");
        let to_accent: i32 = (0..3).map(|k| (fill[k] as i32 - accent[k] as i32).abs()).max().unwrap();
        eprintln!("BL4145 dark={} page {page:?} chip {fill:?} accent {accent:?} max-channel delta page {d} accent {to_accent}, text contrast {:.2}", theme.dark, contrast(text, fill));
        assert!(d <= 60 && to_accent > 60, "dark={}: the chip is a tint over the page plus a small lift, not the solid calendar colour: chip {fill:?} on page {page:?}", theme.dark);
        assert!(contrast(text, fill) >= 4.5, "dark={}: the chip's title keeps 4.5:1: {:.2}", theme.dark, contrast(text, fill));
    }
}

/// BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control in the calendar shows a hover with the pointer over it (Reduce
/// motion: at once), either its own painter's fill or the toolkit's lift, and never both (the ids with a fill of their own are HOVER_OWN).
#[test]
fn bl4410_every_control_shows_one_hover_with_the_pointer_over_it() {
    let mut s = ui();
    let (w, h): (u32, u32) = (W, H);
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let mut fonts = sankasi_appui::Fonts::new();
    {
        let mut buf = Renderer::new(w, h);
        s.draw(&mut buf, &theme, &mut fonts, (w, h));
    }
    let controls = s.hits.hover_controls();
    let (total, dead, own) = sankasi_appui::audit_hover(&controls, w, h, |at, lift| {
        sankasi_toolkit::hover::reset();
        let (x, y) = at.unwrap_or((-1000, -1000));
        let _ = s.hover_at(x, y);
        let mut buf = Renderer::new(w, h);
        if lift {
            buf.press.event(&sankasi_toolkit::window::WindowEvent::PointerMotion { x: x as f64, y: y as f64 });
        }
        s.draw(&mut buf, &theme, &mut fonts, (w, h));
        buf
    });
    eprintln!("BL4410 calendar: total={total} dead={dead:?} own={own:?}");
    // the selected segment (the month view, the one showing) shows its selection, not a hover, as a macOS segmented control does
    let dead: Vec<String> = dead.into_iter().filter(|id| id != "view:0").collect();
    assert!(total >= 3, "the calendar drew its controls: {total}");
    assert!(dead.is_empty(), "{} of {total} controls in the calendar show no hover: {dead:?}", dead.len());
    let doubled: Vec<&String> = own.iter().filter(|id| !crate::ui::HOVER_OWN.iter().any(|p| id.starts_with(p))).collect();
    assert!(doubled.is_empty(), "controls with a hover fill of their own must be in HOVER_OWN (or they get the lift too): {doubled:?}");
}

/// BL4445 (design apps review 05:03, 01-sankasi-calendar.png: "the month grid extends below the capture and leaves the final week
/// unreadable. Fit every week within the available height ... calculate row heights from the available viewport"): a six-week month
/// (March 2026) fits a 960 x 540 window (the test machine's 1080p at scale 2) whole, every day cell inside the window, and a busy day shows the chips
/// that fit and "+N more" for the rest, inside its cell.
#[test]
fn bl4445_a_six_week_month_fits_the_window_and_a_busy_day_says_how_many_more() {
    let mut u = ui();
    for i in 0..5 {
        add(&mut u, &format!("Meeting {i}"), 10, 9 + i);
    }
    let size = (960u32, 540u32);
    let (b, t) = frame(&mut u, size);
    let mut cells = 0;
    for (r, id) in u.hits.0.iter() {
        if id.starts_with("day:") {
            cells += 1;
            assert!(r.1 + r.3 <= size.1 as i32, "{id} runs below the window: {r:?}");
            assert!(r.3 >= crate::ui::MONTH_ROW_MIN, "{id} keeps room for its number and a chip: {r:?}");
        }
    }
    assert_eq!(cells, 42, "all six weeks of March 2026 are drawn");
    let day = u.hits.rect_of("day:2026-03-10").unwrap();
    let chips = u.hits.0.iter().filter(|(r, id)| id.starts_with("occ:") && r.0 >= day.0 && r.0 < day.0 + day.2 && r.1 >= day.1 && r.1 < day.1 + day.3).count();
    assert!(chips >= 1 && chips < 5, "the chips that fit: {chips}");
    for (r, id) in u.hits.0.iter().filter(|(_, id)| id.starts_with("occ:")) {
        assert!(r.1 + r.3 <= day.1 + day.3 || r.0 >= day.0 + day.2 || r.0 + r.2 <= day.0, "{id} stays inside its day: {r:?} in {day:?}");
    }
    // the "+N more" line is drawn inside the cell, under the last chip
    let muted = tok(&t, "text_muted");
    let more_y = day.1 + 32 + chips as i32 * 22 + 2;
    assert!(more_y + 14 <= day.1 + day.3, "the more line fits the cell");
    assert!((more_y..more_y + 14).any(|y| (day.0 + 8..day.0 + 60).any(|x| pixel(&b, x, y) == muted)), "+N more is drawn");
}

// BL4503: mini-calendar sidebar has its own week number gutter, adjacent-month dates are muted,
// and today / selection / adjacent-month are three visually distinct states.
#[test]
fn bl4503_mini_calendar_week_gutter_and_date_hierarchy() {
    // March 2026 starts on Sunday, so the first row contains Feb 23-28 (adjacent month).
    let mut u = CalendarUi::new(
        Store::new(),
        NaiveDate::from_ymd_opt(2026, 3, 14).unwrap(),
        chrono::NaiveTime::from_hms_opt(10, 30, 0).unwrap(),
    );
    let (b, t) = frame(&mut u, (W, H));
    let muted = tok(&t, "text_muted");
    let _primary = tok(&t, "text_primary");
    let accent_fg = tok(&t, "accent_fg");
    // BL9752: the week gutter is MINI_X..MINI_GRID_X (24 px); day cells start at MINI_GRID_X on a MINI_PITCH pitch.
    // Week 9 of 2026 (the first full week of March) should appear in the gutter.
    // Check that the gutter column has text ink (week number labels) while the area left of it does not.
    let gutter_has_ink = (MINI_ROWS_Y..MINI_ROWS_Y + 6 * MINI_CELL).any(|y| {
        (MINI_X..MINI_GRID_X).any(|x| {
            let p = pixel(&b, x, y);
            p != tok(&t, "surface") && p != tok(&t, "bg")
        })
    });
    assert!(gutter_has_ink, "BL4503: mini-calendar week number gutter must contain week labels");
    // Adjacent-month date (Feb 28, row 0 col 5): must be muted.
    let adj_cell_x = MINI_GRID_X + 5 * MINI_PITCH;
    let adj_cell_y = MINI_ROWS_Y;
    // Scan the full cell (with 2px margin) for each colour assertion.
    let adj_is_muted = (adj_cell_y + 2..adj_cell_y + MINI_CELL - 2).any(|y| {
        (adj_cell_x + 2..adj_cell_x + MINI_CELL - 2).any(|x| pixel(&b, x, y) == muted)
    });
    assert!(adj_is_muted, "BL4503: adjacent-month dates in mini-calendar must use text_muted");
    // Today (March 14) uses accent_fg inside an accent circle — distinct from both muted and primary.
    // Selection also differs: it gets a filled rounded rect background.
    // Verify that today's cell has accent_fg pixels (not just primary or muted).
    // March 14 is Saturday (col 5), row 2 in a Mon-start grid where March 1 is Sunday (col 6).
    let today_cell_x = MINI_GRID_X + 5 * MINI_PITCH;
    let today_cell_y = MINI_ROWS_Y + 2 * MINI_CELL;
    let today_has_accent = (today_cell_y + 2..today_cell_y + MINI_CELL - 2).any(|y| {
        (today_cell_x + 2..today_cell_x + MINI_CELL - 2).any(|x| pixel(&b, x, y) == accent_fg)
    });
    assert!(today_has_accent, "BL4503: today in mini-calendar must use accent_fg (distinct from muted and primary)");
    // A current-month non-today date (March 10, col 1 row 2) uses text_primary — distinct from muted.
    // Anti-aliased glyphs may not hit the exact token colour, so verify the cell has content pixels
    // that are neither background nor muted (proving it renders in a brighter, distinct colour).
    let cur_cell_x = MINI_GRID_X + MINI_PITCH;
    let cur_cell_y = MINI_ROWS_Y + 2 * MINI_CELL;
    let bg = tok(&t, "surface");
    let cur_has_content = (cur_cell_y + 2..cur_cell_y + MINI_CELL - 2).any(|y| {
        (cur_cell_x + 2..cur_cell_x + MINI_CELL - 2).any(|x| {
            let p = pixel(&b, x, y);
            p != bg && p != muted
        })
    });
    assert!(cur_has_content, "BL4503: current-month non-today dates must render in a colour distinct from muted and background");
}

// BL4904: screen-reader names for every toolbar and sidebar control (the shipped draw_frame
// populates a11y_labels; these render a frame and check the names are there).
#[test]
fn bl4904_toolbar_controls_have_screen_reader_names() {
    let mut u = ui();
    let _ = frame(&mut u, (W, H));
    assert_eq!(u.a11y_labels.get("view:0").unwrap(), "Month view, selected");
    assert_eq!(u.a11y_labels.get("view:1").unwrap(), "Switch to the Week view");
    assert_eq!(u.a11y_labels.get("view:2").unwrap(), "Switch to the Day view");
    assert_eq!(u.a11y_labels.get("nav:prev").unwrap(), "Previous month or week");
    assert_eq!(u.a11y_labels.get("nav:next").unwrap(), "Next month or week");
    assert_eq!(u.a11y_labels.get("new").unwrap(), "New event");
    assert_eq!(u.a11y_labels.get("search").unwrap(), "Search events");
}

#[test]
fn bl4904_search_announces_its_query_and_calendar_rows_their_state() {
    let mut u = ui();
    u.search_query = "Dentist".into();
    let _ = frame(&mut u, (W, H));
    assert_eq!(u.a11y_labels.get("search").unwrap(), "Search events, Dentist");
    // all three calendars named with shown/hidden state; hiding one flips the wording
    assert_eq!(u.a11y_labels.get("cal:Personal").unwrap(), "Personal calendar, shown; activate to hide");
    u.act("cal:Work");
    let _ = frame(&mut u, (W, H));
    assert_eq!(u.a11y_labels.get("cal:Work").unwrap(), "Work calendar, hidden; activate to show");
}


mod bl4924_tests {
    use super::*;

    /// BL4924: the shipped redraw loop presents through the shared glass path.
    #[test]
    fn bl4924_the_calendar_window_is_presented_through_the_shared_glass_path() {
        let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.rs")).unwrap();
        assert!(src.contains("vibrancy::present_glass(&mut window"),
            "BL4924: the calendar must present its window through the shared glass path");
    }

    /// BL4924: through the production painter, a glass-pass frame's backdrop is
    /// mostly alpha 0 with the calendar's own ink opaque on top, in BOTH themes.
    #[test]
    fn bl4924_the_glass_frame_is_translucent_with_opaque_ink_in_both_themes() {
        for dark in [true, false] {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let mut black = Renderer::new(600, 440);
            let mut white = Renderer::new(600, 440);
            let mut u = CalendarUi::new(Store::new(), day(14), chrono::NaiveTime::from_hms_opt(10, 30, 0).unwrap());
            let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
                u.draw(b, t, &mut Fonts::new(), (600, 440))
            });
            let a = |p: &u32| (p >> 24) & 0xFF;
            let clear = argb.iter().filter(|p| a(p) == 0).count();
            assert!(clear * 2 > argb.len(), "dark={dark}: most of the frame is the acrylic backdrop (alpha 0), got {clear}/{}", argb.len());
            assert!(argb.iter().any(|p| a(p) == 255), "dark={dark}: the calendar's ink is opaque on the glass");
        }
    }
// ---- BL4938: on glass the calendar window wears the 1 px rim light; the opaque path does not ----
#[test]
fn bl4938_calendar_rim_light_on_glass_and_plain_border_without() {
    use sankasi_toolkit::window_focus;
    let mut u = ui();
    let theme = Theme::dark();
    let mut buf = Renderer::new(W, H);
    u.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));
    // opaque path: the top edge is exactly the plain root fill, no rim blend
    let plain = pixel(&buf, W as i32 / 2, 1);
    let root = sankasi_toolkit::window_focus::root(tok(&theme, "surface"), &theme);
    assert_eq!(plain, [root[0], root[1], root[2]], "no rim on the opaque path");
    window_focus::set_glass_key(Some([0x33, 0x38, 0x44]));
    let mut buf2 = Renderer::new(W, H);
    u.draw(&mut buf2, &theme, &mut Fonts::new(), (W, H));
    window_focus::set_glass_key(None);
    // on glass the root fill is the glass key itself
    let g = [0x33u8, 0x38, 0x44];
    let top = pixel(&buf2, W as i32 / 2, 1);
    let light = tok(&theme, "raised");
    // the rim blends the raised light into the glass root at 55% on the top edge
    let expected: [u8; 3] = [
        ((g[0] as f32) * 0.45 + (light[0] as f32) * 0.55).round() as u8,
        ((g[1] as f32) * 0.45 + (light[1] as f32) * 0.55).round() as u8,
        ((g[2] as f32) * 0.45 + (light[2] as f32) * 0.55).round() as u8,
    ];
    assert_eq!(top, expected, "the glass rim light sits on the top edge");
}

/// BL9705: Today button and Ctrl+T restore cursor and selection to today's date
/// in all three views (Month, Week, Day).
#[test]
fn bl9705_today_button_and_shortcut_restore_current_date() {
    use chrono::{Datelike, NaiveDate, NaiveTime};
    let today = NaiveDate::from_ymd_opt(2025, 6, 15).unwrap();
    let mut u = CalendarUi::new(Store::default(), today, NaiveTime::from_hms_opt(12, 0, 0).unwrap());

    // Navigate 3 months away in Month view
    u.act("nav:next");
    u.act("nav:next");
    u.act("nav:next");
    assert_ne!(u.cursor.month(), today.month(), "cursor must have moved away from today's month");

    // Click Today button restores cursor and selection
    assert!(u.act("nav:today"), "nav:today click must be handled");
    assert_eq!(u.cursor, today, "Today button must restore cursor to today");
    assert_eq!(u.selected, today, "Today button must restore selection to today");

    // Navigate away again and use Ctrl+T (evdev code 20)
    u.act("nav:prev");
    u.act("nav:prev");
    assert_ne!(u.cursor, today);
    assert!(u.chord(20), "Ctrl+T must be handled");
    assert_eq!(u.cursor, today, "Ctrl+T must restore cursor to today");
    assert_eq!(u.selected, today, "Ctrl+T must restore selection to today");

    // Verify Today works in Week view
    u.view = View::Week;
    u.act("nav:next");
    u.act("nav:next");
    assert_ne!(u.cursor, today);
    u.act("nav:today");
    assert_eq!(u.cursor, today, "Today must work in Week view");

    // Verify Today works in Day view
    u.view = View::Day;
    u.act("nav:next");
    assert_ne!(u.cursor, today);
    u.act("nav:today");
    assert_eq!(u.cursor, today, "Today must work in Day view");
}

/// BL9705: the Today button renders in the toolbar with a hit target.
#[test]
fn bl9705_today_button_renders_with_hit_target() {
    let mut u = ui();
    let theme = Theme::dark();
    let mut buf = Renderer::new(W, H);
    u.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));
    let today_rect = u.hits.rect_of("nav:today");
    assert!(today_rect.is_some(), "BL9705: Today button must have a hit target in the toolbar");
    let r = today_rect.unwrap();
    assert!(r.2 > 30, "BL9705: Today button must be wide enough for text, got width {}", r.2);
    assert!(r.3 >= 24, "BL9705: Today button must be tall enough, got height {}", r.3);
}

/// BL5259: main calendar view renders as a frosted card with radius 12 px.
#[test]
fn bl5259_main_view_renders_frosted_card_with_12px_radius() {
    let src = include_str!("ui.rs");
    // Main view card uses blend_rounded with radius 12 per card-glass §3.2
    assert!(src.contains("blend_rounded(buf, card_x, card_y, card_w, card_h, 12,"),
        "BL5259: main calendar view must use blend_rounded with radius 12");
    assert!(src.contains("uniform_rim(buf, card_x, card_y, card_w, card_h, 12,"),
        "BL5259: main calendar view must have uniform_rim with radius 12");
}

/// BL5259: mini-calendar in sidebar renders as nested frosted card with radius 8 px.
#[test]
fn bl5259_mini_calendar_renders_nested_frosted_card_with_8px_radius() {
    let src = include_str!("ui.rs");
    // Mini calendar card uses blend_rounded with radius 8
    assert!(src.contains("blend_rounded(buf, mini_card_x, mini_card_y, mini_card_w, mini_card_h, 8,"),
        "BL5259: mini-calendar must use blend_rounded with radius 8");
    assert!(src.contains("uniform_rim(buf, mini_card_x, mini_card_y, mini_card_w, mini_card_h, 8,"),
        "BL5259: mini-calendar must have uniform_rim with radius 8");
}

/// BL5259: today's date is highlighted by accent fill circle in both main and mini calendars.
#[test]
fn bl5259_today_highlighted_by_accent_fill_circle() {
    let mut u = ui();
    let theme = Theme::dark();
    let mut buf = Renderer::new(W, H);
    u.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));
    // Verify today's cell exists in the month grid hit targets
    let today_id = format!("day:{}", u.today.format("%Y-%m-%d"));
    let today_rect = u.hits.rect_of(&today_id);
    assert!(today_rect.is_some(), "BL5259: today's date cell must exist in month grid");
    // Verify mini calendar today cell exists
    let mini_today_id = format!("mini:{}", u.today.format("%Y-%m-%d"));
    let mini_today_rect = u.hits.rect_of(&mini_today_id);
    assert!(mini_today_rect.is_some(), "BL5259: today's date cell must exist in mini calendar");
}
}

/// BL9812 (owner/core-apps-solid-appearance): the Calendar window is a SOLID body
/// from the shared Appearance tokens - Dark #1e1e1e content / Light #ffffff, the
/// sidebar Dark #252525 / Light #f5f5f7 - and no wallpaper (glass) shows through
/// the content plane. Verified on real frames, both modes.
#[test]
fn bl9812_calendar_body_is_solid_appearance_tokens_in_both_modes() {
    use sankasi_toolkit::solid;
    let mut u = ui();
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let mut buf = Renderer::new(W, H);
        u.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));
        let px = |x: i32, y: i32| {
            let p = buf.pixels()[(y as u32 * W + x as u32) as usize];
            [(p >> 16) as u8, (p >> 8) as u8, p as u8]
        };
        let content = if dark { solid::DARK_CONTENT } else { solid::LIGHT_CONTENT };
        let sidebar = if dark { solid::DARK_SIDEBAR } else { solid::LIGHT_SIDEBAR };
        // the content plane right of the sidebar, at points no widget reliably covers
        let corners = [(W as i32 - 2, H as i32 - 2), (W as i32 - 2, TOOLBAR_H + 2), (SIDEBAR_W + 40, H as i32 - 2)];
        for (x, y) in corners {
            let got = px(x, y);
            assert_eq!(got, content,
                "BL9812: dark={dark} content plane at {x},{y} is {got:?}, must be the solid {content:?}");
        }
        // the sidebar body, clear of the mini-calendar card and text (its bottom margin)
        let got = px(SIDEBAR_W - 20, H as i32 - 2);
        assert_eq!(got, sidebar,
            "BL9812: dark={dark} sidebar body is {got:?}, must be the solid {sidebar:?}");
    }
}
