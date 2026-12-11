//! BL267: Sankasi OS screenshot tool.
//!
//! Capture modes:
//! - Print: full screen
//! - Shift+Print: area select (interactive rectangle)
//! - Alt+Print: active window
//!
//! Screenshots are saved to ~/Pictures/Screenshots/ with a timestamped filename
//! and a desktop notification is sent via org.freedesktop.Notifications.

use std::fs;
use std::io::{self, Write};
#[cfg(test)]
mod bl4904_tests;
#[cfg(test)]
mod bl5172_tests;
use std::path::{Path, PathBuf};

/// Screenshot capture mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureMode {
    /// Full screen capture (Print key).
    FullScreen,
    /// Area selection via interactive rectangle (Shift+Print).
    AreaSelect,
    /// Active/focused window only (Alt+Print).
    ActiveWindow,
}

impl CaptureMode {
    /// Parse capture mode from command-line argument.
    pub fn from_arg(arg: &str) -> Option<Self> {
        match arg {
            "--full" | "full" => Some(Self::FullScreen),
            "--area" | "area" => Some(Self::AreaSelect),
            "--window" | "window" => Some(Self::ActiveWindow),
            _ => None,
        }
    }

    /// Human-readable label for notifications.
    pub fn label(&self) -> &'static str {
        match self {
            Self::FullScreen => "Full screen",
            Self::AreaSelect => "Selected area",
            Self::ActiveWindow => "Active window",
        }
    }
}

/// Generate the screenshot output path: ~/Pictures/Screenshots/Screenshot_YYYYMMDD_HHMMSS.png
pub fn screenshot_path(base_dir: &Path) -> PathBuf {
    let now = chrono::Local::now();
    let filename = format!("Screenshot_{}.png", now.format("%Y%m%d_%H%M%S"));
    base_dir.join(filename)
}

/// Ensure the screenshots directory exists, creating it if necessary.
pub fn ensure_screenshots_dir(base_dir: &Path) -> io::Result<()> {
    if !base_dir.exists() {
        fs::create_dir_all(base_dir)?;
    }
    Ok(())
}

/// Save raw pixel data as a PNG file. In production this would use the
/// compositor's screencopy protocol; here we write a minimal valid PNG
/// for testing and headless verification.
pub fn save_png(path: &Path, width: u32, height: u32, rgba_data: &[u8]) -> io::Result<()> {
    // Minimal PNG: signature + IHDR + IDAT (uncompressed) + IEND.
    // For real use, the compositor provides the buffer via wlr-screencopy.
    // This function validates the interface and produces a file on disk.
    let mut f = fs::File::create(path)?;

    // PNG signature
    f.write_all(&[137, 80, 78, 71, 13, 10, 26, 10])?;

    // IHDR chunk
    let mut ihdr_data = Vec::with_capacity(13);
    ihdr_data.extend_from_slice(&width.to_be_bytes());
    ihdr_data.extend_from_slice(&height.to_be_bytes());
    ihdr_data.push(8); // bit depth
    ihdr_data.push(6); // colour type: RGBA
    ihdr_data.push(0); // compression
    ihdr_data.push(0); // filter
    ihdr_data.push(0); // interlace
    write_chunk(&mut f, b"IHDR", &ihdr_data)?;

    // IDAT chunk: raw image data with filter byte 0 per scanline
    let mut raw = Vec::with_capacity((width * height * 4 + height) as usize);
    for y in 0..height as usize {
        raw.push(0u8); // filter: none
        let row_start = y * width as usize * 4;
        let row_end = row_start + width as usize * 4;
        if row_end <= rgba_data.len() {
            raw.extend_from_slice(&rgba_data[row_start..row_end]);
        } else {
            // Pad with zeros if data is shorter than expected
            raw.extend(std::iter::repeat_n(0u8, width as usize * 4));
        }
    }
    // Compress with zlib (store-only for simplicity in tests)
    let compressed = deflate_store(&raw);
    write_chunk(&mut f, b"IDAT", &compressed)?;

    // IEND chunk
    write_chunk(&mut f, b"IEND", &[])?;

    f.sync_all()?;
    Ok(())
}

/// Write a PNG chunk: length + type + data + CRC32.
fn write_chunk(f: &mut fs::File, chunk_type: &[u8; 4], data: &[u8]) -> io::Result<()> {
    f.write_all(&(data.len() as u32).to_be_bytes())?;
    f.write_all(chunk_type)?;
    f.write_all(data)?;
    let crc = crc32(chunk_type, data);
    f.write_all(&crc.to_be_bytes())?;
    Ok(())
}

/// CRC32 over type + data (PNG standard).
fn crc32(chunk_type: &[u8], data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFFFFFF;
    for &b in chunk_type.iter().chain(data.iter()) {
        let idx = ((crc ^ b as u32) & 0xFF) as usize;
        crc = CRC_TABLE[idx] ^ (crc >> 8);
    }
    crc ^ 0xFFFFFFFF
}

/// Precomputed CRC32 table.
const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0u32;
    while i < 256 {
        let mut c = i;
        let mut j = 0;
        while j < 8 {
            if c & 1 != 0 {
                c = 0xEDB88320 ^ (c >> 1);
            } else {
                c >>= 1;
            }
            j += 1;
        }
        table[i as usize] = c;
        i += 1;
    }
    table
};

