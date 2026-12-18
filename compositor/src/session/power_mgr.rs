//! Real power management: idle dim, screen off, suspend (timeouts from Settings > Power in desktop.json), idle inhibition while
//! something plays or an app asks for it, the lid-close action, low-battery warnings and the fade to dim.
//!
//! Everything that decides is pure and headless-testable: [`IdleStages`] (the idle ladder with the clock passed in),
//! [`DimFade`] (the eased brightness factor, durations and curve from the motion registry), [`BatteryWarner`] (20 %, 10 % and 5 %
//! warnings with hysteresis), [`lid_action`] (the Settings lid action word to what the compositor does) and the parsers of
//! what the system reports (lid state, MPRIS players). The few things that touch the system (`systemctl`, `busctl`,
//! `powerprofilesctl`, sysfs) are small functions the main loop calls on the events these produce.

use std::time::{Duration, Instant};

// ───────────────────────── the idle ladder ─────────────────────────

/// Timeouts in seconds of input idle time; 0 = never. Dim, screen off and suspend are measured from the last input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PowerTimeouts {
    pub dim_secs: u64,
    pub off_secs: u64,
    pub suspend_secs: u64,
}

impl PowerTimeouts {
    pub fn from_desktop(cfg: &crate::config::platform_files::DesktopConfig) -> Self {
        let [dim, off, _, suspend] = ordered_idle_steps([cfg.dim_timeout_secs, cfg.dpms_timeout_secs,
            cfg.idle_lock_timeout_secs, cfg.suspend_timeout_secs]);
        Self { dim_secs: dim, off_secs: off, suspend_secs: suspend }
    }
}

/// Seconds the idle steps keep apart (dim, screen off, lock, suspend): each runs at least this long after the one before it.
pub const IDLE_GAP_SECS: u64 = 5;

/// The idle steps in the order they run: dim, screen off, lock, suspend (seconds; 0 = never). A step that is set never runs
/// before or with an earlier one that is set: it is moved to `IDLE_GAP_SECS` after it (a hand-edited desktop.json with the screen
/// blanking before it dims). Settings > Power offers only ordered combinations; this is the backstop in the service.
pub fn ordered_idle_steps(mut l: [u64; 4]) -> [u64; 4] {
    let mut prev = 0;
    for v in l.iter_mut() {
        if *v != 0 {
            if prev != 0 && *v < prev + IDLE_GAP_SECS {
                *v = prev + IDLE_GAP_SECS;
            }
            prev = *v;
        }
    }
    l
}

/// Where the ladder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Active,
    Dimmed,
    ScreenOff,
    Suspending,
}

/// What the main loop must do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerEvent {
    /// fade the screen down
    Dim,
    /// fade it back up (input, or an inhibitor appeared)
    Undim,
    ScreenOff,
    ScreenOn,
    /// lock if set to, then suspend
    Suspend,
}

/// The idle ladder: dim, then screen off, then suspend, each at its own idle time, none while inhibited, all undone by input.
#[derive(Debug, Clone)]
pub struct IdleStages {
    timeouts: PowerTimeouts,
    last_activity: Instant,
    last_tick: Instant,
    stage: Stage,
    inhibited: bool,
    events: Vec<PowerEvent>,
    input_seq: (u64, u64),
    resumed: bool,
}

/// A gap between two ticks this long means the machine slept (suspend, or the loop was frozen): it counts as input, so the
/// screen is on and the ladder starts again after a resume.
pub const RESUME_GAP: Duration = Duration::from_secs(20);

impl IdleStages {
    pub fn new(timeouts: PowerTimeouts, now: Instant) -> Self {
        Self { timeouts, last_activity: now, last_tick: now, stage: Stage::Active, inhibited: false, events: Vec::new(), input_seq: (0, 0), resumed: false }
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    pub fn timeouts(&self) -> PowerTimeouts {
        self.timeouts
    }

    /// New timeouts from Settings, applied live to the episode in progress (a shorter one can fire at once).
    pub fn set_timeouts(&mut self, t: PowerTimeouts) {
        self.timeouts = t;
        if t.off_secs == 0 && self.stage == Stage::ScreenOff { self.undo(); }
    }

    /// Something is inhibiting idle (an idle inhibitor, a playing video): the ladder stays at Active.
    pub fn set_inhibited(&mut self, inhibited: bool, now: Instant) {
        if inhibited && !self.inhibited {
            self.activity(now);
        }
        self.inhibited = inhibited;
    }

    pub fn is_inhibited(&self) -> bool {
        self.inhibited
    }

    /// Observe delivered and physical activity without changing lock filtering.
    pub fn observe_input(&mut self, seq: (u64, u64), now: Instant) -> bool {
        if self.input_seq == seq { return false; }
        self.input_seq = seq;
        self.activity(now);
        true
    }

    /// Input (key, pointer, touch): everything is undone and the idle time starts again.
    pub fn activity(&mut self, now: Instant) {
        self.last_activity = now;
        self.undo();
    }

    fn undo(&mut self) {
        match self.stage {
            Stage::Active => {}
            Stage::Dimmed => self.events.push(PowerEvent::Undim),
            Stage::ScreenOff | Stage::Suspending => {
                self.events.push(PowerEvent::ScreenOn);
                self.events.push(PowerEvent::Undim);
            }
        }
        self.stage = Stage::Active;
    }

    /// BL2482: whether the machine woke from a suspend since this was last asked (a tick gap of `RESUME_GAP`); asking clears it.
    pub fn take_resumed(&mut self) -> bool {
        std::mem::take(&mut self.resumed)
    }

    /// Advance to `now`; the events to act on are in `drain`.
    pub fn tick(&mut self, now: Instant) {
        if now.saturating_duration_since(self.last_tick) >= RESUME_GAP {
            self.last_activity = now;
            self.undo();
            self.resumed = true;
        }
        self.last_tick = now;
        if self.inhibited {
            // an inhibited session is active: nothing climbs the ladder
            self.last_activity = now;
            self.undo();
            return;
        }
        let idle = now.saturating_duration_since(self.last_activity).as_secs();
        let due = |secs: u64| secs > 0 && idle >= secs;
        let t = self.timeouts;
        loop {
            match self.stage {
                Stage::Active if due(t.dim_secs) && (t.off_secs == 0 || t.dim_secs < t.off_secs) => {
                    self.stage = Stage::Dimmed;
                    self.events.push(PowerEvent::Dim);
                }
                Stage::Active | Stage::Dimmed if due(t.off_secs) => {
                    self.stage = Stage::ScreenOff;
                    self.events.push(PowerEvent::ScreenOff);
                }
                Stage::Active | Stage::Dimmed | Stage::ScreenOff if due(t.suspend_secs) => {
                    self.stage = Stage::Suspending;
                    self.events.push(PowerEvent::Suspend);
                }
                _ => break,
            }
        }
    }

    pub fn drain(&mut self) -> Vec<PowerEvent> {
        std::mem::take(&mut self.events)
    }

    /// How long until the next stage is due (None: nothing is due), so the loop can sleep no longer than that.
    pub fn until_next(&self, now: Instant) -> Option<Duration> {
        if self.inhibited {
            return None;
        }
        let t = self.timeouts;
        let next = match self.stage {
            Stage::Active => [t.dim_secs, t.off_secs, t.suspend_secs].into_iter().filter(|s| *s > 0).min(),
            Stage::Dimmed => [t.off_secs, t.suspend_secs].into_iter().filter(|s| *s > 0).min(),
            Stage::ScreenOff => (t.suspend_secs > 0).then_some(t.suspend_secs),
            Stage::Suspending => None,
        }?;
        Some(Duration::from_secs(next).saturating_sub(now.saturating_duration_since(self.last_activity)))
    }
}

// ───────────────────────── the fade ─────────────────────────

/// The picture's brightness while dimmed, as a fraction of normal.
pub const DIM_LEVEL: f32 = 0.35;

/// The eased brightness factor (1.0 normal .. `DIM_LEVEL`). Dimming runs over the registry's `signature` token three times
/// over (about a second: slow enough to read as a fade) on its `standard` curve; undimming (input) runs over `fast` so the
/// screen is back at once; under Reduce motion both are instant.
#[derive(Debug, Clone)]
pub struct DimFade {
    from: f32,
    to: f32,
    started: Instant,
    duration: Duration,
    dimmed: bool,
    /// BL2481: the most brightness the battery allows (critical charge: half), whatever the idle ladder says
    cap: Option<f32>,
}

impl DimFade {
    pub fn new(now: Instant) -> Self {
        Self { from: 1.0, to: 1.0, started: now, duration: Duration::ZERO, dimmed: false, cap: None }
    }

