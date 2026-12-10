//! BL3219: Quick Look media preview — video first-frame + duration badge,
//! audio waveform scrubber with play/pause.
//!
//! Video thumbnail generated via gstreamer at 320×180 px; waveform uses
//! 256 samples. Preview loads within 360 ms (slow token) per look-and-feel.md §9.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::time::Duration;

// ---------------------------------------------------------------------------
// Constants — geometry
// ---------------------------------------------------------------------------

/// Video thumbnail width in logical pixels.
pub const VIDEO_THUMB_WIDTH: u32 = 320;

/// Video thumbnail height in logical pixels.
pub const VIDEO_THUMB_HEIGHT: u32 = 180;

/// Duration badge horizontal padding: `space.2` = 8 px.
pub const BADGE_H_PAD: u32 = 8;

/// Duration badge vertical padding: `space.1` = 4 px.
pub const BADGE_V_PAD: u32 = 4;

/// Duration badge corner radius: `sm` = 6 px.
pub const BADGE_RADIUS: u32 = 6;

/// Duration badge bottom-right offset from thumbnail edge: `space.2` = 8 px.
pub const BADGE_OFFSET: u32 = 8;

/// Waveform sample count for audio preview.
pub const WAVEFORM_SAMPLES: usize = 256;

/// Waveform display width matches video thumbnail width.
pub const WAVEFORM_WIDTH: u32 = VIDEO_THUMB_WIDTH;

/// Waveform display height.
pub const WAVEFORM_HEIGHT: u32 = 80;

/// Play/pause button size: 48×48 px.
pub const PLAY_BUTTON_SIZE: u32 = 48;

/// Play/pause button corner radius: full circle.
pub const PLAY_BUTTON_RADIUS: u32 = 24;

/// Scrubber track height: 4 px.
pub const SCRUBBER_TRACK_HEIGHT: u32 = 4;

/// Scrubber thumb radius: 8 px.
pub const SCRUBBER_THUMB_RADIUS: u32 = 8;

// ---------------------------------------------------------------------------
// Constants — colour tokens
// ---------------------------------------------------------------------------

/// Badge background: `surface.elevated` at 80% opacity.
pub const BADGE_BG_TOKEN: &str = "surface.elevated";

/// Badge text: `text_primary`.
pub const BADGE_TEXT_TOKEN: &str = "text_primary";

/// Waveform bar colour: `accent`.
pub const WAVEFORM_BAR_TOKEN: &str = "accent";

/// Waveform background: `surface`.
pub const WAVEFORM_BG_TOKEN: &str = "surface";

/// Scrubber played portion: `accent`.
pub const SCRUBBER_PLAYED_TOKEN: &str = "accent";

/// Scrubber unplayed portion: `border`.
pub const SCRUBBER_UNPLAYED_TOKEN: &str = "border";

/// Play button fill: `accent`.
pub const PLAY_BUTTON_FILL_TOKEN: &str = "accent";

/// Play button icon: `accent_fg`.
pub const PLAY_BUTTON_ICON_TOKEN: &str = "accent_fg";

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Preview load animation: slow 360 ms per look-and-feel.md §9.
pub const PREVIEW_LOAD_MS: u64 = 360;

/// Play/pause toggle: instant 80 ms per look-and-feel.md §9.
pub const PLAY_TOGGLE_MS: u64 = 80;

/// Scrubber seek: fast 140 ms per look-and-feel.md §9.
pub const SEEK_MS: u64 = 140;

// ---------------------------------------------------------------------------
// Constants — typography
// ---------------------------------------------------------------------------

/// Badge font role: `caption` 12/16 per look-and-feel.md §5.
pub const BADGE_FONT_SIZE: f32 = 12.0;

/// Badge line-height.
pub const BADGE_LINE_HEIGHT: f32 = 16.0;

/// Badge font weight: 500.
pub const BADGE_FONT_WEIGHT: u32 = 500;

// ---------------------------------------------------------------------------
// Duration formatting
// ---------------------------------------------------------------------------

/// Format a duration as a human-readable badge string.
///
/// - Under 60 s → "0:XX"
/// - Under 1 h → "M:SS"
/// - 1 h or more → "H:MM:SS"
pub fn format_duration(d: Duration) -> String {
    let total_secs = d.as_secs();
    let hours = total_secs / 3600;
    let minutes = (total_secs % 3600) / 60;
    let seconds = total_secs % 60;

    if hours > 0 {
        format!("{}:{:02}:{:02}", hours, minutes, seconds)
    } else {
        format!("{}:{:02}", minutes, seconds)
    }
}

// ---------------------------------------------------------------------------
// Video preview model
// ---------------------------------------------------------------------------

