//! The crash dialog window (docs/design/crash-dialog.md): the 400 px popover with its icon, title, body, opt-in checkbox and three buttons, the
//! report preview panel under them, the entry (360 ms scale and fade) and exit (80 ms) motion. The dialog is drawn whole into `draw`'s buffer at
//! its real size; `compose` crops it to the animated height, scales it and gives it its rounded edge and alpha for the window.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::model::{Dialog, BANNER_TEXT, BODY_TEXT, CONSENT_LABEL, PRIVACY_LABEL, PRIVACY_URL};
use sankasi_appui::{fill, fit, mix, rrect, rrect_a, stroke, text_center, text_row, text_w, tok, Fonts, Hits, Rect, Rgb};
use sankasi_toolkit::focus::{draw_focus_ring_themed, KEY_DOWN, KEY_ENTER, KEY_ESC, KEY_SPACE, KEY_TAB, KEY_UP};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

/// BL4410: the hit ids whose painters draw a hover fill of their own (the toolkit's lift leaves them alone).
pub(crate) const HOVER_OWN: &[&str] = &[];

/// BL2835: the crash dialog popover is 480×320 px per depth-text-glass-rev1.md §2.1.
pub const WIN: (u32, u32) = (480, 320);
pub const WIDTH: i32 = 480;
pub const MIN_H: i32 = 240;
pub const MAX_H: i32 = 320;

/// BL2835: maximum time from crash to dialog appearance (ms).
pub const APPEAR_BUDGET_MS: u64 = 500;
pub const PAD_X: i32 = 24;
pub const PAD_Y: i32 = 20;
pub const CONTENT_W: i32 = WIDTH - 2 * PAD_X;
pub const RADIUS: f32 = 20.0;
pub const ENTER_MS: u64 = 360;
pub const EXIT_MS: u64 = 80;
pub const PANEL_IN_MS: u64 = 220;
pub const PANEL_OUT_MS: u64 = 80;
const KEY_PGUP: u32 = 104;
const KEY_PGDN: u32 = 109;
const KEY_C: u32 = 46;
const KEY_A: u32 = 30;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus {
    None,
    Check,
    Link,
    Dont,
    Preview,
    Send,
    Toggle,
    Code,
}

pub struct CrashUi {
    pub dlg: Dialog,
    pub hits: Hits,
    pub focus: Focus,
    pub kbd: bool,
    pub hover: Option<String>,
    pressed: Option<String>,
    pub now: u64,
    opened: u64,
    /// the preview panel: open (target) and when that last changed
    pub panel_open: bool,
    panel_since: u64,
    /// the dialog was dismissed or answered at this time (it shrinks away for 80 ms, then the window closes)
    pub closing: Option<u64>,
    pub scroll: usize,
    /// BL3296: the selected text of the preview: (line, column) of the anchor and of the other end, in the lines the preview shows
    pub sel: Option<((usize, usize), (usize, usize))>,
    dragging: bool,
    /// where the code block was drawn last (dialog coordinates) and how many lines it shows
    code_rect: Option<Rect>,
    pub reduce_motion: bool,
    /// a request for the loop: open this address in the browser
    pub want_open: Option<String>,
    /// a request for the loop: put this on the clipboard
    pub want_copy: Option<String>,
    pub icon: Option<String>,
    pub scale: f32,
    /// the text colour of the last frame's body, for the contrast tests
    pub last_height: i32,
}

fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

impl CrashUi {
    pub fn new(dlg: Dialog, now: u64) -> CrashUi {
        CrashUi { dlg, hits: Hits::default(), focus: Focus::None, kbd: false, hover: None, pressed: None, now, opened: now, panel_open: false, panel_since: 0, closing: None, scroll: 0, sel: None, dragging: false, code_rect: None, reduce_motion: false, want_open: None, want_copy: None, icon: None, scale: 1.0, last_height: MIN_H }
    }

    // ----- motion ----------------------------------------------------------------------------------------------------------

    fn t(&self, since: u64, dur: u64) -> f32 {
        if self.reduce_motion || dur == 0 {
            1.0
        } else {
            (self.now.saturating_sub(since) as f32 / dur as f32).clamp(0.0, 1.0)
        }
    }

