//! BL3429: the disk fills while an update unpacks. The update stops (dpkg halts; `sankasi-update-txn` keeps the journal, marked disk_full),
//! and this dialog says so and offers the two ways out: "Free space and retry" or "Roll back". It is the failure modal of
//! installer-and-notifications.md §4 (BL2547): `material.popover`, 420 px, radius `md` 10 px, 24 px padding, a 32 px circle-x in `danger`, the
//! code in `mono` 12/18 `text_secondary`, the message in `body` 13/18, 36 px buttons with the primary in `accent`; Escape does not dismiss it;
//! it enters over `slow` (360 ms) scaling 0.96 to 1 and fading in (look-and-feel.md §9), at once under Reduce Motion. (The row cites §1.3,
//! which is the installer's amber disk banner; the modal that matches the row's words is §4.)
//!
//! Roll back on a running system cannot swap the root in place: it marks the update journal failed (`sankasi-update-txn rollback`, through
//! pkexec) and the restart that follows puts the pre-update snapshots back (BL3428); the dialog then offers the restart.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::time::{Duration, Instant};

pub const CARD_W: i32 = 420;
pub const PAD: i32 = 24;
pub const RADIUS: u32 = 10;
pub const ICON: i32 = 32;
pub const BTN_H: i32 = 36;
pub const BTN_GAP: i32 = 12;
pub const MIN_BTN_W: i32 = 100;
/// look-and-feel.md §9 `slow`
pub const ENTER_MS: u64 = 360;
pub const CODE: &str = "SK-DISK-01";
pub const MAX_TEXT_W: i32 = 360;

pub const MESSAGE: &str = "There is not enough disk space to finish the update. Free some space and try again, or roll back to how things were before the update.";
pub const RESTART_MESSAGE: &str = "The update will be rolled back when you restart. Nothing is lost: the system goes back to how it was before the update.";

/// A disk that is this full (percent used) stops an update.
pub const FULL_PERCENT: u8 = sankasi_updates::transaction::FULL_PERCENT;

/// Whether an error from the package manager means the disk was full.
pub fn is_disk_full(msg: &str) -> bool {
    let l = msg.to_lowercase();
    ["no space left", "enospc", "disk full", "not enough space", "not enough disk space", "no-space-on-device", "nospaceondevice", "out of disk space", "write error"]
        .iter()
        .any(|p| l.contains(p))
        && !l.contains("write error: permission")
}

/// How full the disks are, behind a trait so tests can fill them.
pub trait Space {
    /// the fullest of / and /var, percent used
    fn used_percent(&self) -> u8;
    /// the least free of / and /var, bytes
    fn available(&self) -> u64;
}

pub struct SystemSpace;

impl Space for SystemSpace {
    fn used_percent(&self) -> u8 {
        ["/", "/var"].iter().filter_map(|p| sankasi_updates::transaction::used_percent(p)).max().unwrap_or(0)
    }
    fn available(&self) -> u64 {
        ["/", "/var"].iter().filter_map(|p| sankasi_updates::transaction::available_bytes(p)).min().unwrap_or(u64::MAX)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// the question: Free space and retry, or Roll back
    Asking,
    /// the rollback was asked for and is being set up
    RollingBack,
    /// the rollback is set; the restart does it
    RestartNeeded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Primary,
    Secondary,
}

#[derive(Clone, Debug)]
pub struct DiskFull {
    pub phase: Phase,
    pub since: Instant,
    /// the package manager's own words
    pub detail: String,
    /// the inline line under the message: still full, or the rollback could not be set
    pub error: String,
    pub error_since: Option<Instant>,
    pub focus: Focus,
}

impl DiskFull {
    pub fn new(detail: &str, now: Instant) -> Self {
        DiskFull { phase: Phase::Asking, since: now, detail: detail.to_string(), error: String::new(), error_since: None, focus: Focus::Primary }
    }

    pub fn set_error(&mut self, msg: String, now: Instant) {
        self.error = msg;
        self.error_since = Some(now);
    }

    /// 0 to 1 over `slow`; Reduce Motion is 1 at once.
    pub fn enter(&self, now: Instant, reduce_motion: bool) -> f32 {
        if reduce_motion {
            return 1.0;
        }
        (now.saturating_duration_since(self.since).as_millis() as f32 / ENTER_MS as f32).clamp(0.0, 1.0)
    }

    pub fn animating(&self, now: Instant, reduce_motion: bool) -> bool {
        !reduce_motion && now.saturating_duration_since(self.since) < Duration::from_millis(ENTER_MS)
    }

    pub fn message(&self) -> &'static str {
        match self.phase {
            Phase::RestartNeeded => RESTART_MESSAGE,
            _ => MESSAGE,
        }
    }

    /// (primary, secondary) labels
    pub fn labels(&self) -> (&'static str, &'static str) {
        match self.phase {
            Phase::Asking => ("Free space and retry", "Roll back"),
            Phase::RollingBack => ("Rolling back\u{2026}", "Roll back"),
            Phase::RestartNeeded => ("Restart now", "Later"),
        }
    }

