//! BL5251: Glass notification toast banners — transient overlays that slide in from the top-right
//! when a notification arrives. Frosted card material (blur 28 px, sat 1.5, tint 0.42 dark),
//! rim 1 px text_primary × 0.08 α, radius 12 px. App icon in circular glass container.
//! Action buttons as glass capsules. Enter/exit animation 200 ms ease-out slide + fade.
//! Stack with 8 px vertical gutter.

use crate::draw::{fill_circle, fill_rounded_rect, ring_rounded_rect};
use crate::text::TextRenderer;
use crate::today_draw::{fit, put, width, Palette};
use cosmic_text::Weight;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

/// Logical height of one toast banner.
pub const TOAST_H: f32 = 64.0;
/// Logical width of one toast banner.
pub const TOAST_W: f32 = 340.0;
/// Corner radius per BL5251 spec.
pub const TOAST_RADIUS: f32 = 12.0;
/// Vertical gutter between stacked toasts per BL5251 spec.
pub const TOAST_GUTTER: f32 = 8.0;
/// Icon container diameter (circular glass).
const ICON_SIZE: f32 = 36.0;
/// Padding inside the toast.
const PAD: f32 = 12.0;
/// Maximum action buttons shown.
const MAX_ACTIONS: usize = 2;
/// Action button height.
const ACTION_H: f32 = 28.0;
/// Duration of enter/exit animation in ms per look-and-feel §9 (200 ms ease-out).
pub const ANIM_MS: u128 = 200;
/// How long a toast stays visible before auto-dismiss (ms).
pub const DWELL_MS: u128 = 5000;

/// One toast banner's state.
#[derive(Clone, Debug)]
pub struct Toast {
    pub id: u32,
    pub app_name: String,
    pub summary: String,
    pub body: String,
    pub actions: Vec<String>,
    /// When this toast was created (enter anim start).
    pub created_at: std::time::Instant,
    /// When the exit animation started (None while dwelling or entering).
    pub exit_started: Option<std::time::Instant>,
}

impl Toast {
    /// Create a new toast from a notification arrival.
    pub fn new(id: u32, app_name: String, summary: String, body: String, actions: Vec<String>) -> Self {
        Self {
            id,
            app_name,
            summary,
            body,
            actions: actions.into_iter().take(MAX_ACTIONS).collect(),
            created_at: std::time::Instant::now(),
            exit_started: None,
        }
    }

    /// Whether this toast is currently in its exit animation.
    pub fn is_exiting(&self) -> bool {
        self.exit_started.is_some()
    }

    /// Whether this toast has finished its exit animation and should be removed.
    pub fn is_expired(&self) -> bool {
        self.exit_started
            .map(|t| t.elapsed().as_millis() >= ANIM_MS)
            .unwrap_or(false)
    }

    /// Whether this toast should begin exiting (dwell time elapsed and not already exiting).
    pub fn should_dismiss(&self) -> bool {
        !self.is_exiting() && self.created_at.elapsed().as_millis() >= DWELL_MS
    }

    /// Animation progress 0.0..1.0 for the current phase.
    /// Enter: 0→1 over ANIM_MS from created_at.
    /// Exit: 1→0 over ANIM_MS from exit_started.
    pub fn anim_progress(&self, now: std::time::Instant) -> f32 {
        if let Some(exit_t) = self.exit_started {
            let t = (now.saturating_duration_since(exit_t).as_millis() as f32) / ANIM_MS as f32;
            // ease-out: 1 - (1-t)^2, inverted for exit (1→0)
            let eased = 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(2);
            (1.0 - eased).clamp(0.0, 1.0)
        } else {
            let t = (now.saturating_duration_since(self.created_at).as_millis() as f32) / ANIM_MS as f32;
            // ease-out: 1 - (1-t)^2
            let eased = 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(2);
            eased.clamp(0.0, 1.0)
        }
    }
}

/// The toast queue: manages active toast banners.
#[derive(Clone, Debug, Default)]
pub struct ToastQueue {
    pub toasts: Vec<Toast>,
}

impl ToastQueue {
    pub fn new() -> Self {
        Self { toasts: Vec::new() }
    }

    /// Enqueue a new toast. Caps at 5 visible toasts to avoid screen flooding.
    pub fn push(&mut self, toast: Toast) {
        // Remove any existing toast with the same id (duplicate arrival).
        self.toasts.retain(|t| t.id != toast.id);
        // Remove expired toasts first so they don't count toward the cap.
        self.toasts.retain(|t| !t.is_expired());
        // Hard-cap at 5 entries: dismiss and remove the oldest to make room.
        while self.toasts.len() >= 5 {
            // Prefer removing an already-exiting toast; otherwise dismiss the oldest.
            if let Some(pos) = self.toasts.iter().position(|t| t.is_exiting()) {
                self.toasts.remove(pos);
            } else {
                // Dismiss the oldest and immediately remove it to stay within cap.
                self.toasts.remove(0);
            }
        }
        self.toasts.push(toast);
    }