    /// 0..1 of the dialog's own entry (and, when closing, 1 -> 0 over 80 ms).
    pub fn presence(&self) -> f32 {
        match self.closing {
            Some(at) => 1.0 - self.t(at, EXIT_MS),
            None => ease(self.t(self.opened, ENTER_MS)),
        }
    }

    /// 0..1: how far the preview panel has slid out.
    pub fn panel_progress(&self) -> f32 {
        if self.panel_open {
            ease(self.t(self.panel_since, PANEL_IN_MS))
        } else if self.panel_since == 0 {
            0.0
        } else {
            1.0 - self.t(self.panel_since, PANEL_OUT_MS)
        }
    }

    pub fn animating(&self) -> bool {
        if self.reduce_motion {
            return false;
        }
        self.now < self.opened + ENTER_MS
            || self.closing.is_some_and(|at| self.now < at + EXIT_MS)
            || (self.panel_since != 0 && self.now < self.panel_since + if self.panel_open { PANEL_IN_MS } else { PANEL_OUT_MS })
    }

    /// The window closes once the exit has played (at once under Reduce Motion).
    pub fn finished(&self) -> bool {
        self.closing.is_some_and(|at| self.reduce_motion || self.now >= at + EXIT_MS)
    }

    pub fn begin_close(&mut self) {
        if self.closing.is_none() {
            self.closing = Some(self.now);
        }
    }

    // ----- layout ----------------------------------------------------------------------------------------------------------

    fn body_lines(&self, fonts: &Fonts) -> Vec<String> {
        sankasi_toolkit::glass::wrap_text(&fonts.body, BODY_TEXT, CONTENT_W as f32)
    }

    /// The y of the button row and the dialog's closed height for this body.
    fn closed_layout(&self, fonts: &Fonts) -> (i32, i32) {
        let body_h = self.body_lines(fonts).len() as i32 * 18;
        // icon 32 + 12, title 24 + 8, body, 16, checkbox row 20 + 20, buttons 32, bottom padding
        let buttons_y = PAD_Y + 32 + 12 + 24 + 8 + body_h + 16 + 20 + 20;
        (buttons_y, (buttons_y + 32 + PAD_Y).max(MIN_H))
    }

    fn banner_h(&self, fonts: &Fonts) -> i32 {
        if self.dlg.show_redacted {
            16 + self.banner_lines(fonts).len() as i32 * 18
        } else {
            0
        }
    }

    fn banner_lines(&self, fonts: &Fonts) -> Vec<String> {
        sankasi_toolkit::glass::wrap_text(&fonts.body, BANNER_TEXT, (CONTENT_W - 24) as f32)
    }

    /// Panel height: 12 + header 20 + 8 + (banner + 8) + code + 12, at most what fits under 520 (the spec's 280 cap does not leave room for the
    /// banner under the 520 cap, so the code area gives way).
    fn panel_rect_full(&self, fonts: &Fonts) -> (i32, i32) {
        let (by, closed_h) = self.closed_layout(fonts);
        let top = by + 32 + 16;
        let banner = if self.dlg.show_redacted { self.banner_h(fonts) + 8 } else { 0 };
        let lines = self.preview_lines_count() as i32;
        let chrome = 12 + 20 + 8 + banner + 12;
        let want = chrome + lines * 18;
        let avail = (MAX_H - top - PAD_Y).max(chrome + 36).min(280 + if self.dlg.show_redacted { 40 } else { 0 });
        let _ = closed_h;
        (top, want.min(avail).max(chrome + 36))
    }

    fn preview_lines_count(&self) -> usize {
        let p = self.dlg.preview();
        p.lines.len() + usize::from(self.dlg.lines_beyond_cap() > 0)
    }

    /// The dialog's height now (animated while the panel moves).
    pub fn height(&self, fonts: &Fonts) -> i32 {
        let (_, closed) = self.closed_layout(fonts);
        let (top, ph) = self.panel_rect_full(fonts);
        let full = (top + ph + PAD_Y).min(MAX_H);
        let p = self.panel_progress();
        closed + ((full - closed) as f32 * p).round() as i32
    }

    // ----- drawing ---------------------------------------------------------------------------------------------------------

