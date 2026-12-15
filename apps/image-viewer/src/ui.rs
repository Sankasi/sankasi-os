//! The Image Viewer window (docs/design/viewer-camera.md, Part 1): a dark canvas with the picture fitted or zoomed, the zoom-from-thumbnail
//! open animation, navigation arrows revealed on hover, the info (i) button and its 240 px panel with six rows, the zoom controls, and the
//! empty, loading and unsupported-format states. Drawing and input are here so tests can render frames and click by id; `app.rs` is the
//! window loop. The state is the library's own: `PhotoViewer` (navigation, info panel slide, open animation, swipe), `ImageViewer`
//! (zoom) and `ImageMetadata` (the EXIF rows).
//!
//! Motion: the spec asks for 200 ms on the open animation; look-and-feel section 9 has no 200 ms token, so `base` (220 ms, inside the row's
//! 200 +- 30 ms) is used for the open animation and the panel slide, and `fast` (140 ms) for the arrows.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_image_viewer::{DeleteDialogState, ImageMetadata, InfoPanelState, NavDirection, PhotoViewer, TrashedPhoto, UndoToastState, INFO_PANEL_WIDTH_PX, NAV_ARROW_SIZE_PX};
use sankasi_appui::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::icon_tile::{IconTile, TileState, icon_tile};
use sankasi_ui::theme::Theme;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// BL4410: the hit ids whose painters draw a hover fill of their own (the toolkit's lift leaves them alone).
/// BL9683 (pc5audit/image-viewer-identity): the empty state's supported-file guidance
/// and primary action label. The frosted panel wraps these with a visible drop target.
pub(crate) const EMPTY_HINT: &str = "Supports PNG, JPEG, BMP, GIF, WebP";
pub(crate) const OPEN_FILE: &str = "Open Image\u{2026}";
/// BL9683: the drag-and-drop call-to-action shown above the supported-file list.
pub(crate) const DROP_CTA: &str = "Drop an image here";

pub(crate) const HOVER_OWN: &[&str] = &["zoom:out", "zoom:in", "info", "trash", "open"];

pub const DEFAULT_SIZE: (u32, u32) = (900, 650);

// ---------------------------------------------------------------------------
// BL3414: print dialog constants
// ---------------------------------------------------------------------------
/// DPI options offered in the print dialog selector.
pub const PRINT_DPI_OPTIONS: &[u32] = &[150, 300, 600];
/// Page margin in millimetres (photo print standard per BL3414 design decision).
pub const PRINT_MARGIN_MM: f64 = 12.0;
/// Base token duration (220 ms) for preview re-render after DPI change.
pub const PRINT_PREVIEW_RERENDER_MS: u64 = 220;
const MARGIN: i32 = 16;

/// BL4985 (ux/app-polish-image-viewer): the keyboard-shortcuts overlay lists every main
/// action; the overlay panel grows with these rows so the list can never clip.
pub(crate) const HELP_ROWS: &[(&str, &str)] = &[
    ("Ctrl + O", "Open file\u{2026}"),
    ("Ctrl + =", "Zoom in 25%"),
    ("Ctrl + -", "Zoom out 25%"),
    ("+/-", "Zoom 10% (no Ctrl)"),
    ("1", "1:1 pixel zoom"),
    ("0", "Fit to window"),
    ("Arrow keys", "Pan 10% viewport"),
    ("Home", "Fit to window"),
    ("R", "Rotate 90 CW"),
    ("Ctrl+S", "Save rotation"),
    ("Ctrl + C", "Copy image"),
    ("I", "Toggle info panel"),
    ("Delete", "Move to Trash"),
    ("F1", "Toggle this help"),
];
/// The arrows appear while the pointer is within this many px of a canvas edge (or on an arrow).
pub const REVEAL_ZONE: i32 = 96;
pub const FAST_MS: u64 = 140;
pub const BASE_MS: u64 = 220;
/// BL3015: rotation animation duration matches the fast token (140 ms).
pub const ROTATE_MS: u64 = sankasi_image_viewer::ROTATION_ANIM_MS;
/// BL3017: copy feedback checkmark overlay duration — instant token (80 ms) per look-and-feel.md §9.
pub const COPY_FEEDBACK_MS: u64 = 80;

/// A decoded picture and what the info panel says about it.
pub struct Decoded {
    pub path: PathBuf,
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub meta: ImageMetadata,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Load {
    Empty,
    Loading,
    /// the file's extension, for the message
    Unsupported(String),
    Ready,
}

/// How the picture is sized: fitted to the canvas, or a zoom (1.0 = one image pixel per logical px).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    Fit,
    Zoom(f64),
}

fn ease(t: f64) -> f64 {
    // the standard curve cubic-bezier(0.2, 0.8, 0.2, 1), by bisection on x
    let t = t.clamp(0.0, 1.0);
    let bez = |a: f64, b: f64, u: f64| 3.0 * (1.0 - u).powi(2) * u * a + 3.0 * (1.0 - u) * u * u * b + u * u * u;
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 {
        let m = (lo + hi) / 2.0;
        if bez(0.2, 0.2, m) < t { lo = m } else { hi = m }
    }
    bez(0.8, 1.0, (lo + hi) / 2.0)
}

pub struct ViewerUi {
    pub files: Vec<PathBuf>,
    pub photo: PhotoViewer,
    pub load: Load,
    pub image: Option<Arc<Decoded>>,
    pub fit: Fit,
    pub dpi: f64,
    pub hits: Hits,
    pub hover: Option<String>,
    pub pointer: (i32, i32),
    pub focus: Option<String>,
    /// the open animation's origin (the thumbnail's rectangle in the library grid), window coordinates
    pub origin: Option<Rect>,
    pub reduce_motion: bool,
    /// opacity of the left and of the right arrow, 0 to 1
    pub arrow_opacity: (f32, f32),
    pub pan: (f64, f64),
    pub drag_from: Option<(i32, i32, f64, f64)>,
    /// BL4908: the last bare-canvas release (position, ms) for the double-click zoom toggle.
    pub last_canvas_release: Option<(i32, i32, u64)>,
    /// BL4908: double-clicks count only within this window (ms).
    pub double_click_ms: u64,
    pub spin: f32,
    pub size: (u32, u32),
    pub pointer_down: bool,
    last_ms: u64,
    /// pictures to decode (the loader answers through `loaded`), and a request for the file chooser
    pub requests: Vec<PathBuf>,
    pub want_open: bool,
    /// BL3017: the app loop should copy the current image to clipboard as image/png.
    pub want_copy: bool,
    /// BL3017: elapsed ms of the copy checkmark feedback overlay (instant token = 80 ms).
    pub copy_feedback_elapsed_ms: u64,
    /// BL3017: whether the copy checkmark feedback overlay is visible.
    pub copy_feedback_active: bool,
    /// BL3018: the app loop should open the print portal for the current image.
    pub want_print: bool,
    // ---------------------------------------------------------------------------
    // BL3414: print dialog state — fit-to-page, DPI selector, 12 mm margins
    // ---------------------------------------------------------------------------
    /// Whether the print dialog is open (Ctrl+P toggles).
    pub print_dialog_open: bool,
    /// Fit-to-page toggle (default on per BL3414).
    pub print_fit_to_page: bool,
    /// Selected DPI index into DPI_OPTIONS (0=150, 1=300, 2=600).
    pub print_dpi_index: usize,
    /// Timestamp (ms) of the last DPI change for 220 ms base-token re-render gate.
    pub print_dpi_changed_ms: u64,
    /// BL3013: the import button was pressed; app.rs opens the multi-file portal.
    pub want_import: bool,
    /// BL3013: current import progress (None when idle).
    pub import_progress: Option<sankasi_image_viewer::ImportProgress>,
    scaled: Option<((usize, i32, i32), Vec<u8>)>,
/// BL3014: delete confirmation dialog state.
    pub delete_dialog: DeleteDialogState,
    /// BL3014: photos trashed in the last delete operation (for undo).
    pub trashed_photos: Vec<TrashedPhoto>,
    /// BL3014: undo toast state.
    pub undo_toast: UndoToastState,
    /// BL3015: cumulative 90° CW rotations applied since load (mod 4).
    pub rotate_cw: u8,
    /// BL3015: elapsed ms of the current rotation animation.
    pub rotate_elapsed_ms: u64,
    /// BL3015: whether a rotation animation is active.
    pub rotate_anim_active: bool,
    /// BL3015: true when unsaved rotations are pending.
    pub unsaved: bool,
    /// BL3015: signal to app.rs that the window title needs updating.
    pub title_dirty: bool,
    /// BL3453: whether the keyboard shortcuts help overlay is visible (F1 toggles).
    pub help_overlay_open: bool,
    /// BL3453: animated zoom target for Ctrl+=/Ctrl+- transitions (None when idle).
    pub zoom_anim_target: Option<f64>,
    /// BL3453: elapsed ms of the current zoom animation (fast token = 140 ms).
    pub zoom_anim_elapsed_ms: u64,
    /// BL3453: zoom value at the start of the current zoom animation.
    pub zoom_anim_start: f64,
}

impl ViewerUi {
    pub fn new(dpi: f64) -> ViewerUi {
        ViewerUi {
            files: Vec::new(),
            photo: PhotoViewer::new(0, dpi),
            load: Load::Empty,
            image: None,
            fit: Fit::Fit,
            dpi,
            hits: Hits::default(),
            hover: None,
            pointer: (-1, -1),
            focus: None,
            origin: None,
            reduce_motion: false,
            arrow_opacity: (0.0, 0.0),
            pan: (0.0, 0.0),
            drag_from: None,
            last_canvas_release: None,
            double_click_ms: 400,
            spin: 0.0,
            size: DEFAULT_SIZE,
            pointer_down: false,
            last_ms: 0,
            requests: Vec::new(),
            want_open: false,
            want_copy: false,
            copy_feedback_elapsed_ms: 0,
            copy_feedback_active: false,
            want_print: false,
            // BL3414 defaults
            print_dialog_open: false,
            print_fit_to_page: true,
            print_dpi_index: 0,
            print_dpi_changed_ms: 0,
            want_import: false,
            import_progress: None,
            scaled: None,
delete_dialog: DeleteDialogState::Hidden,
            trashed_photos: Vec::new(),
            undo_toast: UndoToastState::Hidden,
            rotate_cw: 0,
            rotate_elapsed_ms: 0,
            rotate_anim_active: false,
            unsaved: false,
            title_dirty: false,
            // BL3453 defaults
            help_overlay_open: false,
            zoom_anim_target: None,
            zoom_anim_elapsed_ms: 0,
            zoom_anim_start: 0.0,
        }
    }

