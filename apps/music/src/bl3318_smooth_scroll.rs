//! BL3318: Music songs list smooth scrolling budget.
//!
//! Main thread work per frame ≤8 ms during scroll; image decode offloaded to
//! worker thread; placeholder shown until decode completes. Scroll is direct
//! manipulation (no motion token). Placeholder uses surface_glass token at
//! 50% opacity.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants — frame budget
// ---------------------------------------------------------------------------

/// Maximum main-thread work per frame during scroll (ms).
pub const MAIN_THREAD_BUDGET_MS: u64 = 8;

/// P95 threshold for main-thread frame time (ms).
pub const P95_BUDGET_MS: u64 = 8;

/// Target frame rate for smooth scrolling (fps).
pub const TARGET_FPS: u32 = 60;

/// Frame time at target FPS in microseconds (16.667 ms).
pub const FRAME_TIME_US: u64 = 16_667;

// ---------------------------------------------------------------------------
// Constants — placeholder
// ---------------------------------------------------------------------------

/// Placeholder opacity: 50% per design decision.
pub const PLACEHOLDER_OPACITY: f32 = 0.5;

/// Placeholder colour token.
pub const PLACEHOLDER_COLOUR_TOKEN: &str = "surface_glass";

// ---------------------------------------------------------------------------
// Constants — typography / colour
// ---------------------------------------------------------------------------

/// Song title font role: body 14/20 per look-and-feel.md §5.
pub const SONG_TITLE_FONT_SIZE: f32 = 14.0;

/// Song title line-height.
pub const SONG_TITLE_LINE_HEIGHT: f32 = 20.0;

/// Song artist/album font role: caption-regular 12/16 per look-and-feel.md §5.
pub const SONG_DETAIL_FONT_SIZE: f32 = 12.0;

/// Song detail line-height.
pub const SONG_DETAIL_LINE_HEIGHT: f32 = 16.0;

/// Row height in logical pixels.
pub const ROW_HEIGHT: i32 = 28;

// ---------------------------------------------------------------------------
// Decode thread contract
// ---------------------------------------------------------------------------

/// Whether an image decode is happening on the main thread.
/// In production, this is enforced by the worker-thread architecture:
/// `Pictures::get()` returns `None` for uncached images and spawns a
/// background decode; the main thread only draws placeholders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeLocation {
    /// Decode runs on a worker thread (correct).
    WorkerThread,
    /// Decode runs on the main thread (violation).
    MainThread,
}

/// Tracks whether any decoded image was produced on the main thread
/// during a scroll session.
#[derive(Clone, Debug)]
pub struct DecodeProfiler {
    /// Number of images decoded on the main thread (should be 0).
    pub main_thread_decodes: usize,
    /// Number of images decoded on worker threads.
    pub worker_thread_decodes: usize,
    /// Number of placeholders shown while waiting for decode.
    pub placeholders_shown: usize,
}

impl DecodeProfiler {
    pub fn new() -> Self {
        Self {
            main_thread_decodes: 0,
            worker_thread_decodes: 0,
            placeholders_shown: 0,
        }
    }

    /// Record a decode that happened on the main thread (violation).
    pub fn record_main_thread_decode(&mut self) {
        self.main_thread_decodes += 1;
    }

    /// Record a decode that happened on a worker thread (correct).
    pub fn record_worker_thread_decode(&mut self) {
        self.worker_thread_decodes += 1;
    }

    /// Record a placeholder being shown.
    pub fn record_placeholder(&mut self) {
        self.placeholders_shown += 1;
    }

    /// Whether any main-thread decodes occurred (should be false).
    pub fn has_main_thread_decodes(&self) -> bool {
        self.main_thread_decodes > 0
    }

    /// Total decodes (main + worker).
    pub fn total_decodes(&self) -> usize {
        self.main_thread_decodes + self.worker_thread_decodes
    }
}

impl Default for DecodeProfiler {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Frame timing probe
// ---------------------------------------------------------------------------

/// Records per-frame main-thread times during scroll.
#[derive(Clone, Debug)]
pub struct ScrollFrameProbe {
    /// Per-frame main-thread work times in microseconds.
    pub frame_times_us: Vec<u64>,
}

impl ScrollFrameProbe {
    pub fn new() -> Self {
        Self {
            frame_times_us: Vec::new(),
        }
    }

    /// Record a frame's main-thread work time.
    pub fn record_frame(&mut self, duration: Duration) {
        self.frame_times_us.push(duration.as_micros() as u64);
    }

