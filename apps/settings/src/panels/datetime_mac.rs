//! BL9907 (owner/settings-mac-general-date-time): the Date & Time pane as macOS System Settings draws it,
//! mapped from the capture (/srv/sankasi/design-review/mac-settings-1215/mac/general-date-time.png).
//!
//! The capture's three cards and the help button, in its order:
//! 1. "Set time and date automatically" (NTP through timedated / systemd-timesyncd) and the "Source" row: the time
//!    server in use as its secondary value and the capture's "Set…" button (the server is kept in desktop.json and
//!    written as a timesyncd drop-in);
//! 2. "Date and time" (the clock now, in the capture's own format) and the "24-hour time" switch (desktop.json; the
//!    top bar's clock follows within a second);
//! 3. "Set time zone automatically using your current location" (the geoclue-backed automatic-timezoned service),
//!    "Time zone" and "Time zone city". With the zone automatic the last two name what the service chose and take no
//!    click; with it off they open the zone picker (a search field over every zone by city and country, then the
//!    zones around the current one with Earlier / Later pages), and the picker's first choice is applied;
//! 4. the help button: the page's help topic in the Help app.
//!
//! The card bodies are the shared solid card material (the owner's no-glass rule of 15 Dec): no card of this pane
//! registers a vibrancy region. The BL1837 pane's blocks the capture does not have (the clock format radios, the NTP
//! server list with invented latencies, the world map, "Show date in top bar") are retired with this module; their
//! system side (desktop.json's strftime pattern, which the top bar reads) stays.

use super::hits::{self, Act};
use super::{draw_text, fit_row_text, section_h, CONTROL_ROW_HEIGHT};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// How many search results the zone picker lists at most.
const RESULTS: usize = 8;
/// How many zones a page of the picker's list holds.
const PAGE: usize = 8;
/// The row height: the capture's rows hold one line each.
const ROW_H: u32 = CONTROL_ROW_HEIGHT;
/// The Source row's "Set…" button.
const SET_BTN_LABEL: &str = "Set…";
const SET_BTN_H: i32 = 28;
/// The help button's diameter.
const HELP_D: i32 = 28;

#[derive(Default)]
struct Ui {
    /// Which edit the pane has the keyboard: the NTP server, the date, the time, or the zone search.
    edit: Option<Edit>,
    /// The typed text of that edit.
    typed: String,
    /// How the last change went: text and whether it worked.
    note: Option<(String, bool)>,
    debounce: crate::pane_values::Debounce,
}

/// What is being typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Server,
    Date,
    Time,
    Zone,
}

