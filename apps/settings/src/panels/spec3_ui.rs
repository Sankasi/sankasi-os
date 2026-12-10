//! BL3338, BL3339, BL3340: the visuals of the design team's Settings addendum (docs/design/settings-storage-about-channel.md): the Storage pane's
//! Clean Cache button, category bar, legend and large-files list with their two confirmation dialogs; the About pane's identity
//! additions (build date, update badge); the Updates pane's channel radio group, its Current chip and the Leaving-Stable dialog.
//! Geometry is the spec's, in logical px at 1x; colours are theme tokens.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::*;
use crate::storage_scan::{Category, Confirm};
use sankasi_toolkit::typography::{with_role_scaled, Role};
use sankasi_updates::preferences::UpdateChannel;

const ACCENT_FG: [u8; 3] = [255, 255, 255];

pub(super) fn role_text(buf: &mut Renderer, font: &mut FontCache, role: Role, x: i32, y: i32, text: &str, c: [u8; 3]) {
    with_role_scaled(role, font.role_scale(), |f| draw_text(buf, f, x, y, text, c));
}
pub(super) fn role_w(font: &mut FontCache, role: Role, text: &str) -> i32 {
    let mut w = 0;
    with_role_scaled(role, font.role_scale(), |f| w = f.measure(text).ceil() as i32);
    w
}
pub(super) fn tok(theme: &Theme, name: &str, fallback: [u8; 3]) -> [u8; 3] {
    theme.token(name).unwrap_or(fallback)
}
pub(super) fn accent(theme: &Theme) -> [u8; 3] {
    tok(theme, "accent", [53, 105, 189])
}
pub(super) fn danger(theme: &Theme) -> [u8; 3] {
    tok(theme, "danger", [217, 79, 79])
}
pub(super) fn text_muted(theme: &Theme) -> [u8; 3] {
    tok(theme, "muted", [146, 156, 168])
}
pub(super) fn text_secondary(theme: &Theme) -> [u8; 3] {
    tok(theme, "text_secondary", [190, 197, 205])
}
pub(super) fn border(theme: &Theme) -> [u8; 3] {
    tok(theme, "border", [41, 46, 54])
}
pub(super) fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

/// The keyboard ring (focus-ring section 2.2; BL4446 design): the toolkit's outline outside the element.
pub(super) fn ring(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32, radius: u32) {
    sankasi_toolkit::focus::draw_focus_ring_themed(buf, x as f32, y as f32, w as f32, h as f32, radius as f32, theme);
}

// ---- motion (look-and-feel section 9): the dialog's 360 ms entry and 80 ms exit, the badge's 140 ms entry, the toast ---------------

use std::time::{Duration, Instant};

pub const DIALOG_ENTER: Duration = Duration::from_millis(360); // `slow`
pub const DIALOG_EXIT: Duration = Duration::from_millis(80); // `instant`
pub const BADGE_ENTER: Duration = Duration::from_millis(140); // `fast`
pub const TOAST_ENTER: Duration = Duration::from_millis(140); // `fast`
pub const TOAST_HOLD: Duration = Duration::from_secs(2);
pub const TOAST_EXIT: Duration = Duration::from_millis(80); // `instant`

/// The standard ease (cubic-bezier 0.2, 0.8, 0.2, 1) as a close ease-out.
pub(super) fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

#[derive(Default)]
struct Motion {
    /// The dialog on screen and since when it has been (a new one starts its entry again).
    open: Option<(String, Instant)>,
    /// The dialog that just closed, with the rectangle it filled and when it closed (its 80 ms fade).
    ghost: Option<(Dialog, Instant)>,
    last: Option<Dialog>,
    badge_since: Option<Instant>,
}

thread_local! {
    static MOTION: std::cell::RefCell<Motion> = std::cell::RefCell::new(Motion::default());
}

/// Whether a dialog's entry or exit or the badge's entry or the toast is moving (the window draws again while it is).
pub fn animating(now: Instant) -> bool {
    let dialog = MOTION.with(|m| {
        let m = m.borrow();
        m.open.as_ref().is_some_and(|(_, t)| now.saturating_duration_since(*t) < DIALOG_ENTER) || m.ghost.as_ref().is_some_and(|(_, t)| now.saturating_duration_since(*t) < DIALOG_EXIT)
    });
    let badge = MOTION.with(|m| m.borrow().badge_since.is_some_and(|t| now.saturating_duration_since(t) < BADGE_ENTER));
    dialog || badge || toast_phase(now).is_some()
}

