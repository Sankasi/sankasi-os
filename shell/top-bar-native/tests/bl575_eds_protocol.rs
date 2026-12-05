//! Real EDS interfaces on a private session bus; no host calendar access.
use chrono::{TimeZone, Utc};
use sankasi_top_bar_native::calendar_data;
#[path = "fixtures/eds.rs"]
mod eds;
fn event(uid: &str, start: &str, end: &str, title: &str) -> String {
    format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:{uid}\r\nDTSTART:{start}\r\nDTEND:{end}\r\nSUMMARY:{title}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")
}

#[tokio::test]
async fn bl575_real_eds_protocol_filters_sources_and_preserves_calendar_text() {
    let early = event("early", "20261127T130000Z", "20261127T140000Z", "Early");
    let mut objects = vec![
        event(
            "late",
            "20261127T151500Z",
            "20261127T161500Z",
            "Café: planning\\, phase 2\\n東京\r\n continuation",
        ),
        early.clone(),
        early,
        event("old", "20261127T080000Z", "20261127T090000Z", "Past"),
        event("distant", "20261210T130000Z", "20261210T140000Z", "Too far"),
        event(
            "cancelled",
            "20261127T140000Z",
            "20261127T150000Z",
            "Cancelled",
        )
        .replace("END:VEVENT", "STATUS:CANCELLED\r\nEND:VEVENT"),
    ];
    objects.push("BEGIN:VEVENT\r\nUID:holiday\r\nDTSTART;VALUE=DATE:20261127\r\nDTEND;VALUE=DATE:20261128\r\nSUMMARY:Holiday\r\nEND:VEVENT\r\n".into());
    let fixture = eds::Eds::start(objects).await;
    let seen = &fixture.seen;
    let client = zbus::connection::Builder::address(fixture.address.as_str())
        .unwrap()
        .build()
        .await
        .unwrap();
    let now = Utc.with_ymd_and_hms(2026, 11, 27, 12, 0, 0).unwrap();
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        calendar_data::query_eds(&client, now, true),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        result.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(),
        [
            "Holiday",
            "Early",
            "Café: planning, phase 2 東京continuation"
        ]
    );
    assert_eq!(*seen.sources.lock().unwrap(), ["work"]);
    let queries = seen.queries.lock().unwrap();
    assert_eq!(queries.len(), 1);
    assert_eq!(
        queries[0],
        "(occur-in-time-range? (make-time \"20261127T120000Z\") (make-time \"20261204T120000Z\"))"
    );
    assert_eq!(*seen.closes.lock().unwrap(), 1);
    assert_eq!(result[0].time, "All day");
    assert_eq!(
        result[1].time,
        (now + chrono::Duration::hours(1))
            .with_timezone(&chrono::Local)
            .format("%H:%M")
            .to_string()
    );
}

#[tokio::test]
async fn bl575_eds_recurrences_respect_exdates_and_cancelled_or_moved_instances() {
    let master = "BEGIN:VEVENT\r\nUID:daily\r\nDTSTART:20261125T100000Z\r\nDTEND:20261125T110000Z\r\nRRULE:FREQ=DAILY;COUNT=10\r\nEXDATE:20261128T100000Z\r\nSUMMARY:Daily\r\nEND:VEVENT\r\n";
    let cancelled = "BEGIN:VEVENT\r\nUID:daily\r\nRECURRENCE-ID:20261129T100000Z\r\nDTSTART:20261129T100000Z\r\nSTATUS:CANCELLED\r\nSUMMARY:Cancelled\r\nEND:VEVENT\r\n";
    let moved = "BEGIN:VEVENT\r\nUID:daily\r\nRECURRENCE-ID:20261130T100000Z\r\nDTSTART:20261130T150000Z\r\nDURATION:PT1H\r\nSUMMARY:Moved\r\nEND:VEVENT\r\n";
    let fixture = eds::Eds::start(vec![master.into(), cancelled.into(), moved.into()]).await;
    let client = zbus::connection::Builder::address(fixture.address.as_str())
        .unwrap()
        .build()
        .await
        .unwrap();
    let now = Utc.with_ymd_and_hms(2026, 11, 27, 12, 0, 0).unwrap();
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        calendar_data::query_eds(&client, now, true),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(result.iter().map(|e|e.title.as_str()).collect::<Vec<_>>(), ["Moved","Daily","Daily","Daily","Daily"], "the past master must produce its upcoming instances, excluding cancelled and moved originals");
    for (event, (month, day, hour)) in result.iter().zip([
        (11, 30, 15),
        (12, 1, 10),
        (12, 2, 10),
        (12, 3, 10),
        (12, 4, 10),
    ]) {
        let expected = Utc
            .with_ymd_and_hms(2026, month, day, hour, 0, 0)
            .unwrap()
            .with_timezone(&chrono::Local)
            .format("%a %H:%M")
            .to_string();
        assert_eq!(event.time, expected);
    }
}

#[tokio::test]
async fn bl575_eds_old_weekly_master_expands_into_the_query_week() {
    let master = "BEGIN:VEVENT\r\nUID:weekly\r\nDTSTART:20200101T100000Z\r\nDURATION:PT1H\r\nRRULE:FREQ=WEEKLY;BYDAY=WE\r\nSUMMARY:Weekly\r\nEND:VEVENT\r\n";
    let fixture = eds::Eds::start(vec![master.into()]).await;
    let client = zbus::connection::Builder::address(fixture.address.as_str())
        .unwrap()
        .build()
        .await
        .unwrap();
    let now = Utc.with_ymd_and_hms(2026, 11, 27, 12, 0, 0).unwrap();
    let events = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        calendar_data::query_eds(&client, now, true),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        events.len(),
        1,
        "a long-standing weekly appointment still has one upcoming occurrence"
    );
    assert_eq!(events[0].title, "Weekly");
    assert_eq!(
        events[0].time,
        Utc.with_ymd_and_hms(2026, 12, 2, 10, 0, 0)
            .unwrap()
            .with_timezone(&chrono::Local)
            .format("%a %H:%M")
            .to_string()
    );
}