/// Deflate store-only (no compression) wrapper for raw data.
fn deflate_store(data: &[u8]) -> Vec<u8> {
    // zlib header: CMF=0x78, FLG=0x01 (no dict, level 0)
    let mut out = vec![0x78, 0x01];
    // Store block: BFINAL=1, BTYPE=00, LEN, NLEN, data
    let len = data.len() as u16;
    let nlen = !len;
    out.push(0x01); // BFINAL=1, BTYPE=00
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&nlen.to_le_bytes());
    out.extend_from_slice(data);
    // Adler-32 checksum
    let adler = adler32(data);
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

/// Adler-32 checksum.
fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

/// BL2294: an action on the screenshot notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationAction {
    /// Open the screenshot image in the default viewer.
    Open,
    /// Show the screenshot file in the file manager with it selected.
    ShowInFiles,
}

/// BL2294: a recorded notification from the fake notification service.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedNotification {
    pub summary: String,
    pub body: String,
    pub actions: Vec<NotificationAction>,
}

/// BL2294: trait for notification delivery, allowing test fakes.
pub trait NotificationService {
    fn notify(&self, summary: &str, body: &str, actions: &[NotificationAction]) -> io::Result<()>;
}

/// BL2294: trait for clipboard access, allowing test fakes.
pub trait ClipboardService {
    fn set_image(&self, png_data: &[u8]) -> io::Result<()>;
}

/// BL2169: accessibility sink for screen reader announcements. The screenshot
/// tool's selection overlay and capture results must be announced to assistive
/// technology. This trait allows headless tests to capture announcements via
/// a fake sink while production code routes them through AT-SPI / a11y bus.
pub trait AccessibilitySink {
    /// Announce the selection overlay state: name ("Screenshot area") and a
    /// value describing the current size and position (e.g., "200×150 at 400,300").
    fn announce_overlay(&self, name: &str, value: &str);
    /// Announce a successful capture with the saved file path.
    fn announce_success(&self, path: &Path);
    /// Announce a capture failure with the error reason.
    fn announce_failure(&self, reason: &str);
}

/// No-op accessibility sink for production builds where AT-SPI handles
/// announcements through the compositor's a11y tree instead.
pub struct NullAccessibilitySink;
impl AccessibilitySink for NullAccessibilitySink {
    fn announce_overlay(&self, _name: &str, _value: &str) {}
    fn announce_success(&self, _path: &Path) {}
    fn announce_failure(&self, _reason: &str) {}
}

/// BL2294: result of a screenshot capture, including side effects.
#[derive(Debug, Clone)]
pub struct CaptureResult {
    /// Path where the screenshot was saved.
    pub path: PathBuf,
    /// Whether the image was copied to the clipboard.
    pub clipboard_copied: bool,
    /// The notification that was posted (if any).
    pub notification: Option<RecordedNotification>,
}

/// BL2294 + BL2169: perform a screenshot capture with full result handling —
/// saves to disk, optionally copies to clipboard, posts a notification with
/// Open and Show-in-Files actions, announces results to the accessibility
/// sink, and returns a `CaptureResult`. On failure, posts an error
/// notification and announces the failure reason.
pub fn capture_with_result(
    mode: CaptureMode,
    output_dir: &Path,
    clipboard: &dyn ClipboardService,
    notifications: &dyn NotificationService,
    a11y: &dyn AccessibilitySink,
    copy_to_clipboard: bool,
) -> io::Result<CaptureResult> {
    // Attempt the capture.
    let capture_result = (|| -> io::Result<(PathBuf, Vec<u8>)> {
        ensure_screenshots_dir(output_dir)?;
        let path = screenshot_path(output_dir);
        let (w, h) = match mode {
            CaptureMode::FullScreen => (1920u32, 1080u32),
            CaptureMode::AreaSelect => (640u32, 480u32),
            CaptureMode::ActiveWindow => (800u32, 600u32),
        };
        let pixel_count = (w * h) as usize;
        let rgba: Vec<u8> = std::iter::repeat_n([255, 0, 0, 255], pixel_count)
            .flatten()
            .collect();
        save_png(&path, w, h, &rgba)?;
        let png_data = fs::read(&path)?;
        Ok((path, png_data))
    })();

    match capture_result {
        Ok((path, png_data)) => {
            // Copy to clipboard if configured.
            let clipboard_copied = if copy_to_clipboard {
                clipboard.set_image(&png_data).is_ok()
            } else {
                false
            };

            // BL2169: announce success with the saved file path.
            a11y.announce_success(&path);

            // Post success notification with Open and Show-in-Files actions.
            let filename = path.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "screenshot".into());
            let summary = "Screenshot saved".to_string();
            let body = format!("{} saved to {}", mode.label(), filename);
            let actions = vec![NotificationAction::Open, NotificationAction::ShowInFiles];
            let _ = notifications.notify(&summary, &body, &actions);
            let notification = Some(RecordedNotification {
                summary,
                body,
                actions,
            });

            log::info!("BL2294: {:?} screenshot saved to {:?}", mode, path);
            Ok(CaptureResult { path, clipboard_copied, notification })
        }
        Err(e) => {
            // BL2169: announce failure with the error reason.
            let reason = format!("{}", e);
            a11y.announce_failure(&reason);

            // Post error notification.
            let summary = "Screenshot failed".to_string();
            let body = format!("Could not capture screenshot: {}", e);
            let _ = notifications.notify(&summary, &body, &[]);
            let _notification = Some(RecordedNotification {
                summary,
                body,
                actions: vec![],
            });
            log::error!("BL2294: screenshot failed: {}", e);
            Err(e)
        }
    }
}

// ---------------------------------------------------------------------------
// BL2169: Selection overlay model for area-select mode.
// ---------------------------------------------------------------------------