    /// Fade toward dimmed (`true`) or normal (`false`). Starts from where the fade is now, so a cancel never jumps.
    pub fn set_dimmed(&mut self, dimmed: bool, now: Instant, reduced_motion: bool) {
        self.dimmed = dimmed;
        self.retarget(now, reduced_motion);
    }

    /// BL2481: hold the brightness at or below `cap` (None: no limit) until it is lifted; the idle ladder's dim and undim work under it.
    pub fn set_cap(&mut self, cap: Option<f32>, now: Instant, reduced_motion: bool) {
        self.cap = cap;
        self.retarget(now, reduced_motion);
    }

    pub fn cap(&self) -> Option<f32> {
        self.cap
    }

    fn retarget(&mut self, now: Instant, reduced_motion: bool) {
        let base = if self.dimmed { DIM_LEVEL } else { 1.0 };
        let to = self.cap.map_or(base, |c| base.min(c));
        if (to - self.to).abs() < f32::EPSILON {
            return;
        }
        let dimming = to < self.to;
        self.from = self.level(now);
        self.to = to;
        self.started = now;
        let reg = sankasi_motion::registry();
        let ms = if reduced_motion {
            0.0
        } else if dimming {
            reg.token_ms("signature") * 3.0
        } else {
            reg.token_ms("fast")
        };
        self.duration = Duration::from_secs_f64(ms / 1000.0);
    }

    /// The factor at `now`.
    pub fn level(&self, now: Instant) -> f32 {
        if self.duration.is_zero() {
            return self.to;
        }
        let u = (now.saturating_duration_since(self.started).as_secs_f64() / self.duration.as_secs_f64()).clamp(0.0, 1.0);
        let e = sankasi_motion::registry().curve("standard").eval(u) as f32;
        self.from + (self.to - self.from) * e
    }

    /// Whether the fade is still moving at `now`.
    pub fn moving(&self, now: Instant) -> bool {
        !self.duration.is_zero() && now.saturating_duration_since(self.started) < self.duration
    }

    pub fn target_is_dim(&self) -> bool {
        self.to < 1.0
    }
}

// ───────────────────────── lid ─────────────────────────

/// What closing the lid does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LidAction {
    Suspend,
    /// BL3027's "Hibernate": the machine is written to disk and powers off (logind `hibernate`), after the same lock and debounce as a suspend
    Hibernate,
    PowerOff,
    /// lock and turn the screen off, stay running
    Lock,
    Nothing,
}

/// Settings' lid word (`lid_close_action` in desktop.json: suspend, hibernate, poweroff, lock, ignore) to the action.
/// Hibernate hibernates (the Settings dropdown offers it, so the compositor must honour it); an unknown word is the default, suspend.
pub fn lid_action(word: &str) -> LidAction {
    match word.trim() {
        "hibernate" => LidAction::Hibernate,
        "poweroff" | "shutdown" => LidAction::PowerOff,
        "lock" => LidAction::Lock,
        "ignore" | "nothing" => LidAction::Nothing,
        _ => LidAction::Suspend,
    }
}

/// A libinput switch toggle: `Some(closed)` when it is the lid switch, None for any other switch (tablet mode).
pub fn lid_from_switch(is_lid: bool, on: bool) -> Option<bool> {
    is_lid.then_some(on)
}

/// Commits per second at or above which a fullscreen window counts as playing video (video is 24 to 60 fps; a static page,
/// a caret blink or a clock redraws far less).
pub const VIDEO_COMMITS_PER_SEC: f32 = 15.0;

/// Tells whether any fullscreen window is committing continuously, from the per-window commit counters sampled over time.
/// Only fullscreen windows count; a window leaving fullscreen or closing stops counting at once.
#[derive(Debug, Default)]
pub struct CommitRate {
    last: Option<Instant>,
    seen: std::collections::HashMap<u64, u64>,
    playing: bool,
}

impl CommitRate {
    /// `windows`: (id, fullscreen, total commits so far). Call about once a second; returns whether video is playing.
    pub fn sample(&mut self, now: Instant, windows: &[(u64, bool, u64)]) -> bool {
        let dt = self.last.map(|l| now.saturating_duration_since(l).as_secs_f32());
        let mut playing = false;
        let mut next = std::collections::HashMap::new();
        for &(id, fullscreen, commits) in windows {
            if let (Some(dt), Some(&before)) = (dt, self.seen.get(&id)) {
                if fullscreen && dt >= 0.2 && commits.saturating_sub(before) as f32 / dt >= VIDEO_COMMITS_PER_SEC {
                    playing = true;
                }
            }
            next.insert(id, commits);
        }
        self.seen = next;
        self.last = Some(now);
        self.playing = playing;
        playing
    }
    pub fn playing(&self) -> bool {
        self.playing
    }
}

/// Where power decisions land: the screen, the fade, the lock and the machine. The compositor implements it over the DRM
/// backend and its state; tests implement it with a recorder, so the whole chain is checked without a display.
pub trait PowerSink {
    /// Switch every output on or off; returns the number confirmed in that mode.
    fn screen(&mut self, on: bool) -> usize;
    fn dim(&mut self, dimmed: bool);
    fn lock(&mut self);
    fn suspend(&mut self);
    /// Write the machine to disk and power off. A sink that cannot (a test's recorder) suspends.
    fn hibernate(&mut self) {
        self.suspend();
    }
    fn power_off(&mut self);
}

/// Shared scan-out/protocol view of a connector's confirmed power mode.
pub fn output_powered(state: &crate::state::CompositorState, name: &str) -> bool {
    state.output_power.get(if name.is_empty(){"HEADLESS-1"}else{name}).copied().unwrap_or(true)
}

/// Commit only successful hardware transitions, preserving logical output layout.
/// The injected writer is the DRM boundary; headless protocol tests observe it.
pub fn set_output_power(state: &mut crate::state::CompositorState, target: Option<&str>, on: bool,
                        mut write: impl FnMut(&str, bool) -> bool) -> usize {
    let mut applied = 0;
    for output in state.outputs.iter().filter(|o| o.active) {
        let name = if output.config.name.is_empty() { "HEADLESS-1" } else { &output.config.name };
        if target.is_some_and(|target| target != name) { continue; }
        let current = state.output_power.get(name).copied().unwrap_or(true);
        if current == on || write(name, on) {
            state.output_power.insert(name.to_string(), on);
            applied += 1;
        }
    }
    state.power_outputs_off = state.outputs.iter().filter(|o| o.active)
        .filter(|o| state.output_power.get(if o.config.name.is_empty(){"HEADLESS-1"}else{&o.config.name}) == Some(&false)).count();
    applied
}

/// Real input also wakes outputs explicitly powered off by an output-power
/// client, even when the idle ladder itself had not reached ScreenOff.
pub fn input_activity(power: &mut IdleStages, state: &mut crate::state::CompositorState, now: Instant,
                      write: impl FnMut(&str, bool) -> bool) -> bool {
    let changed = power.observe_input((state.input_seq, state.physical_input_seq), now);
    if changed && state.power_outputs_off != 0 { set_output_power(state, None, true, write); }
    changed
}

/// Carry out one ladder event on the sink.
pub fn apply_event(ev: PowerEvent, lock_on_suspend: bool, sink: &mut dyn PowerSink) {
    match ev {
        PowerEvent::Dim => sink.dim(true),
        PowerEvent::Undim => sink.dim(false),
        PowerEvent::ScreenOff => {
            sink.screen(false);
        }
        PowerEvent::ScreenOn => {
            sink.screen(true);
        }
        PowerEvent::Suspend => {
            if lock_on_suspend {
                sink.lock();
            }
            sink.suspend();
        }
    }
}

