//! BL3203: First-login onboarding tour introducing core shell features in 5 steps
//! with skip option. Spotlight overlay with dimmed background (`under` material
//! heavy blur per fluid.md §11.1), cutout around highlighted element with 4 px
//! `accent` border radius `md`; tooltip card 320 px wide anchored to cutout,
//! `material.popover` e3; step indicator (1/5) in `caption` 12/16 `text_muted`
//! top-left of card; Next/Skip buttons bottom-right. Steps: 1) Top bar (clock,
//! status), 2) Launcher (Super key), 3) Workspace switcher, 4) Notification panel,
//! 5) Settings. Tour state persisted in dconf; resetting via Settings > About >
//! Reset Onboarding. Motion: spotlight cutout moves between elements with
//! `geometry.standard` (response 0.35, damping 0.86) per fluid.md Appendix B;
//! tooltip follows at same pace.

use std::time::{Duration, Instant};

/// Number of tour steps.
pub const STEP_COUNT: usize = 5;

/// Tooltip card width in logical pixels.
pub const TOOLTIP_W: u32 = 320;

/// Tooltip card padding.
pub const TOOLTIP_PAD: u32 = 16;

/// Spotlight cutout border width.
pub const CUTOUT_BORDER: u32 = 4;

/// Spotlight cutout corner radius (md = 10 px).
pub const CUTOUT_RADIUS: u32 = 10;

/// Button height.
pub const BTN_H: u32 = 32;

/// Button corner radius (md = 10 px).
pub const BTN_RADIUS: u32 = 10;

/// Gap between Next and Skip buttons.
pub const BTN_GAP: u32 = 12;

/// Dconf schema for tour persistence.
const DCONF_SCHEMA: &str = "org.sankasi.onboarding";
const DCONF_KEY: &str = "tour-completed";

/// Marker file fallback when dconf unavailable.
fn marker_path() -> std::path::PathBuf {
    std::path::PathBuf::from(
        std::env::var_os("HOME").unwrap_or_else(|| "/root".into()),
    )
    .join(".config/sankasi/onboarding-tour-completed")
}

/// Check if the onboarding tour has been completed (persisted).
pub fn is_tour_completed() -> bool {
    match std::process::Command::new("gsettings")
        .args(["get", DCONF_SCHEMA, DCONF_KEY])
        .output()
    {
        Ok(out) if out.status.success() => {
            let val = String::from_utf8_lossy(&out.stdout);
            val.trim() == "true"
        }
        _ => marker_path().exists(),
    }
}

/// Persist tour completion to dconf (and marker file fallback).
pub fn persist_tour_completed() {
    let _ = std::process::Command::new("gsettings")
        .args(["set", DCONF_SCHEMA, DCONF_KEY, "true"])
        .status();
    let path = marker_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, b"1");
}

/// Reset tour completion (re-enables tour for next login).
pub fn reset_tour() {
    let _ = std::process::Command::new("gsettings")
        .args(["reset", DCONF_SCHEMA, DCONF_KEY])
        .status();
    let _ = std::fs::remove_file(marker_path());
}

/// Step descriptions and titles for the 5-step tour.
pub const STEPS: &[(&str, &str)] = &[
    ("Top Bar", "The top bar shows the clock, system status, and quick settings. Click it to open the calendar and notifications."),
    ("Launcher", "Press Super (Windows key) to open the Activities overview and launch apps. You can also type to search."),
    ("Workspace Switcher", "Switch between workspaces to organise your apps. Drag windows between workspaces or use Super+Page Up/Down."),
    ("Notification Panel", "Click the notification icon or press Super+N to see alerts and messages from your apps."),
    ("Settings", "Open Settings to customise your desktop, display, sound, network, and accessibility options."),
];

/// Spring-animated position for the spotlight cutout.
#[derive(Clone, Debug)]
struct SpringPos {
    current: f64,
    target: f64,
    velocity: f64,
}

impl SpringPos {
    fn new(initial: f64) -> Self {
        Self { current: initial, target: initial, velocity: 0.0 }
    }

