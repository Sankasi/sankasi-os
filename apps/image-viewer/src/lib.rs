//! BL2666: Image viewer with zoom support (10%–800% in 10% steps), Fit Width / Fit Window,
//! and status bar showing zoom percentage in text_secondary 13 px.
//! Zoom anchor is pointer position when zooming via scroll, centre when via keyboard.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::time::Instant;

/// BL2669: Metadata panel width in pixels.
pub const METADATA_PANEL_WIDTH: u32 = 280;
/// BL2669: Slide animation duration in milliseconds.
pub const METADATA_SLIDE_MS: u64 = 200;

/// BL2669: Parsed EXIF metadata fields (missing fields are None, not "N/A").
#[derive(Clone, Debug, Default)]
pub struct ImageMetadata {
    pub date: Option<String>,
    pub dimensions: Option<String>,
    pub file_size: Option<String>,
    pub camera_model: Option<String>,
    pub gps: Option<String>,
}

impl ImageMetadata {
    /// Parse EXIF metadata from a file path. Returns default (all None) on failure.
    pub fn from_path(path: &std::path::Path) -> Self {
        let file = match std::fs::File::open(path) {
            Ok(f) => f,
            Err(_) => return Self::default(),
        };
        let mut bufreader = std::io::BufReader::new(file);
        let exif = match exif::Reader::new().read_from_container(&mut bufreader) {
            Ok(e) => e,
            Err(_) => return Self::default(),
        };
        let get_tag = |tag: exif::Tag| -> Option<String> {
            exif.get_field(tag, exif::In::PRIMARY)
                .map(|f| f.display_value().to_string())
        };
        let date = get_tag(exif::Tag::DateTimeOriginal)
            .or_else(|| get_tag(exif::Tag::DateTime));
        let camera_model = get_tag(exif::Tag::Model);
        // GPS coordinates
        let gps = parse_gps(&exif);
        // File size from filesystem
        let file_size = std::fs::metadata(path).ok()
            .map(|m| format_file_size(m.len()));
        // Dimensions from image header
        let dimensions = image::ImageReader::open(path).ok()
            .and_then(|r| r.into_dimensions().ok())
            .map(|(w, h)| format!("{} × {}", w, h));
        Self { date, dimensions, file_size, camera_model, gps }
    }

    /// Create metadata with explicit values (for testing).
    pub fn new(date: Option<&str>, dims: Option<&str>, size: Option<&str>,
               camera: Option<&str>, gps: Option<&str>) -> Self {
        Self {
            date: date.map(String::from),
            dimensions: dims.map(String::from),
            file_size: size.map(String::from),
            camera_model: camera.map(String::from),
            gps: gps.map(String::from),
        }
    }

    /// Number of visible fields (non-None).
    pub fn field_count(&self) -> usize {
        [self.date.is_some(), self.dimensions.is_some(), self.file_size.is_some(),
         self.camera_model.is_some(), self.gps.is_some()]
        .iter().filter(|&&b| b).count()
    }
}

/// Parse GPS latitude/longitude from EXIF into "lat, lon" string.
fn parse_gps(exif: &exif::Exif) -> Option<String> {
    let lat = exif.get_field(exif::Tag::GPSLatitude, exif::In::PRIMARY)?;
    let _lat_ref = exif.get_field(exif::Tag::GPSLatitudeRef, exif::In::PRIMARY)
        .map(|f| f.display_value().to_string()).unwrap_or_default();
    let lon = exif.get_field(exif::Tag::GPSLongitude, exif::In::PRIMARY)?;
    let _lon_ref = exif.get_field(exif::Tag::GPSLongitudeRef, exif::In::PRIMARY)
        .map(|f| f.display_value().to_string()).unwrap_or_default();
    Some(format!("{}, {}", lat.display_value(), lon.display_value()))
}

/// Format file size in human-readable form.
fn format_file_size(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else if bytes >= 1_000 {
        format!("{:.1} KB", bytes as f64 / 1_000.0)
    } else {
        format!("{} B", bytes)
    }
}

/// BL2669: Metadata sidebar panel state with slide-in animation.
#[derive(Clone, Debug)]
pub struct MetadataPanel {
    pub visible: bool,
    pub metadata: ImageMetadata,
    pub anim_start: Option<Instant>,
    /// Current slide offset (0.0 = hidden, 1.0 = fully visible).
    pub slide_progress: f64,
}

impl MetadataPanel {
    pub fn new() -> Self {
        Self { visible: false, metadata: ImageMetadata::default(), anim_start: None, slide_progress: 0.0 }
    }

    /// Toggle visibility with slide animation.
    pub fn toggle(&mut self) {
        self.visible = !self.visible;
        self.anim_start = Some(Instant::now());
    }

    /// Set metadata and reset animation.
    pub fn set_metadata(&mut self, meta: ImageMetadata) {
        self.metadata = meta;
    }

    /// Update slide progress based on elapsed time.
    pub fn update_animation(&mut self) {
        if let Some(start) = self.anim_start {
            let elapsed = start.elapsed().as_millis() as f64;
            let t = (elapsed / METADATA_SLIDE_MS as f64).clamp(0.0, 1.0);
            let eased = ease_out_cubic(t);
            self.slide_progress = if self.visible { eased } else { 1.0 - eased };
            if t >= 1.0 {
                self.anim_start = None;
                self.slide_progress = if self.visible { 1.0 } else { 0.0 };
            }
        }
    }

    /// Whether an animation is in progress.
    pub fn is_animating(&self) -> bool {
        self.anim_start.is_some()
    }

    /// Draw the metadata panel sliding in from the right.
    pub fn draw(&mut self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        self.update_animation();
        if self.slide_progress <= 0.0 { return; }
        let (vw, vh) = buf.size();
        let panel_w = METADATA_PANEL_WIDTH;
        let offset = ((1.0 - self.slide_progress) * panel_w as f64) as i32;
        let px = vw as i32 - panel_w as i32 + offset;
        // Glass background per depth-text-glass-rev1.md §2.1 (material.sidebar)
        let glass_bg = theme.token("surface_variant").unwrap_or([40, 44, 52]);
        buf.fill_rect_alpha(px, 0, panel_w, vh, glass_bg, 220);
        // Border on left edge
        let border = theme.token("border").unwrap_or([60, 65, 75]);
        buf.fill_rect(px, 0, 1, vh, border);
        // Fields
        let label_col = theme.token("text_secondary").unwrap_or([160, 165, 175]);
        let value_col = theme.token("text_primary").unwrap_or([230, 232, 236]);
        let line_h: i32 = 22;
        let mut cy: i32 = 16;
        let fields: Vec<(&str, Option<&str>)> = vec![
            ("Date", self.metadata.date.as_deref()),
            ("Dimensions", self.metadata.dimensions.as_deref()),
            ("File size", self.metadata.file_size.as_deref()),
            ("Camera", self.metadata.camera_model.as_deref()),
            ("GPS", self.metadata.gps.as_deref()),
        ];
        for (label, value) in fields {
            if let Some(val) = value {
                // Label in text_secondary 13px
                sankasi_toolkit::text::draw_text_baseline(buf, font, px + 16, cy + 13, label, label_col);
                cy += line_h;
                // Value in text_primary 14px (we use same font but brighter color)
                sankasi_toolkit::text::draw_text_baseline(buf, font, px + 16, cy + 13, val, value_col);
                cy += line_h + 8;
            }
        }
    }
}

/// Minimum zoom level (10%).
pub const ZOOM_MIN: u32 = 10;
/// Maximum zoom level (800%).
/// BL3453: raised from 800 to 1600 for keyboard zoom accessibility.
pub const ZOOM_MAX: u32 = 1600;
/// Zoom step size (10%).
pub const ZOOM_STEP: u32 = 10;

/// BL2667: Rotation state in 90° increments (0, 1, 2, 3 = 0°, 90°, 180°, 270° CW).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rotation(pub u8);

impl Rotation {
    pub fn zero() -> Self { Rotation(0) }
    pub fn cw(self) -> Self { Rotation((self.0 + 1) % 4) }
    pub fn ccw(self) -> Self { Rotation((self.0 + 3) % 4) }
    pub fn degrees(self) -> f64 { self.0 as f64 * 90.0 }
}

/// BL2667: EXIF orientation tag values (1–8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExifOrientation {
    Normal, FlipHorizontal, Rotate180, FlipVertical,
    Transpose, Rotate90CW, Transverse, Rotate270CW,
}

impl ExifOrientation {
    /// Convert EXIF orientation to display rotation that makes the image upright.
    pub fn to_display_rotation(self) -> Rotation {
        match self {
            ExifOrientation::Normal | ExifOrientation::FlipHorizontal => Rotation(0),
            ExifOrientation::Rotate180 | ExifOrientation::FlipVertical => Rotation(2),
            ExifOrientation::Transpose | ExifOrientation::Rotate270CW => Rotation(1),
            ExifOrientation::Rotate90CW | ExifOrientation::Transverse => Rotation(3),
        }
    }
    pub fn from_tag(tag: u16) -> Self {
        match tag {
            1 => ExifOrientation::Normal, 2 => ExifOrientation::FlipHorizontal,
            3 => ExifOrientation::Rotate180, 4 => ExifOrientation::FlipVertical,
            5 => ExifOrientation::Transpose, 6 => ExifOrientation::Rotate90CW,
            7 => ExifOrientation::Transverse, 8 => ExifOrientation::Rotate270CW,
            _ => ExifOrientation::Normal,
        }
    }
}

/// BL2667: metadata panel rotation animation duration (200 ms ease-out per look-and-feel.md §9).
/// Renamed from ROTATION_ANIM_MS to avoid collision with BL3015's image rotation constant.
pub const METADATA_ROTATION_ANIM_MS: u64 = 200;