/// Draw `draw` and then show it at `scale` about its centre, shifted by (`dx`, `dy`) logical px, at `alpha` over what was there: the
/// frame's pixels in `rect` (x, y, w, h logical) are the "under" layer and the freshly drawn ones the "over" layer.
pub(super) fn animated(buf: &mut Renderer, rect: (i32, i32, i32, i32), scale: f32, alpha: f32, dx: i32, dy: i32, draw: impl FnOnce(&mut Renderer)) {
    let (bw, _bh) = buf.size();
    let (pw, ph) = buf.size_px();
    let k = if bw == 0 { 1.0 } else { pw as f32 / bw as f32 };
    let px = |v: i32| (v as f32 * k).round() as i32;
    let (rx, ry) = (px(rect.0).max(0), px(rect.1).max(0));
    let (rw, rh) = ((px(rect.2) as u32).min(pw.saturating_sub(rx as u32)) as i32, (px(rect.3) as u32).min(ph.saturating_sub(ry as u32)) as i32);
    if rw <= 0 || rh <= 0 {
        draw(buf);
        return;
    }
    let grab = |buf: &Renderer| -> Vec<u32> {
        let p = buf.pixels();
        (0..rh).flat_map(|j| (0..rw).map(move |i| (i, j))).map(|(i, j)| p[((ry + j) as u32 * pw + (rx + i) as u32) as usize]).collect()
    };
    let under = grab(buf);
    draw(buf);
    let over = grab(buf);
    let (cx, cy) = (rw as f32 / 2.0, rh as f32 / 2.0);
    let (ddx, ddy) = (dx as f32 * k, dy as f32 * k);
    let p = buf.pixels_mut();
    for j in 0..rh {
        for i in 0..rw {
            let (sx, sy) = (cx + (i as f32 - cx - ddx) / scale, cy + (j as f32 - cy - ddy) / scale);
            let u = under[(j * rw + i) as usize];
            let o = if sx >= 0.0 && sy >= 0.0 && (sx as i32) < rw && (sy as i32) < rh { over[(sy as i32 * rw + sx as i32) as usize] } else { u };
            let mixc = |sh: u32| {
                let (a, b) = (((u >> sh) & 255) as f32, ((o >> sh) & 255) as f32);
                (a + (b - a) * alpha).round().clamp(0.0, 255.0) as u32
            };
            p[((ry + j) as u32 * pw + (rx + i) as u32) as usize] = (mixc(16) << 16) | (mixc(8) << 8) | mixc(0);
        }
    }
}

/// The toast "Build details copied." at `now`: (opacity, y offset in px) while it is on, None otherwise. It comes in over 140 ms (opacity
/// and a rise of 8 px), stays two seconds from the copy and leaves over 80 ms. Reduce motion shows it without either.
pub fn toast_phase(now: Instant) -> Option<(f32, i32)> {
    let since = super::copied_since()?;
    let t = now.checked_duration_since(since)?;
    if t < TOAST_ENTER {
        let p = ease(t.as_secs_f32() / TOAST_ENTER.as_secs_f32());
        Some((p, ((1.0 - p) * 8.0).round() as i32))
    } else if t < TOAST_HOLD {
        Some((1.0, 0))
    } else if t < TOAST_HOLD + TOAST_EXIT {
        Some((1.0 - (t - TOAST_HOLD).as_secs_f32() / TOAST_EXIT.as_secs_f32(), 0))
    } else {
        None
    }
}

// ---- the confirmation dialog (storage 1.2 / 1.3.3, channel 3.4) -----------------------------------------------------------------

pub const DIALOG_W: u32 = 400;

/// What a dialog says and does.
#[derive(Clone, Debug, PartialEq)]
pub struct Dialog {
    pub title: String,
    pub body: String,
    /// The amount line ("12.4 MB will be freed."), when there is one.
    pub amount: Option<String>,
    pub cancel: String,
    pub confirm: String,
    /// The confirm button is `danger` (a deletion), else `accent`.
    pub danger: bool,
    pub on_cancel: Act,
    pub on_confirm: Act,
    /// The dialog's width and its side padding (400 and 20, the reset dialog 420 and 24), and an optional bulleted list under the body.
    pub width: u32,
    pub pad: i32,
    pub list: Vec<String>,
}

