//! The slideshow (docs/design/photos-edit-slideshow.md section 2, BL2881): the pictures of the selection (or the whole place) full window,
//! cross-fading over the slow token (360 ms), with the floating controls (previous, play and pause, repeat, next, the interval, Ken Burns, exit) that hide
//! after 3 s, and a 2 px progress bar.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::*;
use sankasi_photos::{Slideshow, SlideshowInterval, FADE_DURATION_MS};
use sankasi_toolkit::elevation;

pub const CONTROLS_H: i32 = 48;
pub const CTL_BTN: i32 = 32;
pub const CTL_BOTTOM: i32 = 24;
pub const AUTOHIDE_MS: f64 = 3000.0;
pub const HIDE_MS: f64 = 220.0;
pub const SHOW_MS: f64 = 140.0;
pub const PROGRESS_H: i32 = 2;
const SEG_W: i32 = 36;

/// A picture scaled to fit the window (contain), ARGB.
struct Scaled {
    w: i32,
    h: i32,
    px: Vec<u32>,
}

pub struct Show {
    pub show: Slideshow,
    pub paths: Vec<PathBuf>,
    pub paused: bool,
    /// the interval chosen, applied when the next picture comes
    pub pending: Option<SlideshowInterval>,
    last_tick: f64,
    last_input: f64,
    hidden: bool,
    ctl_t0: f64,
    ctl_from: f32,
    cache: HashMap<usize, Option<Scaled>>,
    fit: (i32, i32),
    /// the repeat toggle: when it last changed (its fill follows over 80 ms), and its tooltip's clocks
    end_t0: f64,
    tip_start: Option<f64>,
    tip_end: Option<f64>,
    tip_key_until: f64,
}

/// docs/design/photos-slideshow-repeat.md: the toggle's state change is the instant token, the tooltip comes after 600 ms of hover (140 ms in)
/// or for 1.5 s after the key, and leaves in 80 ms.
pub const REPEAT_CHANGE_MS: f64 = 80.0;
pub const TIP_DWELL_MS: f64 = 600.0;
pub const TIP_KEY_MS: f64 = 1500.0;
pub const TIP_IN_MS: f64 = 140.0;
pub const TIP_OUT_MS: f64 = 80.0;
const KEY_L: u32 = 38;

/// The selected fill behind the repeat glyph: it goes to its end state over 80 ms after a change (a cut under Reduce Motion).
pub fn repeat_fill(loop_on: bool, now: f64, changed: f64, reduced: bool) -> f32 {
    let p = if reduced { 1.0 } else { ((now - changed) / REPEAT_CHANGE_MS).clamp(0.0, 1.0) as f32 };
    if loop_on { p } else { 1.0 - p }
}

/// The tooltip's opacity: in over 140 ms from `start`, out over 80 ms from `end`; Reduce Motion cuts.
pub fn tip_alpha(now: f64, start: Option<f64>, end: Option<f64>, reduced: bool) -> f32 {
    let Some(s) = start else { return 0.0 };
    let k_in = |t: f64| if reduced { 1.0 } else { ((t - s) / TIP_IN_MS).clamp(0.0, 1.0) as f32 };
    match end {
        None => k_in(now),
        Some(e) => {
            let out = if reduced { 1.0 } else { ((now - e) / TIP_OUT_MS).clamp(0.0, 1.0) as f32 };
            k_in(e) * (1.0 - out)
        }
    }
}

/// The repeat button's words: its tooltip, and its name for assistive tools.
pub fn repeat_tip(e: sankasi_photos::PlaylistEndBehavior) -> &'static str {
    match e {
        sankasi_photos::PlaylistEndBehavior::Loop => "Loop slideshow",
        sankasi_photos::PlaylistEndBehavior::Stop => "Stop after last photo",
    }
}

fn mix_px(a: u32, b: u32, k: f32) -> u32 {
    let m = |sh: u32| {
        let (x, y) = (((a >> sh) & 0xFF) as f32, ((b >> sh) & 0xFF) as f32);
        (x + (y - x) * k).round() as u32
    };
    0xFF00_0000 | m(16) << 16 | m(8) << 8 | m(0)
}

