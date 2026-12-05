//! Quick answers for the launcher's search, all offline: a calculator ("12*7", "(3+4)^2/7", "5 km + 300 m"), unit and currency
//! conversions ("5 km in mi", "70 f to c", "100 USD EUR") and the time in a city ("time in tokyo", "paris time"). The answer is the top
//! row of the results, `expression = value`; Enter or a click copies the value. Pure functions so they are tested without a display.
//!
//! BL3118 calculator (arithmetic, trigonometry, unit-aware sums), BL3119 conversions (length, mass, temperature, volume, speed, data,
//! time and currency; four significant digits; currency rates are the ECB's reference rates kept in a file and refreshed weekly).

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// What the row shows: `expression = value` ("12*7 = 84", "1 mi = 1.609 km"), or "Tokyo  21:34  Fri".
    pub display: String,
    /// What Enter copies ("84", "1.609 km", "21:34").
    pub copy: String,
    /// The line under it: which provider answered ("Calculator", "Unit conversion", "Currency, rates from 27 Nov").
    pub note: String,
    /// A conversion fades in over the fast token (140 ms); a calculation is instant.
    pub fades: bool,
}

/// The answer to `query` when it is a calculation, a conversion or a city-time question; `now_utc` is Unix seconds.
pub fn answer(query: &str, now_utc: i64) -> Option<Answer> {
    let rates = rates_snapshot();
    answer_with(query, now_utc, rates.as_ref())
}

/// `answer` with the currency rates given (tests pass a fixture).
pub fn answer_with(query: &str, now_utc: i64, rates: Option<&Rates>) -> Option<Answer> {
    let q = query.trim();
    if q.is_empty() {
        return None;
    }
    convert(q, now_utc, rates).or_else(|| city_time(q, now_utc)).or_else(|| unit_calc(q)).or_else(|| calculate(q))
}

/// The row's text cut into runs: (text, is a number). Numbers are drawn in the mono role, operators, names and units in the body role.
pub fn spans(display: &str) -> Vec<(String, bool)> {
    let chars: Vec<char> = display.chars().collect();
    let mut out: Vec<(String, bool)> = vec![];
    let mut i = 0;
    while i < chars.len() {
        let num = chars[i].is_ascii_digit() || (chars[i] == '.' && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()));
        let mut j = i + 1;
        if num {
            while j < chars.len() && (chars[j].is_ascii_digit() || (matches!(chars[j], '.' | ',') && chars.get(j + 1).is_some_and(|c| c.is_ascii_digit()))) {
                j += 1;
            }
        } else {
            while j < chars.len() && !(chars[j].is_ascii_digit() || (chars[j] == '.' && chars.get(j + 1).is_some_and(|c| c.is_ascii_digit()))) {
                j += 1;
            }
        }
        out.push((chars[i..j].iter().collect(), num));
        i = j;
    }
    out
}

/// How visible a fading answer is: 0..1 over 140 ms (ease-out) from when `display` first showed; calculations (`fades` false) are 1 at once.
pub fn fade_alpha(display: &str, fades: bool) -> f32 {
    if !fades {
        return 1.0;
    }
    let mut g = last_fade().lock().unwrap();
    if g.0 != display {
        *g = (display.to_string(), Instant::now());
    }
    let t = g.1.elapsed().as_secs_f32() * 1000.0 / 140.0;
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Whether the last fading answer is still fading (the launcher redraws until it is done).
pub fn fade_active() -> bool {
    let g = last_fade().lock().unwrap();
    !g.0.is_empty() && g.1.elapsed().as_millis() < 170
}

fn last_fade() -> &'static Mutex<(String, Instant)> {
    static LAST: OnceLock<Mutex<(String, Instant)>> = OnceLock::new();
    LAST.get_or_init(|| Mutex::new((String::new(), Instant::now() - std::time::Duration::from_secs(60))))
}