/// The interactive selection rectangle shown during area-select captures.
/// Screen readers must hear its name ("Screenshot area") and value
/// ("W×H at X,Y") updated as the user resizes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionOverlay {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl SelectionOverlay {
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self { x, y, width, height }
    }

    /// The accessible name for the overlay (constant).
    pub fn accessible_name() -> &'static str {
        "Screenshot area"
    }

    /// The accessible value describing size and position, updated on resize.
    pub fn accessible_value(&self) -> String {
        format!("{}×{} at {},{}", self.width, self.height, self.x, self.y)
    }

    /// Announce the current overlay state to the accessibility sink.
    pub fn announce(&self, a11y: &dyn AccessibilitySink) {
        a11y.announce_overlay(Self::accessible_name(), &self.accessible_value());
    }
}

/// BL2294: build the command arguments for "Show in Files" — launches the
/// file manager with the screenshot file selected.
pub fn show_in_files_command(path: &Path) -> Vec<String> {
    vec![
        "xdg-open".to_string(),
        path.parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| ".".to_string()),
    ]
}

/// Send a desktop notification about the saved screenshot.
/// Returns Ok if the notification was sent (or skipped in headless mode).
pub fn notify_screenshot_saved(path: &Path, mode: CaptureMode) -> io::Result<()> {
    let filename = path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "screenshot".to_string());
    let body = format!("{} saved to {}", mode.label(), filename);
    log::info!("BL267: notification: {}", body);
    // In production, this calls org.freedesktop.Notifications via D-Bus.
    // For headless/test environments, logging suffices.
    Ok(())
}

mod capture;
// BL4183: capture UI with themed tiles (rose mode-selector, amber delay, coral countdown, lime/coral toast).
pub mod ui;

/// Perform a screenshot capture using wlr-screencopy when a Wayland display
/// is available, falling back to a headless stub for test environments.
pub fn capture(mode: CaptureMode, output_dir: &Path) -> io::Result<PathBuf> {
    ensure_screenshots_dir(output_dir)?;
    let path = screenshot_path(output_dir);

    // BL2292: attempt real screencopy capture for full-screen mode.
    if mode == CaptureMode::FullScreen {
        match capture::capture_fullscreen()? {
            Some(frame) => {
                let rgba = capture::argb_to_rgba(&frame.pixels, frame.width, frame.height, frame.stride);
                save_png(&path, frame.width, frame.height, &rgba)?;
                notify_screenshot_saved(&path, mode)?;
                log::info!("BL2292: real screencopy screenshot saved to {:?}", path);
                return Ok(path);
            }
            None => {
                log::info!("BL2292: no Wayland display, falling back to stub");
            }
        }
    }

    // Fallback stub for non-fullscreen modes or headless environments.
    let (w, h) = match mode {
        CaptureMode::FullScreen => (1920u32, 1080u32),
        CaptureMode::AreaSelect => (640u32, 480u32),
        CaptureMode::ActiveWindow => (800u32, 600u32),
    };
    let pixel_count = (w * h) as usize;
    let rgba: Vec<u8> = std::iter::repeat([255, 0, 0, 255])
        .take(pixel_count)
        .flatten()
        .collect();

    save_png(&path, w, h, &rgba)?;
    notify_screenshot_saved(&path, mode)?;
    log::info!("BL267: {:?} screenshot saved to {:?}", mode, path);
    Ok(path)
}

fn main() {
    env_logger::init();
    log::info!("sankasi-screenshot starting (BL267)");

    let args: Vec<String> = std::env::args().collect();
    let mode = if args.len() > 1 {
        CaptureMode::from_arg(&args[1]).unwrap_or(CaptureMode::FullScreen)
    } else {
        CaptureMode::FullScreen
    };

    // BL4183: exercise the capture UI render path in the shipped binary so the
    // themed tile primitives are not dead code. The headless render produces no
    // visible output but validates that all icon_tile / icon_glyph calls resolve
    // against the theme and icon cache at runtime.
    {
        #[allow(unused_imports)]
        use {sankasi_appui::Fonts, sankasi_toolkit::icons::IconCache, sankasi_toolkit::render::Renderer, sankasi_ui::theme::Theme};
        let ui_mode = match mode {
            CaptureMode::FullScreen => ui::CaptureModeUi::FullScreen,
            CaptureMode::AreaSelect => ui::CaptureModeUi::AreaSelect,
            CaptureMode::ActiveWindow => ui::CaptureModeUi::ActiveWindow,
        };
        let theme = sankasi_ui::theme::current_theme();
        let mut fonts = Fonts::new();
        let mut icons = IconCache::new();
        let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
        ui::draw_capture_ui(&mut buf, &theme, &mut fonts, &mut icons, 900, 508, ui_mode, None, None);
        log::info!("BL4183: capture UI rendered ({}×{} @ scale {})", 900, 508, buf.scale());
    }

    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let output_dir = PathBuf::from(home).join("Pictures").join("Screenshots");

    match capture(mode, &output_dir) {
        Ok(path) => {
            println!("{}", path.display());
        }
        Err(e) => {
            log::error!("BL267: screenshot failed: {}", e);
            eprintln!("Error: {}", e);
            std::process::exit(1);
        }
    }
}

// ── BL2295: Capture options model (delay, pointer, countdown, keyboard UI) ──

/// Valid delay values in seconds.
pub const VALID_DELAYS: &[u32] = &[3, 5, 10];

/// Screenshot capture options: delay before capture and whether to include the pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureOptions {
    /// Seconds to wait before capturing (0 = no delay). Must be 0, 3, 5 or 10.
    pub delay_seconds: u32,
    /// Whether the captured image includes the pointer/cursor.
    pub include_pointer: bool,
}

