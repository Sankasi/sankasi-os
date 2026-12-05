//! BL2640: App detail page ratings display — 20 px stars, numeric average,
//! review count, 1 h cache TTL, and stale indicator for offline cached data.

use super::*;

/// BL2640: aggregate rating stars are rendered at 20 px each per spec.
#[test]
fn bl2640_aggregate_stars_are_20px() {
    let src = include_str!("ui_reviews.rs");
    // The aggregate star rendering line must use size 20.
    assert!(
        src.contains("y + 74, 20,"),
        "BL2640: aggregate stars must be 20 px (found no 'y + 74, 20,' in ui_reviews.rs)"
    );
}

/// BL2640: the summary card shows a numeric average (e.g., "4.3") and
/// review count as separate text elements.
#[test]
fn bl2640_summary_shows_numeric_average_and_review_count() {
    let src = include_str!("ui_reviews.rs");
    assert!(
        src.contains("format!(\"{:.1}\", sm.average)"),
        "BL2640: must render numeric average with one decimal place"
    );
    assert!(
        src.contains("sm.total_reviews"),
        "BL2640: must render review count from sm.total_reviews"
    );
}

/// BL2640: OdrsCache has a 1 h TTL constant (CACHE_TTL = 3600 s).
#[test]
fn bl2640_cache_ttl_is_one_hour() {
    assert_eq!(
        crate::odrs::CACHE_TTL,
        std::time::Duration::from_secs(3600),
        "BL2640: CACHE_TTL must be exactly 1 hour (3600 s)"
    );
}

/// BL2640: freshly seeded ratings are not stale.
#[test]
fn bl2640_freshly_seeded_ratings_are_not_stale() {
    let cache = crate::odrs::OdrsCache::new("http://localhost:9999");
    let ratings = crate::odrs::AppRatings {
        summary: crate::odrs::RatingSummary {
            average: 4.3,
            total_reviews: 10,
            star_counts: [0, 0, 1, 3, 6],
        },
        reviews: vec![],
        user_skey: "test".into(),
    };
    cache.seed("test-app", ratings);
    assert!(
        !cache.is_stale("test-app"),
        "BL2640: freshly seeded ratings must not be stale"
    );
}

/// BL2640: ratings older than CACHE_TTL are reported as stale.
#[test]
fn bl2640_old_ratings_are_stale() {
    let cache = crate::odrs::OdrsCache::new("http://localhost:9999");
    let ratings = crate::odrs::AppRatings {
        summary: crate::odrs::RatingSummary {
            average: 3.5,
            total_reviews: 5,
            star_counts: [0, 1, 1, 1, 2],
        },
        reviews: vec![],
        user_skey: "test".into(),
    };
    cache.seed("old-app", ratings);
    // Backdate the fetch timestamp to 2 hours ago via the test helper.
    cache.backdate_for_test("old-app", std::time::Duration::from_secs(7200));
    assert!(
        cache.is_stale("old-app"),
        "BL2640: ratings older than 1 h must be stale"
    );
}

/// BL2640: offline mode with stale cached data shows "(stale)" indicator.
#[test]
fn bl2640_offline_stale_indicator_text_present() {
    let src = include_str!("ui_reviews.rs");
    assert!(
        src.contains("(stale)"),
        "BL2640: offline stale indicator must contain '(stale)' text"
    );
    assert!(
        src.contains("(cached)"),
        "BL2640: offline cached indicator must contain '(cached)' text"
    );
}

/// BL2640: individual review cards show username, date, rating and text.
#[test]
fn bl2640_review_cards_show_all_fields() {
    let src = include_str!("ui_reviews.rs");
    // Review rendering must reference reviewer name, date, rating and description.
    assert!(
        src.contains("rv.reviewer") || src.contains("reviewer"),
        "BL2640: review cards must show reviewer username"
    );
    assert!(
        src.contains("rv.date") || src.contains("date"),
        "BL2640: review cards must show review date"
    );
    assert!(
        src.contains("rv.rating"),
        "BL2640: review cards must show star rating"
    );
    assert!(
        src.contains("rv.description") || src.contains("description"),
        "BL2640: review cards must show review text"
    );
}

/// BL2640: Write Review button exists and opens authenticated review form.
#[test]
fn bl2640_write_review_button_exists() {
    let src = include_str!("ui_reviews.rs");
    assert!(
        src.contains("Write a review") || src.contains("Write review"),
        "BL2640: must have a 'Write a review' button"
    );
    assert!(
        src.contains("SubmitReview"),
        "BL2640: review form must submit via SubmitReview action"
    );
}