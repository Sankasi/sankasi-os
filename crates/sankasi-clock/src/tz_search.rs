//! The time zone picker (BL2892): search the tz database by city, country or offset, fuzzy over diacritics ("Zurich" finds Zürich and
//! "zürich" finds Zurich), each result with its current time and offset; recent selections as chips; selecting adds the city to the
//! world clocks in one step or changes nothing.

use crate::worldclock::{city_name, offset_secs, offset_text, ClockError, WorldClocks};
use chrono::{DateTime, Timelike, Utc};
use chrono_tz::Tz;
use std::collections::HashMap;

/// Lower case, accents taken off, `_` and `-` as spaces: how names and queries are compared.
pub fn normalize(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        for l in c.to_lowercase() {
            out.push(match l {
                'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
                'ç' | 'ć' | 'č' => 'c',
                'ď' | 'đ' => 'd',
                'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => 'e',
                'ì' | 'í' | 'î' | 'ï' | 'ī' | 'ı' => 'i',
                'ł' | 'ĺ' | 'ľ' => 'l',
                'ñ' | 'ń' | 'ň' => 'n',
                'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => 'o',
                'ř' | 'ŕ' => 'r',
                'ś' | 'š' | 'ş' | 'ș' => 's',
                'ť' | 'ț' | 'ţ' => 't',
                'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => 'u',
                'ý' | 'ÿ' => 'y',
                'ź' | 'ž' | 'ż' => 'z',
                '_' | '-' | '\'' => ' ',
                ch => ch,
            });
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One zone the picker knows.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub id: String,
    pub city: String,
    pub country: Option<String>,
}

/// One result: the zone, its time now and offset.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub zone: Zone,
    pub time: String,
    pub offset: String,
    pub offset_secs: i32,
}

pub struct Database {
    zones: Vec<Zone>,
}

impl Database {
    /// Every zone of the tz database, with countries from `zone.tab` and `iso3166.tab` where the system has them.
    pub fn system() -> Database {
        let zone_tab = std::fs::read_to_string("/usr/share/zoneinfo/zone.tab").unwrap_or_default();
        let iso = std::fs::read_to_string("/usr/share/zoneinfo/iso3166.tab").unwrap_or_default();
        Database::from_tables(&zone_tab, &iso)
    }

    /// From the text of `zone.tab` (code, coordinates, zone) and `iso3166.tab` (code, name).
    pub fn from_tables(zone_tab: &str, iso3166: &str) -> Database {
        let names: HashMap<&str, &str> = iso3166.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).collect();
        let country_of: HashMap<&str, &str> = zone_tab
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let mut f = l.split('\t');
                let code = f.next()?;
                let _coords = f.next()?;
                let tz = f.next()?;
                Some((tz, *names.get(code)?))
            })
            .collect();
        let zones = chrono_tz::TZ_VARIANTS
            .iter()
            .map(|tz| tz.name())
            .filter(|id| id.contains('/') && !id.starts_with("Etc/") && !id.starts_with("SystemV/"))
            .map(|id| Zone { id: id.to_string(), city: city_name(id), country: country_of.get(id).map(|c| c.to_string()) })
            .collect();
        Database { zones }
    }

    /// The zones that match `query`, the best first. A match is on the city (by its start best), a word of the city, the country, or
    /// the offset ("+9", "utc-5", "+05:30").
    pub fn search(&self, query: &str, now: DateTime<Utc>) -> Vec<Hit> {
        let q = normalize(query);
        if q.is_empty() {
            return Vec::new();
        }
        let offset_q = parse_offset(&q);
        let mut scored: Vec<(u32, &Zone)> = Vec::new();
        for z in &self.zones {
            let city = normalize(&z.city);
            let ascii = normalize(z.id.rsplit('/').next().unwrap_or(""));
            let country = z.country.as_deref().map(normalize).unwrap_or_default();
            let region = normalize(z.id.split('/').next().unwrap_or(""));
            let score = if city == q || ascii == q {
                100
            } else if city.starts_with(&q) || ascii.starts_with(&q) {
                90
            } else if city.split(' ').any(|w| w.starts_with(&q)) {
                70
            } else if city.contains(&q) || ascii.contains(&q) {
                50
            } else if country == q {
                45
            } else if !country.is_empty() && (country.starts_with(&q) || country.split(' ').any(|w| w.starts_with(&q))) {
                40
            } else if region.starts_with(&q) {
                20
            } else if let Some(want) = offset_q {
                let tz: Tz = z.id.parse().unwrap();
                if offset_secs(tz, now) == want { 30 } else { 0 }
            } else {
                0
            };
            if score > 0 {
                scored.push((score, z));
            }
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.city.cmp(&b.1.city)));
        scored.into_iter().map(|(_, z)| hit(z, now)).collect()
    }
}

fn hit(z: &Zone, now: DateTime<Utc>) -> Hit {
    let tz: Tz = z.id.parse().unwrap_or(Tz::UTC);
    let t = now.with_timezone(&tz);
    let off = offset_secs(tz, now);
    // BL9679: use shared 12/24-hour formatter so time zone picker results
    // respect the user's clock_format_24h preference instead of always 24-hour.
    Hit { zone: z.clone(), time: sankasi_ui::time_format::format_time_from_parts(t.hour(), t.minute()), offset: offset_text(off), offset_secs: off }
}

/// "+9", "-5", "+05:30", "utc+9", "gmt-3": an offset in seconds, when the query is one.
fn parse_offset(q: &str) -> Option<i32> {
    let s = q.strip_prefix("utc").or_else(|| q.strip_prefix("gmt")).unwrap_or(q).trim();
    let (sign, rest) = match s.chars().next()? {
        '+' => (1, &s[1..]),
        '-' => (-1, &s[1..]),
        c if c.is_ascii_digit() && q.starts_with(|p: char| p == 'u' || p == 'g') => (1, s),
        _ => return None,
    };
    let (h, m) = match rest.split_once(':') {
        Some((h, m)) => (h.parse::<i32>().ok()?, m.parse::<i32>().ok()?),
        None => (rest.parse::<i32>().ok()?, 0),
    };
    Some(sign * (h * 3600 + m * 60))
}

/// The chips above the search: the last cities chosen, newest first, no repeats.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recents(pub Vec<String>);

const RECENTS_MAX: usize = 5;

impl Recents {
    pub fn push(&mut self, tz: &str) {
        self.0.retain(|z| z != tz);
        self.0.insert(0, tz.to_string());
        self.0.truncate(RECENTS_MAX);
    }
}

/// Choose a zone: it joins the world clocks and the chips together, or when it cannot (already there) neither changes.
pub fn select(clocks: &mut WorldClocks, recents: &mut Recents, tz: &str, local: &str) -> Result<(), ClockError> {
    clocks.add(tz, local)?;
    recents.push(tz);
    Ok(())
}