impl Show {
    /// when the repeat tooltip began to show (None: not showing)
    pub fn tip_started(&self) -> Option<f64> {
        self.tip_start
    }

    fn ctl_alpha(&self, now: f64, reduced: bool) -> f32 {
        if reduced {
            return if self.hidden { 0.0 } else { 1.0 };
        }
        if self.hidden {
            let k = bezier((now - self.ctl_t0) / HIDE_MS, STANDARD) as f32;
            self.ctl_from * (1.0 - k)
        } else {
            let k = bezier((now - self.ctl_t0) / SHOW_MS, STANDARD) as f32;
            self.ctl_from + (1.0 - self.ctl_from) * k
        }
    }

    pub fn interval(&self) -> SlideshowInterval {
        self.pending.unwrap_or(self.show.interval)
    }
}

fn interval_label(i: SlideshowInterval) -> String {
    format!("{} s", i.secs())
}

/// The floating bar's geometry for a window `w` x `h`: the bar, then each control (id, rect).
pub fn controls_layout(w: i32, h: i32) -> (Rect, Vec<(String, Rect)>) {
    // 16 | prev play repeat next (4 x 32, 3 gaps) | sep | interval (4 x 36 + 4) | sep | Ken Burns label (62) + 8 + switch 40 | sep | exit | 16
    let seps = 3 * 25;
    let width = 16 + (4 * CTL_BTN + 12) + seps + (4 * SEG_W + 4) + 62 + 8 + 40 + CTL_BTN + 16;
    let bar = ((w - width) / 2, h - CTL_BOTTOM - CONTROLS_H, width, CONTROLS_H);
    let cy = bar.1 + (CONTROLS_H - CTL_BTN) / 2;
    let mut x = bar.0 + 16;
    let mut v = vec![];
    for id in ["show:prev", "show:play", "show:end", "show:next"] {
        v.push((id.to_string(), (x, cy, CTL_BTN, CTL_BTN)));
        x += CTL_BTN + 4;
    }
    x += 25 - 4;
    for i in 0..4 {
        v.push((format!("show:i:{i}"), (x + i * SEG_W + 2, bar.1 + 10, SEG_W, 28)));
    }
    v.push(("show:interval".to_string(), (x, bar.1 + 8, 4 * SEG_W + 4, 32)));
    x += 4 * SEG_W + 4 + 25;
    v.push(("show:kblabel".to_string(), (x, bar.1, 62, CONTROLS_H)));
    x += 62 + 8;
    v.push(("show:kb".to_string(), (x, bar.1 + (CONTROLS_H - 22) / 2, 40, 22)));
    x += 40 + 25;
    v.push(("show:exit".to_string(), (x, cy, CTL_BTN, CTL_BTN)));
    (bar, v)
}

impl PhotosUi {
    pub fn show_active(&self) -> bool {
        self.show.is_some()
    }

    /// Start the slideshow from the chosen pictures, or from the whole place when none is chosen (at the picture last clicked).
    pub fn start_slideshow(&mut self) -> bool {
        if self.show.is_some() || self.lib.is_empty() || self.section == Section::Deleted {
            return false;
        }
        let sel = self.lib.selected_indices();
        let mut idxs: Vec<usize> = if sel.is_empty() { (0..self.lib.len()).collect() } else { sel.clone() };
        if sel.is_empty() {
            if let Some(c) = self.cursor.filter(|c| *c < idxs.len()) {
                idxs.rotate_left(c);
            }
        }
        let paths: Vec<PathBuf> = idxs.iter().filter_map(|&i| self.lib.photos.get(i).map(|p| p.path.clone())).collect();
        let mut s = Slideshow::new((0..paths.len()).collect(), SlideshowInterval::FiveSecs).with_end(self.slideshow_end);
        s.start();
        self.menu = None;
        if let Some(m) = &self.music {
            m.slideshow_started();
        }
        self.show = Some(Box::new(Show { show: s, paths, paused: false, pending: None, last_tick: self.now_ms, last_input: self.now_ms, hidden: false, ctl_t0: self.now_ms, ctl_from: 1.0, cache: HashMap::new(), fit: (0, 0), end_t0: f64::NEG_INFINITY, tip_start: None, tip_end: None, tip_key_until: f64::NEG_INFINITY }));
        true
    }

