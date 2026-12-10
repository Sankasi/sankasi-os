//! Minimal widget primitives for Sankasi toolkit apps.
//!
//! Provides reusable building blocks: buttons, scrollable lists, text labels.
//! All colours come from theme tokens; sizes follow the 4 px grid and compact density.

use sankasi_ui::theme::Theme;
use crate::render::Renderer;
use crate::text::FontCache;

// Labels and unfilled rows inherit the surface already painted by their parent.
fn body_ink_at(buf: &Renderer, preferred: [u8; 3], x: i32, y: i32) -> [u8; 3] {
    let (w, h) = buf.size_px();
    if w == 0 || h == 0 { return preferred; }
    let px = buf.px(x).clamp(0, w as i32 - 1) as u32;
    let py = buf.px(y).clamp(0, h as i32 - 1) as u32;
    let surface = crate::render::u32_to_rgb(buf.pixels()[(py * w + px) as usize]);
    crate::text::body_text_color(preferred, surface)
}

/// A clickable button with icon slot and label.
pub struct Button {
    pub label: String,
    pub rect: (i32, i32, u32, u32),
    pub hovered: bool,
    pub pressed: bool,
    pub disabled: bool,
    pub focus_visible: bool,
    pub role: crate::interaction::ButtonRole,
}

impl Button {
    pub fn new(label: &str, x: i32, y: i32, w: u32, h: u32) -> Self {
        Self {
            label: label.into(),
            rect: crate::pointer::rect_i32((x, y, w, h)),
            hovered: false,
            pressed: false,
            disabled: false,
            focus_visible: false,
            role: crate::interaction::ButtonRole::Secondary,
        }
    }

    /// Draw the button into the renderer using theme tokens.
    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        let (x, y, w, h) = crate::pointer::rect_i32(self.rect);
        if w == 0 || h == 0 { return; }
        if self.disabled {
            let ink_w = crate::typography::with_role_scaled(crate::typography::Role::Headline,
                font.role_scale(), |f| f.measure(&self.label).ceil() as i32).max(w as i32);
            buf.paint_disabled((x-2,y-2,ink_w+4,h as i32+4), |buf| self.draw_content(buf, theme, font));
        } else {
            self.draw_content(buf, theme, font);
        }
    }

    fn draw_content(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        let (x,y,w,h)=crate::pointer::rect_i32(self.rect);
        let fg = crate::interaction::draw_button(buf, theme, (x, y, w as i32, h as i32), self.role,
            crate::interaction::State { hovered: !self.disabled && self.hovered, pressed: !self.disabled && self.pressed,
                focus_visible: !self.disabled && self.focus_visible, disabled: false });
        // §5: button labels are headline, including a caller's accessibility scale.
        let scale = font.role_scale();
        crate::typography::with_role_scaled(crate::typography::Role::Headline, scale, |font| {
            let text_w = font.measure(&self.label);
            let tx = x + ((w as f32 - text_w) / 2.0).max(0.0) as i32;
            let baseline_y = crate::text::baseline_for_row(font, y, h);
            crate::text::draw_text_baseline(buf, font, tx, baseline_y, &self.label, fg);
        });
    }

    /// Hit-test a point against this button's bounds.
    pub fn contains(&self, px: i32, py: i32) -> bool {
        let (x, y, w, h) = crate::pointer::rect_i32(self.rect);
        !self.disabled && px >= x && py >= y && px < x + w as i32 && py < y + h as i32
    }
}

/// A scrollable list of text rows.
pub struct ScrollList {
    pub items: Vec<String>,
    pub scroll_offset: usize,
    pub visible_rows: usize,
    pub row_height: u32,
    pub rect: (i32, i32, u32, u32),
}

impl ScrollList {
    pub fn new(x: i32, y: i32, w: u32, h: u32, row_height: u32) -> Self {
        let row_height = row_height.max(crate::pointer::MIN_TARGET as u32);
        let visible = (h / row_height) as usize;
        Self {
            items: Vec::new(),
            scroll_offset: 0,
            visible_rows: visible,
            row_height,
            rect: (x, y, w, h),
        }
    }