thread_local! {
    static UI: std::cell::RefCell<Ui> = std::cell::RefCell::new(Ui::default());
    /// The zone picker's page offset from the page holding the current zone.
    static TZ_PAGE: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    /// The zone picker's search field (Some: open, holding the query).
    static SEARCH: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    /// The state of every switch this pane draws, keyed by (x, y): the knob slides over the registry's switch duration.
    static SWITCHES: std::cell::RefCell<std::collections::HashMap<(i32, i32), sankasi_toolkit::controls::Tween>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Whether the pane has the keyboard: an edit is being typed, or the zone picker is open and has the keys.
pub fn editing() -> bool {
    UI.with(|u| {
        let u = u.borrow();
        u.edit.is_some()
            || (SEARCH.with(|s| s.borrow().is_some())
                && crate::system_info::automatic_timezone() != crate::system_info::AutoTimezone::On)
    })
}

/// Whether the zone picker's search field is open.
pub fn search_open() -> bool {
    SEARCH.with(|s| s.borrow().is_some())
}

/// Tests: the edit being typed, if any.
#[cfg(test)]
pub fn edit() -> Option<Edit> {
    UI.with(|u| u.borrow().edit)
}

/// A typed character. True when the pane took it.
pub fn typing(c: char) -> bool {
    if UI.with(|u| u.borrow().edit.is_some_and(|e| e != Edit::Zone)) {
        UI.with(|u| {
            let mut u = u.borrow_mut();
            let ok = match u.edit {
                Some(Edit::Date) => c.is_ascii_digit() || c == '-',
                Some(Edit::Time) => c.is_ascii_digit() || c == ':',
                Some(Edit::Server) => c.is_ascii_alphanumeric() || c == '.' || c == '-',
                Some(Edit::Zone) => !c.is_control(),
                None => false,
            };
            if ok && u.typed.chars().count() < 64 {
                u.typed.push(c);
            }
            if u.edit == Some(Edit::Zone) {
                u.debounce.typed(std::time::Instant::now());
            }
        });
        return true;
    }
    if SEARCH.with(|s| s.borrow().is_some()) {
        let pushed = SEARCH.with(|s| {
            let mut s = s.borrow_mut();
            match s.as_mut() {
                Some(t) if !c.is_control() && t.chars().count() < 40 => {
                    t.push(c);
                    true
                }
                _ => false,
            }
        });
        if pushed {
            UI.with(|u| u.borrow_mut().debounce.typed(std::time::Instant::now()));
        }
        return true;
    }
    false
}

/// Backspace, Return or Escape while editing. True when used.
pub fn key(code: u32) -> bool {
    if !editing() {
        return false;
    }
    match code {
        14 => {
            // the zone search field holds its own text; the other edits hold theirs in `typed`
            if UI.with(|u| u.borrow().edit) == Some(Edit::Zone) {
                SEARCH.with(|s| {
                    if let Some(t) = s.borrow_mut().as_mut() {
                        t.pop();
                    }
                });
                UI.with(|u| u.borrow_mut().debounce.typed(std::time::Instant::now()));
            } else {
                UI.with(|u| u.borrow_mut().typed.pop());
            }
        }
        1 => UI.with(|u| {
            let mut u = u.borrow_mut();
            u.edit = None;
            u.typed.clear();
        }),
        28 | 96 => commit(),
        _ => return false,
    }
    true
}

/// Open the edit of `kind` for typing (a field starts from what the system reads now).
pub fn begin(kind: Edit) {
    UI.with(|u| {
        let mut u = u.borrow_mut();
        u.typed = match kind {
            Edit::Server => crate::system_info::ntp_server(),
            Edit::Date | Edit::Time => {
                let (d, t) = crate::system_info::local_date_time();
                if kind == Edit::Date { d } else { t }
            }
            Edit::Zone => String::new(),
        };
        u.edit = Some(kind);
        u.note = None;
    });
    if kind == Edit::Zone {
        SEARCH.with(|s| *s.borrow_mut() = Some(String::new()));
    }
}

/// Leave everything: no edit, no search, no note, the page back at the current zone.
pub fn reset() {
    UI.with(|u| *u.borrow_mut() = Ui::default());
    SEARCH.with(|s| *s.borrow_mut() = None);
    TZ_PAGE.with(|p| p.set(0));
}

pub fn note() -> Option<(String, bool)> {
    UI.with(|u| u.borrow().note.clone())
}

pub fn set_note(text: String, ok: bool) {
    UI.with(|u| u.borrow_mut().note = Some((text, ok)));
}

/// A failure in words: an authorisation refusal says what to do; a missing time service is named.
pub fn explain(e: &str) -> String {
    if e.contains("Access denied") || e.contains("authentication") || e.contains("Interactive") || e.contains("authorization") {
        "Changing the date, time or time zone needs administrator approval.".into()
    } else if e.contains("NTP not supported") || e.contains("not supported") {
        "Automatic date & time needs the time service (systemd-timesyncd), which is not installed on this computer.".into()
    } else if e.contains("Permission denied") || e.contains("PermissionDenied") {
        "The choice is kept in your settings, but applying it to the system needs administrator approval.".into()
    } else {
        e.to_string()
    }
}

/// Return: apply what was typed.
fn commit() {
    let (kind, text) = UI.with(|u| {
        let u = u.borrow();
        (u.edit, u.typed.clone())
    });
    if let Some(kind) = kind {
        let result = match kind {
            Edit::Server => crate::system_info::set_ntp_server(&text).map(|_| format!("NTP server set to {}.", text.trim())),
            Edit::Date | Edit::Time => {
                let (date, time) = crate::system_info::local_date_time();
                let (d, t) = if kind == Edit::Date { (text.as_str(), time.as_str()) } else { (date.as_str(), text.as_str()) };
                crate::system_info::set_time(d, t).map(|_| format!("{} set to {text}.", if kind == Edit::Date { "Date" } else { "Time" }))
            }
            // the zone search reads its query from the field, not from `typed`
            Edit::Zone => {
                let q = SEARCH.with(|s| s.borrow().clone()).unwrap_or_default();
                match crate::system_info::search_timezones_in(&q, &crate::system_info::list_timezones(), &crate::system_info::country_names())
                    .first()
                    .cloned()
                {
                    Some(z) => apply_timezone(&z),
                    None => Err(format!("No time zone matches “{}”.", q.trim())),
                }
            }
        };
        UI.with(|u| {
            let mut u = u.borrow_mut();
            match result {
                Ok(msg) => {
                    u.edit = None;
                    u.typed.clear();
                    u.note = Some((msg, true));
                }
                Err(e) => u.note = Some((explain(&e), false)),
            }
        });
        return;
    }
    // the zone search (no edit being typed): the best match, applied
    if kind.is_none() {
        if let Some(q) = SEARCH.with(|s| s.borrow().clone()) {
            if let Some(z) = crate::system_info::search_timezones_in(&q, &crate::system_info::list_timezones(), &crate::system_info::country_names())
                .first()
                .cloned()
            {
                let _ = apply_timezone(&z);
            }
        }
    }
}

/// Set the zone through timedated, leave the picker, and say how it went.
pub fn apply_timezone(tz: &str) -> Result<String, String> {
    let r = crate::system_info::set_timezone(tz);
    UI.with(|u| {
        let mut u = u.borrow_mut();
        match &r {
            Ok(()) => u.note = Some((format!("Time zone set to {}.", friendly(tz)), true)),
            Err(e) => u.note = Some((explain(e), false)),
        }
    });
    reset_after_zone();
    r.map(|_| format!("timezone {tz}"))
}

/// The picker closes once a zone is chosen.
fn reset_after_zone() {
    SEARCH.with(|s| *s.borrow_mut() = None);
    UI.with(|u| {
        let mut u = u.borrow_mut();
        if u.edit == Some(Edit::Zone) {
            u.edit = None;
            u.typed.clear();
        }
    });
    TZ_PAGE.with(|p| p.set(0));
}

/// The zone list's page offset (tests and the Earlier / Later buttons).
pub fn tz_page() -> i32 {
    TZ_PAGE.with(|p| p.get())
}

/// Move the zone list by `d` pages.
pub fn move_tz_page(d: i32) {
    TZ_PAGE.with(|p| p.set(p.get() + d));
}

/// "America/New_York" in words (the pane's own copy of the shared wording).
fn friendly(id: &str) -> String {
    match id.rsplit_once('/') {
        Some((region, city)) => format!("{} ({})", city.replace('_', " "), region.replace('_', " ")),
        None => id.replace('_', " "),
    }
}

// ---- the capture's own values ------------------------------------------------------------------------------------

/// The "Date and time" row's value, as the capture writes it ("Dec 15, 2026 at 5:51:16 AM", or "17:51:16" on the
/// 24-hour clock): the day, month and year, "at", and the time to the second in the 24-hour setting.
pub fn date_and_time_line(m: &crate::pane_values::Moment) -> String {
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let month = months.get((m.month - 1) as usize).copied().unwrap_or("???");
    let hour = if crate::system_info::use_24h() {
        format!("{:02}:{:02}:{:02}", m.hour, m.minute, m.second)
    } else {
        let (h12, meridiem) = match m.hour {
            0 => (12, "AM"),
            1..=11 => (m.hour, "AM"),
            12 => (12, "PM"),
            _ => (m.hour - 12, "PM"),
        };
        format!("{h12}:{:02}:{:02} {meridiem}", m.minute, m.second)
    };
    format!("{month} {}, {} at {hour}", m.day, m.year)
}

/// The abbreviation of a zone from its zoneinfo file's version 2 header ("# ... (LMT) ... -> CST"). None for a v1 file,
/// a link with none, or anything that is not a short code of letters and digits.
pub fn tz_abbreviation(header: &str) -> Option<String> {
    let line = header.lines().find(|l| l.starts_with("#"))?;
    // the version 2 header's LAST parenthesis names the current abbreviation ("... (MST) -7:00 - MST")
    let open = line.rfind('(')?;
    let close = match line[open + 1..].find(')') {
        Some(c) => open + 1 + c,
        None => return None,
    };
    let abbrev = &line[open + 1..close];
    if abbrev.is_empty() || abbrev.len() > 8 || !abbrev.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-') {
        return None;
    }
    Some(abbrev.to_string())
}

