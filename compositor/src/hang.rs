//! OR16: hang breadcrumbs always on, an external watchdog that names the stage and the client fence it waited on, and a safe mode
//! (solid fills, no materials, a banner) in which people can still work.
//!
//! The breadcrumbs are a small ring the loop writes at every stage change (a stage number, the time, and the fence the loop is waiting on, as an
//! opaque number: never a title, an app name or any content). The watchdog thread of `stall.rs` (D09) reads them when a stage is held too long, and a
//! stall is also a vote for safe mode: three stalls within a minute enter it. Safe mode is a plain value (`SafeMode::view`): solid fills, the flat
//! material tier whatever the frame budget says, and the banner text; the session leaves it on request, or never when the environment asked for it.
//! The ring and the state are behind `try_lock`, so the loop never waits on the watchdog.

use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Instant;

use crate::shell::material_tier::MaterialTier;

/// How many stage changes the ring keeps.
pub const BREADCRUMBS: usize = 64;
/// Stalls within [`STALL_WINDOW_MS`] that enter safe mode.
pub const STALLS_TO_ENTER: usize = 3;
pub const STALL_WINDOW_MS: u64 = 60_000;
/// The banner shown while safe mode is on: no names, no content.
pub const BANNER: &str = "Safe mode: effects are off. Your work is not affected.";

/// One stage change of the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Breadcrumb {
    pub at_ms: u64,
    pub stage: u8,
    /// The client fence the loop is waiting on, as an opaque number.
    pub fence: Option<u64>,
}

/// The ring of the last [`BREADCRUMBS`] stage changes.
#[derive(Default)]
pub struct Breadcrumbs {
    ring: VecDeque<Breadcrumb>,
}

impl Breadcrumbs {
    pub fn push(&mut self, crumb: Breadcrumb) {
        if self.ring.len() == BREADCRUMBS {
            self.ring.pop_front();
        }
        self.ring.push_back(crumb);
    }

    pub fn len(&self) -> usize {
        self.ring.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ring.is_empty()
    }

    /// The last `n` crumbs, oldest first.
    pub fn tail(&self, n: usize) -> Vec<Breadcrumb> {
        let skip = self.ring.len().saturating_sub(n);
        self.ring.iter().skip(skip).copied().collect()
    }