// ---- calculator -------------------------------------------------------------------------------------------------------

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i] == b' ' {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.s.get(self.i).copied()
    }
    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        loop {
            match self.peek() {
                Some(b'+') => {
                    self.i += 1;
                    v += self.term()?;
                }
                Some(b'-') => {
                    self.i += 1;
                    v -= self.term()?;
                }
                _ => return Some(v),
            }
        }
    }
    fn term(&mut self) -> Option<f64> {
        let mut v = self.power()?;
        loop {
            match self.peek() {
                Some(b'*') => {
                    self.i += 1;
                    v *= self.power()?;
                }
                Some(b'/') => {
                    self.i += 1;
                    let d = self.power()?;
                    if d == 0.0 {
                        return None;
                    }
                    v /= d;
                }
                Some(b'%') => {
                    self.i += 1;
                    let d = self.power()?;
                    if d == 0.0 {
                        return None;
                    }
                    v %= d;
                }
                _ => return Some(v),
            }
        }
    }
    fn power(&mut self) -> Option<f64> {
        let base = self.unary()?;
        if self.peek() == Some(b'^') {
            self.i += 1;
            let e = self.power()?; // right associative
            return Some(base.powf(e));
        }
        Some(base)
    }
    fn unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(b'-') => {
                self.i += 1;
                Some(-self.unary()?)
            }
            Some(b'+') => {
                self.i += 1;
                self.unary()
            }
            _ => self.atom(),
        }
    }
    fn atom(&mut self) -> Option<f64> {
        match self.peek()? {
            b'(' => {
                self.i += 1;
                let v = self.expr()?;
                if self.peek() != Some(b')') {
                    return None;
                }
                self.i += 1;
                Some(v)
            }
            c if c.is_ascii_digit() || c == b'.' => {
                let start = self.i;
                while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || self.s[self.i] == b'.') {
                    self.i += 1;
                }
                std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok()
            }
            c if c.is_ascii_alphabetic() => {
                let start = self.i;
                while self.i < self.s.len() && self.s[self.i].is_ascii_alphabetic() {
                    self.i += 1;
                }
                let name = std::str::from_utf8(&self.s[start..self.i]).ok()?.to_string();
                match name.as_str() {
                    "pi" => Some(std::f64::consts::PI),
                    "e" => Some(std::f64::consts::E),
                    "sqrt" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "exp" | "floor" | "ceil" | "round" | "ln" | "log" | "abs" => {
                        if self.peek() != Some(b'(') {
                            return None;
                        }
                        self.i += 1;
                        let v = self.expr()?;
                        if self.peek() != Some(b')') {
                            return None;
                        }
                        self.i += 1;
                        Some(match name.as_str() {
                            "sqrt" => v.sqrt(),
                            "sin" => v.sin(),
                            "cos" => v.cos(),
                            "tan" => v.tan(),
                            "asin" => v.asin(),
                            "acos" => v.acos(),
                            "atan" => v.atan(),
                            "exp" => v.exp(),
                            "floor" => v.floor(),
                            "ceil" => v.ceil(),
                            "round" => v.round(),
                            "ln" => v.ln(),
                            "log" => v.log10(),
                            _ => v.abs(),
                        })
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// A number the way a person writes it: up to 10 significant digits, no trailing zeros, plain digits (no exponent) in the
/// range a calculator is used for.
pub fn format_number(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    if v.abs() >= 1e15 || v.abs() < 1e-9 {
        return format!("{:e}", v);
    }
    let digits_before = if v.abs() >= 1.0 { v.abs().log10().floor() as i32 + 1 } else { 1 };
    let decimals = (10 - digits_before).clamp(0, 10) as usize;
    let s = format!("{:.*}", decimals, v);
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if s == "-0" { "0".into() } else { s }
}

fn calculate(q: &str) -> Option<Answer> {
    let norm: String = q.replace(['\u{d7}', 'x', 'X'], "*").replace('\u{f7}', "/").replace(',', "");
    // only a calculation: it needs an operator, a function or a constant, not just a number
    let has_op = norm.bytes().any(|c| matches!(c, b'+' | b'-' | b'*' | b'/' | b'^' | b'%' | b'('));
    let has_name = norm.bytes().any(|c| c.is_ascii_alphabetic());
    // a bare constant or word ("e", "pi", "sqrt") is a search, not a calculation: an operator or a call is required
    if !has_op || !norm.bytes().any(|c| c.is_ascii_digit() || c.is_ascii_alphabetic()) {
        return None;
    }
    // a leading minus or plus alone ("-5") is not worth an answer row
    if norm.trim().len() > 1 && !norm.trim()[1..].bytes().any(|c| matches!(c, b'+' | b'-' | b'*' | b'/' | b'^' | b'%' | b'(')) && !has_name {
        return None;
    }
    let mut p = Parser { s: norm.as_bytes(), i: 0 };
    let v = p.expr()?;
    p.ws();
    if p.i != p.s.len() || !v.is_finite() {
        return None;
    }
    let shown = format_number(v);
    Some(Answer { display: format!("{} = {shown}", q.trim()), copy: shown, note: "Calculator".into(), fades: false })
}

/// `n` significant digits, no exponent, no trailing zeros (1.609344 is "1.609", 77 is "77", 12345.6 is "12350").
pub fn sig_digits(v: f64, n: i32) -> String {
    if v == 0.0 || !v.is_finite() {
        return "0".into();
    }
    let mag = v.abs().log10().floor() as i32;
    let r = if mag >= n {
        let step = 10f64.powi(mag - n + 1);
        (v / step).round() * step
    } else {
        let f = 10f64.powi(n - 1 - mag);
        (v * f).round() / f
    };
    let decimals = (n - 1 - mag).max(0) as usize;
    let s = format!("{:.*}", decimals, r);
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if s == "-0" { "0".into() } else { s }
}

// ---- units ------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Dim {
    Length,
    Mass,
    Volume,
    Speed,
    Data,
    Time,
    Temp,
}

/// (names, dimension, factor to the dimension's base unit): m, kg, L, m/s, byte, s.
const UNITS: &[(&[&str], Dim, f64)] = &[
    (&["m", "meter", "meters", "metre", "metres"], Dim::Length, 1.0),
    (&["km", "kilometer", "kilometers", "kilometre", "kilometres"], Dim::Length, 1000.0),
    (&["cm", "centimeter", "centimeters"], Dim::Length, 0.01),
    (&["mm", "millimeter", "millimeters"], Dim::Length, 0.001),
    (&["mi", "mile", "miles"], Dim::Length, 1609.344),
    (&["ft", "foot", "feet"], Dim::Length, 0.3048),
    (&["in", "inch", "inches"], Dim::Length, 0.0254),
    (&["yd", "yard", "yards"], Dim::Length, 0.9144),
    (&["kg", "kilogram", "kilograms"], Dim::Mass, 1.0),
    (&["g", "gram", "grams"], Dim::Mass, 0.001),
    (&["mg", "milligram", "milligrams"], Dim::Mass, 0.000001),
    (&["lb", "lbs", "pound", "pounds"], Dim::Mass, 0.45359237),
    (&["oz", "ounce", "ounces"], Dim::Mass, 0.028349523125),
    (&["l", "liter", "liters", "litre", "litres"], Dim::Volume, 1.0),
    (&["ml", "milliliter", "milliliters"], Dim::Volume, 0.001),
    (&["gal", "gallon", "gallons"], Dim::Volume, 3.785411784),
    (&["cup", "cups"], Dim::Volume, 0.2365882365),
    (&["m/s"], Dim::Speed, 1.0),
    (&["km/h", "kmh", "kph"], Dim::Speed, 1.0 / 3.6),
    (&["mph"], Dim::Speed, 0.44704),
    (&["knot", "knots", "kn"], Dim::Speed, 0.514444),
    (&["b", "byte", "bytes"], Dim::Data, 1.0),
    (&["kb"], Dim::Data, 1000.0),
    (&["mb"], Dim::Data, 1e6),
    (&["gb"], Dim::Data, 1e9),
    (&["tb"], Dim::Data, 1e12),
    (&["kib"], Dim::Data, 1024.0),
    (&["mib"], Dim::Data, 1048576.0),
    (&["gib"], Dim::Data, 1073741824.0),
    (&["s", "sec", "second", "seconds"], Dim::Time, 1.0),
    (&["min", "minute", "minutes"], Dim::Time, 60.0),
    (&["h", "hr", "hour", "hours"], Dim::Time, 3600.0),
    (&["d", "day", "days"], Dim::Time, 86400.0),
    (&["c", "celsius"], Dim::Temp, 1.0),
    (&["f", "fahrenheit"], Dim::Temp, 1.0),
    (&["k", "kelvin"], Dim::Temp, 1.0),
];

fn unit(name: &str) -> Option<(Dim, f64, &'static str)> {
    let n = name.trim().to_lowercase();
    UNITS.iter().find(|(names, _, _)| names.contains(&n.as_str())).map(|(names, d, f)| (*d, *f, names[0]))
}

fn to_celsius(v: f64, u: &str) -> f64 {
    match u {
        "f" => (v - 32.0) * 5.0 / 9.0,
        "k" => v - 273.15,
        _ => v,
    }
}

fn from_celsius(c: f64, u: &str) -> f64 {
    match u {
        "f" => c * 9.0 / 5.0 + 32.0,
        "k" => c + 273.15,
        _ => c,
    }
}

/// The unit as the row writes it: the temperature scales with their degree sign, the rest as typed.
fn unit_label(typed: &str, canonical: &str) -> String {
    match canonical {
        "c" => "\u{b0}C".into(),
        "f" => "\u{b0}F".into(),
        "k" => "K".into(),
        _ => typed.trim().to_string(),
    }
}

fn parse_number(s: &str) -> Option<f64> {
    let t = s.trim().replace(',', "");
    (!t.is_empty() && t.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'+'))).then(|| t.parse().ok()).flatten()
}

fn convert(q: &str, now_utc: i64, rates: Option<&Rates>) -> Option<Answer> {
    let lower = q.to_lowercase();
    // "100 USD EUR": a number and two currency codes
    let words: Vec<&str> = lower.split_whitespace().collect();
    if words.len() == 3 && words[1].len() == 3 && words[2].len() == 3 && words[1].bytes().all(|c| c.is_ascii_alphabetic()) && words[2].bytes().all(|c| c.is_ascii_alphabetic()) {
        if let Some(v) = parse_number(words[0]) {
            if let Some(a) = currency_answer(v, words[1], words[2], now_utc, rates) {
                return Some(a);
            }
        }
    }
    let (lhs, to) = [" in ", " to ", " as ", " -> "].iter().find_map(|sep| lower.split_once(sep))?;
    let lhs = lhs.trim();
    // the number is the leading run of digits, sign, point and exponent; the rest is the unit
    let split = lhs.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | ',')))?;
    let (num, from) = lhs.split_at(split);
    let value: f64 = num.replace(',', "").parse().ok()?;
    let (Some((fd, ff, fname)), Some((td, tf, tname))) = (unit(from), unit(to)) else {
        return currency_answer(value, from.trim(), to.trim(), now_utc, rates);
    };
    if fd != td {
        return None;
    }
    let out = if fd == Dim::Temp { from_celsius(to_celsius(value, fname), tname) } else { value * ff / tf };
    let shown = format!("{} {}", sig_digits(out, 4), unit_label(to, tname));
    Some(Answer { display: format!("{} {} = {shown}", format_number(value), unit_label(from, fname)), copy: shown, note: "Unit conversion".into(), fades: true })
}

