//! BL4907: quick event creation in plain words (the design team's calendar-clock spec §1.4, better-than-macOS review
//! 8 Dec: "quick event creation in plain words"). Typing a phrase like "Dentist tomorrow 14:00" or
//! "Lunch fri 12:00 for 90 min" into the search field and pressing Enter creates the event directly.
//! `quick_parse` turns the phrase into a title, a start and an end; what it cannot understand stays
//! in the field and Enter keeps opening the normal editor.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Weekday};

/// The event a plain-words phrase describes.
pub struct QuickEvent {
    pub title: String,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
}

fn dt(d: NaiveDate, t: NaiveTime) -> NaiveDateTime {
    d.and_time(t)
}

/// The weekday a word names (full or three-letter, English), Monday first.
fn weekday_of(w: &str) -> Option<Weekday> {
    let l = w.to_lowercase();
    let l = if l.ends_with("day") || l.len() >= 3 { &l[..l.len().min(3)] } else { &l };
    match l {
        "mon" => Some(Weekday::Mon),
        "tue" => Some(Weekday::Tue),
        "wed" => Some(Weekday::Wed),
        "thu" => Some(Weekday::Thu),
        "fri" => Some(Weekday::Fri),
        "sat" => Some(Weekday::Sat),
        "sun" => Some(Weekday::Sun),
        _ => None,
    }
}

/// "14:30" or "9:05".
fn clock_time(tok: &str) -> Option<NaiveTime> {
    let (h, m) = tok.split_once(':')?;
    if h.len() > 2 || m.len() != 2 || !h.chars().all(|c| c.is_ascii_digit()) || !m.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    NaiveTime::from_hms_opt(h.parse().ok()?, m.parse().ok()?, 0)
}

/// "9am", "2pm", "12pm".
fn ampm_time(tok: &str) -> Option<NaiveTime> {
    let l = tok.to_lowercase();
    let (num, pm) = if let Some(n) = l.strip_suffix("am") { (n, false) } else if let Some(n) = l.strip_suffix("pm") { (n, true) } else { return None };
    let h: u32 = num.parse().ok()?;
    if h == 0 || h > 12 {
        return None;
    }
    NaiveTime::from_hms_opt(if pm && h < 12 { h + 12 } else if !pm && h == 12 { 0 } else { h }, 0, 0)
}

/// "for 90 min", "for 2h", "for 1 hour", "for 30 mins", "for 2h30", "for 90min".
fn duration_of(text: &str) -> Option<(Duration, String)> {
    let p = text.to_lowercase().find("for ")?;
    let after = &text[p + 4..];
    let mut it = after.splitn(2, char::is_whitespace);
    let first = it.next().unwrap_or("");
    let second = it.next().unwrap_or("").to_lowercase();
    // either one token like "2h" / "90min", or a number then a unit word
    let (num, unit) = if let Some(pos) = first.find(|c: char| !c.is_ascii_digit()) {
        if first[..pos].is_empty() { return None; }
        (first[..pos].to_string(), first[pos..].to_lowercase())
    } else {
        (first.to_string(), second.clone())
    };
    let n: u64 = num.parse().ok()?;
    let mins = if unit.starts_with('h') {
        n.checked_mul(60)?
    } else if unit.starts_with("min") {
        n
    } else {
        return None;
    };
    // drop the phrase "for <num><unit>" (and the unit word when it was separate)
    let skipped = 4 + if second == unit { num.len() + 1 + unit.len() } else { first.len() };
    let consumed = format!("{}{}", &text[..p], &text[(p + skipped).min(text.len())..]);
    Some((Duration::minutes(mins as i64), consumed))
}

