//! Clock-popover data, refreshed away from the Wayland thread.
use crate::dbus::WorldClock;
use chrono::{DateTime, Timelike, Utc};
use std::path::Path;

#[path = "calendar_recurrence.rs"]
mod recurrence;

/// BL2023: the installed calendar application, if any: the first app (by name) whose `.desktop` entry is in the Calendar category,
/// else one whose id or name says calendar. (Its display name, the command that opens it.)
pub fn calendar_app(apps: &[sankasi_app_discovery::DiscoveredApp]) -> Option<(String, String)> {
    let mut found: Vec<&sankasi_app_discovery::DiscoveredApp> = apps
        .iter()
        .filter(|a| a.categories.iter().any(|c| c.eq_ignore_ascii_case("Calendar")))
        .collect();
    if found.is_empty() {
        found = apps.iter().filter(|a| a.app_id.to_lowercase().contains("calendar") || a.name.to_lowercase().contains("calendar")).collect();
    }
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    let app = found.first()?;
    // the Exec line without its %-field codes
    let cmd = app.exec.split_whitespace().filter(|t| !t.starts_with('%')).collect::<Vec<_>>().join(" ");
    (!cmd.is_empty()).then(|| (app.name.clone(), cmd))
}

/// BL4953: the date popover's compact agenda: EDS events when the server has any, else the local .ics events of the
/// shown date (so the empty Upcoming-Events space carries the day's agenda as an inline preview instead). Sorted
/// soonest-first with all-day first within a day, at most `limit` rows.
pub fn agenda_events(eds: &[crate::dbus::CalendarEvent], local: &[(chrono::NaiveDateTime, bool, String)], shown: chrono::NaiveDate, limit: usize) -> Vec<crate::dbus::CalendarEvent> {
    if !eds.is_empty() {
        return eds.to_vec();
    }
    let mut rows: Vec<(chrono::NaiveDateTime, bool, crate::dbus::CalendarEvent)> = local
        .iter()
        .filter(|(start, _, _)| start.date() == shown)
        .map(|(start, all_day, title)| {
            let ev = crate::dbus::CalendarEvent {
                // BL5175: shared 12/24-hour formatter (default 12-hour per owner preference).
                time: if *all_day { "All day".into() } else { sankasi_ui::time_format::format_time_from_parts(start.hour(), start.minute()) },
                title: title.clone(),
                attendees: vec![],
                date: start.date(),
            };
            (*start, *all_day, ev)
        })
        .collect();
    rows.sort_by_key(|(at, all_day, _)| (at.date(), !*all_day, at.time()));
    rows.truncate(limit);
    rows.into_iter().map(|(_, _, ev)| ev).collect()
}

pub fn timezone(label: &str) -> Option<chrono_tz::Tz> {
    let alias = match label.trim().to_lowercase().as_str() {
        "tokyo" => "Asia/Tokyo",
        "seoul" => "Asia/Seoul",
        "shanghai" | "beijing" => "Asia/Shanghai",
        "singapore" => "Asia/Singapore",
        "hong kong" | "hong_kong" => "Asia/Hong_Kong",
        "mumbai" | "delhi" => "Asia/Kolkata",
        "dubai" => "Asia/Dubai",
        "moscow" => "Europe/Moscow",
        "istanbul" => "Europe/Istanbul",
        "cairo" => "Africa/Cairo",
        "berlin" => "Europe/Berlin",
        "paris" => "Europe/Paris",
        "rome" => "Europe/Rome",
        "madrid" => "Europe/Madrid",
        "amsterdam" => "Europe/Amsterdam",
        "london" => "Europe/London",
        "lisbon" => "Europe/Lisbon",
        "new york" | "new_york" => "America/New_York",
        "chicago" => "America/Chicago",
        "denver" => "America/Denver",
        "los angeles" | "los_angeles" | "la" => "America/Los_Angeles",
        "vancouver" => "America/Vancouver",
        "honolulu" => "Pacific/Honolulu",
        "sydney" => "Australia/Sydney",
        "melbourne" => "Australia/Melbourne",
        "auckland" => "Pacific/Auckland",
        "são paulo" | "sao_paulo" => "America/Sao_Paulo",
        "buenos aires" | "buenos_aires" => "America/Argentina/Buenos_Aires",
        _ => label.trim(),
    };
    chrono_tz::TZ_VARIANTS
        .iter()
        .copied()
        .find(|tz| tz.name().eq_ignore_ascii_case(alias))
}

