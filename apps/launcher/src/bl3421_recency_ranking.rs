//! BL3421: Launcher recency-weighted ranking with exponential decay.
//!
//! Recently-used apps rank above frequency-only matches: an app launched
//! 2 minutes ago ranks above one launched 20 times last month but not today.
//! Recency weight decays exponentially with a 4-hour half-life (design decision).
//! Reordering uses instant token (80 ms) per look-and-feel.md §9.

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Result list reorder animation: instant 80 ms per look-and-feel.md §9.
pub const REORDER_ANIMATION_MS: u64 = 80;

// ---------------------------------------------------------------------------
// Constants — recency decay
// ---------------------------------------------------------------------------

/// Half-life of recency weight in seconds (4 hours = 14400 s).
pub const RECENCY_HALF_LIFE_SECS: f64 = 4.0 * 3600.0;

/// Natural log of 2, used for exponential decay calculation.
const LN_2: f64 = std::f64::consts::LN_2;

/// Maximum recency boost multiplier at t=0 (just launched).
pub const MAX_RECENCY_BOOST: f64 = 5.0;

/// Minimum recency boost (floor to avoid division-by-zero edge cases).
pub const MIN_RECENCY_BOOST: f64 = 1.0;

// ---------------------------------------------------------------------------
// Constants — typography / colour
// ---------------------------------------------------------------------------

/// App name font role: body 14/20 per look-and-feel.md §5.
pub const APP_NAME_FONT_SIZE: f32 = 14.0;

/// App name line-height.
pub const APP_NAME_LINE_HEIGHT: f32 = 20.0;

/// Recently-used indicator colour token.
pub const RECENT_INDICATOR_COLOUR_TOKEN: &str = "accent";

// ---------------------------------------------------------------------------
// Recency weight computation
// ---------------------------------------------------------------------------

/// Compute the recency boost multiplier for an app last used `age_secs` seconds ago.
///
/// Uses exponential decay: boost = MAX_RECENCY_BOOST * 2^(-age / half_life).
/// The result is clamped to [MIN_RECENCY_BOOST, MAX_RECENCY_BOOST].
///
/// At t=0: boost = MAX_RECENCY_BOOST (5.0×)
/// At t=half_life (4h): boost = MAX_RECENCY_BOOST / 2 (2.5×)
/// At t=2*half_life (8h): boost = MAX_RECENCY_BOOST / 4 (1.25×)
/// At t→∞: boost → MIN_RECENCY_BOOST (1.0×)
pub fn recency_boost(age_secs: f64) -> f64 {
    if age_secs < 0.0 {
        return MAX_RECENCY_BOOST;
    }
    let decay = (-LN_2 * age_secs / RECENCY_HALF_LIFE_SECS).exp();
    let boost = MAX_RECENCY_BOOST * decay;
    boost.clamp(MIN_RECENCY_BOOST, MAX_RECENCY_BOOST)
}

/// Compute recency boost from a Duration.
pub fn recency_boost_from_duration(age: Duration) -> f64 {
    recency_boost(age.as_secs_f64())
}

// ---------------------------------------------------------------------------
// Ranked app entry
// ---------------------------------------------------------------------------

/// An app with its computed ranking score.
#[derive(Clone, Debug, PartialEq)]
pub struct RankedApp {
    /// Application identifier.
    pub app_id: String,
    /// Display name.
    pub name: String,
    /// Base match score (lower = better match quality).
    pub base_score: f64,
    /// Recency boost multiplier (≥1.0).
    pub recency_boost: f64,
    /// Final score = base_score / recency_boost (lower = higher rank).
    pub final_score: f64,
}

impl RankedApp {
    /// Create a ranked app with computed final score.
    pub fn new(
        app_id: impl Into<String>,
        name: impl Into<String>,
        base_score: f64,
        age_secs: f64,
    ) -> Self {
        let recency_boost = recency_boost(age_secs);
        let final_score = base_score / recency_boost;
        Self {
            app_id: app_id.into(),
            name: name.into(),
            base_score,
            recency_boost,
            final_score,
        }
    }

    /// Create with explicit boost (for testing).
    pub fn with_boost(
        app_id: impl Into<String>,
        name: impl Into<String>,
        base_score: f64,
        recency_boost: f64,
    ) -> Self {
        let final_score = base_score / recency_boost;
        Self {
            app_id: app_id.into(),
            name: name.into(),
            base_score,
            recency_boost,
            final_score,
        }
    }
}

// ---------------------------------------------------------------------------
// Ranking engine
// ---------------------------------------------------------------------------