// ---- unit-aware sums: "5 km + 300 m" --------------------------------------------------------------------------------------

/// A sum or difference of quantities of one dimension ("5 km + 300 m", "2 h - 15 min"), in the first one's unit.
fn unit_calc(q: &str) -> Option<Answer> {
    let lower = q.to_lowercase();
    let mut terms: Vec<(f64, String)> = vec![];
    let (mut sign, mut cur) = (1.0, String::new());
    let flush = |terms: &mut Vec<(f64, String)>, sign: f64, cur: &mut String| -> Option<()> {
        let t = cur.trim().to_string();
        cur.clear();
        if t.is_empty() {
            return None;
        }
        terms.push((sign, t));
        Some(())
    };
    for c in lower.chars() {
        if (c == '+' || c == '-') && !cur.trim().is_empty() {
            flush(&mut terms, sign, &mut cur)?;
            sign = if c == '+' { 1.0 } else { -1.0 };
        } else {
            cur.push(c);
        }
    }
    flush(&mut terms, sign, &mut cur)?;
    if terms.len() < 2 {
        return None;
    }
    let mut dim = None;
    let mut sum = 0.0;
    let mut first: Option<(f64, String, &'static str)> = None;
    let mut shown: Vec<String> = vec![];
    for (i, (sg, t)) in terms.iter().enumerate() {
        let split = t.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',')))?;
        let (num, un) = t.split_at(split);
        let v = parse_number(num)?;
        let (d, f, name) = unit(un.trim())?;
        if d == Dim::Temp || dim.is_some_and(|x| x != d) {
            return None;
        }
        dim = Some(d);
        sum += sg * v * f;
        if first.is_none() {
            first = Some((f, un.trim().to_string(), name));
        }
        let op = if i == 0 { String::new() } else if *sg > 0.0 { " + ".into() } else { " - ".into() };
        shown.push(format!("{op}{} {}", format_number(v), un.trim()));
    }
    let (f0, label0, _) = first?;
    let out = format!("{} {}", format_number(sum / f0), label0);
    Some(Answer { display: format!("{} = {out}", shown.concat()), copy: out, note: "Calculator, units".into(), fades: false })
}