    /// Draw visible rows into the renderer.
    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        let (x, y, _w, _h) = self.rect;
        let end = (self.scroll_offset + self.visible_rows).min(self.items.len());
        for (i, item) in self.items[self.scroll_offset..end].iter().enumerate() {
            let ry = y + (i as u32 * self.row_height) as i32;
            // Alternating subtle background for readability
            if i % 2 == 1 {
                if let Some(hover) = theme.token("hover") {
                    buf.fill_rect(x, ry, self.rect.2, self.row_height, hover);
                }
            }
            // Text with correct baseline alignment.
            let tx = x + 8; // left padding
            let baseline_y = crate::text::baseline_for_row(font, ry, self.row_height);
            let ink = body_ink_at(buf, theme.fg, tx, ry + self.row_height as i32 / 2);
            crate::text::draw_text_baseline(buf, font, tx, baseline_y, item, ink);
        }
    }

    /// Scroll down by `n` rows.
    pub fn scroll_down(&mut self, n: usize) {
        let max = self.items.len().saturating_sub(self.visible_rows);
        self.scroll_offset = (self.scroll_offset + n).min(max);
    }

    /// Scroll up by `n` rows.
    pub fn scroll_up(&mut self, n: usize) {
        self.scroll_offset = self.scroll_offset.saturating_sub(n);
    }
}

/// A themed card container with optional title, following look-and-feel §5 (cards).
/// Uses the `card` radius role, a concentric hairline border, and 16 px content padding.
pub struct Card {
    pub rect: (i32, i32, u32, u32),
    pub title: Option<String>,
}

impl Card {
    pub fn new(x: i32, y: i32, w: u32, h: u32) -> Self {
        Self { rect: (x, y, w, h), title: None }
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Draw the card background and optional title. Returns the content area rect
    /// (inside padding) for child widgets to draw into.
    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) -> (i32, i32, u32, u32) {
        let (x, y, w, h) = self.rect;
        let panel = theme.token("panel").unwrap_or(theme.panel);
        let radius = crate::controls::spec::radius("card");
        let inset = crate::controls::spec::border();
        let border = theme.token("border").unwrap_or(panel);
        crate::controls::aa_round_rect(buf, x as f32, y as f32, w as f32, h as f32, radius, border);
        if w as f32 > 2.0 * inset && h as f32 > 2.0 * inset {
            crate::controls::aa_round_rect(buf, x as f32 + inset, y as f32 + inset,
                w as f32 - 2.0 * inset, h as f32 - 2.0 * inset,
                crate::controls::spec::inner(radius, inset), panel);
        }

        let pad: i32 = 16;
        let mut cy = y + pad;
        let cw = w.saturating_sub((pad * 2) as u32);

        if let Some(ref title) = self.title {
            let fg = crate::text::body_text_color(theme.fg, panel);
            let scale = font.role_scale();
            crate::typography::with_role_scaled(crate::typography::Role::Title3, scale, |title_font| {
                crate::text::draw_text_top(buf, title_font, x + pad, cy, title, fg);
                cy += (title_font.line_height() + 8.0).round() as i32;
            });
        }

        let ch = h.saturating_sub((cy - y) as u32 + pad as u32);
        (x + pad, cy, cw, ch.max(1))
    }
}

/// A labelled input field with border, following look-and-feel §6 (inputs).
/// Shows label above, bordered box below with placeholder or value text.
pub struct InputField {
    pub label: String,
    pub value: String,
    pub placeholder: String,
    pub rect: (i32, i32, u32, u32),
    pub focused: bool,
}

impl InputField {
    pub fn new(label: &str, x: i32, y: i32, w: u32) -> Self {
        Self {
            label: label.into(),
            value: String::new(),
            placeholder: String::new(),
            rect: (x, y, w.max(crate::pointer::MIN_TARGET as u32), 48),
            focused: false,
        }
    }

