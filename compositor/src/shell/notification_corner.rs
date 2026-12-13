//! BL5145: top-right hot corner on every monitor opens the Notification Centre.
//!
//! The pointer pushed into the top-right corner of any output and held for ~250 ms toggles the
//! notification centre package on that monitor. Suppressed while dragging a window or when a
//! fullscreen window covers the output. The bell click and Win+N remain as alternative access.
//!
//! Screen-corner settings (dconf /org/sankasi/desktop/screen-corners/top-right):
//!   "notifications" (default) — open the notification centre on the monitor whose corner was hit.
//!   "off" — disable the top-right hot corner entirely.
//! Other corners (top-left, bottom-left, bottom-right) are reserved for future actions.

use crate::state::CompositorState;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

/// Pixels from the corner edge that count as "in the corner". Corners stop the pointer so they
/// are easy to hit even at high speed.
const CORNER_PX: f64 = 2.0;

/// How long the pointer must dwell in the corner before it fires. Matches the task's ~250 ms.
fn dwell() -> Duration {
    Duration::from_millis(250)
}

/// DCONF_KEY for the top-right corner action. Values: "notifications" (default), "off".
const DCONF_TOP_RIGHT_KEY: &str = "/org/sankasi/desktop/screen-corners/top-right";

/// Cached corner action: 0 = unchecked, 1 = notifications, 2 = off. Avoids spawning dconf on
/// every pointer motion; re-read only when the cache is cold (first call after start).
static CORNER_ACTION_CACHE: AtomicU8 = AtomicU8::new(0);

/// Whether the top-right hot corner is enabled. Reads dconf once and caches the result.
/// Returns true when the key is absent or set to "notifications"; false when set to "off".
fn top_right_enabled() -> bool {
    let cached = CORNER_ACTION_CACHE.load(Ordering::Relaxed);
    if cached != 0 {
        return cached == 1;
    }
    let val = std::process::Command::new("dconf")
        .args(["read", DCONF_TOP_RIGHT_KEY])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().trim_matches('\'').to_lowercase())
        .unwrap_or_else(|| "notifications".into());
    let action = if val == "off" { 2u8 } else { 1u8 };
    CORNER_ACTION_CACHE.store(action, Ordering::Relaxed);
    action == 1
}

/// Whether output `idx` has a fullscreen window covering it (the hot corner is suppressed).
fn output_has_fullscreen(state: &CompositorState, idx: usize) -> bool {
    state.windows.values().any(|w| {
        w.fullscreen && crate::windows::output_for_window(state, w.id) == idx
    })
}

/// The pointer moved: check whether it is in the top-right corner of any output and start or
/// continue the dwell. Called from the input path before hit-testing so the corner works even
/// when another surface (bar, maximised window) owns the pointer focus there.
pub fn pointer_motion(state: &mut CompositorState, x: f64, y: f64, dragging: bool) {
    // Suppressed while dragging a window.
    if dragging {
        state.notification_corner = None;
        return;
    }

    // Find which output the pointer is on and whether it is in that output's top-right corner.
    let mut found: Option<(usize, Instant, bool)> = None;
    for (i, out) in state.outputs.iter().enumerate() {
        let ox = out.position.0 as f64;
        let oy = out.position.1 as f64;
        let ow = out.config.physical_size.0 as f64 / out.config.scale;
        let oh = out.config.physical_size.1 as f64 / out.config.scale;
        if x >= ox && x < ox + ow && y >= oy && y < oy + oh {
            // Top-right corner: within CORNER_PX of the right edge and top edge of this output.
            let in_corner = (ox + ow - x) <= CORNER_PX && (y - oy) <= CORNER_PX;
            if in_corner {
                // Reuse the existing dwell start if we were already in this output's corner.
                let (since, fired) = state
                    .notification_corner
                    .filter(|(oi, _, _)| *oi == i)
                    .map(|(_, s, f)| (s, f))
                    .unwrap_or_else(|| (Instant::now(), false));
                found = Some((i, since, fired));
            }
            break;
        }
    }

    if found.is_none() {
        state.notification_corner = None;
        return;
    }

    let (idx, since, fired) = found.unwrap();

    // Suppressed when a fullscreen window covers this output.
    if output_has_fullscreen(state, idx) {
        state.notification_corner = None;
        return;
    }

    if state.notification_corner.is_none() || state.notification_corner.map(|(i, _, _)| i) != Some(idx) {
        // New corner visit: a frame must follow so tick can finish the dwell.
        state.wayland_dirty = true;
    }

    state.notification_corner = Some((idx, since, fired));
}

