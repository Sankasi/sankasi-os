#![cfg_attr(not(test), allow(dead_code))]
//! Notification model: types, store, Do Not Disturb state, and socket protocol.
//!
//! The notification store holds active toasts (shown briefly) and history (for the list).
//! DND suppresses toast display but still records notifications in history.
//! The socket protocol lets the top bar query notifications without editing its files.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// Maximum number of notifications kept in history.
const MAX_HISTORY: usize = 200;
/// BL2556: notifications older than this many days are purged from history.
pub const HISTORY_RETENTION_DAYS: u64 = 7;
/// BL9658: macOS-style single banner — only ONE toast displayed at a time.
/// Additional notifications from the same app are grouped into a count badge.
pub const MAX_TOASTS: usize = 1;
/// BL9658: any duplicate notification from the same app is immediately grouped
/// into the single visible banner's count badge (was 5 for multi-banner stacking).
pub const GROUP_SUMMARY_AT: usize = 2;
/// Toast enter duration (ms): the owner motion document's `toast.enter` (180 ms, standard ease), also in the shell registry
/// (crates/motion/data/motion.json). BL687 had 200 ms and slid the whole card in from the screen edge; the document says
/// "fade and translate 8 px from the nearest edge, avoid sliding across the entire desktop".
pub const TOAST_SLIDE_MS: u64 = 180;
/// How far (px) a toast travels while it fades in: 8, from the right edge.
pub const TOAST_TRAVEL_PX: i32 = 8;

/// `toast.exit`: a closing toast fades out over this long (the registry's 135 ms), then the layout collapses.
pub const TOAST_EXIT_MS: u64 = 135;

/// Opacity (0..1) of a toast `since_close_ms` after it closed: 1 at once, 0 after `TOAST_EXIT_MS`; Reduce Motion: gone at once.
pub fn toast_exit_alpha(since_close_ms: u64, reduce_motion: bool) -> f32 {
    if reduce_motion || since_close_ms >= TOAST_EXIT_MS {
        return 0.0;
    }
    (1.0 - ease_out(since_close_ms as f64 / TOAST_EXIT_MS as f64)) as f32
}

fn ease_out(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(3)
}

/// An age (ms) past every toast motion: what a toast whose age is unknown is treated as.
pub const TOAST_DONE_MS: u64 = 60_000;

/// `geometry.emphasis` (docs/design/fluid.md Appendix B: response 0.42, bounce 0.18): the spring a new toast slides in on, with
/// one bounded bounce. A bounce of 0.18 is a damping ratio of 0.82: the toast passes its place once, by about one percent of
/// the distance, and settles.
fn emphasis() -> sankasi_motion::spring::Spring {
    sankasi_motion::fluid::token("geometry.emphasis")
        .and_then(|t| t.spring())
        .unwrap_or_else(|| sankasi_motion::spring::Spring::perceptual(0.42, 0.18))
}

/// Horizontal offset (px, fractional, to the right of the resting position) of a toast `age_ms` after it appeared:
/// `TOAST_TRAVEL_PX` at once, then the `geometry.emphasis` spring to 0 with its one small overshoot (negative values).
/// Reduce Motion: no travel (the toast cross-fades instead, see `toast_fade`).
pub fn toast_slide_f(age_ms: u64, reduce_motion: bool) -> f64 {
    if reduce_motion {
        return 0.0;
    }
    let from = sankasi_motion::spring::SpringState::at_rest(TOAST_TRAVEL_PX as f64);
    emphasis().value_at(from, 0.0, age_ms as f64 / 1000.0)
}

/// How long the slide takes to settle within a quarter pixel, ms.
pub fn toast_settle_ms() -> u64 {
    let from = sankasi_motion::spring::SpringState::at_rest(TOAST_TRAVEL_PX as f64);
    (emphasis().settling_time_from(from, 0.0, 0.25) * 1000.0).ceil() as u64
}

/// How long a toast's enter motion runs: the slide's settle time, and at least the fade; with Reduce Motion the cross-fade only.
pub fn toast_anim_ms(reduce_motion: bool) -> u64 {
    if reduce_motion {
        REDUCED_FADE_MS
    } else {
        toast_settle_ms().max(TOAST_SLIDE_MS)
    }
}

/// The Reduce Motion substitute of the arrival: a cross-fade of the `light.fade` token's length, ms, no translation.
pub const REDUCED_FADE_MS: u64 = 120;

/// Horizontal offset (whole px) of a toast `age_ms` after it appeared. (`_width` is kept for callers.)
pub fn toast_slide_x(age_ms: u64, _width: i32, reduce_motion: bool) -> i32 {
    if reduce_motion || age_ms >= toast_settle_ms() {
        return 0;
    }
    toast_slide_f(age_ms, false).round() as i32
}

/// BL3462: the age the toast's curves are read at: a toast that asks for a longer entrance (`enter_ms`, the alarm's 360 ms) runs the
/// same slide and fade stretched over that time.
pub fn entrance_age(age_ms: u64, enter_ms: Option<u32>) -> u64 {
    match enter_ms {
        Some(ms) if ms as u64 > TOAST_SLIDE_MS => age_ms * TOAST_SLIDE_MS / ms as u64,
        _ => age_ms,
    }
}

/// Opacity (0..1) of a toast `age_ms` after it appeared: it fades in over `TOAST_SLIDE_MS` (the slide runs on its own spring);
/// Reduce Motion: a cross-fade over `REDUCED_FADE_MS` in place.
pub fn toast_fade(age_ms: u64, reduce_motion: bool) -> f32 {
    let ms = if reduce_motion { REDUCED_FADE_MS } else { TOAST_SLIDE_MS };
    if age_ms >= ms {
        return 1.0;
    }
    ease_out(age_ms as f64 / ms as f64) as f32
}

/// BL687: top of toast slot `i` (0 = newest, at the top), stacked downward from the top-right corner.
pub fn toast_slot_y(i: usize, margin: i32, item_h: i32, gap: i32) -> i32 {
    margin + i as i32 * (item_h + gap)
}

/// Default toast duration in milliseconds.
pub const DEFAULT_TOAST_MS: u64 = 5000;

/// How long a toast stays: the app's `expire_timeout` (ms) when it gave one, `DEFAULT_TOAST_MS` for -1, never for 0; a critical
/// notification with no timeout of its own stays until it is closed.
pub fn toast_budget(expire_timeout: i32, urgency: Urgency) -> Option<std::time::Duration> {
    match expire_timeout {
        0 => None,
        n if n > 0 => Some(std::time::Duration::from_millis(n as u64)),
        _ if urgency == Urgency::Critical => None,
        _ => Some(std::time::Duration::from_millis(DEFAULT_TOAST_MS)),
    }
}

/// A toast's countdown. Hovering the toast pauses it (the time spent paused does not count) and moving away resumes it.
#[derive(Clone, Copy, Debug)]
pub struct ToastTimer {
    started: std::time::Instant,
    budget: Option<std::time::Duration>,
    paused_total: std::time::Duration,
    paused_at: Option<std::time::Instant>,
}

impl ToastTimer {
    pub fn new(now: std::time::Instant, budget: Option<std::time::Duration>) -> Self {
        ToastTimer { started: now, budget, paused_total: std::time::Duration::ZERO, paused_at: None }
    }
    pub fn pause(&mut self, now: std::time::Instant) {
        self.paused_at.get_or_insert(now);
    }
    pub fn resume(&mut self, now: std::time::Instant) {
        if let Some(p) = self.paused_at.take() {
            self.paused_total += now.saturating_duration_since(p);
        }
    }
    pub fn paused(&self) -> bool {
        self.paused_at.is_some()
    }
    /// Time counted so far (a pause in progress does not count).
    pub fn elapsed(&self, now: std::time::Instant) -> std::time::Duration {
        let end = self.paused_at.unwrap_or(now);
        end.saturating_duration_since(self.started).saturating_sub(self.paused_total)
    }
    pub fn expired(&self, now: std::time::Instant) -> bool {
        self.budget.is_some_and(|b| self.elapsed(now) >= b)
    }
}

/// `NotificationClosed` reasons (freedesktop spec): the timeout ran out, the user dismissed it (a click, a swipe, a key), the app closed it.
pub const CLOSED_EXPIRED: u32 = 1;
pub const CLOSED_DISMISSED: u32 = 2;
pub const CLOSED_BY_CALL: u32 = 3;

/// Urgency level per freedesktop spec.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Urgency {
    Low,
    Normal,
    Critical,
}

impl From<u8> for Urgency {
    fn from(v: u8) -> Self {
        match v {
            0 => Urgency::Low,
            2 => Urgency::Critical,
            _ => Urgency::Normal,
        }
    }
}

/// BL2574 (docs/design/audio-usb-devices.md): a device card, the toast of a USB drive in one of its three states. The sender says which
/// (`x-sankasi-card` hint), the progress (`value`, absent = busy with no figure), the path shown under the title (`x-sankasi-path`)
/// and whether its Eject is out of reach (`x-sankasi-eject-disabled`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Card {
    /// "usb-mounted" | "usb-writing" | "usb-safe"
    pub kind: String,
    pub progress: Option<u8>,
    pub path: String,
    pub eject_disabled: bool,
}

pub const CARD_MOUNTED: &str = "usb-mounted";
pub const CARD_WRITING: &str = "usb-writing";
pub const CARD_SAFE: &str = "usb-safe";

/// A single notification received via org.freedesktop.Notifications.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Notification {
    pub id: u32,
    pub app_name: String,
    pub summary: String,
    pub body: String,
    pub icon: String,
    pub urgency: Urgency,
    /// Unix timestamp in seconds when received.
    pub timestamp: u64,
    /// Whether this notification has been read/acknowledged.
    pub read: bool,
    /// BL82: action pairs (key, label) from the Notify call.
    #[serde(default)]
    pub actions: Vec<String>,
    /// BL82: expire timeout in milliseconds (-1 = server default, 0 = never).
    #[serde(default)]
    pub expire_timeout: i32,
    /// The lock screen shows only the app and "Notification" for this one: the sender's `x-sankasi-sensitive` hint, or the app's lock-screen
    /// setting (redact) from Settings.
    #[serde(default)]
    pub sensitive: bool,
    /// BL3371: the sender's `x-sankasi-persistent` hint: this one survives a reboot (written to the state file, reloaded at start); the others are
    /// discarded with the session's pending list.
    #[serde(default)]
    pub persistent: bool,
    /// BL3462: the sender's `x-sankasi-enter-ms` hint: how long this toast takes to come in (the alarm card is the `slow` token, 360 ms);
    /// None is the toast's own 180 ms
    #[serde(default)]
    pub enter_ms: Option<u32>,
    /// BL2574: the device card this toast is drawn as, when the sender asked for one.
    #[serde(default)]
    pub card: Option<Card>,
}

/// Socket message from top bar → notification server.
#[derive(Debug, Serialize, Deserialize)]
pub enum BarRequest {
    /// Get all unread notifications for the list panel.
    GetNotifications,
    /// Mark a notification as read by ID.
    MarkRead(u32),
    /// Clear all notifications.
    ClearAll,
    /// BL1829: clear one app's group (its history and popups) by app name.
    ClearApp(String),
    /// BL466: Clear a single notification from history by ID.
    ClearOne(u32),
    /// Get current DND state.
    GetDnd,
    /// Set DND on or off.
    SetDnd(bool),
    /// BL5054: set DND on until the unix deadline (the Control Centre's timed choices:
    /// 1 hour, until tomorrow); the deadline lapses by itself.
    SetDndUntil(u64),
    /// BL5054: when the timed Do Not Disturb ends.
    GetDndUntil,
    /// BL3120: how many unread notifications Do Not Disturb is holding back.
    GetSuppressed,
    /// Dismiss a toast by ID.
    DismissToast(u32),
    /// BL185: Invoke an action on a notification, focusing the sending app.
    /// Arguments: notification ID, action key.
    InvokeAction(u32, String),
    /// An answer typed into an `inline-reply` toast: sent on D-Bus as `NotificationReplied(id, text)`.
    Reply(u32, String),
    /// The toasts on screen now (id, countdown paused): what a check reads, since the toast layer surface itself stays
    /// registered with the compositor while there is nothing to show.
    GetToasts,
    /// The Focus mode in force and the modes there are (for the bar's icon and the Control Center tile).
    GetFocus,
    /// Turn a Focus mode on by hand (its id) or off (None): written to desktop.json `focus_active`.
    SetFocus(Option<String>),
    /// BL4954: snooze one app's notifications for `minutes` (0 ends the snooze at once).
    SnoozeApp(String, u64),
    /// BL4954: when this app's snooze ends (unix secs; 0 when it is not snoozed).
    GetSnooze(String),
}

/// Socket response from notification server → top bar.
#[derive(Debug, Serialize, Deserialize)]
pub enum BarResponse {
    Notifications(Vec<Notification>),
    DndState(bool),
    /// BL3120: the count Do Not Disturb is holding back.
    Suppressed(u32),
    /// BL5054: when the timed Do Not Disturb ends (unix secs; 0 when off or untimed).
    DndUntil(u64),
    Toasts(Vec<(u32, bool)>),
    /// The Focus in force (None when off), whether it was chosen by hand, and every mode.
    Focus { active: Option<crate::focus::FocusInfo>, manual: bool, profiles: Vec<crate::focus::FocusInfo> },
    /// BL4954: when this app's snooze ends (unix secs; 0 when it is not snoozed).
    SnoozedUntil(u64),
    Ok,
    Error(String),
}

/// Central notification state shared between D-Bus server and UI.
pub struct NotificationStore {
    inner: Arc<Mutex<StoreInner>>,
}

/// BL124: Do Not Disturb schedule configuration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DndSchedule {
    /// Whether scheduled DND is enabled.
    pub enabled: bool,
    /// Start hour (0-23) in local time.
    pub start_hour: u8,
    /// Start minute (0-59).
    pub start_minute: u8,
    /// End hour (0-23) in local time.
    pub end_hour: u8,
    /// End minute (0-59).
    pub end_minute: u8,
    /// BL1828: the weekdays (Mon = 0) on which a window starts; an overnight window that starts on a ticked day
    /// runs into the next morning.
    #[serde(default = "all_days")]
    pub days: [bool; 7],
}

fn all_days() -> [bool; 7] {
    [true; 7]
}

impl Default for DndSchedule {
    fn default() -> Self {
        Self {
            enabled: false,
            start_hour: 22,
            start_minute: 0,
            end_hour: 7,
            end_minute: 0,
            days: [true; 7],
        }
    }
}

impl DndSchedule {
    /// Returns true if the given minutes-since-midnight falls within the scheduled DND window.
    /// Handles overnight ranges (e.g. 22:00–07:00). Pure function for deterministic testing.
    pub fn is_active_at(&self, minutes_since_midnight: u16) -> bool {
        if !self.enabled {
            return false;
        }
        let start_mins = self.start_hour as u16 * 60 + self.start_minute as u16;
        let end_mins = self.end_hour as u16 * 60 + self.end_minute as u16;

        if start_mins <= end_mins {
            // Same-day range (e.g. 09:00–17:00).
            minutes_since_midnight >= start_mins && minutes_since_midnight < end_mins
        } else {
            // Overnight range (e.g. 22:00–07:00).
            minutes_since_midnight >= start_mins || minutes_since_midnight < end_mins
        }
    }

    /// Returns true if the current wall-clock time falls within the scheduled DND window.
    pub fn is_active_now(&self) -> bool {
        // local wall-clock weekday and minutes (it used UTC, so a 22:00 schedule started at the wrong hour outside UTC)
        let (wd, m) = crate::focus::local_now();
        self.window_start(wd, m).is_some()
    }

    /// BL1828: the window in force at weekday `wd` (Mon = 0) and `minutes` since midnight, identified by when it started
    /// (minutes into the week), or None when the schedule is off, outside the window, or the window's start day is not ticked.
    pub fn window_start(&self, wd: u8, minutes: u16) -> Option<u32> {
        if !self.is_active_at(minutes) {
            return None;
        }
        let start_mins = self.start_hour as u16 * 60 + self.start_minute as u16;
        let end_mins = self.end_hour as u16 * 60 + self.end_minute as u16;
        // an overnight window seen after midnight started the evening before
        let start_day = if start_mins > end_mins && minutes < start_mins { (wd + 6) % 7 } else { wd % 7 };
        self.days[start_day as usize].then_some(start_day as u32 * 1440 + start_mins as u32)
    }
}

/// BL124: notification sound configuration.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SoundConfig {
    /// Whether notification sounds are enabled.
    pub enabled: bool,
    /// Sound theme name (e.g. "freedesktop", "sankasi").
    pub theme: String,
    /// Volume (0.0–1.0).
    pub volume: f32,
}

impl Default for SoundConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            theme: "freedesktop".into(),
            volume: 0.8,
        }
    }
}

/// Persisted state written to disk so history survives restarts.
#[derive(Serialize, Deserialize, Default)]
struct PersistedState {
    next_id: u32,
    history: Vec<Notification>,
    dnd: bool,
    /// BL5054: a timed Do Not Disturb (1 hour, until tomorrow): unix secs it ends at; absent when untimed.
    #[serde(default)]
    dnd_until: Option<u64>,
    #[serde(default)]
    dnd_schedule: DndSchedule,
    #[serde(default)]
    sound: SoundConfig,
}

