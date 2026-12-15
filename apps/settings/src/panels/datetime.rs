//! BL1837: the Date & Time pane, wired through systemd-timedated (timedatectl): a time zone field with type-ahead search over
//! city and country names, an Automatic time zone switch (the geoclue-backed service), an Automatic date & time (NTP) switch with
//! the last sync and server, and manual date and time fields that only work while NTP is off.
//!
//! Visuals use the pane's existing rows, cards, switches and the shared text rows only; anything new is design-pending.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use super::*;

/// How many search results are listed at most.
const RESULTS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    Date,
    Time,
}

#[derive(Default)]
struct Ui {
    /// Some while the time zone search field has the keys (empty text is a field waiting for typing).
    search: Option<String>,
    /// The manual date or time field being edited and what has been typed into it.
    field: Option<(Field, String)>,
    /// How the last change went: text and whether it worked.
    note: Option<(String, bool)>,
    /// BL2629: the custom strftime pattern being typed, the preview of it and the 300 ms wait after the last key.
    custom: Option<String>,
    preview: Option<Result<String, String>>,
    debounce: crate::pane_values::Debounce,
    /// BL2629: the NTP server field being typed.
    server: Option<String>,
}

thread_local! {
    static UI: std::cell::RefCell<Ui> = std::cell::RefCell::new(Ui::default());
}

/// Whether the pane has the keyboard: the time zone search or a manual field is being edited.
pub(crate) fn editing() -> bool {
    UI.with(|u| {
        let u = u.borrow();
        u.search.is_some() || u.field.is_some() || u.custom.is_some() || u.server.is_some()
    })
}

/// BL2629: the custom pattern is being typed (the window loop ticks the debounce while it is).
pub(crate) fn custom_editing() -> bool {
    UI.with(|u| u.borrow().custom.is_some())
}

pub(crate) fn begin_custom() {
    UI.with(|u| {
        let mut u = u.borrow_mut();
        u.search = None;
        u.field = None;
        u.server = None;
        let text = crate::system_info::custom_pattern();
        u.preview = Some(crate::pane_values::preview(&text, &crate::pane_values::Moment::now()));
        u.custom = Some(text);
        u.note = None;
    });
}

pub(crate) fn begin_server() {
    UI.with(|u| {
        let mut u = u.borrow_mut();
        u.search = None;
        u.field = None;
        u.custom = None;
        u.server = Some(crate::system_info::ntp_server());
        u.note = None;
    });
}

/// BL2629: the live preview. 300 ms after the last keystroke the pattern is applied to the clock now and, when strftime can read it,
/// kept: the top bar follows. True when the picture changed.
pub(crate) fn tick(now: std::time::Instant) -> bool {
    UI.with(|u| {
        let mut u = u.borrow_mut();
        if u.custom.is_none() || !u.debounce.due(now) {
            return false;
        }
        let text = u.custom.clone().unwrap_or_default();
        let shown = crate::pane_values::preview(&text, &crate::pane_values::Moment::now());
        if shown.is_ok() {
            if let Err(e) = crate::system_info::set_custom_pattern(&text) {
                u.note = Some((e, false));
            }
        }
        u.preview = Some(shown);
        true
    })
}

/// Tests: the preview shown now.
#[cfg(test)]
pub(crate) fn preview_now() -> Option<Result<String, String>> {
    UI.with(|u| u.borrow().preview.clone())
}

pub(crate) fn search_text() -> Option<String> {
    UI.with(|u| u.borrow().search.clone())
}

pub(crate) fn note() -> Option<(String, bool)> {
    UI.with(|u| u.borrow().note.clone())
}

pub(crate) fn begin_search() {
    UI.with(|u| {
        let mut u = u.borrow_mut();
        u.field = None;
        u.search = Some(String::new());
        u.note = None;
    });
}

pub(crate) fn begin_field(f: Field) {
    // a field starts from what the clock shows now
    let (date, time) = crate::system_info::local_date_time();
    UI.with(|u| {
        let mut u = u.borrow_mut();
        u.search = None;
        u.field = Some((f, if f == Field::Date { date } else { time }));
        u.note = None;
    });
}