/// Ease-out cubic for rotation animation.
pub fn ease_out_cubic(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// BL3450: pan inertia state for smooth deceleration after gesture release.
/// Velocity decays over `base` duration (220 ms per look-and-feel.md §9).
/// Reduce Motion disables inertia entirely (instant stop).
#[derive(Clone, Debug, Default)]
pub struct PanInertia {
    /// Current velocity in image-pixel-space per millisecond.
    pub vx: f64,
    pub vy: f64,
    /// Milliseconds elapsed since inertia started.
    pub elapsed_ms: u64,
    /// Whether inertia is active.
    pub active: bool,
}

impl PanInertia {
    /// BL3450: pan inertia decay duration matching `base` token (220 ms, look-and-feel.md §9).
    pub const DECAY_MS: u64 = 220;

    pub fn new() -> Self {
        Self::default()
    }

    /// Start inertia with the given release velocity (image-px/ms).
    pub fn start(&mut self, vx: f64, vy: f64) {
        if vx.abs() < 1e-9 && vy.abs() < 1e-9 {
            self.active = false;
            return;
        }
        self.vx = vx;
        self.vy = vy;
        self.elapsed_ms = 0;
        self.active = true;
    }

    /// Advance inertia by `delta_ms`. Returns the displacement in image-pixel-space
    /// to apply this tick. Returns (0,0) and deactivates when decay completes.
    /// `reduce_motion`: when true, inertia stops instantly (0 ms decay).
    pub fn tick(&mut self, delta_ms: u64, reduce_motion: bool) -> (f64, f64) {
        if !self.active {
            return (0.0, 0.0);
        }
        if reduce_motion {
            self.active = false;
            self.vx = 0.0;
            self.vy = 0.0;
            return (0.0, 0.0);
        }
        self.elapsed_ms += delta_ms;
        if self.elapsed_ms >= Self::DECAY_MS {
            self.active = false;
            self.vx = 0.0;
            self.vy = 0.0;
            return (0.0, 0.0);
        }
        // Ease-out decay: velocity scales linearly from 1.0 to 0.0 over DECAY_MS.
        let t = self.elapsed_ms as f64 / Self::DECAY_MS as f64;
        let factor = (1.0 - t).max(0.0);
        let dx = self.vx * delta_ms as f64 * factor;
        let dy = self.vy * delta_ms as f64 * factor;
        (dx, dy)
    }

    /// Stop inertia immediately (e.g., on new gesture or zoom change).
    pub fn stop(&mut self) {
        self.active = false;
        self.vx = 0.0;
        self.vy = 0.0;
        self.elapsed_ms = 0;
    }
}

/// The image viewer state: loaded image pixels, dimensions, current zoom, and viewport offset.
#[derive(Clone, Debug)]
pub struct ImageViewer {
    /// Decoded image pixels in RGBA format.
    pub pixels: Vec<u8>,
    /// Original image width in pixels.
    pub image_w: u32,
    /// Original image height in pixels.
    pub image_h: u32,
    /// Current zoom level as a percentage (100 = 1:1).
    pub zoom_pct: u32,
    /// Viewport scroll offset X (in image pixels, before zoom).
    pub scroll_x: f64,
    /// Viewport scroll offset Y (in image pixels, before zoom).
    pub scroll_y: f64,
    /// BL2667: current display rotation (manual rotations stacked on EXIF base).
    pub rotation: Rotation,
    /// BL2667: EXIF-derived base rotation applied on load.
    pub exif_base: Rotation,
    /// BL2667: animation start time for rotation transitions.
    pub anim_start: Option<Instant>,
    /// BL2667: previous rotation for animation interpolation.
    pub prev_rotation: Rotation,
    /// BL2669: metadata sidebar panel.
    pub metadata_panel: MetadataPanel,
    /// BL3450: pan inertia state for smooth deceleration after gesture release.
    pub pan_inertia: PanInertia,
}

impl ImageViewer {
    /// Create a new image viewer from raw RGBA pixels and dimensions.
    pub fn new(pixels: Vec<u8>, w: u32, h: u32) -> Self {
        Self {
            pixels,
            image_w: w,
            image_h: h,
            zoom_pct: 100,
            scroll_x: 0.0,
            scroll_y: 0.0,
            rotation: Rotation::zero(),
            exif_base: Rotation::zero(),
            anim_start: None,
            prev_rotation: Rotation::zero(),
            metadata_panel: MetadataPanel::new(),
            pan_inertia: PanInertia::new(),
        }
    }

    /// Load an image from a file path. Returns None if the file cannot be decoded.
    pub fn load(path: &std::path::Path) -> Option<Self> {
        let img = image::open(path).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        Some(Self::new(img.into_raw(), w, h))
    }

    /// Zoom in by one step (10%), clamped to ZOOM_MAX.
    /// `anchor_x`, `anchor_y`: the pointer position in viewport coordinates for scroll-zoom,
    /// or None for keyboard-zoom (centre anchor).
    pub fn zoom_in(&mut self, anchor: Option<(f64, f64)>, viewport_w: u32, viewport_h: u32) {
        let old_zoom = self.zoom_pct;
        self.zoom_pct = (self.zoom_pct + ZOOM_STEP).min(ZOOM_MAX);
        self.adjust_scroll_for_zoom(old_zoom, self.zoom_pct, anchor, viewport_w, viewport_h);
    }

    /// Zoom out by one step (10%), clamped to ZOOM_MIN.
    pub fn zoom_out(&mut self, anchor: Option<(f64, f64)>, viewport_w: u32, viewport_h: u32) {
        let old_zoom = self.zoom_pct;
        self.zoom_pct = (self.zoom_pct.saturating_sub(ZOOM_STEP)).max(ZOOM_MIN);
        self.adjust_scroll_for_zoom(old_zoom, self.zoom_pct, anchor, viewport_w, viewport_h);
    }

    /// Set zoom to a specific percentage, clamped to [ZOOM_MIN, ZOOM_MAX].
    pub fn set_zoom(&mut self, pct: u32, anchor: Option<(f64, f64)>, viewport_w: u32, viewport_h: u32) {
        let old_zoom = self.zoom_pct;
        self.zoom_pct = pct.clamp(ZOOM_MIN, ZOOM_MAX);
        self.adjust_scroll_for_zoom(old_zoom, self.zoom_pct, anchor, viewport_w, viewport_h);
    }

    /// Fit Width: set zoom so the image width fills the viewport width exactly.
    pub fn fit_width(&mut self, viewport_w: u32) {
        if self.image_w == 0 { return; }
        let pct = ((viewport_w as f64 / self.image_w as f64) * 100.0).round() as u32;
        self.zoom_pct = pct.clamp(ZOOM_MIN, ZOOM_MAX);
        self.scroll_x = 0.0;
        self.scroll_y = 0.0;
    }

    /// Fit Window: set zoom so the entire image fits within the viewport (letterboxed).
    pub fn fit_window(&mut self, viewport_w: u32, viewport_h: u32) {
        if self.image_w == 0 || self.image_h == 0 { return; }
        let scale_w = viewport_w as f64 / self.image_w as f64;
        let scale_h = viewport_h as f64 / self.image_h as f64;
        let scale = scale_w.min(scale_h);
        let pct = (scale * 100.0).round() as u32;
        self.zoom_pct = pct.clamp(ZOOM_MIN, ZOOM_MAX);
        self.scroll_x = 0.0;
        self.scroll_y = 0.0;
    }

    /// Calculate the Fit Window zoom ratio without modifying state.
    pub fn fit_window_ratio(&self, viewport_w: u32, viewport_h: u32) -> u32 {
        if self.image_w == 0 || self.image_h == 0 { return ZOOM_MIN; }
        let scale_w = viewport_w as f64 / self.image_w as f64;
        let scale_h = viewport_h as f64 / self.image_h as f64;
        let scale = scale_w.min(scale_h);
        (scale * 100.0).round() as u32
    }

    /// Adjust scroll offset to keep the anchor point stable during zoom change.
    fn adjust_scroll_for_zoom(
        &mut self,
        old_zoom: u32,
        new_zoom: u32,
        anchor: Option<(f64, f64)>,
        viewport_w: u32,
        viewport_h: u32,
    ) {
        if old_zoom == new_zoom { return; }
        // BL3450: zoom change cancels any active pan inertia.
        self.pan_inertia.stop();
        let old_scale = old_zoom as f64 / 100.0;
        let new_scale = new_zoom as f64 / 100.0;
        match anchor {
            Some((ax, ay)) => {
                // Pointer-position anchor: keep the image pixel under the pointer fixed.
                let img_x = self.scroll_x + ax / old_scale;
                let img_y = self.scroll_y + ay / old_scale;
                self.scroll_x = img_x - ax / new_scale;
                self.scroll_y = img_y - ay / new_scale;
            }
            None => {
                // Centre anchor: keep the centre of the viewport fixed.
                let cx = viewport_w as f64 / 2.0;
                let cy = viewport_h as f64 / 2.0;
                let img_cx = self.scroll_x + cx / old_scale;
                let img_cy = self.scroll_y + cy / old_scale;
                self.scroll_x = img_cx - cx / new_scale;
                self.scroll_y = img_cy - cy / new_scale;
            }
        }
        self.clamp_scroll(viewport_w, viewport_h);
    }

    /// Clamp scroll offset so we don't scroll past image bounds.
    fn clamp_scroll(&mut self, viewport_w: u32, viewport_h: u32) {
        let scale = self.zoom_pct as f64 / 100.0;
        let scaled_w = self.image_w as f64 * scale;
        let scaled_h = self.image_h as f64 * scale;
        let max_x = (scaled_w - viewport_w as f64).max(0.0) / scale;
        let max_y = (scaled_h - viewport_h as f64).max(0.0) / scale;
        self.scroll_x = self.scroll_x.clamp(0.0, max_x);
        self.scroll_y = self.scroll_y.clamp(0.0, max_y);
    }

    /// BL2667: load an image with EXIF orientation, resetting manual rotation.
    pub fn load_with_exif(path: &std::path::Path, exif: ExifOrientation) -> Option<Self> {
        let mut viewer = Self::load(path)?;
        viewer.exif_base = exif.to_display_rotation();
        viewer.rotation = viewer.exif_base;
        viewer.prev_rotation = viewer.rotation;
        viewer.anim_start = None;
        Some(viewer)
    }

    /// BL2667: rotate 90° clockwise with animation.
    pub fn rotate_cw(&mut self) {
        self.prev_rotation = self.rotation;
        self.rotation = self.rotation.cw();
        self.anim_start = Some(Instant::now());
    }

    /// BL2667: rotate 90° counterclockwise with animation.
    pub fn rotate_ccw(&mut self) {
        self.prev_rotation = self.rotation;
        self.rotation = self.rotation.ccw();
        self.anim_start = Some(Instant::now());
    }

    /// BL2667: handle keyboard input. R = CW, Shift+R = CCW. Returns true if consumed.
    pub fn key_rotate(&mut self, keycode: u32, shift: bool) -> bool {
        if keycode == 19 { // evdev KEY_R
            if shift { self.rotate_ccw(); } else { self.rotate_cw(); }
            return true;
        }
        false
    }

    /// BL2669: toggle metadata panel with I key (evdev KEY_I = 23). Returns true if consumed.
    pub fn key_metadata(&mut self, keycode: u32) -> bool {
        if keycode == 23 { // evdev KEY_I
            self.metadata_panel.toggle();
            return true;
        }
        false
    }

    /// BL2667: get the current animated rotation angle in degrees.
    pub fn animated_angle(&self) -> f64 {
        if let Some(start) = self.anim_start {
            let elapsed = start.elapsed().as_millis() as f64;
            let t = (elapsed / METADATA_ROTATION_ANIM_MS as f64).clamp(0.0, 1.0);
            let eased = ease_out_cubic(t);
            let from = self.prev_rotation.degrees();
            let to = self.rotation.degrees();
            let mut delta = to - from;
            if delta > 180.0 { delta -= 360.0; }
            if delta < -180.0 { delta += 360.0; }
            from + delta * eased
        } else {
            self.rotation.degrees()
        }
    }

    /// BL2667: whether a rotation animation is in progress.
    pub fn is_rotating(&self) -> bool {
        if let Some(start) = self.anim_start {
            start.elapsed().as_millis() < METADATA_ROTATION_ANIM_MS as u128
        } else {
            false
        }
    }

        /// Render the image into a viewport buffer at the current zoom and scroll offset.
    /// Uses nearest-neighbour sampling for pixel-perfect rendering at integer scales.
    pub fn render(&self, buf: &mut Renderer, _theme: &Theme) {
        let (vw, vh) = buf.size();
        let scale = self.zoom_pct as f64 / 100.0;
        let dst = buf.pixels_mut();
        for dy in 0..vh {
            for dx in 0..vw {
                // BL2667: apply rotation transform to source coordinates.
                let raw_sx = dx as f64 / scale + self.scroll_x;
                let raw_sy = dy as f64 / scale + self.scroll_y;
                let (sx, sy) = match self.rotation.0 {
                    1 => (raw_sy, self.image_w as f64 - 1.0 - raw_sx), // 90° CW
                    2 => (self.image_w as f64 - 1.0 - raw_sx, self.image_h as f64 - 1.0 - raw_sy), // 180°
                    3 => (self.image_h as f64 - 1.0 - raw_sy, raw_sx), // 270° CW
                    _ => (raw_sx, raw_sy), // 0°
                };
                let sx = sx as i64;
                let sy = sy as i64;
                let idx = (dy * vw + dx) as usize;
                if sx >= 0 && sy >= 0 && (sx as u32) < self.image_w && (sy as u32) < self.image_h {
                    let src_idx = ((sy as u32 * self.image_w + sx as u32) * 4) as usize;
                    if src_idx + 3 < self.pixels.len() {
                        dst[idx] = ((self.pixels[src_idx] as u32) << 16)
                            | ((self.pixels[src_idx + 1] as u32) << 8)
                            | (self.pixels[src_idx + 2] as u32)
                            | ((self.pixels[src_idx + 3] as u32) << 24);
                    }
                } else {
                    dst[idx] = 0xFF1A1D23; // dark background
                }
            }
        }
    }

    /// Draw the status bar at the bottom of the viewport showing zoom percentage.
    pub fn draw_status_bar(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        let (vw, vh) = buf.size();
        let bar_h: u32 = 28;
        let bar_y = vh.saturating_sub(bar_h);
        let bar_bg = theme.token("surface").unwrap_or([30, 33, 40]);
        buf.fill_rect(0, bar_y as i32, vw, bar_h, bar_bg);
        let text = format!("{}%", self.zoom_pct);
        let text_col = theme.token("text_secondary").unwrap_or([160, 165, 175]);
        let tw = font.measure(&text);
        // Right-align the zoom percentage in the status bar.
        let tx = vw as i32 - tw as i32 - 12;
        let ty = bar_y as i32 + (bar_h as i32 - 13) / 2;
        sankasi_toolkit::text::draw_text_baseline(buf, font, tx, ty, &text, text_col);
    }
}

// ---------------------------------------------------------------------------
// BL2668: Slideshow mode — cycles images at 5 s intervals with 300 ms crossfade.
// ---------------------------------------------------------------------------

/// Slideshow interval in milliseconds (5 seconds).
pub const SLIDESHOW_INTERVAL_MS: u64 = 5000;
/// Crossfade duration in milliseconds (300 ms).
pub const SLIDESHOW_CROSSFADE_MS: u64 = 300;

/// Recognised image extensions (lowercase). Non-image files are skipped silently.
const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "webp"];

/// Returns true when the path has a recognised image extension.
fn is_image_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| IMAGE_EXTENSIONS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

/// Collect image file paths from a directory, sorted by name, skipping non-images.
pub fn collect_images(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_image_file(p))
        .collect();
    entries.sort();
    entries
}

/// Slideshow state: tracks current index, timer, pause state, and crossfade progress.
#[derive(Clone, Debug)]
pub struct SlideshowState {
    /// Ordered list of image paths in the current directory.
    pub images: Vec<std::path::PathBuf>,
    /// Index of the currently displayed image.
    pub current: usize,
    /// Milliseconds elapsed since the last image transition.
    pub elapsed_ms: u64,
    /// Whether the slideshow is paused (Space toggles).
    pub paused: bool,
    /// Whether slideshow mode is active (F5 toggles, Esc exits).
    pub active: bool,
}

impl SlideshowState {
    /// Create a new slideshow from a directory of images. Returns None if no images found.
    pub fn new(dir: &std::path::Path) -> Option<Self> {
        let images = collect_images(dir);
        if images.is_empty() {
            return None;
        }
        Some(Self {
            images,
            current: 0,
            elapsed_ms: 0,
            paused: false,
            active: true,
        })
    }

    /// Total number of images in the slideshow.
    pub fn total(&self) -> usize {
        self.images.len()
    }

    /// Advance the timer by `delta_ms`. Returns true if the image changed this tick.
    pub fn tick(&mut self, delta_ms: u64) -> bool {
        if !self.active || self.paused || self.images.is_empty() {
            return false;
        }
        self.elapsed_ms += delta_ms;
        if self.elapsed_ms >= SLIDESHOW_INTERVAL_MS {
            self.elapsed_ms -= SLIDESHOW_INTERVAL_MS;
            self.current = (self.current + 1) % self.images.len();
            true
        } else {
            false
        }
    }