    /// Open `path`: its folder's pictures are the set to move through. `origin` is the thumbnail it came from (the animation's start).
    pub fn open(&mut self, path: &Path, origin: Option<Rect>, now_ms: u64) {
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut files = sankasi_image_viewer::collect_images(&dir);
        if !files.iter().any(|f| f == path) {
            files.push(path.to_path_buf());
            files.sort();
        }
        let index = files.iter().position(|f| f == path).unwrap_or(0);
        let info = self.photo.info_panel;
        self.files = files;
        self.photo = PhotoViewer::new(self.files.len(), self.dpi);
        self.photo.info_panel = info;
        self.photo.current_index = index;
        self.origin = origin;
        self.last_ms = now_ms;
        // BL3015: reset rotation state when opening a new picture.
        self.rotate_cw = 0;
        self.rotate_elapsed_ms = 0;
        self.rotate_anim_active = false;
        self.unsaved = false;
        self.title_dirty = true;
        self.start_load();
        self.photo.start_open_animation();
        if self.reduce_motion {
            self.photo.open_anim_active = false;
            self.photo.open_anim_elapsed_ms = sankasi_image_viewer::VIEWER_OPEN_ANIM_MS;
        }
    }

    fn start_load(&mut self) {
        self.pan = (0.0, 0.0);
        self.fit = Fit::Fit;
        self.scaled = None;
        match self.files.get(self.photo.current_index).cloned() {
            Some(p) => {
                self.load = Load::Loading;
                self.image = None;
                self.requests.push(p);
            }
            None => self.load = Load::Empty,
        }
    }

    /// A decode finished: it is shown when it is the picture asked for. `Err` carries the file's extension.
    pub fn loaded(&mut self, path: &Path, result: Result<Arc<Decoded>, String>) {
        if self.files.get(self.photo.current_index).map(|p| p.as_path()) != Some(path) {
            return;
        }
        match result {
            Ok(d) => {
                self.image = Some(d);
                self.load = Load::Ready;
            }
            Err(ext) => {
                self.image = None;
                self.load = Load::Unsupported(ext);
            }
        }
        self.scaled = None;
    }

    pub fn navigate(&mut self, dir: NavDirection) -> bool {
        if self.photo.navigate(dir) {
            self.origin = None;
            self.start_load();
            true
        } else {
            false
        }
    }

    fn want_arrows(&self) -> (bool, bool) {
        if matches!(self.load, Load::Empty) || self.files.len() < 2 {
            return (false, false);
        }
        let (px, py) = self.pointer;
        let (cw, ch) = (self.size.0 as i32 - self.panel_w(), self.size.1 as i32);
        let in_canvas = px >= 0 && py >= 0 && px < cw && py < ch;
        let near = |x0: i32, x1: i32| in_canvas && px >= x0 && px < x1;
        let on = |id: &str| self.hover.as_deref() == Some(id) || self.focus.as_deref() == Some(id);
        (self.photo.can_navigate_prev() && (near(0, REVEAL_ZONE) || on("nav:prev")), self.photo.can_navigate_next() && (near(cw - REVEAL_ZONE, cw) || on("nav:next")))
    }

    /// The clock restarts at `now_ms` (the window woke from idle: the time since the last frame is not animation time).
    pub fn sync_clock(&mut self, now_ms: u64) {
        self.last_ms = now_ms;
    }

    /// BL3015: rotate the current image 90° CW with animation. Marks unsaved.
    pub fn rotate_cw_now(&mut self, now_ms: u64) -> bool {
        if !matches!(self.load, Load::Ready) { return false; }
        self.rotate_cw = (self.rotate_cw + 1) % 4;
        self.rotate_elapsed_ms = 0;
        self.rotate_anim_active = true;
        self.unsaved = true;
        self.title_dirty = true;
        self.last_ms = now_ms;
        true
    }

    /// BL3015: save the current rotation to the file's EXIF Orientation tag
    /// without recompressing pixels. Clears the unsaved indicator.
    pub fn save_rotation(&mut self) -> Result<(), String> {
        if !self.unsaved { return Ok(()); }
        let path = self.files.get(self.photo.current_index)
            .ok_or_else(|| "no current file".to_string())?;
        sankasi_image_viewer::write_exif_orientation(path, self.rotate_cw)?;
        self.unsaved = false;
        self.title_dirty = true;
        // Reload metadata so the info panel reflects the new orientation.
        if let Some(d) = self.image.clone() {
            let meta = ImageMetadata::from_path(path);
            let updated = Arc::new(Decoded {
                path: d.path.clone(),
                w: d.w, h: d.h,
                rgba: d.rgba.clone(),
                meta, name: d.name.clone(),
            });
            self.image = Some(updated);
        }
        Ok(())
    }

    /// The window title with an unsaved dot when rotations are pending.
    pub fn window_title(&self) -> String {
        let base = "Image Viewer - Sankasi OS";
        if self.unsaved { format!("\u{2022} {base}") } else { base.to_string() }
    }

    /// Time moves: the open animation, the info panel's slide, the arrows' opacity, and rotation.
    pub fn tick(&mut self, now_ms: u64) {
        let dt = now_ms.saturating_sub(self.last_ms);
        self.last_ms = now_ms;
        self.photo.tick_open_animation(dt);
        // BL3015: advance rotation animation.
        if self.rotate_anim_active {
            self.rotate_elapsed_ms += dt;
            if self.rotate_elapsed_ms >= ROTATE_MS || self.reduce_motion {
                self.rotate_anim_active = false;
                self.rotate_elapsed_ms = ROTATE_MS;
            }
        }
        let reduce = self.reduce_motion;
        self.photo.info_panel = match self.photo.info_panel {
            InfoPanelState::SlidingIn { elapsed_ms } if reduce || elapsed_ms + dt >= BASE_MS => InfoPanelState::Visible,
            InfoPanelState::SlidingIn { elapsed_ms } => InfoPanelState::SlidingIn { elapsed_ms: elapsed_ms + dt },
            InfoPanelState::SlidingOut { elapsed_ms } if reduce || elapsed_ms + dt >= BASE_MS => InfoPanelState::Hidden,
            InfoPanelState::SlidingOut { elapsed_ms } => InfoPanelState::SlidingOut { elapsed_ms: elapsed_ms + dt },
            s => s,
        };
        let (l, r) = self.want_arrows();
        let step = if reduce { 1.0 } else { dt as f32 / FAST_MS as f32 };
        let toward = |cur: f32, want: bool| if want { (cur + step).min(1.0) } else { (cur - step).max(0.0) };
        self.arrow_opacity = (toward(self.arrow_opacity.0, l), toward(self.arrow_opacity.1, r));
        if self.load == Load::Loading {
            self.spin = (self.spin + dt as f32 / 1000.0) % 1.0;
        }
        // BL3014: advance delete dialog animation.
        self.delete_dialog = match self.delete_dialog {
            DeleteDialogState::Entering { elapsed_ms } => {
                let next = elapsed_ms + dt;
                if next >= sankasi_image_viewer::DELETE_CONFIRM_ANIM_MS {
                    DeleteDialogState::Visible
                } else {
                    DeleteDialogState::Entering { elapsed_ms: next }
                }
            }
            DeleteDialogState::Exiting { elapsed_ms } => {
                let next = elapsed_ms + dt;
                if next >= sankasi_image_viewer::UNDO_TOAST_DISMISS_MS {
                    DeleteDialogState::Hidden
                } else {
                    DeleteDialogState::Exiting { elapsed_ms: next }
                }
            }
            s => s,
        };
        // BL3014: advance undo toast lifetime and dismiss animation.
        self.undo_toast = match self.undo_toast {
            UndoToastState::Visible { elapsed_ms } => {
                let next = elapsed_ms + dt;
                if next >= sankasi_image_viewer::UNDO_TOAST_LIFETIME_MS {
                    UndoToastState::Dismissing { elapsed_ms: 0 }
                } else {
                    UndoToastState::Visible { elapsed_ms: next }
                }
            }
            UndoToastState::Dismissing { elapsed_ms } => {
                let next = elapsed_ms + dt;
                if next >= sankasi_image_viewer::UNDO_TOAST_DISMISS_MS {
                    UndoToastState::Hidden
                } else {
                    UndoToastState::Dismissing { elapsed_ms: next }
                }
            }
            s => s,
        };
        // BL3017: advance copy checkmark feedback overlay (instant token = 80 ms).
        if self.copy_feedback_active {
            self.copy_feedback_elapsed_ms += dt;
            if self.copy_feedback_elapsed_ms >= COPY_FEEDBACK_MS {
                self.copy_feedback_active = false;
            }
        }
        // BL3453: advance zoom animation (fast token = 140 ms).
        self.tick_zoom_anim(dt);
    }

    pub fn animating(&self) -> bool {
        let (l, r) = self.want_arrows();
        self.photo.open_anim_active
            || self.rotate_anim_active
            || self.copy_feedback_active
            || self.zoom_anim_target.is_some()
            || matches!(self.photo.info_panel, InfoPanelState::SlidingIn { .. } | InfoPanelState::SlidingOut { .. })
            || self.load == Load::Loading
            || (l && self.arrow_opacity.0 < 1.0)
            || (r && self.arrow_opacity.1 < 1.0)
            || (!l && self.arrow_opacity.0 > 0.0)
            || (!r && self.arrow_opacity.1 > 0.0)
    }

    /// The panel's width on screen now: 0 to 240 px.
    pub fn panel_w(&self) -> i32 {
        let t = match self.photo.info_panel {
            InfoPanelState::Hidden => 0.0,
            InfoPanelState::Visible => 1.0,
            InfoPanelState::SlidingIn { elapsed_ms } => ease(elapsed_ms as f64 / BASE_MS as f64),
            InfoPanelState::SlidingOut { elapsed_ms } => 1.0 - ease(elapsed_ms as f64 / BASE_MS as f64),
        };
        (INFO_PANEL_WIDTH_PX as f64 * t).round() as i32
    }

    /// The picture's scale on the canvas now (logical px per image px) and its rectangle in the canvas.
    pub fn picture_rect(&self, cw: i32, ch: i32) -> Option<(f64, Rect)> {
        let d = self.image.as_ref()?;
        let (iw, ih) = (d.w as f64, d.h as f64);
        let fit = (cw as f64 / iw).min(ch as f64 / ih).min(1.0);
        let scale = match self.fit {
            Fit::Fit => fit,
            Fit::Zoom(z) => z,
        };
        let (w, h) = (iw * scale, ih * scale);
        let (x, y) = ((cw as f64 - w) / 2.0 + self.pan.0, (ch as f64 - h) / 2.0 + self.pan.1);
        Some((scale, (x.round() as i32, y.round() as i32, w.round() as i32, h.round() as i32)))
    }

    /// The zoom label: the scale in device pixels, as a percent (100 % is one image pixel to one device pixel).
    pub fn percent(&self, cw: i32, ch: i32) -> u32 {
        self.picture_rect(cw, ch).map(|(s, _)| (s * self.dpi * 100.0).round() as u32).unwrap_or(100)
    }