    /// The dialog whole, at its full height, at the top left of `buf` (logical px).
    pub fn draw(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        self.draw_frame(buf, theme, fonts);
        // BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control under the pointer whose painter shows no hover
        // of its own gets the toolkit's faint lift (the design team's surface_glass_hover at the shell.hover fade)
        self.hits.hover_overlay(buf, theme, HOVER_OWN);
    }

    fn draw_frame(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        self.hits.clear();
        let (buttons_y, closed_h) = self.closed_layout(fonts);
        let (ptop, ph) = self.panel_rect_full(fonts);
        let full = if self.panel_progress() > 0.0 { (ptop + ph + PAD_Y).min(MAX_H) } else { closed_h };
        self.last_height = full;
        let bg = theme.token("bg").unwrap_or(theme.bg);
        fill(buf, (0, 0, WIDTH, full), bg);
        let pop = theme.token("popover").unwrap_or(theme.panel);
        let (tint_a, _noise) = if theme.dark { (0.68, 0.014) } else { (0.74, 0.012) };
        sankasi_appui::frost::frost(buf, (0, 0, WIDTH, full), RADIUS, pop, tint_a, 1.0);
        // 1 px border; the perimeter ring is the same edge at alpha 0.12 dark / 0.16 light
        sankasi_toolkit::focus::draw_rounded_ring_rect(buf, 0.0, 0.0, WIDTH as f32, full as f32, RADIUS, 1.0, tok(theme, "border"));
        let mut y = PAD_Y;
        self.draw_icon(buf, theme, fonts, (PAD_X, y, 32, 32));
        y += 32 + 12;
        let title = fit(&fonts.title3, &self.dlg.title(), CONTENT_W);
        text_row(buf, &mut fonts.title3, PAD_X, y, 24, &title, tok(theme, "text_primary"));
        y += 24 + 8;
        for line in self.body_lines(fonts) {
            text_row(buf, &mut fonts.body, PAD_X, y, 18, &line, tok(theme, "text_secondary"));
            y += 18;
        }
        y += 16;
        self.draw_consent(buf, theme, fonts, y);
        y += 20 + 20;
        debug_assert_eq!(y, buttons_y);
        self.draw_buttons(buf, theme, fonts, buttons_y);
        if let Some(e) = self.dlg.error.clone() {
            let shown = fit(&fonts.caption, &e, CONTENT_W);
            text_row(buf, &mut fonts.caption, PAD_X, buttons_y - 20, 16, &shown, theme.token("error").unwrap_or(theme.danger));
        }
        if self.panel_progress() > 0.0 {
            self.draw_panel(buf, theme, fonts, (PAD_X, ptop, CONTENT_W, ph));
        }
    }

    fn draw_icon(&self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, r: Rect) {
        let scale = buf.scale_f().ceil().max(1.0) as u32;
        let name = self.icon.clone().unwrap_or_default();
        let bmp = (!name.is_empty()).then(|| sankasi_toolkit::icon_theme::render_scaled(&name, 32, scale, [0, 0, 0])).flatten();
        match bmp {
            Some(b) => sankasi_toolkit::icons::blit_icon(buf, &b, r.0, r.1),
            None => {
                // no icon of the app: its initial on a tile (radius sm)
                rrect(buf, r, 6.0, tok(theme, "selected"));
                let initial: String = self.dlg.app_name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                text_center(buf, &mut fonts.headline, r, &initial, tok(theme, "text_primary"));
            }
        }
    }

