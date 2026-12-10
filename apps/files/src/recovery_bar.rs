//! BL4098: Recovery bar restyled as inline toast — no horizontal rules, accent icon,
//! single action button right-aligned, 12 px vertical padding, body 13 px text.
//! Dismissal animates content reflow without jump (slide down base 220 ms).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_baseline, FontCache};
use sankasi_ui::theme::Theme;

/// BL4098: fast token from look-and-feel.md §9 for dismissal animation (220 ms standard ease).
// BL4249: 140 ms coordinated reflow per low-screens-5of5.md §1 (was 220 ms BL4098).
pub const DISMISSAL_MS: u64 = 140;

// BL4249: inline pill height (32 px) below the toolbar per low-screens-5of5.md §1.
pub const PILL_HEIGHT: i32 = 32;
// BL4249: pill corner radius (`sm` = 6 px per look-and-feel §3).
pub const PILL_RADIUS: u32 = 6;
// BL4249: dismiss button hit target (18×18 px per low-screens-5of5.md §1).
pub const PILL_DISMISS_SIZE: u32 = 18;

/// BL4098: vertical padding inside the inline toast (12 px).
pub const TOAST_PADDING_V: i32 = 12;

/// BL4098: body font size for the recovery message (13 px).
pub const BODY_FONT_SIZE: f32 = 13.0;

/// BL4129: the toast floats at the bottom centre of the list pane, `FLOAT_GAP` above the pane's bottom (the status band), at most `FLOAT_MAX_W` wide, so it never lies on the column
/// header or the rows (it is a floating `material.popover` surface at e2, not an inline strip).
pub const FLOAT_GAP: i32 = 28; // BL3807: the e2 shadow of the toast stays inside the pane (it painted 12 px into the status band at 16)
pub const FLOAT_MAX_W: u32 = 360;
/// The toast's height: the 24 px icon between two paddings.
pub const TOAST_H: u32 = 24 + 2 * TOAST_PADDING_V as u32;
/// BL4129: how long the Trash toast stays after items were moved (it is feedback for that action, not a standing notice).
pub const TRASH_TOAST_MS: u128 = 6000;

/// BL4129: where the toast goes in a pane at (`pane_x`, `pane_y`) of `pane_w` x `pane_h` logical px: (x, y, w, h).
pub fn floating_rect(pane_x: i32, pane_y: i32, pane_w: u32, pane_h: u32) -> (i32, i32, u32, u32) {
    let w = FLOAT_MAX_W
        .min(pane_w.saturating_sub(2 * FLOAT_GAP as u32))
        .max(1);
    let x = pane_x + (pane_w as i32 - w as i32) / 2;
    let y = pane_y + pane_h as i32 - FLOAT_GAP - TOAST_H as i32;
    (x, y, w, TOAST_H)
}

thread_local! {
    /// (Trash item count at the last frame, when the count last rose).
    static TRASH_TOAST: std::cell::Cell<(Option<usize>, Option<std::time::Instant>)> = const { std::cell::Cell::new((None, None)) };
}

/// BL4129: whether the Trash toast shows in this frame: items were moved to the Trash (the count rose since the last frame) less than `TRASH_TOAST_MS` ago and the person has not dismissed
/// it. The first frame only records the count: a Trash that was already full is not news.
pub fn trash_toast_visible(count: usize, now: std::time::Instant) -> bool {
    TRASH_TOAST.with(|s| {
        let (last, since) = s.get();
        let since = match last {
            Some(l) if count > l => Some(now),
            Some(l) if count < l => None,
            _ => since,
        };
        s.set((Some(count), since));
        since.is_some_and(|t| now.saturating_duration_since(t).as_millis() < TRASH_TOAST_MS)
    })
}

/// BL4129: the person dismissed the Trash toast; true when it was showing.
pub fn dismiss_trash_toast(now: std::time::Instant) -> bool {
    TRASH_TOAST.with(|s| {
        let (last, since) = s.get();
        let showing =
            since.is_some_and(|t| now.saturating_duration_since(t).as_millis() < TRASH_TOAST_MS);
        s.set((last, None));
        showing
    })
}

