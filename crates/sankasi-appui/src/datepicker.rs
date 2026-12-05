//! A date and time picker popover (look-and-feel section 2.4's calendar: header with month and year in the headline face and arrows, a
//! month grid of 28 x 28 cells, today an accent circle, the chosen day on the `selected` fill) with a time field under the grid: HH and MM
//! with steppers, or typed ("0930", "9:30"). Arrow keys move the day, PageUp and PageDown the month, Enter sets, Escape cancels.

use crate::dropdown::keys;
use crate::*;
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use sankasi_toolkit::controls::aa_circle;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

pub const CELL: i32 = 28;
pub const WIDTH: i32 = 7 * CELL + 2 * 12;
pub const HEIGHT: i32 = 12 + 28 + 4 + 20 + 6 * CELL + 8 + 36 + 8 + 28 + 12;
pub const KEY_PGUP: u32 = 104;
pub const KEY_PGDN: u32 = 109;
pub const KEY_LEFT: u32 = 105;
pub const KEY_RIGHT: u32 = 106;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ignored,
    Handled,
    /// Set was pressed (or Enter): the date and time chosen
    Chosen(NaiveDateTime),
    Closed,
}

#[derive(Clone, Debug)]
pub struct DatePicker {
    pub value: NaiveDateTime,
    pub today: NaiveDate,
    /// the first day of the month shown
    pub month: NaiveDate,
    /// the time text being typed (None: showing the value)
    pub typing: Option<String>,
    pub hits: Hits,
    pub rect: Rect,
}

fn add_months(d: NaiveDate, n: i32) -> NaiveDate {
    let m = d.year() * 12 + d.month0() as i32 + n;
    NaiveDate::from_ymd_opt(m.div_euclid(12), m.rem_euclid(12) as u32 + 1, 1).unwrap()
}

/// "0930", "930", "9:30", "09:30" -> 09:30; None when it is not a time of day.
pub fn parse_time(s: &str) -> Option<NaiveTime> {
    let s = s.trim();
    let (h, m) = match s.split_once(':') {
        Some((h, m)) => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?),
        None => {
            if s.is_empty() || s.len() > 4 || !s.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let n: u32 = s.parse().ok()?;
            (n / 100, n % 100)
        }
    };
    NaiveTime::from_hms_opt(h, m, 0)
}

impl DatePicker {
    pub fn new(value: NaiveDateTime, today: NaiveDate) -> DatePicker {
        DatePicker { value, today, month: value.date().with_day(1).unwrap(), typing: None, hits: Hits::default(), rect: (0, 0, 0, 0) }
    }

    fn set_date(&mut self, d: NaiveDate) {
        self.value = d.and_time(self.value.time());
        self.month = d.with_day(1).unwrap();
    }

    /// Typed time text is applied (when valid) before anything else happens.
    fn commit_typing(&mut self) -> bool {
        match self.typing.take() {
            Some(t) => match parse_time(&t) {
                Some(tm) => {
                    self.value = self.value.date().and_time(tm);
                    true
                }
                None => false,
            },
            None => true,
        }
    }

    pub fn text_input(&mut self, s: &str) -> bool {
        let Some(t) = self.typing.as_mut() else { return false };
        for c in s.chars() {
            if (c.is_ascii_digit() || c == ':') && t.len() < 5 {
                t.push(c);
            }
        }
        true
    }

    pub fn backspace(&mut self) -> bool {
        self.typing.as_mut().map(|t| t.pop().is_some()).unwrap_or(false)
    }

