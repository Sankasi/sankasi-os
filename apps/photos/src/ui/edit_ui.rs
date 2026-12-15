//! The edit mode (docs/design/photos-edit-slideshow.md section 1, BL2880): a full-window overlay with the 48 px toolbar (Crop, Rotate, Flip,
//! Adjustments; Revert, Cancel, Apply), the crop overlay with its handles and thirds, the preset ratios, the rotation slider, and the
//! adjustments panel with the histogram. The pictures are edited non-destructively: Apply writes a new file and keeps the sidecar.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::*;
use crate::edit::*;
use image::RgbaImage;
use sankasi_photos::basic_edits::{Adjust, CropRatio, PhotoEditor};

pub const EDIT_TOOLBAR_H: i32 = 48;
pub const EDIT_TOOL_BTN: i32 = 36;
pub const OPTIONS_H: i32 = 40;
pub const PANEL_W: i32 = 240;
pub const SLIDE_MS: f64 = 220.0;
pub const HIST_W: i32 = 200;
pub const HIST_H: i32 = 64;
pub const TRACK_W: i32 = 200;
pub const ADJ_ROW_H: i32 = 48;
pub const MIN_CROP_PX: f32 = 64.0;
const PREVIEW_MAX: u32 = 1400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    None,
    Crop,
    Rotate,
}

#[derive(Clone, Debug)]
pub enum EditDrag {
    Crop { handle: String, start: (i32, i32), rect0: NRect },
    Slider(String),
}

pub struct EditSession {
    pub path: PathBuf,
    pub full: (u32, u32),
    img: RgbaImage,
    pub ed: PhotoEditor,
    pub tool: Tool,
    /// the crop rectangle in the tool's view (the picture mirrored and turned), 0..1
    pub crop: NRect,
    pub panel_open: bool,
    panel_t0: f64,
    panel_from: f32,
    pub drag: Option<EditDrag>,
    shown: RgbaImage,
    dirty: bool,
    shown_for_crop: bool,
    pub hist: [u32; HIST_BINS],
    pub error: Option<String>,
}

/// the sub-rectangles of the edit window for `(w, h)`: (toolbar, options row, canvas, panel)
pub fn edit_regions(w: i32, h: i32, options: bool, panel_w: i32) -> (Rect, Rect, Rect, Rect) {
    let tb = (0, 0, w, EDIT_TOOLBAR_H);
    let opt = (0, EDIT_TOOLBAR_H, w - panel_w, if options { OPTIONS_H } else { 0 });
    let top = EDIT_TOOLBAR_H + opt.3;
    (tb, opt, (0, top, w - panel_w, h - top), (w - panel_w, EDIT_TOOLBAR_H, panel_w, h - EDIT_TOOLBAR_H))
}

/// The picture fitted into `canvas` with 24 px around it.
pub fn fit_in(iw: u32, ih: u32, canvas: Rect) -> Rect {
    let (aw, ah) = ((canvas.2 - 48).max(1) as f32, (canvas.3 - 48).max(1) as f32);
    let s = (aw / iw.max(1) as f32).min(ah / ih.max(1) as f32);
    let (w, h) = ((iw as f32 * s).round() as i32, (ih as f32 * s).round() as i32);
    (canvas.0 + (canvas.2 - w) / 2, canvas.1 + (canvas.3 - h) / 2, w.max(1), h.max(1))
}

fn to_screen(fit: Rect, n: NRect) -> Rect {
    (fit.0 + (n.0 * fit.2 as f32).round() as i32, fit.1 + (n.1 * fit.3 as f32).round() as i32, (n.2 * fit.2 as f32).round() as i32, (n.3 * fit.3 as f32).round() as i32)
}

/// the eight handles and their rectangles: corners 12 x 12 centred on the corner, edge midpoints 8 x 12 (12 x 8 on the top and bottom)
pub fn crop_handles(r: Rect) -> Vec<(&'static str, Rect)> {
    let (x0, y0, x1, y1, mx, my) = (r.0, r.1, r.0 + r.2, r.1 + r.3, r.0 + r.2 / 2, r.1 + r.3 / 2);
    vec![
        ("tl", (x0 - 6, y0 - 6, 12, 12)),
        ("tr", (x1 - 6, y0 - 6, 12, 12)),
        ("bl", (x0 - 6, y1 - 6, 12, 12)),
        ("br", (x1 - 6, y1 - 6, 12, 12)),
        ("t", (mx - 6, y0 - 4, 12, 8)),
        ("b", (mx - 6, y1 - 4, 12, 8)),
        ("l", (x0 - 4, my - 6, 8, 12)),
        ("r", (x1 - 4, my - 6, 8, 12)),
    ]
}

