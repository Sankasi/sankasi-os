//! The Camera settings sheet (docs/design/camera-settings-polkit-keyring.md Part 1, BL3142): the gear in the top-right corner opens a 320 px glass
//! sheet over the live preview with six rows (resolution, grid overlay, self-timer, capture sound, mirror, save location). It slides up 40 px and
//! fades in over 360 ms (slow) and back over 220 ms (base); the standard ease is cubic-bezier(0.2, 0.8, 0.2, 1); Reduce Motion makes both instant.
//! The self-timer countdown (the numeral in the middle of the preview) is here too, as it is the sheet's setting at work.

use super::*;
use sankasi_appui::dropdown::{Dropdown, Outcome as DdOut};
use sankasi_camera::{TimerOption, TimerTickResult};

pub const SHEET_W: i32 = 320;
pub const SHEET_H: i32 = 296;
pub const SLIDE_PX: f32 = 40.0;
pub const OPEN_MS: u64 = 360;
pub const CLOSE_MS: u64 = 220;
const ROW_H: i32 = 36;
const ROW_GAP: i32 = 4;
const PAD_X: i32 = 16;
const TIMER_OPTIONS: [TimerOption; 3] = [TimerOption::Off, TimerOption::ThreeSeconds, TimerOption::TenSeconds];

/// The focusable controls of the sheet, in tab order (the mirror row only when the front camera is on).
pub const TAB_ORDER: [&str; 6] = ["res", "set:grid", "set:timer", "set:sound", "set:mirror", "set:save"];

/// cubic-bezier(0.2, 0.8, 0.2, 1) at time `t` (0..1).
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 || t >= 1.0 {
        return t;
    }
    let bez = |a: f32, b: f32, s: f32| 3.0 * (1.0 - s).powi(2) * s * a + 3.0 * (1.0 - s) * s * s * b + s.powi(3);
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(0.2, 0.2, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez(0.8, 1.0, (lo + hi) / 2.0)
}

/// "1920 × 1080".
pub fn mode_label(m: (u32, u32)) -> String {
    format!("{} \u{d7} {}", m.0, m.1)
}

/// A path as the row shows it: the home folder as `~`.
pub fn shown_path(p: &std::path::Path) -> String {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        if let Ok(rest) = p.strip_prefix(&home) {
            return if rest.as_os_str().is_empty() { "~".into() } else { format!("~/{}", rest.display()) };
        }
    }
    p.display().to_string()
}