// ---- currency ------------------------------------------------------------------------------------------------------------

/// The reference rates (units of each currency per euro) and when they were fetched. The file lives in the user's data directory and is
/// refreshed from the European Central Bank's daily reference-rate feed at most once a week; with no file, currency questions get no answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Rates {
    /// The ECB's day for the rates, "2026-11-27".
    pub date: String,
    /// Unix seconds when they were fetched.
    pub fetched_secs: i64,
    pub per_eur: BTreeMap<String, f64>,
}

/// Rates older than this are out of date (the weekly refresh missed): still used, and said so.
pub const RATES_MAX_AGE_SECS: i64 = 7 * 86400;
pub const RATES_URL: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml";

impl Rates {
    /// The feed's XML: `<Cube time='2026-11-27'>` and `<Cube currency='USD' rate='1.0845'/>` per currency.
    pub fn parse_ecb(xml: &str, fetched_secs: i64) -> Option<Rates> {
        fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
            let i = tag.find(&format!("{name}='"))? + name.len() + 2;
            let j = tag[i..].find('\'')?;
            Some(&tag[i..i + j])
        }
        let mut date = None;
        let mut per_eur = BTreeMap::new();
        for tag in xml.split('<').filter(|t| t.starts_with("Cube")) {
            if let Some(d) = attr(tag, "time") {
                date = Some(d.to_string());
            }
            if let (Some(c), Some(r)) = (attr(tag, "currency"), attr(tag, "rate")) {
                if let Ok(r) = r.parse::<f64>() {
                    if r > 0.0 {
                        per_eur.insert(c.to_uppercase(), r);
                    }
                }
            }
        }
        if per_eur.is_empty() {
            return None;
        }
        Some(Rates { date: date?, fetched_secs, per_eur })
    }

    pub fn to_json(&self) -> String {
        serde_json::json!({"date": self.date, "fetched_secs": self.fetched_secs, "base": "EUR", "rates": self.per_eur}).to_string()
    }

    pub fn from_json(text: &str) -> Option<Rates> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        let per_eur: BTreeMap<String, f64> = v.get("rates")?.as_object()?.iter().filter_map(|(k, r)| Some((k.to_uppercase(), r.as_f64()?))).collect();
        if per_eur.is_empty() {
            return None;
        }
        Some(Rates { date: v.get("date")?.as_str()?.to_string(), fetched_secs: v.get("fetched_secs")?.as_i64()?, per_eur })
    }

    pub fn has(&self, code: &str) -> bool {
        let c = code.to_uppercase();
        c == "EUR" || self.per_eur.contains_key(&c)
    }

    fn rate(&self, code: &str) -> Option<f64> {
        let c = code.to_uppercase();
        if c == "EUR" { Some(1.0) } else { self.per_eur.get(&c).copied() }
    }

    pub fn convert(&self, amount: f64, from: &str, to: &str) -> Option<f64> {
        Some(amount / self.rate(from)? * self.rate(to)?)
    }

    pub fn age_secs(&self, now_utc: i64) -> i64 {
        now_utc - self.fetched_secs
    }

    pub fn is_fresh(&self, now_utc: i64) -> bool {
        self.age_secs(now_utc) < RATES_MAX_AGE_SECS
    }
}

