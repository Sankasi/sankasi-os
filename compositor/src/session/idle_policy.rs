//! Idle policy manager for compositor-level idle detection, inhibition and DPMS (row 871).
//!
//! Tracks user activity via input events, manages idle inhibitors from
//! ext-idle-inhibit-v1, and drives DPMS state transitions. Headless-testable
//! via configurable timeouts and synthetic activity injection.
//!
//! ## Contract
//! - Owns: idle timer, inhibitor set, DPMS state machine, lid/battery policy.
//! - Receives: input activity signals, inhibitor add/remove, lid/battery events.
//! - Emits: idle state transitions, DPMS commands, lock requests.
//! - Must NOT: render lock UI, perform PAM auth, call DRM ioctls directly.

use std::collections::HashSet;
use std::time::{Duration, Instant};

/// Unique identifier for an idle inhibitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InhibitorId(pub u64);

/// Current idle state of the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleState {
    /// User is active; idle timer is resetting.
    Active,
    /// User has been idle for the given duration.
    Idle(Duration),
    /// Session is locked (lock screen visible).
    Locked,
    /// Display is off via DPMS.
    DisplayOff,
}

/// DPMS power state for an output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DpmsState {
    /// Display fully on.
    On,
    /// Standby (low power, quick wake).
    Standby,
    /// Suspend (deeper power saving).
    Suspend,
    /// Display fully off.
    Off,
}

impl DpmsState {
    /// Whether this state represents a powered-off display.
    pub fn is_off(self) -> bool {
        matches!(self, DpmsState::Off | DpmsState::Suspend)
    }
}

/// Lid close action configured by the user.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum LidCloseAction {
    /// Lock then suspend.
    #[default]
    Suspend,
    /// Lock only; display stays on briefly then DPMS off.
    Lock,
    /// No action (external monitor use case).
    Nothing,
    /// Lock then graceful shutdown.
    Shutdown,
}

/// Power source for policy selection.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum PowerSource {
    /// Plugged in to AC adapter.
    #[default]
    Ac,
    /// Running on battery.
    Battery,
}

/// Per-power-source idle/DPMS timeouts.
#[derive(Debug, Clone)]
pub struct PowerPolicy {
    /// Seconds of inactivity before entering idle state.
    pub idle_timeout: Duration,
    /// Seconds after idle before auto-locking.
    pub lock_after_idle: Duration,
    /// Seconds after idle before DPMS off.
    pub dpms_after_idle: Duration,
    /// Action on lid close.
    pub lid_close_action: LidCloseAction,
}

impl Default for PowerPolicy {
    fn default() -> Self {
        Self {
            idle_timeout: Duration::from_secs(300),
            lock_after_idle: Duration::from_secs(60),
            dpms_after_idle: Duration::from_secs(600),
            lid_close_action: LidCloseAction::default(),
        }
    }
}

/// Configuration for the idle policy manager.
#[derive(Debug, Clone)]
pub struct IdlePolicyConfig {
    /// Policy when on AC power.
    pub ac: PowerPolicy,
    /// Policy when on battery.
    pub battery: PowerPolicy,
    /// Whether auto-lock is enabled.
    pub auto_lock_enabled: bool,
    /// Whether to lock before suspend.
    pub lock_on_suspend: bool,
}

impl Default for IdlePolicyConfig {
    fn default() -> Self {
        Self {
            ac: PowerPolicy {
                idle_timeout: Duration::from_secs(300),
                lock_after_idle: Duration::from_secs(60),
                dpms_after_idle: Duration::from_secs(600),
                lid_close_action: LidCloseAction::Suspend,
            },
            battery: PowerPolicy {
                idle_timeout: Duration::from_secs(180),
                lock_after_idle: Duration::from_secs(30),
                dpms_after_idle: Duration::from_secs(300),
                lid_close_action: LidCloseAction::Suspend,
            },
            auto_lock_enabled: true,
            lock_on_suspend: true,
        }
    }
}

/// Events emitted by the idle policy manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdleEvent {
    /// Session transitioned to idle.
    BecameIdle(Duration),
    /// Session became active again.
    BecameActive,
    /// Auto-lock should engage.
    RequestLock,
    /// DPMS state should change.
    DpmsChange(DpmsState),
    /// Lid close action requested.
    LidAction(LidCloseAction),
}

/// Manages idle detection, inhibitors, DPMS state and lock triggers (row 871).
pub struct IdlePolicyManager {
    /// Last time user activity was recorded.
    last_activity: Instant,
    /// BL2158: a test's own "now" (None in production: the real clock), so an idle episode is measured exactly, not by how long a
    /// loaded machine took to wake from a sleep.
    clock: Option<Instant>,
    /// Current idle state.
    idle_state: IdleState,
    /// Current DPMS state.
    dpms_state: DpmsState,
    /// Active idle inhibitors.
    inhibitors: HashSet<InhibitorId>,
    /// Next inhibitor ID to assign.
    next_inhibitor_id: u64,
    /// Whether lid is currently closed.
    lid_closed: bool,
    /// Current power source.
    power_source: PowerSource,
    /// Configuration.
    config: IdlePolicyConfig,
    /// Pending events to drain.
    pending_events: Vec<IdleEvent>,
    /// Whether we have already emitted a lock request for this idle episode.
    lock_requested_this_episode: bool,
    /// Whether we have already emitted a DPMS off for this idle episode.
    dpms_off_this_episode: bool,
    /// Saved brightness per output for DPMS restore (output_id -> brightness %).
    saved_brightness: Vec<(u32, u32)>,
}

impl IdlePolicyManager {
    /// Create a new idle policy manager with default config.
    pub fn new() -> Self {
        Self::with_config(IdlePolicyConfig::default())
    }

    /// Create a new idle policy manager with specific config.
    pub fn with_config(config: IdlePolicyConfig) -> Self {
        Self {
            last_activity: Instant::now(),
            clock: None,
            idle_state: IdleState::Active,
            dpms_state: DpmsState::On,
            inhibitors: HashSet::new(),
            next_inhibitor_id: 1,
            lid_closed: false,
            power_source: PowerSource::default(),
            config,
            pending_events: Vec::new(),
            lock_requested_this_episode: false,
            dpms_off_this_episode: false,
            saved_brightness: Vec::new(),
        }
    }

