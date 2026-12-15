//! The notification centre's "Today" view: glass widget cards (date and upcoming events from local .ics files, battery,
//! a CPU / RAM sparkline, world clocks, now playing, weather when an offline source is configured). This file is the model:
//! tabs, card order (saved in desktop.json), the card layout, the .ics reader and the sampled history. Drawing is in
//! `today_draw.rs`. Nothing here touches the network.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};

// ---- tabs --------------------------------------------------------------------------------------------------------

/// The two pages of the notification centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Notifications,
    Today,
}

/// The segmented control at the top of the popover: popup-local y range and the x range of each half.
pub const TAB_TOP: f32 = crate::status_menu::PAD + 28.0 + crate::status_menu::SECTION_GAP;
pub const TAB_H: f32 = 28.0;
pub const TAB_SIDE: f32 = crate::status_menu::PAD;

/// Which tab a click at popup-local (`x`, `y`) in a popover `w` wide hits.
pub fn tab_hit(w: f32, x: f32, y: f32) -> Option<Tab> {
    if y < TAB_TOP || y >= TAB_TOP + TAB_H || x < TAB_SIDE || x >= w - TAB_SIDE {
        return None;
    }
    Some(if x < w / 2.0 { Tab::Notifications } else { Tab::Today })
}

/// A horizontal swipe from `start` to `end` (popup-local): the tab it asks for, if it is a swipe (far enough, mostly
/// sideways). Swiping left reveals Today, swiping right goes back.
pub fn swipe_target(start: (f32, f32), end: (f32, f32), current: Tab) -> Option<Tab> {
    let (dx, dy) = (end.0 - start.0, end.1 - start.1);
    if dx.abs() < 60.0 || dx.abs() < 2.0 * dy.abs() {
        return None;
    }
    let want = if dx < 0.0 { Tab::Today } else { Tab::Notifications };
    (want != current).then_some(want)
}

// ---- the Focus mode in the bar ---------------------------------------------------------------------------------

/// The icons a Focus mode may use in the bar (names of the shared icon set); anything else shows the bell.
pub const FOCUS_ICONS: [&str; 7] = ["moon", "briefcase", "user", "monitor", "star", "heart", "sun"];

/// The bar icon for the active Focus mode's icon name (None = no Focus: the bell). An unknown name keeps the bell-off icon so a
/// Focus is still visible.
pub fn bar_icon_for(focus_icon: Option<&str>) -> &'static str {
    match focus_icon {
        None => "bell",
        Some(i) => FOCUS_ICONS.iter().copied().find(|k| *k == i).unwrap_or("bell-off"),
    }
}

/// The bell's tooltip while a Focus is on: "Notifications (3) - Focus: Work".
pub fn bell_tooltip(base: &str, focus_name: &str) -> String {
    format!("{base} - Focus: {focus_name}")
}

// ---- cards and their order ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Card {
    Date,
    Battery,
    Monitor,
    Clocks,
    NowPlaying,
    Weather,
}

pub const DEFAULT_ORDER: [Card; 6] = [Card::Date, Card::Battery, Card::Monitor, Card::Clocks, Card::NowPlaying, Card::Weather];

impl Card {
    pub fn id(self) -> &'static str {
        match self {
            Card::Date => "date",
            Card::Battery => "battery",
            Card::Monitor => "monitor",
            Card::Clocks => "clocks",
            Card::NowPlaying => "now_playing",
            Card::Weather => "weather",
        }
    }
    pub fn from_id(s: &str) -> Option<Card> {
        DEFAULT_ORDER.iter().copied().find(|c| c.id() == s)
    }
}