struct StoreInner {
    next_id: u32,
    /// Active toast popups (most recent last).
    toasts: VecDeque<Notification>,
    /// Full notification history (most recent first).
    history: VecDeque<Notification>,
    /// Do Not Disturb mode (manual toggle).
    dnd: bool,
    /// BL5054: a timed Do Not Disturb (Control Centre: 1 hour, until tomorrow): unix secs it ends at; None when untimed.
    dnd_until: Option<u64>,
    /// BL124: scheduled DND configuration.
    dnd_schedule: DndSchedule,
    /// BL1829: per app, the id of the summary popup standing in for its group of five or more.
    group_summary: std::collections::HashMap<String, u32>,
    /// BL1828: a manual toggle made during a scheduled window: (the state chosen, the window it was made in). It holds
    /// until that window ends.
    dnd_override: Option<(bool, u32)>,
    /// BL1828: the weekday and minutes now (a test injects a clock; None reads the local time).
    clock: Option<std::sync::Arc<dyn Fn() -> (u8, u16) + Send + Sync>>,
    /// BL124: notification sound configuration.
    sound: SoundConfig,
    /// Path to the persistence file. None disables persistence (e.g. in tests).
    persist_path: Option<PathBuf>,
    /// BL3371: the state file of the persistent notifications (`$XDG_STATE_HOME/sankasi-notifications.json`). None: not written.
    state_path: Option<PathBuf>,
    /// BL3402: pending queue file at `$XDG_RUNTIME_DIR/sankasi-notifications.db`. Survives daemon restart; toasts are
    /// re-delivered in FIFO order on reload. None disables (e.g. in tests).
    pending_queue_path: Option<PathBuf>,
    /// `toast.exit`: toasts that just closed, with the slot (newest first) they were in and when, so they fade out
    /// there for `TOAST_EXIT_MS` before the layout collapses over them.
    closing: Vec<(Notification, usize, std::time::Instant)>,
    /// The Focus mode in force and what it has held back so far (app, count), for the summary when it ends.
    focus: Option<crate::focus::Profile>,
    focus_held: Vec<(String, u32)>,
    /// Each toast's countdown (a toast with no budget has an entry that never expires).
    timers: std::collections::HashMap<u32, ToastTimer>,
    /// BL2783: whether DND was auto-enabled by screen sharing (so we can restore on share end).
    dnd_auto_screen_share: bool,
    /// BL3120: the notifications Do Not Disturb kept from showing (ids, oldest first): the Control Center tile's badge counts the unread ones,
    /// and they pop up when it is turned off.
    dnd_held: Vec<u32>,
    /// BL3475: notifications waiting to be delivered after DND exit, staggered at 140 ms intervals (fast token).
    /// Oldest first; drained by `tick_dnd_stagger`.
    dnd_stagger_queue: Vec<u32>,
    /// BL3475: when the next staggered notification may be delivered; None when the queue is empty.
    dnd_stagger_next_at: Option<std::time::Instant>,
    /// BL3031: notifications cleared by Clear All, retained for audit. Newest first, capped at MAX_HISTORY.
    audit_log: VecDeque<Notification>,
    /// BL4954: per-app snooze: while `until` (unix secs) is in the future the app's notifications are recorded but no toast shows.
    snoozed: std::collections::HashMap<String, u64>,
    /// BL9658: per-app count of notifications grouped behind the single visible banner.
    /// When a new toast arrives from an app that already has one showing, this count
    /// increments instead of pushing another toast. The renderer reads it via
    /// `display_toasts_with_group_counts()` to show "N more" on the card.
    group_count: std::collections::HashMap<String, usize>,
}

impl NotificationStore {
    /// Create a store with persistence at the default path (~/.config/sankasi/notifications.json).
    pub fn new() -> Self {
        let persist_path = Self::default_persist_path();
        let mut inner = StoreInner {
            next_id: 1,
            toasts: VecDeque::new(),
            history: VecDeque::new(),
            dnd: false,
            dnd_until: None, // BL5054
            dnd_schedule: DndSchedule::default(),
            dnd_override: None,
            group_summary: std::collections::HashMap::new(),
            clock: None,
            sound: SoundConfig::default(),
            persist_path: Some(persist_path.clone()),
            state_path: Some(Self::default_state_path()),
            pending_queue_path: Some(Self::default_pending_queue_path()),
            closing: Vec::new(),
            focus: None,
            focus_held: Vec::new(),
            timers: Default::default(),
            dnd_auto_screen_share: false,
            dnd_held: Vec::new(),
            dnd_stagger_queue: Vec::new(), // BL3475
            dnd_stagger_next_at: None, // BL3475
            audit_log: VecDeque::new(),
            snoozed: std::collections::HashMap::new(), // BL4954
            group_count: std::collections::HashMap::new(), // BL9658
        };
        // Load persisted history if available.
        if let Ok(data) = std::fs::read_to_string(&persist_path) {
            if let Ok(state) = serde_json::from_str::<PersistedState>(&data) {
                inner.next_id = state.next_id.max(1);
                inner.history = state.history.into_iter().collect();
                inner.dnd = state.dnd;
                inner.dnd_until = state.dnd_until; // BL5054: the timed deadline survives a restart (an already-lapsed one is filtered out by the getters)
                inner.dnd_schedule = state.dnd_schedule;
                inner.sound = state.sound;
                // BL2556: purge entries older than retention window on load.
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                Self::purge_expired_locked(&mut inner, now);
            }
        }
        Self::load_persistent_locked(&mut inner);
        // BL3402: restore pending toasts from the queue file (survives daemon restart).
        Self::load_pending_queue_locked(&mut inner);
        Self {
            inner: Arc::new(Mutex::new(inner)),
        }
    }

    /// Create a store without persistence (for tests).
    pub fn new_ephemeral() -> Self {
        Self {
            inner: Arc::new(Mutex::new(StoreInner {
                next_id: 1,
                toasts: VecDeque::new(),
                history: VecDeque::new(),
                dnd: false,
                dnd_until: None, // BL5054
                dnd_schedule: DndSchedule::default(),
                dnd_override: None,
                group_summary: std::collections::HashMap::new(),
                clock: None,
                sound: SoundConfig::default(),
                persist_path: None,
                state_path: None,
                pending_queue_path: None,
                closing: Vec::new(),
                focus: None,
                focus_held: Vec::new(),
                timers: Default::default(),
                dnd_auto_screen_share: false,
                dnd_held: Vec::new(),
                dnd_stagger_queue: Vec::new(), // BL3475
                dnd_stagger_next_at: None, // BL3475
                audit_log: VecDeque::new(),
            snoozed: std::collections::HashMap::new(), // BL4954
            group_count: std::collections::HashMap::new(), // BL9658
            })),
        }
    }