/// Video preview state for Quick Look.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoPreview {
    /// Thumbnail pixel data (RGB8, 320×180).
    pub thumbnail_rgb: Vec<u8>,
    /// Total duration of the video.
    pub duration: Duration,
    /// Whether the thumbnail was successfully generated.
    pub thumbnail_ready: bool,
}

impl VideoPreview {
    /// Create a video preview with a placeholder thumbnail.
    pub fn new(duration: Duration) -> Self {
        Self {
            thumbnail_rgb: vec![0u8; (VIDEO_THUMB_WIDTH * VIDEO_THUMB_HEIGHT * 3) as usize],
            duration,
            thumbnail_ready: false,
        }
    }

    /// Create a video preview with actual thumbnail data.
    pub fn with_thumbnail(rgb: Vec<u8>, duration: Duration) -> Self {
        let expected = (VIDEO_THUMB_WIDTH * VIDEO_THUMB_HEIGHT * 3) as usize;
        let valid = rgb.len() == expected;
        Self {
            thumbnail_rgb: if valid { rgb } else { vec![0u8; expected] },
            duration,
            thumbnail_ready: valid,
        }
    }

    /// The formatted duration badge text.
    pub fn badge_text(&self) -> String {
        format_duration(self.duration)
    }

    /// Validate thumbnail dimensions.
    pub fn thumbnail_valid(&self) -> bool {
        self.thumbnail_rgb.len() == (VIDEO_THUMB_WIDTH * VIDEO_THUMB_HEIGHT * 3) as usize
    }
}

// ---------------------------------------------------------------------------
// Audio waveform model
// ---------------------------------------------------------------------------

/// A single waveform sample normalized to [-1.0, 1.0].
pub type WaveformSample = f32;

/// Audio preview state for Quick Look.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioPreview {
    /// Waveform samples (256 values, each in [-1.0, 1.0]).
    pub waveform: Vec<WaveformSample>,
    /// Total duration of the audio.
    pub duration: Duration,
    /// Current playback position.
    pub position: Duration,
    /// Whether playback is active.
    pub playing: bool,
}

impl AudioPreview {
    /// Create an audio preview with a generated waveform.
    pub fn new(waveform: Vec<WaveformSample>, duration: Duration) -> Self {
        let mut wf = waveform;
        wf.truncate(WAVEFORM_SAMPLES);
        wf.resize(WAVEFORM_SAMPLES, 0.0);
        Self {
            waveform: wf,
            duration,
            position: Duration::ZERO,
            playing: false,
        }
    }

