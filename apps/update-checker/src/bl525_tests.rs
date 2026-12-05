use super::*;
#[path = "../tests/support/packagekit.rs"]
mod fixture;

#[tokio::test]
async fn bl525_failed_or_partial_transactions_preserve_the_last_published_badge() {
    let bus = fixture::Fixture::start().await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("updates.json");
    *bus.scenario.packages.lock().unwrap() = vec!["firefox;2;amd64;repo".into()];
    for mode in [fixture::Mode::QueryError, fixture::Mode::FailedExit] {
        *bus.scenario.mode.lock().unwrap() = mode;
        std::fs::write(&path, r#"{"total":7,"checked_at":123}"#).unwrap();
        assert!(crate::refresh::run(&bus.client, &path, 10000)
            .await
            .is_err());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            r#"{"total":7,"checked_at":123}"#
        );
    }
    *bus.scenario.mode.lock().unwrap() = fixture::Mode::Success;
    *bus.scenario.packages.lock().unwrap() = vec!["malformed-id".into()];
    assert!(get_updates_on(&bus.client).await.is_err());
}

#[tokio::test]
async fn bl525_missing_finished_is_an_error_and_has_a_bounded_deadline() {
    let bus = fixture::Fixture::start().await;
    *bus.scenario.mode.lock().unwrap() = fixture::Mode::NoFinish;
    let start = std::time::Instant::now();
    let error = transaction(&bus.client, false, Duration::from_millis(200))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("timed out"));
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[tokio::test]
async fn bl525_refresh_is_due_at_exactly_one_hour_and_after_a_clock_reset() {
    let bus = fixture::Fixture::start().await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("updates.json");
    assert!(crate::refresh::run(&bus.client, &path, 10000)
        .await
        .unwrap());
    assert!(!crate::refresh::run(&bus.client, &path, 13599)
        .await
        .unwrap());
    assert_eq!(bus.scenario.calls.lock().unwrap().len(), 2);
    assert!(crate::refresh::run(&bus.client, &path, 13600)
        .await
        .unwrap());
    assert_eq!(bus.scenario.calls.lock().unwrap().len(), 4);
    assert!(
        crate::refresh::due(&path, 9000),
        "a clock correction must not suppress refresh forever"
    );
}