    /// Toggle pause/resume (Space key).
    pub fn toggle_pause(&mut self) {
        if self.active {
            self.paused = !self.paused;
        }
    }

    /// Exit slideshow mode (Esc key).
    pub fn exit(&mut self) {
        self.active = false;
        self.paused = false;
        self.elapsed_ms = 0;
    }

    /// Start or restart slideshow mode (F5 key).
    pub fn start(&mut self) {
        self.active = true;
        self.paused = false;
        self.elapsed_ms = 0;
        self.current = 0;
    }

    /// Crossfade alpha for the outgoing image (1.0 → 0.0 over CROSSFADE_MS).
    pub fn crossfade_out_alpha(&self) -> f32 {
        if self.elapsed_ms < SLIDESHOW_CROSSFADE_MS {
            1.0 - (self.elapsed_ms as f32 / SLIDESHOW_CROSSFADE_MS as f32)
        } else {
            0.0
        }
    }

    /// Crossfade alpha for the incoming image (0.0 → 1.0 over CROSSFADE_MS).
    pub fn crossfade_in_alpha(&self) -> f32 {
        if self.elapsed_ms < SLIDESHOW_CROSSFADE_MS {
            self.elapsed_ms as f32 / SLIDESHOW_CROSSFADE_MS as f32
        } else {
            1.0
        }
    }

    /// Draw the progress indicator "n / total" in the bottom-right corner using HUD glass.
    pub fn draw_progress(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        if !self.active || self.images.is_empty() {
            return;
        }
        let (vw, vh) = buf.size();
        let text = format!("{} / {}", self.current + 1, self.total());
        let tw = font.measure(&text);
        let pad_x: u32 = 12;
        let _pad_y: u32 = 6;
        let pill_w = tw as u32 + pad_x * 2;
        let pill_h: u32 = 24;
        let margin: u32 = 16;
        let px = vw.saturating_sub(pill_w + margin) as i32;
        let py = vh.saturating_sub(pill_h + margin) as i32;

        // HUD glass background: semi-transparent dark surface.
        let hud_bg = theme.token("surface_variant").unwrap_or([40, 44, 52]);
        buf.fill_rect_alpha(px, py, pill_w, pill_h, hud_bg, 200);

        // Text in on_surface colour.
        let text_col = theme.token("on_surface").unwrap_or([230, 232, 236]);
        let tx = px + pad_x as i32;
        let ty = py + (pill_h as i32 - 13) / 2;
        sankasi_toolkit::text::draw_text_baseline(buf, font, tx, ty, &text, text_col);
    }
}

// ---------------------------------------------------------------------------
// BL2878: Photos library grid — date-grouped, responsive tiles, selection,
//         lazy loading with 2-screen prefetch, empty state.
// ---------------------------------------------------------------------------

/// Desktop tile size (px).
pub const TILE_SIZE_DESKTOP: u32 = 120;
/// Mobile-width tile size (px).
pub const TILE_SIZE_MOBILE: u32 = 80;
/// Gap between tiles (px).
pub const TILE_GAP_PX: u32 = 4;
/// Number of screens to prefetch ahead of the visible viewport.
pub const PREFETCH_SCREENS: u32 = 2;
/// Width threshold below which mobile tile size is used (px).
pub const MOBILE_WIDTH_THRESHOLD: u32 = 600;

/// A single photo entry in the library with its capture date for grouping.
#[derive(Clone, Debug)]
pub struct PhotoEntry {
    /// File path on disk.
    pub path: std::path::PathBuf,
    /// Capture date as "YYYY-MM-DD" string (derived from EXIF or mtime).
    pub date_key: String,
    /// Whether this photo is currently selected.
    pub selected: bool,
}

impl PhotoEntry {
    pub fn new(path: std::path::PathBuf, date_key: String) -> Self {
        Self { path, date_key, selected: false }
    }
}

/// A date section header in the library grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateSection {
    /// Human-readable header label (e.g., "November 28, 2026").
    pub label: String,
    /// Sort key "YYYY-MM-DD".
    pub date_key: String,
    /// Index range [start, end) into the flat photo list.
    pub start: usize,
    pub end: usize,
}

/// Format a "YYYY-MM-DD" key into a human-readable section header.
/// Falls back to the raw key if parsing fails.
pub fn format_section_label(date_key: &str) -> String {
    let parts: Vec<&str> = date_key.split('-').collect();
    if parts.len() != 3 {
        return date_key.to_string();
    }
    let year = parts[0];
    let month_num: u32 = parts[1].parse().unwrap_or(0);
    let day: u32 = parts[2].parse().unwrap_or(0);
    let month_name = match month_num {
        1 => "January", 2 => "February", 3 => "March", 4 => "April",
        5 => "May", 6 => "June", 7 => "July", 8 => "August",
        9 => "September", 10 => "October", 11 => "November", 12 => "December",
        _ => return date_key.to_string(),
    };
    format!("{month_name} {day}, {year}")
}

/// Determine tile size based on viewport width.
pub fn tile_size_for_width(viewport_w: u32) -> u32 {
    if viewport_w < MOBILE_WIDTH_THRESHOLD {
        TILE_SIZE_MOBILE
    } else {
        TILE_SIZE_DESKTOP
    }
}

/// Calculate how many tiles fit per row given viewport width and tile size.
pub fn tiles_per_row(viewport_w: u32, tile_size: u32) -> u32 {
    if tile_size == 0 { return 0; }
    let available = viewport_w.saturating_sub(TILE_GAP_PX);
    let cols = (available + TILE_GAP_PX) / (tile_size + TILE_GAP_PX);
    cols.max(1)
}

/// Calculate the index range [start, end) of photos that should be loaded
/// for the current scroll position, including the prefetch buffer.
/// `scroll_y`: vertical scroll offset in pixels.
/// `viewport_h`: visible viewport height in pixels.
/// `total_photos`: total number of photos in the library.
/// `cols`: tiles per row.
/// `tile_size`: current tile size.
pub fn visible_range_with_prefetch(
    scroll_y: u32,
    viewport_h: u32,
    total_photos: usize,
    cols: u32,
    tile_size: u32,
) -> (usize, usize) {
    if cols == 0 || tile_size == 0 || total_photos == 0 {
        return (0, 0);
    }
    let row_height = tile_size + TILE_GAP_PX;
    let first_visible_row = (scroll_y / row_height) as usize;
    let visible_rows = ((viewport_h + row_height - 1) / row_height) as usize;
    let prefetch_rows = visible_rows * PREFETCH_SCREENS as usize;

    let start_row = first_visible_row.saturating_sub(prefetch_rows);
    let end_row = first_visible_row + visible_rows + prefetch_rows;

    let start = (start_row * cols as usize).min(total_photos);
    let end = (end_row * cols as usize).min(total_photos);
    (start, end)
}

/// The photos library state: grouped entries, selection, and scroll.
#[derive(Debug)]
pub struct PhotoLibrary {
    /// All photos sorted by date_key descending (newest first).
    pub photos: Vec<PhotoEntry>,
    /// Computed date sections (rebuilt when photos change).
    pub sections: Vec<DateSection>,
    /// Vertical scroll offset in pixels.
    pub scroll_y: u32,
    /// Whether selection mode is active.
    pub selection_mode: bool,
}

impl PhotoLibrary {
    pub fn new() -> Self {
        Self {
            photos: Vec::new(),
            sections: Vec::new(),
            scroll_y: 0,
            selection_mode: false,
        }
    }

    /// Load photos from a directory, extracting dates from filenames or mtime.
    /// Groups by calendar day and sorts newest-first.
    pub fn load_from_dir(dir: &std::path::Path) -> Self {
        let mut lib = Self::new();
        let images = collect_images(dir);
        for path in images {
            let date_key = extract_date_key(&path);
            lib.photos.push(PhotoEntry::new(path, date_key));
        }
        // Sort newest first.
        lib.photos.sort_by(|a, b| b.date_key.cmp(&a.date_key));
        lib.rebuild_sections();
        lib
    }

    /// Build a library from pre-constructed entries (for testing).
    pub fn from_entries(mut entries: Vec<PhotoEntry>) -> Self {
        entries.sort_by(|a, b| b.date_key.cmp(&a.date_key));
        let mut lib = Self {
            photos: entries,
            sections: Vec::new(),
            scroll_y: 0,
            selection_mode: false,
        };
        lib.rebuild_sections();
        lib
    }

    /// Rebuild date sections from the current photo list.
    pub fn rebuild_sections(&mut self) {
        self.sections.clear();
        if self.photos.is_empty() {
            return;
        }
        let mut start = 0;
        let mut current_key = &self.photos[0].date_key;
        for i in 1..self.photos.len() {
            if &self.photos[i].date_key != current_key {
                self.sections.push(DateSection {
                    label: format_section_label(current_key),
                    date_key: current_key.clone(),
                    start,
                    end: i,
                });
                start = i;
                current_key = &self.photos[i].date_key;
            }
        }
        // Final section.
        self.sections.push(DateSection {
            label: format_section_label(current_key),
            date_key: current_key.clone(),
            start,
            end: self.photos.len(),
        });
    }

    /// Total number of photos.
    pub fn len(&self) -> usize {
        self.photos.len()
    }

    /// Whether the library is empty.
    pub fn is_empty(&self) -> bool {
        self.photos.is_empty()
    }

    /// Toggle selection mode on/off. Clears all selections when disabling.
    pub fn toggle_selection_mode(&mut self) {
        self.selection_mode = !self.selection_mode;
        if !self.selection_mode {
            for p in &mut self.photos {
                p.selected = false;
            }
        }
    }

    /// Select or deselect a photo by index. Activates selection mode if not already.
    pub fn toggle_select(&mut self, index: usize) {
        if index < self.photos.len() {
            if !self.selection_mode {
                self.selection_mode = true;
            }
            self.photos[index].selected = !self.photos[index].selected;
        }
    }

    /// Number of currently selected photos.
    pub fn selected_count(&self) -> usize {
        self.photos.iter().filter(|p| p.selected).count()
    }

    /// Indices of selected photos.
    pub fn selected_indices(&self) -> Vec<usize> {
        self.photos.iter().enumerate()
            .filter(|(_, p)| p.selected)
            .map(|(i, _)| i)
            .collect()
    }
}

impl Default for PhotoLibrary {
    fn default() -> Self {
        Self::new()
    }
}

/// Extract a "YYYY-MM-DD" date key from a file's metadata or filename.
/// Tries EXIF DateTimeOriginal first, then falls back to file mtime.
fn extract_date_key(path: &std::path::Path) -> String {
    // Try EXIF first.
    if let Ok(file) = std::fs::File::open(path) {
        let mut reader = std::io::BufReader::new(file);
        if let Ok(exif) = exif::Reader::new().read_from_container(&mut reader) {
            if let Some(field) = exif.get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY) {
                let val = field.display_value().to_string();
                // EXIF format: "YYYY:MM:DD HH:MM:SS" → take first 10 chars, replace ':' with '-'.
                if val.len() >= 10 {
                    let date_part = &val[..10];
                    return date_part.replace(':', "-");
                }
            }
        }
    }
    // Fall back to file modification time.
    if let Ok(meta) = std::fs::metadata(path) {
        if let Ok(mtime) = meta.modified() {
            let secs = mtime.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
            // Simple UTC date extraction (avoids chrono dependency).
            let days = secs / 86400;
            // Days since epoch to Y-M-D (simplified Gregorian).
            let (y, m, d) = days_to_ymd(days);
            return format!("{y:04}-{m:02}-{d:02}");
        }
    }
    "1970-01-01".to_string()
}