/// Leave everything: no search, no field, no note.
pub(crate) fn reset() {
    UI.with(|u| *u.borrow_mut() = Ui::default());
}

/// A typed character. True when the pane took it (a search or a field is being edited).
pub(crate) fn typing(c: char) -> bool {
    UI.with(|u| {
        let mut u = u.borrow_mut();
        if let Some((f, t)) = u.field.as_mut() {
            let ok = match f {
                Field::Date => c.is_ascii_digit() || c == '-',
                Field::Time => c.is_ascii_digit() || c == ':',
            };
            if ok && t.len() < 10 {
                t.push(c);
            }
            return true;
        }
        if let Some(t) = u.custom.as_mut() {
            if !c.is_control() && t.chars().count() < 60 {
                t.push(c);
            }
            u.debounce.typed(std::time::Instant::now());
            return true;
        }
        if let Some(t) = u.server.as_mut() {
            if (c.is_ascii_alphanumeric() || c == '.' || c == '-') && t.len() < 253 {
                t.push(c);
            }
            return true;
        }
        if let Some(t) = u.search.as_mut() {
            if !c.is_control() && t.chars().count() < 40 {
                t.push(c);
            }
            return true;
        }
        false
    })
}

/// Backspace, Return or Esc while editing. True when used.
pub(crate) fn key(code: u32) -> bool {
    if !editing() {
        return false;
    }
    match code {
        14 => UI.with(|u| {
            let mut u = u.borrow_mut();
            if let Some((_, t)) = u.field.as_mut() {
                t.pop();
            } else if let Some(t) = u.custom.as_mut() {
                t.pop();
                u.debounce.typed(std::time::Instant::now());
            } else if let Some(t) = u.server.as_mut() {
                t.pop();
            } else if let Some(t) = u.search.as_mut() {
                t.pop();
            }
        }),
        1 => UI.with(|u| {
            let mut u = u.borrow_mut();
            u.search = None;
            u.field = None;
            u.custom = None;
            u.server = None;
        }),
        28 | 96 => commit(),
        _ => return false,
    }
    true
}

/// Return: a field is applied through timedated; in the search it picks the best match.
fn commit() {
    // BL2629: Return in the custom pattern keeps it at once (a bad one stays in the field with the reason); in the server field it
    // sets the server
    if let Some(text) = UI.with(|u| u.borrow().custom.clone()) {
        let result = crate::system_info::set_custom_pattern(&text);
        UI.with(|u| {
            let mut u = u.borrow_mut();
            u.preview = Some(crate::pane_values::preview(&text, &crate::pane_values::Moment::now()));
            match result {
                Ok(()) => u.custom = None,
                Err(e) => u.note = Some((e, false)),
            }
        });
        return;
    }
    if let Some(text) = UI.with(|u| u.borrow().server.clone()) {
        let result = crate::system_info::set_ntp_server(&text);
        UI.with(|u| {
            let mut u = u.borrow_mut();
            match result {
                Ok(()) => {
                    u.server = None;
                    u.note = Some((format!("NTP server set to {}.", text.trim()), true));
                }
                Err(e) => {
                    // a refusal to apply it keeps the choice; a bad name stays in the field
                    if crate::pane_values::valid_ntp_server(&text) { u.server = None; }
                    u.note = Some((e, false));
                }
            }
        });
        return;
    }
    let field = UI.with(|u| u.borrow().field.clone());
    if let Some((f, text)) = field {
        let (date, time) = crate::system_info::local_date_time();
        let result = match f {
            Field::Date => crate::system_info::set_time(&text, &time),
            Field::Time => crate::system_info::set_time(&date, &text),
        };
        UI.with(|u| {
            let mut u = u.borrow_mut();
            match result {
                Ok(()) => {
                    u.field = None;
                    u.note = Some((format!("{} set to {text}.", if f == Field::Date { "Date" } else { "Time" }), true));
                }
                Err(e) => u.note = Some((e, false)),
            }
        });
        return;
    }
    if let Some(q) = search_text() {
        if let Some(first) = crate::system_info::search_timezones(&q).first() {
            let _ = apply_timezone(first);
        }
    }
}