    fn set_target(&mut self, target: f64) {
        self.target = target;
    }

    /// Advance one frame using geometry.standard spring (response 0.35, damping 0.86).
    fn tick(&mut self, dt: f64) {
        // geometry.standard: response 0.35, damping 0.86
        // Convert to spring constants: stiffness = (2π/response)², damping_ratio = damping
        let response = 0.35;
        let damping_ratio = 0.86;
        let omega = 2.0 * std::f64::consts::PI / response;
        let stiffness = omega * omega;
        let damping = 2.0 * damping_ratio * omega;

        let displacement = self.current - self.target;
        let spring_force = -stiffness * displacement;
        let damping_force = -damping * self.velocity;
        let acceleration = spring_force + damping_force;

        self.velocity += acceleration * dt;
        self.current += self.velocity * dt;

        // Snap to rest when close enough.
        if displacement.abs() < 0.5 && self.velocity.abs() < 0.5 {
            self.current = self.target;
            self.velocity = 0.0;
        }
    }

    fn at_rest(&self) -> bool {
        (self.current - self.target).abs() < 0.5 && self.velocity.abs() < 0.5
    }
}

/// State for the onboarding tour.
#[derive(Debug, Clone)]
pub struct OnboardingTour {
    /// Whether the tour is currently active.
    pub active: bool,
    /// Current step index (0-based).
    pub step: usize,
    /// When the tour was started (for animation timing).
    pub started_at: Option<Instant>,
    /// Last frame time for delta-time calculation.
    pub last_tick: Option<Instant>,
    /// Animated spotlight X position.
    spot_x: SpringPos,
    /// Animated spotlight Y position.
    spot_y: SpringPos,
    /// Animated spotlight width.
    spot_w: SpringPos,
    /// Animated spotlight height.
    spot_h: SpringPos,
}

impl Default for OnboardingTour {
    fn default() -> Self {
        Self {
            active: false,
            step: 0,
            started_at: None,
            last_tick: None,
            spot_x: SpringPos::new(0.0),
            spot_y: SpringPos::new(0.0),
            spot_w: SpringPos::new(100.0),
            spot_h: SpringPos::new(40.0),
        }
    }
}

impl OnboardingTour {
    /// Start the tour if it hasn't been completed.
    pub fn start_if_needed(&mut self, output_w: u32, output_h: u32) {
        if !is_tour_completed() && !self.active {
            self.active = true;
            self.step = 0;
            self.started_at = Some(Instant::now());
            self.last_tick = Some(Instant::now());
            // Initialise spotlight to first step's target rect.
            let (tx, ty, tw, th) = step_target_rect(0, output_w, output_h);
            self.spot_x = SpringPos::new(tx as f64);
            self.spot_y = SpringPos::new(ty as f64);
            self.spot_w = SpringPos::new(tw as f64);
            self.spot_h = SpringPos::new(th as f64);
        }
    }

    /// Advance to the next step. Returns false if the tour is complete.
    pub fn next_step(&mut self, output_w: u32, output_h: u32) -> bool {
        if self.step + 1 >= STEP_COUNT {
            self.complete();
            return false;
        }
        self.step += 1;
        let (tx, ty, tw, th) = step_target_rect(self.step, output_w, output_h);
        self.spot_x.set_target(tx as f64);
        self.spot_y.set_target(ty as f64);
        self.spot_w.set_target(tw as f64);
        self.spot_h.set_target(th as f64);
        true
    }

    /// Skip the tour entirely.
    pub fn skip(&mut self) {
        self.complete();
    }

    /// Mark the tour as completed and deactivate.
    fn complete(&mut self) {
        self.active = false;
        persist_tour_completed();
    }