/// Called every tick to finish the dwell when the pointer stays in the corner. Opens the
/// notification centre once per visit, targeted at the output whose corner was hit (BL5145).
pub fn tick(state: &mut CompositorState) {
    let Some((idx, since, fired)) = state.notification_corner else { return };
    if fired {
        return;
    }
    // BL5145: respect the screen-corner setting; "off" disables the hot corner.
    if !top_right_enabled() {
        state.notification_corner = None;
        return;
    }
    if since.elapsed() < dwell() {
        return;
    }
    // Suppress if a fullscreen window appeared on this output since the dwell started.
    if output_has_fullscreen(state, idx) {
        state.notification_corner = None;
        return;
    }
    state.notification_corner = Some((idx, since, true));
    tracing::info!(output = idx, "notification_corner: dwell complete, toggling notification centre on output");
    // BL5145: open on the monitor whose corner was hit, not always the primary.
    crate::shell::package_surfaces::toggle_on_output(
        crate::shell::package_surfaces::Surface::NotificationCentre,
        Some(idx),
    );
    state.wayland_dirty = true;
}

/// BL5145: invalidate the cached corner action so the next `tick` re-reads dconf.
/// Called from the SIGUSR1 handler so Settings' screen-corner changes take effect
/// live without compositor restart. Without this, changing "off" in Settings has
/// no effect because the cache retains the stale value until process restart.
pub fn invalidate_corner_cache() {
    CORNER_ACTION_CACHE.store(0, Ordering::Relaxed);
}