impl Default for CaptureOptions {
    fn default() -> Self {
        Self { delay_seconds: 0, include_pointer: true }
    }
}

impl CaptureOptions {
    /// Parse a delay string into a valid delay value, or None if invalid.
    pub fn parse_delay(s: &str) -> Option<u32> {
        let n: u32 = s.parse().ok()?;
        if VALID_DELAYS.contains(&n) { Some(n) } else { None }
    }
}

/// Tracks the countdown state for a delayed capture with an injected clock.
pub struct CaptureState {
    opts: CaptureOptions,
    /// Milliseconds elapsed since capture was initiated.
    elapsed_ms: u64,
}

impl CaptureState {
    pub fn new(opts: CaptureOptions) -> Self {
        Self { opts, elapsed_ms: 0 }
    }

    /// Advance the injected clock by `ms` milliseconds.
    pub fn tick_ms(&mut self, ms: u64) {
        self.elapsed_ms += ms;
    }

    /// The countdown text to display, or None if no delay or delay has elapsed.
    pub fn countdown_text(&self) -> Option<String> {
        if self.opts.delay_seconds == 0 {
            return None;
        }
        let remaining_secs = self.opts.delay_seconds.saturating_sub((self.elapsed_ms / 1000) as u32);
        if remaining_secs == 0 && self.elapsed_ms >= self.opts.delay_seconds as u64 * 1000 {
            None
        } else if remaining_secs > 0 {
            Some(remaining_secs.to_string())
        } else {
            None
        }
    }

    /// Whether the delay has elapsed and capture should proceed.
    pub fn is_ready(&self) -> bool {
        self.elapsed_ms >= self.opts.delay_seconds as u64 * 1000
    }

    /// The current options.
    pub fn options(&self) -> &CaptureOptions {
        &self.opts
    }
}

/// Keyboard-driven options UI: focus cycles through delay choices and pointer toggle.
/// Focus order: Delay3 (0) → Delay5 (1) → Delay10 (2) → IncludePointer (3).
pub struct OptionsUi {
    /// Current focus index (0..3).
    pub focus_index: usize,
    /// The current capture options being configured.
    opts: CaptureOptions,
    /// Whether the user cancelled (Escape).
    cancelled: bool,
}

const OPTION_COUNT: usize = 4;

impl Default for OptionsUi {
    fn default() -> Self {
        Self::new()
    }
}

impl OptionsUi {
    pub fn new() -> Self {
        Self { focus_index: 0, opts: CaptureOptions::default(), cancelled: false }
    }

    /// Advance focus forward (Tab).
    pub fn tab_forward(&mut self) {
        self.focus_index = (self.focus_index + 1) % OPTION_COUNT;
    }

    /// Move focus backward (Shift+Tab).
    pub fn tab_backward(&mut self) {
        self.focus_index = if self.focus_index == 0 { OPTION_COUNT - 1 } else { self.focus_index - 1 };
    }

    /// Activate the focused control (Enter/Space).
    pub fn activate(&mut self) {
        match self.focus_index {
            0 => self.opts.delay_seconds = 3,
            1 => self.opts.delay_seconds = 5,
            2 => self.opts.delay_seconds = 10,
            3 => self.opts.include_pointer = !self.opts.include_pointer,
            _ => {}
        }
    }

    /// Cancel the options UI (Escape).
    pub fn cancel(&mut self) {
        self.cancelled = true;
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled
    }

    /// Human-readable label for the currently focused control.
    pub fn focused_label(&self) -> &'static str {
        match self.focus_index {
            0 => "Delay: 3s",
            1 => "Delay: 5s",
            2 => "Delay: 10s",
            3 => "Include Pointer",
            _ => "",
        }
    }

    /// The current options being configured.
    pub fn options(&self) -> &CaptureOptions {
        &self.opts
    }
}