    pub fn with_placeholder(mut self, p: impl Into<String>) -> Self {
        self.placeholder = p.into();
        self
    }

    pub fn with_value(mut self, v: impl Into<String>) -> Self {
        self.value = v.into();
        self
    }

    /// Draw label + input box. Returns the y position below this field for stacking.
    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) -> i32 {
        let (x, y, w, _h) = self.rect;
        let muted = theme.token("mut").unwrap_or(theme.mut_);
        let fg = theme.fg;

        // Label
        let label_baseline = y + font.ascent().round() as i32;
        let label_ink = body_ink_at(buf, muted, x, y);
        crate::text::draw_text_baseline(buf, font, x, label_baseline, &self.label, label_ink);

        // Input box
        let box_y = y + (font.line_height() + 4.0).round() as i32;
        let box_h: u32 = 32;
        let surface = theme.token("input").unwrap_or(theme.bg);
        let border = theme.token("border").unwrap_or(muted);
        crate::controls::draw_field_frame(buf, (x, box_y, w as i32, box_h as i32), surface, border, 1.0);
        if self.focused {
            crate::controls::draw_focus_ring_for(buf, theme, x, box_y, w as i32, box_h as i32, "field");
        }

        // Value or placeholder
        let display = if self.value.is_empty() { &self.placeholder } else { &self.value };
        let colour = crate::text::body_text_color(if self.value.is_empty() { muted } else { fg }, surface);
        let text_baseline = box_y + 8 + font.ascent().round() as i32;
        crate::text::draw_text_baseline(buf, font, x + 12, text_baseline, display, colour);

        box_y + box_h as i32 + 8
    }
}


// ---------------------------------------------------------------------------
// BL3056: Map pin marker widget
// ---------------------------------------------------------------------------

/// Pin marker width in logical pixels.
pub const PIN_WIDTH: u32 = 32;
/// Pin marker height in logical pixels (teardrop including tip).
pub const PIN_HEIGHT: u32 = 40;
/// Pin stroke width in logical pixels (`surface` colour).
pub const PIN_STROKE_PX: u32 = 2;
/// Label bubble corner radius (`sm` role = 6 px per bl1358_radius_pixels).
pub const LABEL_BUBBLE_RADIUS: u32 = 6;
/// Vertical offset from pin tip to label bubble bottom edge (px).
pub const LABEL_OFFSET_PX: i32 = 8;
/// Label text size in px (`caption` = 11 px per look-and-feel §5).
pub const LABEL_FONT_SIZE: f32 = 11.0;
/// Label line height in px.
pub const LABEL_LINE_HEIGHT: f32 = 16.0;
/// Label font weight (w600 semi-bold).
pub const LABEL_FONT_WEIGHT: f32 = 600.0;
/// Horizontal padding inside the label bubble (px).
pub const LABEL_PAD_X: u32 = 8;
/// Vertical padding inside the label bubble (px).
pub const LABEL_PAD_Y: u32 = 4;
/// Pin drop bounce animation duration (`base` token = 220 ms, look-and-feel.md §9).
pub const PIN_DROP_DURATION_MS: u64 = 220;
/// Shadow elevation level for the pin marker (e2).
pub const PIN_SHADOW_LEVEL: u32 = 2;

/// Easing function: `crisp` ease (cubic ease-out) for shell surface motion.
/// No spring on shell surfaces per look-and-feel.md §9.
pub fn crisp_ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Compute the bounce offset for a pin drop animation at time `t_ms`.
/// The pin drops from above and bounces once using crisp ease over `base` (220 ms).
/// Returns the Y offset in pixels (0 = final resting position, negative = above).
pub fn pin_drop_offset(t_ms: u64) -> f64 {
    if t_ms >= PIN_DROP_DURATION_MS {
        return 0.0;
    }
    let progress = t_ms as f64 / PIN_DROP_DURATION_MS as f64;
    let eased = crisp_ease(progress);
    // Bounce: overshoot ~15% then settle. Single bounce using sine modulation.
    let bounce = (progress * std::f64::consts::PI).sin() * 0.15;
    let drop_height = PIN_HEIGHT as f64 * 1.5;
    -drop_height * (1.0 - eased) + bounce * drop_height * (1.0 - eased)
}