thread_local! {
    /// The button with the keyboard focus: Cancel (false) at first, Clean/Delete/Switch (true) after Tab.
    static FOCUS_CONFIRM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LAST_KEY: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

fn name_of(p: &std::path::Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

/// The dialog the pane is asking, if any: the storage questions (one at a time) and Leaving-Stable.
pub fn current_dialog() -> Option<Dialog> {
    // BL3472: Reset to Defaults asks first, listing what would change
    if let Some((pane, state, changed)) = crate::pane_reset::dialog() {
        if state.is_visible() {
            let mut list: Vec<String> = changed.iter().take(8).map(|c| c.label.to_string()).collect();
            if changed.len() > 8 {
                list.push(format!("and {} more", changed.len() - 8));
            }
            return Some(Dialog {
                title: format!("Reset {pane} to defaults?"),
                body: "These settings will change:".into(),
                amount: None,
                cancel: "Cancel".into(),
                confirm: "Reset".into(),
                danger: false,
                on_cancel: Act::PaneResetCancel,
                on_confirm: Act::PaneResetConfirm,
                width: 420,
                pad: 24,
                list,
            });
        }
    }
    if let Some(ch) = crate::update_channel::leaving() {
        let name = ch.label();
        return Some(Dialog {
            title: format!("Switch to {name}?"),
            body: format!("You are leaving the Stable channel. {name} builds may be less reliable. You can switch back at any time."),
            amount: None,
            cancel: "Stay on Stable".into(),
            confirm: format!("Switch to {name}"),
            danger: false,
            on_cancel: Act::ChannelCancel,
            on_confirm: Act::ChannelConfirm,
            width: DIALOG_W,
            pad: 20,
            list: Vec::new(),
        });
    }
    match crate::storage_scan::confirm_state() {
        Confirm::None => None,
        Confirm::Clean(bytes) => Some(Dialog {
            title: "Clean Cache".into(),
            body: "This will clear application caches in ~/.cache and XDG_CACHE_HOME.".into(),
            amount: Some(format!("{} will be freed.", crate::system_info::format_bytes(bytes))),
            cancel: "Cancel".into(),
            confirm: "Clean".into(),
            danger: false,
            on_cancel: Act::StorageCancel,
            on_confirm: Act::StorageConfirm,
            width: DIALOG_W,
            pad: 20,
            list: Vec::new(),
        }),
        Confirm::Delete(i) => {
            let file = crate::storage_scan::displayed().get(i).cloned()?;
            Some(Dialog {
                title: "Delete File".into(),
                body: format!("Delete '{}' ({})? This cannot be undone.", name_of(&file.path), crate::system_info::format_bytes(file.size)),
                amount: None,
                cancel: "Cancel".into(),
                confirm: "Delete".into(),
                danger: true,
                on_cancel: Act::StorageCancel,
                on_confirm: Act::StorageConfirm,
                width: DIALOG_W,
                pad: 20,
                list: Vec::new(),
            })
        }
    }
}

/// Whether a dialog is open (the window sends it the keys).
pub fn dialog_open() -> bool {
    current_dialog().is_some()
}

/// Tab moves between the two buttons, Enter takes the focused one, Esc is Cancel. Returns whether the key was the dialog's.
pub fn dialog_key(keycode: u32) -> Option<Result<String, String>> {
    let d = current_dialog()?;
    match keycode {
        sankasi_toolkit::focus::KEY_TAB => {
            FOCUS_CONFIRM.with(|f| f.set(!f.get()));
            Some(Ok("dialog focus".into()))
        }
        sankasi_toolkit::focus::KEY_ESC => {
            FOCUS_CONFIRM.with(|f| f.set(false));
            Some(hits::perform(&d.on_cancel))
        }
        sankasi_toolkit::focus::KEY_ENTER => {
            let confirm = FOCUS_CONFIRM.with(|f| f.replace(false));
            Some(hits::perform(if confirm { &d.on_confirm } else { &d.on_cancel }))
        }
        _ => None,
    }
}

/// Wrap `text` into lines of at most `max` px.
fn wrap(font: &mut FontCache, role: Role, text: &str, max: i32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if cur.is_empty() || role_w(font, role, &cand) <= max {
            cur = cand;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// The dialog's height for its body wrap: 24 + title 24 + 8 + body + (8 + 20 amount) + 16 + 32 buttons + 24, at least 180.
pub fn dialog_height(body_lines: usize, amount: bool) -> u32 {
    dialog_height_ex(body_lines, amount, 0)
}

/// `dialog_height` with a bulleted list of `list` items under the body (12 above it, 18 px items 8 apart, 24 before the buttons).
pub fn dialog_height_ex(body_lines: usize, amount: bool, list: usize) -> u32 {
    let list_h = if list > 0 { 12 + 18 * list as u32 + 8 * (list as u32 - 1) + 24 } else { 16 };
    (24 + 24 + 8 + 18 * body_lines as u32 + if amount { 8 + 20 } else { 0 } + list_h + 32 + 24).max(180)
}

/// The rectangle a dialog (and its shadow) fills, in the pane (`x`, `y`, `w`).
fn dialog_rect(font: &mut FontCache, d: &Dialog, x: i32, y: i32, w: u32) -> (i32, i32, i32, i32) {
    let h = dialog_height_ex(wrap(font, Role::Body, &d.body, d.width as i32 - 2 * d.pad).len(), d.amount.is_some(), d.list.len()) as i32;
    (x + (w.saturating_sub(d.width)) as i32 / 2 - 8, y + 40 - 8, d.width as i32 + 16, h + 36)
}

/// Draw the open dialog, centred in the pane (`x`, `y`, `w`): it comes in over 360 ms (scale 0.96 to 1.0 with the opacity, Reduce motion
/// at once), and when it closes it fades out over 80 ms.
pub fn draw_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) {
    let now = Instant::now();
    let reduced = theme.reduce_motion;
    let Some(d) = current_dialog() else {
        // closed: a ghost of the last one fades for 80 ms (opacity only)
        let ghost = MOTION.with(|m| {
            let mut m = m.borrow_mut();
            if m.open.take().is_some() {
                if let Some(last) = m.last.take() {
                    m.ghost = Some((last, now));
                }
            }
            m.ghost.clone()
        });
        if let Some((last, closed)) = ghost {
            let t = now.saturating_duration_since(closed);
            if reduced || t >= DIALOG_EXIT {
                MOTION.with(|m| m.borrow_mut().ghost = None);
            } else {
                let rect = dialog_rect(font, &last, x, y, w);
                let alpha = 1.0 - t.as_secs_f32() / DIALOG_EXIT.as_secs_f32();
                let keep = hits::len();
                animated(buf, rect, 1.0, alpha, 0, 0, |b| draw_dialog_body(b, theme, font, x, y, w, &last));
                hits::truncate(keep);
            }
        }
        return;
    };
    let key = format!("{}|{}", d.title, d.body);
    let since = MOTION.with(|m| {
        let mut m = m.borrow_mut();
        m.ghost = None;
        m.last = Some(d.clone());
        match &m.open {
            Some((k, t)) if *k == key => *t,
            _ => {
                m.open = Some((key, now));
                now
            }
        }
    });
    let t = now.saturating_duration_since(since);
    if reduced || t >= DIALOG_ENTER {
        draw_dialog_body(buf, theme, font, x, y, w, &d);
    } else {
        let p = ease(t.as_secs_f32() / DIALOG_ENTER.as_secs_f32());
        let rect = dialog_rect(font, &d, x, y, w);
        animated(buf, rect, 0.96 + 0.04 * p, p, 0, 0, |b| draw_dialog_body(b, theme, font, x, y, w, &d));
    }
}

fn draw_dialog_body(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, d: &Dialog) {
    let dw = d.width;
    let lines = wrap(font, Role::Body, &d.body, dw as i32 - 2 * d.pad);
    let h = dialog_height_ex(lines.len(), d.amount.is_some(), d.list.len());
    let dx = x + (w.saturating_sub(dw)) as i32 / 2;
    let dy = y + 40;
    note_bottom(dy + h as i32 + 24);
    // elevation (e4: a contact shadow and a wide soft one), the 1 px border and the popover surface
    sankasi_toolkit::glass::blend_rounded(buf, dx - 6, dy + 10, dw + 12, h + 12, 26, [0, 0, 0], 0.16);
    sankasi_toolkit::glass::blend_rounded(buf, dx, dy + 1, dw, h, 20, [0, 0, 0], 0.18);
    buf.fill_rounded_rect(dx, dy, dw, h, 20, border(theme));
    buf.fill_rounded_rect(dx + 1, dy + 1, dw - 2, h - 2, 19, tok(theme, "popover", [35, 38, 45]));
    let (tx, primary) = (dx + d.pad, tok(theme, "text_primary", theme.fg));
    role_text(buf, font, Role::Title3, tx, dy + 24, &d.title, primary);
    let mut cy = dy + 56;
    for l in &lines {
        role_text(buf, font, Role::Body, tx, cy, l, text_secondary(theme));
        cy += 18;
    }
    if let Some(a) = &d.amount {
        role_text(buf, font, Role::Headline, tx, cy + 8, a, primary);
    }
    // the changed-settings list: bullets in text_muted, items in text_primary, 12 px under the intro and 8 px apart
    if !d.list.is_empty() {
        cy += 12;
        for item in &d.list {
            role_text(buf, font, Role::Body, tx + 4, cy, "\u{2022}", text_muted(theme));
            role_text(buf, font, Role::Body, tx + 4 + 14, cy, item, primary);
            cy += 18 + 8;
        }
    }
    // the buttons: 32 px high, min 100 wide, 16 px padding, 8 apart, right-aligned, Cancel first
    let bw = |font: &mut FontCache, label: &str| (role_w(font, Role::Headline, label) + 32).max(100) as u32;
    let (cw, kw) = (bw(font, &d.cancel), bw(font, &d.confirm));
    let by = dy + h as i32 - 24 - 32;
    let kx = dx + dw as i32 - d.pad - kw as i32;
    let cx = kx - 8 - cw as i32;
    let focus_confirm = FOCUS_CONFIRM.with(|f| f.get());
    // Cancel: ghost, 1 px border, text_action label
    buf.fill_rounded_rect(cx, by, cw, 32, 6, border(theme));
    buf.fill_rounded_rect(cx + 1, by + 1, cw - 2, 30, 5, tok(theme, "popover", [35, 38, 45]));
    let lw = role_w(font, Role::Headline, &d.cancel);
    role_text(buf, font, Role::Headline, cx + (cw as i32 - lw) / 2, by + 6, &d.cancel, theme.text_action());
    hits::add(cx, by, cw, 32, d.on_cancel.clone());
    // the confirm button: accent, or danger for a deletion
    let fill = if d.danger { danger(theme) } else { accent(theme) };
    buf.fill_rounded_rect(kx, by, kw, 32, 6, fill);
    let lw = role_w(font, Role::Headline, &d.confirm);
    role_text(buf, font, Role::Headline, kx + (kw as i32 - lw) / 2, by + 6, &d.confirm, ACCENT_FG);
    hits::add(kx, by, kw, 32, d.on_confirm.clone());
    // initial focus is Cancel (it prevents an accidental clean or switch); Tab moves it to the confirm button
    if focus_confirm {
        ring(buf, theme, kx, by, kw, 32, 5);
    } else {
        ring(buf, theme, cx, by, cw, 32, 5);
    }
}

// ---- Storage (part 1) -----------------------------------------------------------------------------------------------------------

/// The categorical palette of the breakdown bar (the theme's `categorical_1..5` when it has them).
fn category_colour(theme: &Theme, i: usize) -> [u8; 3] {
    const FALLBACK: [[u8; 3]; 5] = [[53, 105, 189], [62, 160, 140], [196, 138, 60], [150, 110, 190], [110, 120, 130]];
    theme.token(&format!("categorical_{}", i + 1)).unwrap_or(FALLBACK[i])
}

/// The "Clean Cache" button (1.1): 28 px high, 12 px padding, radius 6, accent fill, right end of the headline row. `(x, y)` is the
/// row's top-right corner; returns the button's left edge.
pub fn draw_clean_cache_button(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, right: i32, y: i32) -> i32 {
    let label = "Clean Cache";
    let w = (role_w(font, Role::Headline, label) + 24) as u32;
    let x = right - w as i32;
    let state = hits::interaction(x, y, w, 28);
    let fill = if state.pressed { tok(theme, "accent_press", accent(theme)) } else if state.hovered { tok(theme, "accent_hover", accent(theme)) } else { accent(theme) };
    buf.fill_rounded_rect(x, y, w, 28, 6, fill);
    role_text(buf, font, Role::Headline, x + 12, y + 4, label, ACCENT_FG);
    hits::add(x, y, w, 28, Act::StorageCleanCache);
    x
}

/// The stacked category bar (24 px, radius 6, segments proportional with at least 4 px) and its legend (12 px swatches, caption labels
/// and tabular sizes, 16 px apart, wrapping at the pane width). Returns the bottom y.
pub fn draw_breakdown(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, b: &crate::storage_scan::Breakdown) -> i32 {
    let total = b.total().max(1);
    let (bar_y, bar_h) = (y, 24u32);
    // the track, then each segment from the left, clipped to the track's rounded ends
    buf.fill_rounded_rect(x, bar_y, w, bar_h, 6, tok(theme, "surface_variant", theme.panel));
    let mut widths: Vec<i32> = b.sizes.iter().map(|s| if *s == 0 { 0 } else { (((*s as f64 / total as f64) * w as f64).round() as i32).max(4) }).collect();
    let over: i32 = widths.iter().sum::<i32>() - w as i32;
    if over > 0 {
        if let Some(big) = widths.iter_mut().max_by_key(|v| **v) {
            *big -= over;
        }
    }
    let mut sx = x;
    for (i, sw) in widths.iter().enumerate() {
        if *sw > 0 {
            let c = category_colour(theme, i);
            let (first, last) = (sx == x, i == widths.iter().rposition(|v| *v > 0).unwrap_or(0));
            if first || last {
                buf.fill_rounded_rect(sx, bar_y, *sw as u32, bar_h, 6, c);
                if !first {
                    buf.fill_rect(sx, bar_y, (*sw as u32).min(8), bar_h, c);
                }
                if !last {
                    buf.fill_rect(sx + *sw - (*sw).min(8), bar_y, (*sw as u32).min(8), bar_h, c);
                }
            } else {
                buf.fill_rect(sx, bar_y, *sw as u32, bar_h, c);
            }
            // the segment is a button: hover lays the `hover` token over it at 20 %, a click lists that category's biggest files
            if hits::interaction(sx, bar_y, *sw as u32, bar_h).hovered {
                sankasi_toolkit::glass::blend_rounded(buf, sx, bar_y, *sw as u32, bar_h, 0, tok(theme, "hover", [255, 255, 255]), 0.20);
            }
            hits::add(sx, bar_y, *sw as u32, bar_h, Act::StorageCategory(i));
            sx += *sw;
        }
    }
    // the legend
    let mut lx = x;
    let mut ly = bar_y + bar_h as i32 + 12;
    for (i, cat) in Category::ALL.iter().enumerate() {
        let size = crate::system_info::format_bytes(b.sizes[i]);
        let label_w = role_w(font, Role::Caption, cat.label());
        let size_w = role_w(font, Role::Caption, &size);
        let item_w = 12 + 6 + label_w + 6 + size_w;
        if lx + item_w > x + w as i32 && lx > x {
            lx = x;
            ly += 20;
        }
        buf.fill_rounded_rect(lx, ly + 2, 12, 12, 4, category_colour(theme, i));
        role_text(buf, font, Role::Caption, lx + 18, ly, cat.label(), text_secondary(theme));
        role_text(buf, font, Role::Caption, lx + 18 + label_w + 6, ly, &size, text_muted(theme));
        lx += item_w + 16;
    }
    note_bottom(ly + 16);
    ly + 16
}

/// `3 mo ago`, `2 d ago`: the file's age.
pub fn age_label(secs: u64) -> String {
    const DAY: u64 = 86_400;
    match secs {
        s if s < 3_600 => format!("{} min ago", (s / 60).max(1)),
        s if s < DAY => format!("{} h ago", s / 3_600),
        s if s < 30 * DAY => format!("{} d ago", s / DAY),
        s if s < 365 * DAY => format!("{} mo ago", s / (30 * DAY)),
        s => format!("{} y ago", s / (365 * DAY)),
    }
}

/// The text cut at the start with a leading ellipsis to fit `max` px.
fn lead_ellipsis(font: &mut FontCache, role: Role, text: &str, max: i32) -> String {
    if role_w(font, role, text) <= max {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    for cut in 1..chars.len() {
        let cand = format!("\u{2026}{}", chars[cut..].iter().collect::<String>());
        if role_w(font, role, &cand) <= max {
            return cand;
        }
    }
    "\u{2026}".into()
}

fn trail_ellipsis(font: &mut FontCache, role: Role, text: &str, max: i32) -> String {
    if role_w(font, role, text) <= max {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    for keep in (1..chars.len()).rev() {
        let cand = format!("{}\u{2026}", chars[..keep].iter().collect::<String>());
        if role_w(font, role, &cand) <= max {
            return cand;
        }
    }
    "\u{2026}".into()
}

/// The large-files list (1.3): the header row, then up to ten 36 px rows (Name, Path, Size, Age, Reveal and Delete), or the empty line.
/// Returns the bottom y.
pub fn draw_large_files(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, files: &[crate::storage_scan::LargeFile]) -> i32 {
    let title = match crate::storage_scan::selected_category() {
        Some(c) => format!("{} files", c.label()),
        None => "Large files".to_string(),
    };
    let top = y;
    let bottom = draw_large_files_inner(buf, theme, font, x, y, w, files, &title);
    // a click on the "Large files" suggestion marks the list for four seconds: a 2 px accent border (radius 14) over an 8 % wash
    if crate::storage_scan::highlighting() {
        sankasi_toolkit::glass::blend_rounded(buf, x - 4, top - 4, w + 8, (bottom - top + 8) as u32, 14, accent(theme), 0.08);
        sankasi_toolkit::focus::draw_focus_ring_rect(buf, (x - 4) as f32, (top - 4) as f32, (w + 8) as f32, (bottom - top + 8) as f32, 14.0, accent(theme));
    }
    bottom
}

fn draw_large_files_inner(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, files: &[crate::storage_scan::LargeFile], title: &str) -> i32 {
    draw_section_header(buf, font, x, y, title, theme);
    let mut cy = y + section_h();
    if files.is_empty() {
        draw_card(buf, theme, x, cy, w, 36);
        let msg = if crate::storage_scan::selected_category().is_some() { "No files in this category." } else { "No large files found." };
        let mw = role_w(font, Role::Body, msg);
        role_text(buf, font, Role::Body, x + (w as i32 - mw) / 2, cy + 9, msg, text_muted(theme));
        return cy + 36;
    }
    // the column heads (not interactive): Name, Path, Size, Age
    let (actions_w, age_w, size_w, path_w) = (120, 72, 72, 200);
    let right = x + w as i32 - 12;
    let (_actions_x, age_x, size_x) = (right - actions_w, right - actions_w - age_w, right - actions_w - age_w - size_w);
    let path_x = size_x - 12 - path_w;
    for (label, hx, align_right, width) in [("NAME", x + 12, false, 0), ("PATH", path_x, false, 0), ("SIZE", size_x, true, size_w), ("AGE", age_x, true, age_w)] {
        let lw = role_w(font, Role::Caption, label);
        role_text(buf, font, Role::Caption, if align_right { hx + width - lw } else { hx }, cy + 10, label, text_muted(theme));
    }
    cy += 36;
    for (i, f) in files.iter().take(crate::storage_scan::LARGE_LIMIT).enumerate() {
        let ry = cy + i as i32 * 36;
        let hover = hits::interaction(x, ry, w, 36).hovered;
        if hover {
            sankasi_toolkit::glass::blend_rounded(buf, x, ry, w, 36, 10, tok(theme, "hover", [37, 42, 50]), 1.0);
        }
        let name_max = (path_x - 12 - (x + 12)).max(40);
        let name = trail_ellipsis(font, Role::Body, &name_of(&f.path), name_max);
        role_text(buf, font, Role::Body, x + 12, ry + 9, &name, tok(theme, "text_primary", theme.fg));
        let dir = f.path.parent().map(|p| p.display().to_string()).unwrap_or_default();
        let dir = lead_ellipsis(font, Role::Mono, &dir, path_w);
        role_text(buf, font, Role::Mono, path_x, ry + 9, &dir, text_muted(theme));
        let size = crate::system_info::format_bytes(f.size);
        let sw = role_w(font, Role::Caption, &size);
        role_text(buf, font, Role::Caption, size_x + size_w - sw, ry + 10, &size, text_secondary(theme));
        let age = f.modified_secs_ago.map(age_label).unwrap_or_default();
        let aw = role_w(font, Role::Caption, &age);
        role_text(buf, font, Role::Caption, age_x + age_w - aw, ry + 10, &age, text_muted(theme));
        // Reveal (ghost, text_action) and Delete (ghost, danger border at 40 %, danger label): 24 px high, 8 px padding, radius 4
        let dw = role_w(font, Role::Caption, "Delete") + 16;
        let rw = role_w(font, Role::Caption, "Reveal") + 16;
        let del_x = right - dw;
        let rev_x = del_x - 8 - rw;
        let by = ry + 6;
        buf.fill_rounded_rect(rev_x, by, rw as u32, 24, 4, border(theme));
        buf.fill_rounded_rect(rev_x + 1, by + 1, rw as u32 - 2, 22, 3, if hits::interaction(rev_x, by, rw as u32, 24).hovered { tok(theme, "hover", [37, 42, 50]) } else { tok(theme, "panel", theme.panel) });
        role_text(buf, font, Role::Caption, rev_x + 8, by + 4, "Reveal", theme.text_action());
        hits::add(rev_x, by, rw as u32, 24, Act::StorageReveal(i));
        let dc = danger(theme);
        let dh = hits::interaction(del_x, by, dw as u32, 24).hovered;
        buf.fill_rounded_rect(del_x, by, dw as u32, 24, 4, mix(tok(theme, "panel", theme.panel), dc, 0.40));
        buf.fill_rounded_rect(del_x + 1, by + 1, dw as u32 - 2, 22, 3, mix(tok(theme, "panel", theme.panel), dc, if dh { 0.12 } else { 0.0 }));
        role_text(buf, font, Role::Caption, del_x + 8, by + 4, "Delete", dc);
        hits::add(del_x, by, dw as u32, 24, Act::StorageDeleteLarge(i));
    }
    let bottom = cy + files.len().min(crate::storage_scan::LARGE_LIMIT) as i32 * 36;
    note_bottom(bottom);
    bottom
}

/// The five suggestions in priority order (4.3): their label, the savings and what a click does. Rows with nothing to save are left out.
pub fn suggestion_rows(s: &crate::storage_scan::Suggestions) -> Vec<(u8, &'static str, &'static str, u64)> {
    let all: [(u8, &'static str, &'static str, u64); 5] = [
        (0, "Temporary files", "trash", s.temp),
        (1, "Large files", "search", s.large.bytes),
        (2, "Unused applications", "apps", s.unused.bytes),
        (3, "Duplicate files", "copy", s.duplicates.bytes),
        (4, "Old downloads", "download", s.old_downloads.bytes),
    ];
    all.into_iter().filter(|r| r.3 > 0).take(5).collect()
}

/// The leading icon of a suggestion row, 18 px, in `text_secondary` (the icon theme's name, else a plain outline).
fn suggestion_icon(buf: &mut Renderer, theme: &Theme, kind: &str, x: i32, y: i32) {
    let names: &[&str] = match kind {
        "trash" => &["trash-can-outline", "user-trash-symbolic", "user-trash"],
        "search" => &["document-search", "edit-find-symbolic", "system-search"],
        "apps" => &["app-box-outline", "applications-other-symbolic", "applications-all"],
        "copy" => &["copy-stack", "edit-copy-symbolic", "edit-copy"],
        _ => &["download-archive", "folder-download-symbolic", "folder-download"],
    };
    let fg = text_secondary(theme);
    let scale = buf.scale();
    for n in names {
        if let Some(b) = sankasi_toolkit::icon_theme::render_scaled(n, 18, scale, fg) {
            sankasi_toolkit::icons::blit_icon(buf, &b, x, y);
            return;
        }
    }
    buf.fill_rounded_rect(x + 2, y + 2, 14, 14, 3, fg);
    buf.fill_rounded_rect(x + 3, y + 3, 12, 12, 2, tok(theme, "panel", theme.panel));
}

/// "CLEANUP SUGGESTIONS" (4.3): up to five 36 px rows (18 px icon, body label, caption savings). Returns the bottom y.
pub fn draw_suggestions(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, s: &crate::storage_scan::Suggestions) -> i32 {
    draw_section_header(buf, font, x, y, "Cleanup suggestions", theme);
    let mut ry = y + section_h();
    let rows = suggestion_rows(s);
    if rows.is_empty() {
        role_text(buf, font, Role::Body, x, ry + 8, "Nothing to clean up.", text_muted(theme));
        return ry + 36;
    }
    for (i, (id, label, icon, bytes)) in rows.iter().enumerate() {
        let hovered = hits::interaction(x, ry, w, 36).hovered;
        if hovered {
            sankasi_toolkit::glass::blend_rounded(buf, x, ry, w, 36, 10, tok(theme, "hover", [37, 42, 50]), 1.0);
        }
        suggestion_icon(buf, theme, icon, x + 12, ry + 9);
        role_text(buf, font, Role::Body, x + 12 + 18 + 8, ry + 9, label, tok(theme, "text_primary", theme.fg));
        let size = crate::system_info::format_bytes(*bytes);
        let sw = role_w(font, Role::Caption, &size);
        role_text(buf, font, Role::Caption, x + w as i32 - 12 - sw, ry + 10, &size, text_muted(theme));
        hits::add(x, ry, w, 36, Act::StorageSuggestion(*id));
        let _ = i;
        ry += 36;
    }
    note_bottom(ry);
    ry
}

/// The Storage pane's additions (called by `draw_storage` below its mount list): the category breakdown, the large files, the outcome of
/// the last cleanup and the open dialog. Returns the bottom y.
pub fn draw_storage_additions(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, pane_y: i32, y: i32, w: u32) -> i32 {
    crate::storage_scan::ensure_started();
    let mut cy = y;
    match crate::storage_scan::snapshot() {
        Some(scan) => {
            draw_section_header(buf, font, x, cy, "Usage breakdown", theme);
            cy = draw_breakdown(buf, theme, font, x, cy + section_h(), w, &scan.breakdown) + 24;
            if let Some(msg) = crate::storage_scan::last_message() {
                let fitted = fit_row_text(font, &msg, w);
                role_text(buf, font, Role::Caption, x, cy - 12, &fitted, text_secondary(theme));
                cy += 16;
            }
            cy = draw_suggestions(buf, theme, font, x, cy, w, &scan.suggestions) + 24;
            cy = draw_large_files(buf, theme, font, x, cy, w, &crate::storage_scan::displayed()) + 24;
        }
        None => {
            draw_section_header(buf, font, x, cy, "Usage breakdown", theme);
            role_text(buf, font, Role::Body, x, cy + section_h() + 4, "Scanning\u{2026}", text_muted(theme));
            cy += section_h() + 32;
        }
    }
    draw_dialog(buf, theme, font, x, pane_y, w);
    cy
}

// ---- Updates (part 3) -----------------------------------------------------------------------------------------------------------

/// The channel radio group (3.2) with the Current chip (3.3) and the check's spinner (3.5). Returns the bottom y.
pub fn draw_channel_section(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) -> i32 {
    draw_section_header(buf, font, x, y, "Update channel", theme);
    // 3.5: a 12 px spinner 8 px right of the header while the check the switch started runs
    let checking = crate::about_updates::with(|f| f.checking());
    if checking {
        let hw = role_w(font, Role::Overline, "UPDATE CHANNEL");
        let (cx, cy) = (x + hw + 8 + 6, y + 7);
        let turn = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0) % 1000) as f32 / 1000.0 * std::f32::consts::TAU;
        for i in 0..8 {
            let a = turn - i as f32 * 0.18;
            let c = mix(tok(theme, "panel", theme.panel), text_muted(theme), 1.0 - i as f32 / 8.0);
            buf.fill_circle((cx as f32 + 5.0 * a.cos()).round() as i32, (cy as f32 + 5.0 * a.sin()).round() as i32, 1, c);
        }
    }
    let current = crate::update_channel::current_real();
    let mut ry = y + section_h();
    for ch in UpdateChannel::ALL {
        let selected = ch == current;
        let state = hits::interaction(x, ry, w, 44);
        if state.hovered {
            sankasi_toolkit::glass::blend_rounded(buf, x, ry, w, 44, 10, tok(theme, "hover", [37, 42, 50]), 1.0);
        }
        // the radio: 18 px, a 2 px border (accent when selected) and a 10 px accent dot
        let (rx, rcy) = (x + 12 + 9, ry + 22);
        let ring_c = if selected { accent(theme) } else { border(theme) };
        buf.fill_circle(rx, rcy, 9, ring_c);
        buf.fill_circle(rx, rcy, 7, tok(theme, "panel", theme.panel));
        if selected {
            buf.fill_circle(rx, rcy, 5, accent(theme));
        }
        let tx = x + 12 + 18 + 12;
        role_text(buf, font, Role::Headline, tx, ry + 4, ch.label(), tok(theme, "text_primary", theme.fg));
        let desc_max = w as i32 - (tx - x) - 12 - if selected { 70 } else { 0 };
        let desc = trail_ellipsis(font, Role::Caption, ch.description(), desc_max);
        role_text(buf, font, Role::Caption, tx, ry + 24, &desc, text_secondary(theme));
        if selected {
            // the Current chip: a pill 18 px high, 6 px padding, accent at 12 %, text_action label
            let cw = role_w(font, Role::Caption, "Current") + 12;
            let chip_x = x + w as i32 - 12 - 8 - cw;
            sankasi_toolkit::glass::blend_rounded(buf, chip_x, ry + 13, cw as u32, 18, 9, accent(theme), 0.12);
            role_text(buf, font, Role::Caption, chip_x + 6, ry + 14, "Current", theme.text_action());
        }
        hits::add(x, ry, w, 44, Act::ChannelPick(ch));
        ry += 44 + 4;
    }
    note_bottom(ry);
    ry
}

// ---- About (part 2) -------------------------------------------------------------------------------------------------------------

/// The build date and the update badge on the identity line (2.2): the build date in caption `text_muted`, and while a newer version is
/// known the pill "Update available" 12 px right of it. `(x, y)` is where the version line's text starts (its first baseline row);
/// `after` is the x the version text ends at. Returns the x after what was drawn.
pub fn draw_identity_extras(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, after: i32, y: i32) -> i32 {
    let release = crate::os_version::OsRelease::load();
    let mut x = after;
    if let Some(date) = release.build_id.as_deref().and_then(crate::os_version::build_date) {
        let label = format!("Built {date}");
        role_text(buf, font, Role::Caption, x + 8, y + 6, &label, text_muted(theme));
        x += 8 + role_w(font, Role::Caption, &label);
    }
    if crate::os_version::newer_version().is_none() {
        MOTION.with(|m| m.borrow_mut().badge_since = None);
    } else {
        let label = "Update available";
        let w = (role_w(font, Role::Caption, label) + 16) as u32;
        let bx = x + 12;
        let now = Instant::now();
        let since = MOTION.with(|m| *m.borrow_mut().badge_since.get_or_insert(now));
        let t = now.saturating_duration_since(since);
        // a pill: the accent at 16 % with a 1 px accent edge at 40 %
        let panel = tok(theme, "panel", theme.panel);
        let reduced = theme.reduce_motion;
        let draw_pill = |buf: &mut Renderer, font: &mut FontCache| {
            buf.fill_rounded_rect(bx, y + 4, w, 20, 10, mix(panel, accent(theme), 0.40));
            buf.fill_rounded_rect(bx + 1, y + 5, w - 2, 18, 9, mix(panel, accent(theme), 0.16));
            role_text(buf, font, Role::Caption, bx + 8, y + 6, label, theme.text_action());
        };
        if reduced || t >= BADGE_ENTER {
            draw_pill(buf, font);
        } else {
            // the `fast` entry: the opacity comes up and the pill slides in from 4 px to its left
            let p = ease(t.as_secs_f32() / BADGE_ENTER.as_secs_f32());
            animated(buf, (bx - 8, y, w as i32 + 16, 28), 1.0, p, ((1.0 - p) * -4.0).round() as i32, 0, |b| draw_pill(b, font));
        }
        hits::add(bx, y + 4, w, 20, Act::OpenUpdatesPane);
        x = bx + w as i32;
    }
    x
}

/// "Build details copied." over the window's bottom-right corner, with the section 9 timing of `toast_phase` (nothing when it is over).
pub fn draw_copy_toast(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, now: Instant) {
    let Some((alpha, dy)) = (if theme.reduce_motion { super::copied_showing(now).then_some((1.0, 0)) } else { toast_phase(now) }) else { return };
    let (ww, wh) = buf.size();
    let text = "Build details copied.";
    let tw = role_w(font, Role::Body, text);
    let (toast_w, toast_h) = (tw + 32, 40);
    let (tx, ty) = (ww as i32 - toast_w - 16, wh as i32 - toast_h - 16);
    animated(buf, (tx - 4, ty - 4, toast_w + 8, toast_h + 8 + 8), 1.0, alpha, 0, dy, |b| {
        b.fill_rounded_rect(tx, ty, toast_w as u32, toast_h as u32, 10, tok(theme, "surface", [33, 38, 46]));
        role_text(b, font, Role::Body, tx + 16, ty + 11, text, tok(theme, "text_primary", theme.fg));
    });
}