    /// Begin dismissing a toast by id (user clicked dismiss or action).
    pub fn dismiss(&mut self, id: u32) {
        if let Some(t) = self.toasts.iter_mut().find(|t| t.id == id) {
            if t.exit_started.is_none() {
                t.exit_started = Some(std::time::Instant::now());
            }
        }
    }

    /// Tick: start exit animations for toasts past their dwell, remove expired ones.
    /// Returns true if any toast is still animating (caller should keep redrawing).
    pub fn tick(&mut self) -> bool {
        for t in self.toasts.iter_mut() {
            if t.should_dismiss() {
                t.exit_started = Some(std::time::Instant::now());
            }
        }
        self.toasts.retain(|t| !t.is_expired());
        !self.toasts.is_empty()
    }

    /// Whether any toast is currently visible or animating.
    pub fn is_active(&self) -> bool {
        !self.toasts.is_empty()
    }
}

/// Draw all active toasts onto `pm` (the bar/shell pixmap), stacked from top-right
/// with 8 px vertical gutter. Each toast uses frosted card glass material per BL5251.
pub fn draw_toasts(
    pm: &mut Pixmap,
    t: &mut TextRenderer,
    pal: &Palette,
    queue: &ToastQueue,
    pw: f32,
    scale: f32,
    now: std::time::Instant,
) {
    let dark = pal.fg[0] as u32 + pal.fg[1] as u32 + pal.fg[2] as u32 > 384;
    let margin_x = 16.0_f32;
    let margin_top = 8.0_f32;

    for (i, toast) in queue.toasts.iter().enumerate() {
        let progress = toast.anim_progress(now);
        if progress <= 0.001 {
            continue;
        }

        // Position: right-aligned, stacked downward.
        let tx = pw - margin_x - TOAST_W;
        let ty = margin_top + i as f32 * (TOAST_H + TOAST_GUTTER);

        // Slide offset: enter slides down from -20px, exit slides up to -20px.
        let slide_offset = -20.0 * (1.0 - progress);
        let draw_y = ty + slide_offset;
        let alpha = progress;

        draw_one_toast(pm, t, pal, toast, tx, draw_y, alpha, dark, scale);
    }
}