/// Carry out the lid-close action (only called on the closing edge).
pub fn apply_lid(action: LidAction, lock_on_suspend: bool, sink: &mut dyn PowerSink) {
    match action {
        LidAction::Suspend => {
            if lock_on_suspend {
                sink.lock();
            }
            sink.suspend();
        }
        LidAction::Hibernate => {
            if lock_on_suspend {
                sink.lock();
            }
            sink.hibernate();
        }
        LidAction::PowerOff => sink.power_off(),
        LidAction::Lock => {
            sink.lock();
            sink.screen(false);
        }
        LidAction::Nothing => {}
    }
}

/// `/proc/acpi/button/lid/*/state` text ("state:      closed") -> whether the lid is closed.
pub fn parse_lid_state(text: &str) -> Option<bool> {
    let t = text.to_lowercase();
    if t.contains("closed") {
        Some(true)
    } else if t.contains("open") {
        Some(false)
    } else {
        None
    }
}

/// Tracks the lid and reports the closing edge.
#[derive(Debug, Default)]
pub struct LidWatcher {
    closed: Option<bool>,
    opened: bool,
}

impl LidWatcher {
    /// Feed the lid state; true on the open -> closed edge.
    pub fn update(&mut self, closed: bool) -> bool {
        let edge = closed && self.closed == Some(false);
        self.opened |= !closed && self.closed == Some(true);
        self.closed = Some(closed);
        edge
    }

    /// The lid state last fed (None before any).
    pub fn is_closed(&self) -> Option<bool> {
        self.closed
    }

    /// BL2483: whether the lid was opened (closed -> open) since this was last asked; asking clears it.
    pub fn take_opened(&mut self) -> bool {
        std::mem::take(&mut self.opened)
    }
}

/// BL2483: how long the lid must stay closed on battery before the machine suspends (a bump of the lid does not).
pub const LID_DEBOUNCE: Duration = Duration::from_secs(3);

/// BL2483: the lid-close policy for the Settings action `suspend` (the default): closing it on battery suspends after
/// `LID_DEBOUNCE` unless it is opened again first; closing it on mains power locks the screen and leaves the machine running.
/// Every other action (power off, lock, ignore) is carried out at once as Settings says.
#[derive(Debug, Default)]
pub struct LidSuspend {
    due: Option<Instant>,
    /// the debounced action is a hibernate, not a suspend
    hibernate: bool,
}

impl LidSuspend {
    /// The lid was closed at `now`: what to do at once (the debounced suspend comes from `tick`).
    pub fn closed(&mut self, action: LidAction, on_ac: bool, now: Instant) -> LidAction {
        self.due = None;
        self.hibernate = false;
        match action {
            LidAction::Suspend | LidAction::Hibernate if on_ac => LidAction::Lock,
            LidAction::Suspend | LidAction::Hibernate => {
                self.due = Some(now + LID_DEBOUNCE);
                self.hibernate = action == LidAction::Hibernate;
                LidAction::Nothing
            }
            other => other,
        }
    }

    /// The lid was opened: a suspend waiting for its debounce is dropped.
    pub fn opened(&mut self) {
        self.due = None;
    }

    /// True once, when the debounce of a closed lid has run out at `now`.
    pub fn tick(&mut self, now: Instant) -> bool {
        self.tick_action(now).is_some()
    }

    /// Once, when the debounce has run out at `now`: what to do (suspend or hibernate, as the lid action said).
    pub fn tick_action(&mut self, now: Instant) -> Option<LidAction> {
        match self.due {
            Some(t) if now >= t => {
                self.due = None;
                Some(if std::mem::take(&mut self.hibernate) { LidAction::Hibernate } else { LidAction::Suspend })
            }
            _ => None,
        }
    }

    pub fn pending(&self) -> bool {
        self.due.is_some()
    }
}

/// BL3074: closing the lid locks the screen this long after the lid sensor event, if it is still closed: a lid nudged shut and open again
/// does not lock, and a lock that must be there within 500 ms is. (Not for the lid action "ignore": a laptop used with an external
/// monitor keeps its session.)
pub const LID_LOCK_AFTER: Duration = Duration::from_millis(400);

/// BL3074: the lid lock. Once it has engaged the session stays locked however soon the lid is opened again (coordinator ruling, 30 Nov:
/// the secure default, no password-free restore); only a lid shut and opened again inside the 400 ms before it engages locks nothing.
#[derive(Debug, Default)]
pub struct LidLock {
    due: Option<Instant>,
}

impl LidLock {
    /// The lid closed at `now`: the lock is due [`LID_LOCK_AFTER`] later (not for `Nothing`).
    pub fn closed(&mut self, action: LidAction, now: Instant) {
        self.due = (action != LidAction::Nothing).then_some(now + LID_LOCK_AFTER);
    }

    /// True once, when the lock is due at `now`.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.due.is_some_and(|d| now >= d) {
            self.due = None;
            return true;
        }
        false
    }

    /// How long until the lock is due (the loop sleeps no longer).
    pub fn wake_in(&self, now: Instant) -> Option<Duration> {
        self.due.map(|d| d.saturating_duration_since(now))
    }

    /// The lid opened: a lock that has not engaged yet is dropped. A session that is already locked stays locked.
    pub fn opened(&mut self) {
        self.due = None;
    }
}

/// BL3074: the lid lock is due at `now`: lock the session (the screen is off, so the lock screen is complete when the lid opens: its
/// fade-in is settled, no blank first frame). True when it locked now.
pub fn lid_lock_step(lock: &mut LidLock, state: &mut crate::state::CompositorState, now: Instant) -> bool {
    if !lock.tick(now) {
        return false;
    }
    let did = super::idle_lock::lock_now(state);
    if did {
        state.lock_prompt.settle_motion();
    }
    did
}

/// The lid state from the system (the first lid switch there is), None on a machine without one.
pub fn read_lid_closed() -> Option<bool> {
    let dir = std::fs::read_dir("/proc/acpi/button/lid").ok()?;
    for e in dir.flatten() {
        if let Ok(t) = std::fs::read_to_string(e.path().join("state")) {
            if let Some(c) = parse_lid_state(&t) {
                return Some(c);
            }
        }
    }
    None
}

// ───────────────────────── battery ─────────────────────────

/// The warning levels, percent.
/// BL3248: the first warning is at 20 percent, once per discharge cycle (BL2481 had 15); at 10 percent and below a reminder repeats every five
/// minutes until the charger is plugged in or the machine suspends. The warnings re-arm at 25 percent (a margin over the first level, so a reading
/// that hovers at 20 does not warn over and over) or when charging.
pub const WARN_PERCENT: u8 = 20;
pub const REARM_PERCENT: u8 = 25;
/// BL3248: from this level down the warning repeats.
pub const REMIND_PERCENT: u8 = 10;
pub const REMIND_EVERY: Duration = Duration::from_secs(300);
/// BL2481: the brightness the screen is held to at the critical level.
pub const CRITICAL_BRIGHTNESS: f32 = 0.5;
pub const CRITICAL_PERCENT: u8 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryWarning {
    /// at 20 % and falling: warn (percentage and time left), and switch to the power saver profile
    Low(u8),
    /// BL3248: at 10 % and below, every five minutes: the same warning again
    Reminder(u8),
    /// at 5 %: warn again, loudly
    Critical(u8),
    /// the charger is back or the level recovered: restore the profile
    Recovered,
}

/// Fires the first warning once per discharge cycle (20 %), a reminder every five minutes from 10 % down until charging or suspend, and the
/// critical one once (5 %).
#[derive(Debug, Default)]
pub struct BatteryWarner {
    low_sent: bool,
    critical_sent: bool,
    last_reminder: Option<Instant>,
    /// the machine suspended in this cycle: no more reminders until the charger comes back
    suspended: bool,
}

impl BatteryWarner {
    /// The machine is suspending: the reminders of this discharge cycle stop.
    pub fn suspended(&mut self) {
        self.suspended = true;
    }