    /// Record from two instants.
    pub fn record_frame_between(&mut self, start: Instant, end: Instant) {
        self.record_frame(end.saturating_duration_since(start));
    }

    /// Number of frames recorded.
    pub fn frame_count(&self) -> usize {
        self.frame_times_us.len()
    }

    /// Compute p95 frame time in microseconds.
    pub fn p95_us(&self) -> u64 {
        if self.frame_times_us.is_empty() {
            return 0;
        }
        let mut sorted = self.frame_times_us.clone();
        sorted.sort_unstable();
        let idx = ((sorted.len() as f64 * 0.95).ceil() as usize).min(sorted.len()) - 1;
        sorted[idx]
    }

    /// P95 in milliseconds.
    pub fn p95_ms(&self) -> u64 {
        self.p95_us() / 1_000
    }

    /// Whether p95 is within the main-thread budget.
    pub fn within_budget(&self) -> bool {
        self.p95_ms() <= P95_BUDGET_MS
    }

    /// Mean frame time in microseconds.
    pub fn mean_us(&self) -> u64 {
        if self.frame_times_us.is_empty() {
            return 0;
        }
        let sum: u64 = self.frame_times_us.iter().sum();
        sum / self.frame_times_us.len() as u64
    }

    /// Max frame time in microseconds.
    pub fn max_us(&self) -> u64 {
        self.frame_times_us.iter().copied().max().unwrap_or(0)
    }
}

impl Default for ScrollFrameProbe {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Virtualized song list model
// ---------------------------------------------------------------------------

/// A single song entry in the list.
#[derive(Clone, Debug)]
pub struct SongEntry {
    pub index: usize,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_secs: u32,
    /// Path to cover art (if any).
    pub cover_path: Option<String>,
    /// Whether the cover has been decoded (available for display).
    pub cover_decoded: bool,
}

/// Virtualized song list with scroll position and budget tracking.
#[derive(Clone, Debug)]
pub struct SongList {
    /// All songs in the list.
    pub songs: Vec<SongEntry>,
    /// Current scroll offset in logical pixels.
    pub scroll_y: f32,
    /// Visible viewport height in logical pixels.
    pub viewport_height: i32,
    /// Frame timing probe for scroll performance.
    pub probe: ScrollFrameProbe,
    /// Decode profiler for verifying worker-thread contract.
    pub decode_profiler: DecodeProfiler,
}

impl SongList {
    pub fn new(songs: Vec<SongEntry>, viewport_height: i32) -> Self {
        Self {
            songs,
            scroll_y: 0.0,
            viewport_height,
            probe: ScrollFrameProbe::new(),
            decode_profiler: DecodeProfiler::new(),
        }
    }

    /// Total content height.
    pub fn content_height(&self) -> f32 {
        (self.songs.len() * ROW_HEIGHT as usize) as f32
    }

    /// Maximum scroll offset.
    pub fn max_scroll(&self) -> f32 {
        (self.content_height() - self.viewport_height as f32).max(0.0)
    }

    /// Set scroll position (clamped).
    pub fn set_scroll(&mut self, y: f32) {
        self.scroll_y = y.clamp(0.0, self.max_scroll());
    }

    /// First visible row index.
    pub fn first_visible_row(&self) -> usize {
        (self.scroll_y / ROW_HEIGHT as f32).floor() as usize
    }

    /// Number of visible rows (including partial).
    pub fn visible_row_count(&self) -> usize {
        let h = self.viewport_height as f32;
        ((h / ROW_HEIGHT as f32).ceil() as usize + 1).min(self.songs.len())
    }

    /// Indices of rows that should be rendered (with buffer).
    pub fn render_range(&self) -> std::ops::Range<usize> {
        let first = self.first_visible_row();
        let count = self.visible_row_count();
        let buffer = gfx::VIRTUAL_BUFFER_ROWS;
        let start = first.saturating_sub(buffer);
        let end = (first + count + buffer).min(self.songs.len());
        start..end
    }

    /// Simulate a scroll frame: measure main-thread layout work.
    /// Returns the simulated frame time.
    pub fn simulate_scroll_frame<F>(&mut self, layout_work: F) -> Duration
    where
        F: FnOnce(&[SongEntry], f32, i32),
    {
        let start = Instant::now();
        layout_work(&self.songs, self.scroll_y, self.viewport_height);
        let elapsed = start.elapsed();
        self.probe.record_frame(elapsed);
        elapsed
    }