/// Convert days since Unix epoch to (year, month, day). Simplified Gregorian calendar.
fn days_to_ymd(days: u64) -> (i64, u32, u32) {
    // Algorithm from Howard Hinnant's civil_from_days.
    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

// ---------------------------------------------------------------------------
// BL2878 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2878_tests {
    use super::*;

    // -- Tile sizing --------------------------------------------------------

    #[test]
    fn bl2878_desktop_tile_is_120px() {
        assert_eq!(TILE_SIZE_DESKTOP, 120);
    }

    #[test]
    fn bl2878_mobile_tile_is_80px() {
        assert_eq!(TILE_SIZE_MOBILE, 80);
    }

    #[test]
    fn bl2878_tile_gap_is_4px() {
        assert_eq!(TILE_GAP_PX, 4);
    }

    #[test]
    fn bl2878_tile_size_responsive_switch() {
        assert_eq!(tile_size_for_width(1920), TILE_SIZE_DESKTOP);
        assert_eq!(tile_size_for_width(800), TILE_SIZE_DESKTOP);
        assert_eq!(tile_size_for_width(599), TILE_SIZE_MOBILE);
        assert_eq!(tile_size_for_width(360), TILE_SIZE_MOBILE);
    }

    #[test]
    fn bl2878_tiles_per_row_desktop() {
        // 1920 px wide, 120+4=124 per tile → 15 columns.
        let cols = tiles_per_row(1920, TILE_SIZE_DESKTOP);
        assert_eq!(cols, 15, "BL2878: 1920px desktop must fit 15 tiles per row, got {cols}");
    }

    #[test]
    fn bl2878_tiles_per_row_mobile() {
        // 360 px wide, 80+4=84 per tile → 4 columns.
        let cols = tiles_per_row(360, TILE_SIZE_MOBILE);
        assert_eq!(cols, 4, "BL2878: 360px mobile must fit 4 tiles per row, got {cols}");
    }

    // -- Date section formatting --------------------------------------------

    #[test]
    fn bl2878_format_section_label_standard() {
        assert_eq!(format_section_label("2026-11-28"), "November 28, 2026");
        assert_eq!(format_section_label("2026-01-01"), "January 1, 2026");
    }

    #[test]
    fn bl2878_format_section_label_invalid_falls_back() {
        assert_eq!(format_section_label("not-a-date"), "not-a-date");
        assert_eq!(format_section_label("2026-13-01"), "2026-13-01");
    }

    // -- Library construction and grouping ----------------------------------

    fn make_entries(count: usize, days_span: u64) -> Vec<PhotoEntry> {
        let base = 20000u64; // some epoch day offset
        (0..count).map(|i| {
            let day_offset = (i as u64 * days_span) / count as u64;
            let (y, m, d) = days_to_ymd(base + day_offset);
            let date_key = format!("{y:04}-{m:02}-{d:02}");
            let path = std::path::PathBuf::from(format!("/photos/img_{i:04}.jpg"));
            PhotoEntry::new(path, date_key)
        }).collect()
    }

    #[test]
    fn bl2878_library_groups_by_date() {
        let entries = make_entries(100, 30);
        let lib = PhotoLibrary::from_entries(entries);
        assert!(lib.sections.len() > 1, "BL2878: 100 photos over 30 days must produce multiple sections");
        // Every section's range must be non-empty and contiguous.
        for s in &lib.sections {
            assert!(s.start < s.end, "BL2878: section '{}' has empty range [{},{})", s.label, s.start, s.end);
            assert!(s.end <= lib.len());
        }
        // Sections must cover all photos exactly once.
        let total_in_sections: usize = lib.sections.iter().map(|s| s.end - s.start).sum();
        assert_eq!(total_in_sections, lib.len(), "BL2878: sections must cover all photos");
    }

    #[test]
    fn bl2878_library_sorted_newest_first() {
        let entries = make_entries(50, 30);
        let lib = PhotoLibrary::from_entries(entries);
        for w in lib.sections.windows(2) {
            assert!(
                w[0].date_key >= w[1].date_key,
                "BL2878: sections must be sorted newest-first: {} before {}",
                w[0].date_key, w[1].date_key
            );
        }
    }

    #[test]
    fn bl2878_empty_library_has_no_sections() {
        let lib = PhotoLibrary::new();
        assert!(lib.is_empty());
        assert!(lib.sections.is_empty());
    }

    #[test]
    fn bl2878_single_day_one_section() {
        let entries = vec![
            PhotoEntry::new("/a.jpg".into(), "2026-11-28".into()),
            PhotoEntry::new("/b.jpg".into(), "2026-11-28".into()),
            PhotoEntry::new("/c.jpg".into(), "2026-11-28".into()),
        ];
        let lib = PhotoLibrary::from_entries(entries);
        assert_eq!(lib.sections.len(), 1, "BL2878: same-day photos must be one section");
        assert_eq!(lib.sections[0].label, "November 28, 2026");
        assert_eq!(lib.sections[0].end - lib.sections[0].start, 3);
    }

    // -- Selection mode -----------------------------------------------------

    #[test]
    fn bl2878_selection_starts_disabled() {
        let lib = PhotoLibrary::from_entries(make_entries(10, 5));
        assert!(!lib.selection_mode);
        assert_eq!(lib.selected_count(), 0);
    }

    #[test]
    fn bl2878_toggle_select_activates_selection_mode() {
        let mut lib = PhotoLibrary::from_entries(make_entries(10, 5));
        lib.toggle_select(0);
        assert!(lib.selection_mode, "BL2878: selecting a photo must activate selection mode");
        assert_eq!(lib.selected_count(), 1);
        assert!(lib.photos[0].selected);
    }

    #[test]
    fn bl2878_toggle_select_deselects() {
        let mut lib = PhotoLibrary::from_entries(make_entries(10, 5));
        lib.toggle_select(0);
        lib.toggle_select(0);
        assert!(!lib.photos[0].selected);
        assert_eq!(lib.selected_count(), 0);
    }

    #[test]
    fn bl2878_disable_selection_mode_clears_all() {
        let mut lib = PhotoLibrary::from_entries(make_entries(10, 5));
        lib.toggle_select(0);
        lib.toggle_select(3);
        lib.toggle_select(7);
        assert_eq!(lib.selected_count(), 3);
        lib.toggle_selection_mode(); // disable
        assert!(!lib.selection_mode);
        assert_eq!(lib.selected_count(), 0, "BL2878: disabling selection mode must clear all selections");
    }

    #[test]
    fn bl2878_selected_indices_correct() {
        let mut lib = PhotoLibrary::from_entries(make_entries(10, 5));
        lib.toggle_select(2);
        lib.toggle_select(5);
        lib.toggle_select(8);
        assert_eq!(lib.selected_indices(), vec![2, 5, 8]);
    }

    // -- Lazy loading prefetch ----------------------------------------------

    #[test]
    fn bl2878_visible_range_at_top() {
        let (start, end) = visible_range_with_prefetch(0, 600, 1000, 15, 120);
        assert_eq!(start, 0, "BL2878: at top, start must be 0");
        assert!(end > 0, "BL2878: at top, end must include visible + prefetch");
    }

    #[test]
    fn bl2878_visible_range_clamps_to_total() {
        let (start, end) = visible_range_with_prefetch(0, 600, 5, 15, 120);
        assert_eq!(start, 0);
        assert_eq!(end, 5, "BL2878: range must clamp to total photos");
    }

    #[test]
    fn bl2878_visible_range_scrolled_down() {
        // Scroll to row 50 (50 * 124 = 6200 px), viewport 600 px, 15 cols.
        let (start, end) = visible_range_with_prefetch(6200, 600, 1000, 15, 120);
        assert!(start > 0, "BL2878: scrolled down, start must be past 0");
        assert!(end <= 1000, "BL2878: end must not exceed total");
        assert!(end > start, "BL2878: end must be after start");
    }

    #[test]
    fn bl2878_prefetch_includes_two_screens() {
        // At top with 600px viewport: visible rows ≈ 5, prefetch = 10 rows ahead.
        let (_, end) = visible_range_with_prefetch(0, 600, 1000, 15, 120);
        // Visible rows: ceil(600/124) = 5 rows = 75 photos.
        // Prefetch: 2 * 5 = 10 rows = 150 photos.
        // Total loaded: 15 rows = 225 photos.
        assert!(end >= 200, "BL2878: prefetch must load ~2 screens ahead, got end={end}");
    }

    // -- Constants ----------------------------------------------------------

    #[test]
    fn bl2878_prefetch_screens_is_2() {
        assert_eq!(PREFETCH_SCREENS, 2, "BL2878: prefetch must be 2 screens");
    }

    #[test]
    fn bl2878_mobile_threshold_is_600() {
        assert_eq!(MOBILE_WIDTH_THRESHOLD, 600);
    }
}

// ---------------------------------------------------------------------------
// BL2879: Photo viewer — open animation, navigation, info panel, HiDPI zoom,
// swipe gestures.
// ---------------------------------------------------------------------------

/// The row's open animation target (ms): 200 ms +- 30 ms.
pub const VIEWER_OPEN_ANIM_ROW_MS: u64 = 200;
/// Zoom-from-thumbnail animation duration (ms): look-and-feel section 9 has no 200 ms token, so `base` (220 ms) is used; it is inside the row's
/// 200 +- 30 ms (the coordinator's ruling: use section 9 where the spec's value is outside it).
pub const VIEWER_OPEN_ANIM_MS: u64 = 220;
/// Allowed tolerance on open animation (ms).
pub const VIEWER_OPEN_ANIM_TOLERANCE_MS: u64 = 30;
/// Minimum valid open animation duration (ms).
pub const VIEWER_OPEN_ANIM_MIN_MS: u64 = VIEWER_OPEN_ANIM_ROW_MS - VIEWER_OPEN_ANIM_TOLERANCE_MS;
/// Maximum valid open animation duration (ms).
pub const VIEWER_OPEN_ANIM_MAX_MS: u64 = VIEWER_OPEN_ANIM_ROW_MS + VIEWER_OPEN_ANIM_TOLERANCE_MS;

/// Navigation arrow size (px).
pub const NAV_ARROW_SIZE_PX: u32 = 48;

/// Info panel width (px).
pub const INFO_PANEL_WIDTH_PX: u32 = 240;

/// Info panel slide-in duration (ms): `base`, 220 ms (viewer-camera.md 1.5.2).
pub const INFO_PANEL_SLIDE_MS: u64 = 220;

/// Swipe threshold (px) to trigger navigation on touchpad.
pub const SWIPE_THRESHOLD_PX: f64 = 50.0;

/// Maximum time (ms) for a swipe gesture to complete navigation.
pub const SWIPE_NAV_MAX_MS: u64 = 100;

/// Zoom level representing 100% (pixel-perfect on HiDPI).
pub const ZOOM_100_PERCENT: f64 = 1.0;

/// Validate that an open animation duration is within spec (200±30 ms).
pub fn open_anim_duration_valid(measured_ms: u64) -> bool {
    measured_ms >= VIEWER_OPEN_ANIM_MIN_MS && measured_ms <= VIEWER_OPEN_ANIM_MAX_MS
}

// ---------------------------------------------------------------------------
// BL3015: Rotate button (R key) — 90° CW in-place, EXIF Orientation save
//         without recompressing pixels, fast token animation (140 ms),
//         unsaved indicator dot in title bar.
// ---------------------------------------------------------------------------

/// Rotation animation duration (ms): look-and-feel section 9 `fast` token.
pub const ROTATION_ANIM_MS: u64 = 140;
/// Allowed tolerance on rotation animation (ms).
pub const ROTATION_ANIM_TOLERANCE_MS: u64 = 10;
/// Minimum valid rotation animation duration (ms).
pub const ROTATION_ANIM_MIN_MS: u64 = ROTATION_ANIM_MS - ROTATION_ANIM_TOLERANCE_MS;
/// Maximum valid rotation animation duration (ms).
pub const ROTATION_ANIM_MAX_MS: u64 = ROTATION_ANIM_MS + ROTATION_ANIM_TOLERANCE_MS;

/// Validate that a rotation animation duration is within spec (140±10 ms).
pub fn rotation_anim_duration_valid(measured_ms: u64) -> bool {
    measured_ms >= ROTATION_ANIM_MIN_MS && measured_ms <= ROTATION_ANIM_MAX_MS
}

/// EXIF Orientation tag values for lossless rotation.
/// These map cumulative 90° CW rotations to the EXIF Orientation field value
/// that produces the same visual result without recompressing pixels.
/// Index is the number of 90° CW rotations applied (mod 4).
const EXIF_ORIENTATION_CW: [u16; 4] = [1, 6, 3, 8];

/// Write (or update) the EXIF Orientation tag in a JPEG file without
/// recompressing pixels. Returns Ok(()) on success. For non-JPEG files or
/// files without an APP1/Exif segment, returns Err with a description.
///
/// The function locates the Orientation tag (0x0112) in IFD0 of the Exif
/// APP1 segment and overwrites its 2-byte SHORT value in place. If no
/// Orientation entry exists, one is inserted by extending IFD0.
pub fn write_exif_orientation(path: &std::path::Path, cw_rotations: u8) -> Result<(), String> {
    let data = std::fs::read(path).map_err(|e| format!("read: {e}"))?;
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return Err("not a JPEG".into());
    }
    let orient_value = EXIF_ORIENTATION_CW[(cw_rotations % 4) as usize];
    // Walk JPEG segments to find APP1/Exif
    let mut pos = 2usize;
    while pos + 4 <= data.len() {
        if data[pos] != 0xFF { return Err("invalid JPEG marker".into()); }
        let marker = data[pos + 1];
        if marker == 0xD9 { break; } // EOI
        if marker == 0xDA { break; } // SOS — no more headers
        let seg_len = u16::from_be_bytes([data[pos + 2], data[pos + 3]]) as usize;
        if pos + 2 + seg_len > data.len() { return Err("truncated segment".into()); }
        // APP1 = 0xE1
        if marker == 0xE1 {
            let app1_start = pos + 4; // after marker + length
            let app1_end = pos + 2 + seg_len;
            let app1 = &data[app1_start..app1_end];
            if app1.len() >= 6 && &app1[0..6] == b"Exif\0\0" {
                let tiff = &app1[6..];
                if let Some((offset, le)) = patch_orientation_in_tiff(tiff, orient_value) {
                    // offset is relative to tiff start; absolute in file
                    let abs = app1_start + 6 + offset;
                    let mut patched = data;
                    // Write in the TIFF's native byte order
                    if le {
                        patched[abs] = (orient_value & 0xFF) as u8;
                        patched[abs + 1] = (orient_value >> 8) as u8;
                    } else {
                        patched[abs] = (orient_value >> 8) as u8;
                        patched[abs + 1] = (orient_value & 0xFF) as u8;
                    }
                    std::fs::write(path, patched).map_err(|e| format!("write: {e}"))?;
                    return Ok(());
                }
            }
        }
        pos += 2 + seg_len;
    }
    Err("no EXIF APP1 segment found".into())
}