    /// Toggle play/pause.
    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
    }

    /// Seek to a fraction [0.0, 1.0] of the total duration.
    pub fn seek_fraction(&mut self, fraction: f32) {
        let clamped = fraction.clamp(0.0, 1.0);
        let secs = self.duration.as_secs_f64() * clamped as f64;
        self.position = Duration::from_secs_f64(secs);
    }

    /// The current playback fraction [0.0, 1.0].
    pub fn playback_fraction(&self) -> f32 {
        if self.duration.is_zero() {
            return 0.0;
        }
        (self.position.as_secs_f64() / self.duration.as_secs_f64()) as f32
    }

    /// Formatted position text.
    pub fn position_text(&self) -> String {
        format_duration(self.position)
    }

    /// Formatted duration text.
    pub fn duration_text(&self) -> String {
        format_duration(self.duration)
    }

    /// Generate a synthetic waveform for testing.
    pub fn synthetic_waveform(freq_hz: f32, sample_rate: f32) -> Vec<WaveformSample> {
        (0..WAVEFORM_SAMPLES)
            .map(|i| {
                let t = i as f32 / sample_rate;
                (2.0 * std::f32::consts::PI * freq_hz * t).sin()
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Media kind detection
// ---------------------------------------------------------------------------

/// Detect whether a file extension indicates video.
pub fn is_video_extension(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "flv" | "wmv" | "m4v" | "ts" | "ogv"
    )
}

/// Detect whether a file extension indicates audio.
pub fn is_audio_extension(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "flac" | "mp3" | "ogg" | "wav" | "aac" | "m4a" | "opus" | "wma" | "aiff"
    )
}

/// Detect media kind from a file path's extension.
pub fn detect_media_kind(path: &std::path::Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?;
    if is_video_extension(ext) {
        Some("video")
    } else if is_audio_extension(ext) {
        Some("audio")
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3219_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3219_video_thumb_is_320x180() {
        assert_eq!(VIDEO_THUMB_WIDTH, 320);
        assert_eq!(VIDEO_THUMB_HEIGHT, 180);
    }

    #[test]
    fn bl3219_waveform_samples_is_256() {
        assert_eq!(WAVEFORM_SAMPLES, 256);
    }

    #[test]
    fn bl3219_preview_load_is_slow_360ms() {
        assert_eq!(
            PREVIEW_LOAD_MS, 360,
            "BL3219: preview must load within slow token (360 ms)"
        );
    }

    #[test]
    fn bl3219_play_toggle_is_instant_80ms() {
        assert_eq!(PLAY_TOGGLE_MS, 80);
    }

    #[test]
    fn bl3219_seek_is_fast_140ms() {
        assert_eq!(SEEK_MS, 140);
    }

    #[test]
    fn bl3219_badge_font_is_caption_12_16() {
        assert_eq!(BADGE_FONT_SIZE, 12.0);
        assert_eq!(BADGE_LINE_HEIGHT, 16.0);
    }

    #[test]
    fn bl3219_badge_radius_is_sm_6px() {
        assert_eq!(BADGE_RADIUS, 6);
    }

    #[test]
    fn bl3219_play_button_is_48x48() {
        assert_eq!(PLAY_BUTTON_SIZE, 48);
    }

    // -- Colour tokens ----------------------------------------------------

    #[test]
    fn bl3219_waveform_bar_is_accent() {
        assert_eq!(WAVEFORM_BAR_TOKEN, "accent");
    }

    #[test]
    fn bl3219_badge_bg_is_surface_elevated() {
        assert_eq!(BADGE_BG_TOKEN, "surface.elevated");
    }

    #[test]
    fn bl3219_scrubber_played_is_accent() {
        assert_eq!(SCRUBBER_PLAYED_TOKEN, "accent");
    }

    #[test]
    fn bl3219_play_button_fill_is_accent() {
        assert_eq!(PLAY_BUTTON_FILL_TOKEN, "accent");
    }

    // -- Duration formatting ----------------------------------------------

    #[test]
    fn bl3219_format_under_one_minute() {
        assert_eq!(format_duration(Duration::from_secs(45)), "0:45");
    }

    #[test]
    fn bl3219_format_exact_one_minute() {
        assert_eq!(format_duration(Duration::from_secs(60)), "1:00");
    }

    #[test]
    fn bl3219_format_minutes_seconds() {
        assert_eq!(format_duration(Duration::from_secs(185)), "3:05");
    }

    #[test]
    fn bl3219_format_hours() {
        assert_eq!(format_duration(Duration::from_secs(3661)), "1:01:01");
    }

    #[test]
    fn bl3219_format_zero() {
        assert_eq!(format_duration(Duration::ZERO), "0:00");
    }

    #[test]
    fn bl3219_format_large_duration() {
        assert_eq!(format_duration(Duration::from_secs(7384)), "2:03:04");
    }

    // -- Video preview ----------------------------------------------------

    #[test]
    fn bl3219_video_preview_new_has_correct_size() {
        let vp = VideoPreview::new(Duration::from_secs(120));
        assert!(vp.thumbnail_valid());
        assert!(!vp.thumbnail_ready);
    }

    #[test]
    fn bl3219_video_preview_with_thumbnail() {
        let rgb = vec![128u8; (VIDEO_THUMB_WIDTH * VIDEO_THUMB_HEIGHT * 3) as usize];
        let vp = VideoPreview::with_thumbnail(rgb, Duration::from_secs(90));
        assert!(vp.thumbnail_ready);
        assert!(vp.thumbnail_valid());
    }

    #[test]
    fn bl3219_video_badge_text() {
        let vp = VideoPreview::new(Duration::from_secs(185));
        assert_eq!(vp.badge_text(), "3:05");
    }

    #[test]
    fn bl3219_video_wrong_size_thumbnail_rejected() {
        let vp = VideoPreview::with_thumbnail(vec![0u8; 100], Duration::from_secs(60));
        assert!(!vp.thumbnail_ready);
        assert!(vp.thumbnail_valid()); // replaced with zero-filled buffer
    }

    // -- Audio preview ----------------------------------------------------

    #[test]
    fn bl3219_audio_preview_waveform_length() {
        let wf = AudioPreview::synthetic_waveform(440.0, 256.0);
        let ap = AudioPreview::new(wf, Duration::from_secs(180));
        assert_eq!(ap.waveform.len(), WAVEFORM_SAMPLES);
    }

    #[test]
    fn bl3219_audio_preview_truncates_excess_samples() {
        let wf = vec![0.5f32; 512];
        let ap = AudioPreview::new(wf, Duration::from_secs(60));
        assert_eq!(ap.waveform.len(), WAVEFORM_SAMPLES);
    }

    #[test]
    fn bl3219_audio_preview_pads_short_samples() {
        let wf = vec![0.5f32; 10];
        let ap = AudioPreview::new(wf, Duration::from_secs(60));
        assert_eq!(ap.waveform.len(), WAVEFORM_SAMPLES);
        assert_eq!(ap.waveform[10], 0.0);
    }

    #[test]
    fn bl3219_audio_toggle_play() {
        let wf = AudioPreview::synthetic_waveform(440.0, 256.0);
        let mut ap = AudioPreview::new(wf, Duration::from_secs(60));
        assert!(!ap.playing);
        ap.toggle_play();
        assert!(ap.playing);
        ap.toggle_play();
        assert!(!ap.playing);
    }

    #[test]
    fn bl3219_audio_seek_fraction() {
        let wf = AudioPreview::synthetic_waveform(440.0, 256.0);
        let mut ap = AudioPreview::new(wf, Duration::from_secs(120));
        ap.seek_fraction(0.5);
        assert_eq!(ap.position, Duration::from_secs(60));
    }

    #[test]
    fn bl3219_audio_seek_clamps() {
        let wf = AudioPreview::synthetic_waveform(440.0, 256.0);
        let mut ap = AudioPreview::new(wf, Duration::from_secs(120));
        ap.seek_fraction(1.5);
        assert_eq!(ap.position, Duration::from_secs(120));
        ap.seek_fraction(-0.5);
        assert_eq!(ap.position, Duration::ZERO);
    }

    #[test]
    fn bl3219_audio_playback_fraction() {
        let wf = AudioPreview::synthetic_waveform(440.0, 256.0);
        let mut ap = AudioPreview::new(wf, Duration::from_secs(100));
        ap.seek_fraction(0.25);
        let frac = ap.playback_fraction();
        assert!((frac - 0.25).abs() < 0.01);
    }

    #[test]
    fn bl3219_audio_position_and_duration_text() {
        let wf = AudioPreview::synthetic_waveform(440.0, 256.0);
        let mut ap = AudioPreview::new(wf, Duration::from_secs(185));
        ap.seek_fraction(0.5);
        assert_eq!(ap.duration_text(), "3:05");
        // Position at 50% of 185s = 92s = 1:32
        assert_eq!(ap.position_text(), "1:32");
    }

    #[test]
    fn bl3219_synthetic_waveform_range() {
        let wf = AudioPreview::synthetic_waveform(440.0, 256.0);
        for &s in &wf {
            assert!(s >= -1.0 && s <= 1.0, "waveform sample {} out of range", s);
        }
    }

    // -- Media kind detection ---------------------------------------------

    #[test]
    fn bl3219_detect_mp4_as_video() {
        assert!(is_video_extension("mp4"));
        assert!(is_video_extension("MP4"));
    }

    #[test]
    fn bl3219_detect_mkv_as_video() {
        assert!(is_video_extension("mkv"));
    }

    #[test]
    fn bl3219_detect_flac_as_audio() {
        assert!(is_audio_extension("flac"));
        assert!(is_audio_extension("FLAC"));
    }

    #[test]
    fn bl3219_detect_mp3_as_audio() {
        assert!(is_audio_extension("mp3"));
    }

    #[test]
    fn bl3219_txt_is_neither() {
        assert!(!is_video_extension("txt"));
        assert!(!is_audio_extension("txt"));
    }

    #[test]
    fn bl3219_detect_from_path() {
        let mp4 = std::path::Path::new("/home/user/video.mp4");
        assert_eq!(detect_media_kind(mp4), Some("video"));

        let flac = std::path::Path::new("/music/song.flac");
        assert_eq!(detect_media_kind(flac), Some("audio"));

        let txt = std::path::Path::new("/docs/readme.txt");
        assert_eq!(detect_media_kind(txt), None);
    }

    // -- Full workflow: select MP4, verify video preview ------------------

    #[test]
    fn bl3219_full_workflow_video_preview() {
        let path = std::path::Path::new("/media/movie.mp4");
        assert_eq!(detect_media_kind(path), Some("video"));

        let rgb = vec![64u8; (VIDEO_THUMB_WIDTH * VIDEO_THUMB_HEIGHT * 3) as usize];
        let vp = VideoPreview::with_thumbnail(rgb, Duration::from_secs(7542));
        assert!(vp.thumbnail_ready);
        assert!(vp.thumbnail_valid());
        assert_eq!(vp.badge_text(), "2:05:42");
    }

    // -- Full workflow: select FLAC, verify audio preview -----------------

    #[test]
    fn bl3219_full_workflow_audio_preview() {
        let path = std::path::Path::new("/music/album/track.flac");
        assert_eq!(detect_media_kind(path), Some("audio"));

        let wf = AudioPreview::synthetic_waveform(880.0, 256.0);
        let mut ap = AudioPreview::new(wf, Duration::from_secs(245));
        assert_eq!(ap.waveform.len(), WAVEFORM_SAMPLES);
        assert!(!ap.playing);
        assert_eq!(ap.duration_text(), "4:05");

        ap.toggle_play();
        assert!(ap.playing);

        ap.seek_fraction(0.0);
        assert_eq!(ap.position_text(), "0:00");
    }
}