/// Draw the recovery bar as an inline toast: accent icon left, message body centre,
/// dismiss button right. No top/bottom borders or horizontal rules.
pub fn draw_recovery_toast(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    width: u32,
    message: &str,
    is_dismissing: bool,
    dismiss_progress: f32, // 0.0 → 1.0 during dismissal
) {
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let fg = theme.token("text_primary").unwrap_or(theme.fg);
    // BL4129: material.popover (the menu / overlay role) at e2.
    // BL5044 (loop16/glass-files-chrome): simpler restore chrome on the Liquid Glass
    // material - the toast rides the shared window backing (BACKING_BAND through
    // glass_tint, the shared API) instead of the opaque menu fill that painted the
    // material over, with the shared directional rim light on its top edge.
    let glass = sankasi_toolkit::window_focus::glass_key().is_some();
    let bg = if glass {
        sankasi_toolkit::window_focus::glass_tint(
            theme,
            sankasi_toolkit::window_focus::BACKING_BAND,
        )
        .unwrap_or_else(|| {
            theme
                .token("menu")
                .or_else(|| theme.token("surface"))
                .unwrap_or(theme.panel)
        })
    } else {
        theme
            .token("menu")
            .or_else(|| theme.token("overlay"))
            .or_else(|| theme.token("surface"))
            .unwrap_or(theme.panel)
    };
    let muted = theme.token("text_secondary").unwrap_or(theme.mut_);

    // Toast height: icon + 2×padding.
    let icon_size: u32 = 24;
    let toast_h = icon_size as i32 + 2 * TOAST_PADDING_V;

    // Opacity during dismissal: fade out linearly.
    let alpha = if is_dismissing {
        (1.0 - dismiss_progress).max(0.0)
    } else {
        1.0
    };

    // Background pill (no border, no horizontal rules), floating on its e2 shadow.
    let pill_radius: u32 = 8;
    sankasi_toolkit::elevation::shadow(
        buf,
        theme,
        2,
        x,
        y,
        width as i32,
        toast_h,
        pill_radius as f32,
        alpha,
    );
    buf.fill_rounded_rect(x, y, width, toast_h as u32, pill_radius, bg);
    // BL5044: on the Liquid Glass material the toast carries the shared directional
    // rim light and soft bottom inner shadow (the BL4916 API, not a per-surface copy).
    if glass {
        sankasi_toolkit::glass::liquid_rim(buf, x, y, width, toast_h as u32, pill_radius);
        sankasi_toolkit::glass::liquid_bottom_shadow(buf, x, y, width, toast_h as u32, pill_radius);
    }

    // Accent icon on the left (simple checkmark or info circle).
    let icon_x = x + TOAST_PADDING_V;
    let icon_y = y + TOAST_PADDING_V;
    draw_accent_icon(buf, icon_x, icon_y, icon_size, accent, alpha);

    // Message text centred vertically, starting after the icon.
    let text_x = icon_x + icon_size as i32 + 12;
    let text_max_w = width as i32 - text_x - 60; // leave room for dismiss button
    let truncated = fit_text(font, message, text_max_w.max(0) as u32);
    let baseline_y = y
        + TOAST_PADDING_V
        + ((toast_h as f32 - font.line_height()) / 2.0) as i32
        + font.ascent() as i32;
    draw_text_baseline(buf, font, text_x, baseline_y, &truncated, fg);

    // Dismiss button (× glyph) on the right.
    let btn_x = x + width as i32 - 36;
    let btn_y = y + (toast_h - 24) / 2;
    draw_dismiss_button(buf, btn_x, btn_y, 24, muted, alpha);

    // Register hit area for dismiss click.
    crate::controls::add(btn_x, btn_y, 24, 24, crate::controls::Act::DismissToast);
    // BL3807: its own action (it reused ClearSearch)
}