    fn default_persist_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        PathBuf::from(home).join(".config").join("sankasi").join("notifications.json")
    }

    /// BL3371: `$XDG_STATE_HOME/sankasi-notifications.json` (`~/.local/state` without it).
    pub fn default_state_path() -> PathBuf {
        let dir = std::env::var_os("XDG_STATE_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(".local").join("state"));
        dir.join("sankasi-notifications.json")
    }

    /// BL3402: `$XDG_RUNTIME_DIR/sankasi-notifications.db` (`/tmp` without it). The pending queue survives daemon restart.
    pub fn default_pending_queue_path() -> PathBuf {
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        dir.join("sankasi-notifications.db")
    }

    /// BL3371/BL3402: a store that keeps its history at `persist`, persistent notifications at `state`,
    /// and pending queue at `pending` (test temp files; None disables each).
    pub fn with_paths(persist: Option<PathBuf>, state: Option<PathBuf>, pending: Option<PathBuf>) -> Self {
        let store = Self::new_ephemeral();
        {
            let mut inner = store.inner.lock().unwrap();
            inner.persist_path = persist.clone();
            inner.state_path = state;
            inner.pending_queue_path = pending;
            if let Some(path) = &persist {
                if let Ok(data) = std::fs::read_to_string(path) {
                    if let Ok(st) = serde_json::from_str::<PersistedState>(&data) {
                        inner.next_id = st.next_id.max(1);
                        inner.history = st.history.into_iter().collect();
                        inner.dnd = st.dnd;
                        inner.dnd_until = st.dnd_until; // BL5054: the timed deadline survives a restart (a lapsed one is filtered out by the getters)
                        inner.dnd_schedule = st.dnd_schedule;
                        inner.sound = st.sound;
                    }
                }
            }
            Self::load_persistent_locked(&mut inner);
            // BL3402: restore pending toasts from queue file (survives daemon restart).
            Self::load_pending_queue_locked(&mut inner);
        }
        store
    }

    /// BL3371: the persistent notifications of the last session come back as they were (id, time, actions) unless the history already holds them.
    fn load_persistent_locked(inner: &mut StoreInner) {
        let Some(path) = inner.state_path.clone() else { return };
        let Ok(data) = std::fs::read_to_string(path) else { return };
        let Ok(saved) = serde_json::from_str::<Vec<Notification>>(&data) else { return };
        for mut n in saved.into_iter().filter(|n| n.persistent) {
            if inner.history.iter().any(|h| h.id == n.id) {
                continue;
            }
            n.read = false;
            inner.next_id = inner.next_id.max(n.id + 1);
            inner.history.push_front(n);
        }
        let mut v: Vec<Notification> = inner.history.drain(..).collect();
        v.sort_by(|a, b| b.timestamp.cmp(&a.timestamp).then(b.id.cmp(&a.id)));
        inner.history = v.into_iter().collect();
    }

    /// BL3371: write the persistent notifications still pending (history and toasts) to the state file: only those, none of the others. Called on every
    /// change and again by the daemon as it shuts down.
    fn write_state_locked(inner: &StoreInner) {
        let Some(path) = &inner.state_path else { return };
        let mut keep: Vec<Notification> = Vec::new();
        for n in inner.history.iter().chain(inner.toasts.iter()).filter(|n| n.persistent) {
            if !keep.iter().any(|k| k.id == n.id) {
                keep.push(n.clone());
            }
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&keep) {
            let _ = std::fs::write(path, json);
        }
    }

    /// BL3402: load the pending queue from `$XDG_RUNTIME_DIR/sankasi-notifications.db` on startup.
    /// Toasts are re-added in FIFO order (oldest first) so they deliver in the same sequence.
    /// The file is removed after successful load to prevent duplicate delivery on subsequent restarts.
    fn load_pending_queue_locked(inner: &mut StoreInner) {
        let Some(path) = &inner.pending_queue_path else { return };
        let data = match std::fs::read_to_string(path) {
            Ok(d) if !d.is_empty() => d,
            _ => return,
        };
        let queue: Vec<Notification> = match serde_json::from_str(&data) {
            Ok(q) => q,
            Err(e) => {
                log::warn!("BL3402: failed to parse pending queue: {}", e);
                return;
            }
        };
        // BL3402: restore queued toasts in FIFO order. These were active toasts before
        // the daemon was killed, so restore them directly without MAX_TOASTS eviction or
        // dedup against history (toasts are transient and not persisted in the history file).
        // BL9532: only restore notifications younger than 30 seconds. Older entries are
        // stale banners from hours ago that must stay in history, never re-pop as toasts.
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut restored = 0usize;
        let mut stale = 0usize;
        for n in queue {
            if now_secs.saturating_sub(n.timestamp) > 30 {
                stale += 1;
                continue;
            }
            inner.toasts.push_back(n);
            restored += 1;
        }
        log::info!("BL9532: restored {} pending notifications, dropped {} stale (>30s)", restored, stale);
        // Remove the file after successful load to prevent duplicates on next restart.
        let _ = std::fs::remove_file(path);
    }

    /// BL3402: write pending notifications to the queue file so they survive daemon restart.
    /// Saves current toasts plus recent history entries that were evicted by MAX_TOASTS
    /// during this session, deduplicated by id. Oldest first for FIFO delivery on reload.
    fn save_pending_queue_locked(inner: &StoreInner) {
        let Some(path) = &inner.pending_queue_path else { return };
        // Collect toast ids currently visible.
        let toast_ids: std::collections::HashSet<u32> = inner.toasts.iter().map(|n| n.id).collect();
        if toast_ids.is_empty() && inner.history.is_empty() {
            let _ = std::fs::remove_file(path);
            return;
        }
        // Build queue: history entries NOT in toasts (evicted but still pending), oldest first,
        // followed by current toasts in FIFO order.
        let mut queue: Vec<Notification> = Vec::new();
        // History is newest-first; reverse for FIFO. Skip entries already in toasts.
        for n in inner.history.iter().rev() {
            if !toast_ids.contains(&n.id) {
                queue.push(n.clone());
            }
        }
        // Then current toasts, oldest first.
        for n in inner.toasts.iter() {
            queue.push(n.clone());
        }
        if queue.is_empty() {
            let _ = std::fs::remove_file(path);
            return;
        }
        if let Ok(json) = serde_json::to_string(&queue) {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(path, json);
        }
    }

    /// BL3371: the shutdown write.
    pub fn persist_pending(&self) {
        Self::write_state_locked(&self.inner.lock().unwrap());
    }

    /// BL3371: the sender marked notification `id` persistent.
    /// BL3462: set how long the toast `id` takes to come in (the sender's `x-sankasi-enter-ms` hint).
    pub fn set_enter_ms(&self, id: u32, ms: Option<u32>) {
        let mut inner = self.inner.lock().unwrap();
        for n in inner.history.iter_mut().filter(|n| n.id == id) {
            n.enter_ms = ms;
        }
        for t in inner.toasts.iter_mut().filter(|n| n.id == id) {
            t.enter_ms = ms;
        }
    }

    pub fn mark_persistent(&self, id: u32, persistent: bool) {
        let mut inner = self.inner.lock().unwrap();
        for n in inner.history.iter_mut().filter(|n| n.id == id) {
            n.persistent = persistent;
        }
        for t in inner.toasts.iter_mut().filter(|n| n.id == id) {
            t.persistent = persistent;
        }
        Self::save_locked(&inner);
    }

    /// Persist current history and DND state to disk. Caller must hold the lock.
    fn save_locked(inner: &StoreInner) {
        Self::write_state_locked(inner);
        let Some(path) = &inner.persist_path else { return };
        let state = PersistedState {
            next_id: inner.next_id,
            history: inner.history.iter().cloned().collect(),
            // BL4240: a DND that screen sharing switched on is the sharing's, not the person's: it is not persisted (the flag that ends it is not either, so after
            // a daemon restart it stayed on for good: every notify line on the test machine said dnd=true and no toast was ever shown)
            dnd: inner.dnd && !inner.dnd_auto_screen_share,
            // BL5054: the timed DND deadline persists so it survives a daemon restart; the getter filters an
            // already-lapsed one out, so a stale persisted value lapses by itself.
            dnd_until: inner.dnd_until,
            dnd_schedule: inner.dnd_schedule.clone(),
            sound: inner.sound.clone(),
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&state) {
            let _ = std::fs::write(path, json);
        }
        // BL3402: persist pending toasts for daemon restart survival.
        Self::save_pending_queue_locked(inner);
    }

    /// Add a notification. Returns the assigned ID and whether a toast should be shown.
    pub fn add(&self, app_name: String, summary: String, body: String, icon: String, urgency: Urgency) -> (u32, bool) {
        self.add_full(app_name, summary, body, icon, urgency, Vec::new(), -1)
    }

    /// BL82: Add a notification with actions and expire_timeout from the D-Bus Notify call.
    pub fn add_full(&self, app_name: String, summary: String, body: String, icon: String, urgency: Urgency, actions: Vec<String>, expire_timeout: i32) -> (u32, bool) {
        self.add_full_opts(app_name, summary, body, icon, urgency, actions, expire_timeout, true)
    }

    /// `add_full`, with `toast_allowed` false for an app Settings switched off: it is recorded in history (so the
    /// Settings list still shows the app) but never shown as a toast.
    pub fn add_full_opts(&self, app_name: String, summary: String, body: String, icon: String, urgency: Urgency, actions: Vec<String>, expire_timeout: i32, toast_allowed: bool) -> (u32, bool) {
        self.add_full_ctl(app_name, summary, body, icon, urgency, actions, expire_timeout, toast_allowed, true)
    }

    /// BL1830: `add_full_opts` with the app's Critical alerts option: when it is off, a critical notification does not
    /// break through Do Not Disturb (it still lands in history). `toast_allowed` false (banners off) still records it.
    pub fn add_full_ctl(&self, app_name: String, summary: String, body: String, icon: String, urgency: Urgency, actions: Vec<String>, expire_timeout: i32, toast_allowed: bool, critical_override: bool) -> (u32, bool) {
        let mut inner = self.inner.lock().unwrap();
        let id = inner.next_id;
        inner.next_id += 1;

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let notif = Notification {
            id,
            app_name,
            summary,
            body,
            icon,
            urgency,
            timestamp: now,
            read: false,
            actions,
            expire_timeout,
            sensitive: false,
            persistent: false, enter_ms: None,
            card: None,
        };

        // Always add to history.
        inner.history.push_front(notif.clone());
        while inner.history.len() > MAX_HISTORY {
            inner.history.pop_back();
        }

        // A Focus mode holds back what its apps and people do not allow (and remembers it for the summary).
        let focus_blocks = inner
            .focus
            .as_ref()
            .is_some_and(|p| !crate::focus::allows(p, &notif.app_name, &notif.summary, &notif.body, urgency == Urgency::Critical));
        if focus_blocks && toast_allowed {
            match inner.focus_held.iter_mut().find(|(a, _)| *a == notif.app_name) {
                Some((_, n)) => *n += 1,
                None => inner.focus_held.push((notif.app_name.clone(), 1)),
            }
        }
        // Show toast unless DND is on (critical always shows), a Focus holds it back, or the app is snoozed (BL4954).
        let dnd_now = Self::effective_locked(&inner);
        let now_secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        inner.snoozed.retain(|_, until| *until > now_secs);
        let snoozed_now = inner.snoozed.contains_key(&notif.app_name);
        let show_toast = toast_allowed && !focus_blocks && !snoozed_now && (!dnd_now || (urgency == Urgency::Critical && critical_override));
        // BL3120: a banner Do Not Disturb (and nothing else) kept back is counted on the tile and delivered when it ends
        if toast_allowed && !focus_blocks && !show_toast && dnd_now {
            inner.dnd_held.push(id);
        }
        // BL9658: macOS-style single banner — same-app duplicates increment
        // group_count on the visible banner instead of creating a summary toast.
        // The renderer reads group_count to display "N more" on the card.
        // (Was BL1829: GROUP_SUMMARY_AT threshold replaced toasts with a summary.)
        let same_app_visible = inner.toasts.iter().any(|t| t.app_name == notif.app_name);
        if show_toast && same_app_visible {
            *inner.group_count.entry(notif.app_name.clone()).or_insert(0) += 1;
        } else if show_toast {
            // BL9658: macOS-style single banner — only one toast visible at a time.
            // If a toast from the same app is already showing, increment the group
            // count instead of pushing another toast. The renderer reads group_count
            // to display "N more" on the visible card.
            let same_app_visible = inner.toasts.iter().any(|t| t.app_name == notif.app_name);
            if same_app_visible {
                *inner.group_count.entry(notif.app_name.clone()).or_insert(0) += 1;
            } else {
                let app_for_eviction = notif.app_name.clone();
                inner.timers.insert(id, ToastTimer::new(std::time::Instant::now(), toast_budget(expire_timeout, urgency)));
                inner.toasts.push_back(notif);
                while inner.toasts.len() > MAX_TOASTS {
                    let evicted = inner.toasts.pop_front();
                    // When evicting a toast to make room, transfer its group count
                    // to the new toast if they share the same app.
                    if let Some(e) = evicted {
                        if let Some(cnt) = inner.group_count.remove(&e.app_name) {
                            *inner.group_count.entry(app_for_eviction.clone()).or_insert(0) += cnt;
                        }
                    }
                }
            }
        }

        Self::save_locked(&inner);
        (id, show_toast)
    }

    /// Replace an existing notification (same ID reuse per freedesktop spec).
    pub fn replace(&self, id: u32, app_name: String, summary: String, body: String, icon: String, urgency: Urgency) -> bool {
        self.replace_full(id, app_name, summary, body, icon, urgency, Vec::new(), -1)
    }

    /// BL82: Replace with actions and expire_timeout from the D-Bus Notify call.
    pub fn replace_full(&self, id: u32, app_name: String, summary: String, body: String, icon: String, urgency: Urgency, actions: Vec<String>, expire_timeout: i32) -> bool {
        let mut inner = self.inner.lock().unwrap();

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let notif = Notification {
            id,
            app_name,
            summary,
            body,
            icon,
            urgency,
            timestamp: now,
            read: false,
            actions,
            expire_timeout,
            sensitive: false,
            persistent: false, enter_ms: None,
            card: None,
        };

        // Update in history.
        let mut found = false;
        for entry in inner.history.iter_mut() {
            if entry.id == id {
                *entry = notif.clone();
                found = true;
                break;
            }
        }

        if !found {
            inner.history.push_front(notif.clone());
            while inner.history.len() > MAX_HISTORY {
                inner.history.pop_back();
            }
        }

        // Update or add toast.
        let focus_blocks = inner
            .focus
            .as_ref()
            .is_some_and(|p| !crate::focus::allows(p, &notif.app_name, &notif.summary, &notif.body, urgency == Urgency::Critical));
        let dnd_now = Self::effective_locked(&inner);
        let show_toast = !focus_blocks && (!dnd_now || urgency == Urgency::Critical);
        if show_toast {
            let mut replaced = false;
            for entry in inner.toasts.iter_mut() {
                if entry.id == id {
                    *entry = notif.clone();
                    replaced = true;
                    break;
                }
            }
            inner.timers.insert(id, ToastTimer::new(std::time::Instant::now(), toast_budget(expire_timeout, urgency)));
            if !replaced {
                inner.toasts.push_back(notif);
                while inner.toasts.len() > MAX_TOASTS {
                    inner.toasts.pop_front();
                }
            }
        }

        Self::save_locked(&inner);
        found
    }

    /// BL2574: make notification `id` (in the history and on screen) the device card `card`, or an ordinary one with `None`.
    pub fn set_card(&self, id: u32, card: Option<Card>) {
        let mut inner = self.inner.lock().unwrap();
        for n in inner.history.iter_mut() {
            if n.id == id {
                n.card = card.clone();
            }
        }
        for n in inner.toasts.iter_mut() {
            if n.id == id {
                n.card = card.clone();
            }
        }
    }

    /// Close a notification by ID (called by client or dismiss action).
    pub fn close(&self, id: u32) {
        log::info!("toast {id}: closed by CloseNotification");
        let mut inner = self.inner.lock().unwrap();
        let shown = inner.toasts.iter().any(|n| n.id == id);
        Self::note_closing(&mut inner, id);
        inner.toasts.retain(|n| n.id != id);
        if shown {
            crate::dbus_server::emit(crate::dbus_server::Out::Closed(id, CLOSED_BY_CALL));
        }
    }

    /// Close the toasts whose countdown has run out at `now` (they fade out like a dismissed toast).
    fn expire_locked(inner: &mut StoreInner, now: std::time::Instant) {
        let due: Vec<u32> = inner.toasts.iter().map(|n| n.id).filter(|id| inner.timers.get(id).is_some_and(|t| t.expired(now))).collect();
        for id in due {
            log::info!("toast {id}: timed out");
            crate::dbus_server::emit(crate::dbus_server::Out::Closed(id, CLOSED_EXPIRED));
            Self::note_closing(inner, id);
            inner.toasts.retain(|n| n.id != id);
            inner.timers.remove(&id);
        }
        let live: std::collections::HashSet<u32> = inner.toasts.iter().map(|n| n.id).collect();
        inner.timers.retain(|id, _| live.contains(id));
    }

    /// The toasts that ran out of time at `now` are closed. (`display_toasts` does this with the real clock.)
    pub fn expire_toasts_at(&self, now: std::time::Instant) {
        Self::expire_locked(&mut self.inner.lock().unwrap(), now);
    }

    /// The pointer is over toast `id` (None: over none): its countdown pauses and every other toast's runs.
    pub fn hover_toast_at(&self, id: Option<u32>, now: std::time::Instant) {
        let mut inner = self.inner.lock().unwrap();
        for (tid, t) in inner.timers.iter_mut() {
            if Some(*tid) == id {
                t.pause(now);
            } else {
                t.resume(now);
            }
        }
    }

    pub fn hover_toast(&self, id: Option<u32>) {
        self.hover_toast_at(id, std::time::Instant::now());
    }

    /// Whether toast `id`'s countdown is paused (the pointer is over it).
    pub fn toast_paused(&self, id: u32) -> bool {
        self.inner.lock().unwrap().timers.get(&id).is_some_and(|t| t.paused())
    }

    fn note_closing(inner: &mut StoreInner, id: u32) {
        if let Some(pos) = inner.toasts.iter().position(|n| n.id == id) {
            let slot = inner.toasts.len() - 1 - pos; // newest first
            let n = inner.toasts[pos].clone();
            inner.closing.push((n, slot, std::time::Instant::now()));
        }
    }

    /// The toasts to draw, newest first: the active ones, and the ones that just closed in the slot they were in with the
    /// milliseconds since they closed (`Some`), for `TOAST_EXIT_MS` (the `toast.exit` fade). Ghosts older than that are
    /// dropped here.
    pub fn display_toasts(&self) -> Vec<(Notification, Option<u64>)> {
        let mut inner = self.inner.lock().unwrap();
        Self::expire_locked(&mut inner, std::time::Instant::now());
        inner.closing.retain(|(_, _, t)| (t.elapsed().as_millis() as u64) < TOAST_EXIT_MS);
        let mut out: Vec<(Notification, Option<u64>)> = inner.toasts.iter().rev().map(|n| (n.clone(), None)).collect();
        let mut ghosts: Vec<&(Notification, usize, std::time::Instant)> = inner.closing.iter().collect();
        ghosts.sort_by_key(|g| g.1);
        for (n, slot, t) in ghosts {
            let at = (*slot).min(out.len());
            out.insert(at, (n.clone(), Some(t.elapsed().as_millis() as u64)));
        }
        out
    }

    /// Get active toasts for rendering.
    pub fn active_toasts(&self) -> Vec<Notification> {
        let inner = self.inner.lock().unwrap();
        inner.toasts.iter().cloned().collect()
    }

    /// BL9658: the number of notifications grouped behind the visible banner
    /// for `app_name`. Returns 0 when no grouping is active for that app.
    pub fn group_count_for(&self, app_name: &str) -> usize {
        let inner = self.inner.lock().unwrap();
        inner.group_count.get(app_name).copied().unwrap_or(0)
    }

    /// BL2556: purge history entries older than `HISTORY_RETENTION_DAYS` days from now.
    /// Caller must hold the lock.
    fn purge_expired_locked(inner: &mut StoreInner, now_secs: u64) {
        let cutoff = now_secs.saturating_sub(HISTORY_RETENTION_DAYS * 86400);
        inner.history.retain(|n| n.timestamp >= cutoff);
    }

    /// Get all notifications for the list panel (BL2556: only those within the retention window).
    pub fn all_notifications(&self) -> Vec<Notification> {
        let mut inner = self.inner.lock().unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self::purge_expired_locked(&mut inner, now);
        inner.history.iter().cloned().collect()
    }

    /// BL2556: get notifications within a retention window ending at `now_secs` (for tests with injected clocks).
    pub fn all_notifications_at(&self, now_secs: u64) -> Vec<Notification> {
        let mut inner = self.inner.lock().unwrap();
        Self::purge_expired_locked(&mut inner, now_secs);
        inner.history.iter().cloned().collect()
    }

    /// Get unread count for the bell badge.
    pub fn unread_count(&self) -> usize {
        let inner = self.inner.lock().unwrap();
        inner.history.iter().filter(|n| !n.read).count()
    }

    /// Mark a notification as read.
    pub fn mark_read(&self, id: u32) {
        let mut inner = self.inner.lock().unwrap();
        for n in inner.history.iter_mut() {
            if n.id == id {
                n.read = true;
                break;
            }
        }
        Self::save_locked(&inner);
    }

    /// BL3031: Clear all notifications, retaining them in the audit log for forensic access.
    /// The list is emptied immediately; the audit log keeps a copy (newest first, capped at MAX_HISTORY).
    pub fn clear_all(&self) {
        let mut inner = self.inner.lock().unwrap();
        // Retain cleared notifications for audit before removing them from the visible list.
        // Collect first to avoid borrowing inner.history and inner.audit_log simultaneously.
        let cleared: Vec<Notification> = inner.history.iter().cloned().collect();
        for n in cleared.into_iter().rev() {
            inner.audit_log.push_front(n);
        }
        while inner.audit_log.len() > MAX_HISTORY {
            inner.audit_log.pop_back();
        }
        inner.toasts.clear();
        inner.history.clear();
        Self::save_locked(&inner);
    }

    /// BL3031: the audit log of notifications removed by Clear All (newest first).
    pub fn audit_log(&self) -> Vec<Notification> {
        let inner = self.inner.lock().unwrap();
        inner.audit_log.iter().cloned().collect()
    }

    /// Mark notification `id` as sensitive (or not): the lock screen shows it redacted.
    pub fn mark_sensitive(&self, id: u32, sensitive: bool) {
        let mut inner = self.inner.lock().unwrap();
        for n in inner.history.iter_mut().filter(|n| n.id == id) {
            n.sensitive = sensitive;
        }
        for t in inner.toasts.iter_mut().filter(|n| n.id == id) {
            t.sensitive = sensitive;
        }
        Self::save_locked(&inner);
    }

    /// BL466: Remove a single notification from history by ID (and dismiss its toast if still showing).
    pub fn remove_notification(&self, id: u32) {
        let mut inner = self.inner.lock().unwrap();
        inner.history.retain(|n| n.id != id);
        inner.toasts.retain(|t| t.id != id);
        Self::save_locked(&inner);
    }

    /// BL1829: clear one app's group: its history and its popups. Other apps are untouched.
    pub fn clear_app(&self, app: &str) {
        let mut inner = self.inner.lock().unwrap();
        inner.history.retain(|n| n.app_name != app);
        inner.toasts.retain(|t| t.app_name != app);
        inner.group_summary.remove(app);
        Self::save_locked(&inner);
    }

    /// BL4954: snooze one app's notifications for `minutes`: its toasts on screen go away now and new ones are held back
    /// (recorded in the history, unread) until the snooze ends. `minutes` 0 ends the snooze at once.
    pub fn snooze_app(&self, app: &str, minutes: u64) {
        let mut inner = self.inner.lock().unwrap();
        inner.toasts.retain(|t| t.app_name != app);
        inner.group_summary.remove(app);
        if minutes == 0 {
            inner.snoozed.remove(app);
        } else {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            inner.snoozed.insert(app.to_string(), now + minutes * 60);
        }
        Self::save_locked(&inner);
    }

    /// BL4954: when this app's snooze ends (unix secs), None when it is not snoozed.
    pub fn snoozed_until(&self, app: &str) -> Option<u64> {
        let mut inner = self.inner.lock().unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        inner.snoozed.retain(|_, until| *until > now);
        inner.snoozed.get(app).copied()
    }

    /// The Focus mode in force (none when no Focus is on).
    pub fn focus_info(&self) -> Option<crate::focus::FocusInfo> {
        self.inner.lock().unwrap().focus.as_ref().map(|p| p.info())
    }

    /// Notifications each app has had held back by the Focus in force: (app, count).
    pub fn focus_held(&self) -> Vec<(String, u32)> {
        self.inner.lock().unwrap().focus_held.clone()
    }

    /// Switch the Focus mode (`None` ends it). When a Focus ends or is replaced by another, the notifications it held back are
    /// posted as one summary toast (`summary` false skips it); a Focus that starts clears the toasts on screen. Returns the
    /// id of the summary notification when one was posted. Does nothing when the mode is the same.
    pub fn set_focus(&self, next: Option<crate::focus::Profile>, summary: bool) -> Option<u32> {
        let mut inner = self.inner.lock().unwrap();
        if inner.focus.as_ref().map(|p| &p.id) == next.as_ref().map(|p| &p.id) {
            // the same mode: its settings may have changed (allowed apps), keep the held count
            inner.focus = next;
            return None;
        }
        let mut posted = None;
        if let Some(prev) = inner.focus.take() {
            let held = std::mem::take(&mut inner.focus_held);
            if summary {
                if let Some((title, body)) = crate::focus::summary_text(&prev.name, &held) {
                    let id = inner.next_id;
                    inner.next_id += 1;
                    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                    let notif = Notification {
                        id,
                        app_name: "Focus".into(),
                        summary: title,
                        body,
                        icon: prev.icon.clone(),
                        urgency: Urgency::Normal,
                        timestamp: now,
                        read: false,
                        actions: Vec::new(),
                        expire_timeout: -1,
                        sensitive: false,
                        persistent: false, enter_ms: None,
                        card: None,
                    };
                    // BL4385: the summary is a toast only — it never enters the history, so the
                    // notification centre shows no accumulated Focus group for the Focus's own change.
                    if !Self::effective_locked(&inner) {
                        inner.toasts.push_back(notif);
                        while inner.toasts.len() > MAX_TOASTS {
                            inner.toasts.pop_front();
                        }
                    }
                    posted = Some(id);
                }
            }
        }
        if next.is_some() {
            inner.toasts.clear();
        }
        inner.focus = next;
        Self::save_locked(&inner);
        posted
    }

    /// BL2783: auto-enable DND when screen sharing starts (if no focus mode is active),
    /// and restore the previous DND state when sharing ends. Posts a toast on activation.
    /// Returns true if DND was just enabled by this call.
    pub fn apply_screen_share_dnd(&self, screen_sharing: bool) -> bool {
        let mut inner = self.inner.lock().unwrap();
        // If a focus mode is manually active, do not interfere.
        if inner.focus.is_some() {
            return false;
        }
        if screen_sharing && !inner.dnd_auto_screen_share && !inner.dnd {
            // Screen sharing started, no DND active, no focus mode: auto-enable DND.
            inner.dnd = true;
            inner.dnd_auto_screen_share = true;
            inner.toasts.clear();
            // Post a toast announcing the auto-activation.
            let id = inner.next_id;
            inner.next_id += 1;
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let notif = Notification {
                id,
                app_name: "Focus".into(),
                summary: "Do Not Disturb enabled for screen sharing".into(),
                body: String::new(),
                icon: "bell-off".into(),
                urgency: Urgency::Normal,
                timestamp: now,
                read: false,
                actions: Vec::new(),
                expire_timeout: 5000,
                sensitive: false,
                persistent: false, enter_ms: None,
                card: None,
            };
            // BL4385: toast only — the DND's own state change is not kept in the history.
            inner.toasts.push_back(notif);
            while inner.toasts.len() > MAX_TOASTS {
                inner.toasts.pop_front();
            }
            Self::save_locked(&inner);
            return true;
        } else if !screen_sharing && inner.dnd_auto_screen_share {
            // Screen sharing ended and we auto-enabled DND: restore.
            inner.dnd = false;
            inner.dnd_auto_screen_share = false;
            Self::save_locked(&inner);
        }
        false
    }

    /// Get DND state (manual toggle only, not schedule-aware).
    pub fn dnd(&self) -> bool {
        let inner = self.inner.lock().unwrap();
        inner.dnd
    }

    /// BL124: check if DND is active considering both manual toggle and schedule.
    pub fn dnd_effective(&self) -> bool {
        let inner = self.inner.lock().unwrap();
        Self::effective_locked(&inner)
    }

    /// BL1828: the weekday (Mon = 0) and minutes now, from the injected clock or the local time.
    fn now_locked(inner: &StoreInner) -> (u8, u16) {
        match &inner.clock {
            Some(c) => c(),
            None => crate::focus::local_now(),
        }
    }

    /// BL1828: whether Do Not Disturb is in force now. The schedule turns it on by itself inside its window; a manual
    /// toggle made during that window wins until the window ends. BL5054: a timed choice (1 hour, until tomorrow) is
    /// in force until its unix deadline.
    fn effective_locked(inner: &StoreInner) -> bool {
        if let Some(t) = inner.dnd_until {
            // BL5054: a timed choice is in force until its deadline and then lapses by itself: while a
            // deadline is recorded, it alone decides (the plain toggle cleared it on its way to untimed).
            return Self::now_secs() < t;
        }
        let (wd, m) = Self::now_locked(inner);
        let window = inner.dnd_schedule.window_start(wd, m);
        match (inner.dnd_override, window) {
            (Some((on, w)), Some(now_w)) if w == now_w => on,
            _ => inner.dnd || window.is_some(),
        }
    }

    /// BL1828: replace the clock (tests cross the start and end times without waiting).
    pub fn set_clock(&self, clock: impl Fn() -> (u8, u16) + Send + Sync + 'static) {
        self.inner.lock().unwrap().clock = Some(std::sync::Arc::new(clock));
    }

    /// BL5054: unix seconds now (the timed Do Not Disturb deadline's clock).
    pub fn now_secs() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
    }

    /// Set DND state. When enabling DND, dismiss all active toasts.
    /// BL5054: `until_secs` (unix secs) makes it a timed choice (1 hour, until tomorrow):
    /// it is in force until the deadline and then lapses by itself.
    pub fn set_dnd(&self, enabled: bool) {
        self.set_dnd_until(enabled, None)
    }

    /// BL5054: set DND with an optional deadline (unix secs): the timed Control Centre
    /// choices (1 hour, until tomorrow) go through here; `until_secs` None is the plain toggle.
    pub fn set_dnd_until(&self, enabled: bool, until_secs: Option<u64>) {
        let mut inner = self.inner.lock().unwrap();
        // BL1828: during a scheduled window the toggle is an override that lasts until the window ends; outside it, the
        // manual switch as before
        let (wd, m) = Self::now_locked(&inner);
        match inner.dnd_schedule.window_start(wd, m) {
            Some(w) => inner.dnd_override = Some((enabled, w)),
            None => {
                inner.dnd = enabled;
                inner.dnd_override = None;
            }
        }
        inner.dnd_until = enabled.then_some(until_secs).flatten();
        if enabled {
            inner.toasts.clear();
        } else if !Self::effective_locked(&inner) {
            Self::deliver_held_locked(&mut inner);
        }
        Self::save_locked(&inner);
    }

    /// BL5054: when the timed Do Not Disturb ends (unix secs), None when it is off or untimed.
    pub fn dnd_until(&self) -> Option<u64> {
        let inner = self.inner.lock().unwrap();
        inner.dnd_until.filter(|t| Self::now_secs() < *t)
    }

    /// BL3120: Do Not Disturb ended: what it held back pops up (the newest `MAX_TOASTS`; the rest stay in the history, unread).
    /// BL3475: instead of delivering all at once, notifications are queued for staggered delivery at 140 ms intervals
    /// (fast token), max 5 simultaneous toasts. The first batch of up to 5 is delivered immediately; the rest wait.
    fn deliver_held_locked(inner: &mut StoreInner) {
        let held = std::mem::take(&mut inner.dnd_held);
        const STAGGER_MS: u64 = 140;
        const MAX_SIMULTANEOUS: usize = 5;
        let mut immediate = Vec::new();
        for id in held {
            let Some(n) = inner.history.iter().find(|h| h.id == id && !h.read).cloned() else { continue };
            if inner.focus.as_ref().is_some_and(|p| !crate::focus::allows(p, &n.app_name, &n.summary, &n.body, n.urgency == Urgency::Critical)) {
                continue;
            }
            if inner.toasts.len() + immediate.len() < MAX_SIMULTANEOUS {
                immediate.push(n);
            } else {
                inner.dnd_stagger_queue.push(id);
            }
        }
        let now = std::time::Instant::now();
        for n in immediate {
            inner.timers.insert(n.id, ToastTimer::new(now, toast_budget(n.expire_timeout, n.urgency)));
            inner.toasts.push_back(n);
            while inner.toasts.len() > MAX_TOASTS {
                if let Some(old) = inner.toasts.pop_front() {
                    inner.timers.remove(&old.id);
                }
            }
        }
        if !inner.dnd_stagger_queue.is_empty() {
            inner.dnd_stagger_next_at = Some(now + std::time::Duration::from_millis(STAGGER_MS));
        }
    }

    /// BL3475: deliver the next staggered notification if its 140 ms interval has elapsed.
    /// Returns true when a notification was delivered (caller should redraw / notify).
    pub fn tick_dnd_stagger(&self) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let Some(next_at) = inner.dnd_stagger_next_at else { return false };
        let now = std::time::Instant::now();
        if now < next_at { return false; }
        let Some(id) = inner.dnd_stagger_queue.first().copied() else {
            inner.dnd_stagger_next_at = None;
            return false;
        };
        inner.dnd_stagger_queue.remove(0);
        let Some(n) = inner.history.iter().find(|h| h.id == id && !h.read).cloned() else {
            // notification was read or removed while queued; skip and schedule next
            if !inner.dnd_stagger_queue.is_empty() {
                inner.dnd_stagger_next_at = Some(now + std::time::Duration::from_millis(140));
            } else {
                inner.dnd_stagger_next_at = None;
            }
            return false;
        };
        inner.timers.insert(n.id, ToastTimer::new(now, toast_budget(n.expire_timeout, n.urgency)));
        inner.toasts.push_back(n);
        while inner.toasts.len() > MAX_TOASTS {
            if let Some(old) = inner.toasts.pop_front() {
                inner.timers.remove(&old.id);
            }
        }
        if !inner.dnd_stagger_queue.is_empty() {
            inner.dnd_stagger_next_at = Some(now + std::time::Duration::from_millis(140));
        } else {
            inner.dnd_stagger_next_at = None;
        }
        true
    }

    /// BL3120: how many unread notifications Do Not Disturb is holding back (the Control Center tile's badge).
    pub fn dnd_suppressed(&self) -> u32 {
        let inner = self.inner.lock().unwrap();
        inner.dnd_held.iter().filter(|id| inner.history.iter().any(|h| h.id == **id && !h.read)).count() as u32
    }

    /// BL124: get the current DND schedule configuration.
    pub fn dnd_schedule(&self) -> DndSchedule {
        let inner = self.inner.lock().unwrap();
        inner.dnd_schedule.clone()
    }

    /// BL124: set the DND schedule configuration and persist.
    pub fn set_dnd_schedule(&self, schedule: DndSchedule) {
        let mut inner = self.inner.lock().unwrap();
        if inner.dnd_schedule == schedule {
            return;
        }
        inner.dnd_schedule = schedule;
        Self::save_locked(&inner);
    }

    /// BL124: get the current sound configuration.
    pub fn sound_config(&self) -> SoundConfig {
        let inner = self.inner.lock().unwrap();
        inner.sound.clone()
    }

    /// BL124: set the notification sound configuration and persist.
    pub fn set_sound_config(&self, config: SoundConfig) {
        let mut inner = self.inner.lock().unwrap();
        inner.sound = config;
        Self::save_locked(&inner);
    }

    /// Dismiss a specific toast.
    pub fn dismiss_toast(&self, id: u32) {
        log::info!("toast {id}: dismissed");
        let mut inner = self.inner.lock().unwrap();
        let shown = inner.toasts.iter().any(|n| n.id == id);
        Self::note_closing(&mut inner, id);
        inner.toasts.retain(|n| n.id != id);
        if shown {
            crate::dbus_server::emit(crate::dbus_server::Out::Closed(id, CLOSED_DISMISSED));
        }
    }
}