    fn draw_consent(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, y: i32) {
        let box_r = (PAD_X, y + 2, 16, 16);
        let on = self.dlg.consent;
        if on {
            rrect(buf, box_r, 4.0, tok(theme, "accent"));
            draw_check(buf, box_r, tok(theme, "accent_fg"));
        } else {
            stroke(buf, box_r, 4.0, tok(theme, "border"), mix(theme.bg, tok(theme, "surface"), 0.0));
        }
        let lx = PAD_X + 16 + 8;
        text_row(buf, &mut fonts.body, lx, y, 20, CONSENT_LABEL, tok(theme, "text_secondary"));
        let after = lx + text_w(&fonts.body, CONSENT_LABEL);
        text_row(buf, &mut fonts.body, after, y, 20, " \u{b7} ", tok(theme, "text_secondary"));
        let link_x = after + text_w(&fonts.body, " \u{b7} ");
        let link_w = text_w(&fonts.body, PRIVACY_LABEL);
        let link_r = (link_x, y, link_w, 20);
        let hot = self.hover.as_deref() == Some("link");
        text_row(buf, &mut fonts.body, link_x, y, 20, PRIVACY_LABEL, tok(theme, "text_action"));
        if hot {
            fill(buf, (link_x, y + 17, link_w, 1), tok(theme, "text_action"));
        }
        let check_hit = (PAD_X, y, lx + text_w(&fonts.body, CONSENT_LABEL) - PAD_X, 20);
        self.hits.add(check_hit, "check");
        self.hits.add(link_r, "link");
        if self.kbd && self.focus == Focus::Check {
            draw_focus_ring_themed(buf, (box_r.0 - 2) as f32, (box_r.1 - 2) as f32, 20.0, 20.0, 4.0, theme);
        }
        if self.kbd && self.focus == Focus::Link {
            draw_focus_ring_themed(buf, (link_x - 3) as f32, (y - 1) as f32, (link_w + 6) as f32, 22.0, 4.0, theme);
        }
    }

    /// The three buttons' rectangles, right-aligned with 8 px between.
    pub fn button_rects(&self, fonts: &Fonts, y: i32) -> [Rect; 3] {
        let w = |s: &str| (text_w(&fonts.headline, s) + 24).max(80);
        let (wd, wp, ws) = (w("Don't Send"), w("Preview Report"), w("Send Report"));
        let send = (WIDTH - PAD_X - ws, y, ws, 32);
        let prev = (send.0 - 8 - wp, y, wp, 32);
        let dont = (prev.0 - 8 - wd, y, wd, 32);
        [dont, prev, send]
    }

