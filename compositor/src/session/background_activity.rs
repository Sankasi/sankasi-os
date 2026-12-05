//! BL2846: Background activity limits enforced per-app.
//!
//! Apps are suspended after 5 minutes in the background when they have no
//! audio/media/playback activity. Exceptions: messaging apps (push socket),
//! music apps (audio stream active), navigation apps (location active).
//! Suspended apps show a paused icon in the task switcher and the tooltip
//! "Suspended to save battery". Users can whitelist up to 10 apps in
//! Settings > Battery > Background Activity; a warning appears at the limit.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// Time an app must be in the background before suspension is considered.
pub const BACKGROUND_SUSPEND_TIMEOUT: Duration = Duration::from_secs(300); // 5 minutes

/// Maximum number of apps a user can whitelist from background suspension.
pub const MAX_WHITELIST_SIZE: usize = 10;

/// Tooltip shown on suspended apps in the task switcher.
pub const SUSPENDED_TOOLTIP: &str = "Suspended to save battery";

/// Why an app is exempt from background suspension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exemption {
    /// App has an active audio or media playback stream.
    AudioMedia,
    /// App has an active push/messaging socket.
    Messaging,
    /// App has active location/navigation usage.
    Navigation,
    /// User explicitly whitelisted this app.
    Whitelisted,
}

/// Per-app background activity state tracked by the compositor.
#[derive(Clone, Debug)]
pub struct AppBackgroundState {
    /// When this app last had a focused window.
    pub last_focused: Option<Instant>,
    /// Whether the app is currently suspended.
    pub suspended: bool,
    /// Active exemption keeping the app alive, if any.
    pub exemption: Option<Exemption>,
}

impl AppBackgroundState {
    fn new() -> Self {
        Self {
            last_focused: None,
            suspended: false,
            exemption: None,
        }
    }
}

/// Manages per-app background activity limits and suspension.
#[derive(Clone, Debug)]
pub struct BackgroundActivityManager {
    /// Per-app-id background state.
    apps: HashMap<String, AppBackgroundState>,
    /// User-whitelisted app ids (persisted via desktop.json).
    whitelist: HashSet<String>,
    /// BL2846: whether the user's desktop.json whitelist has been loaded into `whitelist`.
    seeded: bool,
}

impl BackgroundActivityManager {
    pub fn new() -> Self {
        Self {
            apps: HashMap::new(),
            whitelist: HashSet::new(),
            seeded: false,
        }
    }

    /// BL2846: whether the user's persisted whitelist has already been loaded.
    pub fn whitelist_seeded(&self) -> bool {
        self.seeded
    }

    /// BL2846: mark the persisted whitelist as loaded (after seeding from desktop.json).
    pub fn mark_whitelist_seeded(&mut self) {
        self.seeded = true;
    }

    /// Record that `app_id` received focus at `now`. Resets its suspend timer. (The clock is the caller's, like `tick`'s, so a test can move it.)
    pub fn record_focus(&mut self, app_id: &str, now: Instant) {
        let state = self.apps.entry(app_id.to_string()).or_insert_with(AppBackgroundState::new);
        state.last_focused = Some(now);
        state.suspended = false;
    }

    /// Mark `app_id` as having an active exemption of the given kind.
    pub fn set_exemption(&mut self, app_id: &str, exemption: Exemption) {
        let state = self.apps.entry(app_id.to_string()).or_insert_with(AppBackgroundState::new);
        state.exemption = Some(exemption);
        state.suspended = false;
    }

    /// Clear any exemption for `app_id`.
    pub fn clear_exemption(&mut self, app_id: &str) {
        if let Some(state) = self.apps.get_mut(app_id) {
            state.exemption = None;
        }
    }

    /// Add `app_id` to the user whitelist. Returns `false` if the limit is reached.
    pub fn whitelist_add(&mut self, app_id: &str) -> bool {
        if self.whitelist.len() >= MAX_WHITELIST_SIZE && !self.whitelist.contains(app_id) {
            return false;
        }
        self.whitelist.insert(app_id.to_string());
        // If already tracked, un-suspend it.
        if let Some(state) = self.apps.get_mut(app_id) {
            state.suspended = false;
            state.exemption = Some(Exemption::Whitelisted);
        }
        true
    }

    /// Remove `app_id` from the user whitelist.
    pub fn whitelist_remove(&mut self, app_id: &str) {
        self.whitelist.remove(app_id);
        if let Some(state) = self.apps.get_mut(app_id) {
            if state.exemption == Some(Exemption::Whitelisted) {
                state.exemption = None;
            }
        }
    }