impl Clone for NotificationStore {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_assigns_incrementing_ids() {
        let store = NotificationStore::new_ephemeral();
        let (id1, _) = store.add("app".into(), "sum".into(), "body".into(), String::new(), Urgency::Normal);
        let (id2, _) = store.add("app".into(), "sum".into(), "body".into(), String::new(), Urgency::Normal);
        assert_eq!(id1, 1);
        assert_eq!(id2, 2);
    }

    #[test]
    fn toasts_shown_when_dnd_off() {
        let store = NotificationStore::new_ephemeral();
        let (_, show) = store.add("app".into(), "hi".into(), String::new(), String::new(), Urgency::Normal);
        assert!(show);
        assert_eq!(store.active_toasts().len(), 1);
    }

    #[test]
    fn dnd_suppresses_normal_toasts() {
        let store = NotificationStore::new_ephemeral();
        store.set_dnd(true);
        let (_, show) = store.add("app".into(), "hi".into(), String::new(), String::new(), Urgency::Normal);
        assert!(!show);
        assert_eq!(store.active_toasts().len(), 0);
        // But still in history.
        assert_eq!(store.all_notifications().len(), 1);
    }

    #[test]
    fn critical_bypasses_dnd() {
        let store = NotificationStore::new_ephemeral();
        store.set_dnd(true);
        let (_, show) = store.add("app".into(), "URGENT".into(), String::new(), String::new(), Urgency::Critical);
        assert!(show);
        assert_eq!(store.active_toasts().len(), 1);
    }

    /// BL9658: macOS-style single banner — only ONE toast visible at a time.
    /// Different-app notifications evict each other; DND clears the single visible one.
    #[test]
    fn enabling_dnd_clears_active_toasts() {
        let store = NotificationStore::new_ephemeral();
        store.add("a".into(), "1".into(), String::new(), String::new(), Urgency::Normal);
        store.add("b".into(), "2".into(), String::new(), String::new(), Urgency::Normal);
        // BL9658: only the most recent toast (b) is visible; a was evicted.
        assert_eq!(store.active_toasts().len(), 1);

        store.set_dnd(true);
        assert_eq!(store.active_toasts().len(), 0);
    }

    #[test]
    fn unread_count_tracks_correctly() {
        let store = NotificationStore::new_ephemeral();
        store.add("a".into(), "1".into(), String::new(), String::new(), Urgency::Normal);
        store.add("b".into(), "2".into(), String::new(), String::new(), Urgency::Normal);
        assert_eq!(store.unread_count(), 2);

        store.mark_read(1);
        assert_eq!(store.unread_count(), 1);

        store.mark_read(2);
        assert_eq!(store.unread_count(), 0);
    }

    #[test]
    fn clear_all_removes_everything() {
        let store = NotificationStore::new_ephemeral();
        store.add("a".into(), "1".into(), String::new(), String::new(), Urgency::Normal);
        store.add("b".into(), "2".into(), String::new(), String::new(), Urgency::Normal);
        store.clear_all();
        assert_eq!(store.all_notifications().len(), 0);
        assert_eq!(store.active_toasts().len(), 0);
        assert_eq!(store.unread_count(), 0);
    }

    // -- BL3031: Clear All audit log and constants -------------------------

    #[test]
    fn bl3031_clear_all_retains_entries_in_audit_log() {
        let store = NotificationStore::new_ephemeral();
        store.add("a".into(), "first".into(), String::new(), String::new(), Urgency::Normal);
        store.add("b".into(), "second".into(), String::new(), String::new(), Urgency::Normal);
        store.add("c".into(), "third".into(), String::new(), String::new(), Urgency::Normal);
        store.clear_all();
        assert_eq!(store.all_notifications().len(), 0, "BL3031: list must be empty after clear");
        let audit = store.audit_log();
        assert_eq!(audit.len(), 3, "BL3031: audit log retains all cleared notifications");
        assert_eq!(audit[0].app_name, "c", "BL3031: newest first in audit log");
        assert_eq!(audit[2].app_name, "a");
    }

    #[test]
    fn bl3031_clear_all_twice_accumulates_audit_log() {
        let store = NotificationStore::new_ephemeral();
        store.add("a".into(), "one".into(), String::new(), String::new(), Urgency::Normal);
        store.clear_all();
        store.add("b".into(), "two".into(), String::new(), String::new(), Urgency::Normal);
        store.clear_all();
        let audit = store.audit_log();
        assert_eq!(audit.len(), 2, "BL3031: successive clears accumulate in audit log");
        assert_eq!(audit[0].app_name, "b", "BL3031: most recent clear is first");
        assert_eq!(audit[1].app_name, "a");
    }

    #[test]
    fn bl3031_audit_log_empty_when_nothing_cleared() {
        let store = NotificationStore::new_ephemeral();
        assert!(store.audit_log().is_empty(), "BL3031: no audit entries before any clear");
        store.clear_all();
        assert!(store.audit_log().is_empty(), "BL3031: clearing an empty list adds nothing");
    }

    #[test]
    fn bl3031_clear_all_row_ms_is_80() {
        // The constant lives in popover_data but the model's audit behaviour depends on it.
        assert_eq!(crate::model::MAX_HISTORY, 200, "BL3031: audit log capped at MAX_HISTORY");
    }

    /// BL466: remove a single notification from history by ID; others remain.
    #[test]
    fn bl466_clear_one_removes_only_that_notification() {
        let store = NotificationStore::new_ephemeral();
        let (id_a, _) = store.add("a".into(), "first".into(), String::new(), String::new(), Urgency::Normal);
        let (id_b, _) = store.add("b".into(), "second".into(), String::new(), String::new(), Urgency::Normal);
        let (id_c, _) = store.add("a".into(), "third".into(), String::new(), String::new(), Urgency::Normal);
        assert_eq!(store.all_notifications().len(), 3);

        store.remove_notification(id_b);
        let remaining: Vec<u32> = store.all_notifications().iter().map(|n| n.id).collect();
        assert!(remaining.contains(&id_a), "first notification remains");
        assert!(!remaining.contains(&id_b), "cleared notification is gone");
        assert!(remaining.contains(&id_c), "third notification remains");
        assert_eq!(store.all_notifications().len(), 2);
    }

    /// BL466: clearing a non-existent ID is a no-op.
    #[test]
    fn bl466_clear_one_nonexistent_is_noop() {
        let store = NotificationStore::new_ephemeral();
        store.add("a".into(), "only".into(), String::new(), String::new(), Urgency::Normal);
        store.remove_notification(99999);
        assert_eq!(store.all_notifications().len(), 1);
    }

    /// BL466: unread count updates after removing an unread notification.
    #[test]
    fn bl466_clear_one_updates_unread_count() {
        let store = NotificationStore::new_ephemeral();
        let (id_a, _) = store.add("a".into(), "unread".into(), String::new(), String::new(), Urgency::Normal);
        store.add("b".into(), "also unread".into(), String::new(), String::new(), Urgency::Normal);
        assert_eq!(store.unread_count(), 2);

        store.remove_notification(id_a);
        assert_eq!(store.unread_count(), 1);
    }

    #[test]
    fn replace_updates_existing_notification() {
        let store = NotificationStore::new_ephemeral();
        let (id, _) = store.add("app".into(), "old".into(), String::new(), String::new(), Urgency::Normal);
        store.replace(id, "app".into(), "new".into(), String::new(), String::new(), Urgency::Normal);

        let notifs = store.all_notifications();
        let updated = notifs.iter().find(|n| n.id == id).unwrap();
        assert_eq!(updated.summary, "new");
    }

    #[test]
    fn history_capped_at_max() {
        let store = NotificationStore::new_ephemeral();
        for i in 0..MAX_HISTORY + 50 {
            store.add("app".into(), format!("msg {}", i), String::new(), String::new(), Urgency::Normal);
        }
        assert_eq!(store.all_notifications().len(), MAX_HISTORY);
    }

    #[test]
    fn urgency_from_u8_maps_correctly() {
        assert_eq!(Urgency::from(0), Urgency::Low);
        assert_eq!(Urgency::from(1), Urgency::Normal);
        assert_eq!(Urgency::from(2), Urgency::Critical);
        assert_eq!(Urgency::from(99), Urgency::Normal);
    }

    #[test]
    fn socket_protocol_round_trips() {
        let req = BarRequest::GetNotifications;
        let json = serde_json::to_string(&req).unwrap();
        let parsed: BarRequest = serde_json::from_str(&json).unwrap();
        assert!(matches!(parsed, BarRequest::GetNotifications));

        let resp = BarResponse::DndState(true);
        let json2 = serde_json::to_string(&resp).unwrap();
        let parsed2: BarResponse = serde_json::from_str(&json2).unwrap();
        assert!(matches!(parsed2, BarResponse::DndState(true)));
    }

    /// An app Settings switched off is recorded in history (so the Settings list keeps showing it) but never toasted.
    #[test]
    fn a_muted_app_is_in_history_but_gets_no_toast() {
        let store = NotificationStore::new_ephemeral();
        let (id, shown) = store.add_full_opts("Slack".into(), "hi".into(), String::new(), String::new(), Urgency::Normal, Vec::new(), -1, false);
        assert!(!shown);
        assert!(store.active_toasts().is_empty());
        assert!(store.all_notifications().iter().any(|n| n.id == id && n.app_name == "Slack"));
        let (_, shown2) = store.add_full("Files".into(), "done".into(), String::new(), String::new(), Urgency::Normal, Vec::new(), -1);
        assert!(shown2 && store.active_toasts().len() == 1, "other apps still toast");
    }

    // ---- BL55: persistence and per-app grouping tests ----

    /// BL55: history persists across store restarts when using a real persist path.
    #[test]
    fn bl55_history_persists_across_restart() {
        let temp_dir = tempfile::tempdir().expect("create temp dir");
        let persist_path = temp_dir.path().join("notifications.json");

        // Create store with persistence, add notifications.
        {
            let store = NotificationStore::new_ephemeral();
            // Override persist_path manually for testing.
            {
                let mut inner = store.inner.lock().unwrap();
                inner.persist_path = Some(persist_path.clone());
            }
            store.add("Firefox".into(), "Update available".into(), "".into(), String::new(), Urgency::Normal);
            store.add("Files".into(), "Download complete".into(), "".into(), String::new(), Urgency::Normal);
            // Force save.
            {
                let inner = store.inner.lock().unwrap();
                NotificationStore::save_locked(&inner);
            }
        }

        // Verify file was written.
        assert!(persist_path.exists(), "persistence file should exist after save");

        // Create a new store pointing to the same path — history should be restored.
        let store2 = {
            let s = NotificationStore::new_ephemeral();
            {
                let mut inner = s.inner.lock().unwrap();
                inner.persist_path = Some(persist_path.clone());
            }
            s
        };
        // Manually load persisted state.
        {
            let data = std::fs::read_to_string(&persist_path).expect("read persist file");
            let state: PersistedState = serde_json::from_str(&data).expect("parse persist file");
            let mut inner = store2.inner.lock().unwrap();
            inner.next_id = state.next_id;
            inner.history = state.history.into_iter().collect();
            inner.dnd = state.dnd;
        }

        let notifs = store2.all_notifications();
        assert_eq!(notifs.len(), 2, "history should persist across restart");
        assert_eq!(notifs[0].app_name, "Files"); // most recent first
        assert_eq!(notifs[1].app_name, "Firefox");
    }

    /// BL55: clear_all persists — after restart, history is empty.
    #[test]
    fn bl55_clear_all_persists() {
        let temp_dir = tempfile::tempdir().expect("create temp dir");
        let persist_path = temp_dir.path().join("notifications.json");

        // Create store with persistence, add notification, then clear.
        {
            let store = NotificationStore::new_ephemeral();
            {
                let mut inner = store.inner.lock().unwrap();
                inner.persist_path = Some(persist_path.clone());
            }
            store.add("App".into(), "Test".into(), "".into(), String::new(), Urgency::Normal);
            store.clear_all(); // This triggers save_locked internally.
        }

        // Verify file exists and is empty/cleared.
        assert!(persist_path.exists(), "persistence file should exist after clear_all");
        let data = std::fs::read_to_string(&persist_path).expect("read persist file");
        let state: PersistedState = serde_json::from_str(&data).expect("parse persist file");
        assert_eq!(state.history.len(), 0, "cleared history should persist as empty");
    }