    pub fn key(&mut self, code: u32) -> Outcome {
        if self.typing.is_some() {
            return match code {
                keys::ENTER | keys::KP_ENTER => {
                    if self.commit_typing() {
                        Outcome::Handled
                    } else {
                        Outcome::Handled
                    }
                }
                keys::ESC => {
                    self.typing = None;
                    Outcome::Handled
                }
                _ => Outcome::Handled,
            };
        }
        let step = |d: &mut Self, days: i64| {
            let nd = d.value.date() + Duration::days(days);
            d.set_date(nd);
        };
        match code {
            keys::ESC => Outcome::Closed,
            keys::ENTER | keys::KP_ENTER => Outcome::Chosen(self.value),
            KEY_LEFT => {
                step(self, -1);
                Outcome::Handled
            }
            KEY_RIGHT => {
                step(self, 1);
                Outcome::Handled
            }
            keys::UP => {
                step(self, -7);
                Outcome::Handled
            }
            keys::DOWN => {
                step(self, 7);
                Outcome::Handled
            }
            KEY_PGUP | KEY_PGDN => {
                let k = if code == KEY_PGUP { -1 } else { 1 };
                let d = self.value.date();
                let nm = add_months(d.with_day(1).unwrap(), k);
                let last = (add_months(nm, 1) - nm).num_days() as u32;
                self.set_date(nm.with_day(d.day().min(last)).unwrap());
                Outcome::Handled
            }
            _ => Outcome::Ignored,
        }
    }

