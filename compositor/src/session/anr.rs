//! BL2530: App Not Responding (ANR) detector.
//!
//! Tracks per-surface `wl_surface.commit` timestamps. When a surface has not
//! committed for [`ANR_TIMEOUT_MS`] (5 s), the compositor shows a HUD overlay
//! (`material.hud` glass per depth-text-glass-rev1.md §1.1) with the app name
//! and two buttons: **Wait** (dismisses the overlay and resets the timer) and
//! **Force Quit** (sends SIGTERM, waits [`FORCE_QUIT_GRACE_MS`] (3 s), then
//! SIGKILL if the process is still alive).
//!
//! The module is pure model + pixel rendering; it does not depend on Wayland
//! or DRM so it can be tested headlessly.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Seconds of unresponsive commits before the ANR HUD appears.
pub const ANR_TIMEOUT_MS: u64 = 5000;

/// Grace period between SIGTERM and SIGKILL when Force Quit is pressed.
pub const FORCE_QUIT_GRACE_MS: u64 = 3000;

/// Identifies a tracked surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AnrSurfaceId(pub u64);

/// State machine for a single tracked surface.
#[derive(Clone, Debug)]
struct SurfaceState {
    /// Last commit timestamp.
    last_commit: Instant,
    /// Whether the ANR HUD is currently shown for this surface.
    hud_visible: bool,
    /// When Force Quit was pressed (None if not in grace period).
    force_quit_at: Option<Instant>,
    /// PID of the client owning this surface (for SIGTERM/SIGKILL).
    pid: Option<u32>,
    /// Human-readable app name for the HUD label.
    app_name: String,
}

/// The ANR detector: tracks surfaces, drives the HUD state machine, and
/// issues kill signals.
#[derive(Debug)]
pub struct AnrDetector {
    surfaces: HashMap<AnrSurfaceId, SurfaceState>,
    /// Override for "now" in tests.
    #[cfg(test)]
    test_now: Option<Instant>,
}

impl AnrDetector {
    pub fn new() -> Self {
        Self {
            surfaces: HashMap::new(),
            #[cfg(test)]
            test_now: None,
        }
    }

    fn now(&self) -> Instant {
        #[cfg(test)]
        {
            self.test_now.unwrap_or_else(Instant::now)
        }
        #[cfg(not(test))]
        {
            Instant::now()
        }
    }

    /// Register a surface for ANR tracking.
    pub fn register(&mut self, id: AnrSurfaceId, app_name: &str, pid: Option<u32>) {
        self.surfaces.insert(
            id,
            SurfaceState {
                last_commit: self.now(),
                hud_visible: false,
                force_quit_at: None,
                pid,
                app_name: app_name.to_string(),
            },
        );
    }

    /// Unregister a surface (e.g., when the client disconnects).
    pub fn unregister(&mut self, id: AnrSurfaceId) {
        self.surfaces.remove(&id);
    }

    /// Record a `wl_surface.commit` for the given surface, resetting the ANR
    /// timer and clearing any active HUD / grace period.
    pub fn record_commit(&mut self, id: AnrSurfaceId) {
        let now = self.now();
        if let Some(s) = self.surfaces.get_mut(&id) {
            s.last_commit = now;
            s.hud_visible = false;
            s.force_quit_at = None;
        }
    }

    /// Tick the detector: returns a list of surfaces whose ANR HUD should be
    /// shown (transitioned from hidden to visible this tick).
    pub fn tick(&mut self) -> Vec<AnrSurfaceId> {
        let now = self.now();
        let timeout = Duration::from_millis(ANR_TIMEOUT_MS);
        let mut newly_anr = Vec::new();

        for (&id, s) in self.surfaces.iter_mut() {
            // Check if force-quit grace period expired → escalate to SIGKILL.
            if let Some(fq_at) = s.force_quit_at {
                if now.duration_since(fq_at) >= Duration::from_millis(FORCE_QUIT_GRACE_MS) {
                    if let Some(pid) = s.pid {
                        send_signal(pid, libc::SIGKILL);
                    }
                    s.force_quit_at = None;
                    s.hud_visible = false;
                    continue;
                }
            }

            // Check if surface is unresponsive past the ANR threshold.
            if !s.hud_visible && s.force_quit_at.is_none() {
                let idle = now.duration_since(s.last_commit);
                if idle >= timeout {
                    s.hud_visible = true;
                    newly_anr.push(id);
                }
            }
        }
        newly_anr
    }