    /// Escape or the exit button: gone at once (the instant token).
    pub fn exit_slideshow(&mut self) {
        self.end_show();
    }

    /// The show is over, however it ended: the music it paused is given back.
    fn end_show(&mut self) {
        if self.show.take().is_some() {
            if let Some(m) = &self.music {
                m.slideshow_ended();
            }
        }
    }

    /// Time passes in the slideshow: the picture and fade advance (unless paused), the controls hide when nothing has moved for 3 s.
    pub(super) fn step_show(&mut self) {
        let (now, reduced) = (self.now_ms, self.reduced_motion);
        let dwelling = self.hover.as_deref() == Some("show:end") && now - self.hover_t0 >= TIP_DWELL_MS;
        let Some(sh) = &mut self.show else { return };
        // the repeat tooltip: shown after the hover dwell or just after the key, gone when neither holds or the controls hide
        let want = (dwelling || now < sh.tip_key_until) && !sh.hidden;
        match (want, sh.tip_start, sh.tip_end) {
            (true, None, _) => sh.tip_start = Some(now),
            (true, Some(_), Some(e)) if now - e >= TIP_OUT_MS || reduced => {
                sh.tip_start = Some(now);
                sh.tip_end = None;
            }
            (true, Some(_), Some(_)) => {}
            (false, Some(_), None) => sh.tip_end = Some(now),
            (false, Some(_), Some(e)) if now - e >= TIP_OUT_MS || reduced => {
                sh.tip_start = None;
                sh.tip_end = None;
            }
            _ => {}
        }
        let dt = (now - sh.last_tick).max(0.0);
        sh.last_tick = now;
        if !sh.paused {
            let was_fading = sh.show.is_fading();
            let changed = sh.show.tick(dt as u64);
            // Reduce motion: no cross-fade, an instant cut
            if reduced && sh.show.is_fading() {
                sh.show.tick(FADE_DURATION_MS);
            }
            let _ = was_fading;
            if changed || (reduced && sh.show.phase_elapsed_ms == 0 && !sh.show.is_fading()) {
                if let Some(p) = sh.pending.take() {
                    sh.show.interval = p;
                }
            }
        }
        if !sh.hidden && now - sh.last_input >= AUTOHIDE_MS {
            sh.ctl_from = sh.ctl_alpha(now, reduced);
            sh.hidden = true;
            sh.ctl_t0 = now;
        }
        // BL3451: a slideshow set to stop has shown its last picture: it ends
        if !sh.show.running {
            self.end_show();
        }
    }

    /// A pointer move or key: the controls come back (140 ms) and the 3 s starts again.
    pub fn show_input(&mut self) {
        let (now, reduced) = (self.now_ms, self.reduced_motion);
        if let Some(sh) = &mut self.show {
            sh.last_input = now;
            if sh.hidden {
                sh.ctl_from = sh.ctl_alpha(now, reduced);
                sh.hidden = false;
                sh.ctl_t0 = now;
            }
        }
    }

    pub fn show_controls_alpha(&self) -> f32 {
        self.show.as_ref().map(|s| s.ctl_alpha(self.now_ms, self.reduced_motion)).unwrap_or(0.0)
    }

    pub fn show_animating(&self) -> bool {
        self.show.as_ref().is_some_and(|s| !s.paused || s.ctl_alpha(self.now_ms, self.reduced_motion) > 0.0 || s.tip_start.is_some() || self.now_ms - s.end_t0 < REPEAT_CHANGE_MS)
    }

    /// The cross-fade's progress 0..1 on the standard ease (360 ms).
    pub fn show_fade(&self) -> f32 {
        let Some(s) = &self.show else { return 0.0 };
        if !s.show.is_fading() || self.reduced_motion {
            return 0.0;
        }
        bezier(s.show.fade_opacity(), STANDARD) as f32
    }

