//! BL2869: Camera photo capture model.
//!
//! Shutter button 64×64 px with accent fill and 200 ms press animation.
//! JPEG quality 92; optional RAW/DNG capture. Files saved to
//! ~/Pictures/Camera/YYYY-MM-DD/IMG_YYYYMMDD_HHMMSS.{jpg,dng}.
//! Capture sound enabled by default with user toggle. Post-capture
//! thumbnail 80×80 px slides in for 3 s; tap opens viewer at that image.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Shutter button diameter in logical pixels.
pub const SHUTTER_BUTTON_SIZE_PX: u32 = 64;

/// Duration of the shutter press animation (ms).
/// look-and-feel §9 instant (viewer-camera.md names 200 ms; §9 wins)
pub const SHUTTER_PRESS_ANIMATION_MS: u64 = 80;

/// JPEG encoding quality (1–100).
pub const JPEG_QUALITY: u32 = 92;

/// Post-capture thumbnail size in logical pixels.
pub const THUMBNAIL_SIZE_PX: u32 = 80;

/// How long the thumbnail preview remains visible (seconds).
pub const THUMBNAIL_DISPLAY_SECS: u64 = 3;

/// Base directory name under ~/Pictures for camera captures.
pub const CAMERA_DIR_NAME: &str = "Camera";

/// Filename prefix for captured images.
pub const FILENAME_PREFIX: &str = "IMG_";

// ---------------------------------------------------------------------------
// Capture format
// ---------------------------------------------------------------------------

/// Image capture format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureFormat {
    /// JPEG at `JPEG_QUALITY`.
    Jpeg,
    /// RAW DNG (Digital Negative).
    RawDng,
}

impl CaptureFormat {
    /// File extension including the dot.
    pub fn extension(self) -> &'static str {
        match self {
            CaptureFormat::Jpeg => ".jpg",
            CaptureFormat::RawDng => ".dng",
        }
    }
}

impl Default for CaptureFormat {
    fn default() -> Self {
        CaptureFormat::Jpeg
    }
}

// ---------------------------------------------------------------------------
// Sound setting
// ---------------------------------------------------------------------------

/// Whether the capture shutter sound is enabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundSetting {
    enabled: bool,
}

impl SoundSetting {
    /// Create a new sound setting. Default is enabled.
    pub fn new(enabled: bool) -> Self {
        Self { enabled }
    }

    /// Whether the shutter sound should play on capture.
    pub fn is_enabled(self) -> bool {
        self.enabled
    }

    /// Toggle the sound on or off.
    pub fn toggle(&mut self) {
        self.enabled = !self.enabled;
    }

    /// Set the sound explicitly.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }
}

impl Default for SoundSetting {
    fn default() -> Self {
        Self { enabled: true }
    }
}

// ---------------------------------------------------------------------------
// File path generation
// ---------------------------------------------------------------------------

/// Generate the date-based subdirectory name: YYYY-MM-DD.
pub fn date_subdir(year: u32, month: u32, day: u32) -> String {
    format!("{:04}-{:02}-{:02}", year, month, day)
}

/// Generate the filename: IMG_YYYYMMDD_HHMMSS.ext
pub fn capture_filename(
    year: u32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    format: CaptureFormat,
) -> String {
    format!(
        "{}{:04}{:02}{:02}_{:02}{:02}{:02}{}",
        FILENAME_PREFIX,
        year,
        month,
        day,
        hour,
        minute,
        second,
        format.extension()
    )
}

/// Build the full capture path given a base directory (e.g. ~/Pictures)
/// and a timestamp broken into components.
///
/// Result: `<base>/Camera/YYYY-MM-DD/IMG_YYYYMMDD_HHMMSS.ext`
pub fn capture_path(
    base: &Path,
    year: u32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    format: CaptureFormat,
) -> PathBuf {
    base.join(CAMERA_DIR_NAME)
        .join(date_subdir(year, month, day))
        .join(capture_filename(year, month, day, hour, minute, second, format))
}

// ---------------------------------------------------------------------------
// Thumbnail preview state
// ---------------------------------------------------------------------------

/// State of the post-capture thumbnail overlay.
#[derive(Debug)]
pub struct ThumbnailPreview {
    /// Path to the captured image this thumbnail represents.
    pub image_path: PathBuf,
    /// When the thumbnail appeared on screen.
    pub shown_at: Instant,
    /// Whether the thumbnail is currently visible.
    pub visible: bool,
}

impl ThumbnailPreview {
    /// Create a new thumbnail preview starting now.
    pub fn new(image_path: PathBuf, now: Instant) -> Self {
        Self {
            image_path,
            shown_at: now,
            visible: true,
        }
    }

    /// Whether the thumbnail should still be displayed.
    pub fn is_visible(&self, now: Instant) -> bool {
        if !self.visible {
            return false;
        }
        let elapsed = now.duration_since(self.shown_at);
        elapsed < Duration::from_secs(THUMBNAIL_DISPLAY_SECS)
    }