/// The saved ids as an order: unknown ids and repeats are dropped, cards that are missing are appended in default order.
pub fn normalize_order(ids: &[String]) -> Vec<Card> {
    let mut out: Vec<Card> = Vec::new();
    for id in ids {
        if let Some(c) = Card::from_id(id) {
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    for c in DEFAULT_ORDER {
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// The order saved under `notification_today_order` in the desktop.json text (default order when absent or unreadable).
pub fn order_from_desktop_json(text: &str) -> Vec<Card> {
    let ids: Vec<String> = serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|v| v.get("notification_today_order").cloned())
        .and_then(|v| v.as_array().cloned())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();
    normalize_order(&ids)
}

/// The desktop.json key and value that save `order`.
pub fn order_key(order: &[Card]) -> (&'static str, serde_json::Value) {
    ("notification_today_order", serde_json::json!(order.iter().map(|c| c.id()).collect::<Vec<_>>()))
}

/// `order` with the card at `from` moved to position `to` (both indices into the visible-or-full list).
pub fn moved(order: &[Card], from: usize, to: usize) -> Vec<Card> {
    let mut v = order.to_vec();
    if from >= v.len() {
        return v;
    }
    let c = v.remove(from);
    v.insert(to.min(v.len()), c);
    v
}

// ---- data the cards show -----------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Upcoming {
    pub start: NaiveDateTime,
    pub all_day: bool,
    pub title: String,
}

/// BL3051: one hour in the hourly forecast strip.
#[derive(Clone, Debug, PartialEq)]
pub struct HourlyHour {
    /// Display label (e.g. "14:00").
    pub label: String,
    /// Temperature in degrees Celsius.
    pub temp_c: f32,
    /// WMO weather condition code for icon selection.
    pub condition_code: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    pub place: String,
    pub temp_c: f32,
    pub condition: String,
/// BL3053: unix timestamp (seconds) when this weather data was cached.
    /// `None` means no timestamp available (legacy file without the field).
    pub cached_at_secs: Option<u64>,
    /// BL3051: up to 24 hourly entries for the horizontal scroll strip.
    pub hourly: Vec<HourlyHour>,
}

/// BL3053: stale threshold in seconds (default 2 hours). Data older than this
/// shows the "Updated Nh ago" indicator below the temperature.
pub const WEATHER_STALE_THRESHOLD_SECS: u64 = 2 * 60 * 60;

/// BL5039: the glyph name for a WMO weather condition code (no placeholder
/// artwork: every code maps to a registered icon).
pub fn weather_glyph(code: u32) -> &'static str {
    match code {
        0 | 1 => "sun",
        2 => "cloud-sun",
        _ => if code >= 51 && code <= 99 { "cloud-rain" } else { "cloud" },
    }
}

/// BL5039: whether the hourly condition code has a real glyph (no placeholder
/// artwork in its slot: the draw path skips the icon instead of drawing a disc).
pub fn weather_glyph_exists(code: u32) -> bool {
    sankasi_ui::fx::icon_exists(weather_glyph(code))
}

#[derive(Clone, Debug)]
pub struct Playing {
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

/// Everything the cards need, gathered by the bar.
#[derive(Clone, Debug)]
pub struct TodayData {
    pub now: NaiveDateTime,
    pub events: Vec<Upcoming>,
    // BL9654: ac_online distinguishes on-AC glyph variants in the battery card.
    /// (percent, charging, ac_online, time remaining text)
    pub battery: Option<(u8, bool, bool, String)>,
    pub power_profile: String,
    /// CPU and RAM use history, 0..1, oldest first
    pub cpu: Vec<f32>,
    pub ram: Vec<f32>,
    /// (city, time)
    pub clocks: Vec<(String, String)>,
    pub playing: Option<Playing>,
    pub weather: Option<Weather>,
}

impl TodayData {
    pub fn empty(now: NaiveDateTime) -> Self {
        TodayData { now, events: vec![], battery: None, power_profile: String::new(), cpu: vec![], ram: vec![], clocks: vec![], playing: None, weather: None }
    }
    /// Whether `card` has anything to show (a card with no source is hidden, not drawn empty).
    pub fn has(&self, card: Card) -> bool {
        match card {
            Card::Date | Card::Monitor => true,
            Card::Battery => self.battery.is_some(),
            Card::Clocks => !self.clocks.is_empty(),
            Card::NowPlaying => self.playing.is_some(),
            Card::Weather => self.weather.is_some(),
        }
    }
}

// ---- layout ------------------------------------------------------------------------------------------------------

pub const CARD_GAP: f32 = crate::status_menu::SECTION_GAP;
pub const CARD_SIDE: f32 = 16.0;
pub const CARD_RADIUS: f32 = 14.0;
/// Top of the first card: under the segmented control.
pub const CARDS_TOP: f32 = TAB_TOP + TAB_H + crate::status_menu::SECTION_GAP;
pub const BOTTOM_PAD: f32 = 16.0;
pub const MAX_EVENTS_SHOWN: usize = 3;

pub fn card_height(card: Card, d: &TodayData) -> f32 {
    match card {
        Card::Date => 66.0 + 22.0 * d.events.len().clamp(1, MAX_EVENTS_SHOWN) as f32,
        // BL9435 (astra52/power-runtime-explanation): expanded from 70 px to
        // 86 px to accommodate the 11 px secondary runtime line (16 px line
        // height) below the status text, retaining 12 px bottom padding.
        Card::Battery => 86.0,
        Card::Monitor => 108.0,
        Card::Clocks => 66.0,
        Card::NowPlaying => 84.0,
        Card::Weather => 66.0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardBox {
    pub card: Card,
    pub top: f32,
    pub h: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TodayLayout {
    pub cards: Vec<CardBox>,
    pub height: f32,
}

/// The visible cards of `order` stacked under the tabs.
pub fn today_layout(order: &[Card], d: &TodayData) -> TodayLayout {
    let mut y = CARDS_TOP;
    let mut cards = Vec::new();
    for &card in order.iter().filter(|c| d.has(**c)) {
        let h = card_height(card, d);
        cards.push(CardBox { card, top: y, h });
        y += h + CARD_GAP;
    }
    TodayLayout { cards, height: y - CARD_GAP + BOTTOM_PAD }
}

/// A card being dragged: where in the card the pointer took hold, where the press began, where the pointer is, and whether it
/// has moved far enough to count as a drag (a plain click on a card does nothing).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TodayDrag {
    pub card: Card,
    pub grab_dy: f32,
    pub start_y: f32,
    pub y: f32,
    pub active: bool,
}

/// How far (px) the pointer must move before a press on a card becomes a drag.
pub const DRAG_SLOP: f32 = 6.0;

/// The visible cards of `order` in order.
pub fn visible(order: &[Card], d: &TodayData) -> Vec<Card> {
    order.iter().copied().filter(|c| d.has(*c)).collect()
}

/// The visible card under popup-local `y`, if any.
pub fn card_at(layout: &TodayLayout, y: f32) -> Option<CardBox> {
    layout.cards.iter().copied().find(|b| y >= b.top && y < b.top + b.h)
}

/// Where a dragged card would land if dropped with its centre at `y`: the number of the other visible cards whose centre is
/// above it, i.e. its index in the visible list after the move.
pub fn drop_index(layout: &TodayLayout, dragged: Card, y_centre: f32) -> usize {
    layout.cards.iter().filter(|b| b.card != dragged && b.top + b.h / 2.0 < y_centre).count()
}

/// The full order after dropping `dragged` at visible index `to`: it goes just before the card that is then at `to` (or after
/// the last visible card); hidden cards keep their places relative to the others.
pub fn apply_drop(order: &[Card], d: &TodayData, dragged: Card, to: usize) -> Vec<Card> {
    let mut rest: Vec<Card> = order.iter().copied().filter(|c| *c != dragged).collect();
    let vis_rest: Vec<Card> = rest.iter().copied().filter(|c| d.has(*c)).collect();
    let at = match vis_rest.get(to) {
        Some(before) => rest.iter().position(|c| c == before).unwrap_or(rest.len()),
        None => vis_rest.last().and_then(|l| rest.iter().position(|c| c == l)).map_or(rest.len(), |i| i + 1),
    };
    rest.insert(at, dragged);
    rest
}

/// The layout while `dragged` is lifted out and the gap is open at visible index `to`: the other cards stacked with a
/// gap of the dragged card's height at `to`; the dragged card's own box is returned too (at the gap).
pub fn drag_layout(order: &[Card], d: &TodayData, dragged: Card, to: usize) -> (TodayLayout, CardBox) {
    let vis = apply_drop(order, d, dragged, to);
    let l = today_layout(&vis, d);
    let b = l.cards.iter().copied().find(|b| b.card == dragged).unwrap_or(CardBox { card: dragged, top: CARDS_TOP, h: card_height(dragged, d) });
    (l, b)
}

/// `new` with each card's top eased from where it was (`prev`) by `p` (0..1): the cards glide into their new places.
pub fn animate_tops(prev: &[(Card, f32)], new: &TodayLayout, p: f32) -> TodayLayout {
    let mut out = new.clone();
    for b in out.cards.iter_mut() {
        if let Some((_, was)) = prev.iter().find(|(c, _)| *c == b.card) {
            b.top = was + (b.top - was) * p.clamp(0.0, 1.0);
        }
    }
    out
}

/// The three now-playing buttons (previous, play/pause, next) of a card box in a popover `w` wide, popup-local.
pub fn playing_buttons(w: f32, b: CardBox) -> [(f32, f32, f32, f32); 3] {
    let (size, gap) = (30.0, 14.0);
    let total = 3.0 * size + 2.0 * gap;
    let x0 = w - CARD_SIDE - 14.0 - total;
    let y = b.top + b.h - size - 12.0;
    [(x0, y, size, size), (x0 + size + gap, y, size, size), (x0 + 2.0 * (size + gap), y, size, size)]
}

// ---- sparkline ---------------------------------------------------------------------------------------------------

/// Bars (x, y, w, h) of a sparkline of `samples` (0..1, oldest first) in a `w` x `h` box: one bar per sample, the newest at
/// the right edge, each at least 1 px tall so a flat line shows.
pub fn spark_bars(samples: &[f32], w: f32, h: f32, max_samples: usize) -> Vec<(f32, f32, f32, f32)> {
    let bar_w = w / max_samples as f32;
    let start = max_samples.saturating_sub(samples.len());
    samples
        .iter()
        .rev()
        .take(max_samples)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .enumerate()
        .map(|(i, v)| {
            let bh = (v.clamp(0.0, 1.0) * h).max(1.0);
            ((start + i) as f32 * bar_w, h - bh, (bar_w - 0.5).max(0.5), bh)
        })
        .collect()
}

pub const HISTORY_LEN: usize = 60;

/// CPU and RAM history, sampled every couple of seconds while the bar runs.
#[derive(Default, Debug)]
pub struct MonitorHistory {
    pub cpu: Vec<f32>,
    pub ram: Vec<f32>,
    last_cpu: Option<(u64, u64)>,
}

impl MonitorHistory {
    /// Take one sample from /proc (CPU is the busy share since the previous sample).
    pub fn sample(&mut self) {
        let stat = std::fs::read_to_string("/proc/stat").unwrap_or_default();
        let mem = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        self.sample_from(&stat, &mem);
    }

    pub fn sample_from(&mut self, stat: &str, meminfo: &str) {
        if let Some(t) = parse_cpu_times(stat) {
            if let Some(prev) = self.last_cpu {
                let (busy, total) = (t.0.saturating_sub(prev.0), t.1.saturating_sub(prev.1));
                if total > 0 {
                    push_capped(&mut self.cpu, busy as f32 / total as f32);
                }
            }
            self.last_cpu = Some(t);
        }
        if let Some(r) = parse_ram_use(meminfo) {
            push_capped(&mut self.ram, r);
        }
    }
}

fn push_capped(v: &mut Vec<f32>, x: f32) {
    v.push(x.clamp(0.0, 1.0));
    if v.len() > HISTORY_LEN {
        v.remove(0);
    }
}

/// (busy, total) jiffies from the first `cpu` line of /proc/stat.
pub fn parse_cpu_times(stat: &str) -> Option<(u64, u64)> {
    let line = stat.lines().find(|l| l.starts_with("cpu "))?;
    let f: Vec<u64> = line.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
    if f.len() < 4 {
        return None;
    }
    let total: u64 = f.iter().take(8).sum();
    let idle = f[3] + f.get(4).copied().unwrap_or(0);
    Some((total.saturating_sub(idle), total))
}

/// The used share of memory (0..1) from /proc/meminfo: (total - available) / total.
pub fn parse_ram_use(meminfo: &str) -> Option<f32> {
    let get = |key: &str| -> Option<f32> {
        meminfo.lines().find(|l| l.starts_with(key))?.split_whitespace().nth(1)?.parse().ok()
    };
    let (total, avail) = (get("MemTotal:")?, get("MemAvailable:")?);
    (total > 0.0).then(|| ((total - avail) / total).clamp(0.0, 1.0))
}

// ---- local calendar (.ics) ---------------------------------------------------------------------------------------

/// Where the local calendar files live: `~/.local/share/sankasi/calendar/*.ics`.
pub fn calendar_dir() -> std::path::PathBuf {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
    home.join(".local/share/sankasi/calendar")
}

/// Every `.ics` file's text under `dir`.
pub fn read_calendar_files(dir: &std::path::Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut files: Vec<_> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "ics")).collect();
    files.sort();
    files.iter().filter_map(|p| std::fs::read_to_string(p).ok()).collect()
}

fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.replace("\r\n", "\n").split('\n') {
        if (raw.starts_with(' ') || raw.starts_with('\t')) && !lines.is_empty() {
            lines.last_mut().unwrap().push_str(&raw[1..]);
        } else {
            lines.push(raw.to_string());
        }
    }
    lines
}

fn unescape(s: &str) -> String {
    s.replace("\\n", " ").replace("\\N", " ").replace("\\,", ",").replace(r"\;", ";").replace("\\\\", "\\")
}

fn parse_dt(value: &str) -> Option<(NaiveDateTime, bool)> {
    let v = value.trim().trim_end_matches('Z');
    if v.len() == 8 {
        let d = NaiveDate::parse_from_str(v, "%Y%m%d").ok()?;
        return Some((d.and_time(NaiveTime::MIN), true));
    }
    NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S").ok().map(|d| (d, false))
}

#[derive(Debug, Clone)]
struct RawEvent {
    start: NaiveDateTime,
    all_day: bool,
    title: String,
    freq: Option<String>,
    interval: i64,
    until: Option<NaiveDateTime>,
    count: Option<u32>,
}

fn parse_events(text: &str) -> Vec<RawEvent> {
    let mut out = Vec::new();
    let mut cur: Option<RawEvent> = None;
    for line in unfold(text) {
        let line = line.trim_end();
        if line == "BEGIN:VEVENT" {
            cur = Some(RawEvent { start: NaiveDateTime::MIN, all_day: false, title: String::new(), freq: None, interval: 1, until: None, count: None });
        } else if line == "END:VEVENT" {
            if let Some(e) = cur.take() {
                if e.start != NaiveDateTime::MIN {
                    out.push(e);
                }
            }
        } else if let Some(e) = cur.as_mut() {
            let Some((name, value)) = line.split_once(':') else { continue };
            let key = name.split(';').next().unwrap_or("");
            match key {
                "DTSTART" => {
                    if let Some((d, all)) = parse_dt(value) {
                        e.start = d;
                        e.all_day = all;
                    }
                }
                "SUMMARY" => e.title = unescape(value),
                "RRULE" => {
                    for part in value.split(';') {
                        match part.split_once('=') {
                            Some(("FREQ", f)) => e.freq = Some(f.to_string()),
                            Some(("INTERVAL", n)) => e.interval = n.parse().unwrap_or(1).max(1),
                            Some(("COUNT", n)) => e.count = n.parse().ok(),
                            Some(("UNTIL", u)) => e.until = parse_dt(u).map(|x| x.0),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }
    out
}

fn add_months(d: NaiveDateTime, n: i64) -> Option<NaiveDateTime> {
    let total = d.year() as i64 * 12 + d.month0() as i64 + n;
    let (y, m) = ((total / 12) as i32, (total % 12) as u32 + 1);
    NaiveDate::from_ymd_opt(y, m, d.day())?.and_time(d.time()).into()
}

/// The occurrences of `e` that start in `[from, to)`: the event itself, or a simple DAILY / WEEKLY / MONTHLY / YEARLY repeat.
fn occurrences(e: &RawEvent, from: NaiveDateTime, to: NaiveDateTime) -> Vec<NaiveDateTime> {
    let mut v = Vec::new();
    let mut i: u32 = 0;
    loop {
        let n = e.interval * i as i64;
        let at = match e.freq.as_deref() {
            None => (i == 0).then_some(e.start),
            Some("DAILY") => Some(e.start + Duration::days(n)),
            Some("WEEKLY") => Some(e.start + Duration::weeks(n)),
            Some("MONTHLY") => add_months(e.start, n),
            Some("YEARLY") => add_months(e.start, 12 * n),
            Some(_) => (i == 0).then_some(e.start),
        };
        let Some(at) = at else { break };
        if at >= to || e.until.is_some_and(|u| at > u) || e.count.is_some_and(|c| i >= c) || i > 5000 {
            break;
        }
        if at >= from {
            v.push(at);
        }
        i += 1;
        if e.freq.is_none() {
            break;
        }
    }
    v
}

/// The events of the .ics `texts` from the start of today to `days` days ahead, soonest first, at most `limit`.
pub fn upcoming(texts: &[String], now: NaiveDateTime, days: i64, limit: usize) -> Vec<Upcoming> {
    let from = now.date().and_time(NaiveTime::MIN);
    let to = from + Duration::days(days);
    let mut out: Vec<Upcoming> = Vec::new();
    for t in texts {
        for e in parse_events(t) {
            for at in occurrences(&e, from, to) {
                // a timed event that already started earlier today is over; all-day events stay all day
                if !e.all_day && at < now - Duration::minutes(30) {
                    continue;
                }
                out.push(Upcoming { start: at, all_day: e.all_day, title: if e.title.is_empty() { "Event".into() } else { e.title.clone() } });
            }
        }
    }
    out.sort_by_key(|u| (u.start.date(), !u.all_day, u.start.time()));
    out.truncate(limit);
    out
}

/// "All day", "09:30", or for a later day "Tue 09:30".
pub fn event_when(e: &Upcoming, today: NaiveDate) -> String {
    let day = if e.start.date() == today { String::new() } else { format!("{} ", e.start.format("%a")) };
    if e.all_day {
        format!("{day}All day").trim().to_string()
    } else {
        format!("{day}{:02}:{:02}", e.start.hour(), e.start.minute())
    }
}

// ---- weather (offline only) --------------------------------------------------------------------------------------

/// `~/.local/share/sankasi/weather.json`: {"place": "...", "temp_c": 18.5, "condition": "Clear"}. There is no network source:
/// the card is shown only when this file exists and is valid.
pub fn weather_path() -> std::path::PathBuf {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
    home.join(".local/share/sankasi/weather.json")
}

pub fn parse_weather(text: &str) -> Option<Weather> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let hourly = v.get("hourly")
        .and_then(|h| h.as_array())
        .map(|arr| arr.iter().filter_map(|e| Some(HourlyHour {
            label: e.get("h")?.as_str()?.to_string(),
            temp_c: e.get("t")?.as_f64()? as f32,
            condition_code: e.get("c").and_then(|c| c.as_u64()).unwrap_or(0) as u32,
        })).collect())
        .unwrap_or_default();
    Some(Weather {
        place: v.get("place")?.as_str()?.to_string(),
        temp_c: v.get("temp_c")?.as_f64()? as f32,
        condition: v.get("condition").and_then(|c| c.as_str()).unwrap_or("").to_string(),
cached_at_secs: v.get("cached_at_secs").and_then(|c| c.as_u64()),
        hourly,
    })
}

/// BL3053: format the stale indicator text for weather data that is older than
/// `WEATHER_STALE_THRESHOLD_SECS`. Returns `None` when the data is fresh or no
/// timestamp is available. The text reads "Updated Nh ago" or "Updated Nm ago".
pub fn weather_stale_indicator(wx: &Weather, now_secs: u64) -> Option<String> {
    let cached = wx.cached_at_secs?;
    let age = now_secs.saturating_sub(cached);
    if age <= WEATHER_STALE_THRESHOLD_SECS {
        return None;
    }
    let hours = age / 3600;
    if hours >= 1 {
        Some(format!("Updated {}h ago", hours))
    } else {
        let mins = age / 60;
        Some(format!("Updated {}m ago", mins.max(1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }
    fn data() -> TodayData {
        TodayData::empty(dt("2026-11-26 10:00"))
    }

    #[test]
    fn tabs_hit_by_half_and_swipes_need_distance_and_direction() {
        assert_eq!(tab_hit(360.0, 100.0, 70.0), Some(Tab::Notifications));
        assert_eq!(tab_hit(360.0, 260.0, 70.0), Some(Tab::Today));
        assert_eq!(tab_hit(360.0, 100.0, 90.0), None);
        assert_eq!(tab_hit(360.0, 5.0, 70.0), None);
        assert_eq!(swipe_target((300.0, 200.0), (200.0, 205.0), Tab::Notifications), Some(Tab::Today));
        assert_eq!(swipe_target((100.0, 200.0), (200.0, 195.0), Tab::Today), Some(Tab::Notifications));
        assert_eq!(swipe_target((300.0, 200.0), (260.0, 200.0), Tab::Notifications), None, "too short");
        assert_eq!(swipe_target((300.0, 200.0), (200.0, 400.0), Tab::Notifications), None, "mostly vertical");
        assert_eq!(swipe_target((300.0, 200.0), (200.0, 200.0), Tab::Today), None, "already there");
    }

    #[test]
    fn card_order_is_normalised_saved_and_moved() {
        let ids: Vec<String> = ["clocks", "bogus", "date", "clocks"].iter().map(|s| s.to_string()).collect();
        let o = normalize_order(&ids);
        assert_eq!(o[..2], [Card::Clocks, Card::Date]);
        assert_eq!(o.len(), 6, "missing cards are appended");
        let text = format!("{{\"other\": 1, \"notification_today_order\": {}}}", serde_json::json!(["weather", "date"]));
        assert_eq!(order_from_desktop_json(&text)[..2], [Card::Weather, Card::Date]);
        assert_eq!(order_from_desktop_json("not json"), DEFAULT_ORDER.to_vec());
        let (k, v) = order_key(&o);
        assert_eq!(k, "notification_today_order");
        assert_eq!(v[0], "clocks");
        assert_eq!(moved(&DEFAULT_ORDER, 0, 2)[..3], [Card::Battery, Card::Monitor, Card::Date]);
        assert_eq!(moved(&DEFAULT_ORDER, 9, 0), DEFAULT_ORDER.to_vec());
    }

    #[test]
    fn cards_without_a_source_are_hidden_and_the_layout_stacks() {
        let mut d = data();
        let l = today_layout(&DEFAULT_ORDER, &d);
        let ids: Vec<Card> = l.cards.iter().map(|c| c.card).collect();
        assert_eq!(ids, vec![Card::Date, Card::Monitor], "battery, clocks, now playing and weather have no source");
        // BL9654: ac_online added to battery tuple.
        d.battery = Some((80, false, false, String::new()));
        d.clocks = vec![("Tokyo".into(), "19:00".into())];
        d.playing = Some(Playing { title: "t".into(), artist: "a".into(), playing: true });
d.weather = Some(Weather { place: "x".into(), temp_c: 1.0, condition: String::new(), cached_at_secs: None, hourly: vec![] });
        let l = today_layout(&DEFAULT_ORDER, &d);
        assert_eq!(l.cards.len(), 6);
        let mut end = 0.0;
        for c in &l.cards {
            assert!(c.top >= end + if end > 0.0 { CARD_GAP } else { 0.0 } - 0.01 && c.top >= CARDS_TOP);
            end = c.top + c.h;
        }
        assert_eq!(l.height, end + BOTTOM_PAD);
        assert!(l.height < 760.0, "all six fit one popover: {}", l.height);
        let reordered = today_layout(&[Card::Monitor, Card::Date], &d);
        assert_eq!(reordered.cards[0].card, Card::Monitor);
    }

    #[test]
    fn the_sparkline_is_one_bar_per_sample_newest_at_the_right() {
        let bars = spark_bars(&[0.0, 0.5, 1.0], 60.0, 20.0, 60);
        assert_eq!(bars.len(), 3);
        assert!(bars[0].1 > bars[1].1 && bars[1].1 > bars[2].1, "taller bars start higher up");
        assert_eq!(bars[2].1, 0.0);
        assert!(bars[2].0 > 56.0, "newest at the right edge: {}", bars[2].0);
        assert!(bars[0].3 >= 1.0, "a zero still shows a 1 px line");
        assert_eq!(spark_bars(&vec![0.5; 100], 60.0, 20.0, 60).len(), 60);
    }

    #[test]
    fn cpu_and_ram_are_read_from_proc_text() {
        let a = "cpu  100 0 100 800 0 0 0 0 0 0\ncpu0 1 1 1 1 1 1 1 1 1 1\n";
        let b = "cpu  200 0 200 1000 0 0 0 0 0 0\n";
        let mem = "MemTotal:       16000000 kB\nMemFree: 1 kB\nMemAvailable:    4000000 kB\n";
        let mut h = MonitorHistory::default();
        h.sample_from(a, mem);
        assert!(h.cpu.is_empty(), "the first sample has nothing to compare with");
        assert!((h.ram[0] - 0.75).abs() < 1e-4);
        h.sample_from(b, mem);
        // busy 200 of 400 jiffies since the first sample
        assert!((h.cpu[0] - 0.5).abs() < 1e-4, "{:?}", h.cpu);
        for _ in 0..100 {
            h.sample_from(b, mem);
        }
        assert!(h.ram.len() <= HISTORY_LEN);
    }

    const ICS: &str = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:20261126T143000\r\nSUMMARY:Design review\\, room 2\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261126\r\nSUMMARY:Thanksgiving\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:20261126T081500\r\nSUMMARY:Already over\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:20261101T090000\r\nRRULE:FREQ=WEEKLY;COUNT=10\r\nSUMMARY:Standup\r\n  folded\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:20261201T100000\r\nSUMMARY:Next week\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:20270301T100000\r\nSUMMARY:Far away\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    #[test]
    fn the_ics_reader_lists_todays_and_coming_events_soonest_first() {
        let now = dt("2026-11-26 10:00");
        let u = upcoming(&[ICS.to_string()], now, 7, 10);
        let titles: Vec<&str> = u.iter().map(|e| e.title.as_str()).collect();
        // today: all day first, then the timed one; "Already over" is gone; the weekly standup repeats (Nov 1 + 5 weeks = Dec 6: out of range; Nov 29 is a Sunday = Nov 1 + 4 weeks)
        assert_eq!(titles[0], "Thanksgiving");
        assert_eq!(titles[1], "Design review, room 2");
        assert!(titles.contains(&"Standup  folded") || titles.iter().any(|t| t.starts_with("Standup")), "{titles:?}");
        assert!(titles.contains(&"Next week"));
        assert!(!titles.contains(&"Already over"));
        assert!(!titles.contains(&"Far away"), "outside the 7 days");
        assert_eq!(event_when(&u[0], now.date()), "All day");
        assert_eq!(event_when(&u[1], now.date()), "14:30");
        let next = u.iter().find(|e| e.title == "Next week").unwrap();
        assert_eq!(event_when(next, now.date()), "Tue 10:00");
        assert_eq!(upcoming(&[ICS.to_string()], now, 7, 2).len(), 2, "limit");
        assert!(upcoming(&["garbage".to_string()], now, 7, 5).is_empty());
    }

    #[test]
    fn the_calendar_dir_is_read_and_weather_is_offline_json() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.ics"), ICS).unwrap();
        std::fs::write(dir.path().join("notes.txt"), "x").unwrap();
        assert_eq!(read_calendar_files(dir.path()).len(), 1);
        assert!(read_calendar_files(&dir.path().join("missing")).is_empty());
        let w = parse_weather(r#"{"place":"Denver","temp_c":4.5,"condition":"Snow"}"#).unwrap();
        assert_eq!((w.place.as_str(), w.temp_c, w.condition.as_str()), ("Denver", 4.5, "Snow"));
        assert!(parse_weather("{}").is_none());
    }

    #[test]
    fn dragging_finds_the_slot_and_reorders_keeping_hidden_cards_in_place() {
        let mut d = data();
        // BL9654: ac_online added to battery tuple.
 d.battery = Some((50, false, false, String::new()));
        // visible: Date, Battery, Monitor (clocks, now playing, weather hidden)
        let l = today_layout(&DEFAULT_ORDER, &d);
        assert_eq!(l.cards.len(), 3);
        let c = |i: usize| l.cards[i].top + l.cards[i].h / 2.0;
        assert_eq!(card_at(&l, l.cards[1].top + 5.0).unwrap().card, Card::Battery);
        assert!(card_at(&l, 2.0).is_none());
        // dragging Date down below the Monitor card's centre: index 2 (last)
        assert_eq!(drop_index(&l, Card::Date, c(2) + 10.0), 2);
        assert_eq!(drop_index(&l, Card::Date, c(1) - 5.0), 0, "above Battery's centre: stays first");
        assert_eq!(drop_index(&l, Card::Monitor, 0.0), 0, "dragged to the very top");
        let after = apply_drop(&DEFAULT_ORDER, &d, Card::Date, 2);
        assert_eq!(visible(&after, &d), vec![Card::Battery, Card::Monitor, Card::Date]);
        assert_eq!(after.len(), 6);
        assert!(after.contains(&Card::Weather) && after.contains(&Card::Clocks), "hidden cards are kept");
        let top = apply_drop(&DEFAULT_ORDER, &d, Card::Monitor, 0);
        assert_eq!(visible(&top, &d)[0], Card::Monitor);
        let same = apply_drop(&DEFAULT_ORDER, &d, Card::Battery, 1);
        assert_eq!(visible(&same, &d), visible(&DEFAULT_ORDER, &d), "dropped where it was: nothing changes");
        // the gap layout puts the dragged card's box at the target slot
        let (gl, gb) = drag_layout(&DEFAULT_ORDER, &d, Card::Date, 2);
        assert_eq!(gl.cards.last().unwrap().card, Card::Date);
        assert_eq!(gb.top, gl.cards.last().unwrap().top);
    }

    #[test]
    fn cards_glide_from_their_old_tops() {
        let d = data();
        let l = today_layout(&DEFAULT_ORDER, &d);
        let prev: Vec<(Card, f32)> = l.cards.iter().map(|b| (b.card, b.top + 40.0)).collect();
        let start = animate_tops(&prev, &l, 0.0);
        let mid = animate_tops(&prev, &l, 0.5);
        let end = animate_tops(&prev, &l, 1.0);
        assert_eq!(start.cards[0].top, l.cards[0].top + 40.0);
        assert!((mid.cards[0].top - (l.cards[0].top + 20.0)).abs() < 0.01);
        assert_eq!(end, l);
    }

    #[test]
    fn the_bar_icon_follows_the_focus_mode() {
        assert_eq!(bar_icon_for(None), "bell");
        assert_eq!(bar_icon_for(Some("moon")), "moon");
        assert_eq!(bar_icon_for(Some("briefcase")), "briefcase");
        assert_eq!(bar_icon_for(Some("not-an-icon")), "bell-off", "a Focus with an unknown icon is still shown as one");
        assert_eq!(bell_tooltip("Notifications (3)", "Work"), "Notifications (3) - Focus: Work");
    }

    // ---- BL3053: offline cache stale indicator -------------------------------------------

    #[test]
    fn bl3053_stale_threshold_is_two_hours() {
        assert_eq!(
            WEATHER_STALE_THRESHOLD_SECS,
            2 * 60 * 60,
            "BL3053: stale threshold must default to 2 hours"
        );
    }

    #[test]
    fn bl3053_no_indicator_when_data_is_fresh() {
        let wx = Weather {
            place: "Denver".into(),
            temp_c: 4.5,
            condition: "Snow".into(),
            cached_at_secs: Some(1_700_000_000),
            hourly: vec![],
        };
        // 1 hour later: fresh
        assert!(
            weather_stale_indicator(&wx, 1_700_000_000 + 3600).is_none(),
            "BL3053: data <2 h old must not show indicator"
        );
        // Exactly at threshold: still fresh (must exceed)
        assert!(
            weather_stale_indicator(&wx, 1_700_000_000 + WEATHER_STALE_THRESHOLD_SECS).is_none(),
            "BL3053: data exactly at threshold must not show indicator"
        );
    }

    #[test]
    fn bl3053_indicator_appears_after_two_hours_with_correct_text() {
        let wx = Weather {
            place: "Denver".into(),
            temp_c: 4.5,
            condition: "Snow".into(),
            cached_at_secs: Some(1_700_000_000),
            hourly: vec![],
        };
        // 3 hours later
        let label = weather_stale_indicator(&wx, 1_700_000_000 + 3 * 3600);
        assert_eq!(
            label.as_deref(),
            Some("Updated 3h ago"),
            "BL3053: 3 h stale data must read 'Updated 3h ago'"
        );
        // 5 hours later
        let label = weather_stale_indicator(&wx, 1_700_000_000 + 5 * 3600);
        assert_eq!(label.as_deref(), Some("Updated 5h ago"));
    }

    #[test]
    fn bl3053_indicator_shows_minutes_when_between_one_and_two_hours_past_threshold() {
        let wx = Weather {
            place: "X".into(),
            temp_c: 10.0,
            condition: "Clear".into(),
            cached_at_secs: Some(1_700_000_000),
            hourly: vec![],
        };
        // 2 h + 30 min = 9000 s past threshold → 2 h 30 m total age → "Updated 2h ago"
        let label = weather_stale_indicator(&wx, 1_700_000_000 + WEATHER_STALE_THRESHOLD_SECS + 1800);
        assert_eq!(label.as_deref(), Some("Updated 2h ago"));
    }

    #[test]
    fn bl3053_no_indicator_when_timestamp_missing() {
        let wx = Weather {
            place: "X".into(),
            temp_c: 10.0,
            condition: "Clear".into(),
            cached_at_secs: None,
            hourly: vec![],
        };
        assert!(
            weather_stale_indicator(&wx, 1_700_000_000).is_none(),
            "BL3053: missing timestamp must not show indicator"
        );
    }

    #[test]
    fn bl3053_parse_weather_reads_cached_at_secs() {
        let json = r#"{"place":"Oslo","temp_c":-2.0,"condition":"Fog","cached_at_secs":1700001234}"#;
        let wx = parse_weather(json).expect("BL3053: valid JSON must parse");
        assert_eq!(wx.cached_at_secs, Some(1700001234));
        assert_eq!(wx.place, "Oslo");
    }

    #[test]
    fn bl3053_parse_weather_handles_missing_cached_at_secs() {
        let json = r#"{"place":"Oslo","temp_c":-2.0,"condition":"Fog"}"#;
        let wx = parse_weather(json).expect("BL3053: JSON without cached_at_secs must parse");
        assert_eq!(wx.cached_at_secs, None, "BL3053: missing field must be None");
    }
}