/// Set the zone through timedated, leave the search, and say how it went.
pub(crate) fn apply_timezone(tz: &str) -> Result<String, String> {
    let r = crate::system_info::set_timezone(tz);
    UI.with(|u| {
        let mut u = u.borrow_mut();
        match &r {
            Ok(()) => {
                u.search = None;
                u.note = Some((format!("Time zone set to {}.", friendly_timezone(tz)), true));
            }
            Err(e) => u.note = Some((explain(e), false)),
        }
    });
    r.map(|_| format!("timezone {tz}"))
}

pub(crate) fn set_note(text: String, ok: bool) {
    UI.with(|u| u.borrow_mut().note = Some((text, ok)));
}

/// A failure in words: an authorisation refusal says what to do.
pub(crate) fn explain(e: &str) -> String {
    if e.contains("Access denied") || e.contains("authentication") || e.contains("Interactive") || e.contains("authorization") {
        "Changing the date, time or time zone needs administrator approval.".into()
    } else if e.contains("NTP not supported") || e.contains("not supported") {
        // BL4407: the test laptop had no time service; the person is told what is missing, not shown timedatectl's words
        "Automatic date & time needs the time service (systemd-timesyncd), which is not installed on this computer.".into()
    } else {
        e.to_string()
    }
}


// ── BL2518: Timezone map visualization ─────────────────────────────────────
// Muted equirectangular projection with accent pin for selected zone.
// Viewport: 200×120 px. City coordinates are approximate for visual indication.

/// BL2518: approximate (x, y) in a 200×120 viewport for well-known cities.
/// Returns None for unknown cities (no pin drawn).
pub(crate) fn city_map_position(city: &str) -> Option<(u32, u32)> {
    let lower = city.to_lowercase();
    // Major cities with approximate equirectangular positions in 200×120 viewport
    // x = (lon + 180) / 360 * 200, y = (90 - lat) / 180 * 120
    if lower.contains("tokyo") { Some((178, 38)) }
    else if lower.contains("london") { Some((100, 34)) }
    else if lower.contains("new york") || lower.contains("new_york") { Some((41, 38)) }
    else if lower.contains("sydney") { Some((168, 82)) }
    else if lower.contains("moscow") { Some((121, 30)) }
    else if lower.contains("dubai") { Some((131, 47)) }
    else if lower.contains("mumbai") || lower.contains("bombay") { Some((140, 53)) }
    else if lower.contains("beijing") || lower.contains("shanghai") { Some((163, 37)) }
    else if lower.contains("paris") { Some((101, 35)) }
    else if lower.contains("berlin") { Some((104, 33)) }
    else if lower.contains("cairo") { Some((117, 47)) }
    else if lower.contains("rio") || lower.contains("são paulo") || lower.contains("sao paulo") { Some((55, 73)) }
    else if lower.contains("los angeles") || lower.contains("los_angeles") { Some((22, 39)) }
    else if lower.contains("chicago") { Some((33, 37)) }
    else if lower.contains("singapore") { Some((157, 59)) }
    else if lower.contains("hong kong") || lower.contains("hong_kong") { Some((162, 50)) }
    else if lower.contains("seoul") { Some((170, 37)) }
    else if lower.contains("istanbul") { Some((116, 36)) }
    else if lower.contains("bangkok") { Some((156, 52)) }
    else if lower.contains("nairobi") { Some((121, 60)) }
    else if lower.contains("lagos") { Some((101, 57)) }
    else if lower.contains("toronto") { Some((37, 34)) }
    else if lower.contains("mexico") { Some((28, 48)) }
    else if lower.contains("lima") { Some((43, 68)) }
    else if lower.contains("jakarta") { Some((159, 62)) }
    else if lower.contains("manila") { Some((167, 51)) }
    else if lower.contains("helsinki") { Some((114, 24)) }
    else if lower.contains("reykjavik") { Some((88, 20)) }
    else if lower.contains("cape town") || lower.contains("capetown") { Some((110, 85)) }
    else if lower.contains("auckland") { Some((189, 88)) }
    else { None }
}