    /// Whether the buttons act (not while the rollback is being set up).
    pub fn buttons_enabled(&self) -> bool {
        self.phase != Phase::RollingBack
    }
}

pub type Rect = (i32, i32, i32, i32);

#[derive(Clone, Debug)]
pub struct Geometry {
    pub card: Rect,
    pub icon: Rect,
    pub primary: Rect,
    pub secondary: Rect,
    pub code_y: i32,
    pub message_y: i32,
    pub error_y: i32,
    pub lines: usize,
}

/// Wrap `text` into lines no wider than `max` px.
pub fn wrap(font: &mut FontCache, text: &str, max: i32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let trial = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if font.measure(&trial) as i32 > max && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        } else {
            cur = trial;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Button width for a label: auto, 100 px at least (§4.3).
pub fn button_w(font: &mut FontCache, label: &str) -> i32 {
    (font.measure(label) as i32 + 32).max(MIN_BTN_W)
}

/// The card centred in a `w` x `h` window for a message of `lines` lines and whether the inline error row shows.
pub fn geometry(w: u32, h: u32, lines: usize, has_error: bool, wp: i32, ws: i32) -> Geometry {
    let msg_h = lines as i32 * 18;
    let err_h = if has_error { 8 + 16 } else { 0 };
    let card_h = (PAD + ICON + 12 + 18 + 8 + msg_h + err_h + 24 + BTN_H + PAD).min(320);
    let cx = (w as i32 - CARD_W) / 2;
    let cy = ((h as i32 - card_h) / 2).max(0);
    let code_y = cy + PAD + ICON + 12;
    let message_y = code_y + 18 + 8;
    let error_y = message_y + msg_h + 8;
    let by = cy + card_h - PAD - BTN_H;
    let right = cx + CARD_W - PAD;
    let primary = (right - wp, by, wp, BTN_H);
    let secondary = (primary.0 - BTN_GAP - ws, by, ws, BTN_H);
    Geometry {
        card: (cx, cy, CARD_W, card_h),
        icon: (cx + (CARD_W - ICON) / 2, cy + PAD, ICON, ICON),
        primary,
        secondary,
        code_y,
        message_y,
        error_y,
        lines,
    }
}

/// The geometry the dialog has now (measuring its text).
pub fn layout(d: &DiskFull, font: &mut FontCache, w: u32, h: u32) -> Geometry {
    let lines = wrap(font, d.message(), MAX_TEXT_W).len();
    let (p, s) = d.labels();
    let (wp, ws) = (button_w(font, p), button_w(font, s));
    geometry(w, h, lines, !d.error.is_empty(), wp, ws)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Primary,
    Secondary,
    /// on the card, on neither button: swallowed
    Card,
    /// on the scrim: swallowed too (the modal does not dismiss, §4.4)
    Outside,
}

pub fn hit_test(g: &Geometry, x: i32, y: i32) -> Hit {
    let inside = |r: Rect| x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3;
    if inside(g.primary) {
        Hit::Primary
    } else if inside(g.secondary) {
        Hit::Secondary
    } else if inside(g.card) {
        Hit::Card
    } else {
        Hit::Outside
    }
}

/// Darken the window, then draw the card on it.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, d: &DiskFull, now: Instant) -> Geometry {
    let (w, h) = buf.size();
    let t = d.enter(now, theme.reduce_motion);
    let g = layout(d, font, w, h);
    // the scrim
    buf.fill_rect_alpha(0, 0, w, h, [0, 0, 0], (t * 0.55 * 255.0) as u8);
    // scale 0.96 -> 1 about the card's centre
    let scale = 0.96 + 0.04 * t;
    let (cx, cy, cw, ch) = g.card;
    let (sw, sh) = (((cw as f32) * scale).round() as i32, ((ch as f32) * scale).round() as i32);
    let (sx, sy) = (cx + (cw - sw) / 2, cy + (ch - sh) / 2);
    let under = {
        let px = buf.pixels()[(cy + ch / 2).clamp(0, h as i32 - 1) as usize * w as usize + (cx + 4).clamp(0, w as i32 - 1) as usize];
        [((px >> 16) & 0xFF) as u8, ((px >> 8) & 0xFF) as u8, (px & 0xFF) as u8]
    };
    let fade = |c: [u8; 3]| sankasi_toolkit::anim::mix(under, c, t);
    let popover = theme.token("popover").unwrap_or_else(|| sankasi_toolkit::controls::raised(theme));
    let border = theme.token("border").unwrap_or(theme.line);
    let danger = theme.danger;
    let secondary_text = theme.token("text_secondary").unwrap_or(theme.mut_);
    let action = theme.token("text_action").unwrap_or(theme.accent);
    let accent_fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);
    // elevation e4 (contact + ambient), then the surface with its 1 px border
    buf.fill_rounded_rect(sx, sy + 6, sw as u32, sh as u32, RADIUS, fade(sankasi_toolkit::anim::mix(under, [0, 0, 0], 0.35)));
    buf.fill_rounded_rect(sx, sy, sw as u32, sh as u32, RADIUS, fade(border));
    buf.fill_rounded_rect(sx + 1, sy + 1, (sw - 2) as u32, (sh - 2) as u32, RADIUS - 1, fade(popover));
    if scale < 1.0 && t < 1.0 {
        // while it grows the contents wait: the card alone fades and scales, so nothing is laid out on a rect that is not final
        return g;
    }
    // the 32 px circle-x
    let (ix, iy, isz, _) = g.icon;
    buf.fill_circle(ix + isz / 2, iy + isz / 2, (isz / 2) as u32, danger);
    for k in -7..=7 {
        for (dx, dy) in [(k, k), (k, -k)] {
            buf.fill_rect(ix + isz / 2 + dx - 1, iy + isz / 2 + dy - 1, 3, 3, popover);
        }
    }
    let line = |buf: &mut Renderer, font: &mut FontCache, y: i32, s: &str, c: [u8; 3], centred: bool, x_left: i32| {
        let base = sankasi_toolkit::text::baseline_for_row(font, y, 18);
        let x = if centred { cx + (CARD_W - font.measure(s) as i32) / 2 } else { x_left };
        sankasi_toolkit::text::draw_text_baseline(buf, font, x, base, s, c);
    };
    // the code, mono 12/18
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Mono, font.role_scale(), |f| {
        line(buf, f, g.code_y, CODE, secondary_text, true, 0);
    });
    // the message, body 13/18, centred, 360 px at most
    let mut y = g.message_y;
    for l in wrap(font, d.message(), MAX_TEXT_W) {
        line(buf, font, y, &l, theme.fg, true, 0);
        y += 18;
    }
    // the inline error: 12 x 12 circle-exclamation and a 12 px danger caption, fading in over 80 ms
    if !d.error.is_empty() {
        let a = match d.error_since {
            Some(at) if !theme.reduce_motion => (now.saturating_duration_since(at).as_millis() as f32 / 80.0).clamp(0.0, 1.0),
            _ => 1.0,
        };
        let col = sankasi_toolkit::anim::mix(popover, danger, a);
        let (ex, ey) = (cx + PAD, g.error_y + 2);
        buf.fill_circle(ex + 6, ey + 6, 6, col);
        buf.fill_rect(ex + 5, ey + 2, 2, 5, popover);
        buf.fill_rect(ex + 5, ey + 8, 2, 2, popover);
        let eb = sankasi_toolkit::text::baseline_for_row(font, g.error_y, 16);
        sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption, font.role_scale(), |f| {
            sankasi_toolkit::text::draw_text_baseline(buf, f, ex + 18, eb, &d.error, col)
        });
    }
    // the buttons: the secondary is a ghost (1 px border, action-coloured label), the primary is the accent fill
    let (p_label, s_label) = d.labels();
    let enabled = d.buttons_enabled();
    let (x, y, bw, bh) = g.secondary;
    buf.fill_rounded_rect(x, y, bw as u32, bh as u32, RADIUS, border);
    buf.fill_rounded_rect(x + 1, y + 1, (bw - 2) as u32, (bh - 2) as u32, RADIUS - 1, popover);
    let tw = font.measure(s_label) as i32;
    let sc = if enabled { action } else { secondary_text };
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline, font.role_scale(), |f| {
        let base = sankasi_toolkit::text::baseline_for_row(f, y, bh as u32);
        sankasi_toolkit::text::draw_text_baseline(buf, f, x + (bw - tw) / 2, base, s_label, sc);
    });
    let (x2, y2, bw2, bh2) = g.primary;
    buf.fill_rounded_rect(x2, y2, bw2 as u32, bh2 as u32, RADIUS, if enabled { theme.accent } else { border });
    let tw2 = font.measure(p_label) as i32;
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline, font.role_scale(), |f| {
        let base = sankasi_toolkit::text::baseline_for_row(f, y2, bh2 as u32);
        sankasi_toolkit::text::draw_text_baseline(buf, f, x2 + (bw2 - tw2) / 2, base, p_label, accent_fg);
    });
    // the focus ring on the button that has the keyboard
    let ring = match d.focus {
        Focus::Primary => g.primary,
        Focus::Secondary => g.secondary,
    };
    sankasi_toolkit::focus::draw_focus_ring_themed(buf, ring.0 as f32, ring.1 as f32, ring.2 as f32, ring.3 as f32, sankasi_toolkit::focus::FOCUS_RING_RADIUS, theme);
    g
}

/// The command that sets the rollback: the update journal is marked failed so that the next boot puts the snapshots back.
pub fn rollback_command() -> Vec<String> {
    ["pkexec", "/usr/bin/sankasi-update-txn", "rollback"].iter().map(|s| s.to_string()).collect()
}

/// The command that restarts the machine.
pub fn reboot_command() -> Vec<String> {
    ["systemctl", "reboot"].iter().map(|s| s.to_string()).collect()
}
