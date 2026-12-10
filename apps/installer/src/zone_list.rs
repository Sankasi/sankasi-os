//! BL4457 (design tz-spec, /srv/sankasi/design-review/installer-tz-20261205-0820/tz-spec.md): the zone list of the Time zone step.
//! Every IANA zone of zone.tab (assets/zone-regions.tsv: country code, country, id) plus UTC; the zones of the region the person chose on the
//! Language screen come first as the proposal (the first one preselected); a search that ignores case and accents; each row's UTC offset at a
//! given instant. No network, no map.

use chrono::{DateTime, Offset, TimeZone, Timelike, Utc};

/// One zone: IANA id, its city as a person reads it, its country (or "Universal"), the ISO country code ("" for UTC).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zone {
    pub id: String,
    pub city: String,
    pub country: String,
    pub cc: String,
}

/// A line of the list: a group heading or a zone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Heading(String),
    Zone(Zone),
}

/// The zones that lead a region's proposal, in this order (the rest follow alphabetically): the United States' seven main zones, and for each other
/// country with several zones the one most of its people live in (zone.tab lists them by other rules: Brazil starts at Noronha, Canada at St John's).
/// A country with one zone, or not named here, keeps zone.tab's order.
const LEADING: [(&str, &[&str]); 16] = [
    ("US", &["America/New_York", "America/Chicago", "America/Denver", "America/Phoenix", "America/Los_Angeles", "America/Anchorage", "Pacific/Honolulu"]),
    ("BR", &["America/Sao_Paulo"]),
    ("CA", &["America/Toronto", "America/Vancouver", "America/Edmonton", "America/Winnipeg", "America/Halifax"]),
    ("AU", &["Australia/Sydney", "Australia/Melbourne", "Australia/Brisbane", "Australia/Perth", "Australia/Adelaide"]),
    ("RU", &["Europe/Moscow"]),
    ("MX", &["America/Mexico_City"]),
    ("ID", &["Asia/Jakarta"]),
    ("KZ", &["Asia/Almaty"]),
    ("AR", &["America/Argentina/Buenos_Aires"]),
    ("CL", &["America/Santiago"]),
    ("ES", &["Europe/Madrid"]),
    ("PT", &["Europe/Lisbon"]),
    ("NZ", &["Pacific/Auckland"]),
    ("UA", &["Europe/Kyiv"]),
    ("CD", &["Africa/Kinshasa"]),
    ("MN", &["Asia/Ulaanbaatar"]),
];

/// Names tzdata keeps as links: a search for the old name finds the canonical row (no duplicate row).
const ALIASES: [(&str, &str); 8] = [
    ("asia/calcutta", "Asia/Kolkata"),
    ("asia/saigon", "Asia/Ho_Chi_Minh"),
    ("asia/katmandu", "Asia/Kathmandu"),
    ("asia/rangoon", "Asia/Yangon"),
    ("europe/kiev", "Europe/Kyiv"),
    ("america/buenos_aires", "America/Argentina/Buenos_Aires"),
    ("us/mountain", "America/Denver"),
    ("us/eastern", "America/New_York"),
];

/// "America/Argentina/Buenos_Aires" -> "Buenos Aires".
pub fn city_of(id: &str) -> String {
    id.rsplit('/').next().unwrap_or(id).replace('_', " ")
}

pub fn all() -> Vec<Zone> {
    include_str!("../assets/zone-regions.tsv")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let mut f = l.split('\t');
            let (cc, country, id) = (f.next()?, f.next()?, f.next()?);
            Some(Zone { id: id.to_string(), city: city_of(id), country: country.to_string(), cc: cc.to_string() })
        })
        .collect()
}

/// The country code a locale names: "en_US.UTF-8" -> "US", "pt_BR" -> "BR"; None for a locale without a region ("C", "en").
pub fn region_of_locale(locale: &str) -> Option<String> {
    let head = locale.split(['.', '@']).next()?;
    let cc = head.split('_').nth(1)?;
    (cc.len() == 2 && cc.chars().all(|c| c.is_ascii_alphabetic())).then(|| cc.to_ascii_uppercase())
}