    /// Dismiss the thumbnail (e.g. after timeout or manual tap).
    pub fn dismiss(&mut self) {
        self.visible = false;
    }

    /// Check whether a tap at (x, y) hits the thumbnail.
    /// The thumbnail is drawn at the bottom-left corner (16 px in; viewer-camera.md Part 2) of the preview area
    /// with dimensions THUMBNAIL_SIZE_PX × THUMBNAIL_SIZE_PX.
    /// `preview_width` and `preview_height` define the bounding box.
    pub fn hit_test(
        &self,
        x: f64,
        y: f64,
        _preview_width: f64,
        preview_height: f64,
        now: Instant,
    ) -> bool {
        if !self.is_visible(now) {
            return false;
        }
        let size = THUMBNAIL_SIZE_PX as f64;
        let margin = 16.0;
        let tx = margin;
        let ty = preview_height - size - margin;
        x >= tx && x < tx + size && y >= ty && y < ty + size
    }
}

// ---------------------------------------------------------------------------
// Shutter button geometry
// ---------------------------------------------------------------------------

/// Check whether a point hits the shutter button.
/// The button is centred horizontally at the bottom of the preview area.
pub fn shutter_button_hit(
    x: f64,
    y: f64,
    preview_width: f64,
    preview_height: f64,
) -> bool {
    let size = SHUTTER_BUTTON_SIZE_PX as f64;
    let cx = preview_width / 2.0;
    let cy = preview_height - size / 2.0 - 24.0; // 24 px margin from bottom
    let half = size / 2.0;
    let dx = x - cx;
    let dy = y - cy;
    dx * dx + dy * dy <= half * half
}