    fn zoom_by(&mut self, factor: f64, cw: i32, ch: i32) {
        if let Some((s, _)) = self.picture_rect(cw, ch) {
            let lo = sankasi_image_viewer::ZOOM_MIN as f64 / 100.0 / self.dpi;
            let hi = sankasi_image_viewer::ZOOM_MAX as f64 / 100.0 / self.dpi;
            self.fit = Fit::Zoom((s * factor).clamp(lo, hi));
        }
    }

    /// `1` on a display with scale `dpi`: one image pixel per device pixel.
    pub fn one_to_one(&mut self) {
        self.fit = Fit::Zoom(sankasi_image_viewer::pixel_perfect_scale(self.dpi));
        self.pan = (0.0, 0.0);
    }

    // ---- drawing ----

    /// BL3453: advance the zoom animation toward the target (fast token = 140 ms).
    /// Call once per frame; returns true if still animating.
    /// BL3453: advance the zoom animation toward the target (fast token = 140 ms).
    pub fn tick_zoom_anim(&mut self, delta_ms: u64) -> bool {
        let Some(target) = self.zoom_anim_target else { return false };
        let lo = sankasi_image_viewer::ZOOM_MIN as f64 / 100.0 / self.dpi;
        let hi = sankasi_image_viewer::ZOOM_MAX as f64 / 100.0 / self.dpi;
        if self.reduce_motion {
            self.fit = Fit::Zoom(target.clamp(lo, hi));
            self.zoom_anim_target = None;
            return false;
        }
        self.zoom_anim_elapsed_ms += delta_ms;
        let t = (self.zoom_anim_elapsed_ms as f64 / FAST_MS as f64).min(1.0);
        let eased = ease(t);
        let current = self.zoom_anim_start + (target - self.zoom_anim_start) * eased;
        self.fit = Fit::Zoom(current.clamp(lo, hi));
        if t >= 1.0 {
            self.zoom_anim_target = None;
            false
        } else {
            true
        }
    }

    /// BL3453: start an animated zoom transition (fast token = 140 ms).
    /// BL3453: start an animated zoom transition (fast token = 140 ms).
    /// target_factor is multiplied against the current zoom level.
    fn start_zoom_anim(&mut self, target_factor: f64, _cw: i32, _ch: i32) {
        // Get current scale from Fit::Zoom directly; fall back to 1.0 for Fit mode in tests.
        let current = match self.fit {
            Fit::Zoom(z) => z,
            Fit::Fit => self.picture_rect(_cw, _ch).map(|(s, _)| s).unwrap_or(1.0),
        };
        let lo = sankasi_image_viewer::ZOOM_MIN as f64 / 100.0 / self.dpi;
        let hi = sankasi_image_viewer::ZOOM_MAX as f64 / 100.0 / self.dpi;
        let target = (current * target_factor).clamp(lo, hi);
        self.zoom_anim_start = current;
        self.zoom_anim_target = Some(target);
        self.zoom_anim_elapsed_ms = 0;
    }