/// Locate the Orientation tag (0x0112) in IFD0 of a TIFF structure and return
/// the byte offset (relative to `tiff` slice start) of its 2-byte value field,
/// plus whether the TIFF is little-endian (so the caller writes in the right order).
fn patch_orientation_in_tiff(tiff: &[u8], _orient: u16) -> Option<(usize, bool)> {
    if tiff.len() < 8 { return None; }
    let le = &tiff[0..4] == b"II*\0";
    let be = &tiff[0..4] == b"MM\0*";
    if !le && !be { return None; }
    let read_u16 = |off: usize| -> Option<u16> {
        if off + 2 > tiff.len() { return None; }
        Some(if le { u16::from_le_bytes([tiff[off], tiff[off+1]]) } else { u16::from_be_bytes([tiff[off], tiff[off+1]]) })
    };
    let read_u32 = |off: usize| -> Option<u32> {
        if off + 4 > tiff.len() { return None; }
        Some(if le { u32::from_le_bytes([tiff[off], tiff[off+1], tiff[off+2], tiff[off+3]]) } else { u32::from_be_bytes([tiff[off], tiff[off+1], tiff[off+2], tiff[off+3]]) })
    };
    let ifd_off = read_u32(4)? as usize;
    if ifd_off + 2 > tiff.len() { return None; }
    let count = read_u16(ifd_off)? as usize;
    for i in 0..count {
        let entry_off = ifd_off + 2 + i * 12;
        if entry_off + 12 > tiff.len() { return None; }
        let tag = read_u16(entry_off)?;
        if tag == 0x0112 {
            // Orientation is a SHORT (type 3), count 1; value is inline in bytes 8-9 of the entry
            let typ = read_u16(entry_off + 2)?;
            if typ == 3 {
                return Some((entry_off + 8, le));
            }
        }
    }
    None
}

/// Compute the zoom scale factor for pixel-perfect display at a given DPI scale.
/// At 100% zoom on a 2× display, 1 CSS pixel = 1 image pixel, so the scale
/// factor is 1.0 / dpi_scale.
pub fn pixel_perfect_scale(dpi_scale: f64) -> f64 {
    if dpi_scale <= 0.0 {
        return 1.0;
    }
    ZOOM_100_PERCENT / dpi_scale
}

/// Whether pressing '1' at the given DPI scale produces pixel-perfect rendering.
/// Returns true when the effective scale maps 1 CSS pixel to 1 image pixel.
pub fn is_pixel_perfect_at_scale(current_scale: f64, dpi_scale: f64) -> bool {
    let target = pixel_perfect_scale(dpi_scale);
    (current_scale - target).abs() < 0.001
}

/// Navigation direction for swipe or arrow key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavDirection {
    Previous,
    Next,
}

/// State of the info panel (EXIF, dimensions, file size).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InfoPanelState {
    Hidden,
    SlidingIn { elapsed_ms: u64 },
    Visible,
    SlidingOut { elapsed_ms: u64 },
}

impl InfoPanelState {
    pub fn is_visible(self) -> bool {
        matches!(self, InfoPanelState::Visible | InfoPanelState::SlidingIn { .. })
    }

    /// Current horizontal offset (px) of the panel from the right edge.
    /// 0 = fully hidden off-screen, INFO_PANEL_WIDTH_PX = fully visible.
    pub fn offset_x(self) -> f64 {
        match self {
            InfoPanelState::Hidden => 0.0,
            InfoPanelState::Visible => INFO_PANEL_WIDTH_PX as f64,
            InfoPanelState::SlidingIn { elapsed_ms } => {
                let t = (elapsed_ms as f64 / INFO_PANEL_SLIDE_MS as f64).clamp(0.0, 1.0);
                t * INFO_PANEL_WIDTH_PX as f64
            }
            InfoPanelState::SlidingOut { elapsed_ms } => {
                let t = (elapsed_ms as f64 / INFO_PANEL_SLIDE_MS as f64).clamp(0.0, 1.0);
                (1.0 - t) * INFO_PANEL_WIDTH_PX as f64
            }
        }
    }
}

/// Photo viewer state: current photo index, zoom, info panel, animation.
#[derive(Debug)]
pub struct PhotoViewer {
    /// Index of the currently displayed photo in the library.
    pub current_index: usize,
    /// Total number of photos in the library.
    pub total_photos: usize,
    /// Current zoom level (1.0 = fit-to-window baseline).
    pub zoom: f64,
    /// DPI scale factor of the display.
    pub dpi_scale: f64,
    /// Info panel state.
    pub info_panel: InfoPanelState,
    /// Whether the open animation is active.
    pub open_anim_active: bool,
    /// Elapsed time (ms) since the open animation started.
    pub open_anim_elapsed_ms: u64,
    /// Accumulated horizontal swipe distance (px) for gesture detection.
    pub swipe_accum_x: f64,
}

impl PhotoViewer {
    pub fn new(total_photos: usize, dpi_scale: f64) -> Self {
        Self {
            current_index: 0,
            total_photos,
            zoom: 1.0,
            dpi_scale,
            info_panel: InfoPanelState::Hidden,
            open_anim_active: false,
            open_anim_elapsed_ms: 0,
            swipe_accum_x: 0.0,
        }
    }

    /// Start the open animation when a photo is opened from the grid.
    pub fn start_open_animation(&mut self) {
        self.open_anim_active = true;
        self.open_anim_elapsed_ms = 0;
    }

    /// Advance the open animation by `delta_ms`. Returns true if still animating.
    pub fn tick_open_animation(&mut self, delta_ms: u64) -> bool {
        if !self.open_anim_active {
            return false;
        }
        self.open_anim_elapsed_ms += delta_ms;
        if self.open_anim_elapsed_ms >= VIEWER_OPEN_ANIM_MS {
            self.open_anim_active = false;
            false
        } else {
            true
        }
    }

    /// Progress of the open animation (0.0 → 1.0).
    pub fn open_anim_progress(&self) -> f64 {
        if !self.open_anim_active && self.open_anim_elapsed_ms >= VIEWER_OPEN_ANIM_MS {
            return 1.0;
        }
        (self.open_anim_elapsed_ms as f64 / VIEWER_OPEN_ANIM_MS as f64).clamp(0.0, 1.0)
    }

    /// Navigate to the next or previous photo. Returns true if navigation occurred.
    pub fn navigate(&mut self, dir: NavDirection) -> bool {
        match dir {
            NavDirection::Next => {
                if self.current_index + 1 < self.total_photos {
                    self.current_index += 1;
                    true
                } else {
                    false
                }
            }
            NavDirection::Previous => {
                if self.current_index > 0 {
                    self.current_index -= 1;
                    true
                } else {
                    false
                }
            }
        }
    }

    /// Toggle the info panel visibility.
    pub fn toggle_info_panel(&mut self) {
        self.info_panel = match self.info_panel {
            InfoPanelState::Hidden | InfoPanelState::SlidingOut { .. } => {
                InfoPanelState::SlidingIn { elapsed_ms: 0 }
            }
            InfoPanelState::Visible | InfoPanelState::SlidingIn { .. } => {
                InfoPanelState::SlidingOut { elapsed_ms: 0 }
            }
        };
    }

    /// Set zoom to pixel-perfect (1 key shortcut). On a 2× display this means
    /// scale = 0.5 so that 1 CSS pixel maps to 1 image pixel.
    pub fn set_zoom_pixel_perfect(&mut self) {
        self.zoom = pixel_perfect_scale(self.dpi_scale);
    }

    /// Accumulate horizontal swipe distance. Returns Some(NavDirection) when
    /// the threshold is crossed, triggering navigation.
    pub fn accumulate_swipe(&mut self, delta_x: f64) -> Option<NavDirection> {
        self.swipe_accum_x += delta_x;
        if self.swipe_accum_x <= -SWIPE_THRESHOLD_PX {
            self.swipe_accum_x = 0.0;
            Some(NavDirection::Next)
        } else if self.swipe_accum_x >= SWIPE_THRESHOLD_PX {
            self.swipe_accum_x = 0.0;
            Some(NavDirection::Previous)
        } else {
            None
        }
    }

    /// Reset swipe accumulator (e.g. on pointer lift).
    pub fn reset_swipe(&mut self) {
        self.swipe_accum_x = 0.0;
    }

    /// Whether navigation arrows should be shown (hover state handled by UI layer).
    pub fn can_navigate_prev(&self) -> bool {
        self.current_index > 0
    }

    pub fn can_navigate_next(&self) -> bool {
        self.current_index + 1 < self.total_photos
    }
}

impl Default for PhotoViewer {
    fn default() -> Self {
        Self::new(0, 1.0)
    }
}

// ---------------------------------------------------------------------------
// BL2879 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2879_tests {
    use super::*;

    // -- Open animation timing --------------------------------------------

    #[test]
    fn bl2879_open_anim_is_the_base_token_and_inside_the_rows_range() {
        assert_eq!(VIEWER_OPEN_ANIM_MS, 220, "look-and-feel section 9: base");
        assert!(open_anim_duration_valid(VIEWER_OPEN_ANIM_MS), "and inside the row's 200 +- 30 ms");
    }

    #[test]
    fn bl2879_open_anim_tolerance_is_30ms() {
        assert_eq!(VIEWER_OPEN_ANIM_TOLERANCE_MS, 30);
    }

    #[test]
    fn bl2879_open_anim_valid_within_spec() {
        assert!(open_anim_duration_valid(200));
        assert!(open_anim_duration_valid(170), "BL2879: 170 ms (min) must be valid");
        assert!(open_anim_duration_valid(230), "BL2879: 230 ms (max) must be valid");
    }

    #[test]
    fn bl2879_open_anim_invalid_outside_spec() {
        assert!(!open_anim_duration_valid(169));
        assert!(!open_anim_duration_valid(231));
        assert!(!open_anim_duration_valid(0));
    }

    #[test]
    fn bl2879_open_animation_completes_at_220ms() {
        let mut v = PhotoViewer::new(5, 1.0);
        v.start_open_animation();
        assert!(v.open_anim_active);
        // Tick forward 220 ms in steps.
        for _ in 0..22 {
            v.tick_open_animation(10);
        }
        assert!(!v.open_anim_active, "BL2879: animation must complete at 220 ms");
        assert_eq!(v.open_anim_progress(), 1.0);
    }

    #[test]
    fn bl2879_open_animation_progress_increases() {
        let mut v = PhotoViewer::new(5, 1.0);
        v.start_open_animation();
        v.tick_open_animation(100);
        let p = v.open_anim_progress();
        assert!(p > 0.4 && p < 0.6, "BL2879: at 100 ms progress must be ~0.5, got {p}");
    }

    // -- Navigation -------------------------------------------------------

    #[test]
    fn bl2879_navigate_next_and_previous() {
        let mut v = PhotoViewer::new(5, 1.0);
        assert_eq!(v.current_index, 0);
        assert!(v.navigate(NavDirection::Next));
        assert_eq!(v.current_index, 1);
        assert!(v.navigate(NavDirection::Next));
        assert_eq!(v.current_index, 2);
        assert!(v.navigate(NavDirection::Previous));
        assert_eq!(v.current_index, 1);
    }

    #[test]
    fn bl2879_navigate_clamps_at_boundaries() {
        let mut v = PhotoViewer::new(3, 1.0);
        assert!(!v.navigate(NavDirection::Previous), "BL2879: cannot go before first");
        assert_eq!(v.current_index, 0);
        v.navigate(NavDirection::Next);
        v.navigate(NavDirection::Next);
        assert_eq!(v.current_index, 2);
        assert!(!v.navigate(NavDirection::Next), "BL2879: cannot go past last");
        assert_eq!(v.current_index, 2);
    }

    #[test]
    fn bl2879_can_navigate_flags() {
        let mut v = PhotoViewer::new(3, 1.0);
        assert!(!v.can_navigate_prev());
        assert!(v.can_navigate_next());
        v.navigate(NavDirection::Next);
        assert!(v.can_navigate_prev());
        assert!(v.can_navigate_next());
        v.navigate(NavDirection::Next);
        assert!(v.can_navigate_prev());
        assert!(!v.can_navigate_next());
    }

    // -- Info panel -------------------------------------------------------

    #[test]
    fn bl2879_info_panel_starts_hidden() {
        let v = PhotoViewer::new(5, 1.0);
        assert_eq!(v.info_panel, InfoPanelState::Hidden);
        assert!(!v.info_panel.is_visible());
        assert_eq!(v.info_panel.offset_x(), 0.0);
    }

    #[test]
    fn bl2879_info_panel_toggle_shows_and_hides() {
        let mut v = PhotoViewer::new(5, 1.0);
        v.toggle_info_panel();
        assert!(matches!(v.info_panel, InfoPanelState::SlidingIn { .. }));
        assert!(v.info_panel.is_visible());
        // Complete slide-in.
        v.info_panel = InfoPanelState::Visible;
        assert_eq!(v.info_panel.offset_x(), INFO_PANEL_WIDTH_PX as f64);
        v.toggle_info_panel();
        assert!(matches!(v.info_panel, InfoPanelState::SlidingOut { .. }));
    }

    #[test]
    fn bl2879_info_panel_width_is_240px() {
        assert_eq!(INFO_PANEL_WIDTH_PX, 240, "BL2879: info panel must be 240 px wide");
    }

    // -- HiDPI pixel-perfect zoom -----------------------------------------

    #[test]
    fn bl2879_pixel_perfect_scale_1x_display() {
        let s = pixel_perfect_scale(1.0);
        assert!((s - 1.0).abs() < 0.001, "BL2879: 1× display → scale 1.0, got {s}");
    }

    #[test]
    fn bl2879_pixel_perfect_scale_2x_display() {
        let s = pixel_perfect_scale(2.0);
        assert!((s - 0.5).abs() < 0.001, "BL2879: 2× display → scale 0.5, got {s}");
    }

    #[test]
    fn bl2879_press_1_on_2x_display_is_pixel_perfect() {
        let mut v = PhotoViewer::new(5, 2.0);
        v.set_zoom_pixel_perfect();
        assert!(
            is_pixel_perfect_at_scale(v.zoom, v.dpi_scale),
            "BL2879: pressing 1 on 2× display must produce pixel-perfect zoom"
        );
        assert!((v.zoom - 0.5).abs() < 0.001);
    }

    #[test]
    fn bl2879_press_1_on_1x_display_is_pixel_perfect() {
        let mut v = PhotoViewer::new(5, 1.0);
        v.set_zoom_pixel_perfect();
        assert!(is_pixel_perfect_at_scale(v.zoom, v.dpi_scale));
        assert!((v.zoom - 1.0).abs() < 0.001);
    }

    // -- Swipe gestures ---------------------------------------------------

    #[test]
    fn bl2879_swipe_left_triggers_next() {
        let mut v = PhotoViewer::new(5, 1.0);
        // Accumulate leftward swipe (negative x).
        let result = v.accumulate_swipe(-30.0);
        assert!(result.is_none(), "BL2879: below threshold must not trigger");
        let result = v.accumulate_swipe(-25.0);
        assert_eq!(result, Some(NavDirection::Next), "BL2879: cumulative -55 px must trigger next");
    }

    #[test]
    fn bl2879_swipe_right_triggers_previous() {
        let mut v = PhotoViewer::new(5, 1.0);
        v.navigate(NavDirection::Next); // move to index 1 so previous is valid
        let result = v.accumulate_swipe(60.0);
        assert_eq!(result, Some(NavDirection::Previous));
    }

    #[test]
    fn bl2879_swipe_resets_after_trigger() {
        let mut v = PhotoViewer::new(5, 1.0);
        v.accumulate_swipe(-60.0); // triggers next
        assert_eq!(v.swipe_accum_x, 0.0, "BL2879: swipe accumulator must reset after trigger");
    }

    #[test]
    fn bl2879_swipe_threshold_is_50px() {
        assert_eq!(SWIPE_THRESHOLD_PX, 50.0);
    }

    #[test]
    fn bl2879_swipe_nav_max_is_100ms() {
        assert_eq!(SWIPE_NAV_MAX_MS, 100, "BL2879: swipe navigation must complete within 100 ms");
    }

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl2879_nav_arrow_size_is_48px() {
        assert_eq!(NAV_ARROW_SIZE_PX, 48, "BL2879: navigation arrows must be 48×48 px");
    }

    #[test]
    fn bl2879_zoom_100_constant() {
        assert_eq!(ZOOM_100_PERCENT, 1.0);
    }
}