/// The zones proposed for a locale, in the order they are offered (the first is preselected). Empty when the locale names no region with a zone.
pub fn proposed(locale: &str) -> Vec<Zone> {
    let Some(cc) = region_of_locale(locale) else { return Vec::new() };
    let mut zones: Vec<Zone> = all().into_iter().filter(|z| z.cc == cc).collect();
    if let Some((_, lead)) = LEADING.iter().find(|(c, _)| *c == cc) {
        let pos = |z: &Zone| lead.iter().position(|f| *f == z.id).unwrap_or(lead.len());
        // a stable sort: the leading zones in their order, the rest alphabetical for the United States and as zone.tab has them elsewhere
        if cc == "US" {
            zones.sort_by(|a, b| pos(a).cmp(&pos(b)).then_with(|| fold(&a.city).cmp(&fold(&b.city))));
        } else {
            zones.sort_by_key(pos);
        }
    }
    zones
}

/// The zone a locale starts on: the first proposed one, else None (the caller keeps what it had, UTC on a fresh system).
pub fn default_zone(locale: &str) -> Option<String> {
    proposed(locale).into_iter().next().map(|z| z.id)
}

/// Lower case with the common Latin accents removed, so "São" and "sao" match.
pub fn fold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'Á' | 'À' | 'Â' | 'Ä' | 'Ã' | 'Å' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'Ó' | 'Ò' | 'Ô' | 'Ö' | 'Õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            'ñ' | 'Ñ' => 'n',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

/// Whether `zone` answers `query` (empty matches all): its city, country or id contains it, or it is the canonical row of an alias that does.
pub fn matches(zone: &Zone, query: &str) -> bool {
    let q = fold(query.trim());
    q.is_empty()
        || fold(&zone.city).contains(&q)
        || fold(&zone.country).contains(&q)
        || fold(&zone.id).contains(&q)
        // BL5022: a search by UTC offset ("+05:30", "-07", "UTC+05:30") finds the zones at it.
        || offset_matches(&zone.id, query.trim())
        || ALIASES.iter().any(|(alias, canon)| *canon == zone.id && alias.contains(&q))
}

/// Whether the zone's UTC offset answers a query like "+05:30", "UTC-07:00" or "-7".
/// Both the ASCII hyphen and U+2212 are accepted as the minus sign.
fn offset_matches(id: &str, query: &str) -> bool {
    let q = query.trim().to_string();
    let rest = q.strip_prefix("UTC").unwrap_or(&q).replace('\u{2212}', "-");
    if !rest.starts_with('+') && !rest.starts_with('-') {
        return false;
    }
    let (sign, digits) = rest.split_at(1);
    let negative = sign == "-";
    let mut nums = digits.split(':');
    let Ok(h): Result<i64, _> = nums.next().unwrap_or("").trim().parse() else { return false };
    let m: i64 = nums.next().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    let secs = h * 3600 + m * 60;
    offset_label_at(id, Utc::now())
        .strip_prefix("UTC")
        .map(|l| {
            let ls = l.replace('\u{2212}', "-");
            let (lsign, ldigits) = ls.split_at(1);
            let lsecs = match (lsign == "-", ldigits.split(':').next().and_then(|x| x.parse::<i64>().ok()), ldigits.split(':').nth(1).and_then(|x| x.parse::<i64>().ok())) {
                (true, Some(lh), lm) => -(lh.abs() * 3600 + lm.unwrap_or(0) * 60),
                (false, Some(lh), lm) => lh * 3600 + lm.unwrap_or(0) * 60,
                _ => return false,
            };
            // an exact hour query ("-07") matches an offset whose minutes are zero
            (if negative { -secs } else { secs }) == lsecs
        })
        .unwrap_or(false)
}