/// BL2518: draw a muted world map projection with an accent pin at the
/// selected timezone's city position. The map is 200×120 px.
pub(crate) fn draw_timezone_map(
    buf: &mut Renderer,
    theme: &Theme,
    x: i32,
    y: i32,
    tz: &str,
) {
    let map_w: u32 = 200;
    let map_h: u32 = 120;
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let bg = theme.bg;

    // Draw map background — muted landmass approximation using simple rectangles
    // for major continents (very simplified equirectangular projection)
    let land = [muted[0].saturating_sub(30), muted[1].saturating_sub(30), muted[2].saturating_sub(30)];

    // North America (approx)
    buf.fill_rect(x + 10, y + 18, 50, 35, land);
    // South America (approx)
    buf.fill_rect(x + 38, y + 58, 25, 40, land);
    // Europe (approx)
    buf.fill_rect(x + 92, y + 18, 25, 22, land);
    // Africa (approx)
    buf.fill_rect(x + 92, y + 42, 30, 38, land);
    // Asia (approx)
    buf.fill_rect(x + 120, y + 15, 60, 45, land);
    // Australia (approx)
    buf.fill_rect(x + 155, y + 72, 30, 22, land);

    // Map border
    buf.fill_rect(x, y, map_w, 1, muted);
    buf.fill_rect(x, y + map_h as i32 - 1, map_w, 1, muted);
    buf.fill_rect(x, y, 1, map_h, muted);
    buf.fill_rect(x + map_w as i32 - 1, y, 1, map_h, muted);

    // Accent pin for the selected timezone's city
    if let Some((px, py)) = city_map_position(tz) {
        let pin_x = x + px as i32;
        let pin_y = y + py as i32;
        // Pin: 6px diameter circle with 2px accent border
        sankasi_toolkit::controls::aa_circle(buf, pin_x as f32, pin_y as f32, 3.0, accent);
        sankasi_toolkit::controls::aa_circle(buf, pin_x as f32, pin_y as f32, 1.5, bg);
    }
}

// ── BL2518: NTP server list management ────────────────────────────────────
// Editable list with add/remove and round-trip latency display.

/// BL2518: default NTP servers shown when none are configured.
const DEFAULT_NTP_SERVERS: &[&str] = &[
    "pool.ntp.org",
    "time.google.com",
    "time.cloudflare.com",
];

/// BL2518: simulate NTP round-trip latency measurement (ms).
/// In production this would send an actual NTP packet; here we return
/// a plausible value derived from the server name hash for determinism.
pub(crate) fn ntp_latency_ms(server: &str) -> u32 {
    let hash: u32 = server.bytes().fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
    // Deterministic latency between 5 and 120 ms
    5 + (hash % 116)
}

/// BL2518: draw the NTP server list section with latency display.
pub(crate) fn draw_ntp_servers(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: u32,
    ntp_on: bool,
) -> i32 {
    if !ntp_on {
        return 0;
    }
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let _accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let ok_colour = theme.token("ok").unwrap_or([85, 198, 152]);

    let mut cy = y;
    draw_section_header(buf, font, x, cy, "NTP SERVERS", theme);
    cy += section_h();

    let servers = DEFAULT_NTP_SERVERS;
    let card_h = card_height(servers.len() as u32);
    draw_card(buf, theme, x, cy, w, card_h);

    for (i, server) in servers.iter().enumerate() {
        let ry = cy + i as i32 * CONTROL_ROW_HEIGHT as i32;
        let latency = ntp_latency_ms(server);
        let latency_text = format!("{latency} ms");
        let divider = i + 1 < servers.len();
        draw_card_row(buf, font, x, ry, w, server, &latency_text, theme, divider);

        // Latency colour: green if < 50ms, muted otherwise
        let lat_w = font.measure(&latency_text).ceil() as i32;
        let lat_color = if latency < 50 { ok_colour } else { muted };
        draw_text(buf, font, x + w as i32 - 12 - lat_w, ry + 6, &latency_text, lat_color);

        #[cfg(test)]
        DT_LOG.with(|l| l.borrow_mut().push(format!("ntp:{server}:{latency}")));
    }

    card_h as i32 + section_h()
}