pub fn local_time_at(label: &str, use_24h: bool, now: DateTime<Utc>) -> Option<String> {
    let local = now.with_timezone(&timezone(label)?);
    Some(
        local
            .format(if use_24h { "%H:%M" } else { "%-I:%M %p" })
            .to_string(),
    )
}

pub fn configured_cities(path: &Path) -> Vec<String> {
    let value: serde_json::Value = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    value
        .get("world_clocks")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .collect()
}

fn config_24h(value: &serde_json::Value) -> bool {
    value
        .get("clock_format_24h")
        .and_then(|v| v.as_bool())
        .unwrap_or_else(|| {
            matches!(
                crate::bar::ClockFormat::from_config_str(
                    value
                        .get("clock_format")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                ),
                crate::bar::ClockFormat::TwentyFour
            )
        })
}

pub fn use_24h(path: &Path) -> bool {
    let value = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    config_24h(&value)
}

pub fn clocks_at(path: &Path, now: DateTime<Utc>) -> Vec<WorldClock> {
    let value: serde_json::Value = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let use_24h = config_24h(&value);
    value
        .get("world_clocks")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str())
        .filter_map(|city| {
            local_time_at(city, use_24h, now).map(|time| WorldClock {
                city: city.to_owned(),
                time,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    #[test]
    fn bl575_config_preserves_unicode_and_uses_only_the_top_level_clock_list() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("desktop.json");
        std::fs::write(
            &file,
            r#"{"world_clocks":["São Paulo","Asia/Kathmandu",7,"unknown"],"clock_format":"24h","clock_format_24h":false}"#,
        )
        .unwrap();
        assert_eq!(
            configured_cities(&file),
            ["São Paulo", "Asia/Kathmandu", "unknown"]
        );
        let clocks = clocks_at(&file, Utc.with_ymd_and_hms(2026, 7, 15, 12, 0, 0).unwrap());
        assert_eq!(clocks.len(), 2);
        assert_eq!(
            (&*clocks[0].city, &*clocks[0].time),
            ("São Paulo", "9:00 AM")
        );
        assert_eq!(
            (&*clocks[1].city, &*clocks[1].time),
            ("Asia/Kathmandu", "5:45 PM")
        );
        for text in [
            r#"{"nested":{"world_clocks":["Tokyo"]}}"#,
            r#"{"world_clocks":"Tokyo"}"#,
            "broken",
        ] {
            std::fs::write(&file, text).unwrap();
            assert!(configured_cities(&file).is_empty());
            assert!(clocks_at(&file, Utc::now()).is_empty());
        }
    }
}

pub const SOURCES_BUS: &str = "org.gnome.evolution.dataserver.Sources5";
pub const SOURCE_ROOT: &str = "/org/gnome/evolution/dataserver/SourceManager";
pub const CALENDAR_BUS: &str = "org.gnome.evolution.dataserver.Calendar8";
pub const FACTORY_PATH: &str = "/org/gnome/evolution/dataserver/CalendarFactory";

fn key_file(data: &str, section: &str, key: &str) -> Option<String> {
    let mut current = "";
    for line in data.lines().map(str::trim) {
        if line.starts_with('[') && line.ends_with(']') {
            current = &line[1..line.len() - 1];
        } else if current == section {
            if let Some((name, value)) = line.split_once('=') {
                if name.trim() == key {
                    return Some(value.trim().to_owned());
                }
            }
        }
    }
    None
}

/// Calls the actual EDS ObjectManager / factory / calendar interfaces. The
/// caller bounds the complete query; no package subprocess or main-loop wait.
pub async fn query_eds(
    connection: &zbus::Connection,
    now: DateTime<Utc>,
    use_24h: bool,
) -> zbus::Result<Vec<crate::dbus::CalendarEvent>> {
    let manager = zbus::Proxy::new(
        connection,
        SOURCES_BUS,
        SOURCE_ROOT,
        "org.freedesktop.DBus.ObjectManager",
    )
    .await?;
    let objects: zbus::fdo::ManagedObjects = manager.call("GetManagedObjects", &()).await?;
    let mut sources = std::collections::BTreeMap::new();
    for interfaces in objects.values() {
        let Some(properties) = interfaces.get("org.gnome.evolution.dataserver.Source") else {
            continue;
        };
        let (Some(uid), Some(data)) = (
            properties.get("UID").and_then(|v| <&str>::try_from(v).ok()),
            properties
                .get("Data")
                .and_then(|v| <&str>::try_from(v).ok()),
        ) else {
            continue;
        };
        sources.insert(uid.to_owned(), data.to_owned());
    }
    let enabled = |uid: &str| {
        let mut at = uid.to_owned();
        let mut seen = std::collections::HashSet::new();
        while let Some(data) = sources.get(&at) {
            if !seen.insert(at.clone())
                || key_file(data, "Data Source", "Enabled").as_deref() == Some("false")
            {
                return false;
            }
            at = key_file(data, "Data Source", "Parent").unwrap_or_default();
            if at.is_empty() {
                return true;
            }
        }
        false
    };
    let factory = zbus::Proxy::new(
        connection,
        CALENDAR_BUS,
        FACTORY_PATH,
        "org.gnome.evolution.dataserver.CalendarFactory",
    )
    .await?;
    let end = now + chrono::Duration::days(7);
    let query = format!(
        "(occur-in-time-range? (make-time \"{}\") (make-time \"{}\"))",
        now.format("%Y%m%dT%H%M%SZ"),
        end.format("%Y%m%dT%H%M%SZ")
    );
    let mut events = Vec::new();
    for (uid, data) in &sources {
        if !data.lines().any(|line| line.trim() == "[Calendar]")
            || !enabled(uid)
            || key_file(data, "Calendar", "Selected").as_deref() == Some("false")
        {
            continue;
        }
        let result: zbus::Result<(String, String)> = factory.call("OpenCalendar", &(uid,)).await;
        let Ok((path, bus)) = result else { continue };
        let calendar = zbus::Proxy::new(
            connection,
            bus.as_str(),
            path.as_str(),
            "org.gnome.evolution.dataserver.Calendar",
        )
        .await?;
        let opened: zbus::Result<Vec<String>> = calendar.call("Open", &()).await;
        if opened.is_ok() {
            let objects: zbus::Result<Vec<String>> =
                calendar.call("GetObjectList", &(&query,)).await;
            if let Ok(objects) = objects {
                events.extend(recurrence::parse_objects(&objects, now, end, use_24h));
            }
        }
        let _: zbus::Result<()> = calendar.call("Close", &()).await;
    }
    events.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    events.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
    events.truncate(10);
    Ok(events.into_iter().map(|(_, _, event)| event).collect())
}

fn ical_datetime(property: &str, value: &str) -> Option<(DateTime<Utc>, bool)> {
    use chrono::TimeZone;
    if value.len() == 8 {
        let date = chrono::NaiveDate::parse_from_str(value, "%Y%m%d").ok()?;
        return chrono::Local
            .from_local_datetime(&date.and_hms_opt(0, 0, 0)?)
            .earliest()
            .map(|t| (t.with_timezone(&Utc), true));
    }
    let utc = value.ends_with('Z');
    let value = value.trim_end_matches('Z');
    let naive = chrono::NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S").ok()?;
    if utc {
        return Some((Utc.from_utc_datetime(&naive), false));
    }
    if let Some(tz) = property
        .split(';')
        .find_map(|part| part.strip_prefix("TZID="))
    {
        return timezone(tz.trim_matches('"'))
            .and_then(|tz| tz.from_local_datetime(&naive).earliest())
            .map(|t| (t.with_timezone(&Utc), false));
    }
    chrono::Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|t| (t.with_timezone(&Utc), false))
}

fn unescape_text(value: &str) -> String {
    let mut result = String::new();
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                result.push(if matches!(next, 'n' | 'N') { ' ' } else { next });
            }
        } else {
            result.push(ch);
        }
    }
    result.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub clocks: Vec<WorldClock>,
    pub events: Vec<crate::dbus::CalendarEvent>,
}
pub type Slot = std::sync::Arc<std::sync::Mutex<Option<Snapshot>>>;

pub fn spawn_worker(slot: Slot) {
    let _ = std::thread::Builder::new()
        .name("calendar-status".into())
        .spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            runtime.block_on(async move {
                let mut next = std::time::Instant::now();
                let mut events = Vec::new();
                let mut last_format = None;
                loop {
                    let now = Utc::now();
                    let config = crate::dbus::desktop_json_path();
                    let format = use_24h(&config);
                    if std::time::Instant::now() >= next || last_format != Some(format) {
                        events = tokio::time::timeout(std::time::Duration::from_secs(3), async {
                            let connection = zbus::Connection::session().await?;
                            query_eds(&connection, now, format).await
                        })
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .unwrap_or_default();
                        last_format = Some(format);
                        next = std::time::Instant::now() + std::time::Duration::from_secs(30);
                    }
                    let clocks = clocks_at(&config, Utc::now());
                    if let Ok(mut latest) = slot.lock() {
                        *latest = Some(Snapshot {
                            clocks,
                            events: events.clone(),
                        });
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                }
            });
        });
}
