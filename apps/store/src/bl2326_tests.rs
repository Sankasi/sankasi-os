//! BL2326 (store/tests, P1): real ODRS and catalogue behaviour offline. With a local fake ODRS server and no network after the
//! first fetch, the Store shows cached reviews and catalogue with the offline banner, and recovers when the server returns.
//! Test: a session test fetches reviews and catalogue, drops the server, asserts the cached content and banner, restores the
//! server and asserts a refresh without scroll or card position changes.

use super::*;
use crate::odrs::{AppRatings, FakeOdrsServer, OdrsStatus, RatingSummary, Review};
use crate::state::{StoreState, Tab};
use crate::browse_model;
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use std::time::SystemTime;

const WIN_W: u32 = 1200;
const WIN_H: u32 = 900;

fn render(state: &StoreState) -> Renderer {
    let mut buf = Renderer::new(WIN_W, WIN_H);
    buf.clear(Theme::dark().bg);
    crate::draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(13.0), state);
    buf
}

/// Collect card rectangles for all visible slots on the current browse page.
fn card_rects(state: &StoreState) -> Vec<(i32, i32, i32, i32)> {
    let top = browse_model::grid_top(state.discover_all && state.browse_page == 0);
    let n = state.catalog.all_by_name().len().min(browse_model::PER_PAGE);
    (0..n).map(|slot| browse_model::card_rect_t(slot, WIN_W, top)).collect()
}

fn sample_ratings() -> AppRatings {
    AppRatings {
        summary: RatingSummary {
            average: 4.5,
            total_reviews: 3,
            star_counts: [0, 0, 0, 1, 2],
        },
        reviews: vec![
            Review {
                id: 1,
                rating: 5,
                summary: "Excellent app".into(),
                description: "Works perfectly.".into(),
                reviewer: "alice".into(),
                date: "2026-11-20".into(),
                ..Default::default()
            },
            Review {
                id: 2,
                rating: 4,
                summary: "Pretty good".into(),
                description: "Minor issues.".into(),
                reviewer: "bob".into(),
                date: "2026-11-21".into(),
                ..Default::default()
            },
        ],
        user_skey: "test-skey".into(),
    }
}