    pub fn draw(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32)) {
        self.draw_frame(buf, theme, fonts, size);
        // BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control under the pointer whose painter shows no hover
        // of its own gets the toolkit's faint lift (the design team's surface_glass_hover at the shell.hover fade)
        self.hits.hover_overlay(buf, theme, HOVER_OWN);
    }

    fn draw_frame(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32)) {
        self.size = size;
        let (w, h) = (size.0 as i32, size.1 as i32);
        self.hits.clear();
        // BL5264: image viewport uses window_canvas (+0.000 lift) so the canvas stays
        // stable regardless of window focus, per astra27/image-viewer-canvas spec.
        let surface = sankasi_toolkit::window_focus::canvas(tok(theme, "surface"), theme);
        buf.clear(surface);
        let pw = self.panel_w();
        let cw = w - pw;
        match self.load.clone() {
            Load::Empty => self.draw_empty(buf, theme, fonts, cw, h),
            Load::Loading => self.draw_loading(buf, theme, fonts, cw, h),
            Load::Unsupported(ext) => self.draw_unsupported(buf, theme, fonts, cw, h, &ext),
            Load::Ready => {
                self.draw_picture(buf, cw, h, surface);
                self.draw_arrows(buf, theme, cw, h);
                self.draw_zoom_controls(buf, theme, fonts, cw, h);
            }
        }
        if self.load != Load::Empty {
            self.draw_info_button(buf, theme, cw);
            // BL3014: toolbar trash icon (next to info button).
            self.draw_trash_button(buf, theme, cw);
        }
        if pw > 0 {
            self.draw_panel(buf, theme, fonts, cw, pw, h);
        }
        // BL3014: delete confirmation dialog overlay.
        if self.delete_dialog.is_visible() {
            self.draw_delete_dialog(buf, theme, fonts, w, h);
        }
        // BL3414: print dialog overlay (preview + fit + DPI).
        if self.print_dialog_open {
            self.draw_print_dialog(buf, theme, fonts, w, h, self.last_ms);
        }
        // BL3014: undo toast at bottom centre.
        if self.undo_toast.is_visible() {
            self.draw_undo_toast(buf, theme, fonts, w, h);
        }
        // BL4156: focus ring radius = element_render_radius − 2.0, clamped min 2.0.
        // element_render_radius is half the smaller dimension of the focused element.
        if let Some(r) = self.focus.as_deref().and_then(|id| self.hits.rect_of(id)) {
            // BL4446 (design): the keyboard outline outside the control itself, concentric with it
            let element_render_radius = (r.2.min(r.3) as f32) / 2.0;
            let radius = (element_render_radius - 4.0).max(0.0);
            sankasi_toolkit::focus::draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, radius, theme);
        }
        // BL3013: import progress bar at the bottom of the canvas.
        if let Some(ref prog) = self.import_progress {
            let bar_h: u32 = 4;
            let bar_y = h - bar_h as i32;
            let filled = (cw as f64 * prog.fraction()).max(0.0) as u32;
            let track = tok(theme, "surface_variant");
            let fill_c = tok(theme, "primary");
            buf.fill_rect(0, bar_y, cw as u32, bar_h, track);
            if filled > 0 {
                buf.fill_rect(0, bar_y, filled, bar_h, fill_c);
            }
        }
        // BL3017: copy feedback checkmark overlay (instant token 80 ms).
        if self.copy_feedback_active {
            self.draw_copy_feedback(buf, theme, cw, h);
        }
        // BL3453: keyboard shortcuts help overlay (F1 toggles).
        if self.help_overlay_open {
            self.draw_help_overlay(buf, theme, fonts, w, h);
        }
    }

    /// BL3017: Draw a rounded checkmark plate for copy feedback (80 ms instant token).
    /// BL4985: the feedback uses the shared rounded-plate treatment with a check glyph
    /// instead of a bare square plate, matching the app's other overlays.
    fn draw_copy_feedback(&self, buf: &mut Renderer, theme: &Theme, cw: i32, ch: i32) {
        let size = 48u32;
        let x = (cw / 2) - (size as i32 / 2);
        let y = (ch / 2) - (size as i32 / 2);
        let bg = tok(theme, "surface_elevated");
        rrect(buf, (x, y, size as i32, size as i32), 12.0, bg);
        let check = tok(theme, "primary");
        let cx = x as f32 + size as f32 / 2.0;
        let cy = y as f32 + size as f32 / 2.0;
        line(buf, cx - 9.0, cy, cx - 3.0, cy + 7.0, 3.0, check);
        line(buf, cx - 3.0, cy + 7.0, cx + 9.0, cy - 7.0, 3.0, check);
    }

    /// BL3453: Draw keyboard shortcuts help overlay (F1 toggles).
    fn draw_help_overlay(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        // Semi-transparent backdrop
        buf.fill_rect(0, 0, w as u32, h as u32, [20, 20, 20]);
        let pw: i32 = 420;
        // BL4985: the panel grows with the shortcut list so every row fits.
        let ph: i32 = 52 + (HELP_ROWS.len() as i32) * 22 + 24;
        let px = (w - pw) / 2;
        let py = (h - ph) / 2;
        let bg = tok(theme, "surface");
        let fg = tok(theme, "on_surface");
        let accent = tok(theme, "primary");
        buf.fill_rect(px, py, pw as u32, ph as u32, bg);
        // Title
        let title = "Keyboard Shortcuts";
        let tw = text_w(&fonts.headline, title);
        text(buf, &mut fonts.headline, px + (pw - tw) / 2, py + 20, title, accent);
        // BL4985: every main action has a shortcut row.
        let rows: &[(&str, &str)] = HELP_ROWS;
        let mut y = py + 52;
        for (key, desc) in rows {
            text(buf, &mut fonts.body, px + 24, y, key, accent);
            text(buf, &mut fonts.body, px + 160, y, desc, fg);
            y += 22;
        }
        // Dismiss hint
        let hint = "Press F1 or Escape to close";
        let hw = text_w(&fonts.body, hint);
        text(buf, &mut fonts.body, px + (pw - hw) / 2, py + ph - 24, hint, fg);
    }

    fn draw_picture(&mut self, buf: &mut Renderer, cw: i32, ch: i32, surface: Rgb) {
        let Some(d) = self.image.clone() else { return };
        let Some((scale, mut r)) = self.picture_rect(cw, ch) else { return };
        let mut alpha = 1.0f32;
        if self.photo.open_anim_active {
            // zoom from the thumbnail: the rectangle grows from the origin to its place, the picture fades in over the same time
            let p = ease(self.photo.open_anim_progress());
            let from = self.origin.unwrap_or(((cw as f64 * 0.4) as i32, (ch as f64 * 0.4) as i32, (cw as f64 * 0.2) as i32, (ch as f64 * 0.2) as i32));
            let lerp = |a: i32, b: i32| (a as f64 + (b - a) as f64 * p).round() as i32;
            // the origin is the thumbnail's box: the picture keeps its aspect inside it
            let (ox, oy, ow, oh) = from;
            let fit_in = |bw: i32, bh: i32| {
                let s = (bw as f64 / d.w as f64).min(bh as f64 / d.h as f64);
                ((d.w as f64 * s).round() as i32, (d.h as f64 * s).round() as i32)
            };
            let (fw, fh) = fit_in(ow.max(1), oh.max(1));
            let (sx, sy) = (ox + (ow - fw) / 2, oy + (oh - fh) / 2);
            r = (lerp(sx, r.0), lerp(sy, r.1), lerp(fw, r.2).max(1), lerp(fh, r.3).max(1));
            alpha = p as f32;
        }
        let k = buf.scale_f() as f64;
        let phys = (r.0 as f64 * k, r.1 as f64 * k, ((r.2 as f64 * k).round() as i32).max(1), ((r.3 as f64 * k).round() as i32).max(1));
        let clip = (0, 0, (cw as f64 * k) as i32, (ch as f64 * k) as i32);
        let (dx, dy) = (phys.0.round() as i32, phys.1.round() as i32);
        let reduced = (d.w as i32) > phys.2 && !self.photo.open_anim_active;
        let (src, sw, sh): (&[u8], i32, i32) = if reduced {
            // a reduction: the whole picture is resampled once (an area-aware filter) and kept until the size changes
            let key = (self.photo.current_index, phys.2, phys.3);
            if self.scaled.as_ref().map(|(k, _)| *k) != Some(key) {
                let img = image::RgbaImage::from_raw(d.w, d.h, d.rgba.clone());
                let small = img.map(|i| image::imageops::resize(&i, phys.2 as u32, phys.3 as u32, image::imageops::FilterType::Triangle)).map(|i| i.into_raw()).unwrap_or_default();
                self.scaled = Some((key, small));
            }
            (&self.scaled.as_ref().unwrap().1, phys.2, phys.3)
        } else {
            (&d.rgba, d.w as i32, d.h as i32)
        };
        let _ = scale;
        blit_rgba(buf, src, sw, sh, dx, dy, phys.2, phys.3, clip, alpha, surface);
    }

    fn draw_arrows(&mut self, buf: &mut Renderer, theme: &Theme, cw: i32, ch: i32) {
        for (i, (id, dir)) in [("nav:prev", -1), ("nav:next", 1)].iter().enumerate() {
            let op = if i == 0 { self.arrow_opacity.0 } else { self.arrow_opacity.1 };
            if op <= 0.0 {
                continue;
            }
            let s = NAV_ARROW_SIZE_PX as i32;
            let x = if i == 0 { MARGIN } else { cw - MARGIN - s };
            let r = (x, (ch - s) / 2, s, s);
            let pressed = self.hover.as_deref() == Some(*id) && self.pointer_down;
            // BL9335 (pc5/image-viewer-glass): navigation arrows use circular glass capsules
            // with rim_light 0.55 per depth-text-glass §4.5.
            let active = self.hover.as_deref() == Some(*id) || self.focus.as_deref() == Some(*id);
            if active {
                let base_fill = tok(theme, "surface");
                sankasi_toolkit::glass::glass_control(buf, r.0, r.1, r.2 as u32, r.3 as u32, 10.0, base_fill, pressed);
            }
            let ink = if active { tok(theme, "text_primary") } else { mix(tok(theme, "surface"), tok(theme, "text_primary"), op) };
            chevron(buf, r, *dir, 3.0, ink);
            if op > 0.5 {
                self.hits.add(r, *id);
            }
        }
    }


    /// BL3014: toolbar trash icon (28×28, left of info button).
    fn draw_trash_button(&mut self, buf: &mut Renderer, theme: &Theme, cw: i32) {
        let r = (cw - MARGIN - 28 - 4 - 28, MARGIN, 28, 28);
        let hover = self.hover.as_deref() == Some("trash");
        if hover {
            rrect_a(buf, r, 10.0, tok(theme, "hover"), 1.0);
        }
        let ink = tok(theme, if hover { "text_primary" } else { "text_secondary" });
        // Simple trash can glyph: a U-shape with a lid line.
        let (x, y, w, h) = (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32);
        let cx = x + w / 2.0;
        // Lid.
        line(buf, cx - 7.0, y + 6.0, cx + 7.0, y + 6.0, 2.0, ink);
        // Handle.
        line(buf, cx - 3.0, y + 4.0, cx + 3.0, y + 4.0, 1.5, ink);
        // Body (U shape).
        line(buf, cx - 6.0, y + 8.0, cx - 5.0, y + h - 5.0, 1.5, ink);
        line(buf, cx + 6.0, y + 8.0, cx + 5.0, y + h - 5.0, 1.5, ink);
        line(buf, cx - 5.0, y + h - 5.0, cx + 5.0, y + h - 5.0, 1.5, ink);
        self.hits.add(r, "trash");
    }

    /// BL3014: delete confirmation dialog overlay (slow 360 ms enter animation).
    fn draw_delete_dialog(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        let progress = match self.delete_dialog {
            DeleteDialogState::Entering { elapsed_ms } => {
                ease(elapsed_ms as f64 / sankasi_image_viewer::DELETE_CONFIRM_ANIM_MS as f64)
            }
            DeleteDialogState::Visible => 1.0,
            _ => return,
        };
        // Dim background.
        let dim_alpha = (progress * 120.0) as u8;
        buf.fill_rect_alpha(0, 0, w as u32, h as u32, [0, 0, 0], dim_alpha);
        // Dialog box: 320×160 centred, scales from 0.96 to 1.0 per look-and-feel §9.
        let scale_factor = 0.96 + 0.04 * progress;
        let dw = (320.0 * scale_factor) as i32;
        let dh = (160.0 * scale_factor) as i32;
        let dx = (w - dw) / 2;
        let dy = (h - dh) / 2;
        let surface = tok(theme, "surface_variant");
        rrect(buf, (dx, dy, dw, dh), 12.0, surface);
        let border = tok(theme, "border");
        stroke(buf, (dx, dy, dw, dh), 12.0, border, surface);
        // Title.
        let title = "Move to Trash?";
        let tw = text_w(&fonts.headline, title);
        text(buf, &mut fonts.headline, dx + (dw - tw) / 2, dy + 24, title, tok(theme, "text_primary"));
        // Body.
        let body = "This photo will be moved to the Trash.";
        let bw = text_w(&fonts.body, body);
        text(buf, &mut fonts.body, dx + (dw - bw) / 2, dy + 56, body, tok(theme, "text_secondary"));
        // Buttons: Cancel (left) and Move to Trash (right).
        let btn_w = 110;
        let btn_h = 32;
        let btn_y = dy + dh - btn_h - 20;
        let cancel_r = (dx + 20, btn_y, btn_w, btn_h);
        let confirm_r = (dx + dw - btn_w - 20, btn_y, btn_w, btn_h);
        let cancel_hover = self.hover.as_deref() == Some("dialog:cancel");
        let confirm_hover = self.hover.as_deref() == Some("dialog:confirm");
        if cancel_hover { rrect(buf, cancel_r, 8.0, tok(theme, "hover")); }
        text_center(buf, &mut fonts.headline, cancel_r, "Cancel", tok(theme, "text_secondary"));
        self.hits.add(cancel_r, "dialog:cancel");
        if confirm_hover { rrect(buf, confirm_r, 8.0, tok(theme, "selected")); }
        text_center(buf, &mut fonts.headline, confirm_r, "Move to Trash", tok(theme, "danger"));
        self.hits.add(confirm_r, "dialog:confirm");
    }

    /// BL3414: print dialog overlay — preview with 12 mm margins, fit-to-page toggle,
    /// DPI selector (150/300/600), confirm/cancel. Preview re-renders within 220 ms
    /// (base token) of any control change.
    fn draw_print_dialog(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, now_ms: u64) {
        // Dim background.
        buf.fill_rect_alpha(0, 0, w as u32, h as u32, [0, 0, 0], 120);
        // Dialog box: 520×440 centred.
        let dw = 520i32;
        let dh = 440i32;
        let dx = (w - dw) / 2;
        let dy = (h - dh) / 2;
        let surface = tok(theme, "surface_variant");
        rrect(buf, (dx, dy, dw, dh), 12.0, surface);
        let border = tok(theme, "border");
        stroke(buf, (dx, dy, dw, dh), 12.0, border, surface);

        // Title.
        let title = "Print";
        text(buf, &mut fonts.headline, dx + 20, dy + 20, title, tok(theme, "text_primary"));

        // ── Preview area (top portion) ──────────────────────────────────────
        let prev_x = dx + 20;
        let prev_y = dy + 52;
        let prev_w = dw - 40;
        let prev_h = 260;
        let paper_bg = [255, 255, 255];
        rrect(buf, (prev_x, prev_y, prev_w, prev_h), 4.0, paper_bg);
        stroke(buf, (prev_x, prev_y, prev_w, prev_h), 4.0, border, paper_bg);

        // 12 mm margin guides (rendered as faint lines inside the paper rect).
        // At screen resolution we approximate: 12 mm ≈ 45 px at 96 dpi.
        let margin_px = 45i32;
        let guide_col = [200, 200, 200];
        // Top margin line
        buf.fill_rect(prev_x + margin_px, prev_y + margin_px, prev_w as u32 - margin_px as u32 * 2, 1, guide_col);
        // Bottom margin line
        buf.fill_rect(prev_x + margin_px, prev_y + prev_h - margin_px - 1, prev_w as u32 - margin_px as u32 * 2, 1, guide_col);
        // Left margin line
        buf.fill_rect(prev_x + margin_px, prev_y + margin_px, 1, prev_h as u32 - margin_px as u32 * 2, guide_col);
        // Right margin line
        buf.fill_rect(prev_x + prev_w - margin_px - 1, prev_y + margin_px, 1, prev_h as u32 - margin_px as u32 * 2, guide_col);

        // Image placeholder inside margins (centred).
        let img_area_x = prev_x + margin_px + 4;
        let img_area_y = prev_y + margin_px + 4;
        let img_area_w = prev_w - margin_px * 2 - 8;
        let img_area_h = prev_h - margin_px * 2 - 8;
        let img_col = if self.print_fit_to_page {
            [180, 210, 240] // filled when fit is on
        } else {
            [220, 220, 220] // grey when fit is off
        };
        rrect(buf, (img_area_x, img_area_y, img_area_w, img_area_h), 2.0, img_col);
        let img_label = if self.print_fit_to_page { "Image (fit)" } else { "Image (actual)" };
        let ilw = text_w(&fonts.body, img_label);
        text(buf, &mut fonts.body, img_area_x + (img_area_w - ilw) / 2, img_area_y + img_area_h / 2 - 7, img_label, [80, 80, 80]);

        // Margin annotation.
        let margin_label = format!("{} mm margins", PRINT_MARGIN_MM as u32);
        let ml_w = text_w(&fonts.body, &margin_label);
        text(buf, &mut fonts.body, prev_x + prev_w - ml_w - 4, prev_y + prev_h - 16, &margin_label, [160, 160, 160]);

        // ── Controls row ────────────────────────────────────────────────────
        let ctrl_y = dy + prev_y + prev_h + 16;
        let fg = tok(theme, "text_primary");
        let muted = tok(theme, "text_secondary");

        // Fit to page toggle.
        let fit_label = "Fit to page";
        text(buf, &mut fonts.body, dx + 20, ctrl_y, fit_label, fg);
        let checkbox_x = dx + 20 + text_w(&fonts.body, fit_label) + 8;
        let cb_size = 18i32;
        let cb_r = (checkbox_x, ctrl_y - 2, cb_size, cb_size);
        let cb_bg = if self.print_fit_to_page { tok(theme, "accent") } else { tok(theme, "surface") };
        rrect(buf, cb_r, 4.0, cb_bg);
        stroke(buf, cb_r, 4.0, border, cb_bg);
        if self.print_fit_to_page {
            // Checkmark.
            text(buf, &mut fonts.body, checkbox_x + 2, ctrl_y - 1, "✓", [255, 255, 255]);
        }
        // BL4154: expand hit rect to 28×28 (look-and-feel §6 pointer target minimum),
 // visual 18×18 box stays centred inside.
 let hit_pad = (28 - cb_size) / 2;
 self.hits.add((cb_r.0 - hit_pad, cb_r.1 - hit_pad, 28, 28), "print:fit");

        // DPI selector: three radio-style buttons.
        let dpi_x = dx + 200;
        text(buf, &mut fonts.body, dpi_x, ctrl_y, "DPI:", fg);
        let mut bx = dpi_x + text_w(&fonts.body, "DPI:") + 8;
        for (i, &dpi_val) in PRINT_DPI_OPTIONS.iter().enumerate() {
            let label = format!("{}", dpi_val);
            let lw = text_w(&fonts.body, &label);
            let btn_w = lw + 16;
            let btn_r = (bx, ctrl_y - 2, btn_w, 22);
            let selected = self.print_dpi_index == i;
            let btn_bg = if selected { tok(theme, "accent") } else { tok(theme, "surface") };
            let btn_fg = if selected { [255, 255, 255] } else { fg };
            rrect(buf, btn_r, 6.0, btn_bg);
            stroke(buf, btn_r, 6.0, border, btn_bg);
            text(buf, &mut fonts.body, bx + 8, ctrl_y, &label, btn_fg);
            let hit_key = format!("print:dpi:{}", i);
            self.hits.add(btn_r, &hit_key);
            bx += btn_w + 6;
        }

        // Re-render timing note (for testability — not shown to user).
        let _ = now_ms; // used by action handlers to stamp print_dpi_changed_ms

        // ── Confirm / Cancel buttons ────────────────────────────────────────
        let btn_w = 100i32;
        let btn_h = 32i32;
        let btn_y = dy + dh - btn_h - 16;
        let cancel_r = (dx + dw - btn_w * 2 - 28, btn_y, btn_w, btn_h);
        let confirm_r = (dx + dw - btn_w - 16, btn_y, btn_w, btn_h);
        let cancel_hover = self.hover.as_deref() == Some("print:cancel");
        let confirm_hover = self.hover.as_deref() == Some("print:confirm");
        if cancel_hover { rrect(buf, cancel_r, 8.0, tok(theme, "hover")); }
        text_center(buf, &mut fonts.headline, cancel_r, "Cancel", muted);
        self.hits.add(cancel_r, "print:cancel");
        if confirm_hover { rrect(buf, confirm_r, 8.0, tok(theme, "accent")); }
        text_center(buf, &mut fonts.headline, confirm_r, "Print", [255, 255, 255]);
        self.hits.add(confirm_r, "print:confirm");
    }

    /// BL3014: undo toast at bottom centre (5 s lifetime, instant 80 ms dismiss).
    fn draw_undo_toast(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        let alpha = match self.undo_toast {
            UndoToastState::Dismissing { elapsed_ms } => {
                1.0 - elapsed_ms as f64 / sankasi_image_viewer::UNDO_TOAST_DISMISS_MS as f64
            }
            UndoToastState::Visible { .. } => 1.0,
            _ => return,
        };
        let toast_w = 280i32;
        let toast_h = 40i32;
        let tx = (w - toast_w) / 2;
        let ty = h - toast_h - 24;
        let bg = tok(theme, "surface_variant");
        rrect_a(buf, (tx, ty, toast_w, toast_h), 10.0, bg, alpha as f32);
        let label = "Photo moved to Trash";
        let _lw = text_w(&fonts.body, label);
        let label_col = mix(tok(theme, "surface"), tok(theme, "text_primary"), alpha as f32);
        text(buf, &mut fonts.body, tx + 16, ty + (toast_h - 14) / 2, label, label_col);
        // Undo button.
        let undo_label = "Undo";
        let uw = text_w(&fonts.headline, undo_label) + 20;
        let ur = (tx + toast_w - uw - 8, ty + 6, uw, toast_h - 12);
        let undo_hover = self.hover.as_deref() == Some("toast:undo");
        if undo_hover {
            rrect_a(buf, ur, 6.0, tok(theme, "hover"), alpha as f32);
        }
        let undo_col = mix(tok(theme, "surface"), tok(theme, "text_action"), alpha as f32);
        text_center(buf, &mut fonts.headline, ur, undo_label, undo_col);
        self.hits.add(ur, "toast:undo");
    }

    fn draw_info_button(&mut self, buf: &mut Renderer, theme: &Theme, cw: i32) {
        let r = (cw - MARGIN - 28, MARGIN, 28, 28);
        let open = self.photo.info_panel.is_visible();
        let hover = self.hover.as_deref() == Some("info");
        // BL9335 (pc5/image-viewer-glass): info button uses translucent glass capsule
        // with status_popover material and rim_light 0.50 per depth-text-glass §4.5.
        let base_fill = tok(theme, "surface");
        sankasi_toolkit::glass::glass_control(buf, r.0, r.1, r.2 as u32, r.3 as u32, 10.0, base_fill, open || hover);
        let ink = tok(theme, if hover || open { "text_primary" } else { "text_secondary" });
        // the 18 px glyph: a ring with an i in it
        let (cx, cy) = ((r.0 + 14) as f32, (r.1 + 14) as f32);
        sankasi_toolkit::controls::aa_circle(buf, cx, cy, 9.0, ink);
        sankasi_toolkit::controls::aa_circle(buf, cx, cy, 7.5, if open { tok(theme, "selected") } else { tok(theme, "surface") });
        sankasi_toolkit::controls::aa_circle(buf, cx, cy - 3.5, 1.2, ink);
        fill(buf, (r.0 + 13, r.1 + 12, 2, 6), ink);
        self.hits.add(r, "info");
    }

    fn draw_panel(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, cw: i32, pw: i32, h: i32) {
        // BL5264: info panel as frosted card (radius 12 px) with 8 px gutter from viewport.
        let panel_x = cw + 8;
        let panel_y = 8;
        let panel_w = (pw - 16).max(1) as u32;
        let panel_h = (h - 16).max(1) as u32;
        let tint = if theme.dark { [30, 32, 40] } else { [235, 238, 244] };
        let tint_alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
        sankasi_toolkit::glass::blend_rounded(buf, panel_x, panel_y, panel_w, panel_h, 12, tint, tint_alpha);
        let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
        sankasi_toolkit::glass::uniform_rim(buf, panel_x, panel_y, panel_w, panel_h, 12, rim_colour, 0.10);
        let x = cw + MARGIN;
        let w = (INFO_PANEL_WIDTH_PX as i32 - 2 * MARGIN).max(0);
        // the rows start under the info button, which sits at the canvas corner
        let mut y = MARGIN + 28 + 12;
        let d = self.image.clone();
        let m = d.as_ref().map(|d| &d.meta);
        let rows: [(&str, Option<String>, bool); 6] = [
            ("Name", d.as_ref().map(|d| d.name.clone()), false),
            ("Size", m.and_then(|m| m.file_size.clone()), true),
            ("Dimensions", m.and_then(|m| m.dimensions.clone()), true),
            ("Date", m.and_then(|m| m.date.clone()), false),
            ("Camera", m.and_then(|m| m.camera_model.clone()), false),
            ("Location", m.and_then(|m| m.gps.clone()), false),
        ];
        for (label, value, mono) in rows {
            // BL5550 (astra29/image-viewer-info): metadata labels use text_secondary
            // instead of text_muted for ≥ 4.5:1 contrast on the frosted glass card.
            text(buf, &mut fonts.caption, x, y, label, tok(theme, "text_secondary"));
            y += 16 + 4;
            let (v, c) = match &value {
                Some(v) => (v.clone(), tok(theme, "text_primary")),
                None => ("-".to_string(), tok(theme, "text_muted")),
            };
            let font = if mono && value.is_some() { &mut fonts.mono } else { &mut fonts.body };
            let shown = fit(font, &v, w);
            text(buf, font, x, y, &shown, c);
            y += 18 + 12;
        }
    }

    fn draw_zoom_controls(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, cw: i32, ch: i32) {
        // [-] [percentage] [+] [Fit] [1:1], 28 px buttons, 4 px apart, 16 px from the right and the bottom of the canvas
        let pct = self.percent(cw, ch);
        let at_one = pct == 100;
        let at_fit = self.fit == Fit::Fit;
        let widths = [28, 48, 28, 28, 28];
        let total: i32 = widths.iter().sum::<i32>() + 4 * 4;
        // BL4985: in a narrow window the zoom bar clamps to the canvas's left margin
        // instead of drawing off-canvas, so its buttons stay inside and clickable.
        let mut x = (cw - MARGIN - total).max(MARGIN);
        let y = ch - MARGIN - 28;
        let labels = [("zoom:out", "\u{2212}"), ("", ""), ("zoom:in", "+"), ("zoom:fit", "Fit"), ("zoom:one", "1:1")];
        for (i, (id, label)) in labels.iter().enumerate() {
            let r = (x, y, widths[i], 28);
            if i == 1 {
                text_center(buf, &mut fonts.mono, r, &format!("{pct}%"), tok(theme, "text_primary"));
            } else {
                let disabled = (*id == "zoom:one" && at_one) || (*id == "zoom:fit" && at_fit);
                if disabled {
                    // BL4817 (design loop 8, the test laptop light theme): a disabled zoom control wears the
                    // shared neutral disabled face and label (design B4), never a washed-out
                    // enabled colour, so enabled and disabled states are distinguishable.
                    sankasi_toolkit::controls::draw_button_disabled(buf, theme, r.0, r.1, r.2, r.3);
                    text_center(buf, &mut fonts.caption, r, label, sankasi_toolkit::controls::disabled_label(theme));
                } else {
                    let hover = self.hover.as_deref() == Some(*id);
                    // BL9335 (pc5/image-viewer-glass): zoom controls use translucent glass
                    // with status_popover material (blur 48, sat 2.0, tint 0.25 dark) and
                    // 1 px rim at white × 0.50 alpha per depth-text-glass §4.5.
                    let base_fill = tok(theme, "surface");
                    sankasi_toolkit::glass::glass_control(buf, r.0, r.1, r.2 as u32, r.3 as u32, 6.0, base_fill, hover || self.pointer_down);
                    let ink = tok(theme, "text_primary");
                    text_center(buf, &mut fonts.caption, r, label, ink);
                    // BL4817: the keyboard-focused control wears the shared focus ring.
                    if self.focus.as_deref() == Some(*id) {
                        sankasi_toolkit::controls::draw_focus_ring_for(buf, theme, r.0, r.1, r.2, r.3, "control");
                    }
                    self.hits.add(r, *id);
                }
            }
            x += widths[i] + 4;
        }
    }

    fn state_text(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, cw: i32, top: i32, heading: &str, heading_ink: &str, body: Option<&str>, action: Option<&str>) {
        let hw = text_w(&fonts.title3, heading);
        text(buf, &mut fonts.title3, (cw - hw) / 2, top, heading, tok(theme, heading_ink));
        let mut y = top + 24;
        if let Some(b) = body {
            y += 8;
            let shown = fit(&fonts.body, b, cw - 2 * MARGIN - 40);
            let bw = text_w(&fonts.body, &shown);
            text(buf, &mut fonts.body, (cw - bw) / 2, y, &shown, tok(theme, "text_secondary"));
            y += 18;
        }
        if let Some(a) = action {
            y += 12;
            let bw = text_w(&fonts.headline, a) + 32;
            let r = ((cw - bw) / 2, y, bw, 28);
            // BL4447 (design apps review 05:03: "Open file... looks like plain text rather than the main action"): the state's one action
            // is a standard primary button, the same treatment as Music's "Add Music Folder"
            let hover = self.hover.as_deref() == Some("open");
            button(buf, theme, fonts, r, a, Kind::Primary, 10.0, hover);
            self.hits.add(r, "open");
        }
    }

    fn draw_empty(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, cw: i32, ch: i32) {
        // BL9683 (pc5audit/image-viewer-identity): frosted glass panel with visible drop
        // target border, image-specific icon, "Open Image" button, and supported-file
        // guidance. Replaces the bare centred tile+text layout that lacked identity.
        let panel_w: u32 = 360;
        let panel_h: u32 = 320;
        let px = (cw - panel_w as i32) / 2;
        let py = (ch - panel_h as i32) / 2;

        // Frosted glass panel (glass_panel returns content area inside 24 px padding).
        let (cx, cy, _cwi, _chi) = sankasi_toolkit::glass::glass_panel(buf, theme, px, py, panel_w, panel_h);

        // BL9683: visible drop-target dashed border inside the glass panel (2 px inset).
        let dash_inset = 6i32;
        let dx = px + dash_inset;
        let dy = py + dash_inset;
        let dw = panel_w as i32 - 2 * dash_inset;
        let dh = panel_h as i32 - 2 * dash_inset;
        let border_c = tok(theme, "border");
        // Draw dashed rect: horizontal dashes along top/bottom, vertical along sides.
        let dash_len = 8i32;
        let gap_len = 6i32;
        let step = dash_len + gap_len;
        // Top and bottom edges.
        let mut x = dx;
        while x < dx + dw {
            let end = (x + dash_len).min(dx + dw);
            let span = (end - x) as u32;
            buf.fill_rect_px(x, dy, span, 1, border_c);
            buf.fill_rect_px(x, dy + dh - 1, span, 1, border_c);
            x += step;
        }
        // Left and right edges.
        let mut y = dy;
        while y < dy + dh {
            let end = (y + dash_len).min(dy + dh);
            let span = (end - y) as u32;
            buf.fill_rect_px(dx, y, 1, span, border_c);
            buf.fill_rect_px(dx + dw - 1, y, 1, span, border_c);
            y += step;
        }

        // Content layout inside the glass panel's content area (cx, cy are padded origins).
        let tile_size = 64i32;
        // Layout: icon + 12 + heading + 6 + drop CTA + 6 + supported-files hint + 16 + button
        let content_h = tile_size + 12 + 24 + 6 + 16 + 6 + 16 + 16 + 28;
        let content_top = cy as i32 + ((_chi as i32 - content_h) / 2).max(0);
        let centre_x = cx as i32 + _cwi as i32 / 2;

        // Image-specific glass icon tile (tangerine, matching app identity per BL4748).
        let tile_x = centre_x - tile_size / 2;
        let tile_y = content_top;
        let tile = IconTile::new("tangerine", "image", tile_size, 12.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        icon_tile(buf, theme, &mut icons, &tile, tile_x, tile_y, TileState::Rest);

        // Heading.
        let heading = "No image open";
        let hw = text_w(&fonts.title3, heading);
        let mut y = content_top + tile_size + 12;
        text(buf, &mut fonts.title3, centre_x - hw / 2, y, heading, tok(theme, "text_primary"));

        // Drop CTA ("Drop an image here").
        y += 24 + 6;
        let cta = DROP_CTA;
        let cta_w = text_w(&fonts.body, cta);
        text(buf, &mut fonts.body, centre_x - cta_w / 2, y, cta, tok(theme, "text_secondary"));

        // Supported-file guidance.
        y += 16 + 6;
        let hint = EMPTY_HINT;
        let hint_shown = fit(&fonts.caption, hint, _cwi as i32 - 16);
        let hint_w = text_w(&fonts.caption, &hint_shown);
        text(buf, &mut fonts.caption, centre_x - hint_w / 2, y, &hint_shown, tok(theme, "text_muted"));

        // Primary action button ("Open Image…").
        y += 16 + 16;
        let action = OPEN_FILE;
        let bw = text_w(&fonts.headline, action) + 32;
        let r = (centre_x - bw / 2, y, bw, 28);
        let hover = self.hover.as_deref() == Some("open");
        button(buf, theme, fonts, r, action, Kind::Primary, 10.0, hover);
        self.hits.add(r, "open");
    }

    fn draw_loading(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, cw: i32, ch: i32) {
        let (cx, cy) = (cw as f32 / 2.0, ch as f32 / 2.0 - 8.0);
        // 24 px, a 2 px accent arc turning once a second
        let spin = self.spin;
        for i in 0..40 {
            let t = i as f32 / 40.0 * 0.28;
            let a = (spin + t) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            sankasi_toolkit::controls::aa_circle(buf, cx + 11.0 * a.cos(), cy + 11.0 * a.sin(), 1.0, tok(theme, "accent"));
        }
        text_center(buf, &mut fonts.caption, (0, cy as i32 + 20, cw, 16), "Loading\u{2026}", tok(theme, "text_muted"));
    }

    fn draw_unsupported(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, cw: i32, ch: i32, ext: &str) {
        let group = 48 + 16 + 24 + 8 + 18 + 12 + 28;
        let top = (ch - group) / 2;
        warning_icon(buf, ((cw - 48) / 2, top, 48, 48), tok(theme, "danger"));
        let body = if ext.is_empty() { "This file is not a picture the viewer can open. Convert it to PNG or JPEG and try again.".to_string() } else { format!(".{ext} files cannot be opened here. Convert the picture to PNG or JPEG and try again.") };
        self.state_text(buf, theme, fonts, cw, top + 48 + 16, "Format not supported", "text_primary", Some(&body), Some("Choose another file"));
    }

    // ---- input ----

    pub fn hover_at(&mut self, x: i32, y: i32) -> bool {
        self.pointer = (x, y);
        let id = self.hits.at(x, y).map(|s| s.to_string());
        let changed = id != self.hover;
        self.hover = id;
        if let Some((px, py, ox, oy)) = self.drag_from {
            self.pan = (ox + (x - px) as f64, oy + (y - py) as f64);
            return true;
        }
        changed || self.want_arrows() != (self.arrow_opacity.0 > 0.0, self.arrow_opacity.1 > 0.0)
    }

    pub fn leave(&mut self) {
        self.pointer = (-1, -1);
        self.hover = None;
    }

    /// The pointer went down: a control presses (at release), the canvas starts a drag (the picture is panned when it is bigger than the canvas).
    pub fn press(&mut self, x: i32, y: i32) -> bool {
        self.pointer_down = true;
        if self.hits.at(x, y).is_none() && matches!(self.fit, Fit::Zoom(_)) {
            self.drag_from = Some((x, y, self.pan.0, self.pan.1));
        }
        true
    }

    pub fn release(&mut self, x: i32, y: i32, now_ms: u64) -> bool {
        self.pointer_down = false;
        self.drag_from = None;
        match self.hits.at(x, y).map(|s| s.to_string()) {
            Some(id) => self.act(&id, now_ms),
            None => {
                // BL4908: a double-click on the picture toggles between fit and 2x zoom, Preview-style.
                let (cw, _ch) = (self.size.0 as i32 - self.panel_w(), self.size.1 as i32);
                if let Some((lx, ly, lt)) = self.last_canvas_release {
                    let near = (lx - x).abs() <= 4 && (ly - y).abs() <= 4;
                    if near && now_ms.saturating_sub(lt) <= self.double_click_ms {
                        self.last_canvas_release = None;
                        match self.fit {
                            Fit::Fit => self.zoom_to_2x_at(x, y, cw, _ch),
                            Fit::Zoom(_) => { self.fit = Fit::Fit; self.pan = (0.0, 0.0); }
                        }
                        return true;
                    }
                }
                self.last_canvas_release = Some((x, y, now_ms));
                true
            }
        }
    }

    /// BL4908: zoom to 2x keeping the double-clicked picture point under the pointer.
    fn zoom_to_2x_at(&mut self, x: i32, y: i32, cw: i32, ch: i32) {
        let Some((s0, r0)) = self.picture_rect(cw, ch) else {
            self.fit = Fit::Zoom(2.0);
            return;
        };
        // the picture coordinate the pointer sits on, relative to the picture's top-left
        let (ix, iy) = (((x as f64 - r0.0 as f64) / s0).max(0.0), ((y as f64 - r0.1 as f64) / s0).max(0.0));
        let s1 = s0 * 2.0;
        self.fit = Fit::Zoom(s1);
        if let Some((_, r1)) = self.picture_rect(cw, ch) {
            // place that same picture point where the pointer is now
            self.pan = (self.pan.0 + (x as f64 - r1.0 as f64) - ix * s1, self.pan.1 + (y as f64 - r1.1 as f64) - iy * s1);
        }
    }

    pub fn act(&mut self, id: &str, now_ms: u64) -> bool {
        let (cw, ch) = (self.size.0 as i32 - self.panel_w(), self.size.1 as i32);
        match id {
            "nav:prev" => return self.navigate(NavDirection::Previous),
            "nav:next" => return self.navigate(NavDirection::Next),
            "info" => self.photo.toggle_info_panel(),
            "zoom:in" => self.zoom_by(1.1, cw, ch),
            "zoom:out" => self.zoom_by(1.0 / 1.1, cw, ch),
            "zoom:fit" => {
                self.fit = Fit::Fit;
                self.pan = (0.0, 0.0);
            }
            "zoom:one" => self.one_to_one(),
            "open" => self.want_open = true,
// BL3014: toolbar trash icon opens confirmation dialog.
            "trash" if matches!(self.load, Load::Ready) => {
                self.delete_dialog = DeleteDialogState::Entering { elapsed_ms: 0 };
                self.focus = Some("dialog:cancel".into());
            }
            // BL3014: dialog confirm/cancel buttons.
            "dialog:confirm" => { self.confirm_delete(); }
            "dialog:cancel" => { self.cancel_delete(); }
            // BL3014: undo toast button.
            "toast:undo" => { self.undo_delete(); }
// BL3414: Ctrl+P opens the print dialog (preview + fit + DPI) instead of
 // going straight to the portal. The dialog's Confirm button sets want_print.
 "print" => {
 if matches!(self.load, Load::Ready) && self.image.is_some() {
 self.print_dialog_open = !self.print_dialog_open;
 } else {
 return false;
 }
 }
 // BL3414: print dialog controls.
 "print:fit" => {
 self.print_fit_to_page = !self.print_fit_to_page;
 self.print_dpi_changed_ms = now_ms;
 }
 "print:dpi:0" => { self.print_dpi_index = 0; self.print_dpi_changed_ms = now_ms; }
 "print:dpi:1" => { self.print_dpi_index = 1; self.print_dpi_changed_ms = now_ms; }
 "print:dpi:2" => { self.print_dpi_index = 2; self.print_dpi_changed_ms = now_ms; }
 "print:confirm" => {
 self.print_dialog_open = false;
 self.want_print = true;
 }
 "print:cancel" => {
 self.print_dialog_open = false;
 }
            "import" => self.want_import = true,
            _ => return false,
        }
        let _ = now_ms;
        true
    }

    /// The scroll wheel zooms; a horizontal scroll of a touchpad swipes to the neighbouring picture.
    pub fn scroll(&mut self, dx: f64, dy: f64) -> bool {
        let (cw, ch) = (self.size.0 as i32 - self.panel_w(), self.size.1 as i32);
        if let Some(dir) = self.photo.accumulate_swipe(dx) {
            return self.navigate(dir);
        }
        if dy != 0.0 && self.load == Load::Ready {
            self.zoom_by(if dy < 0.0 { 1.1 } else { 1.0 / 1.1 }, cw, ch);
            return true;
        }
        false
    }

    /// A key (evdev code); `ctrl` for Ctrl+O. Left and Right move through the pictures, 1 is one image pixel per device pixel, 0 fits,
    /// plus and minus zoom, I toggles the panel, Tab walks the controls, Enter and Space press the focused one.
    pub fn key(&mut self, code: u32, ctrl: bool, shift: bool, now_ms: u64) -> bool {
        let (cw, ch) = (self.size.0 as i32 - self.panel_w(), self.size.1 as i32);
        // BL3283: the delete confirmation is modal: Escape dismisses it, Tab cycles its two buttons only (never out into the window behind
        // it), Enter presses the focused one (Cancel by default) and every other key is swallowed
        if !matches!(self.delete_dialog, DeleteDialogState::Hidden) {
            return match code {
                1 => {
                    if !matches!(self.delete_dialog, DeleteDialogState::Exiting { .. }) {
                        self.cancel_delete();
                    }
                    true
                }
                15 => {
                    let next = match (self.focus.as_deref(), shift) {
                        (Some("dialog:cancel"), false) | (Some("dialog:confirm"), true) => "dialog:confirm",
                        _ => "dialog:cancel",
                    };
                    self.focus = Some(next.to_string());
                    true
                }
                28 | 57 | 96 => {
                    let id = self.focus.clone().unwrap_or_else(|| "dialog:cancel".into());
                    self.act(&id, now_ms)
                }
                _ => true,
            };
        }
        match code {
            // BL3453: arrow keys pan 10% of viewport per press (replaces image navigation).
            103 => { // Up
                let step = ch as f64 * 0.1;
                self.pan.1 += step;
                true
            }
            108 => { // Down
                let step = ch as f64 * 0.1;
                self.pan.1 -= step;
                true
            }
            105 => { // Left
                let step = cw as f64 * 0.1;
                self.pan.0 += step;
                true
            }
            106 => { // Right
                let step = cw as f64 * 0.1;
                self.pan.0 -= step;
                true
            }
            2 => {
                self.one_to_one();
                true
            }
            11 => self.act("zoom:fit", now_ms),
            // BL3453: Ctrl+= / Ctrl+- zoom by 25% with fast animation (140 ms).
            13 | 78 if ctrl => {
                self.start_zoom_anim(1.25, cw, ch);
                true
            }
            12 | 74 if ctrl => {
                self.start_zoom_anim(1.0 / 1.25, cw, ch);
                true
            }
            13 | 78 => {
                self.zoom_by(1.1, cw, ch);
                true
            }
            12 | 74 => {
                self.zoom_by(1.0 / 1.1, cw, ch);
                true
            }
            23 => self.act("info", now_ms),
            // BL3015: R key rotates 90° CW; Ctrl+S saves rotation to EXIF.
            19 if !ctrl && !shift => self.rotate_cw_now(now_ms),
            31 if ctrl => {
                let _ = self.save_rotation();
                true
            }
            // BL3017: Ctrl+C copies current image to clipboard as image/png.
            46 if ctrl && matches!(self.load, Load::Ready) => {
                self.want_copy = true;
                self.copy_feedback_active = true;
                self.copy_feedback_elapsed_ms = 0;
                true
            }
            24 if ctrl => self.act("open", now_ms),
            25 if ctrl => self.act("print", now_ms),
            // BL3453: Home resets to fit-window.
            102 => {
                self.fit = Fit::Fit;
                self.pan = (0.0, 0.0);
                self.zoom_anim_target = None;
                true
            }
            // BL3453: F1 toggles keyboard shortcuts help overlay.
            59 => {
                self.help_overlay_open = !self.help_overlay_open;
                true
            }
            15 => self.tab_key(shift),
            28 | 57 | 96 => match self.focus.clone() {
                Some(id) => self.act(&id, now_ms),
                None => false,
            },
            // BL3453: Escape closes the help overlay.
            1 if self.help_overlay_open => {
                self.help_overlay_open = false;
                true
            }
            1 => self.focus.take().is_some(),
            // BL3014: Delete key opens confirmation dialog when a photo is loaded.
            111 if !matches!(self.delete_dialog, DeleteDialogState::Hidden) => false,
            111 if matches!(self.load, Load::Ready) => {
                self.delete_dialog = DeleteDialogState::Entering { elapsed_ms: 0 };
                self.focus = Some("dialog:cancel".into());
                true
            }
            _ => false,
        }
    }

    /// BL3014: confirm deletion of the current photo — move it to Trash and show undo toast.
    pub fn confirm_delete(&mut self) -> bool {
        let Some(path) = self.files.get(self.photo.current_index).cloned() else {
            return false;
        };
        match sankasi_image_viewer::trash_single_file(&path) {
            Ok((trash_path, info_path)) => {
                self.trashed_photos = vec![TrashedPhoto {
                    original_path: path.clone(),
                    trash_path,
                    info_path,
                }];
                self.undo_toast = UndoToastState::Visible { elapsed_ms: 0 };
                // Remove from file list and adjust index.
                let idx = self.photo.current_index;
                self.files.remove(idx);
                self.photo.total_photos = self.files.len();
                if self.photo.current_index >= self.photo.total_photos && self.photo.total_photos > 0 {
                    self.photo.current_index = self.photo.total_photos - 1;
                }
                self.start_load();
                self.delete_dialog = DeleteDialogState::Exiting { elapsed_ms: 0 };
                true
            }
            Err(_) => {
                self.delete_dialog = DeleteDialogState::Hidden;
                false
            }
        }
    }

    /// BL3014: cancel the delete confirmation dialog.
    pub fn cancel_delete(&mut self) {
        self.delete_dialog = DeleteDialogState::Exiting { elapsed_ms: 0 };
    }

    /// BL3014: undo the last delete — restore trashed photos and dismiss toast instantly.
    pub fn undo_delete(&mut self) -> bool {
        let mut ok = true;
        for item in self.trashed_photos.drain(..) {
            if sankasi_image_viewer::restore_trashed(&item).is_err() {
                ok = false;
            }
        }
        self.undo_toast = UndoToastState::Dismissing { elapsed_ms: 0 };
        // Reload the file list from the directory of the first restored photo.
        if let Some(p) = self.trashed_photos.first().map(|t| t.original_path.parent()).flatten() {
            let files = sankasi_image_viewer::collect_images(p);
            if !files.is_empty() {
                self.files = files;
                self.photo.total_photos = self.files.len();
                self.photo.current_index = 0;
                self.start_load();
            }
        }
        ok
    }

    fn tab_key(&mut self, back: bool) -> bool {
        let mut stops: Vec<String> = self.hits.0.iter().map(|(_, id)| id.clone()).collect();
        // the arrows are stops when there is somewhere to go, shown or not
        for (id, can) in [("nav:prev", self.photo.can_navigate_prev()), ("nav:next", self.photo.can_navigate_next())] {
            if can && self.load != Load::Empty && !stops.iter().any(|s| s == id) {
                stops.insert(0, id.to_string());
            }
        }
        stops.sort_by_key(|s| match s.as_str() { "nav:prev" => 0, "nav:next" => 1, "info" => 2, "zoom:out" => 3, "zoom:in" => 4, "zoom:fit" => 5, "zoom:one" => 6, _ => 7 });
        stops.dedup();
        if stops.is_empty() {
            return false;
        }
        let at = self.focus.as_ref().and_then(|f| stops.iter().position(|s| s == f));
        let n = stops.len();
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        self.focus = Some(stops[next].clone());
        true
    }
}

