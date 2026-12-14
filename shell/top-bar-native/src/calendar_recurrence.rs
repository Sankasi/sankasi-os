//! Expand EDS event masters and apply detached occurrence overrides before
//! building the small, chronological list displayed by the clock popover.
use super::{ical_datetime, unescape_text};
use chrono::{DateTime, Duration, TimeZone, Utc};
use std::collections::HashSet;

type Fields = Vec<(String, String)>;
pub(super) type TimedEvent = (DateTime<Utc>, String, crate::dbus::CalendarEvent);

fn field<'a>(fields: &'a Fields, name: &str) -> Option<(&'a str, &'a str)> {
    fields.iter().find_map(|(property, value)| {
        property
            .split(';')
            .next()
            .is_some_and(|p| p.eq_ignore_ascii_case(name))
            .then_some((property.as_str(), value.as_str()))
    })
}

/// BL3420: extract attendee email addresses from all ATTENDEE iCal properties.
/// Each ATTENDEE value is a `mailto:` URI; we strip the scheme and return the
/// lowercased address so launcher search can match case-insensitively.
fn attendees(fields: &Fields) -> Vec<String> {
    fields
        .iter()
        .filter_map(|(property, value)| {
            property
                .split(';')
                .next()
                .is_some_and(|p| p.eq_ignore_ascii_case("ATTENDEE"))
                .then(|| {
                    value
                        .strip_prefix("mailto:")
                        .unwrap_or(value)
                        .to_lowercase()
                })
        })
        .collect()
}
fn components(text: &str) -> Vec<Fields> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.starts_with([' ', '\t']) {
            if let Some(previous) = lines.last_mut() {
                previous.push_str(&line[1..]);
            }
        } else {
            lines.push(line.trim_end_matches('\r').to_owned());
        }
    }
    let mut result = Vec::new();
    let mut fields = Vec::new();
    let mut depth = 0;
    for line in lines {
        if line == "BEGIN:VEVENT" && depth == 0 {
            fields.clear();
            depth = 1;
        } else if depth > 0 && line.starts_with("BEGIN:") {
            depth += 1;
        } else if depth > 0 && line.starts_with("END:") {
            depth -= 1;
            if depth == 0 {
                result.push(std::mem::take(&mut fields));
            }
        } else if depth == 1 {
            if let Some((property, value)) = line.split_once(':') {
                fields.push((property.to_owned(), value.to_owned()));
            }
        }
    }
    result
}

fn duration(value: &str) -> Option<Duration> {
    let mut digits = String::new();
    let mut seconds = 0i64;
    let mut time = false;
    for ch in value.strip_prefix('P')?.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            continue;
        }
        if ch == 'T' && digits.is_empty() {
            time = true;
            continue;
        }
        let factor = match (ch, time) {
            ('W', false) => 7 * 86400,
            ('D', false) => 86400,
            ('H', true) => 3600,
            ('M', true) => 60,
            ('S', true) => 1,
            _ => return None,
        };
        seconds = seconds.checked_add(digits.parse::<i64>().ok()?.checked_mul(factor)?)?;
        digits.clear();
    }
    if !digits.is_empty() {
        return None;
    }
    Duration::try_seconds(seconds)
}

fn recurring_starts(
    fields: &Fields,
    start: DateTime<Utc>,
    duration: Duration,
    now: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Vec<DateTime<Utc>> {
    let recurring = fields.iter().any(|(p, _)| {
        matches!(
            p.split(';').next(),
            Some("RRULE" | "RDATE" | "EXDATE" | "EXRULE")
        )
    });
    if !recurring {
        return vec![start];
    }
    let mut lines = Vec::new();
    for (property, value) in fields {
        let name = property.split(';').next().unwrap_or_default();
        if !matches!(name, "DTSTART" | "RRULE" | "RDATE" | "EXDATE" | "EXRULE") {
            continue;
        }
        let mut key = name.to_owned();
        if let Some(tz) = property
            .split(';')
            .find_map(|part| part.strip_prefix("TZID="))
        {
            let Some(tz) = super::timezone(tz.trim_matches('"')) else {
                return Vec::new();
            };
            key.push_str(";TZID=");
            key.push_str(tz.name());
        }
        // Recurrence expansion uses local midnight for DATE values, preserving
        // the date's zone through DST instead of turning it into UTC midnight.
        let value = if matches!(name, "DTSTART" | "RDATE" | "EXDATE") {
            value
                .split(',')
                .map(|date| {
                    if date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) {
                        format!("{date}T000000")
                    } else {
                        date.to_owned()
                    }
                })
                .collect::<Vec<_>>()
                .join(",")
        } else {
            value.to_owned()
        };
        lines.push(format!("{key}:{value}"));
    }
    let Ok(set) = lines.join("\n").parse::<rrule::RRuleSet>() else {
        return Vec::new();
    };
    let first = *set.get_dt_start();
    // DTSTART is also an occurrence; EXDATE takes precedence over it. The
    // library's all() enables its iteration validation limits. We only need
    // enough results to choose ten visible appointments.
    let lower = now
        .checked_sub_signed(
            duration
                .checked_add(&Duration::hours(2))
                .unwrap_or(duration),
        )
        .unwrap_or(now);
    set.rdate(first)
        .after(lower.with_timezone(&rrule::Tz::UTC))
        .before(end.with_timezone(&rrule::Tz::UTC))
        .all(128)
        .dates
        .into_iter()
        .map(|date| date.with_timezone(&Utc))
        .collect()
}