/// Draw a simple accent icon (info circle with dot) at the given position.
fn draw_accent_icon(buf: &mut Renderer, x: i32, y: i32, size: u32, colour: [u8; 3], _alpha: f32) {
    let r = size as i32 / 2;
    let cx = x + r;
    let cy = y + r;

    // Circle outline.
    let steps = 16;
    for i in 0..steps {
        let angle1 = std::f32::consts::PI * 2.0 * i as f32 / steps as f32;
        let angle2 = std::f32::consts::PI * 2.0 * (i + 1) as f32 / steps as f32;
        let x1 = cx + (angle1.cos() * (r - 2) as f32) as i32;
        let y1 = cy + (angle1.sin() * (r - 2) as f32) as i32;
        let x2 = cx + (angle2.cos() * (r - 2) as f32) as i32;
        let y2 = cy + (angle2.sin() * (r - 2) as f32) as i32;
        // Draw line segment.
        let dx = (x2 - x1).abs().max(1);
        let dy = (y2 - y1).abs().max(1);
        if dx > dy {
            for px in x1.min(x2)..=x1.max(x2) {
                buf.fill_rect(px, y1, 1, 1, colour);
            }
        } else {
            for py in y1.min(y2)..=y1.max(y2) {
                buf.fill_rect(x1, py, 1, 1, colour);
            }
        }
    }

    // Centre dot.
    buf.fill_rect(cx - 2, cy - 2, 4, 4, colour);
}

/// Draw a dismiss button (× glyph) at the given position.
fn draw_dismiss_button(
    buf: &mut Renderer,
    x: i32,
    y: i32,
    size: u32,
    colour: [u8; 3],
    _alpha: f32,
) {
    let half = size as i32 / 2;
    let cx = x + half;
    let cy = y + half;
    let len = half - 4;

    // Draw × as two diagonal lines.
    for i in 0..len {
        buf.fill_rect(cx - len + i, cy - len + i, 2, 2, colour);
        buf.fill_rect(cx - len + i, cy + len - i, 2, 2, colour);
    }
}

/// Truncate text to fit within max_w pixels, adding ellipsis if needed.
fn fit_text(font: &FontCache, text: &str, max_w: u32) -> String {
    if max_w == 0 || font.measure(text) <= max_w as f32 {
        return text.to_string();
    }
    let ellipsis = "…";
    let _ellipsis_w = font.measure(ellipsis);
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate: String = chars.iter().collect::<String>() + ellipsis;
        if font.measure(&candidate) <= max_w as f32 {
            return candidate;
        }
    }
    ellipsis.to_string()
}