// ---------------------------------------------------------------------------
// BL2869 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2869_tests {
    use super::*;

    // -- Shutter button constants -------------------------------------------

    #[test]
    fn bl2869_shutter_button_size_is_64() {
        assert_eq!(
            SHUTTER_BUTTON_SIZE_PX, 64,
            "BL2869: shutter button must be 64×64 px"
        );
    }

    #[test]
    fn bl2869_shutter_press_animation_is_80ms() {
        assert_eq!(
            SHUTTER_PRESS_ANIMATION_MS, 80,
            "BL2869: shutter press animation is the §9 instant, 80 ms"
        );
    }

    // -- JPEG quality -------------------------------------------------------

    #[test]
    fn bl2869_jpeg_quality_is_92() {
        assert_eq!(
            JPEG_QUALITY, 92,
            "BL2869: JPEG quality must be 92"
        );
    }

    // -- File path generation -----------------------------------------------

    #[test]
    fn bl2869_date_subdir_format() {
        assert_eq!(date_subdir(2026, 11, 30), "2026-11-30");
        assert_eq!(date_subdir(2026, 1, 5), "2026-01-05");
    }

    #[test]
    fn bl2869_capture_filename_jpeg() {
        let name = capture_filename(2026, 11, 30, 14, 30, 45, CaptureFormat::Jpeg);
        assert_eq!(name, "IMG_20261130_143045.jpg");
    }

    #[test]
    fn bl2869_capture_filename_raw_dng() {
        let name = capture_filename(2026, 3, 1, 9, 5, 0, CaptureFormat::RawDng);
        assert_eq!(name, "IMG_20260301_090500.dng");
    }

    #[test]
    fn bl2869_capture_path_structure() {
        let base = Path::new("/home/user/Pictures");
        let path = capture_path(base, 2026, 11, 30, 14, 30, 45, CaptureFormat::Jpeg);
        assert_eq!(
            path,
            PathBuf::from("/home/user/Pictures/Camera/2026-11-30/IMG_20261130_143045.jpg")
        );
    }

    #[test]
    fn bl2869_capture_path_starts_with_base() {
        let base = Path::new("/data/photos");
        let path = capture_path(base, 2026, 6, 15, 10, 0, 0, CaptureFormat::Jpeg);
        assert!(
            path.starts_with(base),
            "BL2869: capture path must start with base directory"
        );
    }

    #[test]
    fn bl2869_capture_path_contains_camera_dir() {
        let base = Path::new("/home/user/Pictures");
        let path = capture_path(base, 2026, 1, 1, 0, 0, 0, CaptureFormat::Jpeg);
        let path_str = path.to_string_lossy();
        assert!(
            path_str.contains("/Camera/"),
            "BL2869: path must contain /Camera/ subdirectory"
        );
    }

    // -- Sound setting ------------------------------------------------------

    #[test]
    fn bl2869_sound_default_is_enabled() {
        let s = SoundSetting::default();
        assert!(s.is_enabled(), "BL2869: capture sound must be enabled by default");
    }

    #[test]
    fn bl2869_sound_toggle_disables() {
        let mut s = SoundSetting::default();
        s.toggle();
        assert!(!s.is_enabled(), "BL2869: toggling must disable sound");
    }

    #[test]
    fn bl2869_sound_toggle_re_enables() {
        let mut s = SoundSetting::default();
        s.toggle();
        s.toggle();
        assert!(s.is_enabled(), "BL2869: double toggle must re-enable sound");
    }

    #[test]
    fn bl2869_sound_set_enabled_explicit() {
        let mut s = SoundSetting::default();
        s.set_enabled(false);
        assert!(!s.is_enabled());
        s.set_enabled(true);
        assert!(s.is_enabled());
    }

    // -- Thumbnail preview --------------------------------------------------

    #[test]
    fn bl2869_thumbnail_size_is_80() {
        assert_eq!(
            THUMBNAIL_SIZE_PX, 80,
            "BL2869: thumbnail must be 80×80 px"
        );
    }

    #[test]
    fn bl2869_thumbnail_display_duration_is_3s() {
        assert_eq!(
            THUMBNAIL_DISPLAY_SECS, 3,
            "BL2869: thumbnail must display for 3 seconds"
        );
    }

    #[test]
    fn bl2869_thumbnail_visible_within_3s() {
        let now = Instant::now();
        let thumb = ThumbnailPreview::new(PathBuf::from("/tmp/test.jpg"), now);
        assert!(thumb.is_visible(now));
        assert!(thumb.is_visible(now + Duration::from_secs(2)));
    }

    #[test]
    fn bl2869_thumbnail_hidden_after_3s() {
        let now = Instant::now();
        let thumb = ThumbnailPreview::new(PathBuf::from("/tmp/test.jpg"), now);
        assert!(
            !thumb.is_visible(now + Duration::from_secs(4)),
            "BL2869: thumbnail must be hidden after 3 s"
        );
    }

    #[test]
    fn bl2869_thumbnail_dismiss_hides_immediately() {
        let now = Instant::now();
        let mut thumb = ThumbnailPreview::new(PathBuf::from("/tmp/test.jpg"), now);
        thumb.dismiss();
        assert!(
            !thumb.is_visible(now),
            "BL2869: dismissed thumbnail must not be visible"
        );
    }

    #[test]
    fn bl2869_thumbnail_hit_test_inside() {
        let now = Instant::now();
        let thumb = ThumbnailPreview::new(PathBuf::from("/tmp/test.jpg"), now);
        // Thumbnail at bottom-right: (800 - 80 - 16, 600 - 80 - 16) = (704, 504)
        // Centre of thumbnail: (744, 544)
        assert!(
            thumb.hit_test(56.0, 544.0, 800.0, 600.0, now),
            "BL2869: centre of thumbnail must register hit"
        );
    }

    #[test]
    fn bl2869_thumbnail_hit_test_outside() {
        let now = Instant::now();
        let thumb = ThumbnailPreview::new(PathBuf::from("/tmp/test.jpg"), now);
        assert!(
            !thumb.hit_test(0.0, 0.0, 800.0, 600.0, now),
            "BL2869: top-left corner must not hit thumbnail"
        );
    }

    #[test]
    fn bl2869_thumbnail_hit_test_after_timeout() {
        let now = Instant::now();
        let thumb = ThumbnailPreview::new(PathBuf::from("/tmp/test.jpg"), now);
        let later = now + Duration::from_secs(5);
        assert!(
            !thumb.hit_test(56.0, 544.0, 800.0, 600.0, later),
            "BL2869: expired thumbnail must not register hit"
        );
    }

    // -- Shutter button hit test --------------------------------------------

    #[test]
    fn bl2869_shutter_button_hit_centre() {
        // Button centred at (400, 600 - 32 - 32) = (400, 536)
        assert!(
            shutter_button_hit(400.0, 544.0, 800.0, 600.0),
            "BL2869: centre of shutter button must register hit"
        );
    }

    #[test]
    fn bl2869_shutter_button_hit_edge() {
        // Edge of circle: radius = 32, so (400+31, 536) should hit
        assert!(
            shutter_button_hit(431.0, 544.0, 800.0, 600.0),
            "BL2869: near-edge of shutter button must register hit"
        );
    }

    #[test]
    fn bl2869_shutter_button_miss_outside() {
        assert!(
            !shutter_button_hit(0.0, 0.0, 800.0, 600.0),
            "BL2869: top-left must not hit shutter button"
        );
    }

    // -- Capture format -----------------------------------------------------

    #[test]
    fn bl2869_jpeg_extension() {
        assert_eq!(CaptureFormat::Jpeg.extension(), ".jpg");
    }

    #[test]
    fn bl2869_raw_dng_extension() {
        assert_eq!(CaptureFormat::RawDng.extension(), ".dng");
    }

    #[test]
    fn bl2869_default_format_is_jpeg() {
        assert_eq!(CaptureFormat::default(), CaptureFormat::Jpeg);
    }

    // -- Constants sanity ---------------------------------------------------

    #[test]
    fn bl2869_camera_dir_name() {
        assert_eq!(CAMERA_DIR_NAME, "Camera");
    }

    #[test]
    fn bl2869_filename_prefix() {
        assert_eq!(FILENAME_PREFIX, "IMG_");
    }
}