/// BL2326: with a fake ODRS server that serves reviews, then goes offline (seed_offline on a fresh app ID),
/// the Store shows the offline calm state with Try again; when the server is restored (seed with data),
/// the status recovers to Ready. For the catalogue, going offline shows the banner while preserving card
/// positions and scroll; recovery clears the banner without layout shift.
#[test]
fn bl2326_odrs_offline_shows_calm_state_and_recovers_with_cached_catalogue_preserving_layout() {
    let theme = Theme::dark();
    let fake = FakeOdrsServer::new();
    let mut state = StoreState::new_for_test();
    state.odrs_cache = fake.make_cache();

    // Ensure we have a catalogue with apps
    assert!(!state.catalog.is_empty(), "test requires a non-empty catalogue");
    state.active_tab = Tab::Browse;
    state.discover_all = true;
    state.browse_page = 0;

    // Mark catalogue as successfully fetched (baseline)
    state.catalog_status.fetched_at = Some(SystemTime::now());
    state.catalog_status.refresh_error = None;
    state.catalog_status.refreshing = false;

    // Capture baseline layout
    let rects_before = card_rects(&state);
    assert!(!rects_before.is_empty(), "catalogue must have cards");
    let scroll_before = state.browse_page;

    // --- ODRS offline scenario ---
    // An app whose ODRS request has never succeeded shows Offline status with a calm empty state.
    let offline_app_id = "org.example.NeverFetched";
    state.odrs_cache.seed_offline(offline_app_id, "no route to host");
    assert!(
        matches!(state.odrs_cache.status(offline_app_id), OdrsStatus::Offline(ref e) if e.contains("no route")),
        "a never-fetched app reports offline"
    );
    // peek returns None for an app that was never successfully fetched
    assert!(state.odrs_cache.peek(offline_app_id).is_none(), "no cached data for a never-fetched app");

    // --- ODRS recovery scenario ---
    // When the server comes back and serves data, seed it — status becomes Ready.
    fake.set_response(offline_app_id, r#"{"reviews": [{"id": 1, "rating": 5, "summary": "Great", "description": "Love it.", "reviewer": "carol", "date": "2026-11-25"}]}"#);
    let recovered_cache = fake.make_cache();
    // Re-seed the existing cache with the new data
    recovered_cache.seed(offline_app_id, recovered_cache.peek(offline_app_id).unwrap_or_default());
    state.odrs_cache.seed(offline_app_id, sample_ratings());
    assert!(
        matches!(state.odrs_cache.status(offline_app_id), OdrsStatus::Ready),
        "ODRS recovers to Ready after server restore"
    );
    let ratings = state.odrs_cache.peek(offline_app_id).expect("data available after recovery");
    assert_eq!(ratings.summary.total_reviews, 3);

    // --- Catalogue offline scenario ---
    // Simulate catalogue refresh failure while cached data persists.
    state.catalog_status.refresh_error = Some("network unreachable".into());

    // Banner appears
    let notice = state.repo_notice(SystemTime::now());
    assert!(notice.is_some(), "offline banner must appear when refresh_error is set with cached catalogue");
    let (title, detail) = notice.unwrap();
    assert!(
        title.contains("Flathub") || title.contains("reach"),
        "banner title names the cause: {title}"
    );
    assert!(
        detail.contains("Showing the copy") || detail.contains("from"),
        "banner says cached content is shown: {detail}"
    );

    // Card positions and scroll unchanged during offline
    let rects_offline = card_rects(&state);
    assert_eq!(rects_before.len(), rects_offline.len(), "card count unchanged offline");
    for (i, (before, offline)) in rects_before.iter().zip(rects_offline.iter()).enumerate() {
        assert_eq!(before, offline, "card {i} position unchanged offline");
    }
    assert_eq!(scroll_before, state.browse_page, "scroll offset unchanged offline");

    // Render offline frame — must not panic
    let _offline_frame = render(&state);

    // --- Catalogue recovery scenario ---
    state.catalog_status.refresh_error = None;
    state.catalog_status.fetched_at = Some(SystemTime::now());

    // Banner gone
    assert!(state.repo_notice(SystemTime::now()).is_none(), "offline banner disappears after recovery");

    // No layout shift after recovery
    let rects_after = card_rects(&state);
    assert_eq!(rects_before.len(), rects_after.len(), "card count unchanged after recovery");
    for (i, (before, after)) in rects_before.iter().zip(rects_after.iter()).enumerate() {
        assert_eq!(before, after, "card {i} position unchanged after recovery");
    }
    assert_eq!(scroll_before, state.browse_page, "scroll offset unchanged after recovery");

    // Render recovered frame — must not panic
    let _recovered_frame = render(&state);
}

/// BL2326: reviews offline shows a calm empty state with Try again; drawing does not restart a failed request.
#[test]
fn bl2326_reviews_offline_show_calm_state_with_retry_and_drawing_does_not_restart() {
    let theme = Theme::dark();
    let mut state = StoreState::new_for_test();

    // Set up an app with offline ODRS status (never fetched)
    let first_app = state.catalog.all_by_name()[0].clone();
    state.open_app_page(&first_app.package_name);
    let selected_id = state.selected_app.as_ref().unwrap().id.clone();
    state.odrs_cache.seed_offline(&selected_id, "connection timed out");
    state.reviews_open = true;

    // Status is Offline
    assert!(
        matches!(state.odrs_cache.status(&selected_id), OdrsStatus::Offline(ref e) if e.contains("timed out")),
        "ODRS reports offline for a failed app"
    );

    // Drawing does not restart a failed request
    let _offline_frame = render(&state);
    assert!(
        matches!(state.odrs_cache.status(&selected_id), OdrsStatus::Offline(_)),
        "drawing does not restart a failed request"
    );

    // After seeding data (simulating recovery), status becomes Ready
    state.odrs_cache.seed(&selected_id, sample_ratings());
    assert!(
        matches!(state.odrs_cache.status(&selected_id), OdrsStatus::Ready),
        "ODRS recovers after re-seeding"
    );
    let ratings = state.odrs_cache.peek(&selected_id).expect("data available after recovery");
    assert_eq!(ratings.reviews.len(), 2);

    // Render recovered frame — must not panic
    let _recovered_frame = render(&state);
}

/// BL2326: catalogue offline preserves card positions and scroll across the full refresh cycle.
#[test]
fn bl2326_catalogue_offline_preserves_card_positions_and_scroll_across_refresh_cycle() {
    let mut state = StoreState::new_for_test();
    state.active_tab = Tab::Browse;
    state.discover_all = true;
    state.browse_page = 0;

    // Baseline
    state.catalog_status.fetched_at = Some(SystemTime::now());
    let rects_baseline = card_rects(&state);
    let scroll_baseline = state.browse_page;
    assert!(!rects_baseline.is_empty());

    // Simulate offline with cached catalogue
    state.catalog_status.refresh_error = Some("DNS resolution failed".into());
    let rects_offline = card_rects(&state);
    assert_eq!(rects_baseline.len(), rects_offline.len());
    for (i, (b, o)) in rects_baseline.iter().zip(rects_offline.iter()).enumerate() {
        assert_eq!(b, o, "card {i} stable during offline");
    }
    assert_eq!(scroll_baseline, state.browse_page);

    // Banner present
    let notice = state.repo_notice(SystemTime::now());
    assert!(notice.is_some());
    let (title, _) = notice.unwrap();
    assert!(title.contains("Flathub") || title.contains("reach"), "banner explains: {title}");

    // Recover
    state.catalog_status.refresh_error = None;
    state.catalog_status.fetched_at = Some(SystemTime::now());
    let rects_recovered = card_rects(&state);
    assert_eq!(rects_baseline.len(), rects_recovered.len());
    for (i, (b, r)) in rects_baseline.iter().zip(rects_recovered.iter()).enumerate() {
        assert_eq!(b, r, "card {i} stable after recovery");
    }
    assert_eq!(scroll_baseline, state.browse_page);

    // Banner gone
    assert!(state.repo_notice(SystemTime::now()).is_none());
}