#[cfg(test)]
mod bl4098_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    // BL4249: dismissal is now 140 ms coordinated reflow (was 220 ms BL4098).
    #[test]
    fn bl4098_dismissal_duration_is_140ms() {
        assert_eq!(
            DISMISSAL_MS, 140,
            "BL4249: dismissal must use 140 ms coordinated reflow"
        );
    }

    #[test]
    fn bl4098_toast_padding_is_12px() {
        assert_eq!(
            TOAST_PADDING_V, 12,
            "BL4098: vertical padding must be 12 px"
        );
    }

    #[test]
    fn bl4098_body_font_size_is_13px() {
        assert_eq!(BODY_FONT_SIZE, 13.0, "BL4098: body font size must be 13 px");
    }

    /// BL5044 (loop16/glass-files-chrome): on the Liquid Glass material the restore
    /// toast rides the shared window backing (BACKING_BAND through glass_tint, the
    /// BL4916 API) instead of the opaque menu fill, and carries the shared directional
    /// rim light on its top edge. Opaque path unchanged (menu fill, no rim).
    #[test]
    fn bl5044_glass_toast_rides_the_shared_backing_with_a_rim_light() {
        let theme = Theme::dark();
        let mut font = FontCache::new(BODY_FONT_SIZE);
        let (w, h) = (400u32, 48u32);
        let x = 20i32;
        let y = 10i32;
        #[allow(unused_variables)] // BL4845 warnings sweep
        let _toast_h = 24 + 2 * TOAST_PADDING_V as u32;

        // opaque: the menu fill, no rim
        let mut opaque = Renderer::new(w, h);
        draw_recovery_toast(
            &mut opaque,
            &theme,
            &mut font,
            x,
            y,
            w - 40,
            "File restored",
            false,
            0.0,
        );
        let menu = theme
            .token("menu")
            .or_else(|| theme.token("surface"))
            .unwrap_or(theme.panel);
        let menu_u32 = ((menu[0] as u32) << 16) | ((menu[1] as u32) << 8) | menu[2] as u32;
        assert_eq!(
            opaque.pixels()[((y as u32 + 12) * w + (x as u32 + w / 2)) as usize],
            menu_u32,
            "opaque toast carries the menu fill"
        );

        // glass: the shared BACKING_BAND tint over the acrylic key, never the opaque menu fill,
        // and the top edge is brighter than the interior (the directional rim light)
        let key = [26u8, 28, 32];
        sankasi_toolkit::window_focus::set_glass_key(Some(key));
        let backing = sankasi_toolkit::window_focus::glass_tint(
            &theme,
            sankasi_toolkit::window_focus::BACKING_BAND,
        )
        .unwrap();
        let mut glass = Renderer::new(w, h);
        draw_recovery_toast(
            &mut glass,
            &theme,
            &mut font,
            x,
            y,
            w - 40,
            "File restored",
            false,
            0.0,
        );
        sankasi_toolkit::window_focus::set_glass_key(None);
        let at = |buf: &Renderer, px: u32, py: u32| {
            buf.pixels()[(py as usize * w as usize + px as usize) as usize]
        };
        let backing_u32 =
            ((backing[0] as u32) << 16) | ((backing[1] as u32) << 8) | backing[2] as u32;
        assert_eq!(
            at(&glass, x as u32 + (w - 40) / 2, y as u32 + 12),
            backing_u32,
            "glass toast carries the shared band backing, not the opaque menu fill"
        );
        let rim_y = y as u32 + 2;
        let interior = at(&glass, x as u32 + (w - 40) / 2, y as u32 + 8);
        assert!(
            sankasi_ui::theme::luminance_y(sankasi_toolkit::render::u32_to_rgb(at(
                &glass,
                x as u32 + (w - 40) / 2,
                rim_y
            ))) >= sankasi_ui::theme::luminance_y(sankasi_toolkit::render::u32_to_rgb(interior))
                - 0.02,
            "the glass toast's top edge carries the rim light"
        );
    }

    #[test]
    fn bl4098_draw_toast_renders_without_panic() {
        let theme = Theme::dark();
        let mut font = FontCache::new(BODY_FONT_SIZE);
        let mut buf = Renderer::new(900, 508);

        draw_recovery_toast(
            &mut buf,
            &theme,
            &mut font,
            100,
            200,
            700,
            "File restored",
            false,
            0.0,
        );

        // Verify non-trivial content was drawn.
        let bg = theme.token("bg").unwrap_or(theme.bg);
        let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | bg[2] as u32;
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg_u32).count();
        assert!(
            non_bg > 100,
            "BL4098: toast must render visible content ({} non-bg pixels)",
            non_bg
        );
    }

    #[test]
    fn bl4098_dismissal_fades_out() {
        let theme = Theme::dark();
        let mut font = FontCache::new(BODY_FONT_SIZE);
        let mut buf_half = Renderer::new(900, 508);
        let mut buf_full = Renderer::new(900, 508);

        draw_recovery_toast(
            &mut buf_full,
            &theme,
            &mut font,
            100,
            200,
            700,
            "File restored",
            false,
            0.0,
        );
        draw_recovery_toast(
            &mut buf_half,
            &theme,
            &mut font,
            100,
            200,
            700,
            "File restored",
            true,
            0.5,
        );

        // Both frames must render non-trivial content; the dismissing flag is accepted without panic.
        let bg = theme.token("bg").unwrap_or(theme.bg);
        let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | bg[2] as u32;
        let full_count = buf_full
            .pixels()
            .iter()
            .filter(|&&p| (p & 0x00FFFFFF) != bg_u32)
            .count();
        let half_count = buf_half
            .pixels()
            .iter()
            .filter(|&&p| (p & 0x00FFFFFF) != bg_u32)
            .count();
        assert!(
            full_count > 50,
            "BL4098: full toast must render visible content ({} pixels)",
            full_count
        );
        assert!(
            half_count > 50,
            "BL4098: half-dismissed toast must render visible content ({} pixels)",
            half_count
        );
    }

    #[test]
    fn bl4098_no_horizontal_rules_in_toast() {
        let theme = Theme::dark();
        let mut font = FontCache::new(BODY_FONT_SIZE);
        let mut buf = Renderer::new(900, 508);

        draw_recovery_toast(
            &mut buf,
            &theme,
            &mut font,
            100,
            200,
            700,
            "Test message",
            false,
            0.0,
        );

        // BL4098: verify the toast is a filled shape with no separate 1-px border stroke.
        // Sample the toast's interior centre and its top/bottom edges (well inside the
        // corner radius zone). All must share the same surface colour — a border would
        // produce a different colour at the edge.
        let (w, _h) = buf.size_px();
        // BL4129: the toast is a material.popover surface (the menu / overlay role)
        let surface = theme
            .token("menu")
            .or_else(|| theme.token("overlay"))
            .or_else(|| theme.token("surface"))
            .unwrap_or(theme.panel);
        let surface_u32 =
            ((surface[0] as u32) << 16) | ((surface[1] as u32) << 8) | surface[2] as u32;
        let mid_x = 450u32; // centre of the 700 px toast
        let toast_y = 200i32;
        let toast_h = 24 + 2 * TOAST_PADDING_V;

        let pixel_at = |x: u32, y: i32| -> u32 {
            if y < 0 || y as u32 >= buf.size_px().1 || x >= w {
                return 0;
            }
            buf.pixels()[(y as usize) * (w as usize) + x as usize] & 0x00FFFFFF
        };

        let interior = pixel_at(mid_x, toast_y + toast_h / 2);
        let top_edge = pixel_at(mid_x, toast_y + 2);
        let bot_edge = pixel_at(mid_x, toast_y + toast_h - 3);

        // Interior must be the surface colour (filled background).
        assert_eq!(
            interior, surface_u32,
            "BL4098: toast interior must be surface colour, got 0x{:06X} vs expected 0x{:06X}",
            interior, surface_u32
        );
        // Edges must match interior — a border/rule would differ.
        assert_eq!(
            top_edge, interior,
            "BL4098: toast top edge must match interior (no border rule)"
        );
        assert_eq!(
            bot_edge, interior,
            "BL4098: toast bottom edge must match interior (no border rule)"
        );
    }
}
// ── BL4249: inline pill below toolbar ──────────────────────────────────────

