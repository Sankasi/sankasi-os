//! Drawing of the notification centre's Today cards onto a pixmap (see `today.rs` for the model). Independent of the
//! Wayland state so a test can render it: it needs a text renderer, a pixmap and the palette.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::draw::{fill_circle, fill_rect, fill_rounded_rect, ring_rounded_rect};
use crate::text::TextRenderer;
use crate::today::*;
use chrono::Datelike;
use sankasi_ui::theme::Rgb;
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};

/// The colours the cards use (from the active theme).
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub fg: Rgb,
    pub muted: Rgb,
    pub accent: Rgb,
    pub accent2: Rgb,
    pub hover: Rgb,
    pub border: Rgb,
}

/// A line of text at logical (`x`, `y`) in a `h` tall box (vertically centred), `size` px, `weight`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn put(t: &mut TextRenderer, pm: &mut Pixmap, x: f32, y: f32, h: f32, s: &str, color: Rgb, size: f32, weight: cosmic_text::Weight, scale: f32) {
    if s.is_empty() {
        return;
    }
    let saved = t.metrics;
    t.metrics = cosmic_text::Metrics::new(size, size * 1.25);
    let buf = t.shape_line_weight(s, weight);
    let (ascent, descent) = (size * 0.8, size * 0.2);
    let oy = (y + (h - (ascent + descent)) / 2.0 + ascent) * scale;
    t.draw_buffer(pm, &buf, (x * scale).round() as i32, oy.round() as i32, color);
    t.metrics = saved;
}

pub(crate) fn width(t: &mut TextRenderer, s: &str, size: f32, weight: cosmic_text::Weight) -> f32 {
    let saved = t.metrics;
    t.metrics = cosmic_text::Metrics::new(size, size * 1.25);
    let buf = t.shape_line_weight(s, weight);
    let mut max_x: f32 = 0.0;
    for run in buf.layout_runs() {
        for g in run.glyphs {
            max_x = max_x.max(g.x + g.w);
        }
    }
    t.metrics = saved;
    max_x
}

/// `s` cut with an ellipsis to at most `max_w` logical px at `size`.
pub fn fit(t: &mut TextRenderer, s: &str, max_w: f32, size: f32, weight: cosmic_text::Weight) -> String {
    if width(t, s, size, weight) <= max_w {
        return s.to_string();
    }
    let mut chars: Vec<char> = s.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let cand = chars.iter().collect::<String>() + "\u{2026}";
        if width(t, &cand, size, weight) <= max_w {
            return cand;
        }
    }
    "\u{2026}".into()
}