    /// Tick the spring animation. Returns true if still animating.
    pub fn tick(&mut self) -> bool {
        let now = Instant::now();
        let dt = self.last_tick.map(|t| now.saturating_duration_since(t).as_secs_f64()).unwrap_or(0.016);
        self.last_tick = Some(now);
        // Cap dt to avoid large jumps after suspend/resume.
        let dt = dt.min(0.1);

        self.spot_x.tick(dt);
        self.spot_y.tick(dt);
        self.spot_w.tick(dt);
        self.spot_h.tick(dt);

        !self.spot_x.at_rest() || !self.spot_y.at_rest() || !self.spot_w.at_rest() || !self.spot_h.at_rest()
    }

    /// Current animated spotlight rect (x, y, w, h) in output pixels.
    pub fn spotlight_rect(&self) -> (i32, i32, u32, u32) {
        (
            self.spot_x.current.round() as i32,
            self.spot_y.current.round() as i32,
            self.spot_w.current.round().max(1.0) as u32,
            self.spot_h.current.round().max(1.0) as u32,
        )
    }
}

/// Compute the target rect (x, y, w, h) for a given step on an output of `w` x `h`.
/// These are approximate positions of shell elements.
pub fn step_target_rect(step: usize, output_w: u32, output_h: u32) -> (i32, i32, u32, u32) {
    match step {
        // Step 1: Top bar — full width strip at top, 32 px tall.
        0 => (0, 0, output_w, 32),
        // Step 2: Launcher — centred area where Super opens activities.
        1 => {
            let lw = 200u32.min(output_w / 2);
            let lx = (output_w.saturating_sub(lw)) / 2;
            let ly = output_h / 2 - 100;
            (lx as i32, ly as i32, lw, 200)
        }
        // Step 3: Workspace switcher — right edge thumbnail strip.
        2 => {
            let sw = 60u32;
            let sh = output_h / 3;
            let sx = output_w.saturating_sub(sw + 8);
            let sy = (output_h.saturating_sub(sh)) / 2;
            (sx as i32, sy as i32, sw, sh)
        }
        // Step 4: Notification panel — top-right area.
        3 => {
            let nw = 300u32.min(output_w / 3);
            let nx = output_w.saturating_sub(nw + 8);
            (nx as i32, 36, nw, 200)
        }
        // Step 5: Settings — centre of screen (where Settings app would open).
        4 => {
            let sw = 240u32.min(output_w / 3);
            let sh = 160u32.min(output_h / 3);
            let sx = (output_w.saturating_sub(sw)) / 2;
            let sy = (output_h.saturating_sub(sh)) / 2;
            (sx as i32, sy as i32, sw, sh)
        }
        _ => (0, 0, 100, 40),
    }
}

/// Hit-test actions for the tour overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TourHitAction {
    Next,
    Skip,
}

/// Compute tooltip card position anchored to the spotlight cutout.
/// Returns (x, y, w, h) of the tooltip card in output pixels.
pub fn tooltip_layout(spot_x: i32, spot_y: i32, spot_w: u32, spot_h: u32, output_w: u32, output_h: u32) -> (i32, i32, u32, u32) {
    let tw = TOOLTIP_W.min(output_w.saturating_sub(32));
    // Estimate tooltip height: padding + title + body (3 lines) + buttons + gaps ≈ 160 px.
    let th: u32 = 160;
    // Anchor below the spotlight if there's room, otherwise above.
    let below_y = spot_y + spot_h as i32 + 12;
    let above_y = spot_y - th as i32 - 12;
    let ty = if below_y + th as i32 <= output_h as i32 {
        below_y
    } else if above_y >= 0 {
        above_y
    } else {
        // Fallback: centre vertically.
        (output_h as i32 - th as i32) / 2
    };
    // Centre horizontally relative to spotlight, clamped to output.
    let tx = ((spot_x + spot_w as i32 / 2) - tw as i32 / 2).clamp(16, output_w as i32 - tw as i32 - 16);
    (tx, ty, tw, th)
}