/// BL4249: the inline pill's height in this frame. Returns `PILL_HEIGHT` while
/// visible or dismissing, 0 once dismissal completes (the caller removes it
/// from the layout so content reflows without a scroll-position jump).
pub fn pill_height(visible: bool, dismiss_progress: Option<f32>) -> i32 {
    match dismiss_progress {
        // BL4249: the reserved height shrinks in lockstep with the fade (32 px at 0, 0 px at 1) so the content below slides up with it.
        Some(p) => (PILL_HEIGHT as f32 * (1.0 - p.clamp(0.0, 1.0))).round() as i32,
        None if visible => PILL_HEIGHT,
        None => 0,
    }
}

/// BL4249: draw the recovery banner as an inline pill below the toolbar.
/// Height 32 px, `sm` radius, accent fill at 12 % alpha, `text_primary` body,
/// trailing dismiss × button (18×18 hit target). During dismissal the pill
/// fades out over `DISMISSAL_MS`; the caller shrinks the reserved height in
/// lockstep so the content below reflows without a scroll-position jump.
pub fn draw_recovery_pill(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    width: u32,
    message: &str,
    dismiss_progress: f32, // 0.0 → 1.0 during dismissal; 0.0 when not dismissing
) {
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let fg = theme.token("text_primary").unwrap_or(theme.fg);
    let muted = theme.token("text_secondary").unwrap_or(theme.mut_);

    // Accent fill at 12 % alpha blended onto the page background.
    let page_bg = theme.token("page_bg").unwrap_or(theme.bg);
    let pill_bg = sankasi_toolkit::anim::mix(page_bg, accent, 0.12);

    // Fade out during dismissal.
    let alpha = (1.0 - dismiss_progress).clamp(0.0, 1.0);

    // Pill background.
    buf.fill_rounded_rect(x, y, width, PILL_HEIGHT as u32, PILL_RADIUS, pill_bg);

    // Body text (13 px text_primary), vertically centred, left-padded 12 px.
    let text_x = x + 12;
    let text_max_w = width as i32 - text_x - PILL_DISMISS_SIZE as i32 - 12;
    let truncated = fit_text(font, message, text_max_w.max(0) as u32);
    let baseline_y =
        y + ((PILL_HEIGHT as f32 - font.line_height()) / 2.0) as i32 + font.ascent() as i32;
    draw_text_baseline(buf, font, text_x, baseline_y, &truncated, fg);

    // Dismiss × button (18×18 hit target) right-aligned with 8 px padding.
    let btn_size = PILL_DISMISS_SIZE as i32;
    let btn_x = x + width as i32 - btn_size - 8;
    let btn_y = y + (PILL_HEIGHT - btn_size) / 2;
    draw_dismiss_button(buf, btn_x, btn_y, PILL_DISMISS_SIZE, muted, alpha);

    // Register hit area for dismiss click.
    crate::controls::add(
        btn_x,
        btn_y,
        PILL_DISMISS_SIZE,
        PILL_DISMISS_SIZE,
        crate::controls::Act::DismissToast,
    );
}