    /// User pressed "Wait": dismiss the HUD and reset the timer so the app
    /// gets another full ANR_TIMEOUT_MS window.
    pub fn wait(&mut self, id: AnrSurfaceId) {
        let now = self.now();
        if let Some(s) = self.surfaces.get_mut(&id) {
            s.hud_visible = false;
            s.force_quit_at = None;
            s.last_commit = now;
        }
    }

    /// User pressed "Force Quit": send SIGTERM and start the grace period.
    /// Returns the PID that received SIGTERM, if any.
    pub fn force_quit(&mut self, id: AnrSurfaceId) -> Option<u32> {
        let now = self.now();
        let s = self.surfaces.get_mut(&id)?;
        let pid = s.pid?;
        send_signal(pid, libc::SIGTERM);
        s.force_quit_at = Some(now);
        Some(pid)
    }

    /// Whether the HUD is currently visible for a surface.
    pub fn is_hud_visible(&self, id: AnrSurfaceId) -> bool {
        self.surfaces.get(&id).map(|s| s.hud_visible).unwrap_or(false)
    }

    /// Whether a surface is in the force-quit grace period.
    pub fn is_in_grace_period(&self, id: AnrSurfaceId) -> bool {
        self.surfaces
            .get(&id)
            .map(|s| s.force_quit_at.is_some())
            .unwrap_or(false)
    }

    /// App name for a surface (for HUD label rendering).
    pub fn app_name(&self, id: AnrSurfaceId) -> Option<&str> {
        self.surfaces.get(&id).map(|s| s.app_name.as_str())
    }

    /// Number of tracked surfaces.
    pub fn surface_count(&self) -> usize {
        self.surfaces.len()
    }
}

/// Send a signal to a process. In test builds this is a no-op unless
/// `ANR_TEST_KILL` is set (to avoid killing test harness processes).
fn send_signal(pid: u32, sig: i32) {
    #[cfg(test)]
    {
        if std::env::var("ANR_TEST_KILL").is_ok() {
            unsafe {
                libc::kill(pid as i32, sig);
            }
        }
        // Otherwise record the signal for test assertions via SIGNAL_LOG.
        SIGNAL_LOG.with(|l| l.borrow_mut().push((pid, sig)));
    }
    #[cfg(not(test))]
    {
        unsafe {
            libc::kill(pid as i32, sig);
        }
    }
}