fn lum(c: [f32; 3]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

fn blur_line(src: &[[f32; 3]], dst: &mut [[f32; 3]], r: usize) {
    let n = src.len();
    if n == 0 {
        return;
    }
    let at = |i: isize| src[i.clamp(0, n as isize - 1) as usize];
    let ri = r as isize;
    let mut sum = [0f32; 3];
    for j in -ri..=ri {
        let v = at(j);
        for c in 0..3 {
            sum[c] += v[c];
        }
    }
    let win = (2 * r + 1) as f32;
    for i in 0..n as isize {
        dst[i as usize] = [sum[0] / win, sum[1] / win, sum[2] / win];
        let (out, inn) = (at(i - ri), at(i + ri + 1));
        for c in 0..3 {
            sum[c] += inn[c] - out[c];
        }
    }
}

fn box_blur(data: &mut Vec<[f32; 3]>, w: usize, h: usize, r: usize) {
    if r == 0 || w == 0 || h == 0 {
        return;
    }
    let mut tmp = vec![[0f32; 3]; w.max(h)];
    for y in 0..h {
        blur_line(&data[y * w..(y + 1) * w], &mut tmp[..w], r);
        data[y * w..(y + 1) * w].copy_from_slice(&tmp[..w]);
    }
    let mut col = vec![[0f32; 3]; h];
    for x in 0..w {
        for y in 0..h {
            col[y] = data[y * w + x];
        }
        blur_line(&col, &mut tmp[..h], r);
        for y in 0..h {
            data[y * w + x] = tmp[y];
        }
    }
}

/// Signed distance of the physical pixel centre (x, y) to a rounded rectangle (negative inside).
fn sdf(x: f32, y: f32, r: (f32, f32, f32, f32), rad: f32) -> f32 {
    let (cx, cy) = (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
    let (dx, dy) = ((x + 0.5 - cx).abs() - (r.2 / 2.0 - rad), (y + 0.5 - cy).abs() - (r.3 / 2.0 - rad));
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - rad
}

fn phys_rect(buf: &Renderer, r: Rect) -> (f32, f32, f32, f32) {
    let k = buf.scale_f();
    (r.0 as f32 * k, r.1 as f32 * k, r.2 as f32 * k, r.3 as f32 * k)
}

/// A `width` px outline of a rounded rectangle at `alpha`, antialiased, with nothing inside it painted (the glass shows through).
pub fn ring_rrect(buf: &mut Renderer, r: Rect, radius: f32, width: f32, c: Rgb, alpha: f32) {
    let k = buf.scale_f();
    let pr = phys_rect(buf, r);
    let (bw, bh) = buf.size_px();
    let (rad, wd) = ((radius * k).min(pr.2 / 2.0).min(pr.3 / 2.0), width * k);
    let (x0, x1) = ((pr.0.floor() as i32 - 1).max(0), ((pr.0 + pr.2).ceil() as i32 + 1).min(bw as i32));
    let (y0, y1) = ((pr.1.floor() as i32 - 1).max(0), ((pr.1 + pr.3).ceil() as i32 + 1).min(bh as i32));
    let px = buf.pixels_mut();
    for y in y0..y1 {
        for x in x0..x1 {
            let sd = sdf(x as f32, y as f32, pr, rad);
            let a = (0.5 - sd).clamp(0.0, 1.0) * (sd + wd + 0.5).clamp(0.0, 1.0) * alpha;
            if a > 0.0 {
                let i = (y as u32 * bw + x as u32) as usize;
                let d = px[i];
                let o = [(d >> 16) as u8, (d >> 8) as u8, d as u8];
                let m = mix(o, c, a);
                px[i] = ((m[0] as u32) << 16) | ((m[1] as u32) << 8) | m[2] as u32;
            }
        }
    }
}

/// `material.sheet`: what is under `r` blurred (18 px), desaturated to 0.95, tinted at 0.68 and given a luminance-only noise of 0.014, clipped to the
/// rounded rectangle.
pub fn glass_fill(buf: &mut Renderer, r: Rect, radius: f32, tint: Rgb, transparent: bool) {
    let k = buf.scale_f();
    let pr = phys_rect(buf, r);
    let (bw, bh) = buf.size_px();
    let (x0, x1) = ((pr.0.floor() as i32).max(0), ((pr.0 + pr.2).ceil() as i32).min(bw as i32));
    let (y0, y1) = ((pr.1.floor() as i32).max(0), ((pr.1 + pr.3).ceil() as i32).min(bh as i32));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let rad = (radius * k).min(pr.2 / 2.0).min(pr.3 / 2.0);
    let px = buf.pixels_mut();
    let mut data = Vec::with_capacity(w * h);
    for y in y0..y1 {
        for x in x0..x1 {
            let d = px[(y as u32 * bw + x as u32) as usize];
            data.push([((d >> 16) & 255) as f32, ((d >> 8) & 255) as f32, (d & 255) as f32]);
        }
    }
    if !transparent {
        // blur 18 px: two box passes of 9 px
        let rb = (9.0 * k).round() as usize;
        box_blur(&mut data, w, h, rb);
        box_blur(&mut data, w, h, rb);
    }
    let a = if transparent { 1.0 } else { 0.68 };
    let t = [tint[0] as f32, tint[1] as f32, tint[2] as f32];
    for (i, c) in data.iter().enumerate() {
        let (x, y) = ((i % w) as i32 + x0, (i / w) as i32 + y0);
        let cov = (0.5 - sdf(x as f32, y as f32, pr, rad)).clamp(0.0, 1.0);
        if cov <= 0.0 {
            continue;
        }
        let g = lum(*c);
        let s = if transparent { *c } else { [g + (c[0] - g) * 0.95, g + (c[1] - g) * 0.95, g + (c[2] - g) * 0.95] };
        let n = {
            let hsh = (x as u32).wrapping_mul(73_856_093) ^ (y as u32).wrapping_mul(19_349_663);
            ((hsh >> 7) % 1000) as f32 / 1000.0 - 0.5
        } * 7.0;
        let idx = (y as u32 * bw + x as u32) as usize;
        let d = px[idx];
        let orig = [((d >> 16) & 255) as f32, ((d >> 8) & 255) as f32, (d & 255) as f32];
        let mut out = [0u8; 3];
        for ch in 0..3 {
            let glass = (s[ch] + (t[ch] - s[ch]) * a + n).clamp(0.0, 255.0);
            out[ch] = (orig[ch] + (glass - orig[ch]) * cov).round().clamp(0.0, 255.0) as u8;
        }
        px[idx] = ((out[0] as u32) << 16) | ((out[1] as u32) << 8) | out[2] as u32;
    }
}

/// e4 of look-and-feel section 8: (1/2/0.22, 4/8/0.16, 16/32/0.30, 40/80/0.32) as (y, blur, alpha), stacked soft layers.
fn elevation_e4(buf: &mut Renderer, r: Rect, radius: f32) {
    for (dy, blur, alpha) in [(1, 2, 0.22f32), (4, 8, 0.16), (16, 32, 0.30), (40, 80, 0.32)] {
        let n = (blur / 2).clamp(1, 20);
        for i in 0..n {
            let grow = blur as f32 / 2.0 * (i as f32 + 1.0) / n as f32;
            let a = alpha / n as f32;
            let g = grow.round() as i32;
            rrect_a(buf, (r.0 - g, r.1 + dy - g, r.2 + 2 * g, r.3 + 2 * g), radius + grow, [0, 0, 0], a);
        }
    }
}

impl CameraUi {
    // ---- the sheet's state ----

    /// 0 closed .. 1 open, on the 360 ms (open) or 220 ms (close) standard ease.
    pub fn sheet_progress(&self) -> f32 {
        let (from, to, t0, dur) = self.sheet_anim;
        if self.reduce_motion || dur == 0 {
            return to;
        }
        let t = (self.now_ms.saturating_sub(t0) as f32 / dur as f32).clamp(0.0, 1.0);
        from + (to - from) * ease(t)
    }

    pub fn sheet_visible(&self) -> bool {
        self.sheet_open || self.sheet_progress() > 0.001
    }

    pub fn open_sheet(&mut self, by_keyboard: bool) {
        if self.access != Access::Live || self.sheet_open {
            return;
        }
        self.modes = self.camera.as_ref().map(|c| c.modes()).unwrap_or_default();
        let from = self.sheet_progress();
        self.sheet_open = true;
        self.sheet_anim = (from, 1.0, self.now_ms, OPEN_MS);
        self.sw_anim = [self.grid_t_target(), self.sound_t_target(), self.mirror_t_target()].map(|v| (v, v, 0));
        self.seg_timer = {
            let v = self.timer_index() as f32;
            (v, v, 0)
        };
        if by_keyboard {
            self.focus = Some("res".into());
        }
    }

    pub fn close_sheet(&mut self) {
        if !self.sheet_open {
            return;
        }
        let from = self.sheet_progress();
        self.sheet_open = false;
        self.sheet_anim = (from, 0.0, self.now_ms, CLOSE_MS);
        self.res_dd = None;
        if self.focus.as_deref().is_some_and(|f| f == "res" || f.starts_with("set:")) {
            self.focus = Some("gear".into());
        }
    }

    pub fn toggle_sheet(&mut self, by_keyboard: bool) {
        if self.sheet_open {
            self.close_sheet();
        } else {
            self.open_sheet(by_keyboard);
        }
    }

    fn grid_t_target(&self) -> f32 {
        self.show_grid as u8 as f32
    }
    fn sound_t_target(&self) -> f32 {
        self.sound.is_enabled() as u8 as f32
    }
    fn mirror_t_target(&self) -> f32 {
        self.mirror.should_mirror_preview() as u8 as f32
    }

    pub fn timer_index(&self) -> usize {
        TIMER_OPTIONS.iter().position(|o| *o == self.timer.option()).unwrap_or(0)
    }

    /// The knob position (0..1) of switch `i` (grid, sound, mirror) on its 140 ms slide.
    fn sw_t(&mut self, i: usize, target: f32) -> f32 {
        let (from, to, t0) = self.sw_anim[i];
        let cur = |s: &Self, from: f32, to: f32, t0: u64| {
            if s.reduce_motion {
                to
            } else {
                from + (to - from) * ease((s.now_ms.saturating_sub(t0) as f32 / FAST_MS as f32).clamp(0.0, 1.0))
            }
        };
        let now_v = cur(self, from, to, t0);
        if (to - target).abs() > f32::EPSILON {
            self.sw_anim[i] = (now_v, target, self.now_ms);
            return now_v;
        }
        now_v
    }

    // ---- settings ----

    /// Any change of a setting stops a countdown in progress.
    fn setting_changed(&mut self) {
        self.cancel_countdown();
    }

    pub fn set_timer(&mut self, o: TimerOption) {
        if self.timer.option() == o {
            return;
        }
        let at = self.seg_timer_pos();
        self.seg_timer = (at, TIMER_OPTIONS.iter().position(|x| *x == o).unwrap_or(0) as f32, self.now_ms);
        self.timer.set_option(o);
        self.setting_changed();
    }

    fn seg_timer_pos(&self) -> f32 {
        let (from, to, t0) = self.seg_timer;
        if self.reduce_motion {
            return to;
        }
        from + (to - from) * ease((self.now_ms.saturating_sub(t0) as f32 / FAST_MS as f32).clamp(0.0, 1.0))
    }

    pub fn set_grid(&mut self, on: bool) {
        self.show_grid = on;
        self.save_setting("show_grid", serde_json::json!(on));
        self.setting_changed();
    }

    pub fn set_capture_sound(&mut self, on: bool) {
        self.sound.set_enabled(on);
        self.save_setting("capture_sound", serde_json::json!(on));
        self.setting_changed();
    }

    /// Choose a mode of the camera (the stream restarts at that size). Not while recording.
    pub fn set_resolution(&mut self, m: (u32, u32)) {
        if self.rec.recording {
            self.last_error = Some("the size cannot change while recording".into());
            return;
        }
        if let Some(cam) = self.camera.as_mut() {
            match cam.set_resolution(m.0, m.1) {
                Ok(()) => {
                    self.frame = None;
                    self.prev_sample.clear();
                    self.save_setting("resolution", serde_json::json!(format!("{}x{}", m.0, m.1)));
                }
                Err(e) => self.last_error = Some(e),
            }
        }
        self.setting_changed();
    }

    /// The folder the portal's chooser returned.
    pub fn set_save_location(&mut self, p: PathBuf) {
        self.save_setting("save_location", serde_json::json!(p.to_string_lossy()));
        // one setting: photos (Camera/DATE/IMG_*.jpg) and videos (Camera/VID_*.mp4) go under it
        self.videos = p.clone();
        self.pictures = p;
        self.setting_changed();
    }

    pub fn save_setting(&self, key: &str, value: serde_json::Value) {
        (self.config_writer)(key, value);
    }

    // ---- the self-timer ----

    pub fn cancel_countdown(&mut self) {
        self.timer.cancel();
        self.timer_arc_fraction = 0.0;
    }

    /// The shutter while a timer is set: the first press starts the countdown, a press during it cancels.
    pub(super) fn start_or_cancel_countdown(&mut self) -> bool {
        if self.timer.is_counting_down() {
            self.cancel_countdown();
            return true;
        }
        if self.timer.option().is_active() {
            self.timer.start(self.clock_now());
            self.timer_last_ms = self.now_ms;
            self.timer_arc_fraction = 1.0;
            return true;
        }
        false
    }

    /// Time passes: a second off the countdown at a time, the arc round the shutter, and the shot when it reaches 0.
    pub(super) fn tick_countdown(&mut self) -> bool {
        if !self.timer.is_counting_down() {
            return false;
        }
        while self.now_ms.saturating_sub(self.timer_last_ms) >= 1000 && self.timer.is_counting_down() {
            self.timer_last_ms += 1000;
            if self.timer.tick(self.clock_now()) == TimerTickResult::Capture {
                self.timer_arc_fraction = 0.0;
                self.fire_shutter();
                return true;
            }
        }
        self.timer_arc_fraction = self.timer.ring_fraction(self.clock_now());
        true
    }

    /// The numeral in the middle of the preview (`figure`, tabular).
    pub(super) fn draw_countdown(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        let Some(n) = self.timer.display_numeral() else { return };
        let r = self.preview_rect(w, h).unwrap_or((0, 0, w, h));
        text_center(buf, &mut fonts.figure, r, &n.to_string(), tok(theme, "text_primary"));
    }

    // ---- drawing ----

    /// The gear: 28 x 28, 16 px from the right edge and the top.
    pub fn gear_rect(&self, w: i32) -> Rect {
        (w - MARGIN - 28, MARGIN, 28, 28)
    }

    pub(super) fn draw_gear(&mut self, buf: &mut Renderer, theme: &Theme, w: i32) {
        let r = self.gear_rect(w);
        let on = self.sheet_open;
        let (cx, cy) = (r.0 as f32 + 14.0, r.1 as f32 + 14.0);
        // the hole shows what is behind the glyph
        let behind = if on { tok(theme, "selected") } else { pixel(buf, ((cx * buf.scale_f()) as i32).clamp(0, buf.size_px().0 as i32 - 1), ((cy * buf.scale_f()) as i32).clamp(0, buf.size_px().1 as i32 - 1)) };
        if on {
            rrect(buf, r, 10.0, tok(theme, "selected"));
        } else if self.hover.as_deref() == Some("gear") {
            rrect_a(buf, r, 10.0, tok(theme, "hover"), 1.0);
        }
        let ink = tok(theme, if on { "text_primary" } else { "text_secondary" });
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            line(buf, cx + a.cos() * 6.5, cy + a.sin() * 6.5, cx + a.cos() * 10.0, cy + a.sin() * 10.0, 3.0, ink);
        }
        sankasi_toolkit::controls::aa_circle(buf, cx, cy, 8.0, ink);
        let hole = if self.hover.as_deref() == Some("gear") && !on { tok(theme, "hover") } else { behind };
        sankasi_toolkit::controls::aa_circle(buf, cx, cy, 4.0, hole);
        self.hits.add(r, "gear");
    }

    /// Where the sheet is: bottom-centre of the preview area, 24 px above the shutter row (the segmented control), 40 px lower while it slides.
    pub fn sheet_rect(&self, w: i32, h: i32) -> Rect {
        let p = ease_progress(self.sheet_progress());
        let seg_top = h - 24 - 64 - 12 - 32;
        let bottom = seg_top - 24;
        let top = (bottom - SHEET_H).max(8);
        let x = ((w - SHEET_W) / 2).max(8);
        (x, top + ((1.0 - p) * SLIDE_PX).round() as i32, SHEET_W, SHEET_H)
    }

    /// The sheet and its rows, over everything but the open resolution list.
    pub(super) fn draw_sheet(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        if !self.sheet_visible() {
            return;
        }
        let p = self.sheet_progress().clamp(0.0, 1.0);
        let opacity = if self.reduce_motion { 1.0 } else { p };
        let snapshot = (opacity < 0.999).then(|| buf.pixels_mut().to_vec());
        let r = self.sheet_rect(w, h);
        elevation_e4(buf, r, 20.0);
        // glass: the blurred backdrop under a tint; opaque with Reduce Transparency
        let tint = theme.token("sheet").unwrap_or_else(|| tok(theme, "popover"));
        glass_fill(buf, (r.0, r.1, r.2, r.3), 20.0, tint, theme.reduce_transparency);
        // BL4939 (ux/glass-window-media-apps): the sheet is a glass card — it carries the rim
        // light per liquid-glass.md (opaque with Reduce Transparency stays as it was).
        if !theme.reduce_transparency {
            sankasi_toolkit::glass::rim_light(buf, r.0, r.1, r.2, r.3, 20.0, 0.45);
        }
        ring_rrect(buf, r, 20.0, 1.0, tok(theme, "border"), 1.0);
        self.hits.add(r, "sheet");
        // the title: title3, 12 px from the top
        text_row(buf, &mut fonts.title3, r.0 + PAD_X, r.1 + 12, 24, "Camera Settings", tok(theme, "text_primary"));
        let row = |i: i32| (r.0, r.1 + 12 + 24 + 12 + i * (ROW_H + ROW_GAP), SHEET_W, ROW_H);
        let right = r.0 + SHEET_W - PAD_X;
        let label = |buf: &mut Renderer, fonts: &mut Fonts, row: Rect, s: &str, c: Rgb| text_row(buf, &mut fonts.body, row.0 + PAD_X, row.1, row.3, s, c);
        let primary = tok(theme, "text_primary");
        // 0 resolution: the ghost trigger
        let rr = row(0);
        label(buf, fonts, rr, "Resolution", primary);
        let trig = (right - 140, rr.1 + 4, 140, 28);
        let cur = self.camera.as_ref().map(|c| c.resolution()).filter(|m| m.0 > 0).or_else(|| self.frame.as_ref().map(|f| (f.w, f.h)));
        let value = cur.map(mode_label).unwrap_or_else(|| "\u{2014}".into());
        let hot = self.hover.as_deref() == Some("res") || self.res_dd.as_ref().is_some_and(|d| d.open);
        if hot {
            rrect_a(buf, trig, 10.0, tok(theme, "hover"), 0.6);
        }
        ring_rrect(buf, trig, 10.0, 1.0, if self.res_dd.as_ref().is_some_and(|d| d.open) { tok(theme, "accent") } else { tok(theme, "border") }, 1.0);
        text_row(buf, &mut fonts.body, trig.0 + 12, trig.1, trig.3, &value, tok(theme, "text_action"));
        let (ccx, ccy) = (trig.0 + trig.2 - 18, trig.1 + trig.3 / 2);
        for i in 0..4 {
            fill(buf, (ccx - 4 + i, ccy - 1 + i, 1, 2), tok(theme, "text_secondary"));
            fill(buf, (ccx + 4 - i, ccy - 1 + i, 1, 2), tok(theme, "text_secondary"));
        }
        if !self.modes.is_empty() {
            self.hits.add(trig, "res");
        }
        // 1 grid, 3 sound, 4 mirror: 40 x 22 switches
        let (g, snd, front) = (self.show_grid, self.sound.is_enabled(), self.mirror.facing == CameraFacing::Front);
        let mir = self.mirror.should_mirror_preview();
        for (i, (idx, name, on, enabled, id)) in [(1, "Grid overlay", g, true, "set:grid"), (3, "Capture sound", snd, true, "set:sound"), (4, "Mirror front camera", mir, front, "set:mirror")].into_iter().enumerate() {
            let rw = row(idx);
            label(buf, fonts, rw, name, if enabled { primary } else { tok(theme, "text_muted") });
            let sw = (right - 40, rw.1 + 7, 40, 22);
            if enabled {
                let t = self.sw_t(i, on as u8 as f32);
                sankasi_toolkit::controls::draw_switch(buf, theme, sw.0, sw.1, t, false);
                self.hits.add((sw.0 - 4, rw.1, sw.2 + 4, rw.3), id);
            } else {
                sankasi_toolkit::controls::draw_switch_disabled(buf, theme, sw.0, sw.1, false);
            }
        }
        // 2 self-timer: 144 x 28, three 48 px segments, a pill track and a sliding selected fill
        let rt = row(2);
        label(buf, fonts, rt, "Self-timer", primary);
        let track = (right - 144, rt.1 + 4, 144, 28);
        ring_rrect(buf, track, 14.0, 1.0, tok(theme, "border"), 1.0);
        let fx = track.0 as f32 + 48.0 * self.seg_timer_pos();
        rrect(buf, (fx.round() as i32 + 1, track.1 + 1, 46, 26), 13.0, tok(theme, "selected"));
        for (i, o) in TIMER_OPTIONS.iter().enumerate() {
            let seg = (track.0 + 48 * i as i32, track.1, 48, 28);
            let on = self.timer.option() == *o;
            text_center(buf, &mut fonts.headline, seg, o.label(), tok(theme, if on { "text_primary" } else { "text_secondary" }));
            self.hits.add(seg, format!("set:timer:{i}"));
        }
        // 5 save location: the ghost action label, cut at 160 px
        let rs = row(5);
        label(buf, fonts, rs, "Save location", primary);
        let shown = fit(&fonts.body, &shown_path(&self.pictures), 160);
        let tw = text_w(&fonts.body, &shown);
        let lab = (right - tw, rs.1 + 4, tw, 28);
        let hov = theme.token("text_action_hover").unwrap_or_else(|| mix(tok(theme, "text_action"), [255, 255, 255], 0.2));
        text_row(buf, &mut fonts.body, lab.0, lab.1, lab.3, &shown, if self.hover.as_deref() == Some("set:save") { hov } else { tok(theme, "text_action") });
        self.hits.add((lab.0 - 4, rs.1, lab.2 + 4, rs.3), "set:save");
        // the keyboard ring on the focused control
        if let Some(f) = self.focus.clone() {
            if let Some((fr, rad)) = self.sheet_focus_rect(&f) {
                // BL4446 (design): the keyboard outline outside the control itself
                sankasi_toolkit::focus::draw_focus_ring_themed(buf, fr.0 as f32, fr.1 as f32, fr.2 as f32, fr.3 as f32, (rad - 2.0).max(0.0), theme);
            }
        }
        if let Some(snap) = snapshot {
            let px = buf.pixels_mut();
            for (d, s) in px.iter_mut().zip(snap) {
                if *d != s {
                    let (a, b) = ([(s >> 16) as u8, (s >> 8) as u8, s as u8], [(*d >> 16) as u8, (*d >> 8) as u8, *d as u8]);
                    let m = mix(a, b, opacity);
                    *d = ((m[0] as u32) << 16) | ((m[1] as u32) << 8) | m[2] as u32;
                }
            }
        }
    }

    /// The rectangle and corner radius a sheet control's focus ring goes round (the timer: its active segment).
    pub(super) fn sheet_focus_rect(&self, id: &str) -> Option<(Rect, f32)> {
        match id {
            "set:timer" => self.hits.rect_of(&format!("set:timer:{}", self.timer_index())).map(|r| (r, 14.0)),
            "res" => self.hits.rect_of("res").map(|r| (r, 9.0)),
            "set:save" => self.hits.rect_of("set:save").map(|r| ((r.0, r.1 + 4, r.2, r.3 - 8), 9.0)),
            "set:grid" | "set:sound" | "set:mirror" => self.hits.rect_of(id).map(|r| ((r.0 + 4, r.1 + 7, 40, 22), 11.0)),
            _ => None,
        }
    }

    /// The resolution list, over the sheet (call last).
    pub(super) fn draw_res_popup(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        let Some(trig) = self.hits.rect_of("res") else { return };
        let now = self.now_ms;
        let rm = self.reduce_motion;
        if let Some(dd) = self.res_dd.as_mut() {
            dd.draw_popup(buf, theme, fonts, trig, (w, h), now, rm);
        }
    }

    // ---- input ----

    fn open_res_list(&mut self) {
        if self.modes.is_empty() {
            return;
        }
        let cur = self.camera.as_ref().map(|c| c.resolution()).unwrap_or((0, 0));
        let sel = self.modes.iter().position(|m| *m == cur).unwrap_or(0);
        let mut dd = Dropdown::from_strings(self.modes.iter().map(|m| mode_label(*m)).collect(), sel);
        dd.open_at(self.now_ms);
        self.res_dd = Some(dd);
    }

    /// A click on a sheet id.
    pub(super) fn sheet_act(&mut self, id: &str) -> bool {
        match id {
            "gear" => self.toggle_sheet(self.focus.as_deref() == Some("gear")),
            "sheet" => {}
            "res" => {
                if self.res_dd.as_ref().is_some_and(|d| d.open) {
                    self.res_dd = None;
                } else {
                    self.open_res_list();
                }
            }
            "set:grid" => self.set_grid(!self.show_grid),
            "set:sound" => self.set_capture_sound(!self.sound.is_enabled()),
            "set:mirror" => {
                self.toggle_mirror();
                self.setting_changed();
            }
            "set:save" => self.requests.pick_folder = true,
            "set:timer" => {}
            t if t.starts_with("set:timer:") => {
                let i: usize = t["set:timer:".len()..].parse().unwrap_or(0);
                self.set_timer(TIMER_OPTIONS[i.min(2)]);
            }
            _ => return false,
        }
        true
    }

    /// A pointer release while the resolution list is open: a row picks, anything else closes it (and the click goes no further).
    pub(super) fn res_list_click(&mut self, x: i32, y: i32) -> Option<bool> {
        let dd = self.res_dd.as_mut()?;
        if !dd.open {
            self.res_dd = None;
            return None;
        }
        let out = dd.click(x, y);
        if let DdOut::Chosen(i) = out {
            self.res_dd = None;
            if let Some(m) = self.modes.get(i).copied() {
                self.set_resolution(m);
            }
        } else {
            self.res_dd = None;
        }
        Some(true)
    }

    pub(super) fn res_list_hover(&mut self, x: i32, y: i32) -> bool {
        self.res_dd.as_mut().is_some_and(|d| d.hover(x, y))
    }

    /// Keys while the sheet is open; None: not the sheet's.
    pub(super) fn sheet_key(&mut self, code: u32, shift: bool) -> Option<bool> {
        if let Some(dd) = self.res_dd.as_mut() {
            let out = dd.key(code, self.now_ms);
            return Some(match out {
                DdOut::Chosen(i) => {
                    self.res_dd = None;
                    if let Some(m) = self.modes.get(i).copied() {
                        self.set_resolution(m);
                    }
                    true
                }
                DdOut::Closed => {
                    self.res_dd = None;
                    true
                }
                DdOut::Handled => true,
                DdOut::Ignored => false,
            });
        }
        let focus = self.focus.clone();
        match code {
            1 => {
                self.close_sheet();
                Some(true)
            }
            15 => {
                let stops: Vec<&str> = TAB_ORDER.iter().copied().filter(|s| *s != "set:mirror" || self.mirror.facing == CameraFacing::Front).filter(|s| *s != "res" || !self.modes.is_empty()).collect();
                let at = focus.as_deref().and_then(|f| stops.iter().position(|s| *s == f));
                let n = stops.len();
                let next = match (at, shift) {
                    (None, false) => 0,
                    (None, true) => n - 1,
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                };
                self.focus = Some(stops[next].to_string());
                Some(true)
            }
            57 | 28 | 96 => match focus.as_deref() {
                Some("res") => {
                    self.open_res_list();
                    Some(true)
                }
                Some(f) if f.starts_with("set:") && f != "set:timer" => Some(self.sheet_act(f)),
                Some("set:timer") => Some(true),
                _ => None,
            },
            105 | 106 if focus.as_deref() == Some("set:timer") => {
                let i = self.timer_index() as i32 + if code == 106 { 1 } else { -1 };
                self.set_timer(TIMER_OPTIONS[i.clamp(0, 2) as usize]);
                Some(true)
            }
            _ => None,
        }
    }
}

fn ease_progress(p: f32) -> f32 {
    p.clamp(0.0, 1.0)
}
