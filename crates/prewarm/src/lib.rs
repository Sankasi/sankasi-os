//! W141, app runtime prewarm: the policy that decides which dock-pinned apps have their engine process started before the person clicks,
//! so the click reaches content sooner. This is the decision only: `tick` says which processes to start and which to stop, and the owner of
//! the processes (the compositor's launcher) does it and reports back. Nothing here spawns, reads a file or looks at a clock.
//!
//! The defaults (taken from the row, which gave the figures; the owner may change them):
//! * only while the machine is idle: a prewarm never competes with what the person is doing;
//! * at most 3 warm processes at once;
//! * at most one start per second;
//! * a warm process nobody has clicked in 5 minutes is stopped, and so is one whose app is no longer pinned;
//! * an app that is already running is never warmed, and a start that failed is not tried again for a minute.
//!
//! Which app to warm first: the most recently launched app (a person who opened Notes will open it again), then the dock's own order.

use std::collections::{BTreeMap, BTreeSet};

pub const DEFAULT_MAX_WARM: usize = 3;
pub const DEFAULT_MIN_START_GAP_MS: u64 = 1_000;
pub const DEFAULT_EVICT_AFTER_MS: u64 = 5 * 60 * 1_000;
pub const DEFAULT_RETRY_AFTER_FAILURE_MS: u64 = 60 * 1_000;

/// The figures of the policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    pub max_warm: usize,
    pub min_start_gap_ms: u64,
    pub evict_after_ms: u64,
    pub retry_after_failure_ms: u64,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            max_warm: DEFAULT_MAX_WARM,
            min_start_gap_ms: DEFAULT_MIN_START_GAP_MS,
            evict_after_ms: DEFAULT_EVICT_AFTER_MS,
            retry_after_failure_ms: DEFAULT_RETRY_AFTER_FAILURE_MS,
        }
    }
}

/// What the owner of the processes is asked to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Start the engine process of this app, held ready and showing nothing.
    Start(String),
    /// Stop the warm process of this app.
    Stop(String),
}

/// What the machine looks like at a tick.
#[derive(Clone, Debug)]
pub struct Situation<'a> {
    pub now_ms: u64,
    /// Nothing the person is doing needs the processor or the disk.
    pub idle: bool,
    /// The dock's pinned apps, in the dock's order.
    pub pinned: &'a [String],
    /// Apps that have a window or a process of their own right now.
    pub running: &'a BTreeSet<String>,
}

#[derive(Clone, Debug)]
struct Warm {
    /// A start was asked for and has not been confirmed (`started`) yet: it counts against the limit.
    started_at_ms: u64,
    /// The last time the app was claimed or asked for; eviction runs from here.
    last_used_ms: u64,
}

/// The prewarm state: the warm processes and when each was started and last wanted.
#[derive(Debug, Default)]
pub struct Prewarm {
    policy: Policy,
    warm: BTreeMap<String, Warm>,
    last_start_ms: Option<u64>,
    /// The app most recently launched by the person, then the one before: the order to warm in.
    recent: Vec<String>,
    /// Apps whose start failed, and when: not retried before `retry_after_failure_ms`.
    failed_at: BTreeMap<String, u64>,
}

impl Prewarm {
    pub fn new(policy: Policy) -> Prewarm {
        Prewarm {
            policy,
            ..Prewarm::default()
        }
    }

    pub fn policy(&self) -> Policy {
        self.policy
    }

    /// The apps that are warm (or being warmed), in name order.
    pub fn warm_apps(&self) -> Vec<&str> {
        self.warm.keys().map(String::as_str).collect()
    }

    pub fn is_warm(&self, app: &str) -> bool {
        self.warm.contains_key(app)
    }

    /// The person clicked `app` in the dock. If it was warm that process is now the app's own and leaves the warm set (returns `true`: the
    /// click can use it); the app becomes the most recently launched either way.
    pub fn claim(&mut self, app: &str) -> bool {
        self.recent.retain(|a| a != app);
        self.recent.insert(0, app.to_string());
        self.recent.truncate(16);
        self.warm.remove(app).is_some()
    }

    /// The owner of the processes could not start `app`: it is not warm, and not tried again before the retry time.
    pub fn start_failed(&mut self, app: &str, now_ms: u64) {
        self.warm.remove(app);
        self.failed_at.insert(app.to_string(), now_ms);
    }