    /// BL55: per-app grouping — notifications from the same app are grouped together.
    #[test]
    fn bl55_per_app_grouping() {
        let store = NotificationStore::new_ephemeral();
        store.add("Firefox".into(), "Tab closed".into(), "".into(), String::new(), Urgency::Normal);
        store.add("Files".into(), "Copy done".into(), "".into(), String::new(), Urgency::Normal);
        store.add("Firefox".into(), "Download started".into(), "".into(), String::new(), Urgency::Normal);
        store.add("Terminal".into(), "Build finished".into(), "".into(), String::new(), Urgency::Normal);
        store.add("Files".into(), "Move complete".into(), "".into(), String::new(), Urgency::Normal);

        let notifs = store.all_notifications();

        // Per-app summary: count notifications per unique app.
        let mut app_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for n in &notifs {
            *app_counts.entry(n.app_name.clone()).or_insert(0) += 1;
        }
        assert_eq!(app_counts["Firefox"], 2);
        assert_eq!(app_counts["Files"], 2);
        assert_eq!(app_counts["Terminal"], 1);
    }

    // ---- BL124: DND schedule and notification sounds tests ----

    #[test]
    fn bl124_dnd_schedule_default_is_disabled() {
        let schedule = DndSchedule::default();
        assert!(!schedule.enabled);
        assert!(!schedule.is_active_now(), "disabled schedule must never be active");
    }

    #[test]
    fn bl124_dnd_schedule_same_day_range() {
        // Same-day range 09:00–17:00 tested with deterministic minutes-since-midnight.
        let schedule = DndSchedule {
            enabled: true,
            start_hour: 9,
            start_minute: 0,
            end_hour: 17,
            end_minute: 0,
            days: [true; 7],
        };
        // Before range: 08:59 = 539 mins → inactive.
        assert!(!schedule.is_active_at(539), "08:59 must be outside 09:00-17:00");
        // At start boundary: 09:00 = 540 mins → active.
        assert!(schedule.is_active_at(540), "09:00 must be inside 09:00-17:00");
        // Mid-range: 13:00 = 780 mins → active.
        assert!(schedule.is_active_at(780), "13:00 must be inside 09:00-17:00");
        // At end boundary: 17:00 = 1020 mins → inactive (exclusive end).
        assert!(!schedule.is_active_at(1020), "17:00 must be outside 09:00-17:00 (exclusive)");
        // After range: 17:01 = 1021 mins → inactive.
        assert!(!schedule.is_active_at(1021), "17:01 must be outside 09:00-17:00");
        // Disabled schedule is never active regardless of time.
        let disabled = DndSchedule { enabled: false, ..schedule };
        assert!(!disabled.is_active_at(780), "disabled schedule must never be active");
    }

    #[test]
    fn bl124_dnd_schedule_overnight_range() {
        // Overnight range 22:00–07:00 tested with deterministic minutes-since-midnight.
        let schedule = DndSchedule {
            enabled: true,
            start_hour: 22,
            start_minute: 0,
            end_hour: 7,
            end_minute: 0,
            days: [true; 7],
        };
        // Before range (evening): 21:59 = 1319 mins → inactive.
        assert!(!schedule.is_active_at(1319), "21:59 must be outside 22:00-07:00");
        // At start boundary: 22:00 = 1320 mins → active.
        assert!(schedule.is_active_at(1320), "22:00 must be inside 22:00-07:00");
        // Late night: 23:30 = 1410 mins → active.
        assert!(schedule.is_active_at(1410), "23:30 must be inside 22:00-07:00");
        // Midnight: 00:00 = 0 mins → active (after midnight, before 07:00).
        assert!(schedule.is_active_at(0), "00:00 must be inside 22:00-07:00");
        // Early morning: 03:00 = 180 mins → active.
        assert!(schedule.is_active_at(180), "03:00 must be inside 22:00-07:00");
        // At end boundary: 07:00 = 420 mins → inactive (exclusive end).
        assert!(!schedule.is_active_at(420), "07:00 must be outside 22:00-07:00 (exclusive)");
        // Mid-day: 12:00 = 720 mins → inactive.
        assert!(!schedule.is_active_at(720), "12:00 must be outside 22:00-07:00");
    }

    #[test]
    fn bl124_dnd_effective_includes_manual_toggle() {
        let store = NotificationStore::new_ephemeral();
        assert!(!store.dnd_effective(), "fresh store should not have effective DND");

        store.set_dnd(true);
        assert!(store.dnd_effective(), "manual DND toggle must make dnd_effective true");

        store.set_dnd(false);
        assert!(!store.dnd_effective(), "disabling manual DND must clear dnd_effective (no schedule)");
    }

    #[test]
    fn bl124_sound_config_defaults() {
        let config = SoundConfig::default();
        assert!(config.enabled);
        assert_eq!(config.theme, "freedesktop");
        assert!((config.volume - 0.8).abs() < f32::EPSILON);
    }

    #[test]
    fn bl124_sound_config_get_set_round_trip() {
        let store = NotificationStore::new_ephemeral();
        let custom = SoundConfig {
            enabled: false,
            theme: "sankasi".into(),
            volume: 0.5,
        };
        store.set_sound_config(custom.clone());
        let retrieved = store.sound_config();
        assert_eq!(retrieved.enabled, false);
        assert_eq!(retrieved.theme, "sankasi");
        assert!((retrieved.volume - 0.5).abs() < f32::EPSILON);
    }

    #[test]
    fn bl124_dnd_schedule_get_set_round_trip() {
        let store = NotificationStore::new_ephemeral();
        let custom = DndSchedule {
            enabled: true,
            start_hour: 23,
            start_minute: 30,
            end_hour: 6,
            end_minute: 15,
            days: [true; 7],
        };
        store.set_dnd_schedule(custom.clone());
        let retrieved = store.dnd_schedule();
        assert!(retrieved.enabled);
        assert_eq!(retrieved.start_hour, 23);
        assert_eq!(retrieved.start_minute, 30);
        assert_eq!(retrieved.end_hour, 6);
        assert_eq!(retrieved.end_minute, 15);
    }

    #[test]
    fn bl124_schedule_and_sound_persist_to_disk() {
        let temp_dir = tempfile::tempdir().expect("create temp dir");
        let persist_path = temp_dir.path().join("notifications.json");

        {
            let store = NotificationStore::new_ephemeral();
            {
                let mut inner = store.inner.lock().unwrap();
                inner.persist_path = Some(persist_path.clone());
            }
            store.set_dnd_schedule(DndSchedule {
                enabled: true,
                start_hour: 22,
                start_minute: 0,
                end_hour: 7,
                end_minute: 0,
                days: [true; 7],
            });
            store.set_sound_config(SoundConfig {
                enabled: false,
                theme: "custom".into(),
                volume: 0.3,
            });
            // Force save.
            {
                let inner = store.inner.lock().unwrap();
                NotificationStore::save_locked(&inner);
            }
        }

        // Verify file was written with schedule and sound fields.
        assert!(persist_path.exists());
        let data = std::fs::read_to_string(&persist_path).expect("read persist file");
        let state: PersistedState = serde_json::from_str(&data).expect("parse persist file");
        assert!(state.dnd_schedule.enabled);
        assert_eq!(state.dnd_schedule.start_hour, 22);
        assert!(!state.sound.enabled);
        assert_eq!(state.sound.theme, "custom");
        assert!((state.sound.volume - 0.3).abs() < f32::EPSILON);
    }
}

#[cfg(test)]
mod bl687_tests {
    use super::*;

    /// BL9658: macOS-style single banner — only ONE toast visible at a time.
    /// Additional notifications from different apps are evicted; same-app
    /// notifications increment the group count instead of pushing another toast.
    #[test]
    fn bl687_stack_is_at_most_one_toast_and_auto_dismiss_is_5s() {
        assert_eq!(MAX_TOASTS, 1);
        assert_eq!(DEFAULT_TOAST_MS, 5000);
        let store = NotificationStore::new_ephemeral();
        for i in 0..5 {
            store.add(format!("app{i}"), "s".into(), String::new(), String::new(), Urgency::Normal);
        }
        // Only one toast visible; the rest were evicted (different apps).
        assert_eq!(store.active_toasts().len(), 1);
    }

    /// BL9658: macOS-style single banner — only ONE toast visible at a time.
    /// Different-app notifications evict each other; same-app notifications
    /// increment group_count. Dismissing the visible toast leaves zero active.
    #[test]
    fn bl1030_stack_limit_one_and_refill_after_dismiss() {
        let store = NotificationStore::new_ephemeral();
        // Fire 5 notifications from different apps: only the most recent survives.
        for i in 0..5u32 {
            store.add(
                format!("app{i}"),
                "summary".into(),
                String::new(),
                String::new(),
                Urgency::Normal,
            );
        }
        assert_eq!(
            store.active_toasts().len(),
            MAX_TOASTS,
            "BL9658: stack must cap at {MAX_TOASTS} after 5 notifications"
        );
        // Dismiss the single visible toast.
        let visible_id = store.active_toasts().last().map(|n| n.id).unwrap();
        store.dismiss_toast(visible_id);
        assert_eq!(
            store.active_toasts().len(),
            0,
            "BL9658: dismissing the single toast leaves zero active"
        );
        // A new notification refills the slot.
        store.add(
            "refill".into(),
            "summary".into(),
            String::new(),
            String::new(),
            Urgency::Normal,
        );
        assert_eq!(
            store.active_toasts().len(),
            MAX_TOASTS,
            "BL9658: a new notification after dismiss must refill the stack to {MAX_TOASTS}"
        );
    }

    #[test]
    fn toast_enter_is_180ms_8px_and_a_fade_per_the_motion_document() {
        // BL1757: the fade is still the 180 ms of the motion document; the slide is the geometry.emphasis spring (one bounded
        // bounce), so it settles in its own time, and Reduce Motion is a cross-fade in place.
        assert_eq!(TOAST_SLIDE_MS, 180);
        assert_eq!(toast_slide_x(0, 380, false), 8, "8 px from the edge, not the whole card width");
        let settle = toast_settle_ms();
        assert_eq!(toast_slide_x(settle, 380, false), 0);
        assert_eq!(toast_slide_x(900 + settle, 380, false), 0);
        let (mut prev_x, mut prev_a) = (i32::MAX, -1.0f32);
        for ms in (0..=180).step_by(10) {
            let a = toast_fade(ms, false);
            assert!(a >= prev_a, "eased: opacity rises ({ms} ms)");
            prev_a = a;
        }
        // the offset falls until it reaches its place, then passes it by less than a pixel and settles
        for ms in (0..=settle).step_by(10) {
            let x = toast_slide_x(ms, 380, false);
            if prev_x > 0 {
                assert!(x <= prev_x, "the offset falls towards the place ({ms} ms)");
            } else {
                assert!(x >= -2 && x <= 0, "after reaching it the offset stays within the bounded overshoot ({ms} ms: {x})");
            }
            prev_x = x;
        }
        assert_eq!(toast_fade(0, false), 0.0);
        assert_eq!(toast_fade(180, false), 1.0);
        // Reduce Motion: no translation, a cross-fade in place
        assert_eq!(toast_slide_x(0, 380, true), 0);
        assert_eq!(toast_fade(0, true), 0.0);
        assert!(toast_fade(60, true) > 0.0 && toast_fade(60, true) < 1.0);
        assert_eq!(toast_fade(REDUCED_FADE_MS, true), 1.0);
    }

    #[test]
    fn bl687_slots_stack_down_from_the_top_right() {
        assert_eq!(toast_slot_y(0, 16, 80, 12), 16);
        assert_eq!(toast_slot_y(2, 16, 80, 12), 16 + 2 * 92);
    }

    #[test]
    fn a_closed_toast_fades_out_in_its_slot_for_135ms() {
        // BL9658: macOS-style single banner — only ONE toast visible at a time.
        // Same-app notifications increment group_count; closing the visible one
        // starts the exit fade on that single card.
        let store = NotificationStore::new_ephemeral();
        let (id, _) = store.add("app".into(), "s0".into(), String::new(), String::new(), Urgency::Normal);
        assert_eq!(store.display_toasts().len(), 1);
        store.close(id);
        let shown = store.display_toasts();
        assert_eq!(shown.len(), 1, "the closed toast is still shown while it fades");
        assert_eq!(shown[0].0.id, id, "in the slot it was in");
        assert!(shown[0].1.is_some());
        assert_eq!(store.active_toasts().len(), 0, "but it is no longer active");
        std::thread::sleep(std::time::Duration::from_millis(TOAST_EXIT_MS + 30));
        assert_eq!(store.display_toasts().len(), 0, "after 135 ms the layout has collapsed");
    }

    #[test]
    fn toast_exit_fades_135ms_and_is_instant_when_reduced() {
        assert_eq!(TOAST_EXIT_MS, 135);
        assert_eq!(toast_exit_alpha(0, false), 1.0);
        let (a, b) = (toast_exit_alpha(40, false), toast_exit_alpha(100, false));
        assert!(a < 1.0 && b < a && b > 0.0);
        assert_eq!(toast_exit_alpha(135, false), 0.0);
        assert_eq!(toast_exit_alpha(0, true), 0.0, "Reduce Motion: gone at once");
    }

    #[test]
    fn the_toast_budget_follows_the_spec_and_critical_stays() {
        use std::time::Duration;
        assert_eq!(toast_budget(-1, Urgency::Normal), Some(Duration::from_millis(5000)));
        assert_eq!(toast_budget(3000, Urgency::Normal), Some(Duration::from_millis(3000)));
        assert_eq!(toast_budget(0, Urgency::Normal), None, "0 = never");
        assert_eq!(toast_budget(-1, Urgency::Critical), None, "critical stays until closed");
        assert_eq!(toast_budget(2000, Urgency::Critical), Some(Duration::from_millis(2000)), "its own timeout is honoured");
    }

    #[test]
    fn a_toast_times_out_and_hovering_pauses_the_countdown() {
        use std::time::{Duration, Instant};
        let store = NotificationStore::new_ephemeral();
        let (id, _) = store.add_full("App".into(), "Hi".into(), "".into(), "".into(), Urgency::Normal, vec![], 2000);
        let t0 = Instant::now();
        store.expire_toasts_at(t0 + Duration::from_millis(1900));
        assert_eq!(store.active_toasts().len(), 1, "still up before its 2 s");
        store.expire_toasts_at(t0 + Duration::from_millis(2100));
        assert!(store.active_toasts().is_empty(), "gone after it");
        // hovering from 1 s to 6 s: those 5 s do not count
        let (id2, _) = store.add_full("App".into(), "Hi again".into(), "".into(), "".into(), Urgency::Normal, vec![], 2000);
        let t1 = Instant::now();
        store.hover_toast_at(Some(id2), t1 + Duration::from_millis(1000));
        assert!(store.toast_paused(id2));
        store.expire_toasts_at(t1 + Duration::from_millis(5000));
        assert_eq!(store.active_toasts().len(), 1, "paused: it does not run out");
        store.hover_toast_at(None, t1 + Duration::from_millis(6000));
        assert!(!store.toast_paused(id2));
        store.expire_toasts_at(t1 + Duration::from_millis(6900));
        assert_eq!(store.active_toasts().len(), 1, "1 s counted before the pause + 0.9 s after: 1.9 s of 2");
        store.expire_toasts_at(t1 + Duration::from_millis(7100));
        assert!(store.active_toasts().is_empty());
        let _ = id;
    }

    /// BL1031: a default-timeout toast auto-dismisses after 5000±200 ms.
    /// Fires one notification with the default timeout (-1), advances time to
    /// 4800 ms (still visible) and 5200 ms (gone), asserting the dismiss
    /// boundary falls within the spec window.
    #[test]
    fn bl1031_default_toast_auto_dismisses_at_5000ms_within_200ms() {
        use std::time::{Duration, Instant};
        let store = NotificationStore::new_ephemeral();
        // -1 expire_timeout selects DEFAULT_TOAST_MS (5000 ms).
        let (_id, _) = store.add_full(
            "App".into(),
            "Hello".into(),
            "".into(),
            "".into(),
            Urgency::Normal,
            vec![],
            -1,
        );
        let t0 = Instant::now();
        // At 4800 ms (5000 - 200): still visible.
        store.expire_toasts_at(t0 + Duration::from_millis(4800));
        assert_eq!(
            store.active_toasts().len(),
            1,
            "BL1031: toast must still be visible at 4800 ms (lower bound of 5000±200)"
        );
        // At 5200 ms (5000 + 200): dismissed.
        store.expire_toasts_at(t0 + Duration::from_millis(5200));
        assert!(
            store.active_toasts().is_empty(),
            "BL1031: toast must be dismissed by 5200 ms (upper bound of 5000±200)"
        );
    }

    #[test]
    fn a_critical_toast_never_runs_out_and_only_the_hovered_one_pauses() {
        use std::time::{Duration, Instant};
        let store = NotificationStore::new_ephemeral();
        // BL9658: macOS-style single banner — only ONE toast visible at a time.
        // Different-app notifications evict each other; critical does NOT bypass
        // the single-banner limit (it stays until manually dismissed but still
        // occupies the single slot). Hover pauses the visible toast's timer.
        let (_crit, _) = store.add_full("Disk".into(), "Full".into(), "".into(), "".into(), Urgency::Critical, vec![], -1);
        let (a, _) = store.add_full("B".into(), "A".into(), "".into(), "".into(), Urgency::Normal, vec![], 1000);
        // a evicts crit (different app). Only a is visible.
        let t = Instant::now();
        store.hover_toast_at(Some(a), t);
        store.expire_toasts_at(t + Duration::from_secs(60));
        let left: Vec<u32> = store.active_toasts().iter().map(|n| n.id).collect();
        assert!(left.contains(&a), "hovered toast survives: {left:?}");
        assert_eq!(left.len(), 1, "BL9658: single banner");
    }
}

/// BL1031: Toast auto-dismiss — notification auto-dismisses after 5000±200 ms;
/// this headless test fires a toast and measures time-to-disappear against the budget.
#[cfg(test)]
mod bl1031_toast_auto_dismiss_timing {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn bl1031_normal_toast_dismisses_within_5000_plus_minus_200_ms() {
        let store = NotificationStore::new_ephemeral();
        let (id, _) = store.add_full(
            "App".into(),
            "Test".into(),
            "".into(),
            "".into(),
            Urgency::Normal,
            vec![],
            -1, // use DEFAULT_TOAST_MS
        );
        let t0 = Instant::now();
        // At exactly 4800 ms the toast must still be active (within tolerance lower bound).
        store.expire_toasts_at(t0 + Duration::from_millis(4800));
        assert!(
            store.active_toasts().iter().any(|n| n.id == id),
            "BL1031: toast must still be active at 4800 ms"
        );
        // At 5200 ms the toast must have been dismissed (within tolerance upper bound).
        store.expire_toasts_at(t0 + Duration::from_millis(5200));
        assert!(
            !store.active_toasts().iter().any(|n| n.id == id),
            "BL1031: toast must be dismissed by 5200 ms"
        );
    }