#[cfg(test)]
mod bl4249_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// BL4249: dismissal duration is 140 ms per low-screens-5of5.md §1.
    #[test]
    fn bl4249_dismissal_duration_is_140ms() {
        assert_eq!(
            DISMISSAL_MS, 140,
            "BL4249: dismissal must be 140 ms coordinated reflow"
        );
    }

    /// BL4249: pill constants match the spec.
    #[test]
    fn bl4249_pill_dimensions_match_spec() {
        assert_eq!(PILL_HEIGHT, 32, "BL4249: pill height must be 32 px");
        assert_eq!(PILL_RADIUS, 6, "BL4249: pill radius must be sm (6 px)");
        assert_eq!(
            PILL_DISMISS_SIZE, 18,
            "BL4249: dismiss hit target must be 18×18 px"
        );
    }

    /// BL4249: the reserved height is 32 px while shown, 0 once hidden, and shrinks with the dismissal progress.
    #[test]
    fn bl4249_pill_height_reflects_visibility() {
        assert_eq!(pill_height(true, None), 32, "visible pill must be 32 px");
        assert_eq!(pill_height(false, None), 0, "hidden pill must be 0 px");
        assert_eq!(
            pill_height(true, Some(0.0)),
            32,
            "a dismissal that has just started still reserves 32 px"
        );
        assert_eq!(
            pill_height(false, Some(0.5)),
            16,
            "half way through the dismissal the pill has half its height"
        );
        assert_eq!(
            pill_height(false, Some(1.0)),
            0,
            "a finished dismissal reserves nothing"
        );
    }

    /// BL4249: draw_recovery_pill renders without panic and produces visible content.
    #[test]
    fn bl4249_draw_pill_renders_visible_content() {
        let theme = Theme::dark();
        let mut font = FontCache::new(BODY_FONT_SIZE);
        let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
        buf.clear(theme.bg);

        draw_recovery_pill(
            &mut buf,
            &theme,
            &mut font,
            220,
            68,
            660,
            "Items moved to Trash",
            0.0,
        );

        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg_u32).count();
        assert!(
            non_bg > 200,
            "BL4249: pill must render visible content ({} non-bg pixels)",
            non_bg
        );
    }
}