impl EditSession {
    fn norm_full(&self) -> Option<NRect> {
        self.ed.params.crop.map(|(x, y, w, h)| (x as f32 / self.full.0 as f32, y as f32 / self.full.1 as f32, w as f32 / self.full.0 as f32, h as f32 / self.full.1 as f32))
    }

    /// The crop rectangle in the tool's view, from the parameters (the whole picture when there is no crop).
    fn crop_from_params(&self) -> NRect {
        match self.norm_full() {
            Some(n) => rect_from_original(n, &self.ed.params),
            None => (0.0, 0.0, 1.0, 1.0),
        }
    }

    /// The parameters' crop from `self.crop` (view space -> the original, in full pixels).
    fn params_from_crop(&mut self) {
        let n = rect_to_original(self.crop, &self.ed.params);
        let (fw, fh) = (self.full.0 as f32, self.full.1 as f32);
        let whole = self.crop.2 > 0.9995 && self.crop.3 > 0.9995;
        self.ed.params.crop = if whole { None } else { Some(((n.0 * fw).round() as u32, (n.1 * fh).round() as u32, ((n.2 * fw).round() as u32).max(1), ((n.3 * fh).round() as u32).max(1))) };
    }

    pub fn view_size(&self) -> (u32, u32) {
        (self.shown.width(), self.shown.height())
    }

    fn rebuild_view(&mut self) {
        let sx = self.img.width() as f32 / self.full.0 as f32;
        let sy = self.img.height() as f32 / self.full.1 as f32;
        let p = scaled_params(&self.ed.params, sx, sy);
        self.shown = if self.tool == Tool::Crop { render_for_crop(&self.img, &p) } else { render(&self.img, &p) };
        self.shown_for_crop = self.tool == Tool::Crop;
        self.hist = histogram(&self.shown);
        self.dirty = false;
    }

    fn panel_k(&self, now: f64, reduced: bool) -> f32 {
        let target = if self.panel_open { 1.0 } else { 0.0 };
        if reduced {
            return target;
        }
        let k = bezier((now - self.panel_t0) / SLIDE_MS, STANDARD) as f32;
        self.panel_from + (target - self.panel_from) * k
    }
}

/// the aspect of the crop in pixels of the view for `ratio` (None: free)
fn locked(ratio: CropRatio) -> Option<f32> {
    ratio.aspect().map(|a| a as f32)
}

impl PhotosUi {
    pub fn edit_active(&self) -> bool {
        self.edit.is_some()
    }