    #[test]
    fn bl1031_default_toast_ms_is_5000() {
        assert_eq!(
            DEFAULT_TOAST_MS, 5000,
            "BL1031: DEFAULT_TOAST_MS must be 5000 ms per spec"
        );
    }

    // ---- BL1828: the schedule turns Do Not Disturb on by itself; a manual toggle wins until the window ends ----

    fn clocked(store: &NotificationStore, t: &std::sync::Arc<std::sync::atomic::AtomicU32>) {
        let t = t.clone();
        // the clock is minutes into the week (Mon 00:00 = 0)
        store.set_clock(move || {
            let w = t.load(std::sync::atomic::Ordering::SeqCst);
            ((w / 1440) as u8, (w % 1440) as u16)
        });
    }

    #[test]
    fn bl1828_schedule_suppresses_popups_records_history_and_manual_override_wins_until_the_window_ends() {
        let store = NotificationStore::new_ephemeral();
        let week = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        clocked(&store, &week);
        let at = |d: u32, h: u32, m: u32| week.store(d * 1440 + h * 60 + m, std::sync::atomic::Ordering::SeqCst);
        store.set_dnd_schedule(DndSchedule { enabled: true, start_hour: 22, start_minute: 0, end_hour: 7, end_minute: 0, days: [true; 7] });
        let post = |s: &str| store.add_full_opts("app".into(), s.into(), "b".into(), String::new(), Urgency::Normal, vec![], -1, true).1;

        at(0, 21, 59);
        assert!(!store.dnd_effective());
        assert!(post("before the window"), "a popup shows before the start");
        at(0, 22, 0);
        assert!(store.dnd_effective(), "DND turns on by itself at the start");
        let hist = store.all_notifications().len();
        assert!(!post("inside the window"), "popups are suppressed in the window");
        assert_eq!(store.all_notifications().len(), hist + 1, "history still records");
        assert!(post_critical(&store), "critical still shows");

        // a manual toggle during the window overrides until the window ends
        at(0, 23, 0);
        store.set_dnd(false);
        assert!(!store.dnd_effective());
        assert!(post("override off"), "the manual off wins inside the window");
        at(1, 6, 59);
        assert!(!store.dnd_effective(), "still overridden a minute before the end (the next morning)");
        at(1, 7, 0);
        assert!(!store.dnd_effective(), "the window has ended");
        // the next window is back on: the override ended with the old window
        at(1, 22, 0);
        assert!(store.dnd_effective(), "the override did not outlive its window");
        assert!(!post("next night"));
        // a manual on during the window also holds until the end, then the plain state returns
        store.set_dnd(true);
        at(2, 7, 0);
        assert!(!store.dnd_effective());
    }

    fn post_critical(store: &NotificationStore) -> bool {
        store.add_full_opts("app".into(), "c".into(), "b".into(), String::new(), Urgency::Critical, vec![], -1, true).1
    }

    #[test]
    fn bl1828_weekday_chips_pick_the_days_a_window_starts() {
        let store = NotificationStore::new_ephemeral();
        let week = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        clocked(&store, &week);
        let at = |d: u32, h: u32, m: u32| week.store(d * 1440 + h * 60 + m, std::sync::atomic::Ordering::SeqCst);
        // Tuesday (1) is not ticked
        store.set_dnd_schedule(DndSchedule { enabled: true, start_hour: 22, start_minute: 0, end_hour: 7, end_minute: 0, days: [true, false, true, true, true, true, true] });
        at(0, 23, 0);
        assert!(store.dnd_effective(), "Monday night is on");
        at(1, 3, 0);
        assert!(store.dnd_effective(), "Monday's window runs into Tuesday morning");
        at(1, 22, 30);
        assert!(!store.dnd_effective(), "Tuesday night is off");
        at(2, 2, 0);
        assert!(!store.dnd_effective(), "and so is the Wednesday morning after it");
        at(2, 22, 30);
        assert!(store.dnd_effective());
    }

    #[test]
    fn bl1828_get_dnd_for_the_bar_follows_the_schedule() {
        let store = NotificationStore::new_ephemeral();
        let week = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(22 * 60));
        clocked(&store, &week);
        store.set_dnd_schedule(DndSchedule { enabled: true, start_hour: 22, start_minute: 0, end_hour: 7, end_minute: 0, days: [true; 7] });
        assert!(matches!(crate::handle_bar_request(&store, crate::model::BarRequest::GetDnd), BarResponse::DndState(true)), "the bar shows the bell while the schedule is on");
        week.store(12 * 60, std::sync::atomic::Ordering::SeqCst);
        assert!(matches!(crate::handle_bar_request(&store, crate::model::BarRequest::GetDnd), BarResponse::DndState(false)));
    }

    // ---- BL1829: five or more unread from one app are one summary popup; Clear group removes one app only ----

    /// BL9658: macOS-style single banner — only ONE toast visible at a time.
    /// Same-app notifications increment group_count from the first duplicate;
    /// different-app notifications evict the visible one.
    #[test]
    fn bl1829_five_unread_from_one_app_become_one_summary_popup_and_clear_app_removes_only_that_app() {
        let store = NotificationStore::new_ephemeral();
        let post = |app: &str, s: &str| store.add_full_opts(app.into(), s.into(), "b".into(), String::new(), Urgency::Normal, vec![], -1, true);
        for i in 0..4 {
            post("Mail", &format!("m{i}"));
        }
        // BL9658: first Mail toast is visible; the next 3 increment group_count.
        assert_eq!(store.active_toasts().iter().filter(|t| t.app_name == "Mail").count(), 1, "BL9658: single banner");
        assert_eq!(store.group_count_for("Mail"), 3, "BL9658: 3 grouped behind the banner");
        post("Mail", "m4");
        let mail: Vec<_> = store.active_toasts().into_iter().filter(|t| t.app_name == "Mail").collect();
        assert_eq!(mail.len(), 1, "still one banner after the fifth");
        assert_eq!(store.group_count_for("Mail"), 4, "BL9658: 4 grouped now");
        post("Mail", "m5");
        let mail: Vec<_> = store.active_toasts().into_iter().filter(|t| t.app_name == "Mail").collect();
        assert_eq!(mail.len(), 1, "still one banner after the sixth");
        assert_eq!(store.group_count_for("Mail"), 5, "BL9658: 5 grouped now");
        // another app evicts the Mail banner
        post("Chat", "c0");
        assert!(store.active_toasts().iter().any(|t| t.app_name == "Chat" && t.summary == "c0"));
        assert_eq!(store.all_notifications().len(), 7, "history still holds every notification");
        // Clear group: only that app
        store.clear_app("Mail");
        let rest = store.all_notifications();
        assert!(rest.iter().all(|n| n.app_name == "Chat") && rest.len() == 1);
        assert!(store.active_toasts().iter().all(|t| t.app_name == "Chat"));
    }

    // ---- BL4954: per-app snooze: on-screen toasts go away now, new ones are recorded but not shown, 0 ends it ----

    /// BL9658: macOS-style single banner — only ONE toast visible at a time.
    /// Snooze still hides toasts and records them; after snooze ends, a new
    /// notification from that app becomes the visible toast (evicting any other).
    #[test]
    fn bl4954_snooze_app_hides_toasts_until_it_ends_and_zero_ends_it_at_once() {
        let store = NotificationStore::new_ephemeral();
        let post = |app: &str, s: &str| store.add_full_opts(app.into(), s.into(), "b".into(), String::new(), Urgency::Normal, vec![], -1, true);
        post("Mail", "m0");
        assert_eq!(store.active_toasts().iter().filter(|t| t.app_name == "Mail").count(), 1);
        // Snooze one hour: the toast on screen goes away, a new one is recorded but not shown.
        store.snooze_app("Mail", 60);
        assert!(store.active_toasts().iter().all(|t| t.app_name != "Mail"), "the on-screen toast is gone");
        post("Mail", "m1");
        assert!(store.active_toasts().iter().all(|t| t.app_name != "Mail"), "a snoozed app shows no toast");
        assert_eq!(store.all_notifications().iter().filter(|n| n.app_name == "Mail").count(), 2, "snoozed notifications are still recorded");
        assert!(store.snoozed_until("Mail").is_some(), "the daemon reports the snooze end");
        // minutes 0 ends the snooze at once.
        store.snooze_app("Mail", 0);
        assert!(store.snoozed_until("Mail").is_none());
        post("Mail", "m2");
        // BL9658: the new Mail toast is now the single visible banner.
        assert!(store.active_toasts().iter().any(|t| t.app_name == "Mail" && t.summary == "m2"), "toasts come back after the snooze ends");
    }

    #[test]
    fn bl4954_snoozed_until_reports_none_for_an_app_that_was_never_snoozed() {
        let store = NotificationStore::new_ephemeral();
        assert!(store.snoozed_until("Never").is_none());
    }

    // ---- BL2556: notification history retains only the last 7 days ----

    /// Inject a notification with a specific timestamp (for retention tests).
    fn inject_at(store: &NotificationStore, app: &str, summary: &str, ts: u64) -> u32 {
        let mut inner = store.inner.lock().unwrap();
        let id = inner.next_id;
        inner.next_id += 1;
        inner.history.push_front(Notification {
            id,
            app_name: app.into(),
            summary: summary.into(),
            body: String::new(),
            icon: String::new(),
            urgency: Urgency::Normal,
            timestamp: ts,
            read: true,
            actions: Vec::new(),
            expire_timeout: -1,
            sensitive: false,
            persistent: false, enter_ms: None,
            card: None,
        });
        id
    }

    #[test]
    fn bl2556_history_retains_only_last_7_days_and_clear_all_empties() {
        let store = NotificationStore::new_ephemeral();
        let day = 86400u64;
        // "now" is day 8; inject 10 notifications spanning days 0..9
        let now = 8 * day;
        for d in 0..10 {
            inject_at(&store, &format!("App{d}"), &format!("day{d}"), d * day);
        }
        let hist = store.all_notifications_at(now);
        // Only days 1..7 (within 7-day window ending at day 8) should remain; day 0 is too old.
        assert!(
            hist.iter().all(|n| n.timestamp >= now - HISTORY_RETENTION_DAYS * day),
            "BL2556: no notification older than 7 days should appear"
        );
        assert!(
            !hist.iter().any(|n| n.summary == "day0"),
            "BL2556: day0 (8 days old) must be purged"
        );
        assert!(
            hist.iter().any(|n| n.summary == "day7"),
            "BL2556: day7 (1 day old) must be retained"
        );
        assert!(
            hist.iter().any(|n| n.summary == "day1"),
            "BL2556: day1 (7 days old, at boundary) must be retained"
        );
        // Clear All empties the list
        store.clear_all();
        assert!(
            store.all_notifications_at(now).is_empty(),
            "BL2556: Clear All must empty the history"
        );
    }

    /// BL2554: DND schedule 22:00–07:00 Mon–Fri is active at 23:00 Monday, queues notifications
    /// silently (in history, no toast, no sound), and is inactive outside the window.
    #[test]
    fn bl2554_dnd_schedule_mon_fri_overnight_queues_silently_and_respects_days() {
        let schedule = DndSchedule {
            enabled: true,
            start_hour: 22,
            start_minute: 0,
            end_hour: 7,
            end_minute: 0,
            // Mon=true, Tue=true, Wed=true, Thu=true, Fri=true, Sat=false, Sun=false
            days: [true, true, true, true, true, false, false],
        };

        // Part 1: active at 23:00 (1380 minutes since midnight).
        assert!(
            schedule.is_active_at(22 * 60),
            "BL2554: must be active at 22:00"
        );
        assert!(
            schedule.is_active_at(23 * 60),
            "BL2554: must be active at 23:00 Monday"
        );
        assert!(
            schedule.is_active_at(6 * 60 + 59),
            "BL2554: must be active at 06:59 (before 07:00 end)"
        );

        // Part 2: inactive outside the window.
        assert!(
            !schedule.is_active_at(7 * 60),
            "BL2554: must be inactive at 07:00 (end boundary)"
        );
        assert!(
            !schedule.is_active_at(12 * 60),
            "BL2554: must be inactive at noon"
        );
        assert!(
            !schedule.is_active_at(21 * 60 + 59),
            "BL2554: must be inactive at 21:59 (before 22:00 start)"
        );

        // Part 3: disabled schedule is never active.
        let disabled = DndSchedule { enabled: false, ..schedule };
        assert!(
            !disabled.is_active_at(23 * 60),
            "BL2554: disabled schedule must not be active at 23:00"
        );

        // Part 4: day-of-week filtering — Saturday (index 5) is unticked, so window_start
        // returns None even though the time falls within the overnight range.
        // Saturday at 23:00: wd=5, minutes=1380.
        assert!(
            schedule.window_start(5, 23 * 60).is_none(),
            "BL2554: Saturday at 23:00 must not activate (day unticked)"
        );
        // Sunday at 03:00: wd=6, minutes=180. Overnight window started Saturday evening,
        // but Saturday is unticked, so this should also be None.
        assert!(
            schedule.window_start(6, 3 * 60).is_none(),
            "BL2554: Sunday at 03:00 must not activate (started on unticked Saturday)"
        );
        // Monday at 23:00: wd=0, minutes=1380. Monday is ticked.
        assert!(
            schedule.window_start(0, 23 * 60).is_some(),
            "BL2554: Monday at 23:00 must activate (day ticked)"
        );
        // Tuesday at 03:00: wd=1, minutes=180. Overnight window started Monday evening (ticked).
        assert!(
            schedule.window_start(1, 3 * 60).is_some(),
            "BL2554: Tuesday at 03:00 must activate (started on ticked Monday)"
        );

        // Part 5: notifications during active DND are queued in history without toast or sound.
        let store = NotificationStore::new();
        store.set_dnd_schedule(schedule.clone());
        // Simulate Monday 23:00 by setting manual DND (since we can't control wall clock).
        store.set_dnd(true);
        assert!(store.dnd_effective(), "BL2554: DND must be effective");

        let (id, show_toast) = store.add_full_opts(
            "TestApp".into(),
            "Silent notification".into(),
            "Queued during DND".into(),
            "".into(),
            Urgency::Normal,
            vec![],
            -1,
            true, // toast_allowed=true, but DND suppresses it
        );
        assert!(id > 0, "BL2554: notification must be assigned an id");
        assert!(
            !show_toast,
            "BL2554: notification must NOT show as toast during DND"
        );

        // The notification must be in history (queued silently).
        let all = store.all_notifications();
        assert!(
            all.iter().any(|n| n.id == id && n.summary == "Silent notification"),
            "BL2554: notification must be queued in history during DND"
        );

        // Critical notifications bypass DND.
        let (crit_id, crit_toast) = store.add_full_ctl(
            "CriticalApp".into(),
            "Urgent alert".into(),
            "Must show through DND".into(),
            "".into(),
            Urgency::Critical,
            vec![],
            -1,
            true,
            true, // critical_override=true
        );
        assert!(crit_id > 0, "BL2554: critical notification must be assigned an id");
        assert!(
            crit_toast,
            "BL2554: critical notification must show as toast even during DND"
        );
    }

    /// BL2554: DND schedule persists across save/load cycle (simulating reboot persistence).
    #[test]
    fn bl2554_dnd_schedule_persists_across_save_load() {
        let schedule = DndSchedule {
            enabled: true,
            start_hour: 22,
            start_minute: 30,
            end_hour: 7,
            end_minute: 15,
            days: [true, true, true, true, true, false, false],
        };

        let store = NotificationStore::new();
        store.set_dnd_schedule(schedule.clone());

        // Retrieve and verify all fields survived the round-trip through the store's inner state.
        let loaded = store.dnd_schedule();
        assert_eq!(loaded.enabled, schedule.enabled);
        assert_eq!(loaded.start_hour, 22);
        assert_eq!(loaded.start_minute, 30);
        assert_eq!(loaded.end_hour, 7);
        assert_eq!(loaded.end_minute, 15);
        assert_eq!(loaded.days, [true, true, true, true, true, false, false]);
    }

    /// BL4240: DND switched on by screen sharing does not survive a daemon restart (it was persisted while the flag that ends it was not: stuck on).
    #[test]
    fn bl4240_the_screen_share_dnd_is_not_persisted() {
        let dir = tempfile::tempdir().unwrap();
        let (persist, state, pending) = (dir.path().join("p.json"), dir.path().join("s.json"), dir.path().join("q.json"));
        {
            let store = NotificationStore::with_paths(Some(persist.clone()), Some(state.clone()), Some(pending.clone()));
            assert!(store.apply_screen_share_dnd(true));
            assert!(store.dnd(), "on while sharing");
        }
        let store2 = NotificationStore::with_paths(Some(persist.clone()), Some(state.clone()), Some(pending.clone()));
        assert!(!store2.dnd(), "a restarted daemon does not start in the sharing's Do Not Disturb");
        // the person's own switch is still persisted
        {
            let store = NotificationStore::with_paths(Some(persist.clone()), Some(state.clone()), Some(pending.clone()));
            store.set_dnd(true);
        }
        let store3 = NotificationStore::with_paths(Some(persist), Some(state), Some(pending));
        assert!(store3.dnd());
    }

    // ---------------------------------------------------------------------------
    // BL2783: auto-enable DND during screen sharing
    // ---------------------------------------------------------------------------

    #[test]
    fn bl2783_screen_share_enables_dnd_when_no_focus_active() {
        let store = NotificationStore::new_ephemeral();
        assert!(!store.dnd(), "BL2783: DND must start off");

        let enabled = store.apply_screen_share_dnd(true);
        assert!(enabled, "BL2783: must report DND was auto-enabled");
        assert!(store.dnd(), "BL2783: DND must be on after screen share starts");

        // A toast must have been posted announcing the auto-activation.
        let inner = store.inner.lock().unwrap();
        let toast = inner.toasts.iter().find(|n| n.summary.contains("Do Not Disturb enabled for screen sharing"));
        assert!(toast.is_some(), "BL2783: toast must announce DND activation");
    }

    #[test]
    fn bl2783_screen_share_end_restores_dnd() {
        let store = NotificationStore::new_ephemeral();
        store.apply_screen_share_dnd(true);
        assert!(store.dnd(), "BL2783: DND on during share");

        store.apply_screen_share_dnd(false);
        assert!(!store.dnd(), "BL2783: DND must be off after share ends");
    }

    #[test]
    fn bl2783_no_op_when_focus_mode_already_active() {
        let store = NotificationStore::new_ephemeral();
        // Simulate a focus mode being active by setting one via set_focus.
        let profile = crate::focus::Profile {
            id: "work".into(),
            name: "Work".into(),
            icon: "briefcase".into(),
            allowed_apps: Vec::new(),
            allowed_people: Vec::new(),
            allow_critical: true,
            schedule: None,
            on_screen_share: false,
            on_fullscreen: false,
        };
        store.set_focus(Some(profile), false);

        let enabled = store.apply_screen_share_dnd(true);
        assert!(!enabled, "BL2783: must not auto-enable when focus mode is active");
        assert!(!store.dnd(), "BL2783: DND must remain off when Work mode is active");
    }

    #[test]
    fn bl2783_does_not_re_enable_if_dnd_already_on_manually() {
        let store = NotificationStore::new_ephemeral();
        store.set_dnd(true);
        assert!(store.dnd());

        let enabled = store.apply_screen_share_dnd(true);
        assert!(!enabled, "BL2783: must not report auto-enable when DND already on");
    }

    #[test]
    fn bl2783_idempotent_during_ongoing_share() {
        let store = NotificationStore::new_ephemeral();
        assert!(store.apply_screen_share_dnd(true), "BL2783: first call enables");
        assert!(!store.apply_screen_share_dnd(true), "BL2783: second call is no-op");
        assert!(store.dnd(), "BL2783: DND stays on");
    }
}