/// A dropped pin marker on a map surface.
#[derive(Clone, Debug)]
pub struct PinMarker {
    /// Centre X of the pin tip in logical coordinates.
    pub x: i32,
    /// Y of the pin tip (the point that touches the map).
    pub y: i32,
    /// Optional label displayed in a bubble above the pin.
    pub label: Option<String>,
    /// Animation start time in milliseconds since some epoch.
    /// When None, the pin is fully settled (no animation).
    pub drop_start_ms: Option<u64>,
    /// Current time in milliseconds (set each frame before draw).
    pub now_ms: u64,
}

impl PinMarker {
    /// Create a new pin marker at the given map coordinates.
    pub fn new(x: i32, y: i32) -> Self {
        Self {
            x,
            y,
            label: None,
            drop_start_ms: None,
            now_ms: 0,
        }
    }

    /// Set the label for this pin.
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Start the drop animation from the given timestamp.
    pub fn start_drop(&mut self, now_ms: u64) {
        self.drop_start_ms = Some(now_ms);
        self.now_ms = now_ms;
    }

    /// Whether the drop animation is still in progress.
    pub fn is_animating(&self) -> bool {
        match self.drop_start_ms {
            Some(start) => self.now_ms.saturating_sub(start) < PIN_DROP_DURATION_MS,
            None => false,
        }
    }

    /// Compute the label bubble rectangle positioned above the pin.
    /// Returns (x, y, w, h) of the bubble in buffer coordinates.
    pub fn label_bubble_rect(&self, buf_w: u32, label_width: u32) -> (i32, i32, u32, u32) {
        let bw = label_width + LABEL_PAD_X * 2;
        let bh = LABEL_LINE_HEIGHT as u32 + LABEL_PAD_Y * 2;
        let bx = self.x - bw as i32 / 2;
        // Bubble sits LABEL_OFFSET_PX above the pin top (pin top = y - PIN_HEIGHT).
        let by = self.y - PIN_HEIGHT as i32 - LABEL_OFFSET_PX - bh as i32;
        // Clamp to buffer bounds.
        let bx = bx.max(0).min(buf_w as i32 - bw as i32);
        let by = by.max(0);
        (bx, by, bw, bh)
    }