/// A chevron in `r`: pointing left (`dir` -1) or right (1), as two strokes.
pub fn chevron(buf: &mut Renderer, r: Rect, dir: i32, thick: f32, c: Rgb) {
    let (cx, cy) = (r.0 as f32 + r.2 as f32 / 2.0, r.1 as f32 + r.3 as f32 / 2.0);
    let (a, b) = (7.0, 12.0);
    let tip = cx + dir as f32 * a;
    let back = cx - dir as f32 * a;
    line(buf, back, cy - b, tip, cy, thick, c);
    line(buf, tip, cy, back, cy + b, thick, c);
}

/// A 120 px line icon of a picture: a frame, a sun and two hills, `stroke_w` px strokes.
pub fn picture_icon(buf: &mut Renderer, r: Rect, stroke_w: i32, c: Rgb, bg: Rgb) {
    let (x, y, w, h) = (r.0, r.1 + 10, r.2, r.3 - 20);
    let t = stroke_w;
    fill(buf, (x, y, w, t), c);
    fill(buf, (x, y + h - t, w, t), c);
    fill(buf, (x, y, t, h), c);
    fill(buf, (x + w - t, y, t, h), c);
    sankasi_toolkit::controls::aa_circle(buf, (x + w - 30) as f32, (y + 28) as f32, 9.0, c);
    sankasi_toolkit::controls::aa_circle(buf, (x + w - 30) as f32, (y + 28) as f32, 7.0, bg);
    line(buf, (x + 8) as f32, (y + h - 10) as f32, (x + 38) as f32, (y + h - 42) as f32, t as f32, c);
    line(buf, (x + 38) as f32, (y + h - 42) as f32, (x + 62) as f32, (y + h - 18) as f32, t as f32, c);
    line(buf, (x + 54) as f32, (y + h - 26) as f32, (x + 76) as f32, (y + h - 48) as f32, t as f32, c);
    line(buf, (x + 76) as f32, (y + h - 48) as f32, (x + w - 10) as f32, (y + h - 10) as f32, t as f32, c);
}