/// The "Time zone" row's value: the zone's abbreviation where its zoneinfo file names one, else the zone in words.
pub fn zone_value(tz: &str) -> String {
    if tz.is_empty() {
        return "Unknown".into();
    }
    let zone = zoneinfo_dir().join(tz);
    if let Ok(text) = std::fs::read_to_string(&zone) {
        if let Some(abbrev) = tz_abbreviation(&text) {
            return abbrev;
        }
    }
    friendly(tz)
}

/// The zoneinfo directory (a fixture directory in tests that name one).
fn zoneinfo_dir() -> std::path::PathBuf {
    #[cfg(test)]
    if let Ok(d) = crate::tenv::var("SANKASI_TEST_ZONEINFO_DIR") {
        return std::path::PathBuf::from(d);
    }
    std::path::PathBuf::from("/usr/share/zoneinfo")
}

/// The "Time zone city" row's value: the zone's city and its country ("El Paso, United States").
pub fn zone_city(tz: &str) -> String {
    if tz.is_empty() {
        return "Unknown".into();
    }
    let city = friendly(tz.rsplit('/').next().unwrap_or(tz));
    match crate::system_info::country_names().get(tz).and_then(|cs| cs.first()) {
        Some(c) => format!("{city}, {c}"),
        None => city,
    }
}