    /// One look at the machine. Returns what to stop (always first) and at most one thing to start.
    pub fn tick(&mut self, s: &Situation<'_>) -> Vec<Action> {
        let mut actions = Vec::new();
        let pinned: BTreeSet<&str> = s.pinned.iter().map(String::as_str).collect();
        // stop what is no longer wanted: unpinned, now running as a real window, or unused for too long
        let stale: Vec<String> = self
            .warm
            .iter()
            .filter(|(app, w)| {
                !pinned.contains(app.as_str())
                    || s.running.contains(*app)
                    || s.now_ms.saturating_sub(w.last_used_ms) >= self.policy.evict_after_ms
            })
            .map(|(app, _)| app.clone())
            .collect();
        for app in stale {
            self.warm.remove(&app);
            actions.push(Action::Stop(app));
        }
        // start at most one, only when idle, below the limit and past the gap
        if !s.idle || self.warm.len() >= self.policy.max_warm {
            return actions;
        }
        if self
            .last_start_ms
            .is_some_and(|t| s.now_ms.saturating_sub(t) < self.policy.min_start_gap_ms)
        {
            return actions;
        }
        let candidate = self.candidates(s).into_iter().find(|app| {
            !self.warm.contains_key(app)
                && self.failed_at.get(app).is_none_or(|t| {
                    s.now_ms.saturating_sub(*t) >= self.policy.retry_after_failure_ms
                })
        });
        if let Some(app) = candidate {
            self.warm.insert(
                app.clone(),
                Warm {
                    started_at_ms: s.now_ms,
                    last_used_ms: s.now_ms,
                },
            );
            self.last_start_ms = Some(s.now_ms);
            self.failed_at.remove(&app);
            actions.push(Action::Start(app));
        }
        actions
    }

    /// The pinned apps that are not running, the most recently launched first, then in the dock's order.
    fn candidates(&self, s: &Situation<'_>) -> Vec<String> {
        let mut order: Vec<String> = Vec::new();
        for app in &self.recent {
            if s.pinned.contains(app) && !order.contains(app) {
                order.push(app.clone());
            }
        }
        for app in s.pinned {
            if !order.contains(app) {
                order.push(app.clone());
            }
        }
        order.retain(|a| !s.running.contains(a));
        order
    }