    /// Whether `app_id` is in the user whitelist.
    pub fn is_whitelisted(&self, app_id: &str) -> bool {
        self.whitelist.contains(app_id)
    }

    /// Current whitelist size.
    pub fn whitelist_len(&self) -> usize {
        self.whitelist.len()
    }

    /// Whether the whitelist is at capacity.
    pub fn whitelist_at_limit(&self) -> bool {
        self.whitelist.len() >= MAX_WHITELIST_SIZE
    }

    /// Tick the manager: suspend eligible apps that have been backgrounded
    /// longer than `BACKGROUND_SUSPEND_TIMEOUT` with no exemption.
    pub fn tick(&mut self, now: Instant) {
        for (app_id, state) in self.apps.iter_mut() {
            if state.suspended {
                continue;
            }
            // Whitelisted apps get their exemption set automatically.
            if self.whitelist.contains(app_id.as_str()) {
                state.exemption = Some(Exemption::Whitelisted);
                continue;
            }
            if state.exemption.is_some() {
                continue;
            }
            if let Some(last) = state.last_focused {
                if now.duration_since(last) >= BACKGROUND_SUSPEND_TIMEOUT {
                    state.suspended = true;
                }
            }
        }
    }

    /// Whether `app_id` is currently suspended.
    pub fn is_suspended(&self, app_id: &str) -> bool {
        self.apps.get(app_id).map_or(false, |s| s.suspended)
    }