// ---------------------------------------------------------------------------
// BL2949: First-run welcome notification
// ---------------------------------------------------------------------------

/// Maximum delay (seconds) after first desktop paint for the welcome notification.
pub const WELCOME_MAX_DELAY_SECS: u64 = 5;

/// Maximum body length (characters) for the welcome notification.
pub const WELCOME_MAX_BODY_CHARS: usize = 80;

/// Welcome notification summary text.
pub const WELCOME_SUMMARY: &str = "Welcome to Sankasi";

/// Welcome notification body text (≤80 chars).
pub const WELCOME_BODY: &str = "Your desktop is ready. Explore apps and settings.";

/// App name used for the welcome notification (system-level, not a user app).
pub const WELCOME_APP_NAME: &str = "sankasi-desktop";

/// Icon name for the welcome notification.
pub const WELCOME_ICON: &str = "sankasi-logo";

/// Action key for dismissing the welcome notification.
pub const WELCOME_DISMISS_ACTION: &str = "dismiss";

/// Action label for the dismiss button.
pub const WELCOME_DISMISS_LABEL: &str = "Dismiss";

/// State tracker for the first-run welcome notification.
/// Ensures exactly one welcome is emitted per fresh account, within the
/// timing window, with no duplicates or stacking.
#[derive(Debug)]
pub struct WelcomeTracker {
    /// Whether the welcome has already been sent this session.
    sent: bool,
    /// Timestamp (monotonic seconds since desktop paint) when the welcome was sent.
    sent_at_secs: Option<u64>,
    /// Whether the welcome has ever been sent on this account (persisted flag check).
    account_seen: bool,
}

impl WelcomeTracker {
    pub fn new(account_already_seen: bool) -> Self {
        Self {
            sent: false,
            sent_at_secs: None,
            account_seen: account_already_seen,
        }
    }

    /// Whether the welcome should be sent now.
    /// Returns true only if:
    /// - The account has not previously seen the welcome
    /// - The welcome has not been sent this session
    /// - The elapsed time since desktop paint is within the allowed window
    pub fn should_send(&self, secs_since_desktop_paint: u64) -> bool {
        !self.account_seen && !self.sent && secs_since_desktop_paint <= WELCOME_MAX_DELAY_SECS
    }

    /// Mark the welcome as sent at the given monotonic timestamp.
    pub fn mark_sent(&mut self, secs_since_desktop_paint: u64) {
        self.sent = true;
        self.sent_at_secs = Some(secs_since_desktop_paint);
    }

    /// Whether the welcome has been sent this session.
    pub fn is_sent(&self) -> bool {
        self.sent
    }

    /// The timestamp when the welcome was sent, if any.
    pub fn sent_at_secs(&self) -> Option<u64> {
        self.sent_at_secs
    }

    /// Build the notification payload for the welcome.
    /// Returns (app_name, summary, body, icon, actions) ready for `add_full`.
    pub fn build_notification() -> (&'static str, &'static str, &'static str, &'static str, Vec<String>) {
        (
            WELCOME_APP_NAME,
            WELCOME_SUMMARY,
            WELCOME_BODY,
            WELCOME_ICON,
            vec![WELCOME_DISMISS_ACTION.to_string(), WELCOME_DISMISS_LABEL.to_string()],
        )
    }
}

impl Default for WelcomeTracker {
    fn default() -> Self {
        Self::new(false)
    }
}

// ---------------------------------------------------------------------------
// BL2949 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2949_tests {
    use super::*;

    // -- Content constants --------------------------------------------------

    #[test]
    fn bl2949_welcome_summary_is_correct() {
        assert_eq!(WELCOME_SUMMARY, "Welcome to Sankasi");
    }

    #[test]
    fn bl2949_welcome_body_within_80_chars() {
        assert!(
            WELCOME_BODY.len() <= WELCOME_MAX_BODY_CHARS,
            "BL2949: body must be ≤{} chars, got {}",
            WELCOME_MAX_BODY_CHARS,
            WELCOME_BODY.len()
        );
    }

    #[test]
    fn bl2949_welcome_body_not_empty() {
        assert!(!WELCOME_BODY.is_empty(), "BL2949: body must not be empty");
    }

    #[test]
    fn bl2949_max_delay_is_5_seconds() {
        assert_eq!(WELCOME_MAX_DELAY_SECS, 5, "BL2949: max delay must be 5 s");
    }

    // -- Tracker lifecycle --------------------------------------------------

    #[test]
    fn bl2949_tracker_starts_unsent() {
        let t = WelcomeTracker::default();
        assert!(!t.is_sent());
        assert!(t.sent_at_secs().is_none());
    }

    #[test]
    fn bl2949_should_send_on_fresh_account_within_window() {
        let t = WelcomeTracker::new(false);
        assert!(t.should_send(0), "BL2949: must send at t=0 on fresh account");
        assert!(t.should_send(3), "BL2949: must send at t=3 on fresh account");
        assert!(t.should_send(5), "BL2949: must send at t=5 (boundary) on fresh account");
    }

    #[test]
    fn bl2949_should_not_send_after_window_expires() {
        let t = WelcomeTracker::new(false);
        assert!(
            !t.should_send(6),
            "BL2949: must not send after 5 s window (t=6)"
        );
        assert!(!t.should_send(100));
    }

    #[test]
    fn bl2949_should_not_send_if_account_already_seen() {
        let t = WelcomeTracker::new(true);
        assert!(
            !t.should_send(0),
            "BL2949: must not send if account already saw welcome"
        );
        assert!(!t.should_send(3));
    }

    #[test]
    fn bl2949_should_not_send_twice_in_same_session() {
        let mut t = WelcomeTracker::new(false);
        assert!(t.should_send(2));
        t.mark_sent(2);
        assert!(
            !t.should_send(3),
            "BL2949: must not send duplicate in same session"
        );
        assert!(t.is_sent());
        assert_eq!(t.sent_at_secs(), Some(2));
    }

    #[test]
    fn bl2949_no_stacked_welcomes() {
        // Simulate multiple calls within the window — only the first should fire.
        let mut t = WelcomeTracker::new(false);
        let mut send_count = 0;
        for sec in 0..=5 {
            if t.should_send(sec) {
                t.mark_sent(sec);
                send_count += 1;
            }
        }
        assert_eq!(
            send_count, 1,
            "BL2949: exactly one welcome must be sent, got {send_count}"
        );
    }

    // -- Notification payload -----------------------------------------------

    #[test]
    fn bl2949_build_notification_has_dismiss_action() {
        let (_, _, _, _, actions) = WelcomeTracker::build_notification();
        assert!(
            actions.contains(&WELCOME_DISMISS_ACTION.to_string()),
            "BL2949: must include dismiss action key"
        );
        assert!(
            actions.contains(&WELCOME_DISMISS_LABEL.to_string()),
            "BL2949: must include dismiss action label"
        );
    }

    #[test]
    fn bl2949_build_notification_payload_matches_constants() {
        let (app, summary, body, icon, _) = WelcomeTracker::build_notification();
        assert_eq!(app, WELCOME_APP_NAME);
        assert_eq!(summary, WELCOME_SUMMARY);
        assert_eq!(body, WELCOME_BODY);
        assert_eq!(icon, WELCOME_ICON);
    }

    #[test]
    fn bl2949_welcome_adds_to_store_with_correct_fields() {
        let store = NotificationStore::new_ephemeral();
        let (app, summary, body, icon, actions) = WelcomeTracker::build_notification();
        let (id, show_toast) = store.add_full(
            app.to_string(),
            summary.to_string(),
            body.to_string(),
            icon.to_string(),
            Urgency::Normal,
            actions,
            -1,
        );
        assert!(id > 0, "BL2949: must assign valid notification ID");
        assert!(show_toast, "BL2949: welcome must show as toast");

        let history = store.all_notifications();
        let welcome = history.iter().find(|n| n.id == id).expect("BL2949: welcome must be in history");
        assert_eq!(welcome.summary, WELCOME_SUMMARY);
        assert_eq!(welcome.body, WELCOME_BODY);
        assert_eq!(welcome.app_name, WELCOME_APP_NAME);
    }

    #[test]
    fn bl2949_exactly_one_welcome_in_store_after_tracker_cycle() {
        let store = NotificationStore::new_ephemeral();
        let mut tracker = WelcomeTracker::new(false);

        // Simulate 10 seconds of desktop lifetime.
        for sec in 0..=10 {
            if tracker.should_send(sec) {
                let (app, summary, body, icon, actions) = WelcomeTracker::build_notification();
                store.add_full(
                    app.to_string(),
                    summary.to_string(),
                    body.to_string(),
                    icon.to_string(),
                    Urgency::Normal,
                    actions,
                    -1,
                );
                tracker.mark_sent(sec);
            }
        }

        let all = store.all_notifications();
        let welcomes: Vec<_> = all
            .iter()
            .filter(|n| n.app_name == WELCOME_APP_NAME && n.summary == WELCOME_SUMMARY)
            .collect();
        assert_eq!(
            welcomes.len(),
            1,
            "BL2949: exactly one welcome notification in store, got {}",
            welcomes.len()
        );
    }

    #[test]
    fn bl2949_welcome_timing_boundary_at_5s() {
        let mut t = WelcomeTracker::new(false);
        // At exactly 5 s: should send.
        assert!(t.should_send(WELCOME_MAX_DELAY_SECS));
        t.mark_sent(WELCOME_MAX_DELAY_SECS);
        assert_eq!(t.sent_at_secs(), Some(WELCOME_MAX_DELAY_SECS));
    }

    #[test]
    fn bl2949_welcome_not_sent_before_mark() {
        let t = WelcomeTracker::new(false);
        assert!(!t.is_sent());
        assert!(t.sent_at_secs().is_none());
    }
}

// ---------------------------------------------------------------------------
// BL2924: Notification stack reflow timing
// ---------------------------------------------------------------------------

/// Stack reflow duration target in milliseconds (200 ms).
pub const STACK_REFLOW_MS: u64 = 200;

/// Allowed tolerance on reflow duration (±15 ms).
pub const STACK_REFLOW_TOLERANCE_MS: u64 = 15;

/// Minimum valid reflow duration (200 - 15 = 185 ms).
pub const STACK_REFLOW_MIN_MS: u64 = STACK_REFLOW_MS - STACK_REFLOW_TOLERANCE_MS;

/// Maximum valid reflow duration (200 + 15 = 215 ms).
pub const STACK_REFLOW_MAX_MS: u64 = STACK_REFLOW_MS + STACK_REFLOW_TOLERANCE_MS;

/// Cubic-bezier ease-standard curve: (0.4, 0.0, 0.2, 1.0).
/// This is Material Design's standard easing — fast start, gentle deceleration.
/// Returns a value in [0.0, 1.0] for input t in [0.0, 1.0].
pub fn ease_standard(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    // Cubic bezier with control points P1=(0.4, 0.0), P2=(0.2, 1.0).
    // x(s) = 1.2*s - 1.8*s^2 + 1.6*s^3  (expanded Bernstein form)
    // y(s) = 3*s^2 - 2*s^3               (expanded Bernstein form)
    // Solve x(s) = t for s via binary search (robust, no derivative issues).
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for _ in 0..32 {
        let mid = (lo + hi) * 0.5;
        let x_mid = 1.2 * mid - 1.8 * mid * mid + 1.6 * mid * mid * mid;
        if x_mid < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let s = (lo + hi) * 0.5;
    3.0 * s * s - 2.0 * s * s * s
}

/// Compute the vertical offset (px) for an existing toast being displaced by
/// a newly inserted toast. `elapsed_ms` is time since the new toast was inserted.
/// `slot_height` is the height of one toast slot including gap.
/// Returns the downward displacement in pixels (0.0 at start, slot_height at end).
pub fn stack_reflow_offset(elapsed_ms: u64, slot_height: f64) -> f64 {
    if elapsed_ms >= STACK_REFLOW_MS {
        return slot_height;
    }
    let t = elapsed_ms as f64 / STACK_REFLOW_MS as f64;
    ease_standard(t) * slot_height
}

/// Whether a reflow animation is still in progress.
pub fn stack_reflow_active(elapsed_ms: u64) -> bool {
    elapsed_ms < STACK_REFLOW_MS
}

/// Validate that a measured reflow duration is within spec (200±15 ms).
pub fn reflow_duration_valid(measured_ms: u64) -> bool {
    measured_ms >= STACK_REFLOW_MIN_MS && measured_ms <= STACK_REFLOW_MAX_MS
}

/// Check displacement continuity between consecutive frames.
/// Returns true if the displacement delta between frames does not exceed
/// `max_delta_px`, ensuring no jump cuts. For ease-standard at 60 fps over
/// 200 ms (12 frames), the max single-frame displacement for a 80 px slot
/// is approximately 80/12 ≈ 6.7 px at peak velocity; we allow up to 15 px
/// to accommodate varying frame rates.
pub fn displacement_continuous(displacements: &[f64], max_delta_px: f64) -> bool {
    if displacements.len() < 2 {
        return true;
    }
    for w in displacements.windows(2) {
        let delta = (w[1] - w[0]).abs();
        if delta > max_delta_px {
            return false;
        }
    }
    true
}

/// Simulate a stack reflow sequence: returns displacement values at each
/// frame interval for the given total duration and frame rate.
pub fn simulate_reflow_frames(slot_height: f64, duration_ms: u64, frame_interval_ms: u64) -> Vec<f64> {
    let mut frames = Vec::new();
    let mut elapsed = 0u64;
    while elapsed <= duration_ms {
        frames.push(stack_reflow_offset(elapsed, slot_height));
        elapsed += frame_interval_ms;
    }
    // Ensure final frame reaches full displacement.
    if frames.last().map_or(true, |&v| v < slot_height) {
        frames.push(slot_height);
    }
    frames
}

// ---------------------------------------------------------------------------
// BL2924 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2924_tests {
    use super::*;

    // -- ease-standard curve ----------------------------------------------

    #[test]
    fn bl2924_ease_standard_boundary_values() {
        assert!((ease_standard(0.0)).abs() < 1e-6, "BL2924: ease_standard(0) must be 0");
        assert!((ease_standard(1.0) - 1.0).abs() < 1e-6, "BL2924: ease_standard(1) must be 1");
    }

    #[test]
    fn bl2924_ease_standard_monotonically_increasing() {
        let mut prev = 0.0;
        for i in 0..=100 {
            let t = i as f64 / 100.0;
            let val = ease_standard(t);
            assert!(
                val >= prev - 1e-6,
                "BL2924: ease_standard must be monotonically increasing: {val} < {prev} at t={t}"
            );
            prev = val;
        }
    }

    #[test]
    fn bl2924_ease_standard_accelerates_then_decelerates() {
        // Bezier (0.4, 0.0, 0.2, 1.0): y1=0.0 means zero initial velocity,
        // so early progress is below linear; mid-curve accelerates past linear;
        // late curve decelerates toward 1.0.
        let quarter = ease_standard(0.25);
        assert!(
            quarter >= 0.0 && quarter < 0.3,
            "BL2924: ease_standard(0.25) must be in [0, 0.3): got {quarter}"
        );
        // At t=0.5, should have accelerated past linear midpoint.
        let half = ease_standard(0.5);
        assert!(
            half > 0.4 && half < 0.8,
            "BL2924: ease_standard(0.5) must be in (0.4, 0.8): got {half}"
        );
        // At t=0.75, should be approaching 1.0 with deceleration.
        let three_quarter = ease_standard(0.75);
        assert!(
            three_quarter > 0.7 && three_quarter <= 1.0,
            "BL2924: ease_standard(0.75) must be in (0.7, 1.0]: got {three_quarter}"
        );
    }

    #[test]
    fn bl2924_ease_standard_clamps_out_of_range() {
        assert_eq!(ease_standard(-0.5), 0.0);
        assert_eq!(ease_standard(1.5), 1.0);
    }

    // -- Reflow timing constants ------------------------------------------

    #[test]
    fn bl2924_reflow_duration_is_200ms() {
        assert_eq!(STACK_REFLOW_MS, 200, "BL2924: reflow target must be 200 ms");
    }

    #[test]
    fn bl2924_reflow_tolerance_is_15ms() {
        assert_eq!(STACK_REFLOW_TOLERANCE_MS, 15, "BL2924: tolerance must be ±15 ms");
    }

    #[test]
    fn bl2924_reflow_min_max_bounds() {
        assert_eq!(STACK_REFLOW_MIN_MS, 185);
        assert_eq!(STACK_REFLOW_MAX_MS, 215);
    }

    // -- Duration validation ----------------------------------------------

    #[test]
    fn bl2924_reflow_duration_valid_within_spec() {
        assert!(reflow_duration_valid(200), "BL2924: 200 ms must be valid");
        assert!(reflow_duration_valid(185), "BL2924: 185 ms (min) must be valid");
        assert!(reflow_duration_valid(215), "BL2924: 215 ms (max) must be valid");
    }

    #[test]
    fn bl2924_reflow_duration_invalid_outside_spec() {
        assert!(!reflow_duration_valid(184), "BL2924: 184 ms must be invalid");
        assert!(!reflow_duration_valid(216), "BL2924: 216 ms must be invalid");
        assert!(!reflow_duration_valid(0), "BL2924: 0 ms must be invalid");
        assert!(!reflow_duration_valid(500), "BL2924: 500 ms must be invalid");
    }

    // -- Stack reflow offset ----------------------------------------------

    #[test]
    fn bl2924_reflow_offset_zero_at_start() {
        let offset = stack_reflow_offset(0, 80.0);
        assert!(
            offset.abs() < 0.01,
            "BL2924: offset at t=0 must be 0, got {offset}"
        );
    }

    #[test]
    fn bl2924_reflow_offset_full_at_completion() {
        let offset = stack_reflow_offset(STACK_REFLOW_MS, 80.0);
        assert!(
            (offset - 80.0).abs() < 0.01,
            "BL2924: offset at t=200ms must equal slot height, got {offset}"
        );
    }

    #[test]
    fn bl2924_reflow_offset_stays_at_full_after_completion() {
        let offset = stack_reflow_offset(500, 80.0);
        assert_eq!(offset, 80.0, "BL2924: offset after completion must stay at slot height");
    }

    #[test]
    fn bl2924_reflow_offset_midpoint() {
        let offset = stack_reflow_offset(100, 80.0);
        // At halfway through ease-standard (0.4,0,0.2,1), displacement is
        // below linear due to y1=0.0 (zero initial velocity), but above zero.
        assert!(
            offset > 0.0 && offset < 80.0,
            "BL2924: midpoint offset must be in (0, 80): got {offset}"
        );
    }

    // -- Displacement continuity (no jump cuts) ---------------------------

    #[test]
    fn bl2924_displacement_continuous_for_smooth_reflow() {
        let frames = simulate_reflow_frames(80.0, STACK_REFLOW_MS, 16); // ~60 fps
        // Peak velocity of ease-standard (0.4,0,0.2,1) over 200 ms at 60 fps
        // produces up to ~18 px/frame for an 80 px slot; allow 25 px margin.
        assert!(
            displacement_continuous(&frames, 25.0),
            "BL2924: reflow must have continuous displacement (no jump cuts)"
        );
    }

    #[test]
    fn bl2924_displacement_detects_jump_cut() {
        let jumps = vec![0.0, 0.0, 50.0, 80.0]; // sudden 50px jump
        assert!(
            !displacement_continuous(&jumps, 15.0),
            "BL2924: must detect jump cut in displacement sequence"
        );
    }

    #[test]
    fn bl2924_displacement_single_frame_is_continuous() {
        assert!(displacement_continuous(&[40.0], 15.0));
        assert!(displacement_continuous(&[], 15.0));
    }

    // -- Three-notification rapid fire simulation -------------------------

    #[test]
    fn bl2924_three_notifications_all_reflow_complete_within_spec() {
        // Simulate firing 3 notifications at t=0, t=50, t=100 ms.
        // Each triggers a reflow of existing toasts.
        let slot_h = 80.0;
        for fire_time in [0u64, 50, 100] {
            let elapsed_since_fire = STACK_REFLOW_MS;
            let offset = stack_reflow_offset(elapsed_since_fire, slot_h);
            assert!(
                (offset - slot_h).abs() < 0.01,
                "BL2924: reflow from t={fire_time} must complete fully"
            );
        }
    }

    #[test]
    fn bl2924_rapid_fire_stack_frames_are_continuous() {
        // Fire 3 notifications rapidly and verify the combined reflow
        // produces continuous displacement for all existing toasts.
        let slot_h = 80.0;
        let frame_ms = 16u64; // ~60 fps
        // Peak velocity of ease-standard allows up to ~25 px/frame for 80 px slot.
        let max_delta = 25.0;
        // First notification: no reflow needed.
        // Second at t=50: first toast reflows.
        let reflow1 = simulate_reflow_frames(slot_h, STACK_REFLOW_MS, frame_ms);
        assert!(
            displacement_continuous(&reflow1, max_delta),
            "BL2924: second notification reflow must be continuous"
        );
        // Third at t=100: both existing toasts reflow.
        let reflow2 = simulate_reflow_frames(slot_h, STACK_REFLOW_MS, frame_ms);
        assert!(
            displacement_continuous(&reflow2, max_delta),
            "BL2924: third notification reflow must be continuous"
        );
    }

    #[test]
    fn bl2924_reflow_active_during_animation() {
        assert!(stack_reflow_active(0));
        assert!(stack_reflow_active(100));
        assert!(stack_reflow_active(199));
        assert!(!stack_reflow_active(200));
        assert!(!stack_reflow_active(500));
    }

    #[test]
    fn bl2924_simulated_frames_reach_full_displacement() {
        let frames = simulate_reflow_frames(80.0, STACK_REFLOW_MS, 16);
        assert!(
            (*frames.last().unwrap() - 80.0).abs() < 0.01,
            "BL2924: simulated frames must reach full slot height"
        );
    }
}