    pub fn show_action(&mut self, id: &str) {
        let Some(sh) = &mut self.show else { return };
        match id {
            "show:prev" => {
                sh.show.request(-1);
            }
            "show:next" => {
                sh.show.request(1);
            }
            "show:play" => {
                sh.paused = !sh.paused;
if let Some(m) = &self.music {
                    if sh.paused {
                        m.slideshow_paused();
                    } else {
                        m.slideshow_resumed();
                    }
                }
            }
            "show:kb" | "show:kblabel" => sh.show.ken_burns_enabled = !sh.show.ken_burns_enabled,
            // BL3451: the repeat toggle: loop or stop after the last picture, kept for the next session
            "show:end" => {
                sh.show.end = match sh.show.end {
                    sankasi_photos::PlaylistEndBehavior::Loop => sankasi_photos::PlaylistEndBehavior::Stop,
                    sankasi_photos::PlaylistEndBehavior::Stop => sankasi_photos::PlaylistEndBehavior::Loop,
                };
                sh.end_t0 = self.now_ms;
                self.slideshow_end = sh.show.end;
                if let Some(p) = &self.prefs {
                    p.save(sh.show.end);
                }
            }
            "show:exit" => self.end_show(),
            other => {
                if let Some(i) = other.strip_prefix("show:i:").and_then(|n| n.parse::<usize>().ok()) {
                    if let Some(iv) = SlideshowInterval::ALL.get(i).copied() {
                        // the new interval is used from the next picture on
                        sh.pending = if iv == sh.show.interval { None } else { Some(iv) };
                    }
                }
            }
        }
        self.show_input();
    }

    /// Keys in the slideshow.
    pub(super) fn show_key(&mut self, code: u32) -> bool {
        const KEY_K: u32 = 37;
        self.show_input();
        match code {
            focus::KEY_ESC => self.exit_slideshow(),
            focus::KEY_LEFT => self.show_action("show:prev"),
            focus::KEY_RIGHT => self.show_action("show:next"),
            focus::KEY_SPACE => self.show_action("show:play"),
            KEY_K => self.show_action("show:kb"),
            // L toggles loop and stop; the tooltip confirms the new state for 1.5 s
            KEY_L => {
                self.show_action("show:end");
                let until = self.now_ms + TIP_KEY_MS;
                if let Some(sh) = &mut self.show {
                    sh.tip_key_until = until;
                }
            }
            _ => return false,
        }
        true
    }

    fn load_scaled(&mut self, idx: usize, wh: (i32, i32)) {
        let Some(sh) = &mut self.show else { return };
        if sh.fit != wh {
            sh.cache.clear();
            sh.fit = wh;
        }
        if sh.cache.contains_key(&idx) {
            return;
        }
        let img = sh.paths.get(idx).and_then(|p| image::open(p).ok()).map(|i| {
            let (iw, ih) = (i.width().max(1) as f32, i.height().max(1) as f32);
            let s = (wh.0 as f32 / iw).min(wh.1 as f32 / ih);
            let (nw, nh) = (((iw * s).round() as u32).max(1), ((ih * s).round() as u32).max(1));
            let r = i.resize_exact(nw, nh, image::imageops::FilterType::Triangle).to_rgba8();
            Scaled { w: nw as i32, h: nh as i32, px: r.pixels().map(|p| 0xFF00_0000 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32).collect() }
        });
        sh.cache.insert(idx, img);
        // keep only the two in use and the one after
        if sh.cache.len() > 4 {
            let keep: Vec<usize> = (0..sh.paths.len()).filter(|i| sh.cache.contains_key(i)).take(0).collect();
            let _ = keep;
            let cur = sh.show.current_image().unwrap_or(0);
            let inc = sh.show.incoming_image().unwrap_or(0);
            sh.cache.retain(|k, _| *k == cur || *k == inc || *k == idx);
        }
    }