/// "27 Nov" for an ISO day.
fn day_label(iso: &str) -> String {
    let p: Vec<&str> = iso.split('-').collect();
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    match (p.get(1).and_then(|m| m.parse::<usize>().ok()), p.get(2).and_then(|d| d.parse::<u32>().ok())) {
        (Some(m), Some(d)) if (1..=12).contains(&m) => format!("{d} {}", months[m - 1]),
        _ => iso.to_string(),
    }
}

fn currency_answer(amount: f64, from: &str, to: &str, now_utc: i64, rates: Option<&Rates>) -> Option<Answer> {
    let r = rates?;
    if from.len() != 3 || to.len() != 3 || !r.has(from) || !r.has(to) {
        return None;
    }
    let out = r.convert(amount, from, to)?;
    let shown = format!("{} {}", sig_digits(out, 4), to.to_uppercase());
    let stale = if r.is_fresh(now_utc) { "" } else { ", out of date" };
    Some(Answer {
        display: format!("{} {} = {shown}", format_number(amount), from.to_uppercase()),
        copy: shown,
        note: format!("Currency, rates from {}{stale}", day_label(&r.date)),
        fades: true,
    })
}

static RATES: OnceLock<Mutex<Option<Rates>>> = OnceLock::new();

fn rates_cell() -> &'static Mutex<Option<Rates>> {
    RATES.get_or_init(|| Mutex::new(None))
}

pub fn set_rates(r: Option<Rates>) {
    *rates_cell().lock().unwrap() = r;
}

pub fn rates_snapshot() -> Option<Rates> {
    rates_cell().lock().unwrap().clone()
}

/// `$XDG_DATA_HOME/sankasi/currency-rates.json`.
pub fn rates_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME").filter(|s| !s.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
    base.join("sankasi/currency-rates.json")
}