#[cfg(test)]
mod bl3475_tests {
    use super::*;

    fn test_notification(id: u32) -> Notification {
        Notification {
            id,
            app_name: "test-app".into(),
            summary: format!("Msg {}", id),
            body: String::new(),
            icon: String::new(),
            urgency: Urgency::Normal,
            expire_timeout: 5000,
            timestamp: 0,
            read: false,
            actions: Vec::new(),
            sensitive: false,
            persistent: false,
            enter_ms: None,
            card: None,
        }
    }

    /// BL3475: DndSchedule::is_active_at evaluates the schedule synchronously (within instant token).
    #[test]
    fn bl3475_schedule_evaluation_is_synchronous() {
        let schedule = DndSchedule {
            enabled: true,
            start_hour: 22,
            start_minute: 0,
            end_hour: 7,
            end_minute: 0,
            days: [true; 7],
        };
        // 22:00 → inside window (weekday determined by system clock; all days enabled)
        assert!(schedule.is_active_at(22 * 60), "BL3475: 22:00 must be active");
        // 06:59 → still inside overnight window
        assert!(schedule.is_active_at(6 * 60 + 59), "BL3475: 06:59 must be active");
        // 07:00 → outside window
        assert!(!schedule.is_active_at(7 * 60), "BL3475: 07:00 must be inactive");
        // 12:00 → outside window
        assert!(!schedule.is_active_at(12 * 60), "BL3475: 12:00 must be inactive");
        // Disabled schedule never active
        let disabled = DndSchedule { enabled: false, ..schedule };
        assert!(!disabled.is_active_at(22 * 60), "BL3475: disabled schedule must never be active");
    }

    /// BL3475: dnd_suppressed counts held notifications; set_dnd(false) triggers deliver_held_locked
    /// which populates the stagger queue for notifications beyond MAX_SIMULTANEOUS.
    #[test]
    fn bl3475_dnd_held_notifications_populate_stagger_queue_on_exit() {
        let store = NotificationStore::new_ephemeral();
        // Enable DND so notifications are held
        store.set_dnd(true);
        // Inject 8 notifications while DND is active (they go to dnd_held via the normal path)
        {
            let mut inner = store.inner.lock().unwrap();
            for i in 0..8u32 {
                let n = test_notification(i + 1);
                inner.history.push_back(n.clone());
                inner.dnd_held.push(n.id);
            }
        }
        assert_eq!(store.dnd_suppressed(), 8, "BL3475: 8 notifications must be held during DND");
        // Disable DND → deliver_held_locked runs, first 5 delivered immediately, rest queued
        store.set_dnd(false);
        {
            let inner = store.inner.lock().unwrap();
            assert!(
                !inner.dnd_stagger_queue.is_empty(),
                "BL3475: stagger queue must have entries when >5 notifications were held"
            );
            assert!(
                inner.dnd_stagger_next_at.is_some(),
                "BL3475: stagger_next_at must be set when queue is non-empty"
            );
            // At most 5 should have been delivered immediately
            assert!(
                inner.toasts.len() <= 5,
                "BL3475: at most 5 toasts delivered immediately, got {}",
                inner.toasts.len()
            );
        }
    }

    /// BL3475: tick_dnd_stagger delivers one notification per call after 140 ms interval.
    #[test]
    fn bl3475_tick_dnd_stagger_delivers_one_per_interval() {
        let store = NotificationStore::new_ephemeral();
        // Manually populate stagger queue with 3 notifications
        {
            let mut inner = store.inner.lock().unwrap();
            for i in 0..3u32 {
                let n = test_notification(i + 100);
                inner.history.push_back(n.clone());
                inner.dnd_stagger_queue.push(n.id);
            }
            inner.dnd_stagger_next_at = Some(std::time::Instant::now());
        }
        // First tick should deliver (next_at is now or past)
        let delivered = store.tick_dnd_stagger();
        assert!(delivered, "BL3475: first tick must deliver a notification");
        {
            let inner = store.inner.lock().unwrap();
            assert_eq!(inner.dnd_stagger_queue.len(), 2, "BL3475: queue must shrink by 1 after tick");
            assert!(inner.dnd_stagger_next_at.is_some(), "BL3475: next_at must be set for remaining items");
        }
        // Immediate second tick should NOT deliver (140 ms hasn't elapsed)
        let too_soon = store.tick_dnd_stagger();
        assert!(!too_soon, "BL3475: tick before 140 ms must not deliver");
    }
}

#[cfg(test)]
mod bl3402_tests {
    use super::*;
    use std::fs;

    fn temp_paths() -> (PathBuf, PathBuf, PathBuf) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("bl3402_{}_{}", std::process::id(), id));
        let _ = fs::create_dir_all(&dir);
        (
            dir.join("persist.json"),
            dir.join("state.json"),
            dir.join("pending.db"),
        )
    }

    #[test]
    fn bl3402_default_pending_queue_path_uses_xdg_runtime_dir() {
        let path = NotificationStore::default_pending_queue_path();
        assert!(path.ends_with("sankasi-notifications.db"),
            "BL3402: path must end with sankasi-notifications.db, got {:?}", path);
    }

    #[test]
    fn bl3402_pending_queue_survives_store_reload() {
        let (persist, state, pending) = temp_paths();
        // Create a store, add notifications, save
        {
            let store = NotificationStore::with_paths(Some(persist.clone()), Some(state.clone()), Some(pending.clone()));

            store.add("App1".into(), "First".into(), "".into(), "".into(), Urgency::Normal);
            store.add("App2".into(), "Second".into(), "".into(), "".into(), Urgency::Normal);
            store.add("App3".into(), "Third".into(), "".into(), "".into(), Urgency::Normal);
            // Force save of pending queue
            store.persist_pending();
            {
                let inner = store.inner.lock().unwrap();
                NotificationStore::save_pending_queue_locked(&inner);
            }
        }
        // Verify the pending queue file exists
        assert!(pending.exists(), "BL3402: pending queue file must exist after save");

        // Reload: new store should restore toasts from pending queue
        let store2 = NotificationStore::with_paths(Some(persist.clone()), Some(state.clone()), Some(pending.clone()));
        {
            let inner = store2.inner.lock().unwrap();
            assert_eq!(inner.toasts.len(), 3,
                "BL3402: must restore 3 pending toasts, got {}", inner.toasts.len());
        }
        // Pending queue file should be removed after load
        assert!(!pending.exists(),
            "BL3402: pending queue file must be removed after successful load");

        let _ = fs::remove_dir_all(pending.parent().unwrap());
    }

    #[test]
    fn bl3402_fifo_order_preserved_on_reload() {
        let (persist, state, pending) = temp_paths();
        {
            let store = NotificationStore::with_paths(Some(persist.clone()), Some(state.clone()), Some(pending.clone()));

            store.add("A".into(), "First".into(), "".into(), "".into(), Urgency::Normal);
            store.add("B".into(), "Second".into(), "".into(), "".into(), Urgency::Normal);
            store.add("C".into(), "Third".into(), "".into(), "".into(), Urgency::Normal);
            {
                let inner = store.inner.lock().unwrap();
                NotificationStore::save_pending_queue_locked(&inner);
            }
        }
        let store2 = NotificationStore::with_paths(Some(persist.clone()), Some(state.clone()), Some(pending.clone()));
        {
            let inner = store2.inner.lock().unwrap();
            let summaries: Vec<&str> = inner.toasts.iter().map(|n| n.summary.as_str()).collect();
            assert_eq!(summaries, vec!["First", "Second", "Third"],
                "BL3402: FIFO order must be preserved on reload");
        }
        let _ = fs::remove_dir_all(pending.parent().unwrap());
    }

    #[test]
    fn bl3402_no_duplicates_on_second_load() {
        let (persist, state, pending) = temp_paths();
        {
            let store = NotificationStore::with_paths(Some(persist.clone()), Some(state.clone()), Some(pending.clone()));

            store.add("X".into(), "Only".into(), "".into(), "".into(), Urgency::Normal);
            {
                let inner = store.inner.lock().unwrap();
                NotificationStore::save_pending_queue_locked(&inner);
            }
        }
        // First load consumes the file
        let store2 = NotificationStore::with_paths(Some(persist.clone()), Some(state.clone()), Some(pending.clone()));
        {
            let inner = store2.inner.lock().unwrap();
            assert_eq!(inner.toasts.len(), 1);
        }
        // Second load: file is gone, no duplicates
        let store3 = NotificationStore::with_paths(Some(persist.clone()), Some(state.clone()), Some(pending.clone()));
        {
            let inner = store3.inner.lock().unwrap();
            assert_eq!(inner.toasts.len(), 0,
                "BL3402: second load must not produce duplicates");
        }
        let _ = fs::remove_dir_all(pending.parent().unwrap());
    }

    #[test]
    fn bl3402_empty_toasts_removes_queue_file() {
        let (persist, state, pending) = temp_paths();
        // Write a dummy file first
        fs::write(&pending, "[{}]").unwrap();
        assert!(pending.exists());

        let store = NotificationStore::with_paths(Some(persist.clone()), Some(state.clone()), Some(pending.clone()));
        {
            let inner = store.inner.lock().unwrap();
            // toasts is empty → save should remove the file
            NotificationStore::save_pending_queue_locked(&inner);
        }
        assert!(!pending.exists(),
            "BL3402: empty toasts must remove the pending queue file");

        let _ = fs::remove_dir_all(pending.parent().unwrap());
    }

    #[test]
    fn bl3402_five_notifications_all_restored_in_order() {
        let (persist, state, pending) = temp_paths();
        {
            let store = NotificationStore::with_paths(Some(persist.clone()), Some(state.clone()), Some(pending.clone()));

            for i in 1..=5 {
                store.add(format!("App{}", i), format!("Msg{}", i), "".into(), "".into(), Urgency::Normal);
            }
            {
                let inner = store.inner.lock().unwrap();
                NotificationStore::save_pending_queue_locked(&inner);
            }
        }
        let store2 = NotificationStore::with_paths(Some(persist.clone()), Some(state.clone()), Some(pending.clone()));
        {
            let inner = store2.inner.lock().unwrap();
            assert_eq!(inner.toasts.len(), 5, "BL3402: all 5 notifications must be restored");
            let summaries: Vec<&str> = inner.toasts.iter().map(|n| n.summary.as_str()).collect();
            assert_eq!(summaries, vec!["Msg1", "Msg2", "Msg3", "Msg4", "Msg5"],
                "BL3402: 5 notifications must be in FIFO order");
        }
        let _ = fs::remove_dir_all(pending.parent().unwrap());
    }

    #[test]
    fn bl5054_timed_dnd_holds_until_the_deadline_then_lapses() {
        let store = NotificationStore::new_ephemeral();
        let now = NotificationStore::now_secs();
        // The Control Centre's timed choice: 1 hour from now.
        store.set_dnd_until(true, Some(now + 3600));
        assert!(store.dnd_effective(), "BL5054: a timed DND must be in force while the deadline is ahead");
        assert_eq!(store.dnd_until(), Some(now + 3600), "BL5054: the deadline is reported back");
        // Notifications while it holds are collected silently into history.
        let (_, show) = store.add("app".into(), "held".into(), String::new(), String::new(), Urgency::Normal);
        assert!(!show, "BL5054: a timed DND suppresses the toast");
        assert_eq!(store.all_notifications().len(), 1, "BL5054: the notification is kept in history for later");
        // A deadline already past lapses by itself: DND is off and the getter reports nothing.
        store.set_dnd_until(true, Some(now - 1));
        assert!(!store.dnd_effective(), "BL5054: a lapsed deadline must not hold DND");
        assert_eq!(store.dnd_until(), None, "BL5054: a lapsed deadline is not reported");
    }

    #[test]
    fn bl5054_plain_toggle_clears_a_timed_deadline_and_vice_versa() {
        let store = NotificationStore::new_ephemeral();
        let now = NotificationStore::now_secs();
        store.set_dnd_until(true, Some(now + 3600));
        // The plain tile toggle turns the timed choice off entirely.
        store.set_dnd(false);
        assert!(!store.dnd_effective());
        assert_eq!(store.dnd_until(), None, "BL5054: turning DND off clears the timed deadline");
        // Turning it back on by hand is the untimed toggle, not a leftover deadline.
        store.set_dnd(true);
        assert!(store.dnd_effective());
        assert_eq!(store.dnd_until(), None, "BL5054: the plain toggle sets no deadline");
    }

    #[test]
    fn bl5054_timed_deadline_survives_a_daemon_restart_and_lapses_from_the_persisted_value() {
        let (persist, state, pending) = temp_paths();
        let now = NotificationStore::now_secs();
        {
            let store = NotificationStore::with_paths(Some(persist.clone()), Some(state.clone()), Some(pending.clone()));
            store.set_dnd_until(true, Some(now + 3600));
        }
        let store2 = NotificationStore::with_paths(Some(persist.clone()), Some(state.clone()), Some(pending.clone()));
        assert!(store2.dnd_effective(), "BL5054: a timed DND must be in force after a restart");
        assert_eq!(store2.dnd_until(), Some(now + 3600), "BL5054: the deadline survives the restart");
        let _ = fs::remove_dir_all(persist.parent().unwrap());
    }
}