/// The list as it is drawn for `query` and `locale`: the proposal first under the country's name (when the query leaves any of it), then the other zones
/// grouped by the first part of their id (Africa, America, ...) and alphabetical by city; headings with no zone left are dropped. A zone appears once.
pub fn rows(query: &str, locale: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    let proposal: Vec<Zone> = proposed(locale).into_iter().filter(|z| matches(z, query)).collect();
    let proposed_ids: Vec<String> = proposed(locale).into_iter().map(|z| z.id).collect();
    if let Some(first) = proposal.first() {
        rows.push(Row::Heading(first.country.clone()));
        rows.extend(proposal.into_iter().map(Row::Zone));
    }
    let mut rest: Vec<Zone> = all().into_iter().filter(|z| !proposed_ids.contains(&z.id) && matches(z, query)).collect();
    let group = |z: &Zone| z.id.split('/').next().filter(|_| z.id.contains('/')).unwrap_or("UTC").to_string();
    rest.sort_by(|a, b| group(a).cmp(&group(b)).then_with(|| fold(&a.city).cmp(&fold(&b.city))).then_with(|| a.id.cmp(&b.id)));
    let mut current = String::new();
    for z in rest {
        let g = group(&z);
        if g != current {
            current = g.clone();
            rows.push(Row::Heading(g));
        }
        rows.push(Row::Zone(z));
    }
    rows
}

/// The zones of [`rows`] in the order shown (what Up and Down walk through).
pub fn visible(query: &str, locale: &str) -> Vec<Zone> {
    rows(query, locale).into_iter().filter_map(|r| if let Row::Zone(z) = r { Some(z) } else { None }).collect()
}

/// "UTC−07:00" / "UTC+05:30" / "UTC+00:00": the zone's offset from UTC at `at` (daylight saving included). The sign is U+2212 for minus.
pub fn offset_label_at(id: &str, at: DateTime<Utc>) -> String {
    let secs = id.parse::<chrono_tz::Tz>().map(|tz| tz.offset_from_utc_datetime(&at.naive_utc()).fix().local_minus_utc()).unwrap_or(0);
    let sign = if secs < 0 { '\u{2212}' } else { '+' };
    let a = secs.abs();
    format!("UTC{sign}{:02}:{:02}", a / 3600, (a % 3600) / 60)
}

/// [`offset_label_at`] for now.
pub fn offset_label(id: &str) -> String {
    offset_label_at(id, Utc::now())
}

/// BL4470: the current local time in the given IANA zone, formatted as HH:MM.
/// Returns an empty string if the zone cannot be parsed.
pub fn local_time_label(id: &str) -> String {
    id.parse::<chrono_tz::Tz>()
        .map(|tz| {
            let now = Utc::now().with_timezone(&tz);
            format!("{:02}:{:02}", now.hour(), now.minute())
        })
        .unwrap_or_default()
}