/// Hit-test for Next/Skip buttons within the tooltip card.
pub fn hit_test(
    tooltip_x: i32,
    tooltip_y: i32,
    tooltip_w: u32,
    tooltip_h: u32,
    click_x: f64,
    click_y: f64,
) -> Option<TourHitAction> {
    let fx = click_x - tooltip_x as f64;
    let fy = click_y - tooltip_y as f64;
    if fx < 0.0 || fy < 0.0 || fx > tooltip_w as f64 || fy > tooltip_h as f64 {
        return None;
    }
    // Buttons are at the bottom-right of the tooltip.
    let btn_y = tooltip_h as f64 - BTN_H as f64 - TOOLTIP_PAD as f64;
    let skip_w: f64 = 64.0;
    let next_w: f64 = 80.0;
    let skip_x = tooltip_w as f64 - TOOLTIP_PAD as f64 - skip_w;
    let next_x = skip_x - BTN_GAP as f64 - next_w;

    if fy >= btn_y && fy <= btn_y + BTN_H as f64 {
        if fx >= next_x && fx <= next_x + next_w {
            return Some(TourHitAction::Next);
        }
        if fx >= skip_x && fx <= skip_x + skip_w {
            return Some(TourHitAction::Skip);
        }
    }
    None
}

/// Draw the onboarding tour overlay (spotlight + tooltip).
pub fn draw(pixels: &mut [u8], w: u32, h: u32, tour: &OnboardingTour, dark: bool) {
    if !tour.active {
        return;
    }

    let (sx, sy, sw, sh) = tour.spotlight_rect();

    // Dimmed background overlay (heavy blur simulated as dark semi-transparent fill).
    let under_color: [u8; 3] = if dark { [10, 10, 14] } else { [0, 0, 0] };
    let under_alpha: f32 = 0.70;
    super::blend_rect(pixels, w, h, 0, 0, w as i32, h as i32, under_color, under_alpha);

    // Clear the spotlight cutout area (restore original pixels by drawing transparent).
    // Since we can't un-blend, we draw the surface colour at full opacity over the cutout.
    let surface: [u8; 3] = if dark { [30, 30, 34] } else { [245, 245, 248] };
    super::fill_rect_px(pixels, w, h, (sx.max(0) as u32, sy.max(0) as u32, sw, sh), 0, surface);

    // Accent border around the cutout (4 px).
    let accent: [u8; 3] = if dark { [120, 180, 255] } else { [40, 100, 220] };
    let border = CUTOUT_BORDER as i32;
    // Top edge.
    super::fill_rect_px(pixels, w, h, (sx.max(0) as u32, (sy - border).max(0) as u32, sw + 2 * CUTOUT_BORDER, CUTOUT_BORDER), 0, accent);
    // Bottom edge.
    super::fill_rect_px(pixels, w, h, (sx.max(0) as u32, (sy + sh as i32) as u32, sw + 2 * CUTOUT_BORDER, CUTOUT_BORDER), 0, accent);
    // Left edge.
    super::fill_rect_px(pixels, w, h, ((sx - border).max(0) as u32, sy.max(0) as u32, CUTOUT_BORDER, sh), 0, accent);
    // Right edge.
    super::fill_rect_px(pixels, w, h, ((sx + sw as i32) as u32, sy.max(0) as u32, CUTOUT_BORDER, sh), 0, accent);

    // Tooltip card.
    let (tx, ty, tw, th) = tooltip_layout(sx, sy, sw, sh, w, h);
    let popover: [u8; 3] = if dark { [40, 40, 46] } else { [255, 255, 255] };
    super::blend_rect(pixels, w, h, tx, ty, tw as i32, th as i32, popover, 0.96);

    // Step indicator (1/5) top-left of card.
    let step_text = format!("{}/{}", tour.step + 1, STEP_COUNT);
    let muted: [u8; 4] = if dark { [146, 156, 168, 255] } else { [120, 120, 130, 255] };
    let font_caption = super::inter_font_weight(400.0);
    let caption_size = 12.0;
    super::draw_aa_text(pixels, w, h, (tx + TOOLTIP_PAD as i32) as u32, (ty + TOOLTIP_PAD as i32 + 12) as u32, &step_text, muted, &font_caption, caption_size);

    // Step title.
    let (title, body) = STEPS.get(tour.step).copied().unwrap_or(("Step", "Description"));
    let primary: [u8; 4] = if dark { [230, 230, 235, 255] } else { [30, 30, 35, 255] };
    let font_title = super::inter_font_weight(600.0);
    let title_size = 15.0;
    super::draw_aa_text(pixels, w, h, (tx + TOOLTIP_PAD as i32) as u32, (ty + TOOLTIP_PAD as i32 + 32) as u32, title, primary, &font_title, title_size);

    // Step body (truncated to fit).
    let font_body = super::inter_font_weight(400.0);
    let body_size = 13.0;
    let body_y = ty + TOOLTIP_PAD as i32 + 52;
    // Simple single-line truncation for now.
    let max_chars = (tw as usize - 2 * TOOLTIP_PAD as usize) / 7;
    let body_trunc = if body.len() > max_chars { &body[..max_chars] } else { body };
    super::draw_aa_text(pixels, w, h, (tx + TOOLTIP_PAD as i32) as u32, body_y as u32, body_trunc, primary, &font_body, body_size);

    // Next button (accent fill).
    let next_label = if tour.step + 1 >= STEP_COUNT { "Done" } else { "Next" };
    let next_w: u32 = 80;
    let skip_w: u32 = 64;
    let btn_y = ty + th as i32 - BTN_H as i32 - TOOLTIP_PAD as i32;
    let skip_x = tx + tw as i32 - TOOLTIP_PAD as i32 - skip_w as i32;
    let next_x = skip_x - BTN_GAP as i32 - next_w as i32;

    // Next button.
    super::fill_rect_px(pixels, w, h, (next_x as u32, btn_y as u32, next_w, BTN_H), 0, accent);
    let btn_fg: [u8; 4] = [255, 255, 255, 255];
    let font_btn = super::inter_font_weight(600.0);
    let btn_text_size = 13.0;
    let next_tw = text_width_approx(next_label, btn_text_size);
    super::draw_aa_text(pixels, w, h, (next_x + (next_w as i32 - next_tw as i32) / 2) as u32, (btn_y + 10) as u32, next_label, btn_fg, &font_btn, btn_text_size);

    // Skip button (ghost — border only).
    let skip_border: [u8; 3] = if dark { [100, 100, 110] } else { [180, 180, 190] };
    // Top/bottom/left/right edges.
    super::fill_rect_px(pixels, w, h, (skip_x as u32, btn_y as u32, skip_w, 1), 0, skip_border);
    super::fill_rect_px(pixels, w, h, (skip_x as u32, (btn_y + BTN_H as i32 - 1) as u32, skip_w, 1), 0, skip_border);
    super::fill_rect_px(pixels, w, h, (skip_x as u32, btn_y as u32, 1, BTN_H), 0, skip_border);
    super::fill_rect_px(pixels, w, h, ((skip_x + skip_w as i32 - 1) as u32, btn_y as u32, 1, BTN_H), 0, skip_border);
    let skip_fg: [u8; 4] = primary;
    let skip_tw = text_width_approx("Skip", btn_text_size);
    super::draw_aa_text(pixels, w, h, (skip_x + (skip_w as i32 - skip_tw as i32) / 2) as u32, (btn_y + 10) as u32, "Skip", skip_fg, &font_btn, btn_text_size);
}