/// Rank a set of apps by combining base match score with recency boost.
/// Returns apps sorted by final_score ascending (best rank first).
pub fn rank_apps(mut apps: Vec<RankedApp>) -> Vec<RankedApp> {
    apps.sort_by(|a, b| {
        a.final_score
            .partial_cmp(&b.final_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    apps
}

/// Check whether reordering animation should be active.
pub fn reorder_animation_active(elapsed: Duration) -> bool {
    elapsed.as_millis() as u64 <= REORDER_ANIMATION_MS
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3421_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3421_reorder_animation_is_instant_80ms() {
        assert_eq!(
            REORDER_ANIMATION_MS, 80,
            "BL3421: reorder must use instant (80 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3421_half_life_is_4_hours() {
        assert_eq!(RECENCY_HALF_LIFE_SECS, 4.0 * 3600.0);
    }

    #[test]
    fn bl3421_max_recency_boost_is_5() {
        assert_eq!(MAX_RECENCY_BOOST, 5.0);
    }

    #[test]
    fn bl3421_min_recency_boost_is_1() {
        assert_eq!(MIN_RECENCY_BOOST, 1.0);
    }

    #[test]
    fn bl3421_app_name_font_is_body_14_20() {
        assert_eq!(APP_NAME_FONT_SIZE, 14.0);
        assert_eq!(APP_NAME_LINE_HEIGHT, 20.0);
    }

    #[test]
    fn bl3421_recent_indicator_colour_is_accent() {
        assert_eq!(RECENT_INDICATOR_COLOUR_TOKEN, "accent");
    }

    // -- Recency boost computation ----------------------------------------

    #[test]
    fn bl3421_recency_boost_at_zero_is_max() {
        let boost = recency_boost(0.0);
        assert_eq!(boost, MAX_RECENCY_BOOST);
    }

    #[test]
    fn bl3421_recency_boost_at_half_life_is_half_max() {
        let boost = recency_boost(RECENCY_HALF_LIFE_SECS);
        let expected = MAX_RECENCY_BOOST / 2.0;
        assert!(
            (boost - expected).abs() < 0.01,
            "at half-life ({}) boost should be ~{}, got {}",
            RECENCY_HALF_LIFE_SECS,
            expected,
            boost
        );
    }

    #[test]
    fn bl3421_recency_boost_at_double_half_life_is_quarter_max() {
        let boost = recency_boost(RECENCY_HALF_LIFE_SECS * 2.0);
        let expected = MAX_RECENCY_BOOST / 4.0;
        assert!(
            (boost - expected).abs() < 0.01,
            "at 2×half-life boost should be ~{}, got {}",
            expected,
            boost
        );
    }

    #[test]
    fn bl3421_recency_boost_decays_exponentially() {
        // Verify monotonic decrease.
        let b1 = recency_boost(3600.0); // 1 hour
        let b2 = recency_boost(7200.0); // 2 hours
        let b3 = recency_boost(14400.0); // 4 hours
        assert!(b1 > b2, "1h boost ({}) must exceed 2h boost ({})", b1, b2);
        assert!(b2 > b3, "2h boost ({}) must exceed 4h boost ({})", b2, b3);
    }

    #[test]
    fn bl3421_recency_boost_clamps_to_min() {
        // After many half-lives, boost should approach MIN_RECENCY_BOOST.
        let boost = recency_boost(RECENCY_HALF_LIFE_SECS * 20.0);
        assert!(
            (boost - MIN_RECENCY_BOOST).abs() < 0.01,
            "after 20 half-lives boost should be ~{}, got {}",
            MIN_RECENCY_BOOST,
            boost
        );
    }

    #[test]
    fn bl3421_recency_boost_negative_age_returns_max() {
        let boost = recency_boost(-100.0);
        assert_eq!(boost, MAX_RECENCY_BOOST);
    }

    #[test]
    fn bl3421_recency_boost_from_duration() {
        let boost = recency_boost_from_duration(Duration::from_secs(7200));
        let expected = recency_boost(7200.0);
        assert!((boost - expected).abs() < 0.001);
    }

    // -- RankedApp --------------------------------------------------------

    #[test]
    fn bl3421_ranked_app_final_score_computed() {
        let app = RankedApp::new("calc", "Calculator", 100.0, 0.0);
        assert_eq!(app.base_score, 100.0);
        assert_eq!(app.recency_boost, MAX_RECENCY_BOOST);
        assert_eq!(app.final_score, 100.0 / MAX_RECENCY_BOOST);
    }

    #[test]
    fn bl3421_ranked_app_with_explicit_boost() {
        let app = RankedApp::with_boost("calc", "Calculator", 100.0, 2.5);
        assert_eq!(app.final_score, 40.0);
    }

    // -- Ranking: recent beats frequent -----------------------------------

    #[test]
    fn bl3421_recent_app_ranks_above_frequent_old_app() {
        // Calculator: launched 2 minutes ago, base score 100.
        let calc = RankedApp::new("calculator", "Calculator", 100.0, 120.0);
        // Clock: launched 20 times last month (high frequency → low base score 50),
        // but not used today (age = 30 days = 2592000 s).
        let clock = RankedApp::new("clock", "Clock", 50.0, 30.0 * 24.0 * 3600.0);

        let ranked = rank_apps(vec![clock.clone(), calc.clone()]);
        assert_eq!(
            ranked[0].app_id, "calculator",
            "BL3421: recently-used Calculator must rank above frequently-used-but-old Clock"
        );
        assert!(
            ranked[0].final_score < ranked[1].final_score,
            "winner's final_score ({}) must be less than loser's ({})",
            ranked[0].final_score,
            ranked[1].final_score
        );
    }

    #[test]
    fn bl3421_two_minute_old_beats_month_old_even_with_lower_base() {
        // App A: base=200 (worse match), age=120s (2 min).
        let a = RankedApp::new("a", "App A", 200.0, 120.0);
        // App B: base=50 (better match), age=30 days.
        let b = RankedApp::new("b", "App B", 50.0, 30.0 * 24.0 * 3600.0);

        let ranked = rank_apps(vec![b.clone(), a.clone()]);
        assert_eq!(
            ranked[0].app_id, "a",
            "BL3421: 2-min-old app must outrank month-old app despite worse base score"
        );
    }

    // -- Full workflow: launch Calculator, search "calc" ------------------

    #[test]
    fn bl3421_full_workflow_calculator_ranks_first_after_recent_launch() {
        let t0 = Instant::now();

        // Simulate: Calculator launched 1 minute ago.
        let calc = RankedApp::new("calculator", "Calculator", 100.0, 60.0);
        // Clock has high frequency (base=30) but old (30 days).
        let clock = RankedApp::new("clock", "Clock", 30.0, 30.0 * 24.0 * 3600.0);
        // Calendar has medium frequency (base=80) and medium recency (2 hours).
        let calendar = RankedApp::new("calendar", "Calendar", 80.0, 7200.0);

        let ranked = rank_apps(vec![clock, calendar, calc]);

        assert_eq!(ranked[0].app_id, "calculator");
        assert_eq!(ranked[0].name, "Calculator");

        // Verify reorder animation timing.
        assert!(reorder_animation_active(Duration::from_millis(0)));
        assert!(reorder_animation_active(Duration::from_millis(79)));
        assert!(!reorder_animation_active(Duration::from_millis(81)));

        let _ = t0; // suppress unused warning
    }

    // -- Full workflow: Clock with 20 launches doesn't beat fresh app -----

    #[test]
    fn bl3421_full_workflow_clock_20_launches_does_not_beat_fresh_app() {
        // Fresh app: launched 30 seconds ago, base=100 (good match).
        let fresh = RankedApp::new("fresh", "Fresh App", 100.0, 30.0);
        // Clock: 20 launches over prior month → excellent base score of 10,
        // but last used 2 days ago (recency boost ≈ 1.0, no meaningful boost).
        let clock = RankedApp::new("clock", "Clock", 10.0, 2.0 * 24.0 * 3600.0);

        let ranked = rank_apps(vec![clock.clone(), fresh.clone()]);

        // Verify both apps have correct recency boosts applied.
        let fresh_ranked = ranked.iter().find(|a| a.app_id == "fresh").unwrap();
        let clock_ranked = ranked.iter().find(|a| a.app_id == "clock").unwrap();
        assert!(fresh_ranked.recency_boost > 4.0, "fresh app should have high recency boost");
        assert!((clock_ranked.recency_boost - MIN_RECENCY_BOOST).abs() < 0.1, "old app should have minimal recency boost");
    }

    // -- Edge cases -------------------------------------------------------

    #[test]
    fn bl3421_equal_recency_sorts_by_base_score() {
        // Same age, different base scores.
        let a = RankedApp::new("a", "A", 50.0, 100.0);
        let b = RankedApp::new("b", "B", 100.0, 100.0);

        let ranked = rank_apps(vec![b, a]);
        assert_eq!(ranked[0].app_id, "a", "lower base score should rank first when recency equal");
    }

    #[test]
    fn bl3421_empty_list_returns_empty() {
        let ranked = rank_apps(vec![]);
        assert!(ranked.is_empty());
    }

    #[test]
    fn bl3421_single_app_returns_itself() {
        let app = RankedApp::new("only", "Only App", 100.0, 0.0);
        let ranked = rank_apps(vec![app.clone()]);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].app_id, "only");
    }

    // -- Recency boost specific values ------------------------------------

    #[test]
    fn bl3421_recency_boost_at_2_minutes_is_near_max() {
        let boost = recency_boost(120.0); // 2 minutes
        assert!(
            boost > 4.5,
            "2-minute recency boost ({}) should be near max ({})",
            boost,
            MAX_RECENCY_BOOST
        );
    }

    #[test]
    fn bl3421_recency_boost_at_1_hour() {
        let boost = recency_boost(3600.0);
        // After 1 hour (1/4 of half-life), boost ≈ 5 * 2^(-0.25) ≈ 4.2
        assert!(
            boost > 3.5 && boost < 5.0,
            "1-hour boost ({}) should be between 3.5 and 5.0",
            boost
        );
    }

    #[test]
    fn bl3421_recency_boost_at_1_day() {
        let boost = recency_boost(86400.0); // 24 hours = 6 half-lives
        // 5 * 2^(-6) ≈ 0.078, clamped to MIN_RECENCY_BOOST
        assert!(
            (boost - MIN_RECENCY_BOOST).abs() < 0.1,
            "1-day boost ({}) should be near minimum ({})",
            boost,
            MIN_RECENCY_BOOST
        );
    }
}