/// BL4907: turn a plain-words phrase into an event. Recognises a day (today, tomorrow, a weekday,
/// an ISO date), a time (HH:MM, H am/pm, "at H"), an optional duration ("for 90 min" / "for 2h")
/// and takes everything else as the title. None when there is no title or the day words do not parse.
pub fn quick_parse(text: &str, today: NaiveDate) -> Option<QuickEvent> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let (dur, text) = duration_of(text).map(|(d, t)| (Some(d), t)).unwrap_or((None, text.to_string()));
    let mut day: Option<NaiveDate> = None;
    let mut time: Option<NaiveTime> = None;
    let mut title: Vec<&str> = Vec::new();
    let toks: Vec<&str> = text.split_whitespace().collect();
    let mut i = 0;
    while i < toks.len() {
        let t = toks[i];
        let l = t.to_lowercase();
        if l == "today" || l == "tod" {
            day = Some(today);
        } else if l == "tomorrow" || l == "tmr" {
            day = Some(today + Duration::days(1));
        } else if let Some(w) = weekday_of(t) {
            // the next such weekday, today included
            let diff = (w.num_days_from_monday() as i64 - today.weekday().num_days_from_monday() as i64).rem_euclid(7);
            day = Some(today + Duration::days(diff));
        } else if let Some(d) = NaiveDate::parse_from_str(t, "%Y-%m-%d").ok() {
            day = Some(d);
        } else if let Some(tm) = clock_time(t).or_else(|| ampm_time(t)) {
            time = Some(tm);
        } else if l == "at" && i + 1 < toks.len() {
            if let Some(tm) = clock_time(toks[i + 1]).or_else(|| ampm_time(toks[i + 1])) {
                time = Some(tm);
                i += 1;
            } else {
                title.push(t);
            }
        } else {
            title.push(t);
        }
        i += 1;
    }
    let title = title.join(" ");
    if title.is_empty() {
        return None;
    }
    let day = day.unwrap_or(today);
    let time = time.unwrap_or_else(|| NaiveTime::from_hms_opt(9, 0, 0).unwrap());
    let start = dt(day, time);
    let end = start + dur.unwrap_or_else(|| Duration::hours(1));
    Some(QuickEvent { title, start, end })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, 14).unwrap() // a Saturday
    }

    fn parse(s: &str) -> QuickEvent {
        quick_parse(s, today()).expect(s)
    }

    #[test]
    fn bl4907_title_time_only_defaults_to_today_one_hour() {
        let q = parse("Dentist 14:00");
        assert_eq!(q.title, "Dentist");
        assert_eq!(q.start.date(), today());
        assert_eq!(q.start.format("%H:%M").to_string(), "14:00");
        assert_eq!((q.end - q.start).num_hours(), 1);
    }

    #[test]
    fn bl4907_tomorrow_with_ampm_and_duration() {
        let q = parse("Lunch tomorrow 12pm for 90 min");
        assert_eq!(q.title, "Lunch");
        assert_eq!(q.start.date(), today() + Duration::days(1));
        assert_eq!(q.start.format("%H:%M").to_string(), "12:00");
        assert_eq!((q.end - q.start).num_minutes(), 90);
    }

    #[test]
    fn bl4907_weekday_resolves_to_the_next_occurrence_including_today() {
        let q = parse("Standup fri 9:30");
        assert_eq!(q.start.date(), NaiveDate::from_ymd_opt(2026, 3, 20).unwrap());
        assert_eq!(q.start.format("%H:%M").to_string(), "09:30");
        let q2 = parse("Standup sat 9:30");
        assert_eq!(q2.start.date(), today(), "today's weekday means today");
    }

    #[test]
    fn bl4907_at_word_and_iso_date_and_hours_duration() {
        let q = parse("Trip 2026-03-20 at 6pm for 2h");
        assert_eq!(q.title, "Trip");
        assert_eq!(q.start.date(), NaiveDate::from_ymd_opt(2026, 3, 20).unwrap());
        assert_eq!(q.start.format("%H:%M").to_string(), "18:00");
        assert_eq!((q.end - q.start).num_hours(), 2);
    }

    #[test]
    fn bl4907_glued_duration_token_and_word_between_day_and_time_survive() {
        let q = parse("Standup fri for 90min 9:30");
        assert_eq!(q.title, "Standup");
        assert_eq!(q.start.date(), NaiveDate::from_ymd_opt(2026, 3, 20).unwrap());
        assert_eq!((q.end - q.start).num_minutes(), 90);
        let q2 = parse("Review tomorrow for 45 min");
        assert_eq!(q2.title, "Review");
        assert_eq!((q2.end - q2.start).num_minutes(), 45);
    }

    #[test]
    fn bl4907_no_time_means_9_oclock_and_multi_word_title_is_kept() {
        let q = parse("Team offsite planning tomorrow");
        assert_eq!(q.title, "Team offsite planning");
        assert_eq!(q.start.date(), today() + Duration::days(1));
        assert_eq!(q.start.format("%H:%M").to_string(), "09:00");
    }

    #[test]
    fn bl4907_a_phrase_without_a_title_is_refused() {
        assert!(quick_parse("", today()).is_none());
        assert!(quick_parse("   ", today()).is_none());
        assert!(quick_parse("14:00", today()).is_none(), "a bare time is not an event");
        assert!(quick_parse("tomorrow 9am", today()).is_none(), "no title words at all");
    }

    #[test]
    fn bl4907_weekday_abbreviation_table() {
        assert_eq!(weekday_of("Monday"), Some(Weekday::Mon));
        assert_eq!(weekday_of("FRI"), Some(Weekday::Fri));
        assert_eq!(weekday_of("Sun"), Some(Weekday::Sun));
        assert_eq!(weekday_of("Dentist"), None);
    }
}

// BL4907: the shipped Enter path (app.rs keycode 28 -> ui.editor_enter() || ui.quick_enter())
// drives quick_parse on the live store; the behaviour test below exercises ui.quick_enter().
#[cfg(test)]
mod ui_behaviour_tests {
    use crate::ui::CalendarUi;
    use chrono::NaiveDate;
    use sankasi_calendar::Store;

    #[test]
    fn bl4907_quick_enter_creates_the_event_and_clears_the_search() {
        let today = NaiveDate::from_ymd_opt(2026, 3, 14).unwrap();
        let now = chrono::NaiveTime::from_hms_opt(10, 0, 0).unwrap();
        let mut ui = CalendarUi::new(Store::new(), today, now);
        ui.search_query = "Dentist tomorrow 14:00".into();
        assert!(ui.quick_enter(), "a plain-words phrase quick-creates");
        assert!(ui.search_query.is_empty(), "the field clears so the overlay closes");
        assert_eq!(ui.store.events.len(), 1);
        let ev = &ui.store.events[0];
        assert_eq!(ev.title, "Dentist");
        assert_eq!(ev.start.date(), NaiveDate::from_ymd_opt(2026, 3, 15).unwrap());
        assert_eq!(ev.start.format("%H:%M").to_string(), "14:00");
        // Enter again with an empty field does nothing
        assert!(!ui.quick_enter());
    }

    #[test]
    fn bl4907_quick_enter_lets_the_editor_take_enter_and_refuses_a_bare_time() {
        let today = NaiveDate::from_ymd_opt(2026, 3, 14).unwrap();
        let now = chrono::NaiveTime::from_hms_opt(10, 0, 0).unwrap();
        let mut ui = CalendarUi::new(Store::new(), today, now);
        ui.new_event(today, 9);
        ui.search_query = "Dentist tomorrow 14:00".into();
        assert!(!ui.quick_enter(), "an open editor keeps Enter for Save");
        ui.editor = None;
        ui.search_query = "14:00".into();
        assert!(!ui.quick_enter(), "no title words: not an event");
        assert!(ui.store.events.is_empty());
    }
}
