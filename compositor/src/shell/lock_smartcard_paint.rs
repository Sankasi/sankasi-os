//! BL1216: the lock card's smart-card states drawn exactly to docs/design/lock-smartcard.md (design): "Reading card...", the PIN field with
//! its attempts line, the lockout, "Authenticated" and the error states, with the "Use password instead" link under the ones that need it.
//! They replace the password field, the Unlock button and the message line (the card has no tabs). The same `layout` serves the drawing
//! and the pointer, so what is drawn is what is clicked.
use super::{inter_font_weight, osd, ssd_paint};
use crate::session::smartcard::{CardError, Phase};
use crate::state::CompositorState;
use std::time::Instant;

pub type Rect = (f32, f32, f32, f32);

/// The PIN field (spec 2.1): 200 x 36, radius md.
pub const FIELD_W: f32 = 200.0;
pub const FIELD_H: f32 = 36.0;
const LINK: &str = "Use password instead";

// text_roles on glass, dark (lock-screen.md section 2.3) and the other tokens the spec names
const PRIMARY: [u8; 3] = [0xF1, 0xF3, 0xF4];
const SECONDARY: [u8; 3] = [0xC8, 0xCC, 0xD2];
const MUTED: [u8; 3] = [0x9A, 0xA3, 0xAD];
const LINK_COL: [u8; 3] = [0x7E, 0xB8, 0xFF];
const LINK_HOVER: [u8; 3] = [0xA3, 0xD1, 0xFF];
const ACCENT: [u8; 3] = [0x35, 0x69, 0xBD];
const DANGER: [u8; 3] = [0xD9, 0x4F, 0x4F];
const RING_OUTER: [u8; 3] = [0xFF, 0xFF, 0xFF];
const RING_INNER: [u8; 3] = [0x0A, 0x18, 0x28];

/// Where the clickable links fall, in frame px (None when the state has none).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// "Try again" (a transient read error with a retry left)
    pub action: Option<Rect>,
    /// "Use password instead" / "Use password"
    pub password: Option<Rect>,
}

fn text_w(text: &str, size: f32, weight: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let font = inter_font_weight(weight);
    let sc = font.as_scaled(ab_glyph::PxScale::from(size));
    text.chars().map(|c| sc.h_advance(sc.glyph_id(c))).sum()
}

/// The top of the area the card states fill: where the password field starts.
pub fn top(h: u32, k: f32) -> f32 {
    use crate::session::lock_switch::{geometry, smart_card_shift, FIELD_TOP};
    let (kk, cy) = geometry(h, k);
    cy + (FIELD_TOP - 40.0) * kk - smart_card_shift(h, k)
}