/// Approximate text width for centring (monospace-ish estimate).
fn text_width_approx(text: &str, px_size: f32) -> f32 {
    text.len() as f32 * px_size * 0.55
}

#[cfg(test)]
mod bl3203_tests {
    use super::*;

    #[test]
    fn bl3203_tour_has_5_steps() {
        assert_eq!(STEP_COUNT, 5, "BL3203: tour must have exactly 5 steps");
        assert_eq!(STEPS.len(), 5);
    }

    #[test]
    fn bl3203_tooltip_width_is_320() {
        assert_eq!(TOOLTIP_W, 320, "BL3203: tooltip card must be 320 px wide");
    }

    #[test]
    fn bl3203_cutout_border_is_4px_accent() {
        assert_eq!(CUTOUT_BORDER, 4, "BL3203: cutout border must be 4 px");
    }

    #[test]
    fn bl3203_cutout_radius_is_md() {
        assert_eq!(CUTOUT_RADIUS, 10, "BL3203: cutout radius must be md (10 px)");
    }

    #[test]
    fn bl3203_step_target_rects_are_within_output() {
        let w = 1920u32;
        let h = 1080u32;
        for step in 0..STEP_COUNT {
            let (x, y, rw, rh) = step_target_rect(step, w, h);
            assert!(x >= 0, "BL3203: step {} x must be non-negative", step);
            assert!(y >= 0, "BL3203: step {} y must be non-negative", step);
            assert!(x as u32 + rw <= w, "BL3203: step {} must fit within output width", step);
            assert!(y as u32 + rh <= h, "BL3203: step {} must fit within output height", step);
        }
    }