/// The Source row's value: the server in use. With the time service on, its own server and when it last set the clock;
/// with it off, the server that will be used.
pub fn source_value() -> String {
    let info = crate::system_info::ntp_info();
    let server = info.server.unwrap_or_else(crate::system_info::ntp_server);
    if !crate::system_info::ntp_enabled() {
        return server;
    }
    match info.last_sync {
        Some(t) => match std::time::SystemTime::now().duration_since(t) {
            Ok(elapsed) => format!("{server}, last synced {}", crate::system_info::ago(elapsed)),
            Err(_) => server,
        },
        None => format!("{server}, not yet"),
    }
}

// ---- drawing -----------------------------------------------------------------------------------------------------

/// The Date & Time pane in the capture's cards.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) {
    let card_x = x + 4;
    let card_w = (w as i32 - 8).max(240) as u32;
    let inner = card_w.saturating_sub(2 * super::PAD_CARD as u32);
    let muted = theme.token("text_secondary").unwrap_or(theme.mut_);
    let danger = theme.token("danger").unwrap_or([200, 40, 40]);
    let ntp_on = crate::system_info::ntp_enabled();
    let can_ntp = crate::system_info::can_ntp();
    let auto_tz = crate::system_info::automatic_timezone();
    let tz = crate::system_info::timezone();
    let moment = crate::pane_values::Moment::now();
    let mut cy = y;

    // 1. Set time and date automatically / Source.
    let card_h = 2 * ROW_H as i32;
    super::solid_card(buf, theme, card_x, cy, card_w, card_h as u32);
    switch_row(buf, font, theme, card_x, cy, card_w, "Set time and date automatically", ntp_on, true, |b, f, t, cx, ry, cw| {
        if can_ntp {
            hits::add(cx, ry, cw, ROW_H, Act::Ntp);
        }
    });
    let ry = cy + ROW_H as i32;
    // the Source row: the server at the right, and the capture's "Set…" button at the far right
    let btn_w = (font.measure(SET_BTN_LABEL).ceil() as i32 + 24).max(72);
    let btn_x = card_x + card_w as i32 - super::PAD_CARD - btn_w;
    let value_room = (btn_x - 24 - card_x - super::PAD_CARD - font.measure("Source").ceil() as i32 - 24).max(60);
    let value = fit_row_text(font, &source_value(), value_room as u32);
    super::row_text(buf, font, theme, card_x, ry, card_w, "Source", &value, super::ValueInk::Muted, false, |_b, _f, _t, _cx, _ry, _cw| {});
    super::button_body(buf, theme, btn_x, ry + (ROW_H as i32 - SET_BTN_H) / 2, btn_w, SET_BTN_H);
    hits::add(btn_x, ry, btn_w as u32, ROW_H, Act::NtpServerEdit);
    cy += card_h + section_h();

    // 2. Date and time / 24-hour time.
    let card_h = 2 * ROW_H as i32;
    super::solid_card(buf, theme, card_x, cy, card_w, card_h as u32);
    let (label_xy, value) = row_cells(font, card_x, cy, card_w, "Date and time", &date_and_time_line(&moment));
    draw_text(buf, font, label_xy.0, label_xy.1, "Date and time", theme.fg);
    draw_value(buf, font, theme, card_x, cy, card_w, "Date and time", &value, super::ValueInk::Fg);
    hits::add(card_x, cy, card_w, ROW_H, Act::DateTimeValue);
    switch_row(buf, font, theme, card_x, cy + ROW_H as i32, card_w, "24-hour time", crate::system_info::use_24h(), false, |_b, _f, _t, cx, ryy, cw| {
        hits::add(cx, ryy, cw, ROW_H, Act::Hour24);
    });
    cy += card_h + section_h();

    // 3. The time zone card.
    let card_h = 3 * ROW_H as i32;
    super::solid_card(buf, theme, card_x, cy, card_w, card_h as u32);
    let auto_on = auto_tz == crate::system_info::AutoTimezone::On;
    let label = fit_row_text(font, auto_label(&auto_tz), inner);
    super::row_text(buf, font, theme, card_x, cy, card_w, &label, "", super::ValueInk::Fg, true, |_b, _f, _t, cx, ryy, cw| {
        if auto_tz != crate::system_info::AutoTimezone::Unavailable {
            hits::add(cx, ryy, cw, ROW_H, Act::AutoTimezone);
        }
    });
    let zone_y = cy + ROW_H as i32;
    let city_y = cy + 2 * ROW_H as i32;
    super::row_text(buf, font, theme, card_x, zone_y, card_w, "Time zone", &zone_value(&tz), super::ValueInk::Muted, true, |_b, _f, _t, cx, ryy, cw| {
        if !auto_on {
            hits::add(cx, ryy, cw, ROW_H, Act::TzSearch);
        }
    });
    super::row_text(buf, font, theme, card_x, city_y, card_w, "Time zone city", &zone_city(&tz), super::ValueInk::Muted, false, |_b, _f, _t, cx, ryy, cw| {
        if !auto_on {
            hits::add(cx, ryy, cw, ROW_H, Act::TzSearch);
        }
    });
    cy += card_h;

    // with the zone not automatic: the picker under the card, as BL1837 had it (search, then the pages around the current zone)
    if !auto_on {
        cy += section_h();
        cy = draw_picker(buf, theme, font, card_x, cy, card_w, &tz);
        cy += section_h();
    }

    // 4. The help button, at the right under the last card (as in the capture).
    let help_x = card_x + card_w as i32 - HELP_D;
    let help_y = cy;
    let face = sankasi_toolkit::controls::capsule_face(theme);
    let ink = sankasi_toolkit::controls::capsule_ink(face, theme);
    let r = (HELP_D / 2) as f32;
    sankasi_toolkit::controls::aa_circle(buf, help_x as f32 + r, help_y as f32 + r, r, face);
    let lh = font.line_height().ceil() as i32;
    draw_text(buf, font, help_x + (HELP_D - lh) / 2, help_y + (HELP_D - lh) / 2, "?", ink);
    hits::add(help_x, help_y, HELP_D as u32, HELP_D as u32, Act::DateTimeHelp);
    cy += HELP_D;

    // the note line: how the last change went, or why a control is off
    if let Some((msg, ok)) = note() {
        let msg = fit_row_text(font, &msg, inner);
        draw_text(buf, font, card_x + super::PAD_CARD, cy + 8, &msg, if ok { theme.fg } else { danger });
        cy += 8 + 18;
    }
    super::note_bottom(cy);
}