/// The rates in `path`, refreshed through `fetch` (the feed's XML) when missing or a week old; a failed fetch keeps the old file.
pub fn refresh_rates(now_utc: i64, path: &std::path::Path, fetch: &dyn Fn() -> Option<String>) -> Option<Rates> {
    let have = std::fs::read_to_string(path).ok().and_then(|t| Rates::from_json(&t));
    if have.as_ref().is_some_and(|r| r.is_fresh(now_utc)) {
        return have;
    }
    match fetch().and_then(|x| Rates::parse_ecb(&x, now_utc)) {
        Some(r) => {
            if let Some(d) = path.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, r.to_json()).is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
            Some(r)
        }
        None => have,
    }
}

fn curl_fetch() -> Option<String> {
    let o = std::process::Command::new("curl").args(["-sf", "--max-time", "10", RATES_URL]).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// At start: load the rates and, when a week old, fetch new ones in the background (the launcher never waits for the network).
pub fn init_rates_background() {
    let path = rates_path();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    if let Some(r) = std::fs::read_to_string(&path).ok().and_then(|t| Rates::from_json(&t)) {
        set_rates(Some(r));
    }
    std::thread::spawn(move || {
        if let Some(r) = refresh_rates(now, &path, &curl_fetch) {
            set_rates(Some(r));
        }
    });
}

// ---- time in a city ---------------------------------------------------------------------------------------------------

/// (lower-case city names, display name, IANA zone).
const CITIES: &[(&[&str], &str, &str)] = &[
    (&["new york", "nyc", "new york city"], "New York", "America/New_York"),
    (&["los angeles", "la", "san francisco", "seattle"], "Los Angeles", "America/Los_Angeles"),
    (&["chicago"], "Chicago", "America/Chicago"),
    (&["denver"], "Denver", "America/Denver"),
    (&["toronto"], "Toronto", "America/Toronto"),
    (&["vancouver"], "Vancouver", "America/Vancouver"),
    (&["mexico city"], "Mexico City", "America/Mexico_City"),
    (&["sao paulo", "são paulo"], "Sao Paulo", "America/Sao_Paulo"),
    (&["buenos aires"], "Buenos Aires", "America/Argentina/Buenos_Aires"),
    (&["london", "uk"], "London", "Europe/London"),
    (&["dublin"], "Dublin", "Europe/Dublin"),
    (&["paris"], "Paris", "Europe/Paris"),
    (&["berlin"], "Berlin", "Europe/Berlin"),
    (&["madrid"], "Madrid", "Europe/Madrid"),
    (&["rome"], "Rome", "Europe/Rome"),
    (&["amsterdam"], "Amsterdam", "Europe/Amsterdam"),
    (&["zurich"], "Zurich", "Europe/Zurich"),
    (&["stockholm"], "Stockholm", "Europe/Stockholm"),
    (&["moscow"], "Moscow", "Europe/Moscow"),
    (&["istanbul"], "Istanbul", "Europe/Istanbul"),
    (&["cairo"], "Cairo", "Africa/Cairo"),
    (&["lagos"], "Lagos", "Africa/Lagos"),
    (&["johannesburg"], "Johannesburg", "Africa/Johannesburg"),
    (&["nairobi"], "Nairobi", "Africa/Nairobi"),
    (&["dubai"], "Dubai", "Asia/Dubai"),
    (&["tehran"], "Tehran", "Asia/Tehran"),
    (&["karachi"], "Karachi", "Asia/Karachi"),
    (&["mumbai", "delhi", "bangalore", "chennai", "kolkata", "india", "hyderabad"], "India", "Asia/Kolkata"),
    (&["dhaka"], "Dhaka", "Asia/Dhaka"),
    (&["bangkok"], "Bangkok", "Asia/Bangkok"),
    (&["singapore"], "Singapore", "Asia/Singapore"),
    (&["hong kong"], "Hong Kong", "Asia/Hong_Kong"),
    (&["shanghai", "beijing", "china"], "Shanghai", "Asia/Shanghai"),
    (&["tokyo", "japan"], "Tokyo", "Asia/Tokyo"),
    (&["seoul"], "Seoul", "Asia/Seoul"),
    (&["sydney"], "Sydney", "Australia/Sydney"),
    (&["melbourne"], "Melbourne", "Australia/Melbourne"),
    (&["auckland"], "Auckland", "Pacific/Auckland"),
    (&["honolulu"], "Honolulu", "Pacific/Honolulu"),
    (&["utc", "gmt"], "UTC", "UTC"),
];

/// The city a "time in X" / "X time" / "what time is it in X" query names.
fn city_of(q: &str) -> Option<(&'static str, &'static str)> {
    let l = q.to_lowercase();
    let l = l.trim().trim_end_matches('?').trim();
    let name = l
        .strip_prefix("what time is it in ")
        .or_else(|| l.strip_prefix("time in "))
        .or_else(|| l.strip_prefix("time at "))
        .or_else(|| l.strip_suffix(" time"))?
        .trim();
    CITIES.iter().find(|(names, _, _)| names.contains(&name)).map(|(_, d, z)| (*d, *z))
}

/// The UTC offset in seconds of zone `tzif` (the bytes of a TZif file) at Unix time `t`; the v1 block (32-bit transitions, kept
/// by "fat" tzdata such as Debian's) is read, after the last transition the last offset stays.
pub fn tzif_offset(tzif: &[u8], t: i64) -> Option<i32> {
    if tzif.len() < 44 || &tzif[0..4] != b"TZif" {
        return None;
    }
    let be = |o: usize| u32::from_be_bytes([tzif[o], tzif[o + 1], tzif[o + 2], tzif[o + 3]]) as usize;
    let (isutc, isstd, leap, timecnt, typecnt) = (be(20), be(24), be(28), be(32), be(36));
    let _ = (isutc, isstd, leap);
    let trans_at = 44;
    let idx_at = trans_at + timecnt * 4;
    let types_at = idx_at + timecnt;
    if typecnt == 0 || types_at + typecnt * 6 > tzif.len() {
        return None;
    }
    let ttoff = |i: usize| -> i32 {
        let o = types_at + i * 6;
        i32::from_be_bytes([tzif[o], tzif[o + 1], tzif[o + 2], tzif[o + 3]])
    };
    let mut chosen: Option<usize> = None;
    for k in 0..timecnt {
        let o = trans_at + k * 4;
        let tt = i32::from_be_bytes([tzif[o], tzif[o + 1], tzif[o + 2], tzif[o + 3]]) as i64;
        if tt <= t {
            chosen = Some(tzif[idx_at + k] as usize);
        } else {
            break;
        }
    }
    let i = chosen.unwrap_or(0);
    (i < typecnt).then(|| ttoff(i))
}

fn zone_offset(zone: &str, t: i64) -> Option<i32> {
    if zone == "UTC" {
        return Some(0);
    }
    let bytes = std::fs::read(std::path::Path::new("/usr/share/zoneinfo").join(zone)).ok()?;
    tzif_offset(&bytes, t)
}

/// "21:34  Fri" for Unix time `t` shifted by `off` seconds.
pub fn clock_text(t: i64, off: i32) -> (String, String) {
    let local = t + off as i64;
    let days = local.div_euclid(86400);
    let secs = local.rem_euclid(86400);
    let wd = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][days.rem_euclid(7) as usize];
    (format!("{:02}:{:02}", secs / 3600, (secs % 3600) / 60), wd.to_string())
}