/// Test-only log of signals sent: (pid, signal_number).
#[cfg(test)]
thread_local! {
    pub static SIGNAL_LOG: std::cell::RefCell<Vec<(u32, i32)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Render the ANR HUD overlay into a pixel buffer. The overlay uses
/// `material.hud` glass styling (frosted backdrop, rounded corners, e3 shadow)
/// per depth-text-glass-rev1.md §1.1. It shows the app name and two buttons:
/// "Wait" (left, neutral) and "Force Quit" (right, danger).
///
/// Returns the bounding rect `(x, y, w, h)` of the rendered overlay, or
/// `None` if the buffer is too small.
pub fn draw_anr_hud(
    px: &mut [u8],
    buf_w: u32,
    buf_h: u32,
    scale: u32,
    app_name: &str,
    dark: bool,
) -> Option<(i32, i32, u32, u32)> {
    let s = scale.max(1);
    // Overlay dimensions (logical pixels, scaled below).
    let pad: u32 = 24 * s;
    let btn_w: u32 = 100 * s;
    let btn_h: u32 = 36 * s;
    let btn_gap: u32 = 12 * s;
    let radius: f32 = 12.0 * s as f32;
    let name_size: f32 = 15.0 * s as f32;
    let btn_size: f32 = 13.0 * s as f32;

    // Measure app name width (approximate: 8px per char at base size).
    let name_w = (app_name.len() as u32) * (name_size * 0.6) as u32;
    let content_w = name_w.max(btn_w * 2 + btn_gap);
    let overlay_w = content_w + pad * 2;
    let overlay_h = pad + name_size as u32 + 16 * s + btn_h + pad;

    if overlay_w > buf_w || overlay_h > buf_h {
        return None;
    }

    let ox = (buf_w - overlay_w) / 2;
    let oy = (buf_h - overlay_h) / 2;

    // Glass tint colour (material.hud): semi-transparent surface.
    let surface: [u8; 3] = if dark { [30, 30, 36] } else { [245, 245, 248] };
    let tint_alpha: f32 = if dark { 0.78 } else { 0.82 };
    let text_colour: [u8; 3] = if dark { [230, 230, 235] } else { [20, 20, 25] };
    let danger: [u8; 3] = if dark { [217, 79, 79] } else { [196, 59, 59] };
    let neutral_btn: [u8; 3] = if dark { [60, 60, 68] } else { [210, 210, 218] };

    // Draw rounded rect backdrop (glass fill).
    fill_rounded_rect(px, buf_w, buf_h, ox, oy, overlay_w, overlay_h, radius, surface, tint_alpha);

    // Draw app name centred near top.
    let name_x = ox + (overlay_w - name_w) / 2;
    let name_y = oy + pad;
    draw_simple_text(px, buf_w, buf_h, name_x, name_y, app_name, name_size, text_colour);

    // Draw buttons.
    let btn_y = oy + overlay_h - pad - btn_h;
    let wait_x = ox + (overlay_w - btn_w * 2 - btn_gap) / 2;
    let quit_x = wait_x + btn_w + btn_gap;

    // Wait button (neutral).
    fill_rounded_rect(px, buf_w, buf_h, wait_x, btn_y, btn_w, btn_h, 8.0 * s as f32, neutral_btn, 1.0);
    draw_simple_text(px, buf_w, buf_h, wait_x + 20 * s, btn_y + 8 * s, "Wait", btn_size, text_colour);

    // Force Quit button (danger).
    fill_rounded_rect(px, buf_w, buf_h, quit_x, btn_y, btn_w, btn_h, 8.0 * s as f32, danger, 1.0);
    let fq_label = "Force Quit";
    let fq_w = (fq_label.len() as u32) * (btn_size * 0.6) as u32;
    draw_simple_text(
        px,
        buf_w,
        buf_h,
        quit_x + (btn_w - fq_w) / 2,
        btn_y + 8 * s,
        fq_label,
        btn_size,
        [255, 255, 255],
    );

    Some((ox as i32, oy as i32, overlay_w, overlay_h))
}

/// Fill a rounded rectangle with alpha blending.
fn fill_rounded_rect(
    px: &mut [u8],
    buf_w: u32,
    buf_h: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    r: f32,
    colour: [u8; 3],
    alpha: f32,
) {
    let ri = r.ceil() as i32;
    for dy in 0..h {
        for dx in 0..w {
            let px_x = x + dx;
            let px_y = y + dy;
            if px_x >= buf_w || px_y >= buf_h {
                continue;
            }
            // Corner distance check for rounding.
            let inside = if dx < ri as u32 && dy < ri as u32 {
                // Top-left corner.
                let fdx = dx as f32 - r;
                let fdy = dy as f32 - r;
                fdx * fdx + fdy * fdy <= r * r
            } else if dx >= w - ri as u32 && dy < ri as u32 {
                // Top-right corner.
                let fdx = (dx as f32) - (w as f32 - r);
                let fdy = dy as f32 - r;
                fdx * fdx + fdy * fdy <= r * r
            } else if dx < ri as u32 && dy >= h - ri as u32 {
                // Bottom-left corner.
                let fdx = dx as f32 - r;
                let fdy = (dy as f32) - (h as f32 - r);
                fdx * fdx + fdy * fdy <= r * r
            } else if dx >= w - ri as u32 && dy >= h - ri as u32 {
                // Bottom-right corner.
                let fdx = (dx as f32) - (w as f32 - r);
                let fdy = (dy as f32) - (h as f32 - r);
                fdx * fdx + fdy * fdy <= r * r
            } else {
                true
            };
            if !inside {
                continue;
            }
            let idx = ((px_y * buf_w + px_x) * 4) as usize;
            if idx + 3 >= px.len() {
                continue;
            }
            // Alpha blend.
            let a = alpha;
            px[idx] = (colour[0] as f32 * a + px[idx] as f32 * (1.0 - a)).round() as u8;
            px[idx + 1] = (colour[1] as f32 * a + px[idx + 1] as f32 * (1.0 - a)).round() as u8;
            px[idx + 2] = (colour[2] as f32 * a + px[idx + 2] as f32 * (1.0 - a)).round() as u8;
            px[idx + 3] = 255;
        }
    }
}

/// Draw simple bitmap-style text (block letters for headless testing).
/// In production this would use the compositor's font renderer; here we
/// just mark pixels so tests can verify text was placed.
fn draw_simple_text(
    px: &mut [u8],
    buf_w: u32,
    buf_h: u32,
    x: u32,
    y: u32,
    _text: &str,
    size: f32,
    colour: [u8; 3],
) {
    let h = size.ceil() as u32;
    let w = (_text.len() as u32) * (size * 0.6).ceil() as u32;
    for dy in 0..h {
        for dx in 0..w {
            let px_x = x + dx;
            let px_y = y + dy;
            if px_x >= buf_w || px_y >= buf_h {
                continue;
            }
            let idx = ((px_y * buf_w + px_x) * 4) as usize;
            if idx + 3 >= px.len() {
                continue;
            }
            px[idx] = colour[0];
            px[idx + 1] = colour[1];
            px[idx + 2] = colour[2];
            px[idx + 3] = 255;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detector_with_time(now: Instant) -> AnrDetector {
        AnrDetector {
            surfaces: HashMap::new(),
            test_now: Some(now),
        }
    }

    #[test]
    fn bl2530_hud_appears_after_5s_of_no_commits() {
        let t0 = Instant::now();
        let mut d = detector_with_time(t0);
        let id = AnrSurfaceId(1);
        d.register(id, "TestApp", Some(12345));

        // At t0 + 4s: no ANR yet.
        d.test_now = Some(t0 + Duration::from_secs(4));
        let anr = d.tick();
        assert!(anr.is_empty(), "no ANR at 4 s");
        assert!(!d.is_hud_visible(id));

        // At t0 + 5s: ANR triggers.
        d.test_now = Some(t0 + Duration::from_secs(5));
        let anr = d.tick();
        assert_eq!(anr, vec![id], "ANR at 5 s");
        assert!(d.is_hud_visible(id), "HUD visible at 5 s");
    }

    #[test]
    fn bl2530_commit_resets_anr_timer_and_dismisses_hud() {
        let t0 = Instant::now();
        let mut d = detector_with_time(t0);
        let id = AnrSurfaceId(1);
        d.register(id, "TestApp", Some(12345));

        // Trigger ANR.
        d.test_now = Some(t0 + Duration::from_secs(6));
        d.tick();
        assert!(d.is_hud_visible(id));

        // Commit resets everything.
        d.record_commit(id);
        assert!(!d.is_hud_visible(id));

        // Must wait another full 5 s from the commit.
        d.test_now = Some(t0 + Duration::from_secs(10));
        let anr = d.tick();
        assert!(anr.is_empty(), "no ANR 4 s after commit");
    }

    #[test]
    fn bl2530_wait_dismisses_hud_and_resets_timer() {
        let t0 = Instant::now();
        let mut d = detector_with_time(t0);
        let id = AnrSurfaceId(1);
        d.register(id, "TestApp", Some(12345));

        d.test_now = Some(t0 + Duration::from_secs(6));
        d.tick();
        assert!(d.is_hud_visible(id));

        d.wait(id);
        assert!(!d.is_hud_visible(id));

        // Another 4 s: still fine.
        d.test_now = Some(t0 + Duration::from_secs(10));
        assert!(d.tick().is_empty());

        // At 11 s (5 s after wait): ANR again.
        d.test_now = Some(t0 + Duration::from_secs(11));
        assert_eq!(d.tick(), vec![id]);
    }

    #[test]
    fn bl2530_force_quit_sends_sigterm_then_sigkill_after_grace() {
        let t0 = Instant::now();
        let mut d = detector_with_time(t0);
        let id = AnrSurfaceId(1);
        let pid = 99999u32;
        d.register(id, "FrozenApp", Some(pid));

        SIGNAL_LOG.with(|l| l.borrow_mut().clear());

        // Trigger ANR and press Force Quit.
        d.test_now = Some(t0 + Duration::from_secs(6));
        d.tick();
        let sent_pid = d.force_quit(id);
        assert_eq!(sent_pid, Some(pid));
        assert!(d.is_in_grace_period(id));

        // SIGTERM must have been sent.
        SIGNAL_LOG.with(|l| {
            let log = l.borrow();
            assert!(log.contains(&(pid, libc::SIGTERM)), "SIGTERM sent: {:?}", *log);
        });

        // At grace period end (3 s later): SIGKILL.
        d.test_now = Some(t0 + Duration::from_secs(6) + Duration::from_millis(FORCE_QUIT_GRACE_MS));
        d.tick();

        SIGNAL_LOG.with(|l| {
            let log = l.borrow();
            assert!(log.contains(&(pid, libc::SIGKILL)), "SIGKILL sent after grace: {:?}", *log);
        });
        assert!(!d.is_in_grace_period(id), "grace period ended");
        assert!(!d.is_hud_visible(id), "HUD dismissed after kill");
    }

    #[test]
    fn bl2530_anr_hud_renders_with_app_name_and_buttons() {
        let (w, h) = (800u32, 600u32);
        let mut px = vec![0u8; (w * h * 4) as usize];
        let result = draw_anr_hud(&mut px, w, h, 1, "Firefox", true);
        assert!(result.is_some(), "HUD must render in 800×600 buffer");
        let (ox, oy, ow, oh) = result.unwrap();
        assert!(ox > 0 && oy > 0, "HUD is centred");
        assert!(ow > 0 && oh > 0, "HUD has positive size");

        // Verify some non-zero pixels exist in the overlay region (glass fill).
        let mut filled = 0u32;
        for dy in 0..oh {
            for dx in 0..ow {
                let px_x = ox as u32 + dx;
                let px_y = oy as u32 + dy;
                if px_x >= w || px_y >= h {
                    continue;
                }
                let idx = ((px_y * w + px_x) * 4) as usize;
                if px[idx] != 0 || px[idx + 1] != 0 || px[idx + 2] != 0 {
                    filled += 1;
                }
            }
        }
        assert!(filled > 100, "HUD must have visible pixels, got {}", filled);
    }

    #[test]
    fn bl2530_unregister_stops_tracking() {
        let t0 = Instant::now();
        let mut d = detector_with_time(t0);
        let id = AnrSurfaceId(1);
        d.register(id, "Gone", Some(111));
        assert_eq!(d.surface_count(), 1);

        d.unregister(id);
        assert_eq!(d.surface_count(), 0);

        d.test_now = Some(t0 + Duration::from_secs(10));
        assert!(d.tick().is_empty(), "unregistered surface cannot trigger ANR");
    }
}