fn auto_label(auto_tz: &crate::system_info::AutoTimezone) -> &'static str {
    if *auto_tz == crate::system_info::AutoTimezone::Unavailable {
        "Set time zone automatically using your current location (not available here)"
    } else {
        "Set time zone automatically using your current location"
    }
}

/// The zone picker under the card: the search field, then the matches of the query, or the zones around the current one.
fn draw_picker(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, cy: i32, w: u32, tz: &str) -> i32 {
    let muted = theme.token("text_secondary").unwrap_or(theme.mut_);
    let query = SEARCH.with(|s| s.borrow().clone());
    let field_h = ROW_H as i32;
    super::draw_card(buf, theme, x, cy, w, ROW_H);
    let text_y = cy + (ROW_H as i32 - font.line_height().ceil() as i32) / 2;
    match &query {
        Some(q) if !q.is_empty() => {
            draw_text(buf, font, x + super::PAD_CARD, text_y, q, theme.fg);
            let accent = theme.token("accent").unwrap_or(theme.accent);
            let cx = x + super::PAD_CARD + font.measure(q).ceil() as i32 + 1;
            buf.fill_rect(cx, text_y, 1, font.line_height().ceil() as u32, accent);
        }
        _ => draw_text(buf, font, x + super::PAD_CARD, text_y, "Search city or country", muted),
    }
    hits::add(x, cy, w, ROW_H, Act::TzSearch);
    let mut cy = cy + field_h + super::section_h();
    let results: Vec<String> = match query.as_deref().filter(|q| !q.trim().is_empty()) {
        Some(q) => crate::system_info::search_timezones_in(q, &crate::system_info::list_timezones(), &crate::system_info::country_names())
            .into_iter()
            .take(RESULTS)
            .collect(),
        None => Vec::new(),
    };
    if query.as_deref().is_some_and(|q| !q.trim().is_empty()) {
        if results.is_empty() {
            super::draw_card(buf, theme, x, cy, w, ROW_H);
            super::row_text(buf, font, theme, x, cy, w, "No time zone matches", "", super::ValueInk::Fg, false, |_b, _f, _t, _cx, _ry, _cw| {});
            return cy + ROW_H as i32;
        }
        for (i, name) in results.iter().enumerate() {
            let ry = cy + i as i32 * ROW_H as i32;
            let last = i + 1 == results.len();
            if i == 0 {
                super::solid_card(buf, theme, x, ry, w, results.len() as u32 * ROW_H);
            }
            super::row_text(buf, font, theme, x, ry, w, &friendly(name), "", super::ValueInk::Fg, !last, |_b, _f, _t, cx, ryy, cw| {
                hits::add(cx, ryy, cw, ROW_H, Act::Timezone(name.clone()));
            });
        }
        return cy + results.len() as i32 * ROW_H as i32;
    }
    // no query: the zones around the current one (Earlier / Later turn the pages)
    let all = crate::system_info::list_timezones();
    if all.is_empty() {
        super::solid_card(buf, theme, x, cy, w, ROW_H);
        super::row_text(buf, font, theme, x, cy, w, "No time zones available", "", super::ValueInk::Fg, false, |_b, _f, _t, _cx, _ry, _cw| {});
        return cy + ROW_H as i32;
    }
    let pages_total = all.len().div_ceil(PAGE) as i32;
    let page_now = TZ_PAGE.with(|p| p.get()).clamp(0, pages_total - 1);
    TZ_PAGE.with(|p| p.set(page_now));
    let start = ((page_now as usize) * PAGE).min(all.len().saturating_sub(1));
    let shown = (all.len() - start).min(PAGE);
    super::solid_card(buf, theme, x, cy, w, shown as u32 * ROW_H);
    for i in 0..shown {
        let name = &all[start + i];
        let ry = cy + i as i32 * ROW_H as i32;
        let last = i + 1 == shown;
        if *name == tz {
            let accent = theme.token("accent").unwrap_or(theme.accent);
            sankasi_toolkit::anim::blend_rect(buf, x + 4, ry, w.saturating_sub(8), ROW_H, accent, 0.18);
        }
        let value = if *name == tz { "Current" } else { "" };
        let colour = if *name == tz { super::ValueInk::Accent } else { super::ValueInk::Fg };
        super::row_text(buf, font, theme, x, ry, w, &friendly(name), value, colour, !last, |_b, _f, _t, cx, ryy, cw| {
            hits::add(cx, ryy, cw, ROW_H, Act::Timezone(name.clone()));
        });
    }
    let cy = cy + shown as i32 * ROW_H as i32 + 12;
    let mut bx = x + w as i32;
    for (label, delta, enabled) in [("Later", 1, page_now + 1 < pages_total), ("Earlier", -1, page_now > 0)] {
        let bw = font.measure(label).ceil() as i32 + 32;
        bx -= bw;
        if enabled {
            super::button_body(buf, theme, bx, cy, bw, 28);
            draw_text(buf, font, bx + 16, cy + (28 - font.line_height().ceil() as i32) / 2, label, theme.fg);
            hits::add(bx, cy, bw as u32, 28, Act::DateTimeTzPage(delta));
        } else {
            draw_text(buf, font, bx + 16, cy + (28 - font.line_height().ceil() as i32) / 2, label, muted);
        }
        bx -= 8;
    }
    cy + 28
}