/// Greedy wrap of `text` into lines no wider than `max` (at most 2 lines; the last ends in an ellipsis if more is left).
fn wrap(text: &str, size: f32, weight: f32, max: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if text_w(&cand, size, weight) <= max || cur.is_empty() {
            cur = cand;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.len() > 2 {
        let mut l2 = format!("{} {}", lines[1], lines[2..].join(" "));
        while text_w(&format!("{l2}\u{2026}"), size, weight) > max && l2.pop().is_some() {}
        lines.truncate(1);
        lines.push(format!("{l2}\u{2026}"));
    }
    lines
}

/// The error's title, detail and action label (spec 4).
pub fn error_text(e: &CardError) -> (&'static str, String, &'static str) {
    match e {
        CardError::Unknown => ("Unknown card", "This card is not enrolled for this device.".into(), "Use password"),
        CardError::Expired(d) => ("Certificate expired", format!("Card certificate expired on {d}. Contact your administrator."), "Use password"),
        CardError::NoReader => ("Card reader not found", "No smart-card reader detected. Connect a reader or use password.".into(), "Use password"),
        CardError::ReadFailed => ("Could not read card", "Remove and reinsert the card, or try another reader.".into(), "Try again"),
    }
}

/// The links of the state at the frame size `w` x `h`, scale `k`.
pub fn layout(state: &CompositorState, w: u32, h: u32, k: f32) -> Layout {
    let c = &state.lock_prompt.card;
    let cx = w as f32 / 2.0;
    let t = top(h, k);
    let (k, _) = crate::session::lock_switch::geometry(h, k);
    let rect = |label: &str, y: f32| -> Rect {
        let tw = text_w(label, 12.0 * k, 400.0);
        (cx - tw / 2.0 - 4.0 * k, y, tw + 8.0 * k, 16.0 * k)
    };
    match &c.phase {
        Phase::Pin | Phase::Verifying => {
            let attempts = if c.attempts_left < crate::session::smartcard::ATTEMPTS { 8.0 + 16.0 } else { 0.0 };
            Layout { action: None, password: Some(rect(LINK, t + (FIELD_H + attempts + 16.0) * k)) }
        }
        Phase::Lockout => Layout { action: None, password: Some(rect(LINK, t + 144.0 * k)) },
        Phase::Error(e) => {
            let (_, detail, label) = error_text(e);
            let lines = wrap(&detail, 12.0 * k, 400.0, 272.0 * k).len() as f32;
            let y = t + (24.0 + 4.0 + 18.0 + 2.0 + lines * 16.0 + 8.0) * k;
            if c.can_retry() {
                Layout { action: Some(rect(label, y)), password: Some(rect(LINK, y + 20.0 * k)) }
            } else {
                Layout { action: None, password: Some(rect(label, y)) }
            }
        }
        _ => Layout { action: None, password: None },
    }
}

/// A click at the cursor: true when it was on a link (and the card took it).
pub fn click(state: &mut CompositorState) -> bool {
    let k = state.output.buffer_scale() as f32;
    let (w, h) = state.output.render_size();
    let (px, py) = (state.cursor_position.0 as f32 * k, state.cursor_position.1 as f32 * k);
    let l = layout(state, w, h, k);
    let inside = |r: Option<Rect>| r.is_some_and(|(x, y, rw, rh)| px >= x && px < x + rw && py >= y && py < y + rh);
    let now = Instant::now();
    if inside(l.action) {
        state.lock_prompt.card.error_action(now);
    } else if inside(l.password) {
        // for an error whose action IS "Use password" the link is that action: both fall back to the password
        state.lock_prompt.card.choose_password(now);
    } else {
        return false;
    }
    state.lock_prompt.rev += 1;
    true
}

/// Move the hover flag with the pointer; true when it changed.
pub fn hover(state: &mut CompositorState) -> bool {
    let k = state.output.buffer_scale() as f32;
    let (w, h) = state.output.render_size();
    let (px, py) = (state.cursor_position.0 as f32 * k, state.cursor_position.1 as f32 * k);
    let l = layout(state, w, h, k);
    let over = [l.action, l.password].iter().flatten().any(|(x, y, rw, rh)| px >= *x && px < x + rw && py >= *y && py < y + rh);
    let changed = over != state.lock_prompt.card.link_hover;
    state.lock_prompt.card.link_hover = over;
    changed
}

fn centred(px: &mut [u8], w: u32, h: u32, k: f32, text: &str, size: f32, weight: f32, y: f32, c: [u8; 3]) {
    let cx = w as f32 / 2.0;
    let bw = 272.0 * k;
    ssd_paint::draw_line(px, w, h, text, size * k, weight, cx - bw / 2.0, bw, y, if size == 13.0 { 18.0 * k } else { 16.0 * k }, c);
}

/// The smart-card glyph (24 x 24 viewBox, 1.5 px stroke): a card outline with a chip.
fn card_glyph(px: &mut [u8], w: u32, h: u32, k: f32, x: f32, y: f32, c: [u8; 3], a: f32) {
    osd::stroke_rr(px, w, h, (x + 2.0 * k, y + 4.0 * k, 20.0 * k, 16.0 * k), 2.5 * k, 1.5 * k, c, a);
    osd::stroke_rr(px, w, h, (x + 5.5 * k, y + 8.5 * k, 5.5 * k, 4.5 * k), 1.0 * k, 1.2 * k, c, a);
    osd::fill_rr(px, w, h, (x + 5.5 * k, y + 15.5 * k, 13.0 * k, 1.5 * k), 0.75 * k, c, a * 0.7);
}

/// A spinner arc (16 x 16, 2 px stroke, a quarter turn lit, turning clockwise once a second).
fn spinner(px: &mut [u8], w: u32, h: u32, k: f32, cx: f32, cy: f32, ms: u128, reduced: bool) {
    let r = 7.0 * k;
    let lead = if reduced { 0.0 } else { (ms % 1000) as f32 / 1000.0 * std::f32::consts::TAU };
    for i in 0..24 {
        let a = lead - i as f32 * 0.07;
        let alpha = 1.0 - i as f32 / 24.0;
        let (sx, sy) = (cx + r * a.cos(), cy + r * a.sin());
        osd::fill_rr(px, w, h, (sx - k, sy - k, 2.0 * k, 2.0 * k), k, ACCENT, alpha);
    }
}

fn link(px: &mut [u8], w: u32, h: u32, k: f32, r: Rect, label: &str, hover: bool, focus: bool) {
    let c = if hover { LINK_HOVER } else { LINK_COL };
    centred(px, w, h, k, label, 12.0, 400.0, r.1, c);
    if focus {
        // the two-colour ring, radius = the text box - 1 px
        osd::stroke_rr(px, w, h, r, 4.0 * k, k, RING_OUTER, 1.0);
        osd::stroke_rr(px, w, h, (r.0 + k, r.1 + k, r.2 - 2.0 * k, r.3 - 2.0 * k), 3.0 * k, k, RING_INNER, 1.0);
    }
}

/// Draw the card's state in the place of the password field, Unlock and the message.
pub fn paint(px: &mut [u8], w: u32, h: u32, k: f32, state: &CompositorState, now: Instant) {
    let c = &state.lock_prompt.card;
    let reduced = crate::windows::motion::reduced(state);
    let cx = w as f32 / 2.0;
    let t = top(h, k);
    let lay = layout(state, w, h, k);
    let (k, _) = crate::session::lock_switch::geometry(h, k);
    let ms = c.phase_ms(now);
    // an entry fade: opacity 0 -> 1 over `fast` (140 ms); at once under Reduce motion
    let fade = if reduced { 1.0 } else { (ms as f32 / 140.0).clamp(0.0, 1.0) };
    match &c.phase {
        Phase::Idle => {}
        Phase::Reading => {
            // the card glyph and the spinner side by side (16 px apart), the label under them (docs/design/lock-smartcard-mock.png)
            let label = "Reading card\u{2026}";
            let y = t + 6.0 * k;
            card_glyph(px, w, h, k, cx - 28.0 * k, y, SECONDARY, fade);
            spinner(px, w, h, k, cx + 20.0 * k, y + 12.0 * k, ms, reduced);
            centred(px, w, h, k, label, 13.0, 400.0, y + 32.0 * k, SECONDARY);
        }
        Phase::Pin | Phase::Verifying | Phase::Lockout => {
            let locked = c.phase == Phase::Lockout;
            let dx = c.shake_ms(now).map_or(0.0, |m| if reduced { 0.0 } else { 4.0 * k * (m as f32 / 180.0 * 3.0 * std::f32::consts::TAU).sin() });
            let a = if locked { 0.4 } else { 1.0 };
            let fy = if locked { t + 98.0 * k } else { t };
            let field = (cx - FIELD_W * k / 2.0 + dx, fy, FIELD_W * k, FIELD_H * k);
            osd::fill_rr(px, w, h, field, 10.0 * k, [255, 255, 255], 0.06 * a);
            osd::stroke_rr(px, w, h, field, 10.0 * k, k, [255, 255, 255], 0.40 * a);
            if !locked {
                // the focus ring: the outer and the inner colour, radius 10 - 1 = 9 inside
                osd::stroke_rr(px, w, h, field, 10.0 * k, k, RING_OUTER, 1.0);
                osd::stroke_rr(px, w, h, (field.0 + k, field.1 + k, field.2 - 2.0 * k, field.3 - 2.0 * k), 9.0 * k, k, RING_INNER, 1.0);
            }
            let n = c.digits().min(PIN_DOTS);
            if n == 0 && !locked {
                let tw = text_w("PIN", 13.0 * k, 400.0);
                ssd_paint::draw_line(px, w, h, "PIN", 13.0 * k, 400.0, field.0 + (field.2 - tw) / 2.0, tw + 4.0 * k, field.1 + 9.0 * k, 18.0 * k, MUTED);
            } else {
                // filled circles, 12 px, 18 px apart, centred in the field
                let pitch = 18.0 * k;
                let total = n as f32 * pitch - (pitch - 12.0 * k);
                let mut x = field.0 + (field.2 - total) / 2.0;
                for _ in 0..n {
                    osd::fill_rr(px, w, h, (x, field.1 + (field.3 - 12.0 * k) / 2.0, 12.0 * k, 12.0 * k), 6.0 * k, PRIMARY, 1.0);
                    x += pitch;
                }
            }
            // BL3215: padlock-with-card indicator (16 px, text_muted) at the right of the
            // PIN row when "Lock session on card removal" is enabled (spec §3.2).
            if !locked && crate::session_restore::is_lock_on_card_removal_enabled() {
                let icon_size = 16.0 * k;
                let icon_x = field.0 + field.2 + 8.0 * k;
                let icon_y = field.1 + (field.3 - icon_size) / 2.0;
                osd::draw_vector_icon(px, w, h, "lock", icon_x + icon_size / 2.0, icon_y + icon_size / 2.0, icon_size, MUTED, 1.0);
            }
            if !locked {
                let mut below = t + (FIELD_H + 8.0) * k;
                if c.attempts_left < crate::session::smartcard::ATTEMPTS {
                    let col = if c.attempts_left <= 1 { DANGER } else { SECONDARY };
                    let n = c.attempts_left;
                    centred(px, w, h, k, &format!("{n} attempt{} remaining", if n == 1 { "" } else { "s" }), 12.0, 400.0, below, col);
                    below += 16.0 * k;
                }
                let _ = below;
            } else {
                // the padlock, the message, what resets it and the countdown (tabular figures), then the disabled field below
                let y = t;
                osd::draw_vector_icon(px, w, h, "lock", cx, y + 10.0 * k, 20.0 * k, DANGER, 1.0);
                centred(px, w, h, k, "Card locked.", 13.0, 400.0, y + 24.0 * k, PRIMARY);
                centred(px, w, h, k, "Use password or contact administrator.", 13.0, 400.0, y + 42.0 * k, PRIMARY);
                centred(px, w, h, k, "Lockout resets after 30 seconds.", 12.0, 400.0, y + 62.0 * k, SECONDARY);
                let secs = c.lockout_left(now).unwrap_or(0);
                centred(px, w, h, k, &format!("0:{:02}", secs.min(59)), 12.0, 400.0, y + 78.0 * k, MUTED);
            }
            if let Some(r) = lay.password {
                link(px, w, h, k, r, LINK, c.link_hover, c.link_focus);
            }
        }
        Phase::Success => {
            // the check draws in over 140 ms and the label fades in with it
            let label = "Authenticated";
            let tw = text_w(label, 13.0 * k, 400.0);
            let total = 24.0 * k + 8.0 * k + tw;
            let x0 = cx - total / 2.0;
            let y = t + 6.0 * k;
            osd::draw_vector_icon(px, w, h, "check", x0 + 12.0 * k, y + 12.0 * k, 24.0 * k, ACCENT, fade);
            ssd_paint::draw_line(px, w, h, label, 13.0 * k, 400.0, x0 + 32.0 * k, tw + 4.0 * k, y + 3.0 * k, 18.0 * k, [PRIMARY[0], PRIMARY[1], PRIMARY[2]]);
        }
        Phase::Error(e) => {
            let (title, detail, label) = error_text(e);
            osd::draw_vector_icon(px, w, h, "alert-triangle", cx, t + 12.0 * k, 24.0 * k, DANGER, fade);
            centred(px, w, h, k, title, 13.0, 500.0, t + 28.0 * k, PRIMARY);
            let lines = wrap(&detail, 12.0 * k, 400.0, 272.0 * k);
            for (i, l) in lines.iter().enumerate() {
                centred(px, w, h, k, l, 12.0, 400.0, t + (48.0 + i as f32 * 16.0) * k, SECONDARY);
            }
            if let Some(r) = lay.action {
                link(px, w, h, k, r, label, c.link_hover, false);
            }
            if let Some(r) = lay.password {
                let l = if lay.action.is_some() { LINK } else { label };
                link(px, w, h, k, r, l, c.link_hover, c.link_focus);
            }
        }
    }
}

/// How many dots the field can show.
const PIN_DOTS: usize = crate::session::smartcard::PIN_MAX;