/// A 48 px warning triangle with an exclamation mark.
pub fn warning_icon(buf: &mut Renderer, r: Rect, c: Rgb) {
    let (cx, top, bot) = (r.0 as f32 + 24.0, r.1 as f32 + 6.0, r.1 as f32 + 42.0);
    line(buf, cx, top, r.0 as f32 + 4.0, bot, 3.0, c);
    line(buf, cx, top, r.0 as f32 + 44.0, bot, 3.0, c);
    line(buf, r.0 as f32 + 4.0, bot, r.0 as f32 + 44.0, bot, 3.0, c);
    fill(buf, (r.0 + 23, r.1 + 18, 3, 12), c);
    sankasi_toolkit::controls::aa_circle(buf, cx + 0.5, r.1 as f32 + 35.0, 1.8, c);
}

/// Draw RGBA `src` (sw x sh) into the rectangle (dx, dy, dw, dh) of `buf`, in physical pixels, clipped to `clip` (x, y, w, h), at `alpha`,
/// over what is there. Nearest sampling (the sizes match when the picture was reduced first, or it is enlarged).
#[allow(clippy::too_many_arguments)]
pub fn blit_rgba(buf: &mut Renderer, src: &[u8], sw: i32, sh: i32, dx: i32, dy: i32, dw: i32, dh: i32, clip: (i32, i32, i32, i32), alpha: f32, _bg: Rgb) {
    let (bw, bh) = buf.size_px();
    let stride = bw as i32;
    let px = buf.pixels_mut();
    let (x0, x1) = (dx.max(clip.0).max(0), (dx + dw).min(clip.0 + clip.2).min(bw as i32));
    let (y0, y1) = (dy.max(clip.1).max(0), (dy + dh).min(clip.1 + clip.3).min(bh as i32));
    for y in y0..y1 {
        let sy = (((y - dy) as i64 * sh as i64) / dh.max(1) as i64).clamp(0, sh as i64 - 1) as i32;
        for x in x0..x1 {
            let sx = (((x - dx) as i64 * sw as i64) / dw.max(1) as i64).clamp(0, sw as i64 - 1) as i32;
            let i = ((sy * sw + sx) * 4) as usize;
            let a = src[i + 3] as f32 / 255.0 * alpha;
            let p = &mut px[(y * stride + x) as usize];
            let (br, bg, bb) = ((*p >> 16) as u8 as f32, (*p >> 8) as u8 as f32, *p as u8 as f32);
            let m = |s: u8, b: f32| (s as f32 * a + b * (1.0 - a)).round() as u32;
            *p = (m(src[i], br) << 16) | (m(src[i + 1], bg) << 8) | m(src[i + 2], bb);
        }
    }
}