    pub(crate) fn now(&self) -> Instant {
        self.clock.unwrap_or_else(Instant::now)
    }

    /// Tests: take time from `now` instead of the real clock (None: back to the real one).
    #[cfg(test)]
    pub fn set_clock(&mut self, now: Option<Instant>) {
        self.clock = now;
    }

    /// Create a test instance with a fixed "now" reference point.
    #[cfg(test)]
    pub fn new_test(config: IdlePolicyConfig) -> Self {
        Self::with_config(config)
    }

    // ── Activity reporting ──────────────────────────────────────────────

    /// Record user activity (keyboard, pointer, touch, tablet).
    /// Resets idle timer and wakes from DPMS if needed.
    pub fn report_activity(&mut self) {
        self.last_activity = self.now();

        let was_idle = !matches!(self.idle_state, IdleState::Active);

        // Wake from DPMS.
        if self.dpms_state != DpmsState::On {
            self.dpms_state = DpmsState::On;
            self.pending_events
                .push(IdleEvent::DpmsChange(DpmsState::On));
        }

        // Reset idle state.
        if was_idle && !matches!(self.idle_state, IdleState::Locked) {
            self.idle_state = IdleState::Active;
            self.lock_requested_this_episode = false;
            self.dpms_off_this_episode = false;
            self.pending_events.push(IdleEvent::BecameActive);
        }
    }

    /// Check idle timers and emit events. Call periodically (e.g., every second).
    pub fn tick(&mut self) {
        // If inhibited, stay active regardless of timer.
        if !self.inhibitors.is_empty() {
            if !matches!(self.idle_state, IdleState::Active)
                && !matches!(self.idle_state, IdleState::Locked)
            {
                self.idle_state = IdleState::Active;
                self.lock_requested_this_episode = false;
                self.dpms_off_this_episode = false;
                self.pending_events.push(IdleEvent::BecameActive);
            }
            return;
        }

        // Don't tick if locked or display off — those are terminal until wake.
        if matches!(self.idle_state, IdleState::Locked | IdleState::DisplayOff) {
            return;
        }

        let idle_duration = self.now().saturating_duration_since(self.last_activity);
        // Copy policy durations to avoid borrowing self while mutating.
        let idle_timeout = self.current_policy().idle_timeout;
        let lock_after_idle = self.current_policy().lock_after_idle;
        let dpms_after_idle = self.current_policy().dpms_after_idle;
        let auto_lock = self.config.auto_lock_enabled;

        // Transition to idle.
        if matches!(self.idle_state, IdleState::Active) && idle_duration >= idle_timeout {
            self.idle_state = IdleState::Idle(idle_duration);
            self.pending_events
                .push(IdleEvent::BecameIdle(idle_duration));
        }

        // Update idle duration if already idle.
        if let IdleState::Idle(_) = self.idle_state {
            self.idle_state = IdleState::Idle(idle_duration);
        }

        // Auto-lock after idle + lock delay.
        if auto_lock
            && !self.lock_requested_this_episode
            && idle_duration >= idle_timeout + lock_after_idle
        {
            self.lock_requested_this_episode = true;
            self.pending_events.push(IdleEvent::RequestLock);
        }

        // DPMS off after idle + dpms delay.
        if !self.dpms_off_this_episode && idle_duration >= idle_timeout + dpms_after_idle {
            self.dpms_off_this_episode = true;
            self.dpms_state = DpmsState::Off;
            self.idle_state = IdleState::DisplayOff;
            self.pending_events
                .push(IdleEvent::DpmsChange(DpmsState::Off));
        }
    }

    // ── Lock-after (Settings > Security) ────────────────────────────────

    /// Set how long the person may be idle before the session locks: `None` turns auto-lock off. The lock comes at exactly
    /// this much input idle time (the idle step and the lock delay are folded into one threshold); DPMS is left to its own
    /// owner (it is pushed out of reach here). Applied live: a change moves the threshold of the idle episode in progress.
    pub fn set_lock_after(&mut self, after: Option<Duration>) {
        let far = Duration::from_secs(u32::MAX as u64);
        for p in [&mut self.config.ac, &mut self.config.battery] {
            p.idle_timeout = after.unwrap_or(far);
            p.lock_after_idle = Duration::ZERO;
            p.dpms_after_idle = far;
        }
        self.config.auto_lock_enabled = after.is_some();
    }

    /// BL33: set the DPMS timeout (seconds of idle before display off) on both
    /// AC and battery policies. Zero disables DPMS.
    pub fn set_dpms_timeout(&mut self, secs: u64) {
        let dpms = if secs == 0 {
            Duration::from_secs(u32::MAX as u64)
        } else {
            Duration::from_secs(secs)
        };
        for p in [&mut self.config.ac, &mut self.config.battery] {
            p.dpms_after_idle = dpms;
        }
    }

    /// How long until the lock is due, `None` when auto-lock is off, already requested, or the session is locked.
    /// The event loop sleeps no longer than this, so the lock comes on time without polling.
    pub fn until_lock(&self) -> Option<Duration> {
        if !self.config.auto_lock_enabled
            || self.lock_requested_this_episode
            || self.idle_state == IdleState::Locked
            || !self.inhibitors.is_empty()
        {
            return None;
        }
        let p = self.current_policy();
        Some((p.idle_timeout + p.lock_after_idle).saturating_sub(self.now().saturating_duration_since(self.last_activity)))
    }

    // ── Inhibitor management ────────────────────────────────────────────

    /// Add an idle inhibitor (e.g., from ext-idle-inhibit-v1). Returns its ID.
    pub fn add_inhibitor(&mut self) -> InhibitorId {
        let id = InhibitorId(self.next_inhibitor_id);
        self.next_inhibitor_id += 1;
        self.inhibitors.insert(id);
        // Adding an inhibitor counts as activity.
        self.report_activity();
        id
    }

