//! BL613: drive the real Store poll/worker path with a virtual timer and PackageKit fake.
use super::*;
use crate::{
    catalog_refresh::{next_check, CatalogRefresh},
    store_core::{
        catalog_cache::{CatalogSnapshot, CatalogStatus},
        packagekit::{FakeOp, FakePackageKit, PackageKitBackend, PkError},
    },
};
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
struct Clock {
    state: StoreState,
    pk: FakePackageKit,
    calls: Arc<AtomicUsize>,
    now: Instant,
    wall: SystemTime,
}
impl Clock {
    fn new(schedule: AutoUpdateSchedule, age: Option<u64>) -> Self {
        let now = Instant::now();
        let wall = UNIX_EPOCH + Duration::from_secs(1_795_000_000);
        let mut state = StoreState::new_for_test();
        state.catalog_status.fetched_at = age.map(|age| wall - Duration::from_secs(age));
        state.reschedule_catalog(schedule, now, wall);
        state.catalog_preferences_check_at = now;
        let pk = FakePackageKit::new();
        let worker_pk = pk.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let worker_calls = calls.clone();
        state.catalog_fetcher = Some(Arc::new(move || {
            let version = worker_calls.fetch_add(1, Ordering::SeqCst) + 1;
            let pk = worker_pk.clone();
            CatalogRefresh::start_with(move || {
                let result = tokio::runtime::Builder::new_current_thread()
                    .build()
                    .unwrap()
                    .block_on(pk.refresh_cache());
                let mut app = sample_apps().remove(0);
                app.source = crate::store_core::AppSource::Flatpak;
                // BL5161 (newer): the same id is one app, so the Flathub edition has its own id (it replaces the Debian one by rank)
                app.id = "org.gimp.GIMP".into();
                app.package_name = "org.gimp.GIMP".into();
                app.version = version.to_string();
                CatalogSnapshot {
                    apps: vec![app],
                    status: CatalogStatus {
                        refresh_error: result.err().map(|e| e.user_message()),
                        ..Default::default()
                    },
                }
            })
        }));
        Self {
            state,
            pk,
            calls,
            now,
            wall,
        }
    }
    fn advance(&mut self, secs: u64) {
        self.now += Duration::from_secs(secs);
        self.wall += Duration::from_secs(secs);
    }
    fn tick(&mut self) -> bool {
        self.state.poll_catalog_refresh_at(self.now, self.wall)
    }
    fn finish(&mut self) {
        let mut fd = libc::pollfd {
            fd: self
                .state
                .catalog_refresh_fd()
                .expect("a real worker is active"),
            events: libc::POLLIN,
            revents: 0,
        };
        assert_eq!(
            unsafe { libc::poll(&mut fd, 1, 5000) },
            1,
            "worker must wake the UI"
        );
        assert!(self.tick());
        assert!(self.state.catalog_refresh_fd().is_none());
    }
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}
#[test]
fn bl613_manual_blocks_startup_and_failure_timers_but_button_fetches_immediately() {
    let mut h = Clock::new(AutoUpdateSchedule::Manual, None);
    assert!(!h.tick());
    h.advance(8 * 86400);
    assert!(!h.tick());
    assert_eq!(h.calls(), 0);
    assert!(h.pk.operations().is_empty());
    h.pk.fail_next(PkError::NetworkDown("offline".into()));
    h.state.refresh_catalog();
    h.state.refresh_catalog();
    assert_eq!(h.calls(), 1, "button requests coalesce while in flight");
    h.finish();
    assert!(h.state.catalog_status.refresh_error.is_some());
    assert!(h.state.last_check_timestamp.is_none());
    h.advance(61);
    assert!(!h.tick());
    assert_eq!(h.calls(), 1, "Manual forbids the error retry too");
    h.state.refresh_catalog();
    h.finish();
    assert_eq!(h.calls(), 2);
    assert_eq!(h.pk.operations(), vec![FakeOp::RefreshCache]);
    assert!(h.state.catalog_retry_at.is_none());
    let label = h.state.catalog_checked_label().unwrap();
    assert!(label.contains("Catalog checked 2026-"), "{label}");
    assert!(
        h.state.update_checked_at().is_none(),
        "catalog fetch must not claim PackageKit was checked"
    );
    h.advance(30 * 86400);
    assert!(!h.tick());
    assert_eq!(h.calls(), 2);
}
#[test]
fn bl613_daily_and_weekly_fire_at_their_real_boundaries() {
    for (schedule, period) in [
        (AutoUpdateSchedule::Daily, 86400),
        (AutoUpdateSchedule::Weekly, 604800),
    ] {
        let mut h = Clock::new(schedule, None);
        assert!(h.tick());
        assert_eq!(h.calls(), 1);
        h.finish();
        h.advance(period - 1);
        assert!(!h.tick());
        assert_eq!(h.calls(), 1);
        assert_eq!(h.state.catalog_poll_timeout_ms(h.now), Some(1000));
        h.advance(1);
        assert!(h.tick());
        h.finish();
        assert_eq!(h.calls(), 2);
        assert_eq!(h.pk.operations(), vec![FakeOp::RefreshCache; 2]);
        let app = h
            .state
            .catalog
            .all_with_twins() // BL5161 (newer): a same-name entry may be folded into another card as its twin
            .find(|a| a.source == crate::store_core::AppSource::Flatpak)
            .unwrap();
        assert_eq!(
            app.version, "2",
            "completed fetch must replace catalog metadata"
        );
    }
}
#[test]
fn bl613_fresh_persisted_cache_defers_startup_and_button_bypasses_it() {
    for schedule in [AutoUpdateSchedule::Daily, AutoUpdateSchedule::Weekly] {
        let mut h = Clock::new(schedule, Some(3600));
        assert!(!h.tick());
        assert_eq!(h.calls(), 0);
        assert_eq!(
            h.state.catalog_retry_at,
            Some(h.now + Duration::from_secs(schedule.interval_secs().unwrap() - 3600))
        );
        h.state.refresh_catalog();
        h.finish();
        assert_eq!(h.calls(), 1);
        assert_eq!(
            h.state.catalog_retry_at,
            Some(h.now + Duration::from_secs(schedule.interval_secs().unwrap()))
        );
    }
    let now = Instant::now();
    let wall = UNIX_EPOCH + Duration::from_secs(1_795_000_000);
    assert!(next_check(AutoUpdateSchedule::Manual, None, wall, now).is_none());
    assert_eq!(
        next_check(
            AutoUpdateSchedule::Daily,
            Some(wall + Duration::from_secs(1)),
            wall,
            now
        ),
        Some(now + Duration::from_secs(86400)),
        "clock rollback must not create a fetch loop"
    );
}
#[test]
fn bl613_daily_errors_retry_once_after_backoff_without_fabricating_checked_time() {
    let mut h = Clock::new(AutoUpdateSchedule::Daily, None);
    h.pk.fail_next(PkError::NetworkDown("offline".into()));
    assert!(h.tick());
    h.finish();
    assert!(h.state.last_check_timestamp.is_none());
    h.advance(59);
    assert!(!h.tick());
    assert_eq!(h.calls(), 1);
    h.advance(1);
    assert!(h.tick());
    h.finish();
    assert_eq!(h.calls(), 2);
    let checked = h.state.catalog_status.fetched_at;
    h.advance(60);
    assert!(!h.tick());
    assert_eq!(h.state.catalog_status.fetched_at, checked);
}
#[test]
fn bl613_settings_file_changes_reschedule_the_open_store_and_manual_wins_at_due_time() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("auto-updates.json");
    let mut h = Clock::new(AutoUpdateSchedule::Weekly, Some(2 * 86400));
    h.state.catalog_preferences_path = Some(path.clone());
    sankasi_updates::preferences::save_schedule(&path, AutoUpdateSchedule::Daily).unwrap();
    assert!(h.tick());
    assert_eq!(h.state.auto_update_schedule, AutoUpdateSchedule::Daily);
    h.finish();
    sankasi_updates::preferences::save_schedule(&path, AutoUpdateSchedule::Weekly).unwrap();
    h.advance(1);
    assert!(h.tick());
    assert_eq!(h.calls(), 1);
    assert_eq!(
        h.state.catalog_retry_at,
        Some(h.now + Duration::from_secs(604800 - 1))
    );
    sankasi_updates::preferences::save_schedule(&path, AutoUpdateSchedule::Manual).unwrap();
    h.state.catalog_retry_at = Some(h.now);
    h.state.catalog_preferences_check_at = h.now + Duration::from_secs(1);
    assert!(h.tick());
    assert_eq!(h.state.auto_update_schedule, AutoUpdateSchedule::Manual);
    assert_eq!(
        h.calls(),
        1,
        "due timer must reread settings even inside the poll cooldown"
    );
    assert!(h.state.catalog_poll_timeout_ms(h.now).is_none());
}
#[test]
fn bl613_spawn_failure_backoff_respects_manual_and_success_keeps_package_check_clock() {
    let mut h = Clock::new(AutoUpdateSchedule::Manual, None);
    h.state.catalog_fetcher = Some(Arc::new(|| {
        Err(std::io::Error::other("worker unavailable"))
    }));
    h.state.refresh_catalog();
    assert!(h.state.catalog_status.refresh_error.is_some());
    h.advance(1000);
    assert!(!h.tick());
    let mut h = Clock::new(AutoUpdateSchedule::Manual, None);
    h.state.package_checked_at = Some(100);
    h.state.last_check_timestamp = Some(100);
    h.state.refresh_catalog();
    h.finish();
    assert_eq!(h.state.update_checked_at(), Some(100));
    assert!(h.state.catalog_status.fetched_at.is_some());
}