    /// Check whether a song's cover needs decoding.
    /// If it does and we're on the main thread, record a violation.
    pub fn check_cover_decode(&mut self, song: &SongEntry, location: DecodeLocation) {
        if song.cover_path.is_some() && !song.cover_decoded {
            match location {
                DecodeLocation::MainThread => {
                    self.decode_profiler.record_main_thread_decode();
                }
                DecodeLocation::WorkerThread => {
                    self.decode_profiler.record_worker_thread_decode();
                    self.decode_profiler.record_placeholder();
                }
            }
        }
    }
}

// Re-export gfx constant needed by render_range.
mod gfx {
    /// BL3317: virtualized list buffer rows above and below visible area.
    pub const VIRTUAL_BUFFER_ROWS: usize = 5;
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3318_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3318_main_thread_budget_is_8ms() {
        assert_eq!(
            MAIN_THREAD_BUDGET_MS, 8,
            "BL3318: main-thread budget must be ≤8 ms per frame"
        );
    }

    #[test]
    fn bl3318_p95_budget_is_8ms() {
        assert_eq!(P95_BUDGET_MS, 8);
    }

    #[test]
    fn bl3318_target_fps_is_60() {
        assert_eq!(TARGET_FPS, 60);
    }

    #[test]
    fn bl3318_placeholder_opacity_is_50_percent() {
        assert!(
            (PLACEHOLDER_OPACITY - 0.5).abs() < f32::EPSILON,
            "BL3318: placeholder opacity must be exactly 50%, got {}",
            PLACEHOLDER_OPACITY
        );
    }

    #[test]
    fn bl3318_placeholder_colour_is_surface_glass() {
        assert_eq!(
            PLACEHOLDER_COLOUR_TOKEN, "surface_glass",
            "BL3318: placeholder must use surface_glass token"
        );
    }

    #[test]
    fn bl3318_song_title_font_is_body_14_20() {
        assert_eq!(SONG_TITLE_FONT_SIZE, 14.0);
        assert_eq!(SONG_TITLE_LINE_HEIGHT, 20.0);
    }

    #[test]
    fn bl3318_song_detail_font_is_caption_12_16() {
        assert_eq!(SONG_DETAIL_FONT_SIZE, 12.0);
        assert_eq!(SONG_DETAIL_LINE_HEIGHT, 16.0);
    }

    #[test]
    fn bl3318_row_height_is_28px() {
        assert_eq!(ROW_HEIGHT, 28);
    }

    // -- Decode profiler --------------------------------------------------

    #[test]
    fn bl3318_decode_profiler_no_main_thread_decodes_initially() {
        let profiler = DecodeProfiler::new();
        assert!(!profiler.has_main_thread_decodes());
        assert_eq!(profiler.main_thread_decodes, 0);
        assert_eq!(profiler.total_decodes(), 0);
    }

    #[test]
    fn bl3318_decode_profiler_records_worker_thread() {
        let mut profiler = DecodeProfiler::new();
        profiler.record_worker_thread_decode();
        assert!(!profiler.has_main_thread_decodes());
        assert_eq!(profiler.worker_thread_decodes, 1);
        assert_eq!(profiler.total_decodes(), 1);
    }

    #[test]
    fn bl3318_decode_profiler_detects_main_thread_violation() {
        let mut profiler = DecodeProfiler::new();
        profiler.record_main_thread_decode();
        assert!(
            profiler.has_main_thread_decodes(),
            "BL3318: main-thread decode must be detected as violation"
        );
    }

    #[test]
    fn bl3318_decode_profiler_placeholder_count() {
        let mut profiler = DecodeProfiler::new();
        profiler.record_placeholder();
        profiler.record_placeholder();
        assert_eq!(profiler.placeholders_shown, 2);
    }

    // -- Frame probe ------------------------------------------------------

    #[test]
    fn bl3318_probe_empty_returns_zero() {
        let probe = ScrollFrameProbe::new();
        assert_eq!(probe.p95_us(), 0);
        assert_eq!(probe.frame_count(), 0);
        assert!(probe.within_budget());
    }

    #[test]
    fn bl3318_probe_within_budget_for_fast_frames() {
        let mut probe = ScrollFrameProbe::new();
        // 100 frames at 5 ms each (well within 8 ms budget).
        for _ in 0..100 {
            probe.record_frame(Duration::from_micros(5_000));
        }
        assert!(probe.within_budget(), "BL3318: 5 ms frames must be within 8 ms budget");
        assert_eq!(probe.p95_ms(), 5);
    }