    /// Remove an idle inhibitor by ID.
    pub fn remove_inhibitor(&mut self, id: InhibitorId) -> bool {
        self.inhibitors.remove(&id)
    }

    /// Number of active inhibitors.
    pub fn inhibitor_count(&self) -> usize {
        self.inhibitors.len()
    }

    /// Check if any inhibitors are active.
    pub fn is_inhibited(&self) -> bool {
        !self.inhibitors.is_empty()
    }

    // ── Lid and power ───────────────────────────────────────────────────

    /// Report lid close/open event.
    pub fn set_lid_state(&mut self, closed: bool) {
        let was_closed = self.lid_closed;
        self.lid_closed = closed;

        if closed && !was_closed {
            let action = self.current_policy().lid_close_action;
            if action != LidCloseAction::Nothing {
                self.pending_events.push(IdleEvent::LidAction(action));
            }
        } else if !closed && was_closed {
            // Lid open wakes from DPMS.
            if self.dpms_state != DpmsState::On {
                self.dpms_state = DpmsState::On;
                self.pending_events
                    .push(IdleEvent::DpmsChange(DpmsState::On));
            }
            self.report_activity();
        }
    }

    /// Set the current power source (AC or battery).
    pub fn set_power_source(&mut self, source: PowerSource) {
        self.power_source = source;
    }

    /// Get the current power source.
    pub fn power_source(&self) -> PowerSource {
        self.power_source
    }

    /// Whether the lid is currently closed.
    pub fn is_lid_closed(&self) -> bool {
        self.lid_closed
    }

    // ── Session lock integration ────────────────────────────────────────

    /// Notify that the session has been locked.
    pub fn session_locked(&mut self) {
        self.idle_state = IdleState::Locked;
    }

    /// Notify that the session has been unlocked.
    pub fn session_unlocked(&mut self) {
        self.idle_state = IdleState::Active;
        self.lock_requested_this_episode = false;
        self.dpms_off_this_episode = false;
        self.report_activity();
    }

    // ── DPMS ────────────────────────────────────────────────────────────

    /// Get the current DPMS state.
    pub fn dpms_state(&self) -> DpmsState {
        self.dpms_state
    }

    /// Force a DPMS state (e.g., from manual settings toggle).
    pub fn force_dpms(&mut self, state: DpmsState) {
        self.dpms_state = state;
        if state == DpmsState::On {
            self.idle_state = IdleState::Active;
            self.dpms_off_this_episode = false;
        } else {
            self.idle_state = IdleState::DisplayOff;
        }
        self.pending_events.push(IdleEvent::DpmsChange(state));
    }

    /// Save brightness for an output before DPMS off.
    pub fn save_brightness(&mut self, output_id: u32, brightness_pct: u32) {
        // Update existing or insert new.
        if let Some(entry) = self
            .saved_brightness
            .iter_mut()
            .find(|(id, _)| *id == output_id)
        {
            entry.1 = brightness_pct;
        } else {
            self.saved_brightness.push((output_id, brightness_pct));
        }
    }

    /// Get saved brightness for an output (for DPMS restore).
    pub fn get_saved_brightness(&self, output_id: u32) -> Option<u32> {
        self.saved_brightness
            .iter()
            .find(|(id, _)| *id == output_id)
            .map(|(_, b)| *b)
    }

    // ── State queries ───────────────────────────────────────────────────

    /// Get the current idle state.
    pub fn idle_state(&self) -> IdleState {
        self.idle_state
    }

    /// Time since last activity.
    pub fn idle_duration(&self) -> Duration {
        self.now().saturating_duration_since(self.last_activity)
    }

    /// Get the active policy based on current power source.
    pub fn current_policy(&self) -> &PowerPolicy {
        match self.power_source {
            PowerSource::Ac => &self.config.ac,
            PowerSource::Battery => &self.config.battery,
        }
    }

    /// Drain pending events.
    pub fn drain_events(&mut self) -> Vec<IdleEvent> {
        std::mem::take(&mut self.pending_events)
    }

    /// Get the configuration (for inspection/testing).
    pub fn config(&self) -> &IdlePolicyConfig {
        &self.config
    }

    // ── BL59: Monitor sleep/wake recovery ───────────────────────────────

    /// Handle monitor reconnection or wake from DPMS sleep/power-cycle.
    /// Restores the session to a usable state without requiring a compositor restart:
    /// - Wakes DPMS to On
    /// - Resets idle episode flags so timers start fresh
    /// - Emits DpmsChange(On) and BecameActive events
    /// - Preserves lock state (if locked before sleep, stays locked)
    /// - Clears saved brightness cache (outputs will report new brightness on hotplug)
    ///
    /// This is called by the KMS backend when a connector transitions from
    /// disconnected/sleeping back to connected/active, or when the compositor
    /// receives a DRM hotplug event after the monitor was powered off externally.
    pub fn monitor_reconnected(&mut self) {
        // Remember whether we were locked BEFORE changing any state, since
        // force_dpms and other transitions may overwrite idle_state.
        let was_locked = matches!(self.idle_state, IdleState::Locked);

        // Always wake DPMS regardless of prior state.
        let was_off = self.dpms_state != DpmsState::On;
        self.dpms_state = DpmsState::On;

        if was_off {
            self.pending_events
                .push(IdleEvent::DpmsChange(DpmsState::On));
        }

        if was_locked {
            // Locked state is preserved — the user must still authenticate.
            // Restore Locked in case force_dpms or another path overwrote it.
            self.idle_state = IdleState::Locked;
            self.lock_requested_this_episode = false;
            self.dpms_off_this_episode = false;
        } else if matches!(self.idle_state, IdleState::DisplayOff | IdleState::Idle(_)) {
            // Was idle or display-off: transition to Active on monitor wake.
            self.idle_state = IdleState::Active;
            self.lock_requested_this_episode = false;
            self.dpms_off_this_episode = false;
            self.pending_events.push(IdleEvent::BecameActive);
        }

        // Reset activity timestamp so idle timers start fresh after wake.
        self.last_activity = self.now();

        // Clear saved brightness — outputs will report current brightness on hotplug.
        self.saved_brightness.clear();
    }