/// The zone named `id`, if the list has it.
pub fn find(id: &str) -> Option<Zone> {
    all().into_iter().find(|z| z.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl5022_searching_kolkata_india_and_offset_finds_asia_kolkata() {
        for q in ["Kolkata", "India", "+05:30", "UTC+05:30", "calcutta"] {
            let zones = visible(q, "en_US.UTF-8");
            assert!(zones.iter().any(|z| z.id == "Asia/Kolkata"), "query {q:?} must find Asia/Kolkata");
        }
    }

    #[test]
    fn bl5022_offset_search_matches_zones_at_that_offset() {
        assert!(offset_matches("Asia/Kolkata", "+05:30"));
        assert!(offset_matches("Asia/Kolkata", "UTC+05:30"));
        assert!(offset_matches("America/New_York", "-05:00"));
        assert!(offset_matches("America/New_York", "−05".replace('−', "\u{2212}").as_str()) || offset_matches("America/New_York", "\u{2212}05"));
        assert!(!offset_matches("Asia/Kolkata", "+05:00"));
        assert!(!offset_matches("Asia/Kolkata", "Kolkata"));
    }

    #[test]
    fn en_us_proposes_the_us_zones_with_new_york_first_and_denver_and_phoenix_apart() {
        let p = proposed("en_US.UTF-8");
        assert_eq!(p.first().map(|z| z.id.as_str()), Some("America/New_York"));
        assert_eq!(p.iter().take(7).map(|z| z.id.as_str()).collect::<Vec<_>>(), LEADING[0].1);
        assert!(p.iter().any(|z| z.id == "America/Denver") && p.iter().any(|z| z.id == "America/Phoenix"));
        assert_eq!(default_zone("en_US.UTF-8").as_deref(), Some("America/New_York"));
    }

    #[test]
    fn a_region_with_one_zone_selects_it_and_a_locale_without_a_region_proposes_nothing() {
        assert_eq!(default_zone("ja_JP.UTF-8").as_deref(), Some("Asia/Tokyo"));
        assert_eq!(default_zone("de_DE.UTF-8").as_deref(), Some("Europe/Berlin"));
        assert_eq!(default_zone("en_GB.UTF-8").as_deref(), Some("Europe/London"));
        assert_eq!(default_zone("pt_BR.UTF-8").as_deref(), Some("America/Sao_Paulo"));
        assert_eq!(default_zone("C"), None);
        assert_eq!(region_of_locale("en_US.UTF-8").as_deref(), Some("US"));
        assert_eq!(region_of_locale("sr_RS@latin").as_deref(), Some("RS"));
    }

    #[test]
    fn the_list_has_every_zone_once_the_proposal_first_and_no_empty_headings() {
        let rows = rows("", "en_US.UTF-8");
        assert_eq!(rows[0], Row::Heading("United States".into()));
        let ids: Vec<String> = rows.iter().filter_map(|r| if let Row::Zone(z) = r { Some(z.id.clone()) } else { None }).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len(), "a zone appears once");
        assert_eq!(ids.len(), all().len(), "every zone is reachable");
        assert!(ids.contains(&"UTC".to_string()));
        for w in rows.windows(2) {
            assert!(!matches!((&w[0], &w[1]), (Row::Heading(_), Row::Heading(_))), "no empty group");
        }
        assert!(!matches!(rows.last(), Some(Row::Heading(_))));
    }

    #[test]
    fn search_ignores_case_and_accents_and_finds_city_country_id_and_old_names() {
        let ids = |q: &str| visible(q, "en_US.UTF-8").into_iter().map(|z| z.id).collect::<Vec<_>>();
        assert!(ids("Denver").contains(&"America/Denver".to_string()));
        assert!(ids("America/Denver").contains(&"America/Denver".to_string()));
        assert_eq!(ids("São"), ids("Sao"), "São and Sao match alike");
        assert!(ids("sao").contains(&"America/Sao_Paulo".to_string()));
        assert!(ids("brazil").contains(&"America/Sao_Paulo".to_string()));
        assert!(ids("Calcutta").contains(&"Asia/Kolkata".to_string()), "the old name finds the canonical row");
        assert!(ids("zzzz").is_empty());
        // filtering keeps the proposal's heading only when some of it matches
        let r = rows("Berlin", "en_US.UTF-8");
        assert!(!r.contains(&Row::Heading("United States".into())));
    }

    #[test]
    fn offsets_follow_daylight_saving_at_the_given_instant() {
        let winter = "2026-12-05T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let summer = "2026-07-05T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
        assert_eq!(offset_label_at("America/Denver", winter), "UTC\u{2212}07:00");
        assert_eq!(offset_label_at("America/Denver", summer), "UTC\u{2212}06:00");
        assert_eq!(offset_label_at("Asia/Kolkata", winter), "UTC+05:30");
        assert_eq!(offset_label_at("UTC", winter), "UTC+00:00");
        assert_eq!(offset_label_at("America/Phoenix", summer), "UTC\u{2212}07:00");
    }
}