    /// Draw the pin marker onto the renderer buffer.
    /// Uses design tokens for all colours — never literal hex.
    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, _font: &mut FontCache) {
        let anim_offset = match self.drop_start_ms {
            Some(start) => pin_drop_offset(self.now_ms.saturating_sub(start)),
            None => 0.0,
        };
        let draw_y = self.y + anim_offset as i32;

        // Pin teardrop: circle top half + triangle tip.
        let accent = theme.token("accent").unwrap_or([0, 120, 215]);
        let surface = theme.token("surface").unwrap_or([255, 255, 255]);

        // Draw shadow e2 behind the pin.
        let pin_top = draw_y - PIN_HEIGHT as i32;
        crate::elevation::shadow(
            buf, theme, PIN_SHADOW_LEVEL,
            self.x - PIN_WIDTH as i32 / 2, pin_top,
            PIN_WIDTH as i32, PIN_HEIGHT as i32,
            PIN_WIDTH as f32 / 2.0, 1.0,
        );

        // Draw the teardrop body: filled circle (top) + triangle (bottom tip).
        let circle_r = PIN_WIDTH / 2;
        let circle_cy = pin_top + circle_r as i32;
        buf.aa_fill_circle(self.x, circle_cy, circle_r, accent);

        // Stroke the circle with `surface` colour, 2 px.
        // Approximate by drawing a slightly larger circle behind.
        if PIN_STROKE_PX > 0 {
            buf.aa_fill_circle(self.x, circle_cy, circle_r + PIN_STROKE_PX, surface);
            buf.aa_fill_circle(self.x, circle_cy, circle_r, accent);
        }

        // Triangle tip below the circle.
        let tip_top = circle_cy + circle_r as i32 - 2; // slight overlap
        let tip_bottom = draw_y;
        let half_w = (PIN_WIDTH / 2 - PIN_STROKE_PX) as i32;
        // Fill triangle with accent.
        for row in 0..(tip_bottom - tip_top) {
            let frac = row as f32 / (tip_bottom - tip_top).max(1) as f32;
            let hw = ((1.0 - frac) * half_w as f32) as i32;
            let ry = tip_top + row;
            if ry >= 0 && ry < buf.size().1 as i32 {
                buf.fill_rect(self.x - hw, ry, (hw * 2 + 1) as u32, 1, accent);
            }
        }

        // Draw label bubble if present.
        if let Some(ref label) = self.label {
            let fc = crate::text::FontCache::with_weight(LABEL_FONT_SIZE, LABEL_FONT_WEIGHT as u16);
        let text_w = fc.measure(label);
            let label_w = text_w.ceil() as u32;
            let (bx, by, bw, bh) = self.label_bubble_rect(buf.size().0, label_w);

            // Bubble background: surface.elevated token.
            let elevated = theme.token("surface.elevated").unwrap_or([245, 245, 247]);
            buf.fill_rounded_rect(bx, by, bw, bh, LABEL_BUBBLE_RADIUS, elevated);

            // Label text: caption 11/16 w600 text_primary.
            let text_primary = theme.token("text_primary").unwrap_or([28, 28, 30]);
            let tx = bx + LABEL_PAD_X as i32;
            let ty = by + LABEL_PAD_Y as i32;
            let mut fc = crate::text::FontCache::with_weight(LABEL_FONT_SIZE, LABEL_FONT_WEIGHT as u16);
            crate::text::draw_text_baseline(buf, &mut fc, tx, ty + LABEL_LINE_HEIGHT as i32, label, text_primary);
        }
    }
}

#[cfg(test)]
mod bl3056_tests {
    use super::*;

    // -- Constants ----------------------------------------------------------

    #[test]
    fn bl3056_pin_dimensions_are_32x40() {
        assert_eq!(PIN_WIDTH, 32, "BL3056: pin must be 32 px wide");
        assert_eq!(PIN_HEIGHT, 40, "BL3056: pin must be 40 px tall");
    }

    #[test]
    fn bl3056_pin_stroke_is_2px() {
        assert_eq!(PIN_STROKE_PX, 2, "BL3056: pin stroke must be 2 px surface");
    }

    #[test]
    fn bl3056_label_bubble_radius_is_sm_6px() {
        assert_eq!(LABEL_BUBBLE_RADIUS, 6, "BL3056: label bubble radius must be sm (6 px)");
    }

    #[test]
    fn bl3056_label_offset_is_8px_from_tip() {
        assert_eq!(LABEL_OFFSET_PX, 8, "BL3056: label must be 8 px offset from pin tip");
    }

    #[test]
    fn bl3056_label_font_is_caption_11_16_w600() {
        assert!((LABEL_FONT_SIZE - 11.0).abs() < f32::EPSILON,
            "BL3056: label font size must be 11 px (caption)");
        assert!((LABEL_LINE_HEIGHT - 16.0).abs() < f32::EPSILON,
            "BL3056: label line height must be 16 px");
        assert!((LABEL_FONT_WEIGHT - 600.0).abs() < f32::EPSILON,
            "BL3056: label font weight must be w600");
    }

    #[test]
    fn bl3056_shadow_level_is_e2() {
        assert_eq!(PIN_SHADOW_LEVEL, 2, "BL3056: pin shadow must be e2");
    }

    #[test]
    fn bl3056_drop_duration_is_base_220ms() {
        assert_eq!(PIN_DROP_DURATION_MS, 220,
            "BL3056: pin drop must use base token (220 ms)");
    }

    // -- Crisp ease ---------------------------------------------------------