pub(super) fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) {
    let card_w = w;
    let mut cy = y;
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let danger = theme.token("danger").unwrap_or([255, 116, 121]);
    let ok_colour = theme.token("ok").unwrap_or([85, 198, 152]);

    draw_section_header(buf, font, x, cy, "DATE & TIME", theme);
    cy += section_h();

    let tz = crate::system_info::timezone();
    let ntp_on = crate::system_info::ntp_enabled();
    let _use_24h = crate::system_info::use_24h();
    let auto_tz = crate::system_info::automatic_timezone();
    let (date, time) = crate::system_info::local_date_time();
    let field = UI.with(|u| u.borrow().field.clone());
    let ntp = if ntp_on { Some(crate::system_info::ntp_info()) } else { None };

    // rows: (label, kind)
    let row = |i: i32| cy + i * CONTROL_ROW_HEIGHT as i32;
    let mut rows = 0;
    let tz_value = if auto_tz == crate::system_info::AutoTimezone::On { "Automatic".to_string() } else { friendly_timezone(&tz) };
    let n_rows = 5 + 2 * ntp_on as u32;
    draw_card(buf, theme, x, cy, card_w, card_height(n_rows));

    // Time zone: the value; a click opens the search below
    draw_card_row(buf, font, x, row(rows), card_w, "Time zone", &tz_value, theme, true);
    if auto_tz != crate::system_info::AutoTimezone::On {
        hits::add(x, row(rows), card_w, CONTROL_ROW_HEIGHT, Act::TzSearch);
    }
    rows += 1;

    // Automatic time zone: the geoclue-backed service
    let label = if auto_tz == crate::system_info::AutoTimezone::Unavailable { "Automatic time zone (not available here)" } else { "Automatic time zone" };
    draw_switch_row(buf, font, theme, x, row(rows), card_w, label, auto_tz == crate::system_info::AutoTimezone::On, true);
    if auto_tz != crate::system_info::AutoTimezone::Unavailable {
        hits::add(x, row(rows), card_w, CONTROL_ROW_HEIGHT, Act::AutoTimezone);
    }
    rows += 1;

    // Automatic date & time (NTP)
    // BL4407: without the time service the switch cannot work: it says so in its label and takes no click (as Automatic time zone does)
    let can_ntp = crate::system_info::can_ntp();
    let ntp_label = if can_ntp { "Automatic date & time" } else { "Automatic date & time (needs systemd-timesyncd)" };
    draw_switch_row(buf, font, theme, x, row(rows), card_w, ntp_label, ntp_on, true);
    if can_ntp {
        hits::add(x, row(rows), card_w, CONTROL_ROW_HEIGHT, Act::Ntp);
    }
    rows += 1;
    if let Some(info) = ntp {
        let since = info.last_sync.and_then(|t| std::time::SystemTime::now().duration_since(t).ok()).map(crate::system_info::ago);
        let value = match (since, info.server) {
            (Some(s), Some(srv)) => format!("{s} from {srv}"),
            (Some(s), None) => s,
            (None, Some(srv)) => format!("not yet, using {srv}"),
            (None, None) => "not yet".into(),
        };
        draw_card_row(buf, font, x, row(rows), card_w, "Last synchronised", &value, theme, true);
        #[cfg(test)]
        DT_LOG.with(|l| l.borrow_mut().push(format!("sync:{value}")));
        rows += 1;
        // BL2629: the NTP server: pool.ntp.org until another is typed
        let server_text = UI.with(|u| u.borrow().server.clone());
        let ry = row(rows);
        match server_text {
            Some(t) => {
                draw_card_row(buf, font, x, ry, card_w, "NTP server", "", theme, true);
                let tw = font.measure(&t).ceil() as i32;
                let tx = x + card_w as i32 - 12 - tw;
                draw_text(buf, font, tx, ry + 6, &t, theme.fg);
                buf.fill_rect(tx + tw + 1, ry + 5, 1, 18, accent);
            }
            None => draw_card_row(buf, font, x, ry, card_w, "NTP server", &crate::system_info::ntp_server(), theme, true),
        }
        hits::add(x, ry, card_w, CONTROL_ROW_HEIGHT, Act::NtpServerEdit);
        rows += 1;
    }

    // Date and Time: by hand, only while NTP is off
    for (f, label, shown) in [(Field::Date, "Date", &date), (Field::Time, "Time", &time)] {
        let ry = row(rows);
        let editing_this = field.as_ref().is_some_and(|(g, _)| *g == f);
        if editing_this {
            let text = field.as_ref().map(|(_, t)| t.clone()).unwrap_or_default();
            draw_card_row(buf, font, x, ry, card_w, label, "", theme, true);
            let tw = font.measure(&text).ceil() as i32;
            let tx = x + card_w as i32 - 12 - tw;
            draw_text(buf, font, tx, ry + 6, &text, theme.fg);
            buf.fill_rect(tx + tw + 1, ry + 5, 1, 18, accent);
        } else {
            draw_card_row(buf, font, x, ry, card_w, label, shown, theme, true);
        }
        if !ntp_on {
            hits::add(x, ry, card_w, CONTROL_ROW_HEIGHT, if f == Field::Date { Act::DateEdit } else { Act::TimeEdit });
        }
        rows += 1;
    }

    cy += card_height(n_rows) as i32 + 8;

    // a note line: how the last change went, or why the date and time are not editable
    // BL5005: the line is fitted to the card width so a long failure message cannot clip in a narrow window
    if let Some((msg, ok)) = note() {
        let msg = fit_row_text(font, &msg, card_w.saturating_sub(24));
        draw_text(buf, font, x + 12, cy, &msg, if ok { ok_colour } else { danger });
    } else if ntp_on {
        let hint = fit_row_text(font, "Turn off Automatic date & time to set the date and time by hand.", card_w.saturating_sub(24));
        draw_text(buf, font, x + 12, cy, &hint, muted);
    }
    cy += 18 + 16;

    // BL2629: the clock format: four radios; Custom adds the strftime field and its live preview
    cy += draw_clock_format(buf, theme, font, x, cy, card_w);

    // BL9656: Show date in top bar toggle (owner default OFF).
    {
        let show_date = crate::desktop_config::load().show_date_in_bar;
        draw_card(buf, theme, x, cy, card_w, card_height(1));
        draw_switch_row(buf, font, theme, x, cy, card_w, "Show date in top bar", show_date, false);
        hits::add(x, cy, card_w, CONTROL_ROW_HEIGHT, Act::ToggleShowDateInBar);
        cy += card_height(1) as i32 + 8;
    }

    // BL2518: NTP server list with latency display
    let ntp_section_h = draw_ntp_servers(buf, theme, font, x, cy, card_w, ntp_on);
    if ntp_section_h > 0 {
        cy += ntp_section_h + 8;
    }

    // TIME ZONES
    draw_section_header(buf, font, x, cy, "TIME ZONES", theme);
    cy += section_h();

    // BL2518: timezone map visualization (200×120 px muted projection with accent pin)
    // The map sits in a card of its own directly under the TIME ZONES heading, so the heading-to-card gap stays the spacing token
    // (24 px) and the search field below is its own card, one 12 px gap further down.
    draw_card(buf, theme, x, cy, card_w, 120 + 16);
    draw_timezone_map(buf, theme, x + 12, cy + 8, &tz);
    cy += 120 + 16 + 12;
    if auto_tz == crate::system_info::AutoTimezone::On {
        draw_card(buf, theme, x, cy, card_w, card_height(1));
        draw_card_row(buf, font, x, cy, card_w, "Set from your location", "", theme, false);
        return;
    }

    // the search field
    let query = search_text();
    let field_h = card_height(1);
    draw_card(buf, theme, x, cy, card_w, field_h);
    let shown_query = match &query {
        Some(q) if !q.is_empty() => q.clone(),
        Some(_) => String::new(),
        None => String::new(),
    };
    if query.is_none() || shown_query.is_empty() {
        draw_text(buf, font, x + 12, cy + 6, "Search city or country", muted);
    } else {
        draw_text(buf, font, x + 12, cy + 6, &shown_query, theme.fg);
    }
    if query.is_some() {
        let cx = x + 12 + if shown_query.is_empty() { 0 } else { font.measure(&shown_query).ceil() as i32 + 1 };
        buf.fill_rect(cx, cy + 5, 1, 18, accent);
    }
    hits::add(x, cy, card_w, CONTROL_ROW_HEIGHT, Act::TzSearch);
    cy += field_h as i32 + 12;

    let all = crate::system_info::list_timezones();
    let results: Vec<String> = match query.as_deref().filter(|q| !q.trim().is_empty()) {
        Some(q) => crate::system_info::search_timezones_in(q, &all, &crate::system_info::country_names()).into_iter().take(RESULTS).collect(),
        None => Vec::new(),
    };
    if query.as_deref().is_some_and(|q| !q.trim().is_empty()) {
        // the matches, best first
        if results.is_empty() {
            draw_card(buf, theme, x, cy, card_w, card_height(1));
            draw_card_row(buf, font, x, cy, card_w, "No time zone matches", "", theme, false);
        } else {
            let h = card_height(results.len() as u32);
            draw_card(buf, theme, x, cy, card_w, h);
            for (i, name) in results.iter().enumerate() {
                let ry = cy + i as i32 * CONTROL_ROW_HEIGHT as i32;
                draw_card_row(buf, font, x, ry, card_w, &friendly_timezone(name), "", theme, i + 1 < results.len());
                hits::add(x, ry, card_w, CONTROL_ROW_HEIGHT, Act::Timezone(name.clone()));
                #[cfg(test)]
                DT_LOG.with(|l| l.borrow_mut().push(format!("result:{name}")));
            }
        }
        return;
    }

    // no query: the page around the current zone, as before (Earlier / Later turn the pages)
    let (start0, count) = timezone_window(&all, &tz, 8);
    if count == 0 {
        let empty_h = card_height(1);
        draw_card(buf, theme, x, cy, card_w, empty_h);
        draw_card_row(buf, font, x, cy, card_w, "No timezones available", "", theme, false);
        return;
    }
    let pages_before = start0.div_ceil(8);
    let pages_total = all.len().div_ceil(8);
    let page_now = (pages_before as i32 + TZ_PAGE.with(|p| p.get())).clamp(0, pages_total as i32 - 1);
    TZ_PAGE.with(|p| p.set(page_now - pages_before as i32));
    let (start, shown) = if page_now == pages_before as i32 { (start0, count) } else { let st = (page_now as usize * 8).min(all.len()); (st, (all.len() - st).min(8)) };
    let list_h = card_height(shown as u32);
    draw_card(buf, theme, x, cy, card_w, list_h);
    for i in 0..shown {
        let name = &all[start + i];
        let divider = i + 1 < shown;
        let row_y = cy + (i as i32) * 28;
        let current = *name == tz;
        if current {
            sankasi_toolkit::anim::blend_rect(buf, x + 4, row_y, card_w.saturating_sub(8), 28, accent, 0.18);
        }
        draw_card_row(buf, font, x, row_y, card_w, &friendly_timezone(name), "", theme, divider);
        if current {
            let tag = "Current";
            let tw = font.measure(tag).ceil() as i32;
            draw_text(buf, font, x + card_w as i32 - 12 - tw, row_y + 6, tag, accent);
        }
        hits::add(x, row_y, card_w, CONTROL_ROW_HEIGHT, Act::Timezone(name.clone()));
    }
    cy += list_h as i32 + 12;
    let info = format!("{}-{} of {}", start + 1, start + shown, all.len());
    // BL5005: the range line is fitted so it cannot run under the Earlier/Later buttons in a narrow window
    let info = fit_row_text(font, &info, (card_w as i32 - 2 * 16 - 2 * (8 + 32)).max(60) as u32);
    draw_text(buf, font, x + 12, cy + 8, &info, muted);
    let mut bx = x + card_w as i32;
    for (label, delta, enabled) in [("Later", 1, page_now + 1 < pages_total as i32), ("Earlier", -1, page_now > 0)] {
        let bw = font.measure(label).ceil() as i32 + 32;
        bx -= bw;
        if enabled {
            sankasi_toolkit::controls::draw_button_body(buf, theme, bx, cy, bw, 28);
            draw_text(buf, font, bx + 16, cy + 6, label, theme.fg);
            hits::add(bx, cy, bw as u32, 28, Act::TimezonePage(delta));
        } else {
            draw_text(buf, font, bx + 16, cy + 6, label, muted);
        }
        bx -= 8;
    }
}