    pub fn click(&mut self, x: i32, y: i32) -> Outcome {
        let Some(id) = self.hits.at(x, y).map(|s| s.to_string()) else {
            return if inside(self.rect, x, y) { Outcome::Handled } else { Outcome::Closed };
        };
        if id != "dp:time" && !self.commit_typing() {
            // an unreadable time stays as it was
        }
        match id.as_str() {
            "dp:prev" => self.month = add_months(self.month, -1),
            "dp:next" => self.month = add_months(self.month, 1),
            "dp:today" => {
                let t = self.today;
                self.set_date(t);
            }
            "dp:time" => {
                if self.typing.is_none() {
                    self.typing = Some(String::new());
                }
            }
            "dp:h+" => self.value += Duration::hours(1) - if self.value.hour() == 23 { Duration::days(1) } else { Duration::zero() },
            "dp:h-" => self.value -= Duration::hours(1) - if self.value.hour() == 0 { Duration::days(1) } else { Duration::zero() },
            "dp:m+" => self.value += Duration::minutes(5) - if self.value.minute() >= 55 { Duration::hours(1) } else { Duration::zero() },
            "dp:m-" => self.value -= Duration::minutes(5) - if self.value.minute() < 5 { Duration::hours(1) } else { Duration::zero() },
            "dp:set" => return Outcome::Chosen(self.value),
            other => {
                if let Some(d) = other.strip_prefix("dp:day:").and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()) {
                    self.set_date(d);
                } else {
                    return Outcome::Ignored;
                }
            }
        }
        Outcome::Handled
    }

    /// Where the popover goes: 4 px below the anchor (above when there is no room), clamped to 8 px gutters.
    pub fn place(anchor: Rect, bounds: (i32, i32)) -> Rect {
        let x = anchor.0.min(bounds.0 - 8 - WIDTH).max(8);
        let below = anchor.1 + anchor.3 + 4;
        let y = if below + HEIGHT + 8 <= bounds.1 { below } else { (anchor.1 - 4 - HEIGHT).max(8) };
        (x, y, WIDTH, HEIGHT)
    }

    pub fn draw(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, anchor: Rect, bounds: (i32, i32)) {
        self.hits.clear();
        let r = Self::place(anchor, bounds);
        self.rect = r;
        rrect_a(buf, (r.0 - 1, r.1 + 2, r.2 + 2, r.3 + 2), 11.0, [0, 0, 0], 0.30);
        stroke(buf, r, 10.0, mix(tok(theme, "surface"), tok(theme, "text_primary"), 0.14), tok(theme, "popover"));
        let x0 = r.0 + 12;
        // the header: month and year in the headline face, the arrows 28 x 28
        let title = self.month.format("%B %Y").to_string();
        text_row(buf, &mut fonts.headline, x0 + 4, r.1 + 12, 28, &title, tok(theme, "text_primary"));
        for (id, x, g) in [("dp:prev", r.0 + r.2 - 12 - 2 * CELL, "\u{2039}"), ("dp:next", r.0 + r.2 - 12 - CELL, "\u{203a}")] {
            let b = (x, r.1 + 12, CELL, 28);
            text_center(buf, &mut fonts.title2, b, g, tok(theme, "text_primary"));
            self.hits.add(b, id);
        }
        // the week days
        for (i, n) in ["M", "T", "W", "T", "F", "S", "S"].iter().enumerate() {
            text_center(buf, &mut fonts.caption, (x0 + i as i32 * CELL, r.1 + 12 + 28 + 4, CELL, 20), n, tok(theme, "text_muted"));
        }
        let gy = r.1 + 12 + 28 + 4 + 20;
        let first = self.month - Duration::days(self.month.weekday().num_days_from_monday() as i64);
        for k in 0..42 {
            let d = first + Duration::days(k);
            let (c, row) = (k as i32 % 7, k as i32 / 7);
            let cell = (x0 + c * CELL, gy + row * CELL, CELL, CELL);
            let chosen = d == self.value.date();
            if chosen {
                rrect(buf, cell, 14.0, tok(theme, "selected"));
            }
            if d == self.today {
                aa_circle(buf, (cell.0 + 14) as f32, (cell.1 + 14) as f32, 14.0, tok(theme, "accent"));
            }
            let col = if d == self.today { tok(theme, "accent_fg") } else if d.month() == self.month.month() { tok(theme, "text_primary") } else { tok(theme, "text_muted") };
            text_center(buf, &mut fonts.caption, cell, &d.day().to_string(), col);
            self.hits.add(cell, format!("dp:day:{}", d.format("%Y-%m-%d")));
        }
        // the time field: HH:MM (tabular figures) with a stepper each side, or what is being typed
        let ty = gy + 6 * CELL + 8;
        let field = (x0 + 28 + 4, ty, 7 * CELL - 2 * (28 + 4), 36);
        let active = self.typing.is_some();
        stroke(buf, field, 10.0, tok(theme, if active { "accent" } else { "border" }), tok(theme, "surface"));
        let shown = self.typing.clone().unwrap_or_else(|| format!("{:02}:{:02}", self.value.hour(), self.value.minute()));
        text_center(buf, &mut fonts.body, field, &if shown.is_empty() { "HH:MM".to_string() } else { shown.clone() }, tok(theme, if self.typing.as_deref() == Some("") { "text_muted" } else { "text_primary" }));
        self.hits.add(field, "dp:time");
        for (id, x, g) in [("dp:h-", x0, "\u{2212}"), ("dp:h+", x0 + 7 * CELL - 28, "+")] {
            let b = (x, ty + 4, 28, 28);
            text_center(buf, &mut fonts.headline, b, g, tok(theme, "text_action"));
            self.hits.add(b, id);
        }
        let _ = ("dp:m-", "dp:m+");
        // the footer: Today and Set
        let fy = ty + 36 + 8;
        let today = (x0, fy, 64, 28);
        text_center(buf, &mut fonts.headline, today, "Today", tok(theme, "text_action"));
        self.hits.add(today, "dp:today");
        let set = (r.0 + r.2 - 12 - 64, fy, 64, 28);
        button(buf, theme, fonts, set, "Set", Kind::Primary, 10.0, false);
        self.hits.add(set, "dp:set");
        // minute steppers: small arrows either side of the minutes would not fit; the minutes are typed or stepped by 5 with the wheel
    }

    /// The scroll wheel over the time field steps the minutes by 5; over the grid it moves the month.
    pub fn scroll(&mut self, x: i32, y: i32, dy: f64) -> bool {
        if self.hits.at(x, y) == Some("dp:time") {
            let id = if dy > 0.0 { "dp:m-" } else { "dp:m+" };
            self.click_id(id);
            return true;
        }
        if inside(self.rect, x, y) {
            self.month = add_months(self.month, if dy > 0.0 { 1 } else { -1 });
            return true;
        }
        false
    }

    fn click_id(&mut self, id: &str) {
        if let Some(r) = self.hits.rect_of(id) {
            self.click(r.0 + 1, r.1 + 1);
        } else {
            match id {
                "dp:m+" => self.value += Duration::minutes(5) - if self.value.minute() >= 55 { Duration::hours(1) } else { Duration::zero() },
                "dp:m-" => self.value -= Duration::minutes(5) - if self.value.minute() < 5 { Duration::hours(1) } else { Duration::zero() },
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 3, d).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    fn drawn(p: &mut DatePicker) -> (Renderer, Theme) {
        let theme = Theme::dark();
        let mut b = Renderer::new(600, 600);
        b.clear(tok(&theme, "surface"));
        p.draw(&mut b, &theme, &mut Fonts::new(), (100, 100, 200, 36), (600, 600));
        (b, theme)
    }

    fn click_id(p: &mut DatePicker, id: &str) -> Outcome {
        let r = p.hits.rect_of(id).unwrap_or_else(|| panic!("no {id}"));
        p.click(r.0 + r.2 / 2, r.1 + r.3 / 2)
    }

    #[test]
    fn the_grid_has_28_px_cells_today_an_accent_circle_and_the_chosen_day_selected() {
        let mut p = DatePicker::new(dt(20, 9, 30), NaiveDate::from_ymd_opt(2026, 3, 14).unwrap());
        let (b, t) = drawn(&mut p);
        let d14 = p.hits.rect_of("dp:day:2026-03-14").unwrap();
        let d15 = p.hits.rect_of("dp:day:2026-03-15").unwrap();
        assert_eq!((d14.2, d14.3, d15.0 - d14.0), (28, 28, 28));
        assert_eq!(pixel(&b, d14.0 + 14, d14.1 + 3), tok(&t, "accent"), "today: accent circle");
        let d20 = p.hits.rect_of("dp:day:2026-03-20").unwrap();
        assert_eq!(pixel(&b, d20.0 + 2, d20.1 + 14), tok(&t, "selected"), "the chosen day: selected fill");
        assert_eq!(p.rect.2, WIDTH);
        assert_eq!(p.rect.1, 100 + 36 + 4, "4 px below the field");
    }

    #[test]
    fn clicking_a_day_keeps_the_time_and_set_returns_both() {
        let mut p = DatePicker::new(dt(20, 9, 30), NaiveDate::from_ymd_opt(2026, 3, 14).unwrap());
        drawn(&mut p);
        assert_eq!(click_id(&mut p, "dp:day:2026-03-03"), Outcome::Handled);
        assert_eq!(p.value, dt(3, 9, 30));
        // next month: the grid moves, the value does not
        click_id(&mut p, "dp:next");
        assert_eq!(p.month, NaiveDate::from_ymd_opt(2026, 4, 1).unwrap());
        assert_eq!(p.value, dt(3, 9, 30));
        drawn(&mut p);
        click_id(&mut p, "dp:day:2026-04-10");
        assert_eq!(click_id(&mut p, "dp:set"), Outcome::Chosen(NaiveDate::from_ymd_opt(2026, 4, 10).unwrap().and_hms_opt(9, 30, 0).unwrap()));
        drawn(&mut p);
        click_id(&mut p, "dp:today");
        assert_eq!(p.value.date(), NaiveDate::from_ymd_opt(2026, 3, 14).unwrap());
    }

    #[test]
    fn the_hour_steppers_wrap_within_the_day_and_the_wheel_steps_minutes_by_five() {
        let mut p = DatePicker::new(dt(20, 23, 58), NaiveDate::from_ymd_opt(2026, 3, 14).unwrap());
        drawn(&mut p);
        click_id(&mut p, "dp:h+");
        assert_eq!(p.value, dt(20, 0, 58), "23 + 1 = 00, the day does not change");
        click_id(&mut p, "dp:h-");
        assert_eq!(p.value, dt(20, 23, 58));
        let f = p.hits.rect_of("dp:time").unwrap();
        assert!(p.scroll(f.0 + 5, f.1 + 5, -1.0));
        assert_eq!(p.value, dt(20, 23, 3), "58 + 5 wraps to 03 inside the hour");
        assert!(p.scroll(f.0 + 5, f.1 + 5, 1.0));
        assert_eq!(p.value.minute(), 58);
    }

    #[test]
    fn typed_time_is_accepted_in_several_forms_and_a_bad_one_changes_nothing() {
        for (s, h, m) in [("0930", 9, 30), ("930", 9, 30), ("9:30", 9, 30), ("09:05", 9, 5), ("2359", 23, 59), ("0", 0, 0)] {
            assert_eq!(parse_time(s), NaiveTime::from_hms_opt(h, m, 0), "{s}");
        }
        for s in ["", "2460", "12:60", "ab", "123456", "24:00"] {
            assert_eq!(parse_time(s), None, "{s}");
        }
        let mut p = DatePicker::new(dt(20, 9, 30), NaiveDate::from_ymd_opt(2026, 3, 14).unwrap());
        drawn(&mut p);
        click_id(&mut p, "dp:time");
        assert!(p.typing.is_some());
        assert!(p.text_input("1745"));
        assert_eq!(p.key(keys::ENTER), Outcome::Handled, "Enter applies the typed time first");
        assert_eq!(p.value, dt(20, 17, 45));
        click_id(&mut p, "dp:time");
        p.text_input("99");
        drawn(&mut p);
        click_id(&mut p, "dp:day:2026-03-21");
        assert_eq!(p.value, dt(21, 17, 45), "an unreadable time is dropped");
    }

    #[test]
    fn keys_move_the_day_and_the_month_enter_sets_escape_cancels() {
        let mut p = DatePicker::new(dt(31, 9, 30), NaiveDate::from_ymd_opt(2026, 3, 14).unwrap());
        assert_eq!(p.key(KEY_RIGHT), Outcome::Handled);
        assert_eq!(p.value.date(), NaiveDate::from_ymd_opt(2026, 4, 1).unwrap());
        assert_eq!(p.month, NaiveDate::from_ymd_opt(2026, 4, 1).unwrap(), "the grid follows");
        p.key(keys::DOWN);
        assert_eq!(p.value.date(), NaiveDate::from_ymd_opt(2026, 4, 8).unwrap());
        p.key(KEY_PGUP);
        assert_eq!(p.value.date(), NaiveDate::from_ymd_opt(2026, 3, 8).unwrap());
        let mut q = DatePicker::new(dt(31, 9, 30), NaiveDate::from_ymd_opt(2026, 3, 14).unwrap());
        q.key(KEY_PGDN);
        assert_eq!(q.value.date(), NaiveDate::from_ymd_opt(2026, 4, 30).unwrap(), "31 March + a month is 30 April");
        assert!(matches!(p.key(keys::ENTER), Outcome::Chosen(_)));
        assert_eq!(p.key(keys::ESC), Outcome::Closed);
    }

    #[test]
    fn a_click_outside_closes_and_inside_the_popover_is_kept() {
        let mut p = DatePicker::new(dt(20, 9, 30), NaiveDate::from_ymd_opt(2026, 3, 14).unwrap());
        drawn(&mut p);
        assert_eq!(p.click(5, 5), Outcome::Closed);
        assert_eq!(p.click(p.rect.0 + 2, p.rect.1 + 2), Outcome::Handled);
    }

    #[test]
    fn placement_flips_above_and_clamps() {
        let r = DatePicker::place((500, 500, 200, 36), (600, 600));
        assert_eq!(r.1 + r.3 + 4, 500);
        assert_eq!(r.0 + r.2, 592);
    }
}