    pub fn update(&mut self, percent: u8, charging: bool, present: bool, now: Instant) -> Option<BatteryWarning> {
        if !present {
            return None;
        }
        if charging || percent >= REARM_PERCENT {
            let was = self.low_sent || self.critical_sent;
            *self = BatteryWarner::default();
            return was.then_some(BatteryWarning::Recovered);
        }
        if percent <= CRITICAL_PERCENT && !self.critical_sent {
            self.critical_sent = true;
            self.low_sent = true;
            self.last_reminder = Some(now);
            return Some(BatteryWarning::Critical(percent));
        }
        if percent <= REMIND_PERCENT && !self.suspended {
            let due = self.last_reminder.is_none_or(|t| now.saturating_duration_since(t) >= REMIND_EVERY);
            if due {
                self.last_reminder = Some(now);
                if !self.low_sent {
                    self.low_sent = true;
                    return Some(BatteryWarning::Low(percent));
                }
                return Some(BatteryWarning::Reminder(percent));
            }
            return None;
        }
        if percent <= WARN_PERCENT && percent > REMIND_PERCENT && !self.low_sent {
            self.low_sent = true;
            return Some(BatteryWarning::Low(percent));
        }
        None
    }
}

/// (percent, charging) of the first battery, None without one.
pub fn read_battery() -> Option<(u8, bool)> {
    let b = super::battery_notify::BatteryBackend::read_battery(&super::battery_notify::SysfsBattery);
    b.present.then_some((b.percent, b.charging))
}

/// BL2481: what the warnings read of the battery: the level, whether it charges, and how long it lasts at the present draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryReading {
    pub percent: u8,
    pub charging: bool,
    pub time_to_empty: Option<Duration>,
}

/// The time left from sysfs numbers: what is left (energy in uWh or charge in uAh) over the draw (uW or uA), in hours.
pub fn time_to_empty(left: u64, draw: u64) -> Option<Duration> {
    (draw > 0).then(|| Duration::from_secs(left.saturating_mul(3600) / draw))
}