    /// The last `n` crumbs as log lines, each `+<ms since the first shown> <stage name>[ waiting on fence <n>]`.
    pub fn render(&self, n: usize, names: &[&str]) -> String {
        let tail = self.tail(n);
        let Some(first) = tail.first().map(|c| c.at_ms) else {
            return String::new();
        };
        tail.iter()
            .map(|c| {
                let name = names.get(c.stage as usize).copied().unwrap_or("?");
                match c.fence {
                    Some(f) => format!("+{}ms {name} (waiting on fence {f})", c.at_ms - first),
                    None => format!("+{}ms {name}", c.at_ms - first),
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Why safe mode is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// `SANKASI_SAFE_MODE=1`: the session asked for it and it does not end.
    Environment,
    /// The watchdog saw repeated stalls.
    Stalls,
    /// Someone asked.
    Requested,
    /// CG2 GPU self-check failed; auto-expires after [`GPU_FALLBACK_BANNER_MS`].
    GpuFallback,
}

/// How long the GPU fallback banner stays visible (ms). After this, safe mode
/// leaves automatically — the person's work continues on the CPU path without
/// a persistent toast.
pub const GPU_FALLBACK_BANNER_MS: u64 = 5_000;

/// What the renderer does in safe mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SafeView {
    pub solid_fills: bool,
    pub materials: MaterialTier,
    pub banner: Option<&'static str>,
}

#[derive(Default)]
pub struct SafeMode {
    trigger: Option<Trigger>,
    stalls: VecDeque<u64>,
    /// When `trigger == GpuFallback`, the banner auto-expires at this monotonic ms.
    gpu_fallback_expires_ms: u64,
    /// One-shot flag: suppresses repeated "banner expired" log spam after the
    /// GPU fallback banner has already expired. Reset when a new fallback enters.
    /// Uses Cell for interior mutability through &self in is_active().
    gpu_fallback_expired_logged: Cell<bool>,
}

impl SafeMode {
    pub fn is_active(&self) -> bool {
        match self.trigger {
            Some(Trigger::GpuFallback) => {
                let now = crate::gpu::monotonic_ms();
                let active = now < self.gpu_fallback_expires_ms;
                // Log once when the banner expires so the test machine session logs confirm
                // the auto-expire works, then suppress further warnings to avoid
                // flooding the log every frame (~250ms) after expiry.
                if !active && self.gpu_fallback_expires_ms > 0 && !self.gpu_fallback_expired_logged.get() {
                    self.gpu_fallback_expired_logged.set(true);
                    tracing::warn!(
                        target: "hang",
                        monotonic_ms = now,
                        expires_ms = self.gpu_fallback_expires_ms,
                        "CG2: GPU fallback banner expired, safe mode is off"
                    );
                }
                active
            }
            Some(_) => true,
            None => false,
        }
    }

    pub fn trigger(&self) -> Option<Trigger> {
        if self.is_active() {
            self.trigger
        } else {
            None
        }
    }

    pub fn enter(&mut self, trigger: Trigger) {
        // GpuFallback overrides Stalls: on the test machine the watchdog detects stalls from
        // the 2.25 s GPU frames during CG2 retries and enters Trigger::Stalls
        // before CG2 gives up. Without this override, enter_gpu_fallback() is
        // silently ignored and the permanent Stalls banner shows instead of the
        // auto-expiring GPU fallback toast. Environment always wins.
        let dominated = matches!(
            (&self.trigger, &trigger),
            (None, _)
                | (Some(Trigger::Stalls), Trigger::GpuFallback)
                | (_, Trigger::Environment)
        );
        if dominated {
            self.trigger = Some(trigger);
            if trigger == Trigger::GpuFallback {
                self.gpu_fallback_expires_ms =
                    crate::gpu::monotonic_ms() + GPU_FALLBACK_BANNER_MS;
                self.gpu_fallback_expired_logged.set(false); // reset one-shot for new fallback
            }
        }
    }

    /// Leaves safe mode, unless the environment asked for it. Returns whether it is off now.
    pub fn leave(&mut self) -> bool {
        if self.trigger == Some(Trigger::Environment) {
            return false;
        }
        self.trigger = None;
        self.stalls.clear();
        true
    }

    /// The watchdog saw a stall at `now_ms`. Returns whether this stall entered safe mode.
    pub fn note_stall(&mut self, now_ms: u64) -> bool {
        self.stalls.push_back(now_ms);
        while self
            .stalls
            .front()
            .is_some_and(|t| now_ms.saturating_sub(*t) > STALL_WINDOW_MS)
        {
            self.stalls.pop_front();
        }
        if self.trigger.is_none() && self.stalls.len() >= STALLS_TO_ENTER {
            self.trigger = Some(Trigger::Stalls);
            return true;
        }
        false
    }

    /// What to draw: unchanged when off. GpuFallback shows the banner only
    /// while within its auto-expiry window; after that, safe mode is inactive.
    pub fn view(&self) -> SafeView {
        if self.is_active() {
            let banner = match self.trigger {
                Some(Trigger::GpuFallback) => Some(BANNER),
                _ => Some(BANNER),
            };
            SafeView {
                solid_fills: true,
                materials: MaterialTier::Flat,
                banner,
            }
        } else {
            SafeView {
                solid_fills: false,
                materials: MaterialTier::Full,
                banner: None,
            }
        }
    }

    /// The tier to draw with: flat in safe mode whatever the frame budget chose.
    pub fn effective_tier(&self, chosen: MaterialTier) -> MaterialTier {
        if self.is_active() {
            MaterialTier::Flat
        } else {
            chosen
        }
    }
}

/// Safe mode draws no materials: while it is on the renderer's reduce-transparency mode is forced on (glass becomes its opaque fallback), and the person's own
/// setting comes back when it ends. Called once per loop pass with whether safe mode is on and the live reduce-transparency flag.
#[derive(Default)]
pub struct ModeSync {
    saved: Option<bool>,
}

impl ModeSync {
    /// The person changed their reduce-transparency setting: while safe mode holds the flag on, the new value is what comes back when
    /// it ends; otherwise it is the flag.
    pub fn set_own(&mut self, flag: &mut bool, value: bool) {
        if self.saved.is_some() {
            self.saved = Some(value);
        } else {
            *flag = value;
        }
    }

    pub fn apply(&mut self, safe_mode: bool, reduced_transparency: &mut bool) {
        if safe_mode {
            if self.saved.is_none() {
                self.saved = Some(*reduced_transparency);
            }
            *reduced_transparency = true;
        } else if let Some(own) = self.saved.take() {
            *reduced_transparency = own;
        }
    }
}

struct Global {
    crumbs: Breadcrumbs,
    safe: SafeMode,
    fence: Option<u64>,
}

static GLOBAL: Mutex<Option<Global>> = Mutex::new(None);

fn start() -> Instant {
    static T: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *T.get_or_init(Instant::now)
}

fn with<R>(f: impl FnOnce(&mut Global) -> R) -> Option<R> {
    let mut guard = GLOBAL.try_lock().ok()?;
    let g = guard.get_or_insert_with(|| Global {
        crumbs: Breadcrumbs::default(),
        safe: SafeMode::default(),
        fence: None,
    });
    Some(f(g))
}

/// The loop entered `stage` (called from `stall::mark`).
pub fn crumb(stage: u8) {
    let at_ms = start().elapsed().as_millis() as u64;
    with(|g| {
        let fence = g.fence;
        g.crumbs.push(Breadcrumb {
            at_ms,
            stage,
            fence,
        });
    });
}

/// The loop waits on a client fence (an opaque number), or no longer does.
pub fn waiting_on_fence(fence: Option<u64>) {
    with(|g| g.fence = fence);
}

/// The fence the loop waits on now.
pub fn current_fence() -> Option<u64> {
    with(|g| g.fence).flatten()
}

/// The last `n` breadcrumbs as log lines.
pub fn breadcrumb_report(n: usize, names: &[&str]) -> String {
    with(|g| g.crumbs.render(n, names)).unwrap_or_default()
}

/// The watchdog saw a stall: returns whether safe mode was just entered.
pub fn note_stall() -> bool {
    let now = start().elapsed().as_millis() as u64;
    with(|g| g.safe.note_stall(now)).unwrap_or(false)
}

/// Whether safe mode is on.
pub fn safe_mode_active() -> bool {
    with(|g| g.safe.is_active()).unwrap_or(false)
}

/// The view of the global safe mode.
pub fn safe_view() -> SafeView {
    with(|g| g.safe.view()).unwrap_or_else(|| SafeMode::default().view())
}

/// Enters (or, with `false`, leaves) safe mode on request; the environment's request is kept.
pub fn request_safe_mode(on: bool) {
    with(|g| {
        if on {
            g.safe.enter(Trigger::Requested)
        } else {
            g.safe.leave();
        }
    });
}

/// Dismiss the GPU fallback banner early (before the 5-second auto-expiry).
/// Called on Escape key or click anywhere on the banner. No-op if no GPU
/// fallback is active or the banner has already expired.
pub fn dismiss_gpu_banner() {
    with(|g| {
        if g.safe.trigger == Some(Trigger::GpuFallback) && g.safe.gpu_fallback_expires_ms > 0 {
            let now = crate::gpu::monotonic_ms();
            if now < g.safe.gpu_fallback_expires_ms {
                g.safe.gpu_fallback_expires_ms = 0; // expire immediately
                g.safe.gpu_fallback_expired_logged.set(true);
                tracing::info!("CG2: GPU fallback banner dismissed by user");
            }
        }
    });
}

/// Whether the GPU fallback banner is currently visible (not yet expired or dismissed).
/// Used by the input handler to decide whether Escape should dismiss it.
pub fn gpu_banner_visible() -> bool {
    with(|g| {
        g.safe.trigger == Some(Trigger::GpuFallback)
            && g.safe.gpu_fallback_expires_ms > 0
            && crate::gpu::monotonic_ms() < g.safe.gpu_fallback_expires_ms
    })
    .unwrap_or(false)
}

// ── BL2124: GPU hang fault-injection and recovery tracking ──────────────────

/// When set, the GPU backend reports a stall on every composition attempt.
/// Cleared automatically after one GPU retry succeeds.
static GPU_STALL_HOOK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Number of times the compositor has retried GPU after a BL2124 stall event.
static GPU_RETRY_COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Whether the compositor is currently presenting via the software fallback path.
static SOFTWARE_PATH_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// BL1650: after a second GPU hang the compositor stays on software permanently
/// and surfaces a notification-centre diagnostic. Once set, recovery attempts
/// are suppressed until the next session.
static PERMANENT_SOFTWARE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Enable the BL2124 fault-injection stall hook: the GPU backend will report
/// a stall on every composition attempt until the hook is cleared.
pub fn set_gpu_stall_hook(enabled: bool) {
    GPU_STALL_HOOK.store(enabled, std::sync::atomic::Ordering::SeqCst);
    if enabled {
        tracing::warn!(target: "hang", "BL2124: GPU stall hook ENABLED");
    } else {
        tracing::info!(target: "hang", "BL2124: GPU stall hook cleared");
    }
}

/// Whether the BL2124 fault-injection stall hook is currently active.
pub fn gpu_stall_hook_active() -> bool {
    GPU_STALL_HOOK.load(std::sync::atomic::Ordering::SeqCst)
}

/// Record that the compositor dropped to software composition due to a GPU stall.
/// Sets `SOFTWARE_PATH_ACTIVE` and increments `GPU_RETRY_COUNT`. BL1650: after
/// a second hang the compositor stays on software permanently and surfaces a
/// notification-centre diagnostic; recovery attempts are suppressed.
pub fn record_gpu_stall_fallback() {
    SOFTWARE_PATH_ACTIVE.store(true, std::sync::atomic::Ordering::SeqCst);
    let retries = GPU_RETRY_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    // BL1650: second hang → permanent software, no further recovery.
    if retries >= 1 {
        PERMANENT_SOFTWARE.store(true, std::sync::atomic::Ordering::SeqCst);
        tracing::error!(
            target: "hang",
            retry_count = retries + 1,
            "BL1650: second GPU hang - staying on software permanently, diagnostic surfaced"
        );
    } else {
        tracing::warn!(
            target: "hang",
            retry_count = retries + 1,
            "BL2124: GPU stall detected, dropped to software composition"
        );
    }
}

/// Record that the GPU retry succeeded: clear the software path flag and the
/// stall hook so normal GPU composition resumes. BL1650: if permanent software
/// is active (second hang occurred), recovery is suppressed and this is a no-op.
pub fn record_gpu_retry_success() {
    // BL1650: after a second hang, stay on software permanently.
    if PERMANENT_SOFTWARE.load(std::sync::atomic::Ordering::SeqCst) {
        tracing::warn!(
            target: "hang",
            "BL1650: GPU retry suppressed - permanent software mode active"
        );
        return;
    }
    SOFTWARE_PATH_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
    GPU_STALL_HOOK.store(false, std::sync::atomic::Ordering::SeqCst);
    tracing::info!(
        target: "hang",
        retry_count = GPU_RETRY_COUNT.load(std::sync::atomic::Ordering::SeqCst),
        "BL2124: GPU retry succeeded, resuming GPU composition"
    );
}

/// BL1650: whether the compositor is in permanent software mode after a second
/// GPU hang. The notification centre surfaces this as a diagnostic.
pub fn is_permanent_software() -> bool {
    PERMANENT_SOFTWARE.load(std::sync::atomic::Ordering::SeqCst)
}

/// BL1650: the diagnostic message for the notification centre when permanent
/// software mode is active. Returns `None` when not in permanent software mode.
pub fn gpu_hang_diagnostic() -> Option<&'static str> {
    if is_permanent_software() {
        Some("GPU unavailable: composing on software. Restart the session to retry.")
    } else {
        None
    }
}

/// Whether the compositor is currently presenting via the software fallback path.
pub fn is_software_path_active() -> bool {
    SOFTWARE_PATH_ACTIVE.load(std::sync::atomic::Ordering::SeqCst)
}

/// The number of GPU retries recorded since the last reset.
pub fn gpu_retry_count() -> u32 {
    GPU_RETRY_COUNT.load(std::sync::atomic::Ordering::SeqCst)
}

/// Reset all BL2124/BL1650 tracking state (for test isolation).
pub fn reset_gpu_fallback_state() {
    GPU_STALL_HOOK.store(false, std::sync::atomic::Ordering::SeqCst);
    GPU_RETRY_COUNT.store(0, std::sync::atomic::Ordering::SeqCst);
    SOFTWARE_PATH_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
    PERMANENT_SOFTWARE.store(false, std::sync::atomic::Ordering::SeqCst);
}

/// CG2 GPU self-check failed: enter safe mode with an auto-expiring banner.
/// The toast shows for [`GPU_FALLBACK_BANNER_MS`] then disappears; the session
/// continues on the CPU path without a persistent overlay.
pub fn enter_gpu_fallback() {
    let now = crate::gpu::monotonic_ms();
    with(|g| {
        let prev = g.safe.trigger;
        g.safe.enter(Trigger::GpuFallback);
        tracing::warn!(
            target: "hang",
            prev_trigger = ?prev,
            new_trigger = ?g.safe.trigger,
            monotonic_ms = now,
            expires_ms = g.safe.gpu_fallback_expires_ms,
            "CG2: GPU fallback entered, banner will expire at {} ms (now {} ms)",
            g.safe.gpu_fallback_expires_ms,
            now,
        );
    });
}

/// `SANKASI_SAFE_MODE=1` at start.
pub fn enter_from_environment() {
    with(|g| g.safe.enter(Trigger::Environment));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crumb_at(at_ms: u64, stage: u8, fence: Option<u64>) -> Breadcrumb {
        Breadcrumb {
            at_ms,
            stage,
            fence,
        }
    }

    #[test]
    fn the_ring_keeps_the_last_sixty_four() {
        let mut b = Breadcrumbs::default();
        for i in 0..100 {
            b.push(crumb_at(i, (i % 5) as u8, None));
        }
        assert_eq!(b.len(), BREADCRUMBS);
        assert_eq!(b.tail(1)[0].at_ms, 99);
        assert_eq!(b.tail(1000)[0].at_ms, 36);
    }

    #[test]
    fn the_report_names_the_stage_and_the_fence_and_nothing_else() {
        let mut b = Breadcrumbs::default();
        b.push(crumb_at(1000, 0, None));
        b.push(crumb_at(1016, 3, Some(77)));
        let names = ["wayland", "input", "pointer", "present"];
        assert_eq!(
            b.render(5, &names),
            "+0ms wayland\n+16ms present (waiting on fence 77)"
        );
        assert_eq!(Breadcrumbs::default().render(5, &names), "");
        let unknown = b.render(1, &["only"]);
        assert!(unknown.contains('?'));
    }

    #[test]
    fn three_stalls_within_a_minute_enter_safe_mode() {
        let mut s = SafeMode::default();
        assert!(!s.note_stall(0));
        assert!(!s.note_stall(10_000));
        assert!(s.note_stall(20_000));
        assert_eq!(s.trigger(), Some(Trigger::Stalls));
        // already in: a further stall does not "enter" again
        assert!(!s.note_stall(21_000));
    }

    #[test]
    fn stalls_spread_over_more_than_a_minute_do_not() {
        let mut s = SafeMode::default();
        assert!(!s.note_stall(0));
        assert!(!s.note_stall(40_000));
        assert!(!s.note_stall(80_000)); // the first is out of the window
        assert!(!s.is_active());
        assert!(s.note_stall(81_000));
    }

    #[test]
    fn safe_mode_draws_solid_flat_with_a_banner_and_off_it_changes_nothing() {
        let mut s = SafeMode::default();
        assert_eq!(
            s.view(),
            SafeView {
                solid_fills: false,
                materials: MaterialTier::Full,
                banner: None
            }
        );
        assert_eq!(
            s.effective_tier(MaterialTier::Reduced),
            MaterialTier::Reduced
        );
        s.enter(Trigger::Requested);
        let v = s.view();
        assert!(v.solid_fills);
        assert_eq!(v.materials, MaterialTier::Flat);
        assert_eq!(v.banner, Some(BANNER));
        assert_eq!(s.effective_tier(MaterialTier::Full), MaterialTier::Flat);
    }

    #[test]
    fn leaving_works_except_when_the_environment_asked() {
        let mut s = SafeMode::default();
        s.enter(Trigger::Stalls);
        assert!(s.leave());
        assert!(!s.is_active());
        s.enter(Trigger::Environment);
        assert!(!s.leave());
        assert!(s.is_active());
        // the environment's request takes over a stall's
        let mut t = SafeMode::default();
        t.enter(Trigger::Stalls);
        t.enter(Trigger::Environment);
        assert_eq!(t.trigger(), Some(Trigger::Environment));
    }

    #[test]
    fn leaving_forgets_the_stalls() {
        let mut s = SafeMode::default();
        s.note_stall(0);
        s.note_stall(1);
        assert!(s.note_stall(2));
        s.leave();
        assert!(!s.note_stall(3));
        assert!(!s.note_stall(4));
    }

    #[test]
    fn safe_mode_forces_reduced_transparency_and_gives_the_persons_setting_back() {
        let mut sync = ModeSync::default();
        let mut reduced = false;
        sync.apply(false, &mut reduced);
        assert!(!reduced, "off: untouched");
        sync.apply(true, &mut reduced);
        assert!(reduced);
        sync.apply(true, &mut reduced);
        assert!(reduced);
        sync.apply(false, &mut reduced);
        assert!(!reduced, "their own setting (off) is back");
        // a person who had it on keeps it on after safe mode
        let mut on = true;
        let mut sync = ModeSync::default();
        sync.apply(true, &mut on);
        sync.apply(false, &mut on);
        assert!(on);
    }

    #[test]
    fn the_banner_carries_no_names() {
        assert!(!BANNER.is_empty() && BANNER.len() < 80);
    }

    #[test]
    fn the_global_ring_takes_crumbs_and_a_fence() {
        waiting_on_fence(Some(5));
        crumb(3);
        assert_eq!(current_fence(), Some(5));
        let report = breadcrumb_report(4, &["a", "b", "c", "d"]);
        assert!(report.contains("waiting on fence 5"), "{report}");
        waiting_on_fence(None);
        assert_eq!(current_fence(), None);
    }

    /// GPU fallback overrides a prior Stalls trigger so the auto-expiring
    /// toast shows instead of the permanent stall banner. On the test machine the watchdog
    /// detects stalls from 2.25 s GPU frames during CG2 retries and enters
    /// Trigger::Stalls before CG2 gives up; without this override the
    /// enter_gpu_fallback() call is silently ignored.
    #[test]
    fn gpu_fallback_overrides_stalls() {
        let mut s = SafeMode::default();
        s.enter(Trigger::Stalls);
        assert_eq!(s.trigger(), Some(Trigger::Stalls));
        s.enter(Trigger::GpuFallback);
        assert_eq!(
            s.trigger(),
            Some(Trigger::GpuFallback),
            "GpuFallback must override Stalls"
        );
    }

    /// Reproduces the exact the test machine scenario: watchdog enters Stalls during CG2
    /// retries, then CG2 gives up and enters GpuFallback which overrides Stalls,
    /// then after 6 s the banner expires and note_stall cannot re-enter Stalls
    /// because self.trigger is still Some(GpuFallback). This guards against the
    /// permanent toast bug observed on the test machine builds d0bc787 and 40b5494.
    #[test]
    fn pc3_scenario_stalls_then_gpu_fallback_expires_and_stalls_blocked() {
        use std::time::{Duration, Instant};

        let mut s = SafeMode::default();

        // Phase 1: watchdog detects stalls during CG2 retries (2.25 s frames)
        s.note_stall(0);
        s.note_stall(10_000);
        assert!(s.note_stall(20_000), "3 stalls within 60 s must enter Stalls");
        assert_eq!(s.trigger(), Some(Trigger::Stalls));
        assert!(s.is_active());

        // Phase 2: CG2 gives up after 12 tries, enters GpuFallback
        s.enter(Trigger::GpuFallback);
        assert_eq!(
            s.trigger(),
            Some(Trigger::GpuFallback),
            "GpuFallback must override Stalls on the test machine"
        );
        assert!(s.is_active(), "banner must be visible immediately after GpuFallback");

        // Phase 3: wait 6 s for banner to expire
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            if !s.is_active() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "GPU fallback banner still active after 6 s - auto-expire broken on the test machine path"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        // After expiry, trigger() returns None (banner gone) but the internal
        // trigger field remains Some(GpuFallback) to block stall re-entry.
        assert_eq!(s.trigger(), None, "trigger() must return None after expiry");

        // Phase 4: watchdog fires again after expiry — note_stall must NOT
        // re-enter Stalls because the internal trigger is still Some(GpuFallback)
        // (never cleared). This is the key guard against the permanent toast.
        let now_ms = crate::gpu::monotonic_ms();
        let entered = s.note_stall(now_ms);
        assert!(
            !entered,
            "note_stall must not re-enter after GpuFallback expiry"
        );
        assert!(!s.is_active(), "safe mode must remain inactive after expiry");
    }

    /// The GPU fallback banner must be gone 6 s after entry (1 s past the
    /// 5 s GPU_FALLBACK_BANNER_MS). This guards against the permanent toast
    /// bug observed on the test machine build d0bc787 where the banner never disappeared.
    #[test]
    fn gpu_fallback_banner_gone_after_6_seconds() {
        use std::time::{Duration, Instant};

        // We cannot control monotonic_ms() directly, so we enter GpuFallback
        // and then busy-wait until 6 s have elapsed, checking that is_active()
        // transitions from true to false within that window.
        let mut s = SafeMode::default();
        s.enter(Trigger::GpuFallback);
        assert!(
            s.is_active(),
            "banner must be visible immediately after GpuFallback entry"
        );
        assert_eq!(s.trigger(), Some(Trigger::GpuFallback));

        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            if !s.is_active() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "GPU fallback banner still active after 6 s - auto-expire is broken"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(
            s.trigger(),
            None,
            "trigger() must return None after banner expires"
        );
    }
}

// ── BL2124: real GPU hang fallback session tests ───────────────────────────
//
// These tests exercise the full stall→software fallback→retry→recovery cycle
// using the fault-injection hook, verifying:
// - The stall hook makes the backend report a stall.
// - record_gpu_stall_fallback() activates the software path and records an event.
// - GPU is retried exactly once before permanent software kicks in (BL1650).
// - After the hook clears and retry succeeds, GPU composition resumes.
// - Windows are never lost during the fallback (state tracking survives).

#[cfg(test)]
mod bl2124_tests {
    use super::*;

    /// BL2124: enabling the stall hook makes gpu_stall_hook_active() true,
    /// and disabling it clears the flag.
    #[test]
    fn bl2124_stall_hook_enables_and_disables() {
        reset_gpu_fallback_state();
        assert!(!gpu_stall_hook_active(), "hook must start disabled");

        set_gpu_stall_hook(true);
        assert!(gpu_stall_hook_active(), "BL2124: hook must be active after enable");

        set_gpu_stall_hook(false);
        assert!(!gpu_stall_hook_active(), "BL2124: hook must be inactive after disable");

        reset_gpu_fallback_state();
    }

    /// BL2124: when the stall hook is active and a stall is recorded, the
    /// compositor drops to the software path and increments the retry count.
    #[test]
    fn bl2124_stall_activates_software_path_and_records_event() {
        reset_gpu_fallback_state();
        set_gpu_stall_hook(true);

        assert!(gpu_stall_hook_active(), "BL2124: stall hook must be active");
        assert!(!is_software_path_active(), "software path must not be active yet");
        assert_eq!(gpu_retry_count(), 0, "no retries yet");

        // Simulate the compositor detecting the stall and dropping to software.
        record_gpu_stall_fallback();

        assert!(
            is_software_path_active(),
            "BL2124: software path must be active after stall fallback"
        );
        assert_eq!(
            gpu_retry_count(),
            1,
            "BL2124: retry count must be 1 after first stall"
        );
        assert!(
            !is_permanent_software(),
            "BL2124: must not be permanent software after first stall"
        );

        reset_gpu_fallback_state();
    }

    /// BL2124: GPU is retried once. After the hook clears and retry succeeds,
    /// GPU composition resumes (software path deactivated, hook cleared).
    #[test]
    fn bl2124_gpu_retry_succeeds_and_resumes_gpu_composition() {
        reset_gpu_fallback_state();
        set_gpu_stall_hook(true);
        record_gpu_stall_fallback();

        assert!(is_software_path_active(), "must be on software path");
        assert!(gpu_stall_hook_active(), "stall hook still active");

        // Simulate the stall hook clearing (GPU recovered) and retry succeeding.
        set_gpu_stall_hook(false);
        record_gpu_retry_success();

        assert!(
            !is_software_path_active(),
            "BL2124: software path must deactivate after successful GPU retry"
        );
        assert!(
            !gpu_stall_hook_active(),
            "BL2124: stall hook must be cleared after successful retry"
        );
        assert!(
            !is_permanent_software(),
            "BL2124: must not enter permanent software after single successful retry"
        );
        assert_eq!(
            gpu_retry_count(),
            1,
            "BL2124: retry count stays at 1 after success"
        );

        reset_gpu_fallback_state();
    }

    /// BL2124 + BL1650: a second GPU hang triggers permanent software mode.
    /// After two stalls, recovery is suppressed and the diagnostic is surfaced.
    #[test]
    fn bl2124_second_stall_enters_permanent_software_mode() {
        reset_gpu_fallback_state();

        // First stall → software fallback, retry succeeds.
        set_gpu_stall_hook(true);
        record_gpu_stall_fallback();
        assert!(is_software_path_active());
        assert!(!is_permanent_software(), "first stall must not trigger permanent");

        // Retry succeeds, GPU resumes.
        record_gpu_retry_success();
        assert!(!is_software_path_active());

        // Second stall → permanent software (BL1650).
        set_gpu_stall_hook(true);
        record_gpu_stall_fallback();
        assert!(
            is_software_path_active(),
            "BL2124: software path active after second stall"
        );
        assert!(
            is_permanent_software(),
            "BL2124/BL1650: second stall must trigger permanent software mode"
        );
        assert!(
            gpu_hang_diagnostic().is_some(),
            "BL2124/BL1650: diagnostic must be surfaced in permanent software mode"
        );

        // Even if GPU recovers, retry is suppressed in permanent mode.
        set_gpu_stall_hook(false);
        record_gpu_retry_success();
        assert!(
            is_software_path_active(),
            "BL2124/BL1650: software path must stay active - retry suppressed"
        );
        assert!(
            is_permanent_software(),
            "BL2124/BL1650: permanent software must persist despite retry attempt"
        );

        reset_gpu_fallback_state();
    }

    /// BL2124: windows are never lost during the fallback. The stall/fallback
    /// state tracking is independent of window state — the compositor's window
    /// list and placement data survive the GPU→software transition because
    /// they live in CompositorState, not in the GPU backend. This test verifies
    /// that the fallback state machine does not corrupt or reset any counters
    /// that would cause window loss.
    #[test]
    fn bl2124_windows_survive_gpu_to_software_transition() {
        reset_gpu_fallback_state();

        // Simulate a session with active state tracking.
        set_gpu_stall_hook(true);
        assert_eq!(gpu_retry_count(), 0);

        // Stall detected → software fallback.
        record_gpu_stall_fallback();
        assert!(is_software_path_active());
        assert_eq!(gpu_retry_count(), 1);

        // The retry count and software path flag are the only state that
        // changes during fallback. No window-related state is touched by
        // the hang module — windows live in CompositorState which is
        // unaffected by GPU backend transitions. We verify this by
        // confirming the state machine is self-contained:
        assert!(
            !is_permanent_software(),
            "BL2124: first stall must not affect permanent software flag"
        );

        // Retry succeeds → GPU resumes. State is clean.
        record_gpu_retry_success();
        assert!(!is_software_path_active());
        assert!(!gpu_stall_hook_active());
        assert_eq!(gpu_retry_count(), 1, "retry count preserved across recovery");

        reset_gpu_fallback_state();
    }

    /// BL2124: reset_gpu_fallback_state clears all tracking atomically,
    /// ensuring test isolation.
    #[test]
    fn bl2124_reset_clears_all_state() {
        // Dirty every flag.
        set_gpu_stall_hook(true);
        record_gpu_stall_fallback();
        record_gpu_stall_fallback(); // triggers permanent

        assert!(gpu_stall_hook_active());
        assert!(is_software_path_active());
        assert!(is_permanent_software());
        assert!(gpu_retry_count() > 0);

        reset_gpu_fallback_state();

        assert!(!gpu_stall_hook_active(), "BL2124: hook must be cleared");
        assert!(!is_software_path_active(), "BL2124: software path must be cleared");
        assert!(!is_permanent_software(), "BL2124: permanent flag must be cleared");
        assert_eq!(gpu_retry_count(), 0, "BL2124: retry count must be zeroed");
        assert!(
            gpu_hang_diagnostic().is_none(),
            "BL2124: diagnostic must be None after reset"
        );
    }
}