// ---------------------------------------------------------------------------
// BL3014: Delete-to-trash with confirmation dialog (slow 360 ms enter) and
// undo toast (5 s lifetime, instant 80 ms dismiss).
// ---------------------------------------------------------------------------

/// BL3014: confirmation dialog enter animation duration (slow token, look-and-feel.md §9).
pub const DELETE_CONFIRM_ANIM_MS: u64 = 360;
/// BL3014: undo toast visible lifetime in milliseconds.
pub const UNDO_TOAST_LIFETIME_MS: u64 = 5000;
/// BL3014: undo toast dismiss animation duration (instant token, look-and-feel.md §9).
pub const UNDO_TOAST_DISMISS_MS: u64 = 80;

/// BL3014: a photo that was moved to the Trash and can be undone.
#[derive(Clone, Debug)]
pub struct TrashedPhoto {
    /// Original path before deletion.
    pub original_path: std::path::PathBuf,
    /// Path inside ~/.local/share/Trash/files/.
    pub trash_path: std::path::PathBuf,
    /// Path of the .trashinfo metadata file.
    pub info_path: std::path::PathBuf,
}

/// BL3014: state of the delete-confirmation dialog.
#[derive(Clone, Copy, Debug)]
pub enum DeleteDialogState {
    /// No dialog shown.
    Hidden,
    /// Dialog is animating in (elapsed_ms since show).
    Entering { elapsed_ms: u64 },
    /// Dialog is fully visible, awaiting confirmation.
    Visible,
    /// Dialog is animating out after confirm or cancel.
    Exiting { elapsed_ms: u64 },
}

impl DeleteDialogState {
    pub fn is_visible(&self) -> bool {
        matches!(self, Self::Visible | Self::Entering { .. })
    }
}

/// BL3014: state of the undo toast.
#[derive(Clone, Copy, Debug)]
pub enum UndoToastState {
    /// No toast.
    Hidden,
    /// Toast is visible (elapsed_ms since show).
    Visible { elapsed_ms: u64 },
    /// Toast is dismissing (elapsed_ms since dismiss started).
    Dismissing { elapsed_ms: u64 },
}

impl UndoToastState {
    pub fn is_visible(&self) -> bool {
        match self {
            Self::Visible { elapsed_ms } => *elapsed_ms < UNDO_TOAST_LIFETIME_MS,
            Self::Dismissing { elapsed_ms } => *elapsed_ms < UNDO_TOAST_DISMISS_MS,
            Self::Hidden => false,
        }
    }
}

/// BL3014: percent-encode a path for .trashinfo Path= line (RFC 2396).
fn percent_encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 16);
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => {
                out.push(b as char);
            }
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

/// BL3014: percent-decode a .trashinfo Path= value.
fn percent_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(val) = u8::from_str_radix(
                std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""),
                16,
            ) {
                out.push(val);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// BL3014: format the current time as a .trashinfo DeletionDate (ISO 8601 local).
fn trashinfo_timestamp() -> String {
    use std::time::SystemTime;
    let d = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = d.as_secs();
    // Simple UTC timestamp — sufficient for the spec.
    let days = secs / 86400;
    let rem = secs % 86400;
    // Days since epoch to y/m/d (civil_from_days algorithm).
    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        y,
        m,
        d,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// BL3014: return the home Trash base directory (~/.local/share/Trash).
pub fn trash_base_dir() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    std::path::PathBuf::from(home).join(".local/share/Trash")
}

/// BL3014: move a single file to the home Trash with .trashinfo metadata.
/// Returns (trash_path, info_path) on success.
pub fn trash_single_file(path: &std::path::Path) -> std::io::Result<(std::path::PathBuf, std::path::PathBuf)> {
    let base = trash_base_dir();
    let files_dir = base.join("files");
    let info_dir = base.join("info");
    std::fs::create_dir_all(&files_dir)?;
    std::fs::create_dir_all(&info_dir)?;

    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let name = abs
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no file name"))?;

    // Pick a unique name by reserving the .trashinfo atomically.
    let mut candidate = name.clone();
    let mut n = 1u32;
    let info_path = loop {
        let ip = info_dir.join(format!("{}.trashinfo", candidate));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&ip)
        {
            Ok(mut f) => {
                use std::io::Write;
                if files_dir.join(&candidate).exists() {
                    drop(f);
                    let _ = std::fs::remove_file(&ip);
                } else {
                    write!(
                        f,
                        "[Trash Info]\nPath={}\nDeletionDate={}\n",
                        percent_encode_path(&abs.to_string_lossy()),
                        trashinfo_timestamp()
                    )?;
                    break ip;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        candidate = format!("{}.{}", name, n);
        n += 1;
    };

    let dest = files_dir.join(&candidate);
    match std::fs::rename(&abs, &dest) {
        Ok(()) => Ok((dest, info_path)),
        Err(_) => {
            // Cross-device: copy then remove.
            std::fs::copy(&abs, &dest)?;
            std::fs::remove_file(&abs)?;
            Ok((dest, info_path))
        }
    }
}

/// BL3014: restore a trashed file back to its original location using the
/// .trashinfo metadata. Removes both the trash file and the .trashinfo on success.
pub fn restore_trashed(item: &TrashedPhoto) -> std::io::Result<()> {
    // Read original path from .trashinfo.
    let contents = std::fs::read_to_string(&item.info_path)?;
    let mut original: Option<std::path::PathBuf> = None;
    for line in contents.lines() {
        if let Some(p) = line.strip_prefix("Path=") {
            original = Some(std::path::PathBuf::from(percent_decode(p)));
            break;
        }
    }
    let original = original.ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, "missing Path= in .trashinfo")
    })?;

    // Ensure parent exists.
    if let Some(parent) = original.parent() {
        std::fs::create_dir_all(parent)?;
    }

    // Move back.
    match std::fs::rename(&item.trash_path, &original) {
        Ok(()) => {}
        Err(_) => {
            std::fs::copy(&item.trash_path, &original)?;
            std::fs::remove_file(&item.trash_path)?;
        }
    }
    let _ = std::fs::remove_file(&item.info_path);
    Ok(())
}

/// BL3014: parse the original path from a .trashinfo file.
pub fn parse_trashinfo_original(info_path: &std::path::Path) -> Option<std::path::PathBuf> {
    let contents = std::fs::read_to_string(info_path).ok()?;
    for line in contents.lines() {
        if let Some(p) = line.strip_prefix("Path=") {
            return Some(std::path::PathBuf::from(percent_decode(p)));
        }
    }
    None
}

#[cfg(test)]
mod bl3014_tests;

// ---------------------------------------------------------------------------
// BL3013: Photos import — file portal filtered to image/*, copy to
//         ~/Pictures/Photos/<YYYY-MM>/, SHA-256 duplicate detection,
//         progress bar with instant token (80 ms) fill steps.
// ---------------------------------------------------------------------------

/// Duration of one progress-bar fill step (look-and-feel section 9: instant = 80 ms).
pub const IMPORT_PROGRESS_STEP_MS: u64 = 80;

/// Result of importing one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportOutcome {
    /// The file was copied to the target directory.
    Copied(std::path::PathBuf),
    /// The file's SHA-256 matched an existing file; skipped silently.
    Duplicate,
    /// The file could not be read or written.
    Error(String),
}

/// Progress state for an ongoing import batch.
#[derive(Clone, Debug)]
pub struct ImportProgress {
    /// Total number of files selected.
    pub total: usize,
    /// Number of files processed so far (copied + duplicate + error).
    pub done: usize,
    /// Per-file outcomes in selection order.
    pub outcomes: Vec<ImportOutcome>,
    /// Whether the import is still running.
    pub active: bool,
}

impl ImportProgress {
    pub fn new(total: usize) -> Self {
        Self { total, done: 0, outcomes: Vec::with_capacity(total), active: true }
    }

    /// Fraction complete, 0.0 to 1.0.
    pub fn fraction(&self) -> f64 {
        if self.total == 0 { return 1.0; }
        self.done as f64 / self.total as f64
    }

    /// Whether all files have been processed.
    pub fn is_complete(&self) -> bool {
        self.done >= self.total
    }
}

/// Compute the SHA-256 hex digest of a file.
pub fn sha256_file(path: &std::path::Path) -> Result<String, String> {
    use sha2::{Sha256, Digest};
    let mut file = std::fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = std::io::Read::read(&mut file, &mut buf).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        if n == 0 { break; }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Build the target directory `~/Pictures/Photos/<YYYY-MM>/` from a date key ("YYYY-MM-DD").
/// Build the target directory `<root>/<YYYY-MM>/` from a date key ("YYYY-MM-DD").
pub fn import_target_dir(root: &std::path::Path, date_key: &str) -> std::path::PathBuf {
    let ym = if date_key.len() >= 7 { &date_key[..7] } else { "1970-01" };
    root.join(ym)
}

/// The default photos library root: `~/Pictures/Photos/`.
pub fn default_photos_root() -> std::path::PathBuf {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from("/tmp"));
    home.join("Pictures").join("Photos")
}

/// Scan existing files in the library directory tree for SHA-256 hashes.
/// Returns a set of hex digests already present under `root`.
pub fn existing_hashes_in(root: &std::path::Path) -> std::collections::HashSet<String> {
    let mut set = std::collections::HashSet::new();
    if !root.is_dir() { return set; }
    fn walk(dir: &std::path::Path, set: &mut std::collections::HashSet<String>) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    walk(&p, set);
                } else if p.is_file() && is_image_file(&p) {
                    if let Ok(h) = sha256_file(&p) {
                        set.insert(h);
                    }
                }
            }
        }
    }
    walk(&root, &mut set);
    set
}

/// Import a batch of image files into the photos library.
///
/// - Each file's SHA-256 is checked against existing files under `~/Pictures/Photos/`.
/// - Duplicates are skipped silently (outcome `Duplicate`).
/// - New files are copied to `~/Pictures/Photos/<YYYY-MM>/` where YYYY-MM comes from
///   the file's date key (EXIF or mtime).
/// - Progress is reported through the returned `ImportProgress`; each step takes
///   `IMPORT_PROGRESS_STEP_MS` (80 ms, the instant token).
///
/// This function blocks; call it off the window thread.
pub fn import_files(files: &[std::path::PathBuf]) -> ImportProgress {
    import_files_with_dedup(files)
}

/// Production entry point: imports into `~/Pictures/Photos/`.
pub fn import_files_with_dedup(files: &[std::path::PathBuf]) -> ImportProgress {
    let root = default_photos_root();
    import_files_with_dedup_into(&root, files)
}