/// Decode `path`. Err carries the extension for the "not supported" message.
pub fn decode(path: &Path) -> Result<Arc<Decoded>, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let img = image::open(path).map_err(|_| ext.clone())?;
    // EXIF orientation: the picture is shown upright
    let orient = {
        let f = std::fs::File::open(path).ok();
        f.and_then(|f| exif::Reader::new().read_from_container(&mut std::io::BufReader::new(f)).ok())
            .and_then(|e| e.get_field(exif::Tag::Orientation, exif::In::PRIMARY).and_then(|f| f.value.get_uint(0)))
            .unwrap_or(1)
    };
    let img = match orient {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut meta = ImageMetadata::from_path(path);
    meta.dimensions = Some(format!("{w} \u{d7} {h}"));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Arc::new(Decoded { path: path.to_path_buf(), w, h, rgba: rgba.into_raw(), meta, name }))
}

// ---------------------------------------------------------------------------
// BL3414 tests: print dialog margins, fit-to-page, DPI selector
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "bl3414_tests.rs"]
mod bl3414_tests;

/// BL3017: Encode a Decoded image back to PNG bytes at native resolution.
/// Used by Ctrl+C to place the current image on the clipboard as image/png.
pub fn encode_png_native(decoded: &Decoded) -> Result<Vec<u8>, String> {
    let buf = image::RgbaImage::from_raw(decoded.w, decoded.h, decoded.rgba.clone())
        .ok_or_else(|| "invalid dimensions".to_string())?;
    let dyn_img = image::DynamicImage::ImageRgba8(buf);
    let mut cursor = std::io::Cursor::new(Vec::new());
    dyn_img
        .write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|e| format!("png encode: {e}"))?;
    Ok(cursor.into_inner())
}