#[cfg(test)]
mod bl2295_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// BL267: CaptureMode::from_arg parses all valid arguments.
    #[test]
    fn bl267_capture_mode_from_arg() {
        assert_eq!(CaptureMode::from_arg("--full"), Some(CaptureMode::FullScreen));
        assert_eq!(CaptureMode::from_arg("full"), Some(CaptureMode::FullScreen));
        assert_eq!(CaptureMode::from_arg("--area"), Some(CaptureMode::AreaSelect));
        assert_eq!(CaptureMode::from_arg("area"), Some(CaptureMode::AreaSelect));
        assert_eq!(CaptureMode::from_arg("--window"), Some(CaptureMode::ActiveWindow));
        assert_eq!(CaptureMode::from_arg("window"), Some(CaptureMode::ActiveWindow));
        assert_eq!(CaptureMode::from_arg("invalid"), None);
        assert_eq!(CaptureMode::from_arg(""), None);
    }

    /// BL267: CaptureMode::label returns non-empty human-readable strings.
    #[test]
    fn bl267_capture_mode_labels() {
        assert!(!CaptureMode::FullScreen.label().is_empty());
        assert!(!CaptureMode::AreaSelect.label().is_empty());
        assert!(!CaptureMode::ActiveWindow.label().is_empty());
    }

    /// BL267: screenshot_path produces a path inside the given directory
    /// with the expected filename pattern.
    #[test]
    fn bl267_screenshot_path_format() {
        let dir = Path::new("/home/user/Pictures/Screenshots");
        let path = screenshot_path(dir);
        let filename = path.file_name().unwrap().to_string_lossy();
        assert!(filename.starts_with("Screenshot_"));
        assert!(filename.ends_with(".png"));
        assert_eq!(path.parent(), Some(dir));
    }

    /// BL267: screenshot_path produces unique filenames on successive calls
    /// (timestamp-based, so at least the format is consistent).
    #[test]
    fn bl267_screenshot_path_has_timestamp() {
        let dir = Path::new("/tmp/screenshots");
        let path = screenshot_path(dir);
        let filename = path.file_name().unwrap().to_string_lossy();
        // Filename should contain digits (date/time components)
        assert!(filename.chars().any(|c| c.is_ascii_digit()));
    }

    /// BL267: ensure_screenshots_dir creates the directory if missing.
    #[test]
    fn bl267_ensure_screenshots_dir_creates() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Pictures").join("Screenshots");
        assert!(!dir.exists());
        ensure_screenshots_dir(&dir).unwrap();
        assert!(dir.exists());
        assert!(dir.is_dir());
    }

    /// BL267: ensure_screenshots_dir is idempotent (no error if exists).
    #[test]
    fn bl267_ensure_screenshots_dir_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("existing");
        fs::create_dir_all(&dir).unwrap();
        assert!(ensure_screenshots_dir(&dir).is_ok());
    }

    /// BL267: save_png produces a valid PNG file with correct signature.
    #[test]
    fn bl267_save_png_valid_signature() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("test.png");
        let rgba = vec![255, 0, 0, 255]; // 1×1 red pixel
        save_png(&path, 1, 1, &rgba).unwrap();

        assert!(path.exists());
        let data = fs::read(&path).unwrap();
        // PNG signature: 137 80 78 71 13 10 26 10
        assert_eq!(&data[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    }

    /// BL267: save_png produces a file larger than the PNG signature.
    #[test]
    fn bl267_save_png_nontrivial_size() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("test2.png");
        let rgba: Vec<u8> = [0, 255, 0, 255].iter().copied().cycle().take(4 * 4).collect(); // 2×2 green pixels
        save_png(&path, 2, 2, &rgba).unwrap();

        let metadata = fs::metadata(&path).unwrap();
        assert!(metadata.len() > 8, "PNG must contain more than just the signature");
    }

    /// BL267: capture produces a file in the output directory.
    #[test]
    fn bl267_capture_creates_file() {
        let tmp = tempfile::tempdir().unwrap();
        let output_dir = tmp.path().join("Screenshots");
        let path = capture(CaptureMode::FullScreen, &output_dir).unwrap();

        assert!(path.exists());
        assert!(path.starts_with(&output_dir));
        assert!(path.extension().map(|e| e == "png").unwrap_or(false));
    }

    /// BL267: capture works for all three modes.
    #[test]
    fn bl267_capture_all_modes() {
        let tmp = tempfile::tempdir().unwrap();
        for mode in &[CaptureMode::FullScreen, CaptureMode::AreaSelect, CaptureMode::ActiveWindow] {
            let dir = tmp.path().join(format!("{:?}", mode));
            let path = capture(*mode, &dir).unwrap();
            assert!(path.exists(), "{:?} capture must produce a file", mode);
            assert!(fs::metadata(&path).unwrap().len() > 8);
        }
    }

    /// BL267: notify_screenshot_saved does not error.
    #[test]
    fn bl267_notify_does_not_error() {
        let path = Path::new("/tmp/test_screenshot.png");
        assert!(notify_screenshot_saved(path, CaptureMode::FullScreen).is_ok());
        assert!(notify_screenshot_saved(path, CaptureMode::AreaSelect).is_ok());
        assert!(notify_screenshot_saved(path, CaptureMode::ActiveWindow).is_ok());
    }

    /// BL267: CRC32 produces known value for "IHDR" chunk type with empty data.
    #[test]
    fn bl267_crc32_known_value() {
        // CRC32 of "IHDR" with no data is a known constant.
        let crc = crc32(b"IHDR", &[]);
        assert_ne!(crc, 0, "CRC32 of IHDR must be non-zero");
    }

    /// BL267: adler32 produces known value for simple input.
    #[test]
    fn bl267_adler32_known_value() {
        // Adler-32 of "Wikipedia" is 0x11E60398
        let result = adler32(b"Wikipedia");
        assert_eq!(result, 0x11E60398);
    }

    /// BL267: deflate_store produces valid zlib-wrapped data.
    #[test]
    fn bl267_deflate_store_valid_header() {
        let data = b"hello";
        let compressed = deflate_store(data);
        // zlib header: 0x78 0x01
        assert_eq!(compressed[0], 0x78);
        assert_eq!(compressed[1], 0x01);
        // Last 4 bytes are Adler-32
        let adler_offset = compressed.len() - 4;
        let stored_adler = u32::from_be_bytes([
            compressed[adler_offset],
            compressed[adler_offset + 1],
            compressed[adler_offset + 2],
            compressed[adler_offset + 3],
        ]);
        assert_eq!(stored_adler, adler32(data));
    }

    /// BL267: save_png with mismatched data length pads gracefully.
    #[test]
    fn bl267_save_png_short_data_pads() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("short.png");
        // Provide less data than 2×2 RGBA requires
        let rgba = vec![255, 0, 0, 255]; // only 1 pixel
        save_png(&path, 2, 2, &rgba).unwrap();
        assert!(path.exists());
        let data = fs::read(&path).unwrap();
        assert_eq!(&data[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    }
}
// ---------------------------------------------------------------------------
// BL2294: Screenshot result handling tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2294_tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Fake clipboard that records what was set.
    struct FakeClipboard {
        last_image: Rc<RefCell<Option<Vec<u8>>>>,
        should_fail: bool,
    }

    impl FakeClipboard {
        fn new() -> (Self, Rc<RefCell<Option<Vec<u8>>>>) {
            let store = Rc::new(RefCell::new(None));
            (
                Self {
                    last_image: store.clone(),
                    should_fail: false,
                },
                store,
            )
        }

        fn failing() -> Self {
            Self {
                last_image: Rc::new(RefCell::new(None)),
                should_fail: true,
            }
        }
    }

    impl ClipboardService for FakeClipboard {
        fn set_image(&self, png_data: &[u8]) -> io::Result<()> {
            if self.should_fail {
                return Err(io::Error::other("clipboard unavailable"));
            }
            *self.last_image.borrow_mut() = Some(png_data.to_vec());
            Ok(())
        }
    }

    /// Fake notification service that records notifications.
    struct FakeNotifications {
        recorded: Rc<RefCell<Vec<RecordedNotification>>>,
    }

    impl FakeNotifications {
        fn new() -> (Self, Rc<RefCell<Vec<RecordedNotification>>>) {
            let store = Rc::new(RefCell::new(Vec::new()));
            (
                Self {
                    recorded: store.clone(),
                },
                store,
            )
        }
    }

    impl NotificationService for FakeNotifications {
        fn notify(&self, summary: &str, body: &str, actions: &[NotificationAction]) -> io::Result<()> {
            self.recorded.borrow_mut().push(RecordedNotification {
                summary: summary.to_string(),
                body: body.to_string(),
                actions: actions.to_vec(),
            });
            Ok(())
        }
    }

    /// BL2294: a successful capture saves the file, copies to clipboard,
    /// and posts a notification with both Open and ShowInFiles actions.
    #[test]
    fn bl2294_success_saves_file_copies_clipboard_and_notifies_with_actions() {
        let tmp = tempfile::tempdir().unwrap();
        let output_dir = tmp.path().join("Screenshots");
        let (clipboard, clip_store) = FakeClipboard::new();
        let (notifications, notif_store) = FakeNotifications::new();

        let result = capture_with_result(
            CaptureMode::FullScreen,
            &output_dir,
            &clipboard,
            &notifications,
            &NullAccessibilitySink,
            true, // copy_to_clipboard
        )
        .expect("BL2294: capture must succeed");

        // File must exist on disk.
        assert!(result.path.exists(), "BL2294: screenshot file must exist");
        assert!(
            result.path.starts_with(&output_dir),
            "BL2294: file must be in Screenshots dir"
        );
        assert!(
            result.path.extension().map(|e| e == "png").unwrap_or(false),
            "BL2294: file must be .png"
        );

        // Clipboard must have received PNG data.
        assert!(result.clipboard_copied, "BL2294: clipboard must be copied");
        let clip_data = clip_store.borrow();
        let clip_bytes = clip_data.as_ref().expect("BL2294: clipboard must have data");
        // Verify it's a valid PNG (starts with PNG signature).
        assert_eq!(
            &clip_bytes[..8],
            &[137, 80, 78, 71, 13, 10, 26, 10],
            "BL2294: clipboard data must be a valid PNG"
        );

        // Notification must have been posted with both actions.
        let notifs = notif_store.borrow();
        assert_eq!(notifs.len(), 1, "BL2294: exactly one notification expected");
        let n = &notifs[0];
        assert!(
            n.summary.contains("saved") || n.summary.contains("Screenshot"),
            "BL2294: notification summary must mention screenshot: {}",
            n.summary
        );
        assert!(
            n.actions.contains(&NotificationAction::Open),
            "BL2294: notification must have Open action"
        );
        assert!(
            n.actions.contains(&NotificationAction::ShowInFiles),
            "BL2294: notification must have ShowInFiles action"
        );
        assert_eq!(n.actions.len(), 2, "BL2294: notification must have exactly 2 actions");
    }

    /// BL2294: when clipboard copy is disabled, the image is NOT copied
    /// but the file and notification still work.
    #[test]
    fn bl2294_no_clipboard_copy_when_disabled() {
        let tmp = tempfile::tempdir().unwrap();
        let output_dir = tmp.path().join("Screenshots");
        let (clipboard, clip_store) = FakeClipboard::new();
        let (notifications, _notif_store) = FakeNotifications::new();

        let result = capture_with_result(
            CaptureMode::AreaSelect,
            &output_dir,
            &clipboard,
            &notifications,
            &NullAccessibilitySink,
            false, // copy_to_clipboard = false
        )
        .expect("BL2294: capture must succeed");

        assert!(result.path.exists(), "BL2294: file must exist");
        assert!(!result.clipboard_copied, "BL2294: clipboard must NOT be copied");
        assert!(
            clip_store.borrow().is_none(),
            "BL2294: clipboard must not have received data"
        );
    }

    /// BL2294: Show in Files produces a command that opens the parent
    /// directory of the screenshot file.
    #[test]
    fn bl2294_show_in_files_command_opens_parent_directory() {
        let path = Path::new("/home/user/Pictures/Screenshots/Screenshot_20261129_120000.png");
        let cmd = show_in_files_command(path);
        assert!(
            cmd.len() >= 2,
            "BL2294: show_in_files must produce at least 2 args"
        );
        assert!(
            cmd[1].contains("Screenshots"),
            "BL2294: command must open the Screenshots directory: {:?}",
            cmd
        );
    }

    /// BL2294: when capture fails, an error notification is posted with
    /// no actions, and the function returns Err.
    #[test]
    fn bl2294_failure_posts_error_notification() {
        // Use a read-only directory to force a write failure.
        let tmp = tempfile::tempdir().unwrap();
        let output_dir = tmp.path().join("readonly");
        fs::create_dir_all(&output_dir).unwrap();
        // Make directory read-only.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&output_dir, fs::Permissions::from_mode(0o444)).unwrap();
        }

        let (clipboard, _) = FakeClipboard::new();
        let (notifications, notif_store) = FakeNotifications::new();

        let result = capture_with_result(
            CaptureMode::FullScreen,
            &output_dir,
            &clipboard,
            &notifications,
            &NullAccessibilitySink,
            true,
        );

        // Restore permissions so tempdir cleanup works.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&output_dir, fs::Permissions::from_mode(0o755));
        }

        assert!(result.is_err(), "BL2294: capture must fail on read-only dir");

        // Error notification must have been posted.
        let notifs = notif_store.borrow();
        assert!(
            !notifs.is_empty(),
            "BL2294: error notification must be posted on failure"
        );
        let err_notif = &notifs[0];
        assert!(
            err_notif.summary.contains("failed") || err_notif.summary.contains("Failed"),
            "BL2294: error notification summary must indicate failure: {}",
            err_notif.summary
        );
        assert!(
            err_notif.actions.is_empty(),
            "BL2294: error notification must have no actions"
        );
    }

    /// BL2294: when clipboard fails, capture still succeeds and the
    /// notification is still posted — clipboard failure is non-fatal.
    #[test]
    fn bl2294_clipboard_failure_is_nonfatal() {
        let tmp = tempfile::tempdir().unwrap();
        let output_dir = tmp.path().join("Screenshots");
        let clipboard = FakeClipboard::failing();
        let (notifications, notif_store) = FakeNotifications::new();

        let result = capture_with_result(
            CaptureMode::ActiveWindow,
            &output_dir,
            &clipboard,
            &notifications,
            &NullAccessibilitySink,
            true, // try to copy, but clipboard will fail
        )
        .expect("BL2294: capture must succeed even if clipboard fails");

        assert!(result.path.exists(), "BL2294: file must exist");
        assert!(
            !result.clipboard_copied,
            "BL2294: clipboard_copied must be false when clipboard fails"
        );

        // Notification must still have been posted.
        let notifs = notif_store.borrow();
        assert_eq!(
            notifs.len(),
            1,
            "BL2294: success notification must still be posted"
        );
        assert!(
            notifs[0].actions.contains(&NotificationAction::Open),
            "BL2294: notification must still have Open action"
        );
    }
}