fn city_time(q: &str, now_utc: i64) -> Option<Answer> {
    let (name, zone) = city_of(q)?;
    let off = zone_offset(zone, now_utc)?;
    let (hm, wd) = clock_text(now_utc, off);
    Some(Answer { display: format!("{name}  {hm}  {wd}"), copy: hm, note: "Time".into(), fades: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value part of the row ("= 84"), or the whole row for a city time.
    fn disp(q: &str) -> String {
        answer_with(q, 0, None).map(|a| a.display.split_once(" = ").map(|(_, v)| format!("= {v}")).unwrap_or(a.display)).unwrap_or_default()
    }

    #[test]
    fn the_calculator_does_arithmetic_with_precedence_powers_and_functions() {
        assert_eq!(disp("12*7"), "= 84");
        assert_eq!(disp("2+3*4"), "= 14");
        assert_eq!(disp("(3+4)^2/7"), "= 7");
        assert_eq!(disp("2^3^2"), "= 512", "power is right associative");
        assert_eq!(disp("10/4"), "= 2.5");
        assert_eq!(disp("1/3"), "= 0.333333333");
        assert_eq!(disp("-4+10"), "= 6");
        assert_eq!(disp("17 % 5"), "= 2");
        assert_eq!(disp("sqrt(144)+1"), "= 13");
        assert_eq!(disp("2 x 8"), "= 16");
        assert_eq!(disp("1,000*3"), "= 3000");
        assert_eq!(disp("pi*2"), "= 6.283185307");
    }

    #[test]
    fn plain_words_numbers_and_errors_are_not_answers() {
        for q in ["", "12", "firefox", "files", "-5", "1/0", "(1+2", "2+", "3 4", "e5", "e", "pi", "xterm", "7-zip", "x-ray"] {
            assert_eq!(disp(q), "", "{q:?} is not a calculation");
        }
    }

    #[test]
    fn unit_conversions_cover_length_mass_temperature_data_and_speed() {
        // four significant digits (BL3119)
        assert_eq!(disp("5 km in mi"), "= 3.107 mi");
        assert_eq!(disp("1 mi to km"), "= 1.609 km");
        assert_eq!(disp("100 c to f"), "= 212 \u{b0}F");
        assert_eq!(disp("25 C to F"), "= 77 \u{b0}F");
        assert_eq!(disp("32 f in c"), "= 0 \u{b0}C");
        assert_eq!(disp("-273.15 c to k"), "= 0 K");
        assert_eq!(disp("2 gb in mb"), "= 2000 mb");
        assert_eq!(disp("1 gib to mib"), "= 1024 mib");
        assert_eq!(disp("60 mph in km/h"), "= 96.56 km/h");
        assert_eq!(disp("2 lb to kg"), "= 0.9072 kg");
        assert_eq!(disp("90 min in h"), "= 1.5 h");
        assert_eq!(disp("5 km in kg"), "");
        assert_eq!(disp("5 foo in bar"), "");
        assert_eq!(answer_with("5 km in mi", 0, None).unwrap().copy, "3.107 mi");
        // both units show: "1 mi = 1.609 km"
        assert_eq!(answer_with("1 mi to km", 0, None).unwrap().display, "1 mi = 1.609 km");
        assert_eq!(answer_with("25 C to F", 0, None).unwrap().display, "25 \u{b0}C = 77 \u{b0}F");
    }

    #[test]
    fn tzif_offsets_follow_the_transitions() {
        // a hand-made v1 block: UTC-5 (EST) until t=1000, then UTC-4 (EDT)
        let mut f = b"TZif2".to_vec();
        f.extend([0u8; 15]); // rest of the 20-byte preamble
        for n in [0u32, 0, 0, 1, 2, 4] {
            f.extend(n.to_be_bytes()); // isutc, isstd, leap, time, type, char counts
        }
        f.extend(1000i32.to_be_bytes()); // one transition
        f.push(1); // to type 1
        for (off, dst, ab) in [(-18000i32, 0u8, 0u8), (-14400, 1, 2)] {
            f.extend(off.to_be_bytes());
            f.push(dst);
            f.push(ab);
        }
        f.extend(b"EST\0");
        assert_eq!(tzif_offset(&f, 500), Some(-18000));
        assert_eq!(tzif_offset(&f, 1000), Some(-14400));
        assert_eq!(tzif_offset(&f, 99999), Some(-14400));
        assert_eq!(tzif_offset(b"nope", 0), None);
    }

    #[test]
    fn clock_text_and_city_questions() {
        // 2026-11-26 12:00 UTC is a Thursday
        let t = 1795694400_i64;
        assert_eq!(clock_text(t, 0), ("12:00".into(), "Thu".to_string()));
        assert_eq!(clock_text(t, 9 * 3600), ("21:00".into(), "Thu".to_string()));
        assert_eq!(clock_text(t, 13 * 3600), ("01:00".into(), "Fri".to_string()));
        assert_eq!(clock_text(0, 0).1, "Thu", "the epoch was a Thursday");
        assert_eq!(city_of("time in Tokyo").map(|c| c.0), Some("Tokyo"));
        assert_eq!(city_of("paris time").map(|c| c.1), Some("Europe/Paris"));
        assert_eq!(city_of("what time is it in new york?").map(|c| c.0), Some("New York"));
        assert_eq!(city_of("time in atlantis"), None);
        // with tzdata installed (Debian's is) Tokyo is UTC+9 all year
        if std::path::Path::new("/usr/share/zoneinfo/Asia/Tokyo").exists() {
            let a = answer("time in tokyo", t).unwrap();
            assert_eq!(a.display, "Tokyo  21:00  Thu");
            assert_eq!(a.copy, "21:00");
        }
    }

    #[test]
    fn numbers_are_formatted_like_a_calculator() {
        assert_eq!(format_number(84.0), "84");
        assert_eq!(format_number(0.5), "0.5");
        assert_eq!(format_number(1234567.891), "1234567.891");
        assert_eq!(format_number(-0.0), "0");
        assert_eq!(format_number(1e20), "1e20");
    }
}

#[cfg(test)]
#[path = "bl2674_tests.rs"]
mod bl2674_tests;