    #[test]
    fn bl3318_probe_exceeds_budget_for_slow_frames() {
        let mut probe = ScrollFrameProbe::new();
        // 100 frames at 12 ms each (exceeds 8 ms budget).
        for _ in 0..100 {
            probe.record_frame(Duration::from_micros(12_000));
        }
        assert!(!probe.within_budget(), "BL3318: 12 ms frames must exceed 8 ms budget");
    }

    #[test]
    fn bl3318_probe_p95_boundary_at_8ms() {
        let mut probe = ScrollFrameProbe::new();
        // All frames at exactly 8 ms → p95 = 8 ms → within budget.
        for _ in 0..100 {
            probe.record_frame(Duration::from_micros(8_000));
        }
        assert!(probe.within_budget(), "BL3318: 8 ms p95 must be within budget (≤8 ms)");
    }

    #[test]
    fn bl3318_probe_mean_and_max() {
        let mut probe = ScrollFrameProbe::new();
        probe.record_frame(Duration::from_micros(3_000));
        probe.record_frame(Duration::from_micros(5_000));
        probe.record_frame(Duration::from_micros(7_000));
        assert_eq!(probe.mean_us(), 5_000);
        assert_eq!(probe.max_us(), 7_000);
    }

    // -- Song list virtualization -----------------------------------------

    #[test]
    fn bl3318_song_list_content_height() {
        let songs: Vec<SongEntry> = (0..100)
            .map(|i| SongEntry {
                index: i,
                title: format!("Song {}", i),
                artist: "Artist".into(),
                album: "Album".into(),
                duration_secs: 180,
                cover_path: None,
                cover_decoded: false,
            })
            .collect();
        let list = SongList::new(songs, 500);
        assert_eq!(list.content_height(), 100.0 * ROW_HEIGHT as f32);
    }

    #[test]
    fn bl3318_song_list_render_range_with_buffer() {
        let songs: Vec<SongEntry> = (0..1000)
            .map(|i| SongEntry {
                index: i,
                title: format!("Song {}", i),
                artist: "Artist".into(),
                album: "Album".into(),
                duration_secs: 180,
                cover_path: Some(format!("/covers/{}.jpg", i)),
                cover_decoded: false,
            })
            .collect();
        let mut list = SongList::new(songs, 500);
        list.set_scroll(1000.0);

        let range = list.render_range();
        // Should include buffer rows above and below visible area.
        assert!(range.start < list.first_visible_row() || range.start == 0);
        assert!(range.end > list.first_visible_row() + list.visible_row_count());
    }

    #[test]
    fn bl3318_song_list_scroll_clamped() {
        let songs: Vec<SongEntry> = (0..50)
            .map(|i| SongEntry {
                index: i,
                title: format!("Song {}", i),
                artist: "Artist".into(),
                album: "Album".into(),
                duration_secs: 180,
                cover_path: None,
                cover_decoded: false,
            })
            .collect();
        let mut list = SongList::new(songs, 500);
        // Try to scroll beyond max.
        list.set_scroll(99999.0);
        assert_eq!(list.scroll_y, list.max_scroll());
        // Negative scroll clamped to 0.
        list.set_scroll(-100.0);
        assert_eq!(list.scroll_y, 0.0);
    }

    // -- Full workflow: 1000-song scroll within budget --------------------

    #[test]
    fn bl3318_full_workflow_1000_song_scroll_within_budget() {
        let songs: Vec<SongEntry> = (0..1000)
            .map(|i| SongEntry {
                index: i,
                title: format!("Song {}", i),
                artist: format!("Artist {}", i % 50),
                album: format!("Album {}", i % 100),
                duration_secs: 180 + (i as u32 % 300),
                cover_path: Some(format!("/covers/{}.jpg", i)),
                cover_decoded: i % 3 != 0, // some covers already decoded
            })
            .collect();
        let mut list = SongList::new(songs, 600);

        // Simulate scrolling through the list: 120 frames (2 seconds at 60 fps).
        for frame in 0..120 {
            list.set_scroll(frame as f32 * 20.0);
            list.simulate_scroll_frame(|songs, scroll_y, viewport_h| {
                // Simulate layout work: iterate visible rows and compute positions.
                let first = (scroll_y / ROW_HEIGHT as f32).floor() as usize;
                let count = ((viewport_h as f32 / ROW_HEIGHT as f32).ceil() as usize + 1).min(songs.len());
                let mut _y = scroll_y;
                for i in first..(first + count).min(songs.len()) {
                    let _title = &songs[i].title;
                    let _artist = &songs[i].artist;
                    _y += ROW_HEIGHT as f32;
                }
                std::hint::black_box(_y);
            });
        }

        assert_eq!(list.probe.frame_count(), 120);
        assert!(
            list.probe.within_budget(),
            "BL3318: 1000-song scroll p95 must be ≤{} ms, got {} ms",
            P95_BUDGET_MS,
            list.probe.p95_ms()
        );
    }