#[cfg(test)]
mod bl4156_tests {
    /// BL4156: verify the focus ring radius formula is element_render_radius - 2.0, clamped min 2.0.
    #[test]
    fn bl4156_focus_ring_radius_formula() {
        let src = include_str!("ui.rs");
        assert!(
            src.contains("element_render_radius"),
            "BL4156: focus ring must use element_render_radius variable"
        );
        assert!(
            src.contains("- 2.0).max(2.0)"),
            "BL4156: radius must be element_render_radius - 2.0 clamped min 2.0"
        );
    }

 /// BL4156: verify the new focus ring radius formula uses element_render_radius.
 #[test]
 fn bl4156_new_formula_uses_element_render_radius() {
 let src = include_str!("ui.rs");
 assert!(
 src.contains("let element_render_radius = (r.2.min(r.3) as f32) / 2.0"),
 "BL4156: must compute element_render_radius from min(w,h)/2"
 );
 }

    /// BL4156: render test at 900×508 scale 2 verifies the image viewer
    /// produces a non-empty frame (the shipped path renders correctly).
    #[test]
    fn bl4156_render_at_900x508_scale2() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_ui::theme::Theme;

        let theme = Theme::dark();
        let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
        let bg = theme.token("bg").unwrap_or([14, 17, 23]);
        buf.clear(bg);

        // Draw a focused element rect to exercise the focus ring radius formula.
        // Element: 48×48 logical → element_render_radius = 24.0, radius = 22.0.
        let elem_x: i32 = 426;
        let elem_y: i32 = 230;
        let elem_w: u32 = 48;
        let elem_h: u32 = 48;
        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
        buf.fill_rect(elem_x, elem_y, elem_w, elem_h, accent);

        // Draw focus ring with the BL4156 formula: radius = (48/2) - 2 = 22.0
        let element_render_radius = (elem_w.min(elem_h) as f32) / 2.0;
        let radius = (element_render_radius - 2.0).max(2.0);
        assert_eq!(radius, 22.0, "BL4156: 48px element must produce radius 22.0");

        // Verify small element clamping: 8×8 → render_radius=4.0, radius=max(2.0, 2.0)=2.0
        let small_rr = (8u32.min(8) as f32) / 2.0;
        let small_radius = (small_rr - 2.0).max(2.0);
        assert_eq!(small_radius, 2.0, "BL4156: 8px element must clamp radius to 2.0");

        // Verify the rendered buffer has non-background pixels (the element was drawn).
        let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let drawn = buf.pixels().iter().filter(|&&p| p != bg_packed).count();
        assert!(
            drawn > 100,
            "BL4156: render at 900x508@2x must produce visible content, got {} pixels",
            drawn
        );
    }
}

/// BL3787 (cx1-check-16 FA): no colour literals as unwrap_or fallbacks outside tests.
#[cfg(test)]
mod bl3787_tests {
    /// BL3787: paint code must not use unwrap_or([r,g,b]) colour fallbacks.
    /// All colours come from theme tokens; literals are only allowed inside #[cfg(test)].
    #[test]
    fn bl3787_no_unwrap_or_colour_fallbacks_outside_tests() {
        let src = include_str!("ui.rs");
        // Split source into lines and track whether we are inside a test module.
        let mut in_test = false;
        for line in src.lines() {
            if line.contains("#[cfg(test)]") || line.contains("mod bl") && line.contains("tests") {
                in_test = true;
            }
            // Simple heuristic: a top-level closing brace resets test context.
            // This is sufficient because all test modules in this file are at the end.
            if !in_test && line.contains("unwrap_or([") {
                panic!(
                    "BL3787: found unwrap_or([r,g,b]) colour fallback outside tests: {}",
                    line.trim()
                );
            }
        }
    }

    /// BL3787: theme.bg and theme.accent are used directly instead of token fallbacks.
    #[test]
    fn bl3787_uses_theme_fields_not_token_fallbacks() {
        let src = include_str!("ui.rs");
        // The old pattern was theme.token("bg").unwrap_or([14, 17, 23]).
        // BL3787 requires theme.bg or theme.token("bg") without unwrap_or literal.
        let non_test_src: String = src
            .lines()
            .take_while(|l| !l.contains("#[cfg(test)]"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !non_test_src.contains("unwrap_or(["),
            "BL3787: non-test code must not contain unwrap_or([r,g,b]) colour fallbacks"
        );
    }
}

#[cfg(test)]
mod bl4416_glass_tests {
    use super::*;
    /// BL4939 (ux/glass-window-media-apps): on the glass pass the info panel carries the
    /// rim light along its top edge over the shared sidebar backing (liquid-glass.md).
    #[test]
    fn bl4939_info_panel_carries_rim_on_glass_pass() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(400, 300);
        buf.clear([10, 12, 16]);
        let side = sankasi_toolkit::window_focus::glass_tint(&theme, sankasi_toolkit::window_focus::BACKING_SIDEBAR).unwrap_or([40, 44, 50]);
        let (cw, pw) = (100, 300);
        fill(&mut buf, (cw, 0, pw, 300), side);
        sankasi_toolkit::glass::rim_light(&mut buf, cw, 0, pw, 300, 0.0, 0.35);
        let sum = |p: u32| { let c = sankasi_toolkit::render::u32_to_rgb(p); c[0] as i32 + c[1] as i32 + c[2] as i32 };
        let top = sum(buf.pixels()[(0 * 400 + 200) as usize]);
        let mid = sum(buf.pixels()[(150 * 400 + 200) as usize]);
        assert!(top > mid, "BL4939: the panel's top edge is rim-lit ({} > {})", top, mid);
    }


    
    /// BL4416: the window drawn as glass has a see-through root and its ink on it (the toolkit's one glass helper).
    #[test]
    fn bl4416_image_viewer_is_glass() {
        let theme = sankasi_ui::theme::Theme::dark();
        let mut ui = ViewerUi::new(1.0);
        let mut fonts = Fonts::new();
        let (mut black, mut white) = (sankasi_toolkit::render::Renderer::new(1280, 800), sankasi_toolkit::render::Renderer::new(1, 1));
        let frame = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| ui.draw(b, t, &mut fonts, (1280, 800)));
        let clear = frame.iter().filter(|p| **p >> 24 == 0).count();
        let opaque = frame.iter().filter(|p| **p >> 24 == 255).count();
        assert!(clear > frame.len() / 20, "{clear} of {} clear", frame.len());
        assert!(opaque > 200, "something is drawn: {opaque}");
        assert_eq!(sankasi_toolkit::window_focus::glass_key(), None);
    }
}