    /// Whether the session survived a monitor sleep/wake cycle without restart.
    /// Returns true when DPMS is On and the session is in a usable state
    /// (Active or Locked — both are valid post-wake states).
    pub fn is_session_alive_after_wake(&self) -> bool {
        self.dpms_state == DpmsState::On
            && matches!(
                self.idle_state,
                IdleState::Active | IdleState::Locked
            )
    }
}

impl Default for IdlePolicyManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn short_config() -> IdlePolicyConfig {
        IdlePolicyConfig {
            ac: PowerPolicy {
                idle_timeout: Duration::from_millis(100),
                lock_after_idle: Duration::from_millis(50),
                dpms_after_idle: Duration::from_millis(200),
                lid_close_action: LidCloseAction::Suspend,
            },
            battery: PowerPolicy {
                idle_timeout: Duration::from_millis(80),
                lock_after_idle: Duration::from_millis(40),
                dpms_after_idle: Duration::from_millis(150),
                lid_close_action: LidCloseAction::Lock,
            },
            auto_lock_enabled: true,
            lock_on_suspend: true,
        }
    }

    #[test]
    fn starts_active() {
        let mgr = IdlePolicyManager::new();
        assert_eq!(mgr.idle_state(), IdleState::Active);
        assert_eq!(mgr.dpms_state(), DpmsState::On);
        assert!(!mgr.is_inhibited());
    }

    #[test]
    fn report_activity_resets_idle() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        std::thread::sleep(Duration::from_millis(120));
        mgr.tick();
        assert!(matches!(mgr.idle_state(), IdleState::Idle(_)));

        mgr.report_activity();
        assert_eq!(mgr.idle_state(), IdleState::Active);
    }

    #[test]
    fn tick_transitions_to_idle_after_timeout() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        std::thread::sleep(Duration::from_millis(120));
        mgr.tick();
        assert!(matches!(mgr.idle_state(), IdleState::Idle(_)));

        let events = mgr.drain_events();
        assert!(events.iter().any(|e| matches!(e, IdleEvent::BecameIdle(_))));
    }

    #[test]
    fn tick_requests_lock_after_idle_plus_delay() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        // Wait for idle_timeout (100ms) + lock_after_idle (50ms) + margin.
        std::thread::sleep(Duration::from_millis(180));
        mgr.tick();

        let events = mgr.drain_events();
        assert!(events.contains(&IdleEvent::RequestLock));
    }

    #[test]
    fn tick_dpms_off_after_idle_plus_dpms_delay() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        // Wait for idle_timeout (100ms) + dpms_after_idle (200ms) + margin.
        std::thread::sleep(Duration::from_millis(320));
        mgr.tick();

        assert_eq!(mgr.dpms_state(), DpmsState::Off);
        assert_eq!(mgr.idle_state(), IdleState::DisplayOff);

        let events = mgr.drain_events();
        assert!(events.contains(&IdleEvent::DpmsChange(DpmsState::Off)));
    }

    #[test]
    fn inhibitor_prevents_idle_transition() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        let inh = mgr.add_inhibitor();
        assert!(mgr.is_inhibited());

        std::thread::sleep(Duration::from_millis(150));
        mgr.tick();
        assert_eq!(mgr.idle_state(), IdleState::Active);

        mgr.remove_inhibitor(inh);
        assert!(!mgr.is_inhibited());
    }

    #[test]
    fn removing_last_inhibitor_allows_idle() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        let inh = mgr.add_inhibitor();
        std::thread::sleep(Duration::from_millis(150));
        mgr.tick();
        assert_eq!(mgr.idle_state(), IdleState::Active);

        mgr.remove_inhibitor(inh);
        // Now sleep past timeout again.
        std::thread::sleep(Duration::from_millis(120));
        mgr.tick();
        assert!(matches!(mgr.idle_state(), IdleState::Idle(_)));
    }

    #[test]
    fn multiple_inhibitors_tracked() {
        let mut mgr = IdlePolicyManager::new();
        let a = mgr.add_inhibitor();
        let b = mgr.add_inhibitor();
        assert_eq!(mgr.inhibitor_count(), 2);

        mgr.remove_inhibitor(a);
        assert_eq!(mgr.inhibitor_count(), 1);
        assert!(mgr.is_inhibited());

        mgr.remove_inhibitor(b);
        assert_eq!(mgr.inhibitor_count(), 0);
        assert!(!mgr.is_inhibited());
    }

    #[test]
    fn activity_wakes_from_dpms() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        mgr.force_dpms(DpmsState::Off);
        assert_eq!(mgr.dpms_state(), DpmsState::Off);

        mgr.report_activity();
        assert_eq!(mgr.dpms_state(), DpmsState::On);
        assert_eq!(mgr.idle_state(), IdleState::Active);
    }

    #[test]
    fn lid_close_emits_action_event() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        mgr.set_lid_state(true);
        assert!(mgr.is_lid_closed());

        let events = mgr.drain_events();
        assert!(events.contains(&IdleEvent::LidAction(LidCloseAction::Suspend)));
    }

    #[test]
    fn lid_open_wakes_dpms() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        mgr.set_lid_state(true);
        mgr.force_dpms(DpmsState::Off);
        mgr.drain_events(); // Clear lid events.

        mgr.set_lid_state(false);
        assert!(!mgr.is_lid_closed());
        assert_eq!(mgr.dpms_state(), DpmsState::On);
    }

    #[test]
    fn battery_policy_has_shorter_timeouts() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        assert_eq!(
            mgr.current_policy().idle_timeout,
            Duration::from_millis(100)
        );

        mgr.set_power_source(PowerSource::Battery);
        assert_eq!(mgr.current_policy().idle_timeout, Duration::from_millis(80));
    }

    #[test]
    fn session_lock_unlock_cycle() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        mgr.session_locked();
        assert_eq!(mgr.idle_state(), IdleState::Locked);

        // Tick while locked should not change state.
        std::thread::sleep(Duration::from_millis(200));
        mgr.tick();
        assert_eq!(mgr.idle_state(), IdleState::Locked);

        mgr.session_unlocked();
        assert_eq!(mgr.idle_state(), IdleState::Active);
    }

    #[test]
    fn dpms_state_is_off_check() {
        assert!(!DpmsState::On.is_off());
        assert!(!DpmsState::Standby.is_off());
        assert!(DpmsState::Suspend.is_off());
        assert!(DpmsState::Off.is_off());
    }

    #[test]
    fn save_and_restore_brightness() {
        let mut mgr = IdlePolicyManager::new();
        mgr.save_brightness(1, 80);
        mgr.save_brightness(2, 60);
        assert_eq!(mgr.get_saved_brightness(1), Some(80));
        assert_eq!(mgr.get_saved_brightness(2), Some(60));
        assert_eq!(mgr.get_saved_brightness(99), None);

        // Update existing.
        mgr.save_brightness(1, 50);
        assert_eq!(mgr.get_saved_brightness(1), Some(50));
    }

    #[test]
    fn force_dpms_emits_event() {
        let mut mgr = IdlePolicyManager::new();
        mgr.force_dpms(DpmsState::Standby);
        assert_eq!(mgr.dpms_state(), DpmsState::Standby);

        let events = mgr.drain_events();
        assert!(events.contains(&IdleEvent::DpmsChange(DpmsState::Standby)));
    }

    #[test]
    fn no_duplicate_lock_request_in_same_episode() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        std::thread::sleep(Duration::from_millis(200));
        mgr.tick();
        let events = mgr.drain_events();
        let lock_count = events
            .iter()
            .filter(|e| **e == IdleEvent::RequestLock)
            .count();
        assert_eq!(lock_count, 1);

        // Tick again — should not emit another lock request.
        std::thread::sleep(Duration::from_millis(50));
        mgr.tick();
        let events = mgr.drain_events();
        let lock_count = events
            .iter()
            .filter(|e| **e == IdleEvent::RequestLock)
            .count();
        assert_eq!(lock_count, 0);
    }

    #[test]
    fn activity_resets_lock_request_flag() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        std::thread::sleep(Duration::from_millis(200));
        mgr.tick();
        mgr.drain_events();

        // Activity resets the episode.
        mgr.report_activity();
        std::thread::sleep(Duration::from_millis(200));
        mgr.tick();
        let events = mgr.drain_events();
        assert!(events.contains(&IdleEvent::RequestLock));
    }

    #[test]
    fn auto_lock_disabled_skips_lock_request() {
        let mut config = short_config();
        config.auto_lock_enabled = false;
        let mut mgr = IdlePolicyManager::with_config(config);

        std::thread::sleep(Duration::from_millis(200));
        mgr.tick();
        let events = mgr.drain_events();
        assert!(!events.contains(&IdleEvent::RequestLock));
    }

    #[test]
    fn lid_nothing_action_emits_no_event() {
        let mut config = short_config();
        config.ac.lid_close_action = LidCloseAction::Nothing;
        let mut mgr = IdlePolicyManager::with_config(config);

        mgr.set_lid_state(true);
        let events = mgr.drain_events();
        assert!(!events.iter().any(|e| matches!(e, IdleEvent::LidAction(_))));
    }

    #[test]
    fn default_config_values() {
        let config = IdlePolicyConfig::default();
        assert_eq!(config.ac.idle_timeout, Duration::from_secs(300));
        assert_eq!(config.battery.idle_timeout, Duration::from_secs(180));
        assert!(config.auto_lock_enabled);
        assert!(config.lock_on_suspend);
    }

    // --- BL59: Monitor sleep/wake recovery tests ---

    #[test]
    fn bl59_monitor_reconnected_wakes_from_dpms_off() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        mgr.force_dpms(DpmsState::Off);
        assert_eq!(mgr.dpms_state(), DpmsState::Off);
        assert_eq!(mgr.idle_state(), IdleState::DisplayOff);

        mgr.monitor_reconnected();
        assert_eq!(mgr.dpms_state(), DpmsState::On);
        assert_eq!(mgr.idle_state(), IdleState::Active);
        assert!(mgr.is_session_alive_after_wake());

        let events = mgr.drain_events();
        assert!(events.contains(&IdleEvent::DpmsChange(DpmsState::On)));
        assert!(events.contains(&IdleEvent::BecameActive));
    }

    #[test]
    fn bl59_monitor_reconnected_preserves_locked_state() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        mgr.session_locked();
        // Simulate DPMS off while locked (backend sets dpms_state directly,
        // not via force_dpms which would overwrite idle_state to DisplayOff).
        mgr.dpms_state = DpmsState::Off;
        assert_eq!(mgr.idle_state(), IdleState::Locked);
        assert_eq!(mgr.dpms_state(), DpmsState::Off);

        mgr.monitor_reconnected();
        // DPMS wakes but lock state is preserved.
        assert_eq!(mgr.dpms_state(), DpmsState::On);
        assert_eq!(mgr.idle_state(), IdleState::Locked);
        assert!(mgr.is_session_alive_after_wake());
    }

    #[test]
    fn bl59_monitor_reconnected_resets_idle_timers() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        // Let it go idle and DPMS off.
        std::thread::sleep(Duration::from_millis(320));
        mgr.tick();
        assert_eq!(mgr.idle_state(), IdleState::DisplayOff);

        mgr.monitor_reconnected();
        assert_eq!(mgr.idle_state(), IdleState::Active);
        // Fresh activity timestamp — idle duration should be near zero.
        assert!(mgr.idle_duration() < Duration::from_secs(1));
    }

    #[test]
    fn bl59_monitor_reconnected_clears_saved_brightness() {
        let mut mgr = IdlePolicyManager::new();
        mgr.save_brightness(1, 80);
        mgr.save_brightness(2, 60);
        assert_eq!(mgr.get_saved_brightness(1), Some(80));

        mgr.monitor_reconnected();
        assert_eq!(mgr.get_saved_brightness(1), None);
        assert_eq!(mgr.get_saved_brightness(2), None);
    }

    #[test]
    fn bl59_monitor_reconnected_from_idle_resets_episode_flags() {
        let mut mgr = IdlePolicyManager::with_config(short_config());
        std::thread::sleep(Duration::from_millis(120));
        mgr.tick();
        assert!(matches!(mgr.idle_state(), IdleState::Idle(_)));

        mgr.monitor_reconnected();
        assert_eq!(mgr.idle_state(), IdleState::Active);
        // Episode flags reset so new idle cycle can start fresh.
        assert!(!mgr.lock_requested_this_episode);
        assert!(!mgr.dpms_off_this_episode);
    }

    #[test]
    fn bl59_session_alive_check_fails_when_dpms_off() {
        let mut mgr = IdlePolicyManager::new();
        mgr.force_dpms(DpmsState::Off);
        assert!(!mgr.is_session_alive_after_wake());
    }

    #[test]
    fn bl59_session_alive_check_passes_when_active_or_locked() {
        let mut mgr = IdlePolicyManager::new();
        assert!(mgr.is_session_alive_after_wake()); // Active + DPMS On.

        mgr.session_locked();
        assert!(mgr.is_session_alive_after_wake()); // Locked + DPMS On.
    }

    /// BL1160: idle inhibitor prevents idle transition — video players and
    /// similar apps use zwp_idle_inhibit_manager_v1 to keep the display on.
    /// Adding an inhibitor must keep the state Active even after the idle
    /// timeout elapses; removing it must allow the normal idle transition.
    #[test]
    fn bl1160_idle_inhibitor_prevents_idle_transition() {
        let mut mgr = IdlePolicyManager::with_config(short_config());

        // Add an inhibitor (simulates a video player calling create_inhibitor).
        let inh = mgr.add_inhibitor();
        assert!(mgr.is_inhibited(), "BL1160: inhibitor must be registered");
        assert_eq!(mgr.inhibitor_count(), 1, "BL1160: exactly one inhibitor");

        // Wait past the idle timeout (100 ms in short_config) and tick.
        std::thread::sleep(Duration::from_millis(120));
        mgr.tick();

        // State must remain Active because the inhibitor blocks idle.
        assert_eq!(
            mgr.idle_state(),
            IdleState::Active,
            "BL1160: inhibitor must prevent idle transition"
        );

        // Remove the inhibitor and wait again — now idle should trigger.
        assert!(mgr.remove_inhibitor(inh), "BL1160: remove must succeed");
        assert!(!mgr.is_inhibited(), "BL1160: no inhibitors after removal");

        // Report activity to reset the timer, then wait past timeout again.
        mgr.report_activity();
        std::thread::sleep(Duration::from_millis(120));
        mgr.tick();

        assert!(
            matches!(mgr.idle_state(), IdleState::Idle(_)),
            "BL1160: without inhibitor, idle transition must occur"
        );
    }

    /// BL1196: idle timer triggers lock after configurable idle period when
    /// auto_lock is enabled — headless test asserts RequestLock event fires
    /// at idle_timeout + lock_after_idle threshold.
    #[test]
    fn bl1196_idle_timer_triggers_lock_when_auto_lock_enabled() {
        let mut cfg = short_config();
        cfg.auto_lock_enabled = true;
        cfg.ac.idle_timeout = Duration::from_millis(80);
        cfg.ac.lock_after_idle = Duration::from_millis(40);
        let mut mgr = IdlePolicyManager::with_config(cfg);

        // Wait past idle_timeout (80ms) + lock_after_idle (40ms) + margin.
        std::thread::sleep(Duration::from_millis(150));
        mgr.tick();

        let events = mgr.drain_events();
        assert!(
            events.contains(&IdleEvent::RequestLock),
            "BL1196: auto_lock enabled must emit RequestLock after idle period, got {:?}",
            events
        );
        assert!(
            matches!(mgr.idle_state(), IdleState::Idle(_)),
            "BL1196: manager must be in Idle state when lock triggers"
        );
    }

    /// BL1196: idle timer does NOT trigger lock when auto_lock is disabled,
    /// even after the idle period has elapsed — confirms the configurable
    /// gate works correctly.
    #[test]
    fn bl1196_no_lock_when_auto_lock_disabled() {
        let mut cfg = short_config();
        cfg.auto_lock_enabled = false;
        cfg.ac.idle_timeout = Duration::from_millis(80);
        cfg.ac.lock_after_idle = Duration::from_millis(40);
        let mut mgr = IdlePolicyManager::with_config(cfg);

        // Wait well past idle_timeout + lock_after_idle.
        std::thread::sleep(Duration::from_millis(200));
        mgr.tick();

        let events = mgr.drain_events();
        assert!(
            !events.contains(&IdleEvent::RequestLock),
            "BL1196: auto_lock disabled must NOT emit RequestLock, got {:?}",
            events
        );
        // Manager should still transition to Idle (just not lock).
        assert!(
            matches!(mgr.idle_state(), IdleState::Idle(_) | IdleState::DisplayOff),
            "BL1196: manager must reach Idle or DisplayOff even without lock"
        );
    }

    /// BL1196: set_lock_after configures the idle period dynamically —
    /// changing the timeout mid-session adjusts when lock triggers.
    #[test]
    fn bl1196_set_lock_after_adjusts_idle_period_dynamically() {
        let mut cfg = short_config();
        cfg.auto_lock_enabled = true;
        cfg.ac.idle_timeout = Duration::from_millis(80);
        cfg.ac.lock_after_idle = Duration::from_millis(40);
        let mut mgr = IdlePolicyManager::with_config(cfg);

        // Before idle: change lock_after to a much longer period.
        mgr.set_lock_after(Some(Duration::from_secs(3600)));

        // Wait past original threshold but well under new one.
        std::thread::sleep(Duration::from_millis(150));
        mgr.tick();

        let events = mgr.drain_events();
        assert!(
            !events.contains(&IdleEvent::RequestLock),
            "BL1196: after extending lock_after, lock must not trigger early, got {:?}",
            events
        );
    }

    /// BL1196: report_activity resets the idle timer so lock does not
    /// trigger prematurely after user input — verifies the screen blank
    /// timeout restarts on interaction.
    #[test]
    fn bl1196_report_activity_resets_idle_timer_preventing_premature_lock() {
        let mut cfg = short_config();
        cfg.auto_lock_enabled = true;
        cfg.ac.idle_timeout = Duration::from_millis(100);
        cfg.ac.lock_after_idle = Duration::from_millis(50);
        let mut mgr = IdlePolicyManager::with_config(cfg);

        // Wait 80ms (close to but before idle_timeout).
        std::thread::sleep(Duration::from_millis(80));
        // Report activity to reset the timer.
        mgr.report_activity();
        // Wait another 80ms — total wall time is 160ms but idle time is only 80ms.
        std::thread::sleep(Duration::from_millis(80));
        mgr.tick();

        let events = mgr.drain_events();
        assert!(
            !events.contains(&IdleEvent::RequestLock),
            "BL1196: activity reset must prevent lock within fresh idle window, got {:?}",
            events
        );
    }

    // ---- BL2309: real idle inhibition end-to-end -----------------------------------------

    /// BL2309: a client holding an idle inhibitor prevents screen blanking
    /// (DPMS off) and locking while the inhibitor is active. The session
    /// stays Active even after the idle timeout elapses.
    #[test]
    fn bl2309_inhibitor_prevents_blanking_and_locking_while_held() {
        let mut mgr = IdlePolicyManager::with_config(short_config());

        // Hold an inhibitor (simulates a visible video player).
        let inh = mgr.add_inhibitor();
        assert!(mgr.is_inhibited(), "BL2309: inhibitor must be registered");

        // Advance well past idle_timeout (100ms) + lock_after_idle (50ms)
        // + dpms_after_idle (200ms). Without the inhibitor this would
        // trigger both lock and DPMS off.
        std::thread::sleep(Duration::from_millis(400));
        mgr.tick();

        // Session must remain Active — no blank, no lock.
        assert_eq!(
            mgr.idle_state(),
            IdleState::Active,
            "BL2309: inhibitor must prevent idle transition"
        );
        assert_eq!(
            mgr.dpms_state(),
            DpmsState::On,
            "BL2309: inhibitor must prevent DPMS off"
        );

        let events = mgr.drain_events();
        assert!(
            !events.contains(&IdleEvent::RequestLock),
            "BL2309: inhibitor must prevent lock request, got {:?}",
            events
        );
        assert!(
            !events.iter().any(|e| matches!(e, IdleEvent::DpmsChange(DpmsState::Off))),
            "BL2309: inhibitor must prevent DPMS off event, got {:?}",
            events
        );

        // Clean up.
        mgr.remove_inhibitor(inh);
    }

    /// BL2309: releasing the inhibitor restores the idle timers — after
    /// release, the session transitions to idle, then lock, then DPMS off
    /// at the configured times.
    #[test]
    fn bl2309_releasing_inhibitor_restores_idle_timers() {
        let mut mgr = IdlePolicyManager::with_config(short_config());

        // Hold an inhibitor and wait past all timeouts.
        let inh = mgr.add_inhibitor();
        std::thread::sleep(Duration::from_millis(400));
        mgr.tick();
        assert_eq!(mgr.idle_state(), IdleState::Active);

        // Release the inhibitor and report activity to reset the idle timer.
        // Without reporting activity, last_activity is still from before the
        // inhibitor was added (400ms ago), so the idle timeout would already
        // have elapsed at the point of release.
        mgr.remove_inhibitor(inh);
        mgr.report_activity();
        assert!(!mgr.is_inhibited(), "BL2309: inhibitor must be removed");

        // Wait past idle_timeout (100ms) + margin from the release point.
        std::thread::sleep(Duration::from_millis(120));
        mgr.tick();
        assert!(
            matches!(mgr.idle_state(), IdleState::Idle(_)),
            "BL2309: after release, session must transition to Idle"
        );

        // Wait past lock_after_idle (50ms) + margin.
        std::thread::sleep(Duration::from_millis(80));
        mgr.tick();
        let events = mgr.drain_events();
        assert!(
            events.contains(&IdleEvent::RequestLock),
            "BL2309: after release, lock must trigger at configured time, got {:?}",
            events
        );
    }

    /// BL2309: an inhibitor on a hidden window is ignored — the compositor
    /// only honours inhibitors from visible surfaces. This test verifies
    /// that when the compositor marks an inhibitor as belonging to a hidden
    /// window (by not adding it to the active set), the idle timers proceed
    /// normally despite the client holding the protocol object.
    ///
    /// In practice, main.rs checks window visibility before calling
    /// add_inhibitor; this test documents that contract by asserting
    /// that without add_inhibitor, the session blanks and locks on schedule
    /// even if a client has created an inhibitor object on a hidden surface.
    #[test]
    fn bl2309_hidden_window_inhibitor_is_ignored() {
        let mut mgr = IdlePolicyManager::with_config(short_config());

        // Simulate a hidden window's inhibitor: the compositor does NOT
        // call add_inhibitor because the window is not visible. The
        // inhibitor count stays zero.
        assert_eq!(
            mgr.inhibitor_count(),
            0,
            "BL2309: hidden window inhibitor must not be registered"
        );
        assert!(
            !mgr.is_inhibited(),
            "BL2309: session must not be inhibited by hidden window"
        );

        // Without a registered inhibitor, the session must blank and lock
        // at the configured times.
        std::thread::sleep(Duration::from_millis(120));
        mgr.tick();
        assert!(
            matches!(mgr.idle_state(), IdleState::Idle(_)),
            "BL2309: hidden window inhibitor must not prevent idle transition"
        );

        std::thread::sleep(Duration::from_millis(80));
        mgr.tick();
        let events = mgr.drain_events();
        assert!(
            events.contains(&IdleEvent::RequestLock),
            "BL2309: hidden window inhibitor must not prevent lock, got {:?}",
            events
        );
    }

    /// BL2309: the IdleStages ladder also respects inhibition — when
    /// set_inhibited(true) is called, the screen blanking ladder stays
    /// at Active and emits no ScreenOff events, matching the policy
    /// manager's behaviour.
    #[test]
    fn bl2309_idle_stages_respects_inhibition_for_screen_blanking() {
        use crate::session::power_mgr::{IdleStages, PowerEvent, PowerTimeouts, Stage};

        let timeouts = PowerTimeouts {
            dim_secs: 1,
            off_secs: 2,
            suspend_secs: 0,
        };
        let t0 = std::time::Instant::now();
        let mut ladder = IdleStages::new(timeouts, t0);

        // Enable inhibition (simulates a visible video player).
        ladder.set_inhibited(true, t0);
        assert!(ladder.is_inhibited(), "BL2309: ladder must be inhibited");

        // Tick well past the screen-off timeout.
        ladder.tick(t0 + std::time::Duration::from_secs(5));
        assert_eq!(
            ladder.stage(),
            Stage::Active,
            "BL2309: inhibited ladder must stay Active past blank time"
        );
        let events = ladder.drain();
        assert!(
            !events.contains(&PowerEvent::ScreenOff),
            "BL2309: inhibited ladder must not emit ScreenOff, got {:?}",
            events
        );

        // Release inhibition and tick past the timeout again.
        ladder.set_inhibited(false, t0 + std::time::Duration::from_secs(5));
        assert!(!ladder.is_inhibited(), "BL2309: ladder must be uninhibited");

        // Reset activity to the release point so the timer starts fresh.
        ladder.activity(t0 + std::time::Duration::from_secs(5));
        ladder.tick(t0 + std::time::Duration::from_secs(8));
        assert_eq!(
            ladder.stage(),
            Stage::ScreenOff,
            "BL2309: after release, ladder must blank at configured time"
        );
        let events = ladder.drain();
        assert!(
            events.contains(&PowerEvent::ScreenOff),
            "BL2309: after release, ladder must emit ScreenOff, got {:?}",
            events
        );
    }

    // ---- BL2485: idle-inhibit release triggers screen-off within 1 s -----------------------

    /// BL2485 (power/idle-inhibit, P1): video playback using idle-inhibit protocol must prevent
    /// screen-off for the duration of playback; stopping playback (releasing the inhibitor) must
    /// allow screen-off to trigger at the configured DPMS interval. This test uses short timeouts
    /// (100 ms idle + 200 ms DPMS) and verifies:
    ///   1. While inhibited past the DPMS timer, screen stays on (DpmsState::On).
    ///   2. After releasing the inhibitor, screen-off triggers within the configured DPMS window
    ///      (idle_timeout + dpms_after_idle from the release point), not immediately and not later
    ///      than 1 s after the DPMS deadline.
    #[test]
    fn bl2485_inhibitor_release_triggers_screen_off_within_configured_interval() {
        let cfg = IdlePolicyConfig {
            ac: PowerPolicy {
                idle_timeout: Duration::from_millis(100),
                lock_after_idle: Duration::from_millis(50),
                dpms_after_idle: Duration::from_millis(200),
                lid_close_action: LidCloseAction::Suspend,
            },
            battery: PowerPolicy {
                idle_timeout: Duration::from_millis(80),
                lock_after_idle: Duration::from_millis(40),
                dpms_after_idle: Duration::from_millis(150),
                lid_close_action: LidCloseAction::Lock,
            },
            auto_lock_enabled: true,
            lock_on_suspend: true,
        };
        let mut mgr = IdlePolicyManager::with_config(cfg);

        // Phase 1: hold inhibitor past the DPMS deadline — screen must stay on.
        let inh = mgr.add_inhibitor();
        assert!(mgr.is_inhibited(), "BL2485: inhibitor must be registered");

        // Wait well past idle_timeout (100 ms) + dpms_after_idle (200 ms) = 300 ms.
        std::thread::sleep(Duration::from_millis(400));
        mgr.tick();

        assert_eq!(
            mgr.dpms_state(),
            DpmsState::On,
            "BL2485: screen must stay on while inhibitor is held past DPMS timer"
        );
        assert_eq!(
            mgr.idle_state(),
            IdleState::Active,
            "BL2485: session must remain Active while inhibited"
        );

        // Phase 2: release inhibitor — screen-off must trigger within the configured interval.
        mgr.remove_inhibitor(inh);
        assert!(!mgr.is_inhibited(), "BL2485: inhibitor must be released");

        // Report activity at the release point so the idle timer starts fresh from now.
        mgr.report_activity();

        // Wait just under the DPMS deadline (idle_timeout + dpms_after_idle = 300 ms).
        // Screen must still be on.
        std::thread::sleep(Duration::from_millis(250));
        mgr.tick();
        assert_eq!(
            mgr.dpms_state(),
            DpmsState::On,
            "BL2485: screen must stay on before DPMS deadline after inhibitor release"
        );

        // Wait past the DPMS deadline (300 ms from release) but within 1 s.
        // Screen-off must have triggered by now.
        std::thread::sleep(Duration::from_millis(150));
        mgr.tick();
        assert_eq!(
            mgr.dpms_state(),
            DpmsState::Off,
            "BL2485: screen must turn off within configured DPMS interval after inhibitor release"
        );

        let events = mgr.drain_events();
        assert!(
            events.iter().any(|e| matches!(e, IdleEvent::DpmsChange(DpmsState::Off))),
            "BL2485: must emit DpmsChange(Off) after inhibitor release, got {:?}",
            events
        );
    }

    /// BL2485: multiple inhibitors (e.g., video + audio) must all be released before screen-off
    /// can trigger. Releasing only one of two inhibitors must keep the screen on.
    #[test]
    fn bl2485_partial_inhibitor_release_keeps_screen_on() {
        let mut mgr = IdlePolicyManager::with_config(short_config());

        let inh_a = mgr.add_inhibitor();
        let _inh_b = mgr.add_inhibitor();
        assert_eq!(mgr.inhibitor_count(), 2, "BL2485: two inhibitors registered");

        // Release only one — screen must stay on past the DPMS deadline.
        mgr.remove_inhibitor(inh_a);
        assert!(mgr.is_inhibited(), "BL2485: one inhibitor still active");

        std::thread::sleep(Duration::from_millis(400));
        mgr.tick();
        assert_eq!(
            mgr.dpms_state(),
            DpmsState::On,
            "BL2485: screen must stay on while any inhibitor remains"
        );
    }
}