    #[test]
    fn bl3203_tour_default_is_inactive() {
        let tour = OnboardingTour::default();
        assert!(!tour.active);
        assert_eq!(tour.step, 0);
    }

    #[test]
    fn bl3203_next_step_advances_and_wraps() {
        let mut tour = OnboardingTour::default();
        tour.active = true;
        tour.step = 0;
        assert!(tour.next_step(1920, 1080));
        assert_eq!(tour.step, 1);
        // Advance through all remaining steps.
        for expected in 2..STEP_COUNT {
            assert!(tour.next_step(1920, 1080));
            assert_eq!(tour.step, expected);
        }
        // Final next completes the tour.
        assert!(!tour.next_step(1920, 1080));
        assert!(!tour.active);
    }

    #[test]
    fn bl3203_skip_deactivates_tour() {
        let mut tour = OnboardingTour::default();
        tour.active = true;
        tour.skip();
        assert!(!tour.active);
    }

    #[test]
    fn bl3203_spring_pos_converges_to_target() {
        let mut sp = SpringPos::new(0.0);
        sp.set_target(100.0);
        // Simulate 2 seconds at 60 fps.
        for _ in 0..120 {
            sp.tick(1.0 / 60.0);
        }
        assert!((sp.current - 100.0).abs() < 1.0, "BL3203: spring must converge to target, got {}", sp.current);
        assert!(sp.at_rest());
    }

    #[test]
    fn bl3203_hit_test_detects_next_and_skip() {
        let (tx, ty, tw, th) = tooltip_layout(100, 100, 200, 40, 1920, 1080);
        // Next button centre.
        let next_w: f64 = 80.0;
        let skip_w: f64 = 64.0;
        let btn_y = th as f64 - BTN_H as f64 - TOOLTIP_PAD as f64;
        let skip_x = tw as f64 - TOOLTIP_PAD as f64 - skip_w;
        let next_x = skip_x - BTN_GAP as f64 - next_w;

        let hit = hit_test(tx, ty, tw, th, tx as f64 + next_x + next_w / 2.0, ty as f64 + btn_y + BTN_H as f64 / 2.0);
        assert_eq!(hit, Some(TourHitAction::Next));

        let hit = hit_test(tx, ty, tw, th, tx as f64 + skip_x + skip_w / 2.0, ty as f64 + btn_y + BTN_H as f64 / 2.0);
        assert_eq!(hit, Some(TourHitAction::Skip));

        let hit = hit_test(tx, ty, tw, th, 0.0, 0.0);
        assert_eq!(hit, None);
    }

    #[test]
    fn bl3203_tooltip_anchored_below_spotlight_when_room() {
        let (_, ty, _, _) = tooltip_layout(100, 100, 200, 40, 1920, 1080);
        // Tooltip should be below spotlight (y > 100 + 40).
        assert!(ty > 140, "BL3203: tooltip must anchor below spotlight when room available");
    }

    #[test]
    fn bl3203_dconf_schema_and_key_are_correct() {
        assert_eq!(DCONF_SCHEMA, "org.sankasi.onboarding");
        assert_eq!(DCONF_KEY, "tour-completed");
    }
}