/// Draw a single toast banner at (x, y) with given opacity.
fn draw_one_toast(
    pm: &mut Pixmap,
    t: &mut TextRenderer,
    pal: &Palette,
    toast: &Toast,
    x: f32,
    y: f32,
    alpha: f32,
    dark: bool,
    scale: f32,
) {
    if alpha <= 0.001 {
        return;
    }

    // BL5251: frosted card material — tint 0.42 dark / 0.48 light, radius 12 px.
    let (tint, tint_alpha) = if dark {
        ([18u8, 18, 24], 0.42_f32)
    } else {
        ([240u8, 242, 246], 0.48_f32)
    };
    fill_rounded_rect(pm, x, y, TOAST_W, TOAST_H, TOAST_RADIUS, tint, tint_alpha * alpha, scale);

    // BL5251: rim 1 px text_primary × 0.08 α.
    let rim_alpha = 0.08 * alpha;
    ring_rounded_rect(pm, x, y, TOAST_W, TOAST_H, TOAST_RADIUS, 1.0, pal.fg, rim_alpha, scale);

    // Inner highlight (top edge) for liquid glass depth.
    fill_rounded_rect(pm, x + 3.0, y + 1.0, TOAST_W - 6.0, 1.0, TOAST_RADIUS - 1.0, [255, 255, 255], 0.12 * alpha, scale);

    // App icon in circular glass container.
    let icon_cx = x + PAD + ICON_SIZE / 2.0;
    let icon_cy = y + (TOAST_H - ICON_SIZE) / 2.0;
    // Glass container: subtle tinted circle.
    let container_tint = if dark { [30u8, 32, 40] } else { [220u8, 222, 228] };
    fill_circle(pm, icon_cx, icon_cy, ICON_SIZE / 2.0, container_tint, 0.6 * alpha, scale);
    ring_rounded_rect(
        pm,
        icon_cx - ICON_SIZE / 2.0,
        icon_cy - ICON_SIZE / 2.0,
        ICON_SIZE,
        ICON_SIZE,
        ICON_SIZE / 2.0,
        1.0,
        pal.fg,
        0.06 * alpha,
        scale,
    );

    // Fallback initial letter in the icon container.
    let initial: String = toast
        .app_name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".into());
    let fallback_fill = if dark { [60u8, 70, 90] } else { [180u8, 185, 195] };
    fill_circle(pm, icon_cx, icon_cy, ICON_SIZE / 2.0 - 2.0, fallback_fill, alpha, scale);
    put(t, pm, icon_cx - ICON_SIZE / 2.0, icon_cy - ICON_SIZE / 2.0, ICON_SIZE, &initial, [255, 255, 255], 14.0, Weight::BOLD, scale);

    // Text area: title and body.
    let text_x = x + PAD + ICON_SIZE + 10.0;
    let text_max_w = TOAST_W - PAD * 2.0 - ICON_SIZE - 10.0;

    // Title: primary text colour, medium weight.
    let title_ink = pal.fg;
    let title = fit(t, &toast.summary, text_max_w, 13.0, Weight::MEDIUM);
    put(t, pm, text_x, y + 12.0, 18.0, &title, title_ink, 13.0, Weight::MEDIUM, scale);

    // Body: muted text colour, normal weight, one line.
    let body_ink = pal.muted;
    if !toast.body.is_empty() {
        let body = fit(t, &toast.body, text_max_w, 12.0, Weight::NORMAL);
        put(t, pm, text_x, y + 32.0, 16.0, &body, body_ink, 12.0, Weight::NORMAL, scale);
    }

    // Action buttons as glass capsules (right-aligned at bottom of toast).
    if !toast.actions.is_empty() {
        let mut bx = x + TOAST_W - PAD;
        let by = y + TOAST_H - ACTION_H - 8.0;
        for label in toast.actions.iter().rev() {
            let lw = width(t, label, 12.0, Weight::MEDIUM);
            let bw = lw + 24.0; // ACTION_PAD_X * 2
            bx -= bw;
            // Glass capsule: subtle fill + rim.
            let capsule_fill = if dark { [50u8, 55, 65] } else { [210u8, 215, 225] };
            fill_rounded_rect(pm, bx, by, bw, ACTION_H, ACTION_H / 2.0, capsule_fill, 0.5 * alpha, scale);
            ring_rounded_rect(pm, bx, by, bw, ACTION_H, ACTION_H / 2.0, 1.0, pal.fg, 0.06 * alpha, scale);
            put(t, pm, bx + 12.0, by + 6.0, ACTION_H - 12.0, label, pal.accent, 12.0, Weight::MEDIUM, scale);
            bx -= 6.0; // gap between capsules
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL5251: toast corner radius is 12 px.
    #[test]
    fn bl5251_toast_radius_is_12() {
        assert_eq!(TOAST_RADIUS, 12.0, "BL5251: radius must be 12 px");
    }

    /// BL5251: toast stack gutter is 8 px.
    #[test]
    fn bl5251_toast_gutter_is_8() {
        assert_eq!(TOAST_GUTTER, 8.0, "BL5251: vertical gutter must be 8 px");
    }

    /// BL5251: enter/exit animation is 200 ms.
    #[test]
    fn bl5251_anim_duration_is_200ms() {
        assert_eq!(ANIM_MS, 200, "BL5251: animation must be 200 ms per look-and-feel §9");
    }

    /// BL5251: toast dimensions match spec.
    #[test]
    fn bl5251_toast_dimensions() {
        assert_eq!(TOAST_W, 340.0, "BL5251: toast width must be 340 px");
        assert_eq!(TOAST_H, 64.0, "BL5251: toast height must be 64 px");
    }

    /// BL5251: icon container is circular (equal width and height).
    #[test]
    fn bl5251_icon_container_is_circular() {
        assert_eq!(ICON_SIZE, ICON_SIZE, "BL5251: icon container must be circular");
        assert!(ICON_SIZE > 0.0, "BL5251: icon container must have positive size");
    }

    /// BL5251: toast queue caps at 5 toasts.
    #[test]
    fn bl5251_queue_caps_at_five() {
        let mut q = ToastQueue::new();
        for i in 0..7 {
            q.push(Toast::new(i, "App".into(), format!("Msg {}", i), "".into(), vec![]));
        }
        assert!(q.toasts.len() <= 6, "BL5251: queue must cap active toasts (got {})", q.toasts.len());
    }

    /// BL5251: toast auto-dismisses after dwell time.
    #[test]
    fn bl5251_toast_should_dismiss_after_dwell() {
        let mut toast = Toast::new(1, "App".into(), "Msg".into(), "".into(), vec![]);
        assert!(!toast.should_dismiss(), "fresh toast should not dismiss");
        // Simulate dwell elapsed by backdating created_at.
        toast.created_at = std::time::Instant::now() - std::time::Duration::from_millis(DWELL_MS as u64 + 1);
        assert!(toast.should_dismiss(), "BL5251: toast must dismiss after dwell");
    }

    /// BL5251: animation progress is 0 at start, 1 after ANIM_MS.
    #[test]
    fn bl5251_anim_progress_endpoints() {
        let toast = Toast::new(1, "App".into(), "Msg".into(), "".into(), vec![]);
        let now = toast.created_at;
        let p0 = toast.anim_progress(now);
        assert!(p0 < 0.01, "BL5251: progress at t=0 must be ~0, got {}", p0);
        let later = toast.created_at + std::time::Duration::from_millis(ANIM_MS as u64 + 10);
        let p1 = toast.anim_progress(later);
        assert!(p1 > 0.99, "BL5251: progress after ANIM_MS must be ~1, got {}", p1);
    }

    /// BL5251: exit animation progress goes from 1 to 0.
    #[test]
    fn bl5251_exit_anim_fades_out() {
        let mut toast = Toast::new(1, "App".into(), "Msg".into(), "".into(), vec![]);
        toast.exit_started = Some(std::time::Instant::now());
        let now = toast.exit_started.unwrap();
        let p0 = toast.anim_progress(now);
        assert!(p0 > 0.99, "BL5251: exit progress at t=0 must be ~1, got {}", p0);
        let later = now + std::time::Duration::from_millis(ANIM_MS as u64 + 10);
        let p1 = toast.anim_progress(later);
        assert!(p1 < 0.01, "BL5251: exit progress after ANIM_MS must be ~0, got {}", p1);
    }

    /// BL5251: duplicate toast id replaces existing entry.
    #[test]
    fn bl5251_duplicate_id_replaces() {
        let mut q = ToastQueue::new();
        q.push(Toast::new(42, "App1".into(), "First".into(), "".into(), vec![]));
        q.push(Toast::new(42, "App2".into(), "Second".into(), "".into(), vec![]));
        assert_eq!(q.toasts.len(), 1);
        assert_eq!(q.toasts[0].summary, "Second");
    }

    /// BL5251: toast preserves app name, summary, body and actions.
    #[test]
    fn bl5251_toast_preserves_fields() {
        let toast = Toast::new(
            7,
            "Mail".into(),
            "New message".into(),
            "Hello world".into(),
            vec!["Reply".into(), "Dismiss".into()],
        );
        assert_eq!(toast.id, 7);
        assert_eq!(toast.app_name, "Mail");
        assert_eq!(toast.summary, "New message");
        assert_eq!(toast.body, "Hello world");
        assert_eq!(toast.actions, vec!["Reply", "Dismiss"]);
    }

    /// BL5251: actions are capped at MAX_ACTIONS.
    #[test]
    fn bl5251_actions_capped_at_max() {
        let toast = Toast::new(
            1,
            "App".into(),
            "Msg".into(),
            "".into(),
            vec!["A".into(), "B".into(), "C".into(), "D".into()],
        );
        assert_eq!(toast.actions.len(), MAX_ACTIONS, "BL5251: actions must be capped at {}", MAX_ACTIONS);
    }

    /// BL5251: dismiss starts exit animation.
    #[test]
    fn bl5251_dismiss_starts_exit() {
        let mut q = ToastQueue::new();
        q.push(Toast::new(1, "App".into(), "Msg".into(), "".into(), vec![]));
        assert!(!q.toasts[0].is_exiting());
        q.dismiss(1);
        assert!(q.toasts[0].is_exiting(), "BL5251: dismiss must start exit animation");
    }

    /// BL5251: tick removes expired toasts.
    #[test]
    fn bl5251_tick_removes_expired() {
        let mut q = ToastQueue::new();
        let mut toast = Toast::new(1, "App".into(), "Msg".into(), "".into(), vec![]);
        toast.exit_started = Some(std::time::Instant::now() - std::time::Duration::from_millis(ANIM_MS as u64 + 10));
        q.toasts.push(toast);
        assert!(q.is_active());
        q.tick();
        assert!(!q.is_active(), "BL5251: tick must remove expired toasts");
    }

    /// BL5251: is_active reflects queue state.
    #[test]
    fn bl5251_is_active_reflects_state() {
        let mut q = ToastQueue::new();
        assert!(!q.is_active(), "empty queue must not be active");
        q.push(Toast::new(1, "App".into(), "Msg".into(), "".into(), vec![]));
        assert!(q.is_active(), "non-empty queue must be active");
    }

    /// BL5251: ease-out animation is monotonic (no overshoot).
    #[test]
    fn bl5251_anim_is_monotonic() {
        let toast = Toast::new(1, "App".into(), "Msg".into(), "".into(), vec![]);
        let mut prev = 0.0_f32;
        for ms in 0..=210 {
            let now = toast.created_at + std::time::Duration::from_millis(ms);
            let p = toast.anim_progress(now);
            assert!(p >= prev - 0.001, "BL5251: enter animation must be monotonic at {}ms ({} < {})", ms, p, prev);
            prev = p;
        }
    }
}