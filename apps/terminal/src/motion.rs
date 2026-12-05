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
const HALF_MS: u128 = 530;
const EDGE_MS: u128 = 80;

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
        let phase = ms % HALF_MS;
        let progress = if phase < HALF_MS - EDGE_MS { 0. } else {
            sankasi_motion::registry().curve("standard").eval((phase - (HALF_MS - EDGE_MS)) as f64 / EDGE_MS as f64) as f32
        };
        if (ms / HALF_MS) % 2 == 0 { 1. - progress } else { progress }
    }
    /// Sleep through the hold, render only during an 80ms edge. PTY/input fds
    /// interrupt the wait independently, including when Reduced Motion is on.
    pub fn wait_ms(&self, now: Instant, enabled: bool, reduced: bool) -> i32 {
        if !enabled || reduced { return -1; }
        let phase = now.saturating_duration_since(self.origin).as_millis() % HALF_MS;
        if phase < HALF_MS - EDGE_MS { (HALF_MS - EDGE_MS - phase) as i32 } else { 16 }
    }
}