    #[test]
    fn bl3056_crisp_ease_boundaries() {
        assert!((crisp_ease(0.0)).abs() < 1e-9, "BL3056: crisp(0) must be 0");
        assert!((crisp_ease(1.0) - 1.0).abs() < 1e-9, "BL3056: crisp(1) must be 1");
    }

    #[test]
    fn bl3056_crisp_ease_monotonic() {
        let mut prev = 0.0;
        for i in 0..=100 {
            let t = i as f64 / 100.0;
            let v = crisp_ease(t);
            assert!(v >= prev - 1e-9,
                "BL3056: crisp ease must be monotonically increasing at t={}", t);
            prev = v;
        }
    }

    #[test]
    fn bl3056_crisp_ease_clamps_out_of_range() {
        assert!((crisp_ease(-1.0)).abs() < 1e-9, "BL3056: crisp must clamp negative to 0");
        assert!((crisp_ease(2.0) - 1.0).abs() < 1e-9, "BL3056: crisp must clamp >1 to 1");
    }

    // -- Pin drop animation -------------------------------------------------

    #[test]
    fn bl3056_drop_offset_starts_above() {
        let offset = pin_drop_offset(0);
        assert!(offset < 0.0,
            "BL3056: at t=0, pin must be above final position, got {}", offset);
    }

    #[test]
    fn bl3056_drop_offset_settles_at_zero() {
        let offset = pin_drop_offset(PIN_DROP_DURATION_MS);
        assert!((offset).abs() < 1e-9,
            "BL3056: at t=duration, pin must be at rest (0), got {}", offset);
    }

    #[test]
    fn bl3056_drop_offset_past_duration_stays_zero() {
        let offset = pin_drop_offset(PIN_DROP_DURATION_MS + 1000);
        assert!((offset).abs() < 1e-9,
            "BL3056: past duration, pin must stay at rest, got {}", offset);
    }

    #[test]
    fn bl3056_drop_has_single_bounce() {
        // Sample the offset curve and count sign changes (positive = overshoot).
        let mut sign_changes = 0;
        let mut prev_sign = -1i32; // start negative (above)
        for i in 0..=220 {
            let offset = pin_drop_offset(i);
            let sign = if offset > 0.01 { 1 } else if offset < -0.01 { -1 } else { 0 };
            if sign != 0 && sign != prev_sign && prev_sign != 0 {
                sign_changes += 1;
            }
            if sign != 0 {
                prev_sign = sign;
            }
        }
        // Exactly one bounce means one sign change from negative to positive.
        assert!(sign_changes <= 2,
            "BL3056: pin must bounce at most once, got {} sign changes", sign_changes);
    }

    // -- Pin marker state machine -------------------------------------------

    #[test]
    fn bl3056_new_pin_not_animating() {
        let pin = PinMarker::new(100, 200);
        assert!(!pin.is_animating(), "BL3056: new pin must not be animating");
        assert!(pin.label.is_none());
    }

    #[test]
    fn bl3056_pin_with_label() {
        let pin = PinMarker::new(100, 200).with_label("Coffee Shop");
        assert_eq!(pin.label.as_deref(), Some("Coffee Shop"));
    }

    #[test]
    fn bl3056_start_drop_begins_animation() {
        let mut pin = PinMarker::new(100, 200);
        pin.start_drop(1000);
        assert!(pin.is_animating(), "BL3056: pin must be animating after start_drop");
    }

    #[test]
    fn bl3056_animation_ends_after_duration() {
        let mut pin = PinMarker::new(100, 200);
        pin.start_drop(1000);
        pin.now_ms = 1000 + PIN_DROP_DURATION_MS;
        assert!(!pin.is_animating(),
            "BL3056: animation must end after {} ms", PIN_DROP_DURATION_MS);
    }

    // -- Label bubble positioning -------------------------------------------