pub(super) fn parse_objects(
    objects: &[String],
    now: DateTime<Utc>,
    end: DateTime<Utc>,
    use_24h: bool,
) -> Vec<TimedEvent> {
    let events: Vec<_> = objects.iter().flat_map(|text| components(text)).collect();
    let overrides: HashSet<_> = events
        .iter()
        .filter_map(|properties| {
            let (_, uid) = field(properties, "UID")?;
            let (property, value) = field(properties, "RECURRENCE-ID")?;
            Some((uid.to_owned(), ical_datetime(property, value)?.0))
        })
        .collect();
    let mut result = Vec::new();
    for properties in &events {
        if field(properties, "STATUS").is_some_and(|(_, v)| v.eq_ignore_ascii_case("CANCELLED")) {
            continue;
        }
        let Some((property, value)) = field(properties, "DTSTART") else {
            continue;
        };
        let Some((start, all_day)) = ical_datetime(property, value) else {
            continue;
        };
        let span = if let Some((p, v)) = field(properties, "DTEND") {
            let Some((finish, _)) = ical_datetime(p, v) else {
                continue;
            };
            finish - start
        } else if let Some((_, v)) = field(properties, "DURATION") {
            let Some(duration) = duration(v) else {
                continue;
            };
            duration
        } else {
            Duration::days(i64::from(all_day))
        };
        if span < Duration::zero() {
            continue;
        }
        let Some(original_end) = start.checked_add_signed(span) else {
            continue;
        };
        let title = field(properties, "SUMMARY")
            .map(|(_, v)| unescape_text(v))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "(No title)".into());
        let uid = field(properties, "UID")
            .map(|(_, v)| v)
            .unwrap_or(&title)
            .to_owned();
        let detached = field(properties, "RECURRENCE-ID").is_some();
        let starts = if detached {
            vec![start]
        } else {
            recurring_starts(properties, start, span, now, end)
        };
        // DATE DTEND is exclusive. Recompute its midnight for each instance so
        // a daylight-saving boundary does not shorten an all-day appointment.
        let days = if all_day {
            original_end
                .with_timezone(&chrono::Local)
                .date_naive()
                .signed_duration_since(start.with_timezone(&chrono::Local).date_naive())
                .num_days()
                .max(1)
        } else {
            0
        };
        for occurrence in starts {
            if !detached && overrides.contains(&(uid.clone(), occurrence)) {
                continue;
            }
            let finish = if all_day {
                occurrence
                    .with_timezone(&chrono::Local)
                    .date_naive()
                    .checked_add_signed(Duration::days(days))
                    .and_then(|date| date.and_hms_opt(0, 0, 0))
                    .and_then(|date| chrono::Local.from_local_datetime(&date).earliest())
                    .map(|date| date.with_timezone(&Utc))
            } else {
                occurrence.checked_add_signed(span)
            };
            if occurrence >= end || (occurrence < now && finish.is_none_or(|finish| finish <= now))
            {
                continue;
            }
            let local = occurrence.with_timezone(&chrono::Local);
            let mut time = if all_day {
                "All day".into()
            } else {
                local
                    .format(if use_24h { "%H:%M" } else { "%-I:%M %p" })
                    .to_string()
            };
            if local.date_naive() != now.with_timezone(&chrono::Local).date_naive() {
                time = format!("{} {time}", local.format("%a"));
            }
            // BL3420: extract attendee emails so launcher search can match by attendee.
            let event_attendees = attendees(properties);
            result.push((
                occurrence,
                uid.clone(),
                crate::dbus::CalendarEvent {
                    time,
                    title: title.clone(),
                    attendees: event_attendees,
                    // BL9457 (astra53/calendar-selected-day-agenda): preserve the
                    // event's local date so the agenda area can filter by selected day.
                    date: local.date_naive(),
                },
            ));
        }
    }
    result
}