    /// The tooltip to show for `app_id` in the task switcher, if suspended.
    pub fn switcher_tooltip(&self, app_id: &str) -> Option<&'static str> {
        if self.is_suspended(app_id) {
            Some(SUSPENDED_TOOLTIP)
        } else {
            None
        }
    }

    /// Resume a suspended app (e.g. user selected it in the switcher).
    pub fn resume(&mut self, app_id: &str, now: Instant) {
        if let Some(state) = self.apps.get_mut(app_id) {
            state.suspended = false;
            state.last_focused = Some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl2846_app_suspended_after_5_min_background() {
        let mut mgr = BackgroundActivityManager::new();
        let fake_now = Instant::now();
        mgr.record_focus("com.example.app", fake_now);
        // Override last_focused to simulate 6 minutes ago.
        let past = fake_now - Duration::from_secs(360);
        mgr.apps.get_mut("com.example.app").unwrap().last_focused = Some(past);
        mgr.tick(fake_now);
        assert!(mgr.is_suspended("com.example.app"), "app must be suspended after 5 min background");
        assert_eq!(mgr.switcher_tooltip("com.example.app"), Some(SUSPENDED_TOOLTIP));
    }

    #[test]
    fn bl2846_audio_exemption_prevents_suspension() {
        let mut mgr = BackgroundActivityManager::new();
        let fake_now = Instant::now();
        mgr.record_focus("com.music.app", fake_now);
        mgr.set_exemption("com.music.app", Exemption::AudioMedia);
        let past = fake_now - Duration::from_secs(600);
        mgr.apps.get_mut("com.music.app").unwrap().last_focused = Some(past);
        mgr.tick(fake_now);
        assert!(!mgr.is_suspended("com.music.app"), "audio app must not be suspended");
    }

    #[test]
    fn bl2846_messaging_exemption_prevents_suspension() {
        let mut mgr = BackgroundActivityManager::new();
        let fake_now = Instant::now();
        mgr.record_focus("com.chat.app", fake_now);
        mgr.set_exemption("com.chat.app", Exemption::Messaging);
        let past = fake_now - Duration::from_secs(600);
        mgr.apps.get_mut("com.chat.app").unwrap().last_focused = Some(past);
        mgr.tick(fake_now);
        assert!(!mgr.is_suspended("com.chat.app"));
    }

    #[test]
    fn bl2846_navigation_exemption_prevents_suspension() {
        let mut mgr = BackgroundActivityManager::new();
        let fake_now = Instant::now();
        mgr.record_focus("com.maps.app", fake_now);
        mgr.set_exemption("com.maps.app", Exemption::Navigation);
        let past = fake_now - Duration::from_secs(600);
        mgr.apps.get_mut("com.maps.app").unwrap().last_focused = Some(past);
        mgr.tick(fake_now);
        assert!(!mgr.is_suspended("com.maps.app"));
    }

    #[test]
    fn bl2846_whitelist_prevents_suspension() {
        let mut mgr = BackgroundActivityManager::new();
        let fake_now = Instant::now();
        mgr.record_focus("com.user.app", fake_now);
        assert!(mgr.whitelist_add("com.user.app"));
        let past = fake_now - Duration::from_secs(600);
        mgr.apps.get_mut("com.user.app").unwrap().last_focused = Some(past);
        mgr.tick(fake_now);
        assert!(!mgr.is_suspended("com.user.app"), "whitelisted app must not be suspended");
    }

    #[test]
    fn bl2846_whitelist_limited_to_10_apps() {
        let mut mgr = BackgroundActivityManager::new();
        for i in 0..MAX_WHITELIST_SIZE {
            assert!(mgr.whitelist_add(&format!("app{i}")), "app{i} should be accepted");
        }
        assert!(mgr.whitelist_at_limit());
        assert!(!mgr.whitelist_add("overflow"), "11th app must be rejected");
        assert_eq!(mgr.whitelist_len(), MAX_WHITELIST_SIZE);
    }

    #[test]
    fn bl2846_resume_clears_suspension() {
        let mut mgr = BackgroundActivityManager::new();
        let fake_now = Instant::now();
        mgr.record_focus("com.example.app", fake_now);
        let past = fake_now - Duration::from_secs(360);
        mgr.apps.get_mut("com.example.app").unwrap().last_focused = Some(past);
        mgr.tick(fake_now);
        assert!(mgr.is_suspended("com.example.app"));
        mgr.resume("com.example.app", fake_now);
        assert!(!mgr.is_suspended("com.example.app"), "resume must clear suspension");
    }

    #[test]
    fn bl2846_focus_resets_suspend_timer() {
        let mut mgr = BackgroundActivityManager::new();
        let fake_now = Instant::now();
        mgr.record_focus("com.example.app", fake_now);
        // Simulate 4 minutes passing — not yet suspended.
        let t1 = fake_now + Duration::from_secs(240);
        mgr.tick(t1);
        assert!(!mgr.is_suspended("com.example.app"));
        // Re-focus resets the timer.
        mgr.record_focus("com.example.app", t1);
        // Another 4 minutes — still not suspended because timer was reset.
        let t2 = t1 + Duration::from_secs(240);
        mgr.tick(t2);
        assert!(!mgr.is_suspended("com.example.app"), "focus must reset the suspend timer");
    }

    #[test]
    fn bl2846_clear_exemption_allows_suspension() {
        let mut mgr = BackgroundActivityManager::new();
        let fake_now = Instant::now();
        mgr.record_focus("com.music.app", fake_now);
        mgr.set_exemption("com.music.app", Exemption::AudioMedia);
        let past = fake_now - Duration::from_secs(600);
        mgr.apps.get_mut("com.music.app").unwrap().last_focused = Some(past);
        mgr.tick(fake_now);
        assert!(!mgr.is_suspended("com.music.app"));
        mgr.clear_exemption("com.music.app");
        mgr.tick(fake_now);
        assert!(mgr.is_suspended("com.music.app"), "clearing exemption must allow suspension");
    }

    #[test]
    fn bl2846_whitelist_remove_allows_suspension() {
        let mut mgr = BackgroundActivityManager::new();
        let fake_now = Instant::now();
        mgr.record_focus("com.user.app", fake_now);
        mgr.whitelist_add("com.user.app");
        let past = fake_now - Duration::from_secs(600);
        mgr.apps.get_mut("com.user.app").unwrap().last_focused = Some(past);
        mgr.tick(fake_now);
        assert!(!mgr.is_suspended("com.user.app"));
        mgr.whitelist_remove("com.user.app");
        mgr.tick(fake_now);
        assert!(mgr.is_suspended("com.user.app"), "removing from whitelist must allow suspension");
    }

    #[test]
    fn bl2846_unknown_app_not_suspended() {
        let mgr = BackgroundActivityManager::new();
        assert!(!mgr.is_suspended("com.unknown.app"), "never-seen app must not be suspended");
        assert_eq!(mgr.switcher_tooltip("com.unknown.app"), None);
    }

    #[test]
    fn bl2846_constants_are_correct() {
        assert_eq!(BACKGROUND_SUSPEND_TIMEOUT, Duration::from_secs(300));
        assert_eq!(MAX_WHITELIST_SIZE, 10);
        assert_eq!(SUSPENDED_TOOLTIP, "Suspended to save battery");
    }
}