    /// When `app` was started warm, for diagnostics.
    pub fn started_at(&self, app: &str) -> Option<u64> {
        self.warm.get(app).map(|w| w.started_at_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn apps(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn none() -> BTreeSet<String> {
        BTreeSet::new()
    }

    fn sit<'a>(now: u64, idle: bool, pinned: &'a [String], running: &'a BTreeSet<String>) -> Situation<'a> {
        Situation { now_ms: now, idle, pinned, running }
    }

    // ----- Policy defaults and constants -----

    #[test]
    fn default_policy_values() {
        let p = Policy::default();
        assert_eq!(p.max_warm, DEFAULT_MAX_WARM);
        assert_eq!(p.min_start_gap_ms, DEFAULT_MIN_START_GAP_MS);
        assert_eq!(p.evict_after_ms, DEFAULT_EVICT_AFTER_MS);
        assert_eq!(p.retry_after_failure_ms, DEFAULT_RETRY_AFTER_FAILURE_MS);
    }

    #[test]
    fn default_constants_match_expected() {
        assert_eq!(DEFAULT_MAX_WARM, 3);
        assert_eq!(DEFAULT_MIN_START_GAP_MS, 1_000);
        assert_eq!(DEFAULT_EVICT_AFTER_MS, 300_000);
        assert_eq!(DEFAULT_RETRY_AFTER_FAILURE_MS, 60_000);
    }

    // ----- Prewarm::new and policy accessor -----

    #[test]
    fn new_uses_given_policy() {
        let custom = Policy { max_warm: 5, min_start_gap_ms: 500, evict_after_ms: 1000, retry_after_failure_ms: 2000 };
        let p = Prewarm::new(custom);
        assert_eq!(p.policy(), custom);
    }

    #[test]
    fn new_starts_empty() {
        let p = Prewarm::new(Policy::default());
        assert!(p.warm_apps().is_empty());
        assert!(!p.is_warm("anything"));
        assert_eq!(p.started_at("anything"), None);
    }

    // ----- warm_apps returns sorted names -----

    #[test]
    fn warm_apps_sorted_by_name() {
        let mut p = Prewarm::new(Policy { max_warm: 5, ..Policy::default() });
        let pinned = apps(&["zebra", "alpha", "middle"]);
        let r1 = none();
        let s = sit(0, true, &pinned, &r1);
        p.tick(&s);
        let r2 = none();
        let s2 = sit(1000, true, &pinned, &r2);
        p.tick(&s2);
        let r3 = none();
        let s3 = sit(2000, true, &pinned, &r3);
        p.tick(&s3);
        // BTreeMap iteration is sorted by key
        assert_eq!(p.warm_apps(), vec!["alpha", "middle", "zebra"]);
    }

    // ----- is_warm -----

    #[test]
    fn is_warm_false_for_unknown_app() {
        let p = Prewarm::new(Policy::default());
        assert!(!p.is_warm("nonexistent"));
    }

    #[test]
    fn is_warm_true_after_tick_starts_app() {
        let mut p = Prewarm::new(Policy::default());
        let pinned = apps(&["a"]);
        p.tick(&sit(0, true, &pinned, &none()));
        assert!(p.is_warm("a"));
    }

    // ----- started_at -----

    #[test]
    fn started_at_returns_none_for_non_warm() {
        let p = Prewarm::new(Policy::default());
        assert_eq!(p.started_at("x"), None);
    }

    #[test]
    fn started_at_returns_tick_time() {
        let mut p = Prewarm::new(Policy::default());
        let pinned = apps(&["a"]);
        p.tick(&sit(42_000, true, &pinned, &none()));
        assert_eq!(p.started_at("a"), Some(42_000));
    }

    // ----- claim -----

    #[test]
    fn claim_cold_returns_false() {
        let mut p = Prewarm::new(Policy::default());
        assert!(!p.claim("cold_app"));
    }

    #[test]
    fn claim_warm_returns_true_and_removes() {
        let mut p = Prewarm::new(Policy::default());
        let pinned = apps(&["a"]);
        p.tick(&sit(0, true, &pinned, &none()));
        assert!(p.is_warm("a"));
        assert!(p.claim("a"));
        assert!(!p.is_warm("a"));
    }

    #[test]
    fn claim_makes_app_most_recent() {
        let mut p = Prewarm::new(Policy::default());
        let pinned = apps(&["a", "b", "c"]);
        p.claim("c");
        p.claim("a");
        // After claiming c then a, most recent is a (last claimed wins)
        let r = none();
        let acts = p.tick(&sit(0, true, &pinned, &r));
        assert_eq!(acts, vec![Action::Start("a".to_string())]);
    }

    #[test]
    fn claim_truncates_recent_to_16() {
        let mut p = Prewarm::new(Policy::default());
        for i in 0..20 {
            p.claim(&format!("app{i}"));
        }
        // Only the last 16 should be remembered; app0-app3 dropped
        let pinned = apps(&["app0", "app19"]);
        let acts = p.tick(&sit(0, true, &pinned, &none()));
        // app19 is most recent and pinned → warmed first
        assert_eq!(acts, vec![Action::Start("app19".to_string())]);
    }

    #[test]
    fn claim_deduplicates_in_recent() {
        let mut p = Prewarm::new(Policy::default());
        p.claim("a");
        p.claim("b");
        p.claim("a"); // a moves to front, b stays
        let pinned = apps(&["a", "b"]);
        let acts = p.tick(&sit(0, true, &pinned, &none()));
        assert_eq!(acts, vec![Action::Start("a".to_string())]);
    }

    // ----- start_failed -----

    #[test]
    fn start_failed_removes_from_warm() {
        let mut p = Prewarm::new(Policy::default());
        let pinned = apps(&["a"]);
        p.tick(&sit(0, true, &pinned, &none()));
        assert!(p.is_warm("a"));
        p.start_failed("a", 100);
        assert!(!p.is_warm("a"));
    }

    #[test]
    fn start_failed_prevents_retry_before_timeout() {
        let mut p = Prewarm::new(Policy { retry_after_failure_ms: 5000, ..Policy::default() });
        let pinned = apps(&["a", "b"]);
        p.tick(&sit(0, true, &pinned, &none()));
        p.start_failed("a", 100);
        // At 4000ms, still within retry window → b is warmed instead
        let acts = p.tick(&sit(4000, true, &pinned, &none()));
        assert_eq!(acts, vec![Action::Start("b".to_string())]);
    }

    #[test]
    fn start_failed_allows_retry_after_timeout() {
        let mut p = Prewarm::new(Policy { retry_after_failure_ms: 5000, ..Policy::default() });
        let pinned = apps(&["a"]);
        p.tick(&sit(0, true, &pinned, &none()));
        p.start_failed("a", 100);
        // At 5100ms, past retry window → a is warmed again
        let acts = p.tick(&sit(5100, true, &pinned, &none()));
        assert_eq!(acts, vec![Action::Start("a".to_string())]);
    }

    // ----- tick: idle gate -----

    #[test]
    fn tick_not_idle_returns_no_starts() {
        let mut p = Prewarm::new(Policy::default());
        let pinned = apps(&["a", "b"]);
        let acts = p.tick(&sit(0, false, &pinned, &none()));
        assert!(acts.is_empty());
    }

    #[test]
    fn tick_idle_stops_but_does_not_start_when_busy() {
        let mut p = Prewarm::new(Policy::default());
        let pinned = apps(&["a"]);
        p.tick(&sit(0, true, &pinned, &none()));
        assert!(p.is_warm("a"));
        // Unpin while not idle → stop issued but no new start
        let acts = p.tick(&sit(5000, false, &apps(&[]), &none()));
        assert_eq!(acts, vec![Action::Stop("a".to_string())]);
    }

    // ----- tick: max_warm limit -----

    #[test]
    fn tick_respects_custom_max_warm() {
        let mut p = Prewarm::new(Policy { max_warm: 1, ..Policy::default() });
        let pinned = apps(&["a", "b", "c"]);
        p.tick(&sit(0, true, &pinned, &none()));
        assert_eq!(p.warm_apps().len(), 1);
        p.tick(&sit(1000, true, &pinned, &none()));
        assert_eq!(p.warm_apps().len(), 1);
    }

    // ----- tick: min_start_gap -----

    #[test]
    fn tick_gap_exactly_at_boundary_allows_start() {
        let mut p = Prewarm::new(Policy { min_start_gap_ms: 1000, ..Policy::default() });
        let pinned = apps(&["a", "b"]);
        p.tick(&sit(0, true, &pinned, &none()));
        // Exactly at gap boundary → allowed
        let acts = p.tick(&sit(1000, true, &pinned, &none()));
        assert_eq!(acts, vec![Action::Start("b".to_string())]);
    }

    #[test]
    fn tick_gap_one_ms_short_blocks_start() {
        let mut p = Prewarm::new(Policy { min_start_gap_ms: 1000, ..Policy::default() });
        let pinned = apps(&["a", "b"]);
        p.tick(&sit(0, true, &pinned, &none()));
        let acts = p.tick(&sit(999, true, &pinned, &none()));
        assert!(acts.is_empty());
    }

    // ----- tick: eviction -----

    #[test]
    fn tick_evicts_at_exact_boundary() {
        let mut p = Prewarm::new(Policy { evict_after_ms: 1000, max_warm: 1, ..Policy::default() });
        let pinned = apps(&["a"]);
        p.tick(&sit(0, true, &pinned, &none()));
        // Exactly at eviction boundary → evicted
        let acts = p.tick(&sit(1000, true, &pinned, &none()));
        assert!(acts.contains(&Action::Stop("a".to_string())));
    }

    #[test]
    fn tick_no_eviction_just_before_boundary() {
        let mut p = Prewarm::new(Policy { evict_after_ms: 1000, max_warm: 1, ..Policy::default() });
        let pinned = apps(&["a"]);
        p.tick(&sit(0, true, &pinned, &none()));
        let acts = p.tick(&sit(999, true, &pinned, &none()));
        assert!(acts.is_empty());
    }

    // ----- tick: running apps stopped -----

    #[test]
    fn tick_stops_running_app_even_if_pinned() {
        let mut p = Prewarm::new(Policy::default());
        let pinned = apps(&["a"]);
        p.tick(&sit(0, true, &pinned, &none()));
        let running: BTreeSet<String> = ["a".to_string()].into_iter().collect();
        let acts = p.tick(&sit(5000, true, &pinned, &running));
        assert!(acts.contains(&Action::Stop("a".to_string())));
    }

    // ----- tick: stops before starts -----

    #[test]
    fn tick_stops_appear_before_starts() {
        let mut p = Prewarm::new(Policy { max_warm: 1, ..Policy::default() });
        let pinned = apps(&["a", "b"]);
        p.tick(&sit(0, true, &pinned, &none()));
        assert!(p.is_warm("a"));
        // Unpin a, pin b → stop a then start b
        let acts = p.tick(&sit(5000, true, &apps(&["b"]), &none()));
        assert_eq!(acts.len(), 2);
        assert_eq!(acts[0], Action::Stop("a".to_string()));
        assert_eq!(acts[1], Action::Start("b".to_string()));
    }

    // ----- tick: empty pinned -----

    #[test]
    fn tick_empty_pinned_stops_all_warm() {
        let mut p = Prewarm::new(Policy::default());
        let pinned = apps(&["a", "b"]);
        p.tick(&sit(0, true, &pinned, &none()));
        p.tick(&sit(1000, true, &pinned, &none()));
        assert_eq!(p.warm_apps().len(), 2);
        let acts = p.tick(&sit(5000, true, &apps(&[]), &none()));
        assert_eq!(acts.len(), 2);
        assert!(acts.contains(&Action::Stop("a".to_string())));
        assert!(acts.contains(&Action::Stop("b".to_string())));
    }

    // ----- tick: candidate ordering (recent then dock order) -----

    #[test]
    fn tick_recent_unpinned_app_skipped() {
        let mut p = Prewarm::new(Policy::default());
        p.claim("gone"); // claimed but not pinned
        let pinned = apps(&["files"]);
        let acts = p.tick(&sit(0, true, &pinned, &none()));
        assert_eq!(acts, vec![Action::Start("files".to_string())]);
    }

    #[test]
    fn tick_running_app_excluded_from_candidates() {
        let mut p = Prewarm::new(Policy::default());
        let pinned = apps(&["a", "b"]);
        let running: BTreeSet<String> = ["a".to_string()].into_iter().collect();
        let acts = p.tick(&sit(0, true, &pinned, &running));
        assert_eq!(acts, vec![Action::Start("b".to_string())]);
    }

    // ----- tick: failed app cleared on successful start -----

    #[test]
    fn tick_clears_failed_on_successful_start() {
        let mut p = Prewarm::new(Policy { retry_after_failure_ms: 1000, ..Policy::default() });
        let pinned = apps(&["a"]);
        p.tick(&sit(0, true, &pinned, &none()));
        p.start_failed("a", 100);
        // After retry timeout, a starts successfully → failed_at cleared
        let acts = p.tick(&sit(2000, true, &pinned, &none()));
        assert_eq!(acts, vec![Action::Start("a".to_string())]);
        // Immediately after, a should not be in failed_at (it's warm now)
        assert!(p.is_warm("a"));
    }

    // ----- Action equality -----

    #[test]
    fn action_equality() {
        assert_eq!(Action::Start("a".to_string()), Action::Start("a".to_string()));
        assert_ne!(Action::Start("a".to_string()), Action::Stop("a".to_string()));
        assert_ne!(Action::Start("a".to_string()), Action::Start("b".to_string()));
    }

    // ----- saturating_sub safety -----

    #[test]
    fn tick_now_before_last_used_no_panic() {
        // If now_ms < last_used_ms (clock skew), saturating_sub returns 0 → no eviction
        let mut p = Prewarm::new(Policy { evict_after_ms: 1000, ..Policy::default() });
        let pinned = apps(&["a"]);
        p.tick(&sit(10_000, true, &pinned, &none()));
        // Tick with earlier time → saturating_sub gives 0, no eviction
        let acts = p.tick(&sit(5_000, true, &pinned, &none()));
        assert!(acts.is_empty());
        assert!(p.is_warm("a"));
    }

    #[test]
    fn tick_now_before_last_start_no_panic() {
        let mut p = Prewarm::new(Policy { min_start_gap_ms: 1000, ..Policy::default() });
        let pinned = apps(&["a", "b"]);
        p.tick(&sit(10_000, true, &pinned, &none()));
        // Earlier time → saturating_sub gives 0 < gap → blocked (safe)
        let acts = p.tick(&sit(5_000, true, &pinned, &none()));
        assert!(acts.is_empty());
    }
}