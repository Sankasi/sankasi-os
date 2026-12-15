//! Terminal cursor cadence. Only cursor ink animates; PTY output is never gated.
use std::time::Instant;

/// BL3041: base token duration for pane open/close animation (look-and-feel.md §9).
pub const BASE_ANIM_MS: u64 = 220;

thread_local! {
    static START: std::time::Instant = std::time::Instant::now();
}

/// Milliseconds since process start (monotonic clock for animations).
pub fn now_ms() -> u64 {
    START.with(|s| s.elapsed().as_millis() as u64)
}
/// terminal-redesign.md: the cursor blinks 530 ms on / 530 ms off. BL9810: a hard blink like macOS Terminal; BL1264's
/// 80 ms eased edge repainted the whole glass window every 16 ms (~12 full frames a second, ~23 % of a core at idle).
const HALF_MS: u128 = 530;

pub struct CursorBlink { origin: Instant, static_mode: bool }
impl CursorBlink {
    pub fn new(now: Instant) -> Self { Self { origin: now, static_mode: false } }
    /// Typing or selecting a tab makes its insertion point immediately visible.
    pub fn reset(&mut self, now: Instant) { self.origin = now; }
    pub fn opacity(&mut self, now: Instant, enabled: bool, reduced: bool) -> f32 {
        let static_mode = !enabled || reduced;
        if static_mode != self.static_mode {
            self.origin = now;
            self.static_mode = static_mode;
        }
        if static_mode { return 1.; }
        let ms = now.saturating_duration_since(self.origin).as_millis();
        if (ms / HALF_MS) % 2 == 0 { 1. } else { 0. }
    }
    /// Sleep until the next blink edge (two redraws a second). PTY/input fds
    /// interrupt the wait independently, including when Reduced Motion is on.
    pub fn wait_ms(&self, now: Instant, enabled: bool, reduced: bool) -> i32 {
        if !enabled || reduced { return -1; }
        let phase = now.saturating_duration_since(self.origin).as_millis() % HALF_MS;
        (HALF_MS - phase).max(1) as i32
    }
}