/// A switch row: the label left, the switch in the shared slot, the divider of the card between rows; `on_click` registers
/// the row's click target (a row that cannot work registers none).
fn switch_row(
    buf: &mut Renderer,
    font: &mut FontCache,
    theme: &Theme,
    x: i32,
    y: i32,
    w: u32,
    label: &str,
    on: bool,
    divider: bool,
    on_click: impl FnOnce(&mut Renderer, &mut FontCache, &Theme, i32, i32, u32),
) {
    super::row_text(buf, font, theme, x, y, w, label, "", super::ValueInk::Fg, divider, |b, f, t, cx, ry, cw| {
        on_click(b, f, t, cx, ry, cw);
        let (tx, ty) = super::toggle_slot(cx, cw, ry, ROW_H);
        let now = std::time::Instant::now();
        let tw = SWITCHES.with(|s| {
            let mut s = s.borrow_mut();
            let tw = s.entry((tx, ty)).or_insert_with(|| sankasi_toolkit::controls::Tween::switch(if on { 1.0 } else { 0.0 }));
            tw.reduce_motion = t.reduce_motion;
            tw.set_target(if on { 1.0 } else { 0.0 }, now);
            tw.value(now)
        });
        sankasi_toolkit::controls::draw_switch(b, t, tx, ty, tw, false);
    });
}