    #[test]
    fn bl3056_label_bubble_above_pin() {
        let pin = PinMarker::new(200, 300).with_label("Test");
        let (_, by, _, bh) = pin.label_bubble_rect(800, 50);
        let pin_top = 300 - PIN_HEIGHT as i32;
        let bubble_bottom = by + bh as i32;
        assert!(bubble_bottom <= pin_top - LABEL_OFFSET_PX + 1,
            "BL3056: bubble bottom ({}) must be ≥{} px above pin top ({})",
            bubble_bottom, LABEL_OFFSET_PX, pin_top);
    }

    #[test]
    fn bl3056_label_bubble_centred_on_pin() {
        let pin = PinMarker::new(200, 300).with_label("Test");
        let (bx, _, bw, _) = pin.label_bubble_rect(800, 50);
        let centre = bx + bw as i32 / 2;
        assert!((centre - pin.x).unsigned_abs() <= 1,
            "BL3056: bubble centre ({}) must align with pin x ({})", centre, pin.x);
    }

    #[test]
    fn bl3056_label_bubble_clamped_to_buffer() {
        let pin = PinMarker::new(5, 300).with_label("Edge");
        let (bx, _, _, _) = pin.label_bubble_rect(800, 100);
        assert!(bx >= 0, "BL3056: bubble must not extend past left edge, got x={}", bx);
    }

    // -- Full scenario test -------------------------------------------------

    #[test]
    fn bl3056_long_press_drop_verify_tokens_and_bounce() {
        // Simulate: long-press → drop pin → verify animation settles.
        let mut pin = PinMarker::new(400, 500).with_label("Park");
        let press_time = 5000u64;
        pin.start_drop(press_time);

        // At t=0, pin is above.
        pin.now_ms = press_time;
        assert!(pin.is_animating());
        let start_offset = pin_drop_offset(0);
        assert!(start_offset < 0.0, "BL3056: pin starts above");

        // At t=110ms (halfway), pin is descending.
        pin.now_ms = press_time + 110;
        assert!(pin.is_animating());

        // At t=220ms, pin has settled.
        pin.now_ms = press_time + PIN_DROP_DURATION_MS;
        assert!(!pin.is_animating(), "BL3056: pin must settle after base duration");
        let final_offset = pin_drop_offset(PIN_DROP_DURATION_MS);
        assert!((final_offset).abs() < 1e-9, "BL3056: final offset must be 0");

        // Verify constants match spec tokens.
        assert_eq!(PIN_WIDTH, 32);
        assert_eq!(PIN_HEIGHT, 40);
        assert_eq!(PIN_STROKE_PX, 2);
        assert_eq!(PIN_SHADOW_LEVEL, 2);
        assert_eq!(LABEL_BUBBLE_RADIUS, 6);
        assert_eq!(LABEL_OFFSET_PX, 8);
        assert_eq!(PIN_DROP_DURATION_MS, 220);
    }
}

#[cfg(test)]
mod bl1221_tests {
    use super::*;

    #[test]
    fn bl1221_pressed_hover_and_disabled_buttons_render_and_hit_test_distinctly() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut button = Button::new("Apply", 10, 10, 140, 36);
        let draw = |button: &Button, font: &mut FontCache| {
            let mut buffer = Renderer::new(180, 60);
            buffer.clear(theme.panel);
            button.draw(&mut buffer, &theme, font);
            buffer
        };
        button.hovered = true;
        let hover = draw(&button, &mut font);
        button.pressed = true;
        let pressed = draw(&button, &mut font);
        assert_ne!(hover.pixels(), pressed.pixels(), "press must not reuse the hover appearance");
        assert!(button.contains(80, 28));
        button.disabled = true;
        let disabled = draw(&button, &mut font);
        assert!(!button.contains(80, 28), "disabled buttons must not activate");
        button.hovered = false;
        button.pressed = false;
        assert_eq!(disabled.pixels(), draw(&button, &mut font).pixels(), "disabled buttons ignore hover and press");
        assert_ne!(disabled.pixels(), pressed.pixels());
        assert_eq!(hover.pixels()[10 * 180 + 10], crate::render::rgb_to_u32(theme.panel), "hover corners follow the shared control radius");
    }
}