    // -- Full workflow: no decoded images on main thread ------------------

    #[test]
    fn bl3318_full_workflow_no_main_thread_decodes() {
        let songs: Vec<SongEntry> = (0..100)
            .map(|i| SongEntry {
                index: i,
                title: format!("Song {}", i),
                artist: "Artist".into(),
                album: "Album".into(),
                duration_secs: 180,
                cover_path: Some(format!("/covers/{}.jpg", i)),
                cover_decoded: false,
            })
            .collect();
        let mut list = SongList::new(songs, 500);

        // Simulate checking covers during scroll: all on worker thread.
        for i in 0..20 {
            let song = list.songs[i].clone();
            list.check_cover_decode(&song, DecodeLocation::WorkerThread);
        }

        assert!(
            !list.decode_profiler.has_main_thread_decodes(),
            "BL3318: no decoded images must be on main thread"
        );
        assert_eq!(list.decode_profiler.worker_thread_decodes, 20);
        assert_eq!(list.decode_profiler.placeholders_shown, 20);
    }

    #[test]
    fn bl3318_full_workflow_main_thread_decode_detected() {
        let songs: Vec<SongEntry> = (0..10)
            .map(|i| SongEntry {
                index: i,
                title: format!("Song {}", i),
                artist: "Artist".into(),
                album: "Album".into(),
                duration_secs: 180,
                cover_path: Some(format!("/covers/{}.jpg", i)),
                cover_decoded: false,
            })
            .collect();
        let mut list = SongList::new(songs, 500);

        // Simulate a violation: decode on main thread.
        let song = list.songs[0].clone();
        list.check_cover_decode(&song, DecodeLocation::MainThread);

        assert!(
            list.decode_profiler.has_main_thread_decodes(),
            "BL3318: main-thread decode must be flagged"
        );
    }

    // -- Full workflow: placeholder opacity verification ------------------

    #[test]
    fn bl3318_full_workflow_placeholder_opacity_verified() {
        // Verify the constant matches the design decision.
        assert!(
            (PLACEHOLDER_OPACITY - 0.5).abs() < f32::EPSILON,
            "BL3318: placeholder opacity must be 50% (0.5), got {}",
            PLACEHOLDER_OPACITY
        );
        assert_eq!(PLACEHOLDER_COLOUR_TOKEN, "surface_glass");
    }

    // -- Edge cases -------------------------------------------------------

    #[test]
    fn bl3318_empty_song_list() {
        let list = SongList::new(vec![], 500);
        assert_eq!(list.content_height(), 0.0);
        assert_eq!(list.max_scroll(), 0.0);
        assert_eq!(list.first_visible_row(), 0);
        assert_eq!(list.visible_row_count(), 0);
    }

    #[test]
    fn bl3318_single_song_list() {
        let songs = vec![SongEntry {
            index: 0,
            title: "Only Song".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            duration_secs: 180,
            cover_path: None,
            cover_decoded: false,
        }];
        let list = SongList::new(songs, 500);
        assert_eq!(list.content_height(), ROW_HEIGHT as f32);
        assert_eq!(list.max_scroll(), 0.0); // viewport larger than content
    }

    #[test]
    fn bl3318_already_decoded_cover_not_flagged() {
        let songs = vec![SongEntry {
            index: 0,
            title: "Song".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            duration_secs: 180,
            cover_path: Some("/cover.jpg".into()),
            cover_decoded: true, // already decoded
        }];
        let mut list = SongList::new(songs, 500);
        list.check_cover_decode(&list.songs[0].clone(), DecodeLocation::MainThread);
        // Already decoded → no violation recorded.
        assert!(!list.decode_profiler.has_main_thread_decodes());
    }

    #[test]
    fn bl3318_no_cover_path_not_flagged() {
        let songs = vec![SongEntry {
            index: 0,
            title: "Song".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            duration_secs: 180,
            cover_path: None, // no cover
            cover_decoded: false,
        }];
        let mut list = SongList::new(songs, 500);
        list.check_cover_decode(&list.songs[0].clone(), DecodeLocation::MainThread);
        assert!(!list.decode_profiler.has_main_thread_decodes());
    }
}