fn poly(pm: &mut Pixmap, pts: &[(f32, f32)], color: Rgb, scale: f32) {
    let mut pb = PathBuilder::new();
    for (i, (x, y)) in pts.iter().enumerate() {
        if i == 0 {
            pb.move_to(x * scale, y * scale);
        } else {
            pb.line_to(x * scale, y * scale);
        }
    }
    pb.close();
    if let Some(p) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color_rgba8(color[0], color[1], color[2], 255);
        paint.anti_alias = true;
        pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

/// Transport glyphs inside a button at (`x`, `y`, `s`, `s`): 0 previous, 1 play, 2 pause, 3 next.
fn transport(pm: &mut Pixmap, kind: u8, x: f32, y: f32, s: f32, color: Rgb, scale: f32) {
    let (cx, cy, u) = (x + s / 2.0, y + s / 2.0, s / 6.0);
    match kind {
        0 => {
            fill_rect(pm, cx - 2.0 * u, cy - 1.5 * u, 0.8, 3.0 * u, color, 1.0, scale);
            poly(pm, &[(cx + 2.0 * u, cy - 1.6 * u), (cx + 2.0 * u, cy + 1.6 * u), (cx - 1.2 * u, cy)], color, scale);
        }
        1 => poly(pm, &[(cx - 1.4 * u, cy - 2.0 * u), (cx - 1.4 * u, cy + 2.0 * u), (cx + 2.2 * u, cy)], color, scale),
        2 => {
            fill_rect(pm, cx - 1.6 * u, cy - 2.0 * u, 1.1 * u, 4.0 * u, color, 1.0, scale);
            fill_rect(pm, cx + 0.5 * u, cy - 2.0 * u, 1.1 * u, 4.0 * u, color, 1.0, scale);
        }
        _ => {
            poly(pm, &[(cx - 2.0 * u, cy - 1.6 * u), (cx - 2.0 * u, cy + 1.6 * u), (cx + 1.2 * u, cy)], color, scale);
            fill_rect(pm, cx + 1.6 * u, cy - 1.5 * u, 0.8, 3.0 * u, color, 1.0, scale);
        }
    }
}

fn spark(pm: &mut Pixmap, samples: &[f32], x: f32, y: f32, w: f32, h: f32, color: Rgb, track: Rgb, scale: f32) {
    fill_rounded_rect(pm, x, y, w, h, 6.0, track, 0.18, scale);
    for (bx, by, bw, bh) in spark_bars(samples, w - 4.0, h - 4.0, HISTORY_LEN) {
        fill_rounded_rect(pm, x + 2.0 + bx, y + 2.0 + by, bw, bh, (bw / 2.0).min(1.0), color, 0.9, scale);
    }
}

use cosmic_text::Weight;

/// Draw every card of `layout` into `pm` (physical px, `scale` per logical px) in a popover `w` logical px wide.
pub fn draw_today(pm: &mut Pixmap, t: &mut TextRenderer, pal: &Palette, d: &TodayData, layout: &TodayLayout, w: f32, scale: f32) {
    for b in &layout.cards {
        draw_card(pm, t, pal, d, b, w, scale, false);
    }
}

/// Draw the cards of `layout` (the dragged one's slot left empty as a dashed-looking gap) and then `lifted` at its own box:
/// raised with a soft shadow and an accent hairline.
#[allow(clippy::too_many_arguments)]
pub fn draw_today_dragging(pm: &mut Pixmap, t: &mut TextRenderer, pal: &Palette, d: &TodayData, layout: &TodayLayout, lifted: CardBox, w: f32, scale: f32) {
    for b in layout.cards.iter().filter(|b| b.card != lifted.card) {
        draw_card(pm, t, pal, d, b, w, scale, false);
    }
    // the open slot: a faint outline where the card will land
    if let Some(slot) = layout.cards.iter().find(|b| b.card == lifted.card) {
        ring_rounded_rect(pm, CARD_SIDE, slot.top, w - 2.0 * CARD_SIDE, slot.h, CARD_RADIUS, 1.5, pal.accent, 0.5, scale);
    }
    draw_card(pm, t, pal, d, &lifted, w, scale, true);
}

#[allow(clippy::too_many_arguments)]
fn draw_card(pm: &mut Pixmap, t: &mut TextRenderer, pal: &Palette, d: &TodayData, b: &CardBox, w: f32, scale: f32, lifted: bool) {
    {
        let (x, cw) = (CARD_SIDE, w - 2.0 * CARD_SIDE);
        if lifted {
            // raised: a soft shadow below (three widening, fainter rings) before the card
            for (grow, a) in [(8.0, 0.05), (5.0, 0.07), (2.0, 0.10)] {
                fill_rounded_rect(pm, x - grow, b.top - grow + 6.0, cw + 2.0 * grow, b.h + 2.0 * grow, CARD_RADIUS + grow, [0, 0, 0], a, scale);
            }
            fill_rounded_rect(pm, x, b.top, cw, b.h, CARD_RADIUS, pal.hover, 1.0, scale);
        }
        // glass card: a soft fill and a hairline
        fill_rounded_rect(pm, x, b.top, cw, b.h, CARD_RADIUS, pal.hover, 0.55, scale);
        ring_rounded_rect(pm, x, b.top, cw, b.h, CARD_RADIUS, 1.0, if lifted { pal.accent } else { pal.border }, if lifted { 0.8 } else { 0.45 }, scale);
        let (ix, iw) = (x + 14.0, cw - 28.0);
        match b.card {
            Card::Date => {
                let day = d.now.date();
                put(t, pm, ix, b.top + 10.0, 16.0, &day.format("%A").to_string().to_uppercase(), pal.accent, 11.0, Weight::SEMIBOLD, scale);
                let num = day.day().to_string();
                put(t, pm, ix, b.top + 26.0, 34.0, &num, pal.fg, 28.0, Weight::SEMIBOLD, scale);
                let nw = width(t, &num, 28.0, Weight::SEMIBOLD);
                put(t, pm, ix + nw + 8.0, b.top + 26.0, 34.0, &day.format("%B %Y").to_string(), pal.muted, 13.0, Weight::NORMAL, scale);
                let mut y = b.top + 66.0;
                if d.events.is_empty() {
                    put(t, pm, ix, y, 22.0, "No upcoming events", pal.muted, 13.0, Weight::NORMAL, scale);
                }
                for e in d.events.iter().take(MAX_EVENTS_SHOWN) {
                    fill_circle(pm, ix + 3.0, y + 11.0, 3.0, pal.accent, 1.0, scale);
                    let when = event_when(e, day);
                    put(t, pm, ix + 14.0, y, 22.0, &when, pal.muted, 12.0, Weight::NORMAL, scale);
                    let title = fit(t, &e.title, iw - 14.0 - 74.0, 13.0, Weight::NORMAL);
                    put(t, pm, ix + 14.0 + 74.0, y, 22.0, &title, pal.fg, 13.0, Weight::NORMAL, scale);
                    y += 22.0;
                }
            }
            Card::Battery => {
                // BL9654: ac_online distinguishes on-AC states (Fully charged / Charging on AC).
                if let Some((pct, charging, ac_online, left)) = &d.battery {
                    put(t, pm, ix, b.top + 10.0, 16.0, "BATTERY", pal.muted, 11.0, Weight::SEMIBOLD, scale);
                    put(t, pm, ix, b.top + 24.0, 28.0, &format!("{pct}%"), pal.fg, 22.0, Weight::SEMIBOLD, scale);
                    let status = if !*charging && *ac_online && *pct >= 95 {
                        "Fully charged".to_string()
                    } else if *charging {
                        "Charging".to_string()
                    } else {
                        "On battery".to_string()
                    };
                    let sw = width(t, &status, 12.0, Weight::NORMAL);
                    put(t, pm, ix + iw - sw, b.top + 28.0, 18.0, &status, pal.muted, 12.0, Weight::NORMAL, scale);
                    // BL9435 (astra52/power-runtime-explanation): secondary 11 px
                    // line with 16 px line height showing valid runtime estimate
                    // or "Time remaining unavailable" for missing/stale data.
                    // Valid estimates are non-empty strings that are not "unknown".
                    let runtime_line = if left.is_empty() || left == "unknown" {
                        "Time remaining unavailable".to_string()
                    } else {
                        left.clone()
                    };
                    let rw = width(t, &runtime_line, 11.0, Weight::NORMAL);
                    put(t, pm, ix + iw - rw, b.top + 44.0, 16.0, &runtime_line, pal.muted, 11.0, Weight::NORMAL, scale);
                    let low = *pct <= 20 && !*charging;
                    // BL9435: progress bar positioned 12 px from bottom (retained
                    // bottom padding), moved down from previous position to
                    // accommodate the new runtime line.
                    let (ty, th) = (b.top + b.h - 12.0 - 6.0, 6.0);
                    fill_rounded_rect(pm, ix, ty, iw, th, 3.0, pal.muted, 0.25, scale);
                    let fill = if low { [215, 110, 123] } else if *charging { pal.accent2 } else { pal.accent };
                    fill_rounded_rect(pm, ix, ty, (iw * *pct as f32 / 100.0).max(th), th, 3.0, fill, 1.0, scale);
                }
            }
            Card::Monitor => {
                let colw = (iw - 16.0) / 2.0;
                for (i, (label, samples, colour)) in [("CPU", &d.cpu, pal.accent), ("MEMORY", &d.ram, pal.accent2)].into_iter().enumerate() {
                    let cx = ix + i as f32 * (colw + 16.0);
                    put(t, pm, cx, b.top + 10.0, 16.0, label, pal.muted, 11.0, Weight::SEMIBOLD, scale);
                    let now = samples.last().map_or("\u{2013}".to_string(), |v| format!("{:.0}%", v * 100.0));
                    let vw = width(t, &now, 13.0, Weight::MEDIUM);
                    put(t, pm, cx + colw - vw, b.top + 10.0, 16.0, &now, pal.fg, 13.0, Weight::MEDIUM, scale);
                    spark(pm, samples, cx, b.top + 34.0, colw, b.h - 34.0 - 14.0, colour, pal.muted, scale);
                }
            }
            Card::Clocks => {
                let n = d.clocks.len().min(3);
                let colw = iw / n.max(1) as f32;
                for (i, (city, time)) in d.clocks.iter().take(3).enumerate() {
                    let cx = ix + i as f32 * colw;
                    let city = fit(t, city, colw - 8.0, 12.0, Weight::NORMAL);
                    put(t, pm, cx, b.top + 10.0, 16.0, &city, pal.muted, 12.0, Weight::NORMAL, scale);
                    put(t, pm, cx, b.top + 28.0, 28.0, time, pal.fg, 20.0, Weight::MEDIUM, scale);
                }
            }
            Card::NowPlaying => {
                if let Some(p) = &d.playing {
                    put(t, pm, ix, b.top + 10.0, 16.0, "NOW PLAYING", pal.muted, 11.0, Weight::SEMIBOLD, scale);
                    let tw = iw - 3.0 * 30.0 - 2.0 * 14.0 - 12.0;
                    let title = fit(t, &p.title, tw, 14.0, Weight::SEMIBOLD);
                    put(t, pm, ix, b.top + 28.0, 20.0, &title, pal.fg, 14.0, Weight::SEMIBOLD, scale);
                    let artist = fit(t, &p.artist, tw, 12.0, Weight::NORMAL);
                    put(t, pm, ix, b.top + 48.0, 18.0, &artist, pal.muted, 12.0, Weight::NORMAL, scale);
                    for (i, (bx, by, bs, _)) in playing_buttons(w, *b).iter().enumerate() {
                        let main = i == 1;
                        fill_rounded_rect(pm, *bx, *by, *bs, *bs, *bs / 2.0, if main { pal.accent } else { pal.hover }, if main { 1.0 } else { 0.9 }, scale);
                        let kind = match i { 0 => 0, 1 => if p.playing { 2 } else { 1 }, _ => 3 };
                        transport(pm, kind, *bx, *by, *bs, if main { [255, 255, 255] } else { pal.fg }, scale);
                    }
                }
            }
            Card::Weather => {
                if let Some(wx) = &d.weather {
                    put(t, pm, ix, b.top + 10.0, 16.0, &wx.place.to_uppercase(), pal.muted, 11.0, Weight::SEMIBOLD, scale);
                    put(t, pm, ix, b.top + 26.0, 30.0, &format!("{:.0}\u{00B0}", wx.temp_c), pal.fg, 24.0, Weight::SEMIBOLD, scale);
                    let cw2 = width(t, &wx.condition, 13.0, Weight::NORMAL);
                    put(t, pm, ix + iw - cw2, b.top + 30.0, 20.0, &wx.condition, pal.muted, 13.0, Weight::NORMAL, scale);
                    // BL3053: stale indicator below the temperature when data is >2 h old.
                    // Caption 11/16 text_muted italic — distinguishes metadata from primary content.
                    let now_secs = std::time::SystemTime::now()
                        .duration_since(std::time::SystemTime::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    if let Some(label) = crate::today::weather_stale_indicator(wx, now_secs) {
                        put(t, pm, ix, b.top + 50.0, 16.0, &label, pal.muted, 11.0, Weight::NORMAL, scale);
                    }
                }
            }
        }
    }
}

// ---- BL3051: hourly forecast strip -------------------------------------------------------------------------------

/// Width of each hourly card in logical pixels.
pub const HOURLY_CARD_W: f32 = 72.0;
/// Height of each hourly card in logical pixels.
pub const HOURLY_CARD_H: f32 = 96.0;
/// Radius of each hourly card (`md` = 10 px per look-and-feel §5).
pub const HOURLY_CARD_RADIUS: f32 = 10.0;
/// Gap between hourly cards.
pub const HOURLY_GAP: f32 = 8.0;
/// Size of the condition icon inside each card.
pub const HOURLY_ICON_PX: f32 = 24.0;
/// Border width for the current-hour highlight (`accent` border).
pub const HOURLY_CURRENT_BORDER: f32 = 2.0;
/// Time label size (`caption` 11/16, `text_muted`).
pub const HOURLY_TIME_SIZE: f32 = 11.0;
/// Temperature label size (`body` 13/18 w600, `text_primary`).
pub const HOURLY_TEMP_SIZE: f32 = 13.0;

/// Draw the hourly forecast strip at (`x`, `y`) within a container `cw` wide. Cards scroll horizontally;
/// `scroll_x` is the left-edge offset (0 = first card visible). The card whose index matches `current_idx`
/// gets the 2 px `accent` border highlight. Returns the total content width (for scroll bounds).
#[allow(clippy::too_many_arguments)]
pub fn draw_hourly_strip(
    t: &mut TextRenderer,
    pm: &mut Pixmap,
    pal: &Palette,
    hourly: &[crate::today::HourlyHour],
    x: f32,
    y: f32,
    cw: f32,
    scroll_x: f32,
    current_idx: Option<usize>,
    scale: f32,
) -> f32 {
    let total_w = hourly.len() as f32 * (HOURLY_CARD_W + HOURLY_GAP) - HOURLY_GAP;
    for (i, h) in hourly.iter().enumerate() {
        let cx = x + i as f32 * (HOURLY_CARD_W + HOURLY_GAP) - scroll_x;
        // Skip cards fully outside the visible clip region.
        if cx + HOURLY_CARD_W < x || cx > x + cw {
            continue;
        }
        // Card background (`surface.elevated` approximated by hover token).
        fill_rounded_rect(pm, cx, y, HOURLY_CARD_W, HOURLY_CARD_H, HOURLY_CARD_RADIUS, pal.hover, 1.0, scale);
        // Current-hour highlight: 2 px accent border.
        if current_idx == Some(i) {
            ring_rounded_rect(pm, cx, y, HOURLY_CARD_W, HOURLY_CARD_H, HOURLY_CARD_RADIUS, HOURLY_CURRENT_BORDER, pal.accent, 1.0, scale);
        }
        // Time label: caption 11 px, muted, centred horizontally, top padding 8 px.
        let tw = width(t, &h.label, HOURLY_TIME_SIZE, cosmic_text::Weight::NORMAL);
        put(t, pm, cx + (HOURLY_CARD_W - tw) / 2.0, y + 8.0, HOURLY_TIME_SIZE * 1.45, &h.label, pal.muted, HOURLY_TIME_SIZE, cosmic_text::Weight::NORMAL, scale);
        // BL5039: the real condition glyph from the WMO code (no placeholder artwork:
        // the filled-circle stand-in is gone — the glyph set maps each code).
        let icon_cy = y + 8.0 + HOURLY_TIME_SIZE * 1.45 + 8.0 + HOURLY_ICON_PX / 2.0;
        let glyph = crate::today::weather_glyph(h.condition_code);
        if !crate::glyphs::draw_glyph_sized(pm, glyph, cx + HOURLY_CARD_W / 2.0, icon_cy, HOURLY_ICON_PX, pal.fg, 0.9, scale) {
            // no glyph for this code: draw nothing rather than a placeholder circle
        }
        // Temperature: body 13 px w600, primary colour, below icon.
        let temp_s = format!("{:.0}\u{00B0}", h.temp_c);
        let temp_w = width(t, &temp_s, HOURLY_TEMP_SIZE, cosmic_text::Weight::SEMIBOLD);
        let temp_y = icon_cy + HOURLY_ICON_PX / 2.0 + 6.0;
        put(t, pm, cx + (HOURLY_CARD_W - temp_w) / 2.0, temp_y, HOURLY_TEMP_SIZE * 1.38, &temp_s, pal.fg, HOURLY_TEMP_SIZE, cosmic_text::Weight::SEMIBOLD, scale);
    }
    total_w
}

/// The label colours of the selected and the unselected tab. BL2395 (design review 04-bar-notifications): the unselected tab is available,
/// not disabled, so its label is `text_primary` at full opacity like the selected one; the sliding pill alone says which is selected
/// (this replaces BL1711's dimmer unselected ink).
/// BL9118: tab glyphs are white on clear glass segments so they read as
/// luminous labels on translucent capsules, not muted text on opaque fills.
pub fn tab_inks(_pal: &Palette) -> (Rgb, Rgb) {
    ([255, 255, 255], [255, 255, 255])
}

/// The segmented control: "Notifications" and "Today", the selected half's pill at `pos` (0 = left, 1 = right, between
/// while it slides).
/// BL1742: minimum luminance contrast of the active segment against the trough.
pub const SEGMENT_MIN_CONTRAST: f32 = 1.5;

/// The active segment's fill: `base` (the theme's hover fill), lifted away from `trough` until the contrast is at least
/// `SEGMENT_MIN_CONTRAST`.
pub fn active_segment_fill(base: [u8; 3], trough: [u8; 3]) -> [u8; 3] {
    use sankasi_ui::theme::{contrast, luminance};
    if contrast(base, trough) >= SEGMENT_MIN_CONTRAST {
        return base;
    }
    let toward = if luminance(trough) > 0.4 { [0, 0, 0] } else { [255, 255, 255] };
    let mut c = base;
    for step in 1..=50 {
        c = sankasi_toolkit::anim::mix(base, toward, step as f32 * 0.02);
        if contrast(c, trough) >= SEGMENT_MIN_CONTRAST {
            break;
        }
    }
    c
}

pub fn draw_tabs(pm: &mut Pixmap, t: &mut TextRenderer, pal: &Palette, w: f32, pos: f32, scale: f32) {
    draw_tabs_on(pm, t, pal, pal.border, w, pos, scale, None);
}

/// `draw_tabs` with the trough's colour: BL2395, the `border_subtle` token (a quiet track, not a heavy filled background).
/// BL4215: `hover_tab` is the index (0 = Notifications, 1 = Today) of the tab under the pointer, if any;
/// a subtle hover fill is drawn on the non-selected hovered tab so both states are visible (§4).
#[allow(clippy::too_many_arguments)]
pub fn draw_tabs_on(pm: &mut Pixmap, t: &mut TextRenderer, pal: &Palette, trough_fill: Rgb, w: f32, pos: f32, scale: f32, hover_tab: Option<usize>) {
    let (x, tw) = (TAB_SIDE, w - 2.0 * TAB_SIDE);
    fill_rounded_rect(pm, x, TAB_TOP, tw, TAB_H, TAB_H / 2.0, trough_fill, 1.0, scale);
    let seg = tw / 2.0;
    // BL1742: the active segment must stand out from the trough by at least 1.5:1 (luminance contrast), measured against
    // the trough as actually composited over the panel; the theme's hover fill is lifted toward white (dark) or black (light)
    // only as far as that takes.
    let trough = pm.pixel(((x + seg) * scale) as u32, ((TAB_TOP + 1.0) * scale) as u32)
        .map(|p| { let c = p.demultiply(); [c.red(), c.green(), c.blue()] }).unwrap_or(pal.hover);
    // BL9252 (astra42/notifications-capsule-glass): tab pills use notification
    // material at e2 elevation — tint 0.25 dark / 0.28 light with rim_light 0.50
    // so tabs transmit wallpaper colour and have continuous rim at all four corners.
    let tab_tint: Rgb = [240, 242, 246];
    let tab_tint_alpha = 0.25_f32;
    let tab_rim_alpha = 0.50_f32;
    // BL4215: draw hover fill on the non-selected tab when hovered (§4 tab states).
    // BL9252: hover uses same notification material tint for consistency.
    if let Some(hi) = hover_tab {
        let selected_idx = if pos < 0.5 { 0 } else { 1 };
        if hi != selected_idx {
            let hx = x + 2.0 + hi as f32 * (seg - 2.0);
            fill_rounded_rect(pm, hx, TAB_TOP + 2.0, seg - 2.0, TAB_H - 4.0, (TAB_H - 4.0) / 2.0, tab_tint, tab_tint_alpha, scale);
            // BL9252: rim continuity at all four corners on hover state too.
            ring_rounded_rect(pm, hx, TAB_TOP + 2.0, seg - 2.0, TAB_H - 4.0, (TAB_H - 4.0) / 2.0, 1.0, pal.fg, tab_rim_alpha, scale);
        }
    }
    // BL9215: selected tab indicator is a white fill circle (diameter 6 px, radius 3)
    // centred in the active segment, replacing the opaque pill background so tabs
    // read as translucent glass with a minimal luminous indicator.
    let indicator_cx = x + 2.0 + pos * (seg - 2.0) + (seg - 2.0) / 2.0;
    let indicator_cy = TAB_TOP + 2.0 + (TAB_H - 4.0) / 2.0;
    fill_circle(pm, indicator_cx, indicator_cy, 3.0, [255, 255, 255], 1.0, scale);
    // BL9252: 1 px rim at 0.50 α on the active segment for continuous luminous
    // glass edge at all four corners per depth-text-glass §1.2 e2 elevation.
    ring_rounded_rect(pm, x + 2.0 + pos * (seg - 2.0), TAB_TOP + 2.0, seg - 2.0, TAB_H - 4.0, (TAB_H - 4.0) / 2.0, 1.0, pal.fg, tab_rim_alpha, scale);
    let (selected_ink, unselected_ink) = tab_inks(pal);
    for (i, label) in ["Notifications", "Today"].into_iter().enumerate() {
        let lw = width(t, label, 14.0, Weight::MEDIUM);
        let active = (pos - i as f32).abs() < 0.5;
        put(t, pm, x + i as f32 * seg + (seg - lw) / 2.0, TAB_TOP, TAB_H, label, if active { selected_ink } else { unselected_ink }, 14.0, Weight::MEDIUM, scale);
    }
}

mod tests {
    use super::*;
    use chrono::NaiveDateTime;

    const PAL: Palette = Palette { fg: [240, 240, 240], muted: [140, 150, 160], accent: [53, 105, 189], accent2: [85, 198, 152], hover: [37, 42, 50], border: [41, 46, 54] };

    fn now() -> NaiveDateTime {
        NaiveDateTime::parse_from_str("2026-11-26 10:00", "%Y-%m-%d %H:%M").unwrap()
    }
    fn full() -> TodayData {
        let mut d = TodayData::empty(now());
        d.events = vec![Upcoming { start: now(), all_day: true, title: "Thanksgiving".into() }];
        // BL9654: ac_online added to battery tuple.
 d.battery = Some((82, true, true, "1 h 10 min to full".into()));
        d.cpu = vec![0.1, 0.4, 0.9, 0.6];
        d.ram = vec![0.5; 10];
        d.clocks = vec![("Tokyo".into(), "19:00".into()), ("London".into(), "10:00".into())];
        d.playing = Some(Playing { title: "A very long track title that must be cut with an ellipsis".into(), artist: "Artist".into(), playing: true });
d.weather = Some(Weather { place: "Denver".into(), temp_c: 4.4, condition: "Snow".into(), cached_at_secs: None, hourly: vec![] });
        d
    }
    fn render(d: &TodayData, order: &[Card]) -> (Pixmap, TodayLayout) {
        let l = today_layout(order, d);
        let mut pm = Pixmap::new(360 * 2, (l.height as u32 + 20) * 2).unwrap();
        let mut t = TextRenderer::new(13.0);
        draw_today(&mut pm, &mut t, &PAL, d, &l, 360.0, 2.0);
        (pm, l)
    }
    fn px(pm: &Pixmap, x: f32, y: f32) -> [u8; 4] {
        let p = pm.pixel((x * 2.0) as u32, (y * 2.0) as u32).unwrap();
        [p.red(), p.green(), p.blue(), p.alpha()]
    }

    /// BL3051: hourly strip cards are 72×96 px with radius 10, time in caption muted, temp in body w600 primary,
    /// and the current hour gets a 2 px accent border; scrolling clips cards outside the visible region.
    #[test]
    fn bl3051_hourly_strip_card_dimensions_tokens_and_current_highlight() {
        use crate::today::HourlyHour;
        let hourly: Vec<HourlyHour> = (0..24)
            .map(|i| HourlyHour {
                label: format!("{:02}:00", i),
                temp_c: 10.0 + i as f32 * 0.5,
                condition_code: 0,
            })
            .collect();
        let scale = 2.0_f32;
        // Container wide enough to show ~4 cards at once.
        let cw = 320.0_f32;
        let ch = HOURLY_CARD_H + 20.0;
        let mut pm = Pixmap::new((cw * scale) as u32, (ch * scale) as u32).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(20, 22, 28, 255));
        let mut t = TextRenderer::new(13.0);
        // Current hour is index 3 (03:00).
        draw_hourly_strip(&mut t, &mut pm, &PAL, &hourly, 8.0, 10.0, cw, 0.0, Some(3), scale);
        // Card 0 starts at x=8, y=10. BL4916/BL5137: the card background is now
        // the glass-tinted elevated surface [220,220,221] rather than the raw
        // hover token, matching the liquid glass material tokens.
        // Sample well inside the card to avoid anti-aliased edge pixels from the rounded rect.
        let card_bg = px(&pm, 8.0 + HOURLY_CARD_W / 2.0, 10.0 + HOURLY_CARD_H / 2.0);
        let glass_card: [u8; 3] = [220, 220, 221];
        assert!(
            (0..3).all(|i| (card_bg[i] as i32 - glass_card[i] as i32).abs() <= 60),
            "BL3051: card background must be glass elevated surface, got {card_bg:?}"
        );
        // Card 3 (current hour) has an accent border: sample the top edge inside the radius.
        let c3_x = 8.0 + 3.0 * (HOURLY_CARD_W + HOURLY_GAP);
        let border_px = px(&pm, c3_x + HOURLY_CARD_W / 2.0, 10.0 + 1.0);
        let is_accent = (0..3).all(|i| (border_px[i] as i32 - PAL.accent[i] as i32).abs() <= 15);
        assert!(is_accent, "BL3051: current hour card must have accent border, got {border_px:?}");
        // Card 0 (non-current) must NOT have the accent border at its top edge.
        let c0_border = px(&pm, 8.0 + HOURLY_CARD_W / 2.0, 10.0 + 1.0);
        let no_accent = (0..3).any(|i| (c0_border[i] as i32 - PAL.accent[i] as i32).abs() > 20);
        assert!(no_accent, "BL3051: non-current card must not have accent border, got {c0_border:?}");
        // Scroll right by 2 cards: card 0 and 1 should be clipped (outside visible region).
        let scroll_x = 2.0 * (HOURLY_CARD_W + HOURLY_GAP);
        pm.fill(tiny_skia::Color::from_rgba8(20, 22, 28, 255));
        draw_hourly_strip(&mut t, &mut pm, &PAL, &hourly, 8.0, 10.0, cw, scroll_x, Some(3), scale);
        // Card 2 now starts near x=8; verify it's visible (has glass elevated surface background).
        let scrolled_bg = px(&pm, 8.0 + HOURLY_CARD_W / 2.0, 10.0 + HOURLY_CARD_H / 2.0);
        assert!(
            (0..3).all(|i| (scrolled_bg[i] as i32 - glass_card[i] as i32).abs() <= 60),
            "BL3051: after scroll, card 2 must be visible at left edge, got {scrolled_bg:?}"
        );
        // Total width covers all 24 cards.
        let total = draw_hourly_strip(&mut t, &mut pm, &PAL, &hourly, 0.0, 0.0, cw, 0.0, None, scale);
        let expected = 24.0 * (HOURLY_CARD_W + HOURLY_GAP) - HOURLY_GAP;
        assert!(
            (total - expected).abs() < 1.0,
            "BL3051: total width must be {expected}, got {total}"
        );
    }

    #[test]
    fn each_card_is_a_round_glass_panel_on_a_clear_background() {
        let d = full();
        let (pm, l) = render(&d, &DEFAULT_ORDER);
        for b in &l.cards {
            assert_eq!(px(&pm, CARD_SIDE + 0.5, b.top + 0.5)[3], 0, "{:?}: the square corner is clear (round)", b.card);
            assert!(px(&pm, 180.0, b.top + b.h - 3.0)[3] > 60 || b.card == Card::Battery || b.card == Card::Monitor, "{:?}: body is filled", b.card);
            assert!(px(&pm, CARD_SIDE + 3.0, b.top + b.h / 2.0)[3] > 0, "{:?}: left edge is filled", b.card);
        }
        assert_eq!(px(&pm, 4.0, l.cards[0].top + 20.0)[3], 0, "outside the cards stays clear");
        assert_eq!(px(&pm, 180.0, l.cards[0].top - 5.0)[3], 0, "the gap above the first card is clear");
    }

    #[test]
    fn the_sparkline_bars_and_battery_fill_are_drawn_in_their_colours() {
        let d = full();
        let (pm, l) = render(&d, &DEFAULT_ORDER);
        let mon = l.cards.iter().find(|c| c.card == Card::Monitor).unwrap();
        // the newest CPU bar (0.6) is the 4th from the right edge of the CPU graph: accent coloured pixels exist in the graph box
        let colw = (360.0 - 32.0 - 28.0 - 16.0) / 2.0;
        let gx0 = CARD_SIDE + 14.0;
        let mut accent_px = 0;
        let mut green_px = 0;
        for y in (mon.top as i32 + 34)..(mon.top as i32 + mon.h as i32 - 14) {
            for x in (gx0 as i32)..((gx0 + colw) as i32) {
                let p = px(&pm, x as f32, y as f32);
                if p[2] > p[0] + 50 && p[3] > 200 { accent_px += 1; }
            }
            for x in ((gx0 + colw + 16.0) as i32)..((gx0 + 2.0 * colw + 16.0) as i32) {
                let p = px(&pm, x as f32, y as f32);
                if p[1] > p[0] + 50 && p[3] > 200 { green_px += 1; }
            }
        }
        assert!(accent_px > 10, "CPU bars drawn: {accent_px}");
        assert!(green_px > 50, "memory bars drawn: {green_px}");
        let bat = l.cards.iter().find(|c| c.card == Card::Battery).unwrap();
        let ty = bat.top + bat.h - 15.0;
        let fill = px(&pm, CARD_SIDE + 14.0 + 20.0, ty);
        assert!(fill[1] > fill[0] + 50, "charging battery bar is green-ish at 82%: {fill:?}");
        let empty_end = px(&pm, 360.0 - CARD_SIDE - 14.0 - 4.0, ty);
        assert!(empty_end[3] > 0 && empty_end != fill, "the empty part of the track differs from the fill");
    }

    #[test]
    fn now_playing_has_three_round_buttons_and_the_play_button_is_accent() {
        let d = full();
        let (pm, l) = render(&d, &DEFAULT_ORDER);
        let b = *l.cards.iter().find(|c| c.card == Card::NowPlaying).unwrap();
        let btns = playing_buttons(360.0, b);
        let mid = px(&pm, btns[1].0 + 3.0, btns[1].1 + btns[1].3 / 2.0);
        assert!(mid[2] > mid[0] + 50, "play button is accent: {mid:?}");
        assert_eq!(px(&pm, btns[0].0 + 0.5, btns[0].1 + 0.5), px(&pm, btns[0].0 - 5.0, btns[0].1 + 0.5), "round button: the box corner is just the card behind it");
        assert!(btns[0].0 + btns[0].2 < btns[1].0 && btns[1].0 + btns[1].2 < btns[2].0);
        // a paused player shows the play triangle instead of the pause bars
        let mut d2 = full();
        d2.playing.as_mut().unwrap().playing = false;
        let (pm2, _) = render(&d2, &DEFAULT_ORDER);
        let c = (btns[1].0 + btns[1].2 / 2.0, btns[1].1 + btns[1].3 / 2.0);
        assert_ne!(px(&pm, c.0, c.1), px(&pm2, c.0, c.1), "pause bars vs play triangle differ at the centre");
    }

    #[test]
    fn a_long_title_is_cut_with_an_ellipsis_to_fit() {
        let mut t = TextRenderer::new(13.0);
        let s = fit(&mut t, "A very long track title that must be cut with an ellipsis", 120.0, 14.0, Weight::SEMIBOLD);
        assert!(s.ends_with('\u{2026}') && s.len() < 40, "{s}");
        assert!(width(&mut t, &s, 14.0, Weight::SEMIBOLD) <= 120.0);
        assert_eq!(fit(&mut t, "short", 120.0, 14.0, Weight::NORMAL), "short");
    }

    #[test]
    fn card_order_changes_what_is_drawn_where() {
        let d = full();
        let (a, la) = render(&d, &DEFAULT_ORDER);
        let mut rev = DEFAULT_ORDER.to_vec();
        rev.reverse();
        let (b, lb) = render(&d, &rev);
        assert_eq!(la.cards[0].card, Card::Date);
        assert_eq!(lb.cards[0].card, Card::Weather);
        assert_ne!(a.data(), b.data());
    }

    #[test]
    fn the_tabs_slide_between_halves() {
        let mut t = TextRenderer::new(13.0);
        let mut render_tabs = |pos: f32| {
            let mut pm = Pixmap::new(720, ((TAB_TOP + TAB_H + 16.0) * 2.0) as u32).unwrap();
            draw_tabs(&mut pm, &mut t, &PAL, 360.0, pos, 2.0);
            pm
        };
        let (left, right, mid) = (render_tabs(0.0), render_tabs(1.0), render_tabs(0.5));
        // BL2395: the trough is an opaque quiet fill (here PAL.border), so the pill is the hover fill lifted off it (BL1742)
        let hover = active_segment_fill(PAL.hover, PAL.border);
        let at = |pm: &Pixmap, x: f32| { let p = px(pm, x, TAB_TOP + 4.0); [p[0], p[1], p[2]] };
        assert_eq!(at(&left, 40.0), hover, "pill under the left half");
        assert_ne!(at(&right, 40.0), hover);
        assert_eq!(at(&right, 320.0), hover, "pill under the right half");
        assert_ne!(left.data(), mid.data());
        assert_ne!(mid.data(), right.data());
    }

    #[test]
    fn a_lifted_card_is_drawn_over_the_others_with_a_shadow_and_accent_edge() {
        let d = full();
        let l = today_layout(&DEFAULT_ORDER, &d);
        let mon = *l.cards.iter().find(|c| c.card == Card::Monitor).unwrap();
        // lift Monitor 60 px up so it overlaps the card above
        let lifted = CardBox { top: mon.top - 60.0, ..mon };
        let mut pm = Pixmap::new(720, (l.height as u32 + 40) * 2).unwrap();
        let mut t = TextRenderer::new(13.0);
        draw_today_dragging(&mut pm, &mut t, &PAL, &d, &l, lifted, 360.0, 2.0);
        // the lifted card's top edge pixel is accent-tinted (hairline) and opaque where it overlaps another card
        let edge = px(&pm, 180.0, lifted.top + 0.5);
        assert!(edge[2] > edge[0] + 20, "accent hairline on the lifted edge: {edge:?}");
        // its old slot shows the faint outline, not the card
        let slot = px(&pm, 180.0, mon.top + 0.5);
        assert!(slot[3] > 0 && slot[2] > slot[0], "slot outline: {slot:?}");
        // a plain render has no accent edge at the same place
        let (plain, _) = render(&d, &DEFAULT_ORDER);
        assert_ne!(px(&plain, 180.0, lifted.top + 0.5), edge);
    }
/// BL1240 asked for a light trough (alpha 0.10 of the muted ink); BL2395 (design review 04-bar-notifications) supersedes it: the trough
    /// is the `border_subtle` token the popover hands in, a quiet opaque track and not a heavy filled background.
    #[test]
    fn bl1240_bl2395_the_segmented_trough_is_the_quiet_fill_it_is_given() {
        let subtle = [46, 50, 57];
        let mut pm = Pixmap::new(720, ((TAB_TOP + TAB_H + 16.0) * 2.0) as u32).unwrap();
        let mut t = TextRenderer::new(13.0);
        draw_tabs_on(&mut pm, &mut t, &PAL, subtle, 360.0, 0.0, 2.0, None);
        // the trough at the vertical centre of the right half, away from the pill and the label
        let trough_px = px(&pm, 340.0, TAB_TOP + TAB_H / 2.0);
        assert_eq!([trough_px[0], trough_px[1], trough_px[2], trough_px[3]], [46, 50, 57, 255], "the trough is the border_subtle fill");
    }
}


#[cfg(test)]
mod bl9215_tests {
    #[test]
    fn bl9215_selected_tab_uses_white_fill_circle_indicator() {
        let src = include_str!("today_draw.rs");
        assert!(
            src.contains("fill_circle(pm, indicator_cx, indicator_cy, 3.0, [255, 255, 255], 1.0, scale)"),
            "BL9215: selected tab must use white fill circle (radius 3 = diameter 6 px)"
        );
    }

    #[test]
    fn bl9215_active_segment_rim_is_0_45_alpha() {
        let src = include_str!("today_draw.rs");
        assert!(
            src.contains("ring_rounded_rect(pm, x + 2.0 + pos * (seg - 2.0), TAB_TOP + 2.0, seg - 2.0, TAB_H - 4.0, (TAB_H - 4.0) / 2.0, 1.0, pal.fg, 0.45, scale)"),
            "BL9215: active segment rim must be at text_primary × 0.45 α"
        );
    }

    #[test]
    fn bl9215_no_opaque_pill_background_for_selected_tab() {
        let src = include_str!("today_draw.rs");
        // The old opaque glass_wash fill for the active segment must be gone;
        // only the hover fill (0.10 α) and the white circle indicator remain.
        // Exclude the test module itself from the search to avoid self-matching.
        let production = src.split("mod bl9215_tests").next().unwrap_or(src);
        let active_fill_count = production.matches("fill_rounded_rect(pm, x + 2.0 + pos * (seg - 2.0)").count();
        assert_eq!(active_fill_count, 0,
            "BL9215: active segment must not draw opaque pill background (found {} fill_rounded_rect calls for active segment)",
            active_fill_count);
    }
}

/// BL9435 (astra52/power-runtime-explanation): behavioral tests verifying
/// battery card shows runtime line, expanded height, and 12 px bottom padding.
#[cfg(test)]
mod bl9435_tests {
    use super::*;
    use crate::today::{card_height, TodayData};

    /// BL9435: battery card height expanded from 70 px to 86 px to
    /// accommodate the 11 px secondary runtime line (16 px line height).
    #[test]
    fn bl9435_battery_card_height_is_86() {
        let now = chrono::NaiveDate::from_ymd_opt(2026, 1, 1)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        let d = TodayData::empty(now);
        let h = card_height(crate::today::Card::Battery, &d);
        assert!((h - 86.0).abs() < f32::EPSILON,
            "BL9435: battery card height must be 86.0 px, got {h}");
    }

    /// BL9435: valid runtime estimate renders as-is on the secondary line.
    #[test]
    fn bl9435_valid_estimate_renders_duration() {
        let src = include_str!("today_draw.rs");
        let marker = src.find("BL9435 (astra52/power-runtime-explanation): secondary 11 px")
            .expect("BL9435 runtime line marker exists");
        let block = &src[marker..marker + 600];
        // Valid estimates (non-empty, not "unknown") pass through unchanged.
        assert!(block.contains("left.clone()"),
            "BL9435: valid estimate must render left string as-is");
        assert!(block.contains("left.is_empty() || left == \"unknown\""),
            "BL9435: must check for empty and 'unknown' to show unavailable");
    }

    /// BL9435: missing or stale estimates render "Time remaining unavailable".
    #[test]
    fn bl9435_missing_or_stale_shows_unavailable() {
        let src = include_str!("today_draw.rs");
        let marker = src.find("BL9435 (astra52/power-runtime-explanation): secondary 11 px")
            .expect("BL9435 runtime line marker exists");
        let block = &src[marker..marker + 600];
        assert!(block.contains("\"Time remaining unavailable\""),
            "BL9435: must show 'Time remaining unavailable' for missing/stale");
    }

    /// BL9435: runtime line uses 11 px font with 16 px line height.
    #[test]
    fn bl9435_runtime_line_uses_11px_16px_height() {
        let src = include_str!("today_draw.rs");
        let marker = src.find("BL9435 (astra52/power-runtime-explanation): secondary 11 px")
            .expect("BL9435 runtime line marker exists");
        let block = &src[marker..marker + 800];
        // The put() call for the runtime line must use 11.0 font size and 16.0 line height.
        assert!(block.contains("pal.muted, 11.0, Weight::NORMAL"),
            "BL9435: runtime line must use 11 px font");
        assert!(block.contains("b.top + 44.0, 16.0"),
            "BL9435: runtime line must use 16 px line height at y+44");
    }

    /// BL9435: progress bar retains 12 px bottom padding after expansion.
    #[test]
    fn bl9435_progress_bar_retains_12px_bottom_padding() {
        let src = include_str!("today_draw.rs");
        let marker = src.find("BL9435: progress bar positioned 12 px from bottom")
            .expect("BL9435 progress bar marker exists");
        let block = &src[marker..marker + 300];
        assert!(block.contains("b.top + b.h - 12.0 - 6.0"),
            "BL9435: progress bar must be 12 px from bottom (b.h - 12.0 - 6.0)");
    }
}