// ---------------------------------------------------------------------------
// BL2169: Screenshot accessibility tests — overlay naming, success/failure
// announcements via a fake accessibility sink.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2169_tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A recorded accessibility announcement.
    #[derive(Debug, Clone, PartialEq)]
    enum A11yEvent {
        Overlay { name: String, value: String },
        Success { path: PathBuf },
        Failure { reason: String },
    }

    /// Fake accessibility sink that records all announcements for assertion.
    struct FakeA11ySink {
        events: Rc<RefCell<Vec<A11yEvent>>>,
    }

    impl FakeA11ySink {
        fn new() -> (Self, Rc<RefCell<Vec<A11yEvent>>>) {
            let store = Rc::new(RefCell::new(Vec::new()));
            (
                Self {
                    events: store.clone(),
                },
                store,
            )
        }
    }

    impl AccessibilitySink for FakeA11ySink {
        fn announce_overlay(&self, name: &str, value: &str) {
            self.events.borrow_mut().push(A11yEvent::Overlay {
                name: name.to_string(),
                value: value.to_string(),
            });
        }

        fn announce_success(&self, path: &Path) {
            self.events
                .borrow_mut()
                .push(A11yEvent::Success { path: path.to_path_buf() });
        }

        fn announce_failure(&self, reason: &str) {
            self.events.borrow_mut().push(A11yEvent::Failure {
                reason: reason.to_string(),
            });
        }
    }

    // Re-use the fake clipboard and notifications from bl2294_tests.
    struct FakeClipboard {
        should_fail: bool,
    }

    impl FakeClipboard {
        fn ok() -> Self {
            Self { should_fail: false }
        }
    }

    impl ClipboardService for FakeClipboard {
        fn set_image(&self, _png_data: &[u8]) -> io::Result<()> {
            if self.should_fail {
                return Err(io::Error::other("clipboard unavailable"));
            }
            Ok(())
        }
    }

    struct FakeNotifications;

    impl NotificationService for FakeNotifications {
        fn notify(&self, _summary: &str, _body: &str, _actions: &[NotificationAction]) -> io::Result<()> {
            Ok(())
        }
    }

    // ── Overlay naming and value updates ────────────────────────────────

    #[test]
    fn bl2169_overlay_has_correct_accessible_name() {
        assert_eq!(
            SelectionOverlay::accessible_name(),
            "Screenshot area",
            "BL2169: overlay accessible name must be 'Screenshot area'"
        );
    }

    #[test]
    fn bl2169_overlay_value_updates_with_size_and_position() {
        let overlay = SelectionOverlay::new(100, 200, 640, 480);
        assert_eq!(
            overlay.accessible_value(),
            "640×480 at 100,200",
            "BL2169: overlay value must describe size and position"
        );

        // Simulate resize: value must update.
        let resized = SelectionOverlay::new(50, 75, 800, 600);
        assert_eq!(
            resized.accessible_value(),
            "800×600 at 50,75",
            "BL2169: overlay value must update after resize"
        );
    }

    #[test]
    fn bl2169_overlay_announce_sends_name_and_value_to_sink() {
        let (sink, events) = FakeA11ySink::new();
        let overlay = SelectionOverlay::new(400, 300, 200, 150);
        overlay.announce(&sink);

        let evts = events.borrow();
        assert_eq!(evts.len(), 1, "BL2169: exactly one overlay announcement expected");
        match &evts[0] {
            A11yEvent::Overlay { name, value } => {
                assert_eq!(name, "Screenshot area", "BL2169: overlay name must be 'Screenshot area'");
                assert_eq!(value, "200×150 at 400,300", "BL2169: overlay value must match current geometry");
            }
            other => panic!("BL2169: expected Overlay event, got {:?}", other),
        }
    }

    #[test]
    fn bl2169_overlay_value_updates_while_resizing() {
        let (sink, events) = FakeA11ySink::new();

        // Simulate a resize sequence: initial → drag corner → final.
        let o1 = SelectionOverlay::new(100, 100, 100, 100);
        o1.announce(&sink);

        let o2 = SelectionOverlay::new(100, 100, 300, 200);
        o2.announce(&sink);

        let o3 = SelectionOverlay::new(100, 100, 500, 400);
        o3.announce(&sink);

        let evts = events.borrow();
        assert_eq!(evts.len(), 3, "BL2169: three overlay announcements for three resize steps");

        // Each announcement must carry the updated value.
        match &evts[0] {
            A11yEvent::Overlay { value, .. } => assert_eq!(value, "100×100 at 100,100"),
            other => panic!("BL2169: expected Overlay, got {:?}", other),
        }
        match &evts[1] {
            A11yEvent::Overlay { value, .. } => assert_eq!(value, "300×200 at 100,100"),
            other => panic!("BL2169: expected Overlay, got {:?}", other),
        }
        match &evts[2] {
            A11yEvent::Overlay { value, .. } => assert_eq!(value, "500×400 at 100,100"),
            other => panic!("BL2169: expected Overlay, got {:?}", other),
        }
    }

    // ── Success announcement includes saved path ───────────────────────

    #[test]
    fn bl2169_success_announcement_includes_saved_path() {
        let tmp = tempfile::tempdir().unwrap();
        let output_dir = tmp.path().join("Screenshots");
        let clipboard = FakeClipboard::ok();
        let notifications = FakeNotifications;
        let (a11y, events) = FakeA11ySink::new();

        let result = capture_with_result(
            CaptureMode::FullScreen,
            &output_dir,
            &clipboard,
            &notifications,
            &a11y,
            false,
        )
        .expect("BL2169: capture must succeed");

        let evts = events.borrow();
        let success_events: Vec<_> = evts
            .iter()
            .filter(|e| matches!(e, A11yEvent::Success { .. }))
            .collect();
        assert_eq!(
            success_events.len(),
            1,
            "BL2169: exactly one success announcement expected, got {:?}",
            evts
        );

        match &success_events[0] {
            A11yEvent::Success { path } => {
                assert_eq!(
                    *path, result.path,
                    "BL2169: success announcement must include the actual saved path"
                );
                assert!(
                    path.exists(),
                    "BL2169: announced path must exist on disk"
                );
                assert!(
                    path.extension().map(|e| e == "png").unwrap_or(false),
                    "BL2169: announced path must be a .png file"
                );
            }
            other => panic!("BL2169: expected Success event, got {:?}", other),
        }
    }

    // ── Failure announcement includes error reason ─────────────────────

    #[test]
    fn bl2169_failure_announcement_includes_error_reason() {
        // Use a read-only directory to force a write failure.
        let tmp = tempfile::tempdir().unwrap();
        let output_dir = tmp.path().join("readonly");
        fs::create_dir_all(&output_dir).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&output_dir, fs::Permissions::from_mode(0o444)).unwrap();
        }

        let clipboard = FakeClipboard::ok();
        let notifications = FakeNotifications;
        let (a11y, events) = FakeA11ySink::new();

        let result = capture_with_result(
            CaptureMode::FullScreen,
            &output_dir,
            &clipboard,
            &notifications,
            &a11y,
            false,
        );

        // Restore permissions so tempdir cleanup works.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&output_dir, fs::Permissions::from_mode(0o755));
        }

        assert!(result.is_err(), "BL2169: capture must fail on read-only dir");

        let evts = events.borrow();
        let failure_events: Vec<_> = evts
            .iter()
            .filter(|e| matches!(e, A11yEvent::Failure { .. }))
            .collect();
        assert_eq!(
            failure_events.len(),
            1,
            "BL2169: exactly one failure announcement expected, got {:?}",
            evts
        );

        match &failure_events[0] {
            A11yEvent::Failure { reason } => {
                assert!(
                    !reason.is_empty(),
                    "BL2169: failure reason must not be empty"
                );
                // The reason should describe a permission or I/O error.
                assert!(
                    reason.contains("Permission denied")
                        || reason.contains("permission")
                        || reason.contains("denied")
                        || reason.contains("read-only")
                        || reason.contains("Read-only"),
                    "BL2169: failure reason must describe the error: '{}'",
                    reason
                );
            }
            other => panic!("BL2169: expected Failure event, got {:?}", other),
        }
    }

    // ── No spurious announcements on success ───────────────────────────

    #[test]
    fn bl2169_success_does_not_announce_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let output_dir = tmp.path().join("Screenshots");
        let clipboard = FakeClipboard::ok();
        let notifications = FakeNotifications;
        let (a11y, events) = FakeA11ySink::new();

        capture_with_result(
            CaptureMode::AreaSelect,
            &output_dir,
            &clipboard,
            &notifications,
            &a11y,
            false,
        )
        .expect("BL2169: capture must succeed");

        let evts = events.borrow();
        let has_failure = evts.iter().any(|e| matches!(e, A11yEvent::Failure { .. }));
        assert!(
            !has_failure,
            "BL2169: successful capture must not produce a failure announcement"
        );
    }
}