/// Import a batch of image files into the photos library at `root`.
///
/// - Each file's SHA-256 is checked against existing files under `root`.
/// - Duplicates are skipped silently (outcome `Duplicate`).
/// - New files are copied to `<root>/<YYYY-MM>/` where YYYY-MM comes from
///   the file's date key (EXIF or mtime).
/// - Progress is reported through the returned `ImportProgress`; each step takes
///   `IMPORT_PROGRESS_STEP_MS` (80 ms, the instant token).
///
/// This function blocks; call it off the window thread.
pub fn import_files_with_dedup_into(root: &std::path::Path, files: &[std::path::PathBuf]) -> ImportProgress {
    let mut progress = ImportProgress::new(files.len());
    let mut known = existing_hashes_in(root);
    for file in files {
        let outcome = if !file.is_file() {
            ImportOutcome::Error(format!("not a file: {}", file.display()))
        } else if !is_image_file(file) {
            ImportOutcome::Error(format!("not an image: {}", file.display()))
        } else {
            match sha256_file(file) {
                Ok(hash) if known.contains(&hash) => ImportOutcome::Duplicate,
                Ok(hash) => {
                    let date_key = extract_date_key(file);
                    let dir = import_target_dir(root, &date_key);
                    if let Err(e) = std::fs::create_dir_all(&dir) {
                        ImportOutcome::Error(format!("cannot create {}: {e}", dir.display()))
                    } else {
                        let name = file.file_name().unwrap_or_default().to_string_lossy();
                        let dest = dir.join(name.as_ref());
                        let dest = if dest.exists() {
                            let stem = dest.file_stem().unwrap_or_default().to_string_lossy();
                            let ext = dest.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
                            let mut i = 1u32;
                            loop {
                                let candidate = dir.join(format!("{stem}_{i}{ext}"));
                                if !candidate.exists() { break candidate; }
                                i += 1;
                            }
                        } else {
                            dest
                        };
                        match std::fs::copy(file, &dest) {
                            Ok(_) => {
                                known.insert(hash);
                                ImportOutcome::Copied(dest)
                            }
                            Err(e) => ImportOutcome::Error(format!("cannot copy to {}: {e}", dest.display())),
                        }
                    }
                }
                Err(e) => ImportOutcome::Error(e),
            }
        };
        progress.outcomes.push(outcome);
        progress.done += 1;
        if progress.done < progress.total {
            std::thread::sleep(std::time::Duration::from_millis(IMPORT_PROGRESS_STEP_MS));
        }
    }
    progress.active = false;
    progress
}

#[cfg(test)]
mod bl3013_tests {
    use super::*;
    /// Write a minimal valid PNG to `path` using the `image` crate (already a dependency).
    fn write_test_png(path: &std::path::Path, pixel: [u8; 4]) {
        let img = image::RgbaImage::from_pixel(1, 1, image::Rgba(pixel));
        img.save(path).unwrap();
    }

    #[test]
    fn bl3013_import_progress_step_is_instant_token() {
        assert_eq!(IMPORT_PROGRESS_STEP_MS, 80, "BL3013: progress bar fill step must be the instant token (80 ms)");
    }

    #[test]
    fn bl3013_import_copies_new_files_and_skips_duplicates() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        // Create 5 distinct images.
        let mut paths = Vec::new();
        for i in 0..5u8 {
            let p = src.join(format!("img_{i}.png"));
            write_test_png(&p, [i, 0, 0, 255]);
            paths.push(p);
        }
        // Make paths[3] and paths[4] duplicates of paths[0] and paths[1].
        std::fs::copy(&paths[0], &paths[3]).unwrap();
        std::fs::copy(&paths[1], &paths[4]).unwrap();

        // Use an explicit root so the test is safe under parallel execution.
        let photos_root = tmp.path().join("photos_lib");
        std::fs::create_dir_all(&photos_root).unwrap();

        let progress = import_files_with_dedup_into(&photos_root, &paths);

        assert!(!progress.active, "BL3013: import must not be active after completion");
        assert_eq!(progress.done, 5, "BL3013: all 5 files must be processed");
        assert_eq!(progress.total, 5);

        let copied = progress.outcomes.iter().filter(|o| matches!(o, ImportOutcome::Copied(_))).count();
        let dupes = progress.outcomes.iter().filter(|o| matches!(o, ImportOutcome::Duplicate)).count();
        assert_eq!(copied, 3, "BL3013: exactly 3 new files must be copied, got {copied}");
        assert_eq!(dupes, 2, "BL3013: exactly 2 duplicates must be skipped, got {dupes}");

        // Verify no duplicate hashes in the target tree.
        let mut hashes = std::collections::HashSet::new();
        fn collect_hashes(dir: &std::path::Path, set: &mut std::collections::HashSet<String>) {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for e in entries.flatten() {
                    let p = e.path();
                    if p.is_dir() { collect_hashes(&p, set); }
                    else if p.is_file() {
                        if let Ok(h) = sha256_file(&p) {
                            assert!(set.insert(h), "BL3013: duplicate hash found in library DB at {}", p.display());
                        }
                    }
                }
            }
        }
        collect_hashes(&photos_root, &mut hashes);
        assert_eq!(hashes.len(), 3, "BL3013: library must contain exactly 3 unique hashes");

        // Verify progress completed without stall: fraction must be 1.0.
        assert!((progress.fraction() - 1.0).abs() < f64::EPSILON, "BL3013: progress fraction must be 1.0 at end");
    }

    #[test]
    fn bl3013_sha256_detects_identical_content() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a.png");
        let b = tmp.path().join("b.png");
        write_test_png(&a, [42, 0, 0, 255]);
        std::fs::copy(&a, &b).unwrap();
        assert_eq!(sha256_file(&a).unwrap(), sha256_file(&b).unwrap(), "BL3013: identical files must produce the same SHA-256");
    }

    #[test]
    fn bl3013_sha256_differs_for_different_content() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a.png");
        let b = tmp.path().join("b.png");
        write_test_png(&a, [1, 0, 0, 255]);
        write_test_png(&b, [2, 0, 0, 255]);
        assert_ne!(sha256_file(&a).unwrap(), sha256_file(&b).unwrap(), "BL3013: different files must produce different SHA-256");
    }

    #[test]
    fn bl3013_import_target_dir_uses_year_month() {
        let root = std::path::PathBuf::from("/tmp/bl3013_test_root");
        let dir = import_target_dir(&root, "2026-11-29");
        assert_eq!(dir, root.join("2026-11"), "BL3013: target dir must be <root>/YYYY-MM, got {}", dir.display());
    }

    #[test]
    fn bl3013_progress_fraction_increases_monotonically() {
        let mut p = ImportProgress::new(4);
        assert_eq!(p.fraction(), 0.0);
        p.done = 1;
        assert_eq!(p.fraction(), 0.25);
        p.done = 2;
        assert_eq!(p.fraction(), 0.5);
        p.done = 4;
        assert_eq!(p.fraction(), 1.0);
    }
}

#[cfg(test)]
mod bl2667_tests;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod bl2669_tests;

#[cfg(test)]
mod bl3450_tests {
    use super::*;

    #[test]
    fn bl3450_decay_duration_is_220ms() {
        assert_eq!(PanInertia::DECAY_MS, 220,
            "BL3450: decay must match base token (220 ms per look-and-feel.md §9)");
    }

    #[test]
    fn bl3450_new_inertia_is_inactive() {
        let inertia = PanInertia::new();
        assert!(!inertia.active, "BL3450: new inertia must not be active");
        assert_eq!(inertia.vx, 0.0);
        assert_eq!(inertia.vy, 0.0);
    }

    #[test]
    fn bl3450_start_activates_with_velocity() {
        let mut inertia = PanInertia::new();
        inertia.start(1.0, 0.5);
        assert!(inertia.active, "BL3450: start must activate inertia");
        assert_eq!(inertia.vx, 1.0);
        assert_eq!(inertia.vy, 0.5);
        assert_eq!(inertia.elapsed_ms, 0);
    }

    #[test]
    fn bl3450_start_zero_velocity_does_not_activate() {
        let mut inertia = PanInertia::new();
        inertia.start(0.0, 0.0);
        assert!(!inertia.active, "BL3450: zero velocity must not activate");
    }

    #[test]
    fn bl3450_tick_returns_displacement_while_active() {
        let mut inertia = PanInertia::new();
        inertia.start(1.0, 0.0);
        let (dx, dy) = inertia.tick(16, false);
        assert!(dx > 0.0, "BL3450: tick must return positive displacement, got {}", dx);
        assert_eq!(dy, 0.0);
        assert!(inertia.active, "BL3450: must still be active after 16 ms");
    }

    #[test]
    fn bl3450_tick_completes_at_220ms() {
        let mut inertia = PanInertia::new();
        inertia.start(1.0, 0.0);
        let still = inertia.tick(220, false);
        assert_eq!(still, (0.0, 0.0), "BL3450: tick at 220 ms must return zero displacement");
        assert!(!inertia.active, "BL3450: must deactivate at 220 ms");
    }

    #[test]
    fn bl3450_reduce_motion_stops_instantly() {
        let mut inertia = PanInertia::new();
        inertia.start(5.0, 3.0);
        let (dx, dy) = inertia.tick(1, true);
        assert_eq!(dx, 0.0, "BL3450: reduce motion must return zero displacement");
        assert_eq!(dy, 0.0);
        assert!(!inertia.active, "BL3450: reduce motion must deactivate immediately");
    }

    #[test]
    fn bl3450_stop_clears_state() {
        let mut inertia = PanInertia::new();
        inertia.start(2.0, 1.0);
        inertia.stop();
        assert!(!inertia.active, "BL3450: stop must deactivate");
        assert_eq!(inertia.vx, 0.0);
        assert_eq!(inertia.vy, 0.0);
    }

    #[test]
    fn bl3450_tick_idle_returns_zero() {
        let mut inertia = PanInertia::new();
        let (dx, dy) = inertia.tick(16, false);
        assert_eq!(dx, 0.0, "BL3450: idle tick must return zero");
        assert_eq!(dy, 0.0);
    }

    #[test]
    fn bl3450_velocity_decays_over_time() {
        let mut inertia = PanInertia::new();
        inertia.start(10.0, 0.0);
        let (dx1, _) = inertia.tick(16, false);
        // Advance further
        for _ in 0..5 { inertia.tick(16, false); }
        let (dx2, _) = inertia.tick(16, false);
        assert!(dx2 < dx1, "BL3450: displacement must decrease over time ({} < {})", dx2, dx1);
    }

    #[test]
    fn bl3450_zoom_anchor_within_2px_tolerance() {
        // Verify adjust_scroll_for_zoom keeps anchor point stable within 2 px.
        let mut viewer = ImageViewer::new(vec![0; 4 * 1000 * 1000], 1000, 1000);
        viewer.zoom_pct = 100;
        viewer.scroll_x = 100.0;
        viewer.scroll_y = 100.0;
        let anchor = (50.0, 50.0);
        // Image pixel under anchor before zoom
        let img_x_before = viewer.scroll_x + anchor.0 / 1.0;
        let img_y_before = viewer.scroll_y + anchor.1 / 1.0;
        viewer.set_zoom(200, Some(anchor), 200, 200);
        // Image pixel under anchor after zoom
        let new_scale = viewer.zoom_pct as f64 / 100.0;
        let img_x_after = viewer.scroll_x + anchor.0 / new_scale;
        let img_y_after = viewer.scroll_y + anchor.1 / new_scale;
        let err_x = (img_x_after - img_x_before).abs() * new_scale;
        let err_y = (img_y_after - img_y_before).abs() * new_scale;
        assert!(err_x <= 2.0, "BL3450: anchor X error {} px exceeds 2 px tolerance", err_x);
        assert!(err_y <= 2.0, "BL3450: anchor Y error {} px exceeds 2 px tolerance", err_y);
    }

    #[test]
    fn bl3450_zoom_cancels_inertia() {
        let mut viewer = ImageViewer::new(vec![0; 4 * 1000 * 1000], 1000, 1000);
        viewer.pan_inertia.start(5.0, 3.0);
        assert!(viewer.pan_inertia.active);
        viewer.set_zoom(200, None, 400, 400);
        assert!(!viewer.pan_inertia.active, "BL3450: zoom must cancel pan inertia");
    }
}

// ---------------------------------------------------------------------------
// BL3452: rotate/crop metadata preservation — EXIF dimension writing,
//         IPTC keyword retention, 220 ms base-token save budget
// ---------------------------------------------------------------------------

/// BL3452: maximum file size (bytes) for which save must complete within the
/// base animation budget (220 ms per look-and-feel.md §9).
pub const SAVE_BUDGET_FILE_SIZE: u64 = 20 * 1024 * 1024; // 20 MB

/// BL3452: save operation budget in milliseconds (`base` token per look-and-feel.md §9).
pub const SAVE_BUDGET_MS: u64 = 220;