/// "1 h 12 min", "23 min" (under a minute: "under a minute").
pub fn format_remaining(d: Duration) -> String {
    let minutes = d.as_secs() / 60;
    match (minutes / 60, minutes % 60) {
        (0, 0) => "under a minute".into(),
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// BL3248: a number from `busctl get-property` output (`d 19`, `u 2`, `x 1800`).
pub fn parse_busctl_number(out: &str) -> Option<f64> {
    out.split_whitespace().nth(1)?.parse().ok()
}

/// `b true` / `b false`.
pub fn parse_busctl_bool(out: &str) -> Option<bool> {
    match out.split_whitespace().nth(1)? {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// UPower's device State: 1 charging, 4 fully charged and 5 pending charge count as on the charger; 2 discharging, 3 empty, 6 pending discharge do not.
pub fn upower_charging(state: u32) -> bool {
    matches!(state, 1 | 4 | 5)
}

/// The reading from UPower's DisplayDevice properties (Percentage, State, TimeToEmpty in seconds, 0 when unknown, IsPresent).
pub fn upower_reading(percentage: f64, state: u32, time_to_empty_s: i64, present: bool) -> Option<BatteryReading> {
    present.then(|| {
        let charging = upower_charging(state);
        BatteryReading {
            percent: percentage.round().clamp(0.0, 100.0) as u8,
            charging,
            time_to_empty: (!charging && time_to_empty_s > 0).then(|| Duration::from_secs(time_to_empty_s as u64)),
        }
    })
}

/// BL3248: the battery from the real UPower daemon over D-Bus (`busctl --system get-property` on its DisplayDevice, the composite of all batteries). `bus`
/// is a bus address to use instead of the system bus (a private bus with a mock UPower in a test). None when UPower is not there.
pub fn read_upower_reading_on(bus: Option<&str>) -> Option<BatteryReading> {
    let get = |prop: &str| -> Option<String> {
        let mut c = std::process::Command::new("busctl");
        c.args(["--system", "--no-pager", "get-property", "org.freedesktop.UPower", "/org/freedesktop/UPower/devices/DisplayDevice", "org.freedesktop.UPower.Device", prop]);
        if let Some(addr) = bus {
            c.env("DBUS_SYSTEM_BUS_ADDRESS", addr);
        }
        let o = c.stderr(std::process::Stdio::null()).output().ok()?;
        o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let present = parse_busctl_bool(&get("IsPresent")?)?;
    let percentage = parse_busctl_number(&get("Percentage")?)?;
    let state = parse_busctl_number(&get("State")?)? as u32;
    let tte = parse_busctl_number(&get("TimeToEmpty")?).unwrap_or(0.0) as i64;
    upower_reading(percentage, state, tte, present)
}

/// The battery with the time it has left: UPower when it is running, else sysfs (None without a battery).
pub fn read_battery_reading() -> Option<BatteryReading> {
    read_upower_reading_on(None).or_else(read_sysfs_reading)
}

/// The first battery of the machine with the time it has left (None without one).
pub fn read_sysfs_reading() -> Option<BatteryReading> {
    let (percent, charging) = read_battery()?;
    let dir = std::fs::read_dir("/sys/class/power_supply").ok()?.flatten().find(|e| e.file_name().to_str().is_some_and(|n| n.starts_with("BAT")))?.path();
    let num = |name: &str| std::fs::read_to_string(dir.join(name)).ok().and_then(|t| t.trim().parse::<u64>().ok());
    let time = if charging {
        None
    } else {
        num("energy_now").zip(num("power_now")).and_then(|(e, p)| time_to_empty(e, p)).or_else(|| num("charge_now").zip(num("current_now")).and_then(|(c, i)| time_to_empty(c, i)))
    };
    Some(BatteryReading { percent, charging, time_to_empty: time })
}

/// Whether the machine runs on mains power (a battery that charges, is full, or is not drawing; true without a battery).
pub fn on_ac_power() -> bool {
    let b = super::battery_notify::BatteryBackend::read_battery(&super::battery_notify::SysfsBattery);
    !b.present || b.on_ac
}

/// Where the battery policy's decisions land (tests record them; the compositor sends the notification over D-Bus, switches
/// power-profiles-daemon and holds the screen's brightness).
pub trait BatterySink {
    /// A notification that stays until it is dismissed (`critical`: urgency critical).
    fn notify(&mut self, summary: &str, body: &str, critical: bool);
    fn current_profile(&mut self) -> Option<String>;
    fn set_profile(&mut self, name: &str);
    /// Hold the brightness at or below this fraction of normal (None: lift the limit).
    fn brightness_cap(&mut self, cap: Option<f32>);
}

/// BL2481: what the battery level does, once per discharge. At 15 %: a persistent warning with the percentage and the time left,
/// and the power saver profile. At 5 %: a critical warning, the screen held to half brightness and the power saver profile forced.
/// When the charger comes back (or the level recovers) the profile and the brightness go back.
#[derive(Debug, Default)]
pub struct BatteryPolicy {
    warner: BatteryWarner,
    saved_profile: Option<String>,
}

impl BatteryPolicy {
    /// The machine is suspending: the five-minute reminders stop (BL3248).
    pub fn suspended(&mut self) {
        self.warner.suspended();
    }

    pub fn step(&mut self, reading: BatteryReading, warnings_on: bool, sink: &mut dyn BatterySink) {
        self.step_at(reading, warnings_on, sink, Instant::now());
    }

    pub fn step_at(&mut self, reading: BatteryReading, warnings_on: bool, sink: &mut dyn BatterySink, now: Instant) {
        let left = reading.time_to_empty.map(|t| format!(" (about {} left)", format_remaining(t))).unwrap_or_default();
        match self.warner.update(reading.percent, reading.charging, true, now) {
            Some(BatteryWarning::Low(p)) if warnings_on => {
                sink.notify("Battery low", &format!("{p}% left{left}. Plug in the charger."), false);
                self.power_saver(sink);
            }
            Some(BatteryWarning::Reminder(p)) if warnings_on => {
                sink.notify("Battery low", &format!("{p}% left{left}. Plug in the charger."), false);
            }
            Some(BatteryWarning::Critical(p)) if warnings_on => {
                sink.notify("Battery critically low", &format!("{p}% left{left}. The screen is dimmed to save power. Plug in now."), true);
                self.power_saver(sink);
                sink.brightness_cap(Some(CRITICAL_BRIGHTNESS));
            }
            Some(BatteryWarning::Recovered) => {
                if let Some(p) = self.saved_profile.take() {
                    sink.set_profile(&p);
                }
                sink.brightness_cap(None);
            }
            _ => {}
        }
    }

    fn power_saver(&mut self, sink: &mut dyn BatterySink) {
        if self.saved_profile.is_none() {
            self.saved_profile = sink.current_profile().or(Some("balanced".into()));
        }
        sink.set_profile("power-saver");
    }
}

// ───────────────────────── players (video) ─────────────────────────

/// `busctl --user list` lines -> the MPRIS player bus names.
pub fn parse_mpris_names(list: &str) -> Vec<String> {
    list.lines()
        .filter_map(|l| l.split_whitespace().next())
        .filter(|n| n.starts_with("org.mpris.MediaPlayer2."))
        .map(|n| n.to_string())
        .collect()
}

/// `busctl get-property ... PlaybackStatus` output (`s "Playing"`) -> playing?
pub fn parse_playback_status(out: &str) -> bool {
    out.trim().trim_start_matches("s ").trim_matches('"') == "Playing"
}

/// Whether any MPRIS player is playing right now (a video player, a browser tab with media). Runs `busctl` (a few ms); the
/// caller asks every ten seconds or so.
pub fn any_player_playing() -> bool {
    use std::process::Command;
    let Ok(list) = Command::new("busctl").args(["--user", "--no-pager", "list"]).output() else { return false };
    if !list.status.success() {
        return false;
    }
    parse_mpris_names(&String::from_utf8_lossy(&list.stdout)).iter().any(|name| {
        Command::new("busctl")
            .args(["--user", "get-property", name, "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", "PlaybackStatus"])
            .output()
            .map(|o| o.status.success() && parse_playback_status(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or(false)
    })
}

// ───────────────────────── doing things ─────────────────────────

/// A desktop notification through the session's notification service (`Notify` over `busctl --user`); best effort.
pub fn notify(summary: &str, body: &str, critical: bool) {
    notify_with_timeout(summary, body, critical, -1)
}

/// BL2481: a notification that stays until dismissed (expire timeout 0).
pub fn notify_persistent(summary: &str, body: &str, critical: bool) {
    notify_with_timeout(summary, body, critical, 0)
}

fn notify_with_timeout(summary: &str, body: &str, critical: bool, expire_ms: i32) {
    let hints = if critical { "1 urgency y 2" } else { "0" };
    let _ = std::process::Command::new("busctl")
        .args(["--user", "call", "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "Notify", "susssasa{sv}i", "Power", "0", "battery-low", summary, body, "0"])
        .args(hints.split(' '))
        .arg(expire_ms.to_string())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

/// Switch the power-profiles-daemon profile when the daemon is there (`powerprofilesctl`); the previous one when asked for.
pub fn set_profile(name: &str) {
    let _ = std::process::Command::new("powerprofilesctl").args(["set", name]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
}

pub fn current_profile() -> Option<String> {
    let o = std::process::Command::new("powerprofilesctl").arg("get").output().ok().filter(|o| o.status.success())?;
    let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Suspend the machine through logind.
pub fn suspend_now() {
    let _ = std::process::Command::new("systemctl").arg("suspend").spawn();
}

/// Hibernate the machine through logind.
pub fn hibernate_now() {
    let _ = std::process::Command::new("systemctl").arg("hibernate").spawn();
}

/// Restart the machine through logind.
pub fn reboot_now() {
    let _ = std::process::Command::new("systemctl").arg("reboot").spawn();
}

/// Power the machine off through logind.
pub fn power_off_now() {
    let _ = std::process::Command::new("systemctl").arg("poweroff").spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reviewer 26 Nov P1: Settings showed "Dim 2 minutes, Screen blank 1 minute": the screen went off before it dimmed.
    #[test]
    fn idle_steps_run_dim_then_blank_then_lock_then_suspend() {
        assert_eq!(ordered_idle_steps([120, 60, 300, 0]), [120, 125, 300, 0]);
        assert_eq!(ordered_idle_steps([600, 300, 300, 900]), [600, 605, 610, 900]);
        assert_eq!(ordered_idle_steps([0, 60, 0, 30]), [0, 60, 0, 65], "never (0) is skipped");
        assert_eq!(ordered_idle_steps([0; 4]), [0; 4]);
        assert_eq!(ordered_idle_steps([60, 120, 300, 900]), [60, 120, 300, 900], "an ordered ladder is untouched");
    }

    /// The ladder the clock walks follows the order even for a misordered setting: dim first, the screen off after it.
    #[test]
    fn a_misordered_setting_still_dims_before_the_screen_goes_off() {
        let [dim, off, _lock, suspend] = ordered_idle_steps([120, 60, 0, 0]);
        let (mut s, t0) = {
            let now = t0();
            (IdleStages::new(PowerTimeouts { dim_secs: dim, off_secs: off, suspend_secs: suspend }, now), now)
        };
        let mut seen = Vec::new();
        for sec in 1..=140u64 {
            s.tick(t0 + Duration::from_secs(sec));
            seen.extend(s.drain());
        }
        assert_eq!(seen, vec![PowerEvent::Dim, PowerEvent::ScreenOff]);
    }

    fn t0() -> Instant {
        Instant::now()
    }
    fn at(base: Instant, secs: u64) -> Instant {
        base + Duration::from_secs(secs)
    }
    fn stages(dim: u64, off: u64, suspend: u64) -> (IdleStages, Instant) {
        let now = t0();
        (IdleStages::new(PowerTimeouts { dim_secs: dim, off_secs: off, suspend_secs: suspend }, now), now)
    }

    /// Tick once a second up to `upto` seconds after `b`, as the main loop does (a gap of RESUME_GAP is a resume).
    fn climb(s: &mut IdleStages, b: Instant, upto: u64) {
        let from = s.last_tick.saturating_duration_since(b).as_secs() + 1;
        for k in from..=upto {
            s.tick(at(b, k));
        }
    }

    /// Dim, then screen off, then suspend, each at its own idle time and each once.
    #[test]
    fn the_ladder_climbs_dim_off_suspend_in_order_and_once() {
        let (mut s, b) = stages(10, 20, 40);
        climb(&mut s, b, 9);
        assert!(s.drain().is_empty());
        climb(&mut s, b, 10);
        assert_eq!(s.drain(), vec![PowerEvent::Dim]);
        climb(&mut s, b, 19);
        assert!(s.drain().is_empty(), "dim only once");
        climb(&mut s, b, 20);
        assert_eq!(s.drain(), vec![PowerEvent::ScreenOff]);
        climb(&mut s, b, 39);
        assert!(s.drain().is_empty());
        climb(&mut s, b, 40);
        assert_eq!(s.drain(), vec![PowerEvent::Suspend]);
        assert_eq!(s.stage(), Stage::Suspending);
        climb(&mut s, b, 60);
        assert!(s.drain().is_empty(), "suspend only once");
    }

    #[test]
    fn input_undoes_everything_and_the_ladder_starts_again() {
        let (mut s, b) = stages(10, 20, 0);
        climb(&mut s, b, 12);
        assert_eq!(s.drain(), vec![PowerEvent::Dim]);
        s.activity(at(b, 13));
        assert_eq!(s.drain(), vec![PowerEvent::Undim], "input cancels the dim");
        assert_eq!(s.stage(), Stage::Active);
        climb(&mut s, b, 22); // 9 s after the input
        assert!(s.drain().is_empty());
        climb(&mut s, b, 23); // 10 s after it
        assert_eq!(s.drain(), vec![PowerEvent::Dim], "a fresh idle episode");
        climb(&mut s, b, 34);
        assert_eq!(s.drain(), vec![PowerEvent::ScreenOff]);
        s.activity(at(b, 35));
        assert_eq!(s.drain(), vec![PowerEvent::ScreenOn, PowerEvent::Undim], "input wakes the screen and undims");
    }

    #[test]
    fn zero_means_never_and_a_dim_after_the_off_time_is_skipped() {
        let (mut s, b) = stages(0, 0, 0);
        climb(&mut s, b, 3000);
        assert!(s.drain().is_empty(), "all never");
        let (mut s, b) = stages(30, 20, 0); // dim later than off: no dim stage
        climb(&mut s, b, 25);
        assert_eq!(s.drain(), vec![PowerEvent::ScreenOff]);
        let (mut s, b) = stages(10, 0, 0); // only a dim
        climb(&mut s, b, 11);
        assert_eq!(s.drain(), vec![PowerEvent::Dim]);
        climb(&mut s, b, 3000);
        assert!(s.drain().is_empty());
    }

    /// A long gap between ticks (a suspend) is an input: the screen is on and nothing is due at once.
    #[test]
    fn a_long_gap_is_a_resume() {
        let (mut s, b) = stages(10, 20, 40);
        s.tick(at(b, 41)); // the first tick came 41 s late: a resume, not idleness
        assert!(s.drain().is_empty());
        assert_eq!(s.stage(), Stage::Active);
        climb(&mut s, b, 61); // 20 s of real idleness after it
        assert_eq!(s.drain(), vec![PowerEvent::Dim, PowerEvent::ScreenOff]);
        // after suspending, the resume wakes the screen
        let (mut s, b) = stages(0, 0, 5);
        climb(&mut s, b, 5);
        assert_eq!(s.drain(), vec![PowerEvent::Suspend]);
        s.tick(at(b, 5 + 3600)); // the machine slept for an hour
        assert_eq!(s.drain(), vec![PowerEvent::ScreenOn, PowerEvent::Undim]);
        assert_eq!(s.stage(), Stage::Active);
    }

    /// An idle inhibitor (an app, or a playing video) keeps the ladder at Active; releasing it starts a fresh episode.
    #[test]
    fn an_inhibitor_holds_the_ladder_down_and_a_dimmed_screen_comes_back_up() {
        let (mut s, b) = stages(10, 20, 40);
        climb(&mut s, b, 11);
        assert_eq!(s.drain(), vec![PowerEvent::Dim]);
        s.set_inhibited(true, at(b, 12));
        assert_eq!(s.drain(), vec![PowerEvent::Undim], "an inhibitor appearing undims");
        climb(&mut s, b, 300);
        assert!(s.drain().is_empty(), "inhibited: nothing climbs");
        assert!(s.until_next(at(b, 300)).is_none());
        s.set_inhibited(false, at(b, 301));
        climb(&mut s, b, 305);
        assert!(s.drain().is_empty(), "the idle time starts when the inhibitor goes");
        climb(&mut s, b, 311);
        assert_eq!(s.drain(), vec![PowerEvent::Dim]);
    }

    /// Settings changes the timeouts while the machine is idle: the new ones apply to the episode in progress.
    #[test]
    fn new_timeouts_apply_live() {
        let (mut s, b) = stages(0, 0, 0);
        climb(&mut s, b, 15);
        assert!(s.drain().is_empty());
        s.set_timeouts(PowerTimeouts { dim_secs: 10, off_secs: 0, suspend_secs: 0 });
        climb(&mut s, b, 16);
        assert_eq!(s.drain(), vec![PowerEvent::Dim], "15 s idle is already past a 10 s dim");
        assert_eq!(s.until_next(at(b, 16)), None, "no further stage configured");
        let (s2, b2) = stages(10, 20, 0);
        assert_eq!(s2.until_next(at(b2, 4)), Some(Duration::from_secs(6)));
    }

    #[test]
    fn the_fade_follows_the_motion_registry_and_cancel_is_continuous() {
        let b = t0();
        let mut f = DimFade::new(b);
        assert_eq!(f.level(b), 1.0);
        f.set_dimmed(true, b, false);
        let reg = sankasi_motion::registry();
        let total = Duration::from_secs_f64(reg.token_ms("signature") * 3.0 / 1000.0);
        assert!(f.moving(b + total / 2));
        let mid = f.level(b + total / 2);
        assert!(mid < 1.0 && mid > DIM_LEVEL, "halfway is between: {mid}");
        assert!((f.level(b + total) - DIM_LEVEL).abs() < 1e-5, "ends at the dim level");
        assert!(!f.moving(b + total + Duration::from_millis(1)));
        // input half way: back up from where it was, no jump, faster than the fade down
        let t_cancel = b + total / 2;
        let before = f.level(t_cancel);
        f.set_dimmed(false, t_cancel, false);
        assert!((f.level(t_cancel) - before).abs() < 1e-5, "no jump when cancelled");
        let up = Duration::from_secs_f64(reg.token_ms("fast") / 1000.0);
        assert!(up < total);
        assert!((f.level(t_cancel + up) - 1.0).abs() < 1e-5, "back to full within the fast token");
        // Reduce motion: instant both ways
        let mut r = DimFade::new(b);
        r.set_dimmed(true, b, true);
        assert!((r.level(b) - DIM_LEVEL).abs() < 1e-6 && !r.moving(b));
        r.set_dimmed(false, b, true);
        assert_eq!(r.level(b), 1.0);
    }

    #[test]
    fn lid_words_and_the_closing_edge() {
        assert_eq!(lid_action("suspend"), LidAction::Suspend);
        assert_eq!(lid_action("hibernate"), LidAction::Hibernate, "the Settings dropdown's Hibernate is honoured");
        assert_eq!(lid_action("poweroff"), LidAction::PowerOff);
        assert_eq!(lid_action("lock"), LidAction::Lock);
        assert_eq!(lid_action("ignore"), LidAction::Nothing);
        assert_eq!(lid_action("???"), LidAction::Suspend);
        assert_eq!(parse_lid_state("state:      closed\n"), Some(true));
        assert_eq!(parse_lid_state("state:      open\n"), Some(false));
        assert_eq!(parse_lid_state(""), None);
        let mut w = LidWatcher::default();
        assert!(!w.update(false));
        assert!(!w.update(false));
        assert!(w.update(true), "the closing edge");
        assert!(!w.update(true), "still closed: no second edge");
        assert!(!w.update(false));
        assert!(w.update(true));
        // a machine that starts with the lid closed does not suspend at start
        let mut w2 = LidWatcher::default();
        assert!(!w2.update(true));
    }

    #[test]
    fn battery_warns_at_twenty_once_then_every_five_minutes_from_ten_until_charge_or_suspend() {
        // BL3248: 20 % once per discharge cycle; 10 % and below repeats every 5 minutes; the charger or a suspend ends it
        let t0 = Instant::now();
        let min = |m: u64| t0 + Duration::from_secs(60 * m);
        let mut w = BatteryWarner::default();
        assert_eq!(w.update(40, false, true, min(0)), None);
        assert_eq!(w.update(21, false, true, min(1)), None);
        assert_eq!(w.update(20, false, true, min(2)), Some(BatteryWarning::Low(20)));
        assert_eq!(w.update(19, false, true, min(3)), None, "once per discharge cycle");
        assert_eq!(w.update(12, false, true, min(10)), None, "no repeat above 10 percent, however long");
        assert_eq!(w.update(10, false, true, min(11)), Some(BatteryWarning::Reminder(10)), "the first at 10");
        assert_eq!(w.update(9, false, true, min(14)), None, "not before five minutes");
        assert_eq!(w.update(9, false, true, min(16)), Some(BatteryWarning::Reminder(9)), "five minutes on");
        assert_eq!(w.update(8, false, true, min(20)), None);
        assert_eq!(w.update(8, false, true, min(21)), Some(BatteryWarning::Reminder(8)), "and again");
        assert_eq!(w.update(5, false, true, min(22)), Some(BatteryWarning::Critical(5)), "critical once");
        assert_eq!(w.update(4, false, true, min(23)), None);
        assert_eq!(w.update(4, false, true, min(27)), Some(BatteryWarning::Reminder(4)), "the reminders go on at critical");
        // suspend: the reminders of this cycle stop
        w.suspended();
        assert_eq!(w.update(4, false, true, min(60)), None, "no reminder after a suspend");
        // the charger: recovered, re-armed
        assert_eq!(w.update(4, true, true, min(61)), Some(BatteryWarning::Recovered));
        assert_eq!(w.update(19, false, true, min(70)), Some(BatteryWarning::Low(19)), "a new discharge cycle warns again");
        // a battery that drops straight under 10 gets the low warning (not a reminder first), then the reminders
        let mut w = BatteryWarner::default();
        assert_eq!(w.update(9, false, true, min(0)), Some(BatteryWarning::Low(9)));
        assert_eq!(w.update(9, false, true, min(5)), Some(BatteryWarning::Reminder(9)));
        // straight to critical warns critical and not low as well
        let mut w = BatteryWarner::default();
        assert_eq!(w.update(4, false, true, min(0)), Some(BatteryWarning::Critical(4)));
        assert_eq!(w.update(3, false, true, min(1)), None);
        // hovering around 20 does not warn over and over: re-armed at 25 only
        let mut w = BatteryWarner::default();
        assert_eq!(w.update(20, false, true, min(0)), Some(BatteryWarning::Low(20)));
        assert_eq!(w.update(21, false, true, min(1)), None);
        assert_eq!(w.update(20, false, true, min(2)), None);
        // no battery: nothing, ever
        assert_eq!(BatteryWarner::default().update(1, false, false, min(0)), None);
    }

    #[derive(Default)]
    struct BatRec(Vec<String>);
    impl BatterySink for BatRec {
        fn notify(&mut self, summary: &str, body: &str, critical: bool) {
            self.0.push(format!("{summary}|{body}|{critical}"));
        }
        fn current_profile(&mut self) -> Option<String> {
            Some("balanced".into())
        }
        fn set_profile(&mut self, name: &str) {
            self.0.push(format!("profile:{name}"));
        }
        fn brightness_cap(&mut self, cap: Option<f32>) {
            self.0.push(format!("cap:{cap:?}"));
        }
    }

    fn reading(percent: u8, charging: bool) -> BatteryReading {
        BatteryReading { percent, charging, time_to_empty: None }
    }

    #[test]
    fn the_policy_banners_at_19_percent_and_keeps_repeating_at_9() {
        // BL3248: "drain battery to 19 percent, assert the banner appears; at 9 percent, assert repeated warnings"
        let t0 = Instant::now();
        let mut p = BatteryPolicy::default();
        let mut sink = BatRec::default();
        p.step_at(reading(40, false), true, &mut sink, t0);
        assert!(sink.0.is_empty());
        p.step_at(reading(19, false), true, &mut sink, t0 + Duration::from_secs(60));
        assert_eq!(sink.0, ["Battery low|19% left. Plug in the charger.|false", "profile:power-saver"], "the 19 percent banner and the power saver");
        sink.0.clear();
        p.step_at(reading(9, false), true, &mut sink, t0 + Duration::from_secs(600));
        p.step_at(reading(9, false), true, &mut sink, t0 + Duration::from_secs(660));
        p.step_at(reading(9, false), true, &mut sink, t0 + Duration::from_secs(900));
        p.step_at(reading(8, false), true, &mut sink, t0 + Duration::from_secs(1200));
        let banners = sink.0.iter().filter(|l| l.starts_with("Battery low|")).count();
        assert_eq!(banners, 3, "at 9 percent: the first at once, then every 5 minutes: {:?}", sink.0);
        sink.0.clear();
        p.suspended();
        p.step_at(reading(8, false), true, &mut sink, t0 + Duration::from_secs(3000));
        assert!(sink.0.is_empty(), "a suspend ends the reminders");
        p.step_at(reading(8, true), true, &mut sink, t0 + Duration::from_secs(3060));
        assert_eq!(sink.0, ["profile:balanced", "cap:None"], "the charger restores the profile");
        // the Settings opt-out silences every warning
        let mut q = BatteryPolicy::default();
        let mut sink = BatRec::default();
        q.step_at(reading(9, false), false, &mut sink, t0);
        assert!(sink.0.is_empty());
    }

    #[test]
    fn upower_properties_become_a_reading() {
        assert_eq!(parse_busctl_number("d 19\n"), Some(19.0));
        assert_eq!(parse_busctl_number("u 2\n"), Some(2.0));
        assert_eq!(parse_busctl_number("x 1800"), Some(1800.0));
        assert_eq!(parse_busctl_bool("b true\n"), Some(true));
        assert_eq!(parse_busctl_bool("b false"), Some(false));
        assert_eq!(parse_busctl_number("garbage"), None);
        let r = upower_reading(18.6, 2, 1800, true).unwrap();
        assert_eq!((r.percent, r.charging, r.time_to_empty), (19, false, Some(Duration::from_secs(1800))));
        let r = upower_reading(50.0, 1, 3000, true).unwrap();
        assert!(r.charging && r.time_to_empty.is_none(), "no time left while charging");
        assert!(upower_reading(80.0, 4, 0, true).unwrap().charging, "fully charged is on the charger");
        assert!(upower_reading(10.0, 2, 0, true).unwrap().time_to_empty.is_none(), "0 is unknown");
        assert!(upower_reading(0.0, 2, 0, false).is_none(), "no battery present");
    }

    /// The real busctl against a mock UPower (python-dbusmock's `upower` template) on a private system bus, as the compositor reads the real
    /// daemon: drained to 19 percent discharging and then to 9, the reading follows; charging is read as charging. Skips where dbus-daemon,
    /// busctl or the dbusmock venv is missing.
    #[test]
    fn a_mock_upower_on_a_private_bus_is_read_through_busctl() {
        use std::io::{BufRead, BufReader, Write};
        use std::process::{Command, Stdio};
        let python = std::path::PathBuf::from("/data/sk-dbusmock-venv/bin/python");
        let have = |c: &str| Command::new(c).arg("--version").output().map(|o| o.status.success()).unwrap_or(false);
        if !python.exists() || !have("dbus-daemon") || !have("busctl") {
            eprintln!("BL3248: no dbusmock venv, dbus-daemon or busctl here: the live UPower read is not run");
            return;
        }
        let dir = std::env::temp_dir().join(format!("bl3248-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("bus");
        let addr = format!("unix:path={}", sock.display());
        struct Group(std::process::Child);
        impl Drop for Group {
            fn drop(&mut self) {
                unsafe { libc::kill(-(self.0.id() as i32), libc::SIGKILL) };
                let _ = self.0.wait();
            }
        }
        use std::os::unix::process::CommandExt;
        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address", &format!("--address={addr}")])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        let first = {
            let out = daemon.stdout.take().unwrap();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut l = String::new();
                let _ = BufReader::new(out).read_line(&mut l);
                let _ = tx.send(l);
            });
            rx.recv_timeout(Duration::from_secs(10)).unwrap_or_default()
        };
        let _daemon = Group(daemon);
        assert!(!first.is_empty(), "dbus-daemon printed no address");
        // the mock: the upower template on the bus, a discharging battery on the display device, then commands read from stdin
        let script = r#"
import dbus, os, subprocess, sys, time
srv = subprocess.Popen([sys.executable, '-m', 'dbusmock', '--system', '-t', 'upower'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
bus = dbus.bus.BusConnection(os.environ['DBUS_SYSTEM_BUS_ADDRESS'])
obj = None
for _ in range(150):
    try:
        obj = bus.get_object('org.freedesktop.UPower', '/org/freedesktop/UPower')
        obj.GetDisplayDevice(dbus_interface='org.freedesktop.UPower')
        break
    except dbus.DBusException:
        time.sleep(0.1)
mock = dbus.Interface(obj, 'org.freedesktop.DBus.Mock')
def setup(pct, state, tte):
    mock.SetupDisplayDevice(2, state, float(pct), 40.0, 50.0, 10.0, tte, 0, True, 'battery', 1)
print('ready', flush=True)
for line in sys.stdin:
    pct, state, tte = line.split()
    setup(int(pct), int(state), int(tte))
    print('set', flush=True)
"#;
        let mut mock = Command::new(&python)
            .args(["-c", script])
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("DBUS_SYSTEM_BUS_ADDRESS", &addr)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        let mut stdin = mock.stdin.take().unwrap();
        let out = mock.stdout.take().unwrap();
        let _mock = Group(mock);
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        std::thread::spawn(move || {
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                let _ = tx.send(l);
            }
        });
        if rx.recv_timeout(Duration::from_secs(30)).ok().as_deref() != Some("ready") {
            eprintln!("BL3248: the dbusmock upower template did not start here: the live UPower read is not run");
            return;
        }
        let mut set = |pct: u32, state: u32, tte: u32| {
            writeln!(stdin, "{pct} {state} {tte}").unwrap();
            stdin.flush().unwrap();
            assert_eq!(rx.recv_timeout(Duration::from_secs(10)).ok().as_deref(), Some("set"));
        };
        let read = || read_upower_reading_on(Some(&addr));
        set(19, 2, 1800);
        assert_eq!(read(), Some(BatteryReading { percent: 19, charging: false, time_to_empty: Some(Duration::from_secs(1800)) }), "19 percent discharging");
        // the policy on those readings: the banner appears at 19, repeats at 9
        let t0 = Instant::now();
        let mut p = BatteryPolicy::default();
        let mut sink = BatRec::default();
        p.step_at(read().unwrap(), true, &mut sink, t0);
        assert!(sink.0.iter().any(|l| l.starts_with("Battery low|19% left")), "{:?}", sink.0);
        set(9, 2, 600);
        let r = read().unwrap();
        assert_eq!(r.percent, 9);
        sink.0.clear();
        p.step_at(r, true, &mut sink, t0 + Duration::from_secs(60));
        p.step_at(r, true, &mut sink, t0 + Duration::from_secs(400));
        assert_eq!(sink.0.iter().filter(|l| l.starts_with("Battery low|")).count(), 2, "repeated at 9 percent: {:?}", sink.0);
        set(30, 1, 0);
        assert!(read().unwrap().charging, "charging is read as charging");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn players_are_found_from_busctl_output() {
        let list = "NAME                                  PID PROCESS\n:1.55 123 vlc\norg.mpris.MediaPlayer2.vlc 123 vlc\norg.freedesktop.Notifications 9 daemon\norg.mpris.MediaPlayer2.firefox.instance1 77 firefox\n";
        assert_eq!(parse_mpris_names(list), vec!["org.mpris.MediaPlayer2.vlc", "org.mpris.MediaPlayer2.firefox.instance1"]);
        assert!(parse_playback_status("s \"Playing\"\n"));
        assert!(!parse_playback_status("s \"Paused\"\n"));
        assert!(!parse_playback_status(""));
    }

    #[derive(Default)]
    struct Rec(Vec<String>);
    impl PowerSink for Rec {
        fn screen(&mut self, on: bool) -> usize {
            self.0.push(format!("screen:{on}"));
            1
        }
        fn dim(&mut self, d: bool) {
            self.0.push(format!("dim:{d}"));
        }
        fn lock(&mut self) {
            self.0.push("lock".into());
        }
        fn suspend(&mut self) {
            self.0.push("suspend".into());
        }
        fn power_off(&mut self) {
            self.0.push("poweroff".into());
        }
    }

    #[test]
    fn ladder_events_reach_the_sink_in_order() {
        let (mut s, b) = stages(10, 20, 30);
        let mut rec = Rec::default();
        climb(&mut s, b, 31);
        for ev in s.drain() {
            apply_event(ev, true, &mut rec);
        }
        assert_eq!(rec.0, ["dim:true", "screen:false", "lock", "suspend"]);
        let mut rec = Rec::default();
        apply_event(PowerEvent::ScreenOn, true, &mut rec);
        apply_event(PowerEvent::Undim, true, &mut rec);
        assert_eq!(rec.0, ["screen:true", "dim:false"]);
    }

    /// BL3027's dropdown offers Hibernate: it hibernates (after the same lock) and, on battery, after the same 3 s debounce as a suspend; on mains
    /// it only locks, like a suspend.
    #[test]
    fn the_hibernate_lid_action_hibernates_after_the_debounce_and_only_locks_on_mains() {
        #[derive(Default)]
        struct H(Vec<&'static str>);
        impl PowerSink for H {
            fn screen(&mut self, _: bool) -> usize { 1 }
            fn dim(&mut self, _: bool) {}
            fn lock(&mut self) { self.0.push("lock"); }
            fn suspend(&mut self) { self.0.push("suspend"); }
            fn hibernate(&mut self) { self.0.push("hibernate"); }
            fn power_off(&mut self) { self.0.push("poweroff"); }
        }
        let mut h = H::default();
        apply_lid(lid_action("hibernate"), true, &mut h);
        assert_eq!(h.0, ["lock", "hibernate"]);
        let t0 = Instant::now();
        let mut w = LidSuspend::default();
        assert_eq!(w.closed(LidAction::Hibernate, false, t0), LidAction::Nothing, "on battery it waits out the debounce");
        assert_eq!(w.tick_action(t0 + Duration::from_secs(1)), None);
        assert_eq!(w.tick_action(t0 + LID_DEBOUNCE), Some(LidAction::Hibernate));
        assert_eq!(w.tick_action(t0 + LID_DEBOUNCE), None, "once");
        assert_eq!(w.closed(LidAction::Hibernate, true, t0), LidAction::Lock, "on mains the lid only locks");
        // a plain suspend still suspends, and a lid opened inside the debounce does nothing
        w.closed(LidAction::Suspend, false, t0);
        assert_eq!(w.tick_action(t0 + LID_DEBOUNCE), Some(LidAction::Suspend));
        w.closed(LidAction::Hibernate, false, t0);
        w.opened();
        assert_eq!(w.tick_action(t0 + LID_DEBOUNCE), None);
        // a sink that cannot hibernate suspends
        struct S(Vec<&'static str>);
        impl PowerSink for S {
            fn screen(&mut self, _: bool) -> usize { 1 }
            fn dim(&mut self, _: bool) {}
            fn lock(&mut self) {}
            fn suspend(&mut self) { self.0.push("suspend"); }
            fn power_off(&mut self) {}
        }
        let mut s = S(vec![]);
        apply_lid(LidAction::Hibernate, false, &mut s);
        assert_eq!(s.0, ["suspend"]);
    }

    #[test]
    fn lid_actions_reach_the_sink() {
        let mut r = Rec::default();
        apply_lid(lid_action("suspend"), true, &mut r);
        apply_lid(lid_action("suspend"), false, &mut r);
        apply_lid(lid_action("poweroff"), true, &mut r);
        apply_lid(lid_action("lock"), true, &mut r);
        apply_lid(lid_action("ignore"), true, &mut r);
        assert_eq!(r.0, ["lock", "suspend", "suspend", "poweroff", "lock", "screen:false"]);
    }

    #[test]
    fn lid_switch_event_maps_only_the_lid() {
        assert_eq!(lid_from_switch(true, true), Some(true));
        assert_eq!(lid_from_switch(true, false), Some(false));
        assert_eq!(lid_from_switch(false, true), None);
        let mut w = LidWatcher::default();
        assert!(!w.update(false));
        assert!(w.update(true));
        assert!(!w.update(true), "the /proc poll repeating the same state is not a second close");
    }

    #[test]
    fn continuous_fullscreen_commits_count_as_video() {
        let b = t0();
        let mut c = CommitRate::default();
        assert!(!c.sample(b, &[(1, true, 0)]));
        // 30 fps for a second
        assert!(c.sample(at(b, 1), &[(1, true, 30)]));
        assert!(c.playing());
        // stops committing: no longer playing
        assert!(!c.sample(at(b, 2), &[(1, true, 31)]));
    }

    #[test]
    fn slow_or_windowed_commits_are_not_video() {
        let b = t0();
        let mut c = CommitRate::default();
        c.sample(b, &[(1, true, 0), (2, false, 0)]);
        // a caret blink in a fullscreen window (2/s) and a windowed player at 60 fps
        assert!(!c.sample(at(b, 1), &[(1, true, 2), (2, false, 60)]));
        // a new fullscreen window has no baseline yet
        assert!(!c.sample(at(b, 2), &[(3, true, 500)]));
        assert!(c.sample(at(b, 3), &[(3, true, 560)]));
    }

    #[test]
    fn video_inhibits_the_ladder() {
        let (mut s, b) = stages(10, 20, 0);
        s.set_inhibited(true, at(b, 0));
        climb(&mut s, b, 60);
        assert!(s.drain().is_empty());
        assert_eq!(s.stage(), Stage::Active);
    }
}