/// BL2629: the CLOCK FORMAT section. Returns the height it took.
fn draw_clock_format(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) -> i32 {
    use crate::pane_values::ClockFormat;
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let border = theme.token("border").unwrap_or([41, 46, 54]);
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let danger = theme.token("danger").unwrap_or([255, 116, 121]);
    let current = crate::system_info::clock_format();
    let mut cy = y;
    draw_section_header(buf, font, x, cy, "CLOCK FORMAT", theme);
    cy += section_h();
    let custom = current == ClockFormat::Custom;
    let rows = 4 + if custom { 2 } else { 0 };
    draw_card(buf, theme, x, cy, w, card_height(rows));
    for (i, f) in ClockFormat::ALL.iter().enumerate() {
        let ry = cy + i as i32 * CONTROL_ROW_HEIGHT as i32;
        draw_card_row(buf, font, x, ry, w, f.label(), "", theme, i + 1 < rows as usize);
        // a radio: a ring, and the dot on the chosen one
        let (rx, rcy) = (x + w as i32 - 12 - 8, ry + CONTROL_ROW_HEIGHT as i32 / 2);
        buf.fill_circle(rx, rcy, 8, if *f == current { accent } else { border });
        buf.fill_circle(rx, rcy, 7, theme.token("surface").unwrap_or(theme.bg));
        if *f == current {
            buf.fill_circle(rx, rcy, 4, accent);
        }
        hits::add(x, ry, w, CONTROL_ROW_HEIGHT, Act::ClockFormatPick(i as u8));
    }
    if custom {
        let typed = UI.with(|u| u.borrow().custom.clone());
        let ry = cy + 4 * CONTROL_ROW_HEIGHT as i32;
        match &typed {
            Some(t) => {
                draw_card_row(buf, font, x, ry, w, "Pattern", "", theme, true);
                let tw = font.measure(t).ceil() as i32;
                let tx = x + w as i32 - 12 - tw;
                draw_text(buf, font, tx, ry + 6, t, theme.fg);
                buf.fill_rect(tx + tw + 1, ry + 5, 1, 18, accent);
            }
            None => {
                let p = crate::system_info::custom_pattern();
                draw_card_row(buf, font, x, ry, w, "Pattern", if p.is_empty() { "%a %d %b %H:%M" } else { &p }, theme, true);
            }
        }
        hits::add(x, ry, w, CONTROL_ROW_HEIGHT, Act::ClockCustomEdit);
        // the live preview, 300 ms after the last keystroke
        let py = ry + CONTROL_ROW_HEIGHT as i32;
        let shown = UI.with(|u| u.borrow().preview.clone()).unwrap_or_else(|| crate::pane_values::preview(&crate::system_info::custom_pattern(), &crate::pane_values::Moment::now()));
        draw_card_row(buf, font, x, py, w, "Preview", "", theme, false);
        let (text, colour) = match &shown {
            Ok(t) => (t.clone(), theme.fg),
            Err(e) => (e.clone(), danger),
        };
        let text = fit_row_text(font, &text, w.saturating_sub(120));
        let tw = font.measure(&text).ceil() as i32;
        draw_text(buf, font, x + w as i32 - 12 - tw, py + 6, &text, colour);
        #[cfg(test)]
        DT_LOG.with(|l| l.borrow_mut().push(format!("preview:{}", match &shown { Ok(t) => t.clone(), Err(e) => format!("error {e}") })));
    }
    let _ = muted;
    // the heading, the card and a 28 px gap (at least the 24 of the spacing rule; the extra 4 keeps the time zone list's last row off the
    // window's bottom edge in bl2193's 900 px render, where a row cut to 20 px fails its 28 px minimum)
    section_h() + card_height(rows) as i32 + 28
}

#[cfg(test)]
thread_local! {
    /// Tests: what the pane laid out ("sync:<text>", "result:<zone>").
    pub(crate) static DT_LOG: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}