/// The value at the right of a row, cut to the room right of its label (the shared row wording).
fn draw_value(buf: &mut Renderer, font: &mut FontCache, theme: &Theme, x: i32, y: i32, w: u32, label: &str, value: &str, ink: super::ValueInk) {
    let lh = font.line_height().ceil() as i32;
    let ty = y + (ROW_H as i32 - lh) / 2;
    let room = (w as i32 - 2 * super::PAD_CARD - font.measure(label).ceil() as i32 - 24).max(40);
    let value = fit_row_text(font, value, room as u32);
    let vw = font.measure(&value).ceil() as i32;
    let colour = match ink {
        super::ValueInk::Fg => theme.fg,
        super::ValueInk::Muted => theme.token("text_secondary").unwrap_or(theme.mut_),
        super::ValueInk::Accent => theme.token("accent").unwrap_or(theme.accent),
    };
    draw_text(buf, font, x + w as i32 - super::PAD_CARD - vw, ty, &value, colour);
}

/// (label x, label y) of a row's label, and the value cut to the row.
fn row_cells(font: &mut FontCache, x: i32, y: i32, w: u32, label: &str, value: &str) -> ((i32, i32), String) {
    let lh = font.line_height().ceil() as i32;
    let ty = y + (ROW_H as i32 - lh) / 2;
    let room = (w as i32 - 2 * super::PAD_CARD - font.measure(label).ceil() as i32 - 24).max(40);
    ((x + super::PAD_CARD, ty), fit_row_text(font, value, room as u32))
}