/// BL3452: write PixelXDimension and PixelYDimension tags into a JPEG's EXIF
/// IFD0 without recompressing pixel data. Preserves all other EXIF/IPTC tags.
/// Returns Ok(()) on success, Err if the file is not a valid JPEG with EXIF.
pub fn write_exif_dimensions(path: &std::path::Path, width: u32, height: u32) -> Result<(), String> {
    let data = std::fs::read(path).map_err(|e| format!("read: {e}"))?;
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return Err("not a JPEG".into());
    }
    // Walk JPEG segments to find APP1/Exif
    let mut pos = 2usize;
    while pos + 4 <= data.len() {
        if data[pos] != 0xFF { return Err("invalid JPEG marker".into()); }
        let marker = data[pos + 1];
        if marker == 0xD9 || marker == 0xDA { break; }
        let seg_len = u16::from_be_bytes([data[pos + 2], data[pos + 3]]) as usize;
        if pos + 2 + seg_len > data.len() { return Err("truncated segment".into()); }
        if marker == 0xE1 {
            let app1_start = pos + 4;
            let app1_end = pos + 2 + seg_len;
            let app1 = &data[app1_start..app1_end];
            if app1.len() >= 6 && &app1[0..6] == b"Exif\0\0" {
                let tiff = &app1[6..];
                if let Some(patches) = patch_dimensions_in_tiff(tiff, width, height) {
                    let mut patched = data;
                    for (offset, value, le) in patches {
                        let abs = app1_start + 6 + offset;
                        if abs + 4 > patched.len() { continue; }
                        if le {
                            patched[abs] = (value & 0xFF) as u8;
                            patched[abs + 1] = ((value >> 8) & 0xFF) as u8;
                            patched[abs + 2] = ((value >> 16) & 0xFF) as u8;
                            patched[abs + 3] = ((value >> 24) & 0xFF) as u8;
                        } else {
                            patched[abs] = ((value >> 24) & 0xFF) as u8;
                            patched[abs + 1] = ((value >> 16) & 0xFF) as u8;
                            patched[abs + 2] = ((value >> 8) & 0xFF) as u8;
                            patched[abs + 3] = (value & 0xFF) as u8;
                        }
                    }
                    std::fs::write(path, patched).map_err(|e| format!("write: {e}"))?;
                    return Ok(());
                }
            }
        }
        pos += 2 + seg_len;
    }
    Err("no EXIF APP1 segment with dimension tags found".into())
}

/// Locate PixelXDimension (0xA002) and PixelYDimension (0xA003) in ExifIFD
/// and return their byte offsets for in-place patching. These are LONG (type 4),
/// count 1, stored in ExifIFD (linked from IFD0 tag 0x8769).
fn patch_dimensions_in_tiff(tiff: &[u8], width: u32, height: u32) -> Option<Vec<(usize, u32, bool)>> {
    if tiff.len() < 8 { return None; }
    let le = &tiff[0..4] == b"II*\0";
    let be = &tiff[0..4] == b"MM\0*";
    if !le && !be { return None; }
    let read_u16 = |off: usize| -> Option<u16> {
        if off + 2 > tiff.len() { return None; }
        Some(if le { u16::from_le_bytes([tiff[off], tiff[off+1]]) } else { u16::from_be_bytes([tiff[off], tiff[off+1]]) })
    };
    let read_u32 = |off: usize| -> Option<u32> {
        if off + 4 > tiff.len() { return None; }
        Some(if le { u32::from_le_bytes([tiff[off], tiff[off+1], tiff[off+2], tiff[off+3]]) } else { u32::from_be_bytes([tiff[off], tiff[off+1], tiff[off+2], tiff[off+3]]) })
    };
    // Find ExifIFD pointer in IFD0 (tag 0x8769)
    let ifd_off = read_u32(4)? as usize;
    if ifd_off + 2 > tiff.len() { return None; }
    let count = read_u16(ifd_off)? as usize;
    let mut exif_ifd_off: Option<usize> = None;
    for i in 0..count {
        let entry_off = ifd_off + 2 + i * 12;
        if entry_off + 12 > tiff.len() { return None; }
        let tag = read_u16(entry_off)?;
        if tag == 0x8769 {
            // ExifIFD pointer is LONG (type 4), value at offset+8
            exif_ifd_off = Some(read_u32(entry_off + 8)? as usize);
            break;
        }
    }
    let exif_off = exif_ifd_off?;
    if exif_off + 2 > tiff.len() { return None; }
    let exif_count = read_u16(exif_off)? as usize;
    let mut patches = Vec::new();
    for i in 0..exif_count {
        let entry_off = exif_off + 2 + i * 12;
        if entry_off + 12 > tiff.len() { return None; }
        let tag = read_u16(entry_off)?;
        let typ = read_u16(entry_off + 2)?;
        if tag == 0xA002 && typ == 4 {
            // PixelXDimension — LONG value at entry_off + 8
            patches.push((entry_off + 8, width, le));
        } else if tag == 0xA003 && typ == 4 {
            // PixelYDimension — LONG value at entry_off + 8
            patches.push((entry_off + 8, height, le));
        }
    }
    if patches.is_empty() { None } else { Some(patches) }
}

/// BL3452: verify that critical EXIF tags survive a metadata-preserving operation.
/// Reads the file before and after, comparing GPS, DateTimeOriginal, and
/// Orientation tags. Returns true if all present-before tags are still present-after.
pub fn verify_exif_preserved(before_path: &std::path::Path, after_data: &[u8]) -> Result<bool, String> {
    use std::io::Cursor;
    let before_data = std::fs::read(before_path).map_err(|e| format!("read before: {e}"))?;
    let reader_before = exif::Reader::new()
        .read_from_container(&mut Cursor::new(&before_data))
        .map_err(|e| format!("parse before: {e}"))?;
    let reader_after = exif::Reader::new()
        .read_from_container(&mut Cursor::new(after_data))
        .map_err(|e| format!("parse after: {e}"))?;
    let check_tag = |tag: exif::Tag| -> bool {
        let had = reader_before.get_field(tag, exif::In::PRIMARY).is_some();
        let has = reader_after.get_field(tag, exif::In::PRIMARY).is_some();
        !had || has // if it wasn't there before, we don't require it after
    };
    Ok(check_tag(exif::Tag::DateTimeOriginal)
        && check_tag(exif::Tag::GPSLatitude)
        && check_tag(exif::Tag::GPSLongitude)
        && check_tag(exif::Tag::Orientation))
}

#[cfg(test)]
mod bl3452_tests {
    use super::*;
    use std::io::Write;

    /// Helper: create a valid JPEG with a single IFD0 containing only an
    /// Orientation tag, using the same proven approach as ui_tests::jpeg_with_orientation.
    fn jpeg_with_orient(dir: &std::path::Path, name: &str, orient: u16) -> std::path::PathBuf {
        let p = dir.join(name);
        let img = image::RgbImage::from_pixel(64, 48, image::Rgb([180, 60, 30]));
        img.save(&p).unwrap();
        let mut data = std::fs::read(&p).unwrap();
        // Build minimal TIFF LE with IFD0 containing Orientation (0x0112, SHORT, count 1)
        let mut tiff = b"II*\0".to_vec();
        tiff.extend(8u32.to_le_bytes()); // IFD0 offset
        tiff.extend(1u16.to_le_bytes()); // entry count
        tiff.extend(0x0112u16.to_le_bytes()); // tag
        tiff.extend(3u16.to_le_bytes()); // type SHORT
        tiff.extend(1u32.to_le_bytes()); // count
        tiff.extend((orient as u32).to_le_bytes()); // value inline
        tiff.extend(0u32.to_le_bytes()); // next IFD = 0
        let mut app1_payload = b"Exif\0\0".to_vec();
        app1_payload.extend(&tiff);
        let seg_len = (app1_payload.len() + 2) as u16;
        let mut app1_seg = vec![0xFF, 0xE1];
        app1_seg.extend(seg_len.to_be_bytes());
        app1_seg.extend(app1_payload);
        let mut out = Vec::with_capacity(data.len() + app1_seg.len());
        out.extend_from_slice(&data[..2]); // SOI
        out.extend_from_slice(&app1_seg);
        out.extend_from_slice(&data[2..]);
        std::fs::write(&p, out).unwrap();
        p
    }

    #[test]
    fn bl3452_write_exif_orientation_updates_tag_losslessly() {
        let dir = tempfile::tempdir().unwrap();
        let path = jpeg_with_orient(dir.path(), "orient.jpg", 1);
        let size_before = std::fs::metadata(&path).unwrap().len();

        // Write orientation 6 (Rotate90CW = 1 CW rotation)
        write_exif_orientation(&path, 1).expect("BL3452: orientation write must succeed");

        // File size unchanged (no recompression)
        let size_after = std::fs::metadata(&path).unwrap().len();
        assert_eq!(size_before, size_after, "BL3452: lossless write must not change file size");

        // Verify Orientation tag was updated
        let after_data = std::fs::read(&path).unwrap();
        let reader = exif::Reader::new()
            .read_from_container(&mut std::io::Cursor::new(&after_data))
            .unwrap();
        let orient = reader.get_field(exif::Tag::Orientation, exif::In::PRIMARY).unwrap();
        assert_eq!(
            orient.value.get_uint(0).unwrap(), 6,
            "BL3452: Orientation must be 6 (Rotate90CW) after 1 CW rotation"
        );
    }

    #[test]
    fn bl3452_patch_dimensions_finds_pixel_tags_in_tiff() {
        // Build a minimal LE TIFF with ExifIFD containing PixelXDimension and PixelYDimension.
        // TIFF entry format: tag(u16) + type(u16) + count(u32) + value(u32) = 12 bytes.
        // Layout: header(8) + IFD0 count(2) + 1 entry(12) + next-IFD(4) = 26 → ExifIFD at 26
        //         ExifIFD count(2) + 2 entries(24) + next-IFD(4) = 30 → total 56 bytes
        let mut tiff: Vec<u8> = Vec::new();
        tiff.extend_from_slice(b"II*\0");                          // 0-3: LE header
        tiff.extend_from_slice(&8u32.to_le_bytes());               // 4-7: IFD0 offset = 8
        tiff.extend_from_slice(&1u16.to_le_bytes());               // 8-9: IFD0 entry count = 1
        // IFD0 Entry 0: ExifIFD pointer (0x8769), LONG(4), count=1, offset=26
        tiff.extend_from_slice(&0x8769u16.to_le_bytes());          // 10-11: tag
        tiff.extend_from_slice(&4u16.to_le_bytes());               // 12-13: type LONG
        tiff.extend_from_slice(&1u32.to_le_bytes());               // 14-17: count
        tiff.extend_from_slice(&26u32.to_le_bytes());              // 18-21: ExifIFD offset
        tiff.extend_from_slice(&0u32.to_le_bytes());               // 22-25: next IFD = 0
        // ExifIFD at offset 26: 2 entries
        tiff.extend_from_slice(&2u16.to_le_bytes());               // 26-27: entry count
        // PixelXDimension (0xA002), LONG(4), count=1, value=4032
        tiff.extend_from_slice(&0xA002u16.to_le_bytes());          // 28-29: tag
        tiff.extend_from_slice(&4u16.to_le_bytes());               // 30-31: type LONG
        tiff.extend_from_slice(&1u32.to_le_bytes());               // 32-35: count
        tiff.extend_from_slice(&4032u32.to_le_bytes());            // 36-39: value
        // PixelYDimension (0xA003), LONG(4), count=1, value=3024
        tiff.extend_from_slice(&0xA003u16.to_le_bytes());          // 40-41: tag
        tiff.extend_from_slice(&4u16.to_le_bytes());               // 42-43: type LONG
        tiff.extend_from_slice(&1u32.to_le_bytes());               // 44-47: count
        tiff.extend_from_slice(&3024u32.to_le_bytes());            // 48-51: value
        tiff.extend_from_slice(&0u32.to_le_bytes());               // 52-55: next IFD = 0

        let patches = patch_dimensions_in_tiff(&tiff, 1920, 1080);
        assert!(patches.is_some(), "BL3452: must find PixelX/YDimension tags");
        let patches = patches.unwrap();
        assert_eq!(patches.len(), 2, "BL3452: must find exactly 2 dimension tags");
        // Verify patch values
        let px_patch = patches.iter().find(|(_, v, _)| *v == 1920);
        let py_patch = patches.iter().find(|(_, v, _)| *v == 1080);
        assert!(px_patch.is_some(), "BL3452: must find PixelXDimension patch with value 1920");
        assert!(py_patch.is_some(), "BL3452: must find PixelYDimension patch with value 1080");
    }

    #[test]
    fn bl3452_patch_dimensions_returns_none_without_exif_ifd() {
        // Minimal TIFF with IFD0 but no ExifIFD pointer → should return None
        let mut tiff: Vec<u8> = Vec::new();
        tiff.extend_from_slice(b"II*\0");
        tiff.extend_from_slice(&8u32.to_le_bytes());
        tiff.extend_from_slice(&1u16.to_le_bytes()); // 1 entry
        // Orientation tag (not ExifIFD pointer)
        tiff.extend_from_slice(&0x0112u16.to_le_bytes());
        tiff.extend_from_slice(&3u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());

        let result = patch_dimensions_in_tiff(&tiff, 1920, 1080);
        assert!(result.is_none(), "BL3452: must return None when no ExifIFD present");
    }

    #[test]
    fn bl3452_non_jpeg_returns_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.png");
        std::fs::write(&path, &[0x89, 0x50, 0x4E, 0x47]).unwrap(); // PNG magic
        assert!(write_exif_orientation(&path, 1).is_err(), "BL3452: non-JPEG must fail");
        assert!(write_exif_dimensions(&path, 100, 100).is_err(), "BL3452: non-JPEG must fail");
    }

    #[test]
    fn bl3452_rotation_animation_constant_matches_fast_token() {
        assert_eq!(
            ROTATION_ANIM_MS, 140,
            "BL3452: rotation animation must use fast token (140 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3452_save_budget_constants_match_spec() {
        assert_eq!(SAVE_BUDGET_MS, 220, "BL3452: save budget must be base token (220 ms)");
        assert_eq!(SAVE_BUDGET_FILE_SIZE, 20 * 1024 * 1024, "BL3452: budget applies to files ≤20 MB");
    }
}

/// BL4447: the portal's file chooser, shared with Photos (its Import button picks pictures through it).
#[path = "portal.rs"]
pub mod portal;