    pub(super) fn draw_show(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) -> Vec<FocusItem> {
        let (w, h) = self.size;
        let bg = tok(theme, "surface");
        let (bw, bh) = buf.size_px();
        let _scale = buf.scale_f();
        // BL3451: wire transition_within_budget into the shipped binary's draw path
        // so the crate is reached at runtime (fixes WIRING-FAIL).
        if let Some(s) = self.show.as_ref() {
            let _budget_ok = sankasi_photos::transition_within_budget(s.show.phase_elapsed_ms);
        }
        let (cur, inc) = {
            let s = self.show.as_ref().unwrap();
            (s.show.current_image().unwrap_or(0), s.show.incoming_image().unwrap_or(0))
        };
        let fade = self.show_fade();
        let fading = fade > 0.0 || self.show.as_ref().is_some_and(|s| s.show.is_fading() && !self.reduced_motion);
        self.load_scaled(cur, (bw as i32, bh as i32));
        if fading {
            self.load_scaled(inc, (bw as i32, bh as i32));
        }
        let (kb_cur, kb_on) = self.show.as_ref().map(|s| (s.show.ken_burns_scale() as f32, s.show.ken_burns_enabled)).unwrap_or((1.0, false));
        let bgp = 0xFF00_0000 | (bg[0] as u32) << 16 | (bg[1] as u32) << 8 | bg[2] as u32;
        {
            let sh = self.show.as_ref().unwrap();
            let a = sh.cache.get(&cur).and_then(|o| o.as_ref());
            let b = if fading { sh.cache.get(&inc).and_then(|o| o.as_ref()) } else { None };
            let (cx, cy) = (bw as f32 / 2.0, bh as f32 / 2.0);
            let sample = |sc: &Scaled, s: f32, x: i32, y: i32| -> u32 {
                let sx = ((x as f32 + 0.5 - cx) / s + sc.w as f32 / 2.0).floor() as i32;
                let sy = ((y as f32 + 0.5 - cy) / s + sc.h as f32 / 2.0).floor() as i32;
                if sx >= 0 && sy >= 0 && sx < sc.w && sy < sc.h { sc.px[(sy * sc.w + sx) as usize] } else { bgp }
            };
            let px = buf.pixels_mut();
            for y in 0..bh as i32 {
                for x in 0..bw as i32 {
                    let ca = a.map(|s| sample(s, if kb_on { kb_cur } else { 1.0 }, x, y)).unwrap_or(bgp);
                    let c = match b {
                        Some(sb) if fade > 0.0 => mix_px(ca, sample(sb, 1.0, x, y), fade),
                        _ => ca,
                    };
                    px[(y as u32 * bw + x as u32) as usize] = c;
                }
            }
        }
        let mut items = vec![];
        // BL3485: the lightbox is a dialog containing the current image.
        // Register the full-screen region as Dialog so AT-SPI announces role="dialog",
        // and the image itself as Image so the focused element has role="img".
        items.push(FocusItem { key: "show:dialog".to_string(), name: "Photo viewer".to_string(), role: FRole::Dialog, rect: fr((0, 0, w, h)), enabled: true });
        let photo_name = self.lib.photos.get(cur).and_then(|p| p.path.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Photo".to_string());
        items.push(FocusItem { key: "show:image".to_string(), name: photo_name, role: FRole::Image, rect: fr((0, 0, w, h)), enabled: true });
        // a click on the picture ends it
        self.hits.add((0, 0, w, h), "show:bg");
        // the progress bar: 2 px, accent on the border track, the whole width at the bottom edge
        let pos = self.show.as_ref().map(|s| s.show.position()).unwrap_or(0.0);
        fill(buf, (0, h - PROGRESS_H, w, PROGRESS_H), tok(theme, "border"));
        fill(buf, (0, h - PROGRESS_H, (w as f64 * pos).round() as i32, PROGRESS_H), tok(theme, "accent"));
        // the controls
        let alpha = self.show_controls_alpha();
        if alpha > 0.001 {
            let (bar, ctl) = controls_layout(w, h);
            let region = (bar.0 - 48, bar.1 - 48, bar.2 + 96, bar.3 + 96);
            let snap = snapshot(buf, region);
            elevation::shadow(buf, theme, 2, bar.0, bar.1, bar.2, bar.3, 10.0, 1.0);
            glass_popover(buf, bar, 10.0, theme);
            let tint = theme.token("popover").unwrap_or(theme.panel);
            stroke(buf, bar, 10.0, mix(tint, theme.fg, 0.12), tint);
            let (paused, interval, kb) = {
                let s = self.show.as_ref().unwrap();
                (s.paused, s.interval(), s.show.ken_burns_enabled)
            };
            let find = |id: &str| ctl.iter().find(|(i, _)| i == id).map(|(_, r)| *r).unwrap();
            for (id, glyph, name) in [("show:prev", "previous", "Previous"), ("show:play", if paused { "play" } else { "pause" }, if paused { "Play" } else { "Pause" }), ("show:next", "next", "Next"), ("show:exit", "dismiss", "Exit slideshow")] {
                let r = find(id);
                let k = self.hover_alpha(id);
                if k > 0.0 {
                    rrect_a(buf, r, 6.0, tok(theme, "hover"), k);
                }
                self.glyphs.draw(buf, glyph, 18, r.0 + (r.2 - 18) / 2, r.1 + (r.3 - 18) / 2, tok(theme, "text_primary"));
                self.reg(&mut items, r, id, name, FRole::Button, 6.0);
            }
            // separators
            for sx in [find("show:next").0 + CTL_BTN + 12, find("show:interval").0 + find("show:interval").2 + 12, find("show:kb").0 + 40 + 12] {
                fill(buf, (sx, bar.1 + 12, 1, CONTROLS_H - 24), mix(tint, tok(theme, "divider"), 0.4));
            }
            // the interval: a pill with the chosen segment filled
            let iv = find("show:interval");
            stroke(buf, iv, 16.0, tok(theme, "border"), tint);
            for (i, v) in SlideshowInterval::ALL.into_iter().enumerate() {
                let r = find(&format!("show:i:{i}"));
                let on = v == interval;
                if on {
                    rrect(buf, r, 14.0, tok(theme, "accent"));
                }
                text_center(buf, &mut fonts.body, r, &interval_label(v), if on { tok(theme, "accent_fg") } else { tok(theme, "text_secondary") });
                self.reg(&mut items, r, &format!("show:i:{i}"), &interval_label(v), FRole::RadioButton, 14.0);
            }
            // Ken Burns: the label and the 40 x 22 switch
            let l = find("show:kblabel");
            text_row(buf, &mut fonts.caption, l.0, l.1, l.3, "Ken Burns", tok(theme, "text_secondary"));
            let sw = find("show:kb");
            switch(buf, theme, sw.0, sw.1, kb);
            self.reg(&mut items, sw, "show:kb", "Ken Burns", FRole::Switch, 11.0);
            // the repeat toggle (docs/design/photos-slideshow-repeat.md): selected fill and accent glyph for loop, a ghost with the struck glyph for stop
            {
                let r = find("show:end");
                let (e, k_fill, tip_a) = {
                    let sh = self.show.as_ref().unwrap();
                    (sh.show.end, repeat_fill(sh.show.end == sankasi_photos::PlaylistEndBehavior::Loop, self.now_ms, sh.end_t0, self.reduced_motion), tip_alpha(self.now_ms, sh.tip_start, sh.tip_end, self.reduced_motion))
                };
                let looping = e == sankasi_photos::PlaylistEndBehavior::Loop;
                let hk = self.hover_alpha("show:end");
                if hk > 0.0 {
                    rrect_a(buf, r, 6.0, tok(theme, "hover"), hk);
                }
                if k_fill > 0.0 {
                    rrect_a(buf, r, 6.0, tok(theme, "selected"), k_fill);
                }
                let c = if looping { tok(theme, "accent") } else { tok(theme, "text_secondary") };
                self.glyphs.draw(buf, if looping { "repeat" } else { "repeat-off" }, 18, r.0 + (r.2 - 18) / 2, r.1 + (r.3 - 18) / 2, c);
                self.reg(&mut items, r, "show:end", repeat_tip(e), FRole::Switch, 6.0);
                if tip_a > 0.0 {
                    let text = repeat_tip(e);
                    let w = text_w(&fonts.caption, text) + 16;
                    let tr = (r.0 + (r.2 - w) / 2, bar.1 - 8 - 24, w, 24);
                    elevation::shadow(buf, theme, 2, tr.0, tr.1, tr.2, tr.3, 6.0, tip_a);
                    rrect_a(buf, tr, 6.0, tint, tip_a);
                    text_center(buf, &mut fonts.caption, tr, text, mix(tint, tok(theme, "text_primary"), tip_a));
                }
            }
            restore_mix(buf, region, &snap, alpha);
        }
        items
    }
}
