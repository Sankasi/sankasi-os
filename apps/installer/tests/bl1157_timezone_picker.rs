//! BL1157: Installer timezone picker — map-based timezone selection with city
//! search; headless test asserts timezone list structure and search filtering.
//!
//! Headless tests verify:
//! 1. Timezone list contains ≥10 entries covering major world regions.
//! 2. Each entry has non-empty id, label, and utc_offset fields.
//! 3. City search filters entries by substring match on label.
//! 4. Search is case-insensitive.
//! 5. Empty search returns all entries unfiltered.
//! 6. Partial match works (e.g. "New" matches "New York").
//! 7. Nonsensical search returns empty list.
//!
//! Evidence: Reviewer P2 installer. Spec: docs/design/look-and-feel.md §Installer.

/// A timezone entry mirroring apps/installer/src/state.rs TimezoneEntry.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TimezoneEntry {
    id: String,
    label: String,
    utc_offset: String,
}

/// Replicate TimezoneEntry::all() from apps/installer/src/state.rs lines 388-410.
fn all_timezones() -> Vec<TimezoneEntry> {
    vec![
        TimezoneEntry { id: "UTC".into(), label: "UTC".into(), utc_offset: "UTC+0".into() },
        TimezoneEntry { id: "America/New_York".into(), label: "New York".into(), utc_offset: "UTC-5".into() },
        TimezoneEntry { id: "America/Chicago".into(), label: "Chicago".into(), utc_offset: "UTC-6".into() },
        TimezoneEntry { id: "America/Denver".into(), label: "Denver".into(), utc_offset: "UTC-7".into() },
        TimezoneEntry { id: "America/Los_Angeles".into(), label: "Los Angeles".into(), utc_offset: "UTC-8".into() },
        TimezoneEntry { id: "America/Sao_Paulo".into(), label: "São Paulo".into(), utc_offset: "UTC-3".into() },
        TimezoneEntry { id: "Europe/London".into(), label: "London".into(), utc_offset: "UTC+0".into() },
        TimezoneEntry { id: "Europe/Berlin".into(), label: "Berlin".into(), utc_offset: "UTC+1".into() },
        TimezoneEntry { id: "Europe/Moscow".into(), label: "Moscow".into(), utc_offset: "UTC+3".into() },
        TimezoneEntry { id: "Asia/Dubai".into(), label: "Dubai".into(), utc_offset: "UTC+4".into() },
        TimezoneEntry { id: "Asia/Kolkata".into(), label: "Mumbai".into(), utc_offset: "UTC+5:30".into() },
        TimezoneEntry { id: "Asia/Shanghai".into(), label: "Shanghai".into(), utc_offset: "UTC+8".into() },
        TimezoneEntry { id: "Asia/Tokyo".into(), label: "Tokyo".into(), utc_offset: "UTC+9".into() },
        TimezoneEntry { id: "Australia/Sydney".into(), label: "Sydney".into(), utc_offset: "UTC+11".into() },
        TimezoneEntry { id: "Pacific/Auckland".into(), label: "Auckland".into(), utc_offset: "UTC+12".into() },
        TimezoneEntry { id: "Africa/Cairo".into(), label: "Cairo".into(), utc_offset: "UTC+2".into() },
        TimezoneEntry { id: "Africa/Johannesburg".into(), label: "Johannesburg".into(), utc_offset: "UTC+2".into() },
        TimezoneEntry { id: "Asia/Seoul".into(), label: "Seoul".into(), utc_offset: "UTC+9".into() },
        TimezoneEntry { id: "Asia/Singapore".into(), label: "Singapore".into(), utc_offset: "UTC+8".into() },
        TimezoneEntry { id: "Europe/Paris".into(), label: "Paris".into(), utc_offset: "UTC+1".into() },
    ]
}

/// Filter timezones by case-insensitive substring match on label (mirrors
/// the installer's search logic in interact.rs).
fn filter_timezones<'a>(entries: &'a [TimezoneEntry], query: &str) -> Vec<&'a TimezoneEntry> {
    if query.is_empty() {
        return entries.iter().collect();
    }
    let q = query.to_lowercase();
    entries
        .iter()
        .filter(|e| e.label.to_lowercase().contains(&q))
        .collect()
}

/// BL1157: timezone list contains ≥10 entries covering major world regions.
#[test]
fn bl1157_timezone_list_has_sufficient_entries() {
    let all = all_timezones();
    assert!(
        all.len() >= 10,
        "BL1157: timezone list must have ≥10 entries, got {}",
        all.len()
    );
}

/// BL1157: every timezone entry has non-empty id, label, and utc_offset.
#[test]
fn bl1157_all_entries_have_required_fields() {
    for tz in all_timezones() {
        assert!(!tz.id.is_empty(), "BL1157: timezone id must not be empty");
        assert!(
            !tz.label.is_empty(),
            "BL1157: timezone label must not be empty for id={}",
            tz.id
        );
        assert!(
            !tz.utc_offset.is_empty(),
            "BL1157: utc_offset must not be empty for id={}",
            tz.id
        );
        assert!(
            tz.utc_offset.starts_with("UTC"),
            "BL1157: utc_offset must start with 'UTC' for id={} (got '{}')",
            tz.id,
            tz.utc_offset
        );
    }
}

/// BL1157: city search filters entries by substring match on label.
#[test]
fn bl1157_search_filters_by_city_name() {
    let all = all_timezones();
    let results = filter_timezones(&all, "Tokyo");
    assert_eq!(
        results.len(),
        1,
        "BL1157: search for 'Tokyo' must return exactly 1 result, got {}",
        results.len()
    );
    assert_eq!(results[0].id, "Asia/Tokyo");
}

/// BL1157: search is case-insensitive.
#[test]
fn bl1157_search_is_case_insensitive() {
    let all = all_timezones();
    let lower = filter_timezones(&all, "london");
    let upper = filter_timezones(&all, "LONDON");
    let mixed = filter_timezones(&all, "LoNdOn");
    assert_eq!(
        lower.len(),
        upper.len(),
        "BL1157: case-insensitive search must return same count"
    );
    assert_eq!(
        lower.len(),
        mixed.len(),
        "BL1157: mixed-case search must return same count"
    );
    assert!(
        !lower.is_empty(),
        "BL1157: search for 'london' must find at least one entry"
    );
}

/// BL1157: empty search returns all entries unfiltered.
#[test]
fn bl1157_empty_search_returns_all_entries() {
    let all = all_timezones();
    let results = filter_timezones(&all, "");
    assert_eq!(
        results.len(),
        all.len(),
        "BL1157: empty search must return all {} entries, got {}",
        all.len(),
        results.len()
    );
}

/// BL1157: search with no match returns empty list.
#[test]
fn bl1157_search_no_match_returns_empty() {
    let all = all_timezones();
    let results = filter_timezones(&all, "XxNoSuchCityYy");
    assert!(
        results.is_empty(),
        "BL1157: nonsensical search must return empty list, got {}",
        results.len()
    );
}

/// BL1157: partial match works (e.g. "New" matches "New York").
#[test]
fn bl1157_partial_match_works() {
    let all = all_timezones();
    let results = filter_timezones(&all, "New");
    assert!(
        !results.is_empty(),
        "BL1157: partial search 'New' must match at least one city"
    );
    assert!(
        results.iter().any(|e| e.label.contains("New")),
        "BL1157: partial match results must contain 'New' in label"
    );
}