    fn draw_buttons(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, y: i32) {
        let [dont, prev, send] = self.button_rects(fonts, y);
        for (r, id, label, focus) in [(dont, "btn:dont", "Don't Send", Focus::Dont), (prev, "btn:preview", "Preview Report", Focus::Preview)] {
            let hot = self.hover.as_deref() == Some(id);
            if hot {
                rrect(buf, r, 10.0, tok(theme, "hover"));
            }
            text_center(buf, &mut fonts.headline, r, label, tok(theme, "text_action"));
            if self.kbd && self.focus == focus {
                draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, 10.0, theme);
            }
            self.hits.add(r, id);
        }
        // Send Report: accent fill; 40 % and no hover or ring until the box is checked
        let enabled = self.dlg.can_send();
        let accent = tok(theme, "accent");
        let fillc = if !enabled {
            mix(theme.bg, accent, 0.4)
        } else if self.pressed.as_deref() == Some("btn:send") {
            mix(accent, [0, 0, 0], 0.08)
        } else if self.hover.as_deref() == Some("btn:send") {
            tok(theme, "accent_hover")
        } else {
            accent
        };
        rrect(buf, send, 10.0, fillc);
        let label = if enabled { tok(theme, "accent_fg") } else { mix(theme.bg, tok(theme, "accent_fg"), 0.4) };
        text_center(buf, &mut fonts.headline, send, "Send Report", label);
        if enabled {
            if self.kbd && self.focus == Focus::Send {
                draw_focus_ring_themed(buf, send.0 as f32, send.1 as f32, send.2 as f32, send.3 as f32, 10.0, theme);
            }
            self.hits.add(send, "btn:send");
        }
    }

    fn draw_panel(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, r: Rect) {
        let surface = tok(theme, "surface");
        stroke(buf, r, 10.0, tok(theme, "border"), surface);
        let (x, w) = (r.0 + 12, r.2 - 24);
        let mut y = r.1 + 12;
        // header row, 20 px: title, the cap notice, the toggle at the right
        text_row(buf, &mut fonts.headline, x, y, 20, "Crash report preview", tok(theme, "text_primary"));
        let mut nx = x + text_w(&fonts.headline, "Crash report preview") + 8;
        let truncated = self.dlg.lines_beyond_cap() > 0;
        let toggle = self.dlg.redacted_label();
        let tw = text_w(&fonts.caption, toggle);
        let toggle_r = (r.0 + r.2 - 12 - tw, y, tw, 20);
        if truncated && nx + text_w(&fonts.caption, "Showing first 500 lines") < toggle_r.0 - 8 {
            text_row(buf, &mut fonts.caption, nx, y, 20, "Showing first 500 lines", tok(theme, "text_muted"));
            nx += 0;
        }
        let _ = nx;
        text_row(buf, &mut fonts.caption, toggle_r.0, y, 20, toggle, tok(theme, "text_action"));
        self.hits.add((toggle_r.0 - 4, y, tw + 8, 20), "toggle");
        if self.kbd && self.focus == Focus::Toggle {
            draw_focus_ring_themed(buf, (toggle_r.0 - 4) as f32, y as f32, (tw + 8) as f32, 20.0, 4.0, theme);
        }
        y += 20 + 8;
        if self.dlg.show_redacted {
            let bh = self.banner_h(fonts);
            let warn = tok(theme, "warning");
            rrect_a(buf, (x, y, w, bh), 6.0, warn, 0.12);
            for (i, l) in self.banner_lines(fonts).iter().enumerate() {
                text_row(buf, &mut fonts.body, x + 12, y + 8 + i as i32 * 18, 18, l, tok(theme, "text_primary"));
            }
            y += bh + 8;
        }
        // the code block: mono 12/18, [REDACTED] in the warning colour, scrollable
        let code = (x, y, w, (r.1 + r.3 - 12 - y).max(18));
        let preview = self.dlg.preview();
        let mut lines: Vec<(String, bool)> = preview.lines.iter().map(|l| (l.clone(), false)).collect();
        let beyond = self.dlg.lines_beyond_cap();
        if beyond > 0 {
            lines.push((format!("\u{2026} ({beyond} more lines)"), true));
        }
        let rows = (code.3 / 18).max(1) as usize;
        self.scroll = self.scroll.min(lines.len().saturating_sub(rows));
        let text_w_max = code.2 - 10;
        self.code_rect = Some(code);
        // the selection: the `selected` token behind the characters it covers
        if let Some((a, b)) = self.sel {
            let (from, to) = if a <= b { (a, b) } else { (b, a) };
            let cw = text_w(&fonts.mono, "M");
            for (i, line) in lines.iter().enumerate().skip(self.scroll).take(rows) {
                if i < from.0 || i > to.0 || line.1 {
                    continue;
                }
                let n = line.0.chars().count();
                let (c0, c1) = (if i == from.0 { from.1 } else { 0 }, if i == to.0 { to.1 } else { n + 1 });
                let c1 = c1.min(n + usize::from(i != to.0));
                if c1 > c0 {
                    let x0 = code.0 + c0 as i32 * cw;
                    let w = ((c1 - c0) as i32 * cw).min(text_w_max - c0 as i32 * cw).max(0);
                    fill(buf, (x0, code.1 + (i - self.scroll) as i32 * 18, w, 18), tok(theme, "selected"));
                }
            }
        }
        for (i, (line, footer)) in lines.iter().skip(self.scroll).take(rows).enumerate() {
            let ly = code.1 + i as i32 * 18;
            if *footer {
                text_row(buf, &mut fonts.mono, code.0, ly, 18, line, tok(theme, "text_muted"));
                continue;
            }
            let shown = fit(&fonts.mono, line, text_w_max);
            let mut cx = code.0;
            let marker = sankasi_crash_report::redact::REDACTED;
            let mut rest: &str = &shown;
            while !rest.is_empty() {
                let (seg, hit, tail) = match rest.find(marker) {
                    Some(at) => (&rest[..at], true, &rest[at + marker.len()..]),
                    None => (rest, false, ""),
                };
                if !seg.is_empty() {
                    text_row(buf, &mut fonts.mono, cx, ly, 18, seg, tok(theme, "text_primary"));
                    cx += text_w(&fonts.mono, seg);
                }
                if hit {
                    text_row(buf, &mut fonts.mono, cx, ly, 18, marker, tok(theme, "warning"));
                    cx += text_w(&fonts.mono, marker);
                }
                rest = tail;
            }
        }
        // the vertical scrollbar: 6 px, rounded thumb on a track
        if lines.len() > rows {
            let track = (code.0 + code.2 - 6, code.1, 6, code.3);
            rrect(buf, track, 3.0, tok(theme, "border"));
            let th = ((rows as f32 / lines.len() as f32) * code.3 as f32).max(16.0) as i32;
            let ty = code.1 + ((code.3 - th) as f32 * self.scroll as f32 / (lines.len() - rows) as f32).round() as i32;
            rrect(buf, (track.0, ty, 6, th), 3.0, tok(theme, "text_muted"));
        }
        self.hits.add(code, "code");
        if self.kbd && self.focus == Focus::Code {
            draw_focus_ring_themed(buf, code.0 as f32 - 4.0, code.1 as f32 - 2.0, code.2 as f32 + 8.0, code.3 as f32 + 4.0, 4.0, theme);
        }
    }

    // ----- the window's pixels ---------------------------------------------------------------------------------------------

    /// ARGB (premultiplied) pixels of the whole window from the full dialog drawn in `src`: centred, cropped to the animated height,
    /// scaled 0.96 -> 1 and faded in on entry (and back on exit), with the rounded edge.
    pub fn compose(&self, src: &Renderer, theme: &Theme, fonts: &Fonts) -> Vec<u32> {
        let _ = theme;
        let (pw, ph) = (WIN.0 as f32 * self.scale, WIN.1 as f32 * self.scale);
        let (pw, ph) = (pw.round() as usize, ph.round() as usize);
        let (sw, sh) = src.size_px();
        let cur_h = self.height(fonts).min(self.last_height.max(MIN_H));
        let pres = self.presence();
        let k = 0.96 + 0.04 * pres;
        let s = self.scale;
        let mut out = vec![0u32; pw * ph];
        let src_px = src.pixels();
        for oy in 0..ph {
            for ox in 0..pw {
                let (lx, ly) = ((ox as f32 + 0.5) / s, (oy as f32 + 0.5) / s);
                let sx = (lx - WIN.0 as f32 / 2.0) / k + WIN.0 as f32 / 2.0;
                let sy = (ly - WIN.1 as f32 / 2.0) / k + cur_h as f32 / 2.0;
                if sx < 0.0 || sy < 0.0 || sx >= WIDTH as f32 || sy >= cur_h as f32 {
                    continue;
                }
                // rounded-rect coverage in source space
                let (hx, hy) = (WIDTH as f32 / 2.0 - RADIUS, cur_h as f32 / 2.0 - RADIUS);
                let (qx, qy) = ((sx - WIDTH as f32 / 2.0).abs() - hx, (sy - cur_h as f32 / 2.0).abs() - hy);
                let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - RADIUS;
                let cov = (0.5 - d * k * s).clamp(0.0, 1.0) * pres;
                if cov <= 0.0 {
                    continue;
                }
                let (ix, iy) = (((sx * s) as usize).min(sw as usize - 1), ((sy * s) as usize).min(sh as usize - 1));
                let p = src_px[iy * sw as usize + ix];
                let (r, g, b) = (((p >> 16) & 0xFF) as f32 * cov, ((p >> 8) & 0xFF) as f32 * cov, (p & 0xFF) as f32 * cov);
                out[oy * pw + ox] = ((cov * 255.0).round() as u32) << 24 | (r.round() as u32) << 16 | (g.round() as u32) << 8 | b.round() as u32;
            }
        }
        out
    }

    // ----- input -----------------------------------------------------------------------------------------------------------

    pub fn tick(&mut self, now: u64) {
        self.now = now;
    }

    /// Pointer position in window coordinates -> the dialog's own: the dialog sits centred in the window and is not scaled once it has entered.
    fn to_dialog(&self, fonts: &Fonts, x: i32, y: i32) -> (i32, i32) {
        let h = self.height(fonts);
        (x, y - (WIN.1 as i32 - h) / 2)
    }

    pub fn hover_at(&mut self, fonts: &Fonts, x: i32, y: i32) {
        let (dx, dy) = self.to_dialog(fonts, x, y);
        self.hover = self.hits.at(dx, dy).map(str::to_string);
        if self.dragging {
            // past the top or bottom edge of the block the text scrolls with the drag
            if let Some(code) = self.code_rect {
                if dy < code.1 {
                    self.scroll_by(-1);
                } else if dy >= code.1 + code.3 {
                    self.scroll_by(1);
                }
            }
            if let (Some((a, _)), Some(p)) = (self.sel, self.code_pos(fonts, dx, dy.clamp(self.code_rect.map(|c| c.1).unwrap_or(0), self.code_rect.map(|c| c.1 + c.3 - 1).unwrap_or(0)))) {
                self.sel = Some((a, p));
            }
        }
    }

    pub fn leave(&mut self) {
        self.hover = None;
        self.pressed = None;
    }

    pub fn press(&mut self, fonts: &Fonts, x: i32, y: i32) {
        self.kbd = false;
        let (dx, dy) = self.to_dialog(fonts, x, y);
        self.pressed = self.hits.at(dx, dy).map(str::to_string);
        if self.pressed.as_deref() == Some("code") {
            // a press in the code block starts a selection; a plain click leaves none
            self.sel = self.code_pos(fonts, dx, dy).map(|p| (p, p));
            self.dragging = self.sel.is_some();
        } else if self.panel_open {
            self.sel = None;
        }
    }

    pub fn release(&mut self, fonts: &Fonts, x: i32, y: i32) -> bool {
        let down = self.pressed.take();
        self.dragging = false;
        let (dx, dy) = self.to_dialog(fonts, x, y);
        let up = self.hits.at(dx, dy).map(str::to_string);
        match (down, up) {
            (Some(d), Some(u)) if d == u => self.act(&u),
            _ => false,
        }
    }

    pub fn act(&mut self, id: &str) -> bool {
        if self.closing.is_some() {
            return false;
        }
        match id {
            "check" => {
                self.dlg.toggle_consent();
                self.focus = Focus::Check;
                true
            }
            "link" => {
                self.want_open = Some(PRIVACY_URL.to_string());
                true
            }
            "btn:dont" => {
                self.dlg.dismiss();
                self.begin_close();
                true
            }
            "btn:preview" => {
                self.set_panel(!self.panel_open);
                true
            }
            "btn:send" => {
                if self.dlg.send(sankasi_crash_report::now_secs()) {
                    self.begin_close();
                }
                true
            }
            "toggle" => {
                self.dlg.toggle_redacted();
                // the selection was of the other text
                self.sel = None;
                true
            }
            "code" => {
                self.focus = Focus::Code;
                true
            }
            _ => false,
        }
    }

    fn set_panel(&mut self, open: bool) {
        self.panel_open = open;
        self.panel_since = self.now.max(1);
        if !open {
            // the redaction toggle and the scroll are forgotten with the panel
            self.dlg.show_redacted = false;
            self.scroll = 0;
            self.sel = None;
            if matches!(self.focus, Focus::Toggle | Focus::Code) {
                self.focus = Focus::Preview;
            }
        }
    }

    /// The lines the preview shows (the footer excluded).
    fn shown_lines(&self) -> Vec<String> {
        self.dlg.preview().lines
    }

    /// The (line, column) under a dialog point in the code block, clamped to the text.
    fn code_pos(&self, fonts: &Fonts, x: i32, y: i32) -> Option<(usize, usize)> {
        let code = self.code_rect?;
        let lines = self.shown_lines();
        if lines.is_empty() {
            return None;
        }
        let cw = text_w(&fonts.mono, "M").max(1);
        let row = ((y - code.1).div_euclid(18)).max(0) as usize + self.scroll;
        let line = row.min(lines.len() - 1);
        let col = (((x - code.0).max(0) + cw / 2) / cw) as usize;
        Some((line, col.min(lines[line].chars().count())))
    }

    /// The selected text: the characters between the two ends, lines joined by newlines.
    pub fn selected_text(&self) -> Option<String> {
        let (a, b) = self.sel?;
        let (from, to) = if a <= b { (a, b) } else { (b, a) };
        if from == to {
            return None;
        }
        let lines = self.shown_lines();
        let mut out = Vec::new();
        for i in from.0..=to.0.min(lines.len().saturating_sub(1)) {
            let chars: Vec<char> = lines[i].chars().collect();
            let c0 = if i == from.0 { from.1.min(chars.len()) } else { 0 };
            let c1 = if i == to.0 { to.1.min(chars.len()) } else { chars.len() };
            out.push(chars[c0..c1.max(c0)].iter().collect::<String>());
        }
        Some(out.join("\n"))
    }

    pub fn select_all(&mut self) {
        let lines = self.shown_lines();
        if let Some(last) = lines.last() {
            self.sel = Some(((0, 0), (lines.len() - 1, last.chars().count())));
        }
    }

    pub fn scroll_by(&mut self, lines: i32) {
        self.scroll = (self.scroll as i32 + lines).max(0) as usize;
    }

    pub fn key(&mut self, code: u32, ctrl: bool, shift: bool) -> bool {
        self.kbd = true;
        if self.closing.is_some() {
            return false;
        }
        if code == KEY_ESC {
            self.dlg.dismiss();
            self.begin_close();
            return true;
        }
        if ctrl && code == KEY_C && self.panel_open {
            self.want_copy = Some(self.selected_text().unwrap_or_else(|| self.dlg.preview_text()));
            return true;
        }
        if ctrl && code == KEY_A && self.panel_open {
            self.select_all();
            return true;
        }
        if code == KEY_TAB {
            self.cycle(shift);
            return true;
        }
        match (self.focus, code) {
            (Focus::Check, KEY_SPACE) | (Focus::Check, KEY_ENTER) => self.act("check"),
            (Focus::Link, KEY_ENTER) | (Focus::Link, KEY_SPACE) => self.act("link"),
            (Focus::Dont, KEY_ENTER) | (Focus::Dont, KEY_SPACE) => self.act("btn:dont"),
            (Focus::Preview, KEY_ENTER) | (Focus::Preview, KEY_SPACE) => self.act("btn:preview"),
            (Focus::Send, KEY_ENTER) | (Focus::Send, KEY_SPACE) => self.act("btn:send"),
            (Focus::Toggle, KEY_ENTER) | (Focus::Toggle, KEY_SPACE) => self.act("toggle"),
            (Focus::Code, KEY_UP) => {
                self.scroll_by(-1);
                true
            }
            (Focus::Code, KEY_DOWN) => {
                self.scroll_by(1);
                true
            }
            (Focus::Code, KEY_PGUP) => {
                self.scroll_by(-10);
                true
            }
            (Focus::Code, KEY_PGDN) => {
                self.scroll_by(10);
                true
            }
            _ => false,
        }
    }

    /// Tab walks checkbox, privacy link, Don't Send, Preview Report, Send Report, then (panel open) the toggle and the code; it wraps: the dialog traps focus.
    pub fn cycle(&mut self, back: bool) {
        let mut order = vec![Focus::Check, Focus::Link, Focus::Dont, Focus::Preview];
        if self.dlg.can_send() {
            order.push(Focus::Send);
        }
        if self.panel_open {
            order.push(Focus::Toggle);
            order.push(Focus::Code);
        }
        let at = order.iter().position(|f| *f == self.focus);
        let next = match (at, back) {
            (Some(i), false) => (i + 1) % order.len(),
            (Some(i), true) => (i + order.len() - 1) % order.len(),
            (None, false) => 0,
            (None, true) => order.len() - 1,
        };
        self.focus = order[next];
    }

    /// The crashed app restarted before the person acted: the dialog goes at instant.
    pub fn app_restarted(&mut self) {
        self.dlg.dismiss();
        self.begin_close();
    }
}

/// The 10 px checkmark glyph in a 16 px box.
fn draw_check(buf: &mut Renderer, r: Rect, c: Rgb) {
    let (x, y) = (r.0 + 3, r.1 + 3);
    sankasi_appui::line(buf, x as f32 + 0.5, y as f32 + 5.0, x as f32 + 3.5, y as f32 + 8.0, 1.6, c);
    sankasi_appui::line(buf, x as f32 + 3.5, y as f32 + 8.0, x as f32 + 9.5, y as f32 + 1.5, 1.6, c);
}