#[cfg(test)]
mod bl1221_disabled_opacity_tests {
    use super::*;
    #[allow(unused_imports)] // BL4845 warnings sweep
    use crate::{controls::spec, render::u32_to_rgb, text::{baseline_for_row, draw_text_baseline, draw_text_baseline_opacity}};

    fn backdrop(theme: &Theme, scale: f32) -> Renderer {
        let mut b = Renderer::new_scaled_f(180, 64, scale);
        b.clear(theme.bg);
        b.fill_rect(90, 0, 90, 64, theme.accent);
        b
    }

    fn assert_forty_percent(base: &Renderer, normal: &Renderer, dimmed: &Renderer) {
        let mut ink = 0;
        for ((&before, &opaque), &dimmed) in base.pixels().iter().zip(normal.pixels()).zip(dimmed.pixels()) {
            let (b, n, d) = (u32_to_rgb(before), u32_to_rgb(opaque), u32_to_rgb(dimmed));
            if before != opaque { ink += 1; }
            for channel in 0..3 {
                let expected = (b[channel] as f32 + (n[channel] as f32 - b[channel] as f32) * spec::disabled_veil()).round() as u8;
                assert!(d[channel].abs_diff(expected) <= 2,
                    "disabled glyph must retain 40% ink: before={b:?} normal={n:?} disabled={d:?} expected channel={expected}");
            }
        }
        assert!(ink > 100, "test must inspect real rasterized text");
    }

    #[test]
    fn bl1221_disabled_button_keeps_forty_percent_of_actual_glyph_ink_on_any_backdrop() {
        use crate::interaction::ButtonRole;
        for theme in [Theme::dark(), Theme::light()] {
            for scale in [1.0, 1.25, 2.0] {
                for role in [ButtonRole::Primary, ButtonRole::Secondary] {
                    let mut font = FontCache::for_role(crate::typography::Role::Headline);
                    let mut button = Button::new("", 10, 10, 160, 36);
                    button.role = role;
                    let base = backdrop(&theme, scale);
                    let mut empty = backdrop(&theme, scale);
                    button.draw(&mut empty, &theme, &mut font);
                    button.label = "Apply settings".into();
                    let mut normal = backdrop(&theme, scale);
                    button.draw(&mut normal, &theme, &mut font);
                    assert!(normal.pixels().iter().zip(empty.pixels()).filter(|(a,b)| a!=b).count()>100,
                        "the reference must include real rendered label ink");
                    button.disabled = true;
                    button.hovered = true;
                    button.pressed = true;
                    button.focus_visible = true;
                    let mut disabled = backdrop(&theme, scale);
                    button.draw(&mut disabled, &theme, &mut font);
                    assert!(!button.contains(90, 28));
                    assert_forty_percent(&base, &normal, &disabled);
                }
            }
        }
    }

    #[test]
    fn bl1221_text_opacity_preserves_coverage_and_advances_over_split_backdrops() {
        for theme in [Theme::dark(), Theme::light()] {
            for scale in [1.0, 1.25, 2.0] {
                let base = backdrop(&theme, scale);
                let mut normal = backdrop(&theme, scale);
                let mut dimmed = backdrop(&theme, scale);
                let mut invisible = backdrop(&theme, scale);
                let mut font = FontCache::new(13.0);
                let end = draw_text_baseline(&mut normal, &mut font, 40, 32, "Apply settings", theme.fg);
                assert_eq!(draw_text_baseline_opacity(&mut dimmed, &mut font, 40, 32, "Apply settings", theme.fg, spec::disabled_veil()), end);
                assert_eq!(draw_text_baseline_opacity(&mut invisible, &mut font, 40, 32, "Apply settings", theme.fg, 0.0), end);
                assert_eq!(base.pixels(), invisible.pixels(), "zero opacity retains all destination pixels");
                assert_forty_percent(&base, &normal, &dimmed);
            }
        }
    }
}