    /// Open picture `i` in the edit mode (its sidecar, if there is one, is loaded).
    pub fn start_edit(&mut self, i: usize) -> bool {
        if self.edit.is_some() || self.section == Section::Deleted {
            return false;
        }
        let Some(path) = self.lib.photos.get(i).map(|p| p.path.clone()) else { return false };
        let full = match image::open(&path) {
            Ok(i) => i.to_rgba8(),
            Err(e) => {
                self.notice = Some(format!("Could not open {} for editing ({e})", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
                return false;
            }
        };
        let dims = (full.width(), full.height());
        let long = dims.0.max(dims.1);
        let img = if long > PREVIEW_MAX {
            let s = PREVIEW_MAX as f32 / long as f32;
            image::imageops::resize(&full, ((dims.0 as f32 * s).round() as u32).max(1), ((dims.1 as f32 * s).round() as u32).max(1), image::imageops::FilterType::Triangle)
        } else {
            full
        };
        let mut ed = PhotoEditor::new(dims.0, dims.1);
        if let Ok(json) = std::fs::read_to_string(sidecar_path(&path)) {
            let _ = ed.load_sidecar(&json);
        }
        let mut s = EditSession { path, full: dims, img, ed, tool: Tool::None, crop: (0.0, 0.0, 1.0, 1.0), panel_open: false, panel_t0: self.now_ms, panel_from: 0.0, drag: None, shown: RgbaImage::new(1, 1), dirty: true, shown_for_crop: false, hist: [0; HIST_BINS], error: None };
        s.rebuild_view();
        self.menu = None;
        self.cursor = Some(i);
        self.edit = Some(Box::new(s));
        true
    }

    pub fn cancel_edit(&mut self) {
        self.edit = None;
    }

    /// Apply: the edited picture is written beside the original, the sidecar is kept and the library shows both.
    pub fn apply_edit(&mut self) {
        let Some(s) = &self.edit else { return };
        match apply_to_file(&s.path, &s.ed.params) {
            Ok(out) => {
                self.notice = Some(format!("Saved {}", out.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
                self.edit = None;
                self.rebuild();
            }
            Err(e) => {
                if let Some(s) = &mut self.edit {
                    s.error = Some(e);
                }
            }
        }
    }

    pub fn set_tool(&mut self, t: Tool) {
        let Some(s) = &mut self.edit else { return };
        s.tool = if s.tool == t { Tool::None } else { t };
        if s.tool == Tool::Crop {
            s.crop = s.crop_from_params();
        }
        s.dirty = true;
    }

    pub fn toggle_adjust_panel(&mut self) {
        let (now, reduced) = (self.now_ms, self.reduced_motion);
        if let Some(s) = &mut self.edit {
            s.panel_from = s.panel_k(now, reduced);
            s.panel_open = !s.panel_open;
            s.panel_t0 = now;
        }
    }

    pub fn edit_panel_k(&self) -> f32 {
        self.edit.as_ref().map(|s| s.panel_k(self.now_ms, self.reduced_motion)).unwrap_or(0.0)
    }

    pub(super) fn edit_animating(&self) -> bool {
        self.edit.as_ref().is_some_and(|s| !self.reduced_motion && self.now_ms - s.panel_t0 < SLIDE_MS + 20.0)
    }

    pub fn edit_undo(&mut self) {
        if let Some(s) = &mut self.edit {
            if s.ed.undo() {
                s.crop = s.crop_from_params();
                s.dirty = true;
            }
        }
    }

    pub fn edit_redo(&mut self) {
        if let Some(s) = &mut self.edit {
            if s.ed.redo() {
                s.crop = s.crop_from_params();
                s.dirty = true;
            }
        }
    }

    pub fn edit_revert(&mut self) {
        if let Some(s) = &mut self.edit {
            if s.ed.params.is_edited() || s.ed.params != s.ed.baseline {
                s.ed.revert();
                s.crop = s.crop_from_params();
                s.dirty = true;
            }
        }
    }

    pub fn edit_rotate(&mut self, cw: bool) {
        if let Some(s) = &mut self.edit {
            if cw { s.ed.rotate_90() } else { s.ed.rotate_90_ccw() }
            s.crop = s.crop_from_params();
            s.dirty = true;
        }
    }

    pub fn edit_flip(&mut self, horizontal: bool) {
        if let Some(s) = &mut self.edit {
            if horizontal { s.ed.flip_horizontal() } else { s.ed.flip_vertical() }
            s.crop = s.crop_from_params();
            s.dirty = true;
        }
    }

    /// Choose a preset ratio; the crop is refitted about its centre.
    pub fn edit_set_ratio(&mut self, ratio: CropRatio) {
        let Some(s) = &mut self.edit else { return };
        s.ed.begin_change();
        s.ed.params.crop_ratio = ratio;
        if let Some(a) = locked(ratio) {
            let (vw, vh) = s.view_size();
            let (cx, cy) = (s.crop.0 + s.crop.2 / 2.0, s.crop.1 + s.crop.3 / 2.0);
            // the largest rectangle of that pixel aspect inside the view, no bigger than the current crop's longer side allows
            let (mut w, mut h) = (s.crop.2, s.crop.3);
            let cur_a = (w * vw as f32) / (h * vh as f32);
            if cur_a > a {
                w = a * h * vh as f32 / vw as f32;
            } else {
                h = w * vw as f32 / (a * vh as f32);
            }
            let (x, y) = ((cx - w / 2.0).clamp(0.0, 1.0 - w), (cy - h / 2.0).clamp(0.0, 1.0 - h));
            s.crop = (x, y, w, h);
        }
        s.params_from_crop();
        s.dirty = true;
    }

    fn slider_value(id: &str, x: i32, track_x: i32) -> i32 {
        let t = ((x - track_x) as f32 / TRACK_W as f32).clamp(0.0, 1.0);
        let (lo, hi) = if id == "edit:rot" { (-45.0, 45.0) } else { (-100.0, 100.0) };
        (lo + t * (hi - lo)).round() as i32
    }

    fn set_slider(&mut self, id: &str, x: i32) {
        let track_x = self.slider_track_x(id);
        let v = Self::slider_value(id, x, track_x);
        let Some(s) = &mut self.edit else { return };
        if id == "edit:rot" {
            s.ed.params.free_rotation_deg = v.clamp(-45, 45);
        } else if let Some(k) = id.strip_prefix("edit:adj:").and_then(|n| n.parse::<usize>().ok()) {
            if let Some(a) = Adjust::ALL.get(k) {
                s.ed.params.adjust.set(*a, v);
            }
        }
        s.dirty = true;
    }

    fn slider_track_x(&self, id: &str) -> i32 {
        let (w, _) = self.size;
        if id == "edit:rot" {
            rot_slider_rect(w).0
        } else {
            let k = self.edit_panel_k();
            w - (PANEL_W as f32 * k).round() as i32 + 20
        }
    }

    /// Pointer down in the edit mode: a handle, a slider, or a button.
    pub(super) fn edit_press(&mut self, x: i32, y: i32) -> bool {
        let id = self.hits.at(x, y).map(str::to_string);
        let Some(id) = id else { return false };
        let rect0 = self.edit.as_ref().map(|s| s.crop);
        if let Some(h) = id.strip_prefix("crop:") {
            if let (Some(s), Some(r0)) = (&mut self.edit, rect0) {
                s.ed.begin_change();
                s.drag = Some(EditDrag::Crop { handle: h.to_string(), start: (x, y), rect0: r0 });
            }
            return true;
        }
        if id == "edit:rot" || id.starts_with("edit:adj:") {
            if let Some(s) = &mut self.edit {
                s.ed.begin_change();
                s.drag = Some(EditDrag::Slider(id.clone()));
            }
            self.set_slider(&id, x);
            return true;
        }
        false
    }

    /// The pointer moved with a handle or slider held.
    pub(super) fn edit_drag_to(&mut self, x: i32, y: i32) -> bool {
        let drag = self.edit.as_ref().and_then(|s| s.drag.clone());
        match drag {
            Some(EditDrag::Slider(id)) => {
                self.set_slider(&id, x);
                true
            }
            Some(EditDrag::Crop { handle, start, rect0 }) => {
                let (w, h) = self.size;
                let panel = (PANEL_W as f32 * self.edit_panel_k()).round() as i32;
                let Some(s) = &mut self.edit else { return false };
                let (_, _, canvas, _) = edit_regions(w, h, matches!(s.tool, Tool::Crop | Tool::Rotate), panel);
                let (vw, vh) = s.view_size();
                let fit = fit_in(vw, vh, canvas);
                let (dx, dy) = ((x - start.0) as f32 / fit.2 as f32, (y - start.1) as f32 / fit.3 as f32);
                let minw = MIN_CROP_PX / fit.2 as f32;
                let minh = MIN_CROP_PX / fit.3 as f32;
                let (mut l, mut t, mut r, mut b) = (rect0.0, rect0.1, rect0.0 + rect0.2, rect0.1 + rect0.3);
                if handle == "move" {
                    let (nx, ny) = ((l + dx).clamp(0.0, 1.0 - rect0.2), (t + dy).clamp(0.0, 1.0 - rect0.3));
                    s.crop = (nx, ny, rect0.2, rect0.3);
                } else {
                    if handle.contains('l') {
                        l = (l + dx).clamp(0.0, r - minw);
                    }
                    if handle.contains('r') {
                        r = (r + dx).clamp(l + minw, 1.0);
                    }
                    if handle.starts_with('t') || handle == "tl" || handle == "tr" {
                        t = (t + dy).clamp(0.0, b - minh);
                    }
                    if handle.starts_with('b') {
                        b = (b + dy).clamp(t + minh, 1.0);
                    }
                    if let Some(a) = locked(s.ed.params.crop_ratio) {
                        // keep the ratio: the dragged side leads, the other follows from the opposite corner or edge centre
                        let (mut w, mut hh) = (r - l, b - t);
                        let horizontal_lead = handle.contains('l') || handle.contains('r');
                        if horizontal_lead {
                            hh = w * vw as f32 / (a * vh as f32);
                            if handle == "l" || handle == "r" {
                                let cy = (rect0.1 + rect0.3 / 2.0).clamp(hh / 2.0, 1.0 - hh / 2.0);
                                t = cy - hh / 2.0;
                                b = t + hh;
                            } else if handle.starts_with('t') {
                                t = b - hh;
                            } else {
                                b = t + hh;
                            }
                        } else {
                            w = a * hh * vh as f32 / vw as f32;
                            let cx = (rect0.0 + rect0.2 / 2.0).clamp(w / 2.0, 1.0 - w / 2.0);
                            l = cx - w / 2.0;
                            r = l + w;
                        }
                        // stay inside the picture
                        if t < 0.0 || b > 1.0 || l < 0.0 || r > 1.0 {
                            return true;
                        }
                    }
                    s.crop = (l, t, r - l, b - t);
                }
                s.params_from_crop();
                s.dirty = true;
                true
            }
            None => false,
        }
    }

    pub(super) fn edit_release(&mut self) {
        if let Some(s) = &mut self.edit {
            s.drag = None;
        }
    }

    pub(super) fn edit_key(&mut self, code: u32, mods: &Modifiers) -> bool {
        const KEY_Z: u32 = 44;
        match code {
            focus::KEY_ESC => self.cancel_edit(),
            KEY_Z if mods.ctrl && mods.shift => self.edit_redo(),
            KEY_Z if mods.ctrl => self.edit_undo(),
            _ => {
                return match self.fm.handle_key(code, mods) {
                    FocusAction::Activated(i) => {
                        let k = self.fm.target_key(i).to_string();
                        self.activate(&k);
                        true
                    }
                    FocusAction::Moved(_) => true,
                    _ => false,
                };
            }
        }
        true
    }

    /// The edit mode's buttons by id.
    pub(super) fn edit_activate(&mut self, id: &str) -> bool {
        match id {
            "edit:crop" => self.set_tool(Tool::Crop),
            "edit:rotate" => self.set_tool(Tool::Rotate),
            "edit:flip_h" => self.edit_flip(true),
            "edit:flip_v" => self.edit_flip(false),
            "edit:adjust" => self.toggle_adjust_panel(),
            "edit:revert" => self.edit_revert(),
            "edit:cancel" => self.cancel_edit(),
            "edit:apply" => self.apply_edit(),
            "edit:cw" => self.edit_rotate(true),
            "edit:ccw" => self.edit_rotate(false),
            other => {
                if let Some(i) = other.strip_prefix("edit:ratio:").and_then(|n| n.parse::<usize>().ok()) {
                    if let Some(r) = CropRatio::ALL.get(i) {
                        self.edit_set_ratio(*r);
                    }
                } else {
                    return false;
                }
            }
        }
        true
    }

    pub(super) fn draw_edit(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) -> Vec<FocusItem> {
        let (w, h) = self.size;
        let surface = tok(theme, "surface");
        fill(buf, (0, 0, w, h), theme.bg);
        let now = self.now_ms;
        let reduced = self.reduced_motion;
        let panel_k = self.edit_panel_k();
        let panel_w = (PANEL_W as f32 * panel_k).round() as i32;
        let (tool, edited, flip_h, flip_v) = {
            let s = self.edit.as_mut().unwrap();
            if s.dirty || s.shown_for_crop != (s.tool == Tool::Crop) {
                s.rebuild_view();
            }
            (s.tool, s.ed.params.is_edited(), s.ed.params.flip_h, s.ed.params.flip_v)
        };
        let options = matches!(tool, Tool::Crop | Tool::Rotate);
        let (tb, opt, canvas, panel) = edit_regions(w, h, options, panel_w);
        let mut items = vec![];
        // the picture
        let (vw, vh) = self.edit.as_ref().unwrap().view_size();
        let pic = fit_in(vw, vh, canvas);
        {
            let s = self.edit.as_ref().unwrap();
            blit_rgba(buf, &s.shown, pic, theme.bg);
        }
        if tool == Tool::Crop {
            self.draw_crop_overlay(buf, theme, pic, &mut items);
        }
        // BL5262: edit tools panel as frosted card with tool buttons as glass capsules.
        // Toolbar background is frosted glass instead of opaque surface fill.
        let tb_tint = if theme.dark { [30, 32, 40] } else { [235, 238, 244] };
        let tb_tint_alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
        sankasi_toolkit::glass::blend_rounded(buf, tb.0, tb.1, tb.2 as u32, tb.3 as u32, 12, tb_tint, tb_tint_alpha);
        let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
        sankasi_toolkit::glass::uniform_rim(buf, tb.0, tb.1, tb.2 as u32, tb.3 as u32, 12, rim_colour, 0.10);
        let tools: [(&str, &str, &str, bool); 5] = [
            ("edit:crop", "crop", "Crop", tool == Tool::Crop),
            ("edit:rotate", "arrow_clockwise", "Rotate", tool == Tool::Rotate),
            ("edit:flip_h", "flip_horizontal", "Flip horizontally", flip_h),
            ("edit:flip_v", "flip_vertical", "Flip vertically", flip_v),
            ("edit:adjust", "options", "Adjustments", self.edit.as_ref().unwrap().panel_open),
        ];
        for (i, (id, glyph, name, active)) in tools.into_iter().enumerate() {
            let r = (16 + i as i32 * (EDIT_TOOL_BTN + 4), (EDIT_TOOLBAR_H - EDIT_TOOL_BTN) / 2, EDIT_TOOL_BTN, EDIT_TOOL_BTN);
            let k = self.hover_alpha(id);
            // BL5262: tool buttons as glass capsules — frosted background with rim light
            if active {
                rrect(buf, r, 10.0, tok(theme, "selected"));
                sankasi_toolkit::glass::uniform_rim(buf, r.0, r.1, r.2 as u32, r.3 as u32, 10, rim_colour, 0.15);
            } else {
                let cap_tint = if theme.dark { [40, 42, 52] } else { [225, 228, 236] };
                let cap_alpha: f32 = if theme.dark { 0.35 } else { 0.40 };
                sankasi_toolkit::glass::blend_rounded(buf, r.0, r.1, r.2 as u32, r.3 as u32, 10, cap_tint, cap_alpha + k * 0.15);
                sankasi_toolkit::glass::uniform_rim(buf, r.0, r.1, r.2 as u32, r.3 as u32, 10, rim_colour, 0.08 + k * 0.10);
            }
            let ink = if active { tok(theme, "accent") } else { mix(tok(theme, "text_secondary"), tok(theme, "text_primary"), k) };
            self.glyphs.draw(buf, glyph, 18, r.0 + (r.2 - 18) / 2, r.1 + (r.3 - 18) / 2, ink);
            self.reg(&mut items, r, id, name, FRole::Button, 10.0);
        }
        // the right cluster: Revert, Cancel, Apply
        let aw = (text_w(&fonts.headline, "Apply") + 32).max(80);
        let cw = text_w(&fonts.headline, "Cancel") + 32;
        let rw = text_w(&fonts.headline, "Revert") + 32;
        let apply = (w - 16 - aw, (EDIT_TOOLBAR_H - 32) / 2, aw, 32);
        let cancel = (apply.0 - 8 - cw, apply.1, cw, 32);
        let revert = (cancel.0 - 8 - rw, apply.1, rw, 32);
        let can_revert = edited || self.edit.as_ref().unwrap().ed.params != self.edit.as_ref().unwrap().ed.baseline;
        let hv = |id: &str, s: &Self| s.hover.as_deref() == Some(id);
        if can_revert {
            button(buf, theme, fonts, revert, "Revert", Kind::Ghost, 10.0, hv("edit:revert", self));
            self.reg(&mut items, revert, "edit:revert", "Revert", FRole::Button, 10.0);
        } else {
            // disabled: 40 % opacity, no hover, no clicks
            let c = mix(theme.bg, tok(theme, "text_action"), 0.4);
            text_center(buf, &mut fonts.headline, revert, "Revert", mix(surface, c, 1.0));
        }
        button(buf, theme, fonts, cancel, "Cancel", Kind::Ghost, 10.0, hv("edit:cancel", self));
        button(buf, theme, fonts, apply, "Apply", Kind::Primary, 10.0, hv("edit:apply", self));
        self.reg(&mut items, cancel, "edit:cancel", "Cancel", FRole::Button, 10.0);
        self.reg(&mut items, apply, "edit:apply", "Apply", FRole::Button, 10.0);
        // the options row
        if options {
            fill(buf, opt, theme.bg);
            match tool {
                Tool::Crop => {
                    let cur = self.edit.as_ref().unwrap().ed.params.crop_ratio;
                    let mut x = 16;
                    for (i, r) in CropRatio::ALL.into_iter().enumerate() {
                        let bw = text_w(&fonts.body, r.label()) + 24;
                        let rect = (x, opt.1 + (OPTIONS_H - 32) / 2, bw, 32);
                        let id = format!("edit:ratio:{i}");
                        let on = r == cur;
                        if on {
                            rrect(buf, rect, 10.0, tok(theme, "selected"));
                        } else {
                            let k = self.hover_alpha(&id);
                            if k > 0.0 {
                                rrect_a(buf, rect, 10.0, tok(theme, "hover"), k);
                            }
                        }
                        text_center(buf, &mut fonts.body, rect, r.label(), if on { tok(theme, "text_primary") } else { tok(theme, "text_secondary") });
                        self.reg(&mut items, rect, &id, r.label(), FRole::RadioButton, 10.0);
                        x += bw + 4;
                    }
                }
                Tool::Rotate => {
                    for (i, (id, glyph, name)) in [("edit:ccw", "arrow_counterclockwise", "Rotate left"), ("edit:cw", "arrow_clockwise", "Rotate right")].into_iter().enumerate() {
                        let r = (16 + i as i32 * 36, opt.1 + 4, 32, 32);
                        let k = self.hover_alpha(id);
                        if k > 0.0 {
                            rrect_a(buf, r, 6.0, tok(theme, "hover"), k);
                        }
                        self.glyphs.draw(buf, glyph, 18, r.0 + 7, r.1 + 7, tok(theme, "text_primary"));
                        self.reg(&mut items, r, id, name, FRole::Button, 6.0);
                    }
                    let deg = self.edit.as_ref().unwrap().ed.params.free_rotation_deg;
                    let track = rot_slider_rect(w);
                    draw_slider(buf, theme, track, (deg + 45) as f32 / 90.0);
                    let label = format!("{deg}\u{b0}");
                    text(buf, &mut fonts.caption, track.0 + track.2 + 12, opt.1 + 12, &label, tok(theme, "text_primary"));
                    text(buf, &mut fonts.caption, track.0 - 64, opt.1 + 12, "Straighten", tok(theme, "text_secondary"));
                    self.reg(&mut items, (track.0 - 8, track.1 - 10, track.2 + 16, 24), "edit:rot", "Straighten", FRole::Slider, 8.0);
                }
                Tool::None => {}
            }
        }
        // the adjustments panel
        if panel_w > 0 {
            fill(buf, panel, surface);
            fill_alpha(buf, (panel.0, panel.1, 1, panel.3), tok(theme, "divider"), 0.4);
            let hist = self.edit.as_ref().unwrap().hist;
            let hx = panel.0 + 20;
            let hy = panel.1 + 16;
            draw_histogram(buf, theme, (hx, hy, HIST_W, HIST_H), &hist);
            for (i, a) in Adjust::ALL.into_iter().enumerate() {
                let y = panel.1 + 16 + HIST_H + 16 + i as i32 * ADJ_ROW_H;
                let v = self.edit.as_ref().unwrap().ed.params.adjust.get(a);
                text(buf, &mut fonts.caption, hx, y + 4, a.label(), tok(theme, "text_secondary"));
                let val = adjust_default_label(a, v);
                let vw = text_w(&fonts.caption, &val);
                text(buf, &mut fonts.caption, hx + HIST_W - vw, y + 4, &val, tok(theme, "text_primary"));
                let track = (hx, y + 28, TRACK_W, 16);
                draw_slider(buf, theme, track, (v + 100) as f32 / 200.0);
                self.reg(&mut items, (hx - 8, y + 20, TRACK_W + 16, 28), &format!("edit:adj:{i}"), a.label(), FRole::Slider, 8.0);
            }
        }
        if let Some(e) = self.edit.as_ref().and_then(|s| s.error.clone()) {
            let shown = fit(&fonts.caption, &e, w - 32);
            text(buf, &mut fonts.caption, 16, h - 24, &shown, theme.danger);
        }
        let _ = (now, reduced);
        items
    }

    fn draw_crop_overlay(&mut self, buf: &mut Renderer, theme: &Theme, fit: Rect, items: &mut Vec<FocusItem>) {
        let crop = self.edit.as_ref().unwrap().crop;
        let r = to_screen(fit, crop);
        let surface = tok(theme, "surface");
        // what is cut away is darkened: surface at 60 %
        let a = (0.6f32 * 255.0).round() as u8;
        buf.fill_rect_alpha(fit.0, fit.1, fit.2 as u32, (r.1 - fit.1).max(0) as u32, surface, a);
        buf.fill_rect_alpha(fit.0, r.1 + r.3, fit.2 as u32, (fit.1 + fit.3 - r.1 - r.3).max(0) as u32, surface, a);
        buf.fill_rect_alpha(fit.0, r.1, (r.0 - fit.0).max(0) as u32, r.3 as u32, surface, a);
        buf.fill_rect_alpha(r.0 + r.2, r.1, (fit.0 + fit.2 - r.0 - r.2).max(0) as u32, r.3 as u32, surface, a);
        // rule of thirds: 1 px text_muted at 50 %
        let g = tok(theme, "text_muted");
        for k in 1..3 {
            fill_alpha(buf, (r.0 + r.2 * k / 3, r.1, 1, r.3), g, 0.5);
            fill_alpha(buf, (r.0, r.1 + r.3 * k / 3, r.2, 1), g, 0.5);
        }
        // the 2 px accent border, sharp
        let ac = tok(theme, "accent");
        fill(buf, (r.0 - 1, r.1 - 1, r.2 + 2, 2), ac);
        fill(buf, (r.0 - 1, r.1 + r.3 - 1, r.2 + 2, 2), ac);
        fill(buf, (r.0 - 1, r.1 - 1, 2, r.3 + 2), ac);
        fill(buf, (r.0 + r.2 - 1, r.1 - 1, 2, r.3 + 2), ac);
        // the handles grow to 1.2 on hover over 140 ms
        for (name, hr) in crop_handles(r) {
            let id = format!("crop:{name}");
            let k = self.hover_alpha(&id);
            let s = 1.0 + 0.2 * k;
            let (cx, cy) = (hr.0 as f32 + hr.2 as f32 / 2.0, hr.1 as f32 + hr.3 as f32 / 2.0);
            let (w, h) = ((hr.2 as f32 * s).round() as i32, (hr.3 as f32 * s).round() as i32);
            fill(buf, ((cx - w as f32 / 2.0).round() as i32, (cy - h as f32 / 2.0).round() as i32, w, h), ac);
            self.hits.add((hr.0 - 4, hr.1 - 4, hr.2 + 8, hr.3 + 8), id.clone());
            self.rings.push((id.clone(), hr, 2.0));
            items.push(FocusItem { key: id, name: format!("Crop handle {name}"), role: FRole::Slider, rect: fr(hr), enabled: true });
        }
        // dragging inside moves the crop (registered first so the handles win)
        let mut moved = vec![(r, "crop:move".to_string())];
        for (rect, id) in moved.drain(..) {
            self.hits.0.insert(0, (rect, id));
        }
    }
}

/// the rotation slider's track: 200 px wide, 4 px high, in the options row
pub fn rot_slider_rect(w: i32) -> Rect {
    let _ = w;
    (16 + 2 * 36 + 16 + 72, EDIT_TOOLBAR_H + (OPTIONS_H - 16) / 2, TRACK_W, 16)
}

/// A 200 px slider: a 4 px track (`border`), the part up to the thumb in `accent`, a 16 px pill thumb.
fn draw_slider(buf: &mut Renderer, theme: &Theme, r: Rect, frac: f32) {
    let cy = r.1 + r.3 / 2;
    let track = (r.0, cy - 2, r.2, 4);
    rrect(buf, track, 2.0, tok(theme, "border"));
    let fw = ((r.2 as f32) * frac.clamp(0.0, 1.0)).round() as i32;
    if fw > 0 {
        rrect(buf, (r.0, cy - 2, fw.max(4), 4), 2.0, tok(theme, "accent"));
    }
    let tx = (r.0 + fw - 8).clamp(r.0 - 8, r.0 + r.2 - 8);
    rrect(buf, (tx, cy - 8, 16, 16), 8.0, tok(theme, "accent_fg"));
}

/// 200 x 64: a `border` outline, 64 luminance bars in `text_secondary` at 60 %, a red triangle at an edge that is clipped.
fn draw_histogram(buf: &mut Renderer, theme: &Theme, r: Rect, hist: &[u32; HIST_BINS]) {
    stroke(buf, r, 4.0, tok(theme, "border"), tok(theme, "surface"));
    let max = (*hist.iter().max().unwrap_or(&1)).max(1) as f32;
    let bw = (r.2 - 2) as f32 / HIST_BINS as f32;
    for (i, &n) in hist.iter().enumerate() {
        let hh = ((n as f32 / max) * (r.3 - 4) as f32).round() as i32;
        if hh > 0 {
            let x = r.0 + 1 + (i as f32 * bw).round() as i32;
            fill_alpha(buf, (x, r.1 + r.3 - 2 - hh, (bw.ceil() as i32 - 0).max(1), hh), tok(theme, "text_secondary"), 0.6);
        }
    }
    let (lo, hi) = clipping(hist);
    let d = theme.danger;
    for (on, x) in [(lo, r.0 + 1), (hi, r.0 + r.2 - 7)] {
        if on {
            for row in 0..6 {
                fill(buf, (x + if x == r.0 + 1 { 0 } else { row / 2 }, r.1 + 1 + row, 6 - row - if x == r.0 + 1 { 0 } else { row / 2 }, 1), d);
            }
        }
    }
}

fn fill_alpha(buf: &mut Renderer, r: Rect, c: Rgb, a: f32) {
    buf.fill_rect_alpha(r.0, r.1, r.2.max(0) as u32, r.3.max(0) as u32, c, (a * 255.0).round() as u8);
}

/// Paint `img` into the logical rectangle `r`, over `bg` where it is transparent.
fn blit_rgba(buf: &mut Renderer, img: &RgbaImage, r: Rect, bg: Rgb) {
    let s = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (x0, y0) = ((r.0 as f32 * s).round() as i32, (r.1 as f32 * s).round() as i32);
    let (dw, dh) = (((r.2 as f32) * s).round() as i32, ((r.3 as f32) * s).round() as i32);
    let (iw, ih) = (img.width() as i64, img.height() as i64);
    let px = buf.pixels_mut();
    for dy in 0..dh {
        let y = y0 + dy;
        if y < 0 || y >= bh as i32 {
            continue;
        }
        let sy = ((dy as i64 * ih) / dh.max(1) as i64).min(ih - 1) as u32;
        for dx in 0..dw {
            let x = x0 + dx;
            if x < 0 || x >= bw as i32 {
                continue;
            }
            let sx = ((dx as i64 * iw) / dw.max(1) as i64).min(iw - 1) as u32;
            let p = img.get_pixel(sx, sy);
            let a = p[3] as u32;
            let m = |c: u8, b: u8| ((c as u32 * a + b as u32 * (255 - a)) / 255) as u32;
            px[(y as u32 * bw + x as u32) as usize] = 0xFF00_0000 | m(p[0], bg[0]) << 16 | m(p[1], bg[1]) << 8 | m(p[2], bg[2]);
        }
    }
}