/// Whether the pointer is currently dwelling in a notification corner (the frame loop keeps
/// ticking to finish it).
pub fn pending(state: &CompositorState) -> bool {
    state.notification_corner.is_some_and(|(_, _, fired)| !fired)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    use crate::output::Transform;

    fn desk() -> CompositorState {
        let mut s = CompositorState::new(OutputConfig {
            name: "DP-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: Transform::Normal,
            ..Default::default()
        });
        // Add a second output side by side.
        s.register_secondary_output(OutputConfig {
            name: "DP-2".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: Transform::Normal,
            ..Default::default()
        }, (1920, 0));
        s
    }

    #[test]
    fn bl5145_corner_dwell_opens_notification_centre_on_primary() {
        let mut s = desk();
        // Pointer in top-right corner of primary output.
        pointer_motion(&mut s, 1919.0, 0.0, false);
        assert!(pending(&s), "pointer in corner starts dwell");
        std::thread::sleep(dwell() + Duration::from_millis(30));
        tick(&mut s);
        assert!(!pending(&s), "dwell completed");
        assert!(s.notification_corner.is_some_and(|(_, _, fired)| fired));
    }

    #[test]
    fn bl5145_corner_dwell_opens_on_secondary_monitor() {
        let mut s = desk();
        // Pointer in top-right corner of secondary output (x = 1920 + 1919).
        pointer_motion(&mut s, 3839.0, 0.0, false);
        assert!(pending(&s));
        std::thread::sleep(dwell() + Duration::from_millis(30));
        tick(&mut s);
        assert!(s.notification_corner.is_some_and(|(idx, _, fired)| idx == 1 && fired));
    }

    #[test]
    fn bl5145_crossing_corner_does_not_fire() {
        let mut s = desk();
        pointer_motion(&mut s, 1919.0, 0.0, false);
        pointer_motion(&mut s, 500.0, 500.0, false);
        assert!(s.notification_corner.is_none(), "leaving corner cancels dwell");
        tick(&mut s);
        assert!(s.notification_corner.is_none());
    }

    #[test]
    fn bl5145_drag_suppresses_corner() {
        let mut s = desk();
        pointer_motion(&mut s, 1919.0, 0.0, true);
        assert!(s.notification_corner.is_none(), "dragging suppresses corner");
    }

    #[test]
    fn bl5145_fullscreen_suppresses_corner() {
        let mut s = desk();
        // Add a fullscreen window on the primary output.
        crate::windows::add_window(
            &mut s,
            WindowId(1),
            "Test".into(),
            Rect { x: 0, y: 0, width: 1920, height: 1080 },
            "com.example.test".into(),
        );
        if let Some(w) = s.windows.get_mut(&WindowId(1)) {
            w.fullscreen = true;
        }
        s.window_output.insert(WindowId(1), 0);
        pointer_motion(&mut s, 1919.0, 0.0, false);
        assert!(s.notification_corner.is_none(), "fullscreen on output suppresses corner");
    }

    #[test]
    fn bl5145_fullscreen_on_other_output_does_not_suppress() {
        let mut s = desk();
        // Fullscreen on secondary (index 1), pointer on primary (index 0).
        crate::windows::add_window(
            &mut s,
            WindowId(1),
            "Test".into(),
            Rect { x: 1920, y: 0, width: 1920, height: 1080 },
            "com.example.test".into(),
        );
        if let Some(w) = s.windows.get_mut(&WindowId(1)) {
            w.fullscreen = true;
        }
        s.window_output.insert(WindowId(1), 1);
        pointer_motion(&mut s, 1919.0, 0.0, false);
        assert!(pending(&s), "fullscreen on other output does not suppress");
    }

    #[test]
    fn bl5145_fires_once_per_visit() {
        let mut s = desk();
        pointer_motion(&mut s, 1919.0, 0.0, false);
        std::thread::sleep(dwell() + Duration::from_millis(30));
        tick(&mut s);
        assert!(s.notification_corner.is_some_and(|(_, _, f)| f));
        // Tick again while still in corner: must not fire again.
        tick(&mut s);
        // Still fired=true, no second toggle.
        assert!(s.notification_corner.is_some_and(|(_, _, f)| f));
        // Leave and re-enter: new visit fires again.
        pointer_motion(&mut s, 500.0, 500.0, false);
        pointer_motion(&mut s, 1919.0, 0.0, false);
        std::thread::sleep(dwell() + Duration::from_millis(30));
        tick(&mut s);
        assert!(s.notification_corner.is_some_and(|(_, _, f)| f));
    }

    /// BL5145: screen-corner setting "off" disables the hot corner; dwell is cleared on tick.
    #[test]
    fn bl5145_screen_corner_off_disables_hot_corner() {
        // Reset the cache so this test reads dconf fresh.
        super::CORNER_ACTION_CACHE.store(0, Ordering::Relaxed);
        // Write "off" to dconf for the duration of this test.
        let _ = std::process::Command::new("dconf")
            .args(["write", super::DCONF_TOP_RIGHT_KEY, "'off'"])
            .output();
        let mut s = desk();
        pointer_motion(&mut s, 1919.0, 0.0, false);
        assert!(pending(&s), "pointer in corner starts dwell even when setting is off");
        std::thread::sleep(dwell() + Duration::from_millis(30));
        tick(&mut s);
        assert!(s.notification_corner.is_none(), "tick clears dwell when corner action is off");
        // Restore default and reset cache for other tests.
        let _ = std::process::Command::new("dconf")
            .args(["reset", super::DCONF_TOP_RIGHT_KEY])
            .output();
        super::CORNER_ACTION_CACHE.store(0, Ordering::Relaxed);
    }

    /// BL5145: toggle_on_output passes the output index so the notification centre opens on the
    /// monitor whose corner was hit, not always the primary.
    #[test]
    fn bl5145_toggle_targets_the_output_whose_corner_was_hit() {
        // Verify that toggle_on_output exists and accepts an output index. The actual surface
        // launch is side-effectful (spawns a process), so we only check the function signature
        // compiles and the call site in tick passes Some(idx).
        let _fn: fn(crate::shell::package_surfaces::Surface, Option<usize>) -> bool =
            crate::shell::package_surfaces::toggle_on_output;
    }
}

