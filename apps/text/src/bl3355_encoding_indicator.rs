//! BL3355: Text editor encoding and line-ending indicator model.
//!
//! Status bar shows active encoding (UTF-8, UTF-16LE, ISO-8859-1) and
//! line ending (LF, CRLF) as clickable labels. Clicking cycles encoding
//! or toggles LF/CRLF. Label uses caption-regular per look-and-feel.md §5
//! with `text.muted`. State change confirms with instant (80 ms) background
//! flash using `selected` token.

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Flash duration after state change: instant 80 ms per look-and-feel.md §9.
pub const FLASH_DURATION_MS: u64 = 80;

// ---------------------------------------------------------------------------
// Constants — typography / colour
// ---------------------------------------------------------------------------

/// Label font role: caption-regular 12/16 per look-and-feel.md §5.
pub const LABEL_FONT_SIZE: f32 = 12.0;

/// Label line-height.
pub const LABEL_LINE_HEIGHT: f32 = 16.0;

/// Default label colour token.
pub const LABEL_COLOUR_TOKEN: &str = "text.muted";

/// Flash background colour token.
pub const FLASH_COLOUR_TOKEN: &str = "selected";

// ---------------------------------------------------------------------------
// Encoding cycle model
// ---------------------------------------------------------------------------

/// Supported text encodings in cycle order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf16Le,
    Iso8859_1,
}

impl Encoding {
    /// Human-readable label for the status bar.
    pub fn label(self) -> &'static str {
        match self {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf16Le => "UTF-16LE",
            Encoding::Iso8859_1 => "ISO-8859-1",
        }
    }

    /// Cycle to the next encoding.
    pub fn next(self) -> Self {
        match self {
            Encoding::Utf8 => Encoding::Utf16Le,
            Encoding::Utf16Le => Encoding::Iso8859_1,
            Encoding::Iso8859_1 => Encoding::Utf8,
        }
    }

    /// Number of encodings in the cycle.
    pub const COUNT: usize = 3;
}

impl Default for Encoding {
    fn default() -> Self {
        Encoding::Utf8
    }
}

// ---------------------------------------------------------------------------
// Line ending toggle model
// ---------------------------------------------------------------------------

/// Supported line ending styles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

impl LineEnding {
    /// Human-readable label for the status bar.
    pub fn label(self) -> &'static str {
        match self {
            LineEnding::Lf => "LF",
            LineEnding::Crlf => "CRLF",
        }
    }

    /// Toggle between LF and CRLF.
    pub fn toggle(self) -> Self {
        match self {
            LineEnding::Lf => LineEnding::Crlf,
            LineEnding::Crlf => LineEnding::Lf,
        }
    }
}

impl Default for LineEnding {
    fn default() -> Self {
        LineEnding::Lf
    }
}

// ---------------------------------------------------------------------------
// Indicator state
// ---------------------------------------------------------------------------

/// Tracks the encoding/line-ending indicator state including flash timing.
#[derive(Clone, Debug)]
pub struct EncodingIndicator {
    /// Current encoding.
    pub encoding: Encoding,
    /// Current line ending.
    pub line_ending: LineEnding,
    /// When the encoding label was last clicked (for flash).
    pub encoding_flash_at: Option<Instant>,
    /// When the line-ending label was last clicked (for flash).
    pub line_ending_flash_at: Option<Instant>,
}

impl EncodingIndicator {
    /// Create a new indicator with default encoding (UTF-8) and line ending (LF).
    pub fn new() -> Self {
        Self {
            encoding: Encoding::default(),
            line_ending: LineEnding::default(),
            encoding_flash_at: None,
            line_ending_flash_at: None,
        }
    }

    /// Create an indicator with specific initial values.
    pub fn with(encoding: Encoding, line_ending: LineEnding) -> Self {
        Self {
            encoding,
            line_ending,
            encoding_flash_at: None,
            line_ending_flash_at: None,
        }
    }

    /// Click the encoding label: cycle to next encoding and start flash.
    pub fn click_encoding(&mut self, now: Instant) {
        self.encoding = self.encoding.next();
        self.encoding_flash_at = Some(now);
    }

    /// Click the line-ending label: toggle LF/CRLF and start flash.
    pub fn click_line_ending(&mut self, now: Instant) {
        self.line_ending = self.line_ending.toggle();
        self.line_ending_flash_at = Some(now);
    }

    /// Whether the encoding flash is currently visible at the given time.
    pub fn encoding_flash_visible(&self, now: Instant) -> bool {
        self.encoding_flash_at
            .map(|t| now.duration_since(t).as_millis() as u64 <= FLASH_DURATION_MS)
            .unwrap_or(false)
    }

    /// Whether the line-ending flash is currently visible at the given time.
    pub fn line_ending_flash_visible(&self, now: Instant) -> bool {
        self.line_ending_flash_at
            .map(|t| now.duration_since(t).as_millis() as u64 <= FLASH_DURATION_MS)
            .unwrap_or(false)
    }

    /// The current encoding label text.
    pub fn encoding_label(&self) -> &'static str {
        self.encoding.label()
    }

    /// The current line-ending label text.
    pub fn line_ending_label(&self) -> &'static str {
        self.line_ending.label()
    }
}

impl Default for EncodingIndicator {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3355_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3355_flash_duration_is_instant_80ms() {
        assert_eq!(
            FLASH_DURATION_MS, 80,
            "BL3355: flash must use instant (80 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3355_label_font_is_caption_12_16() {
        assert_eq!(LABEL_FONT_SIZE, 12.0);
        assert_eq!(LABEL_LINE_HEIGHT, 16.0);
    }

    #[test]
    fn bl3355_label_colour_is_text_muted() {
        assert_eq!(LABEL_COLOUR_TOKEN, "text.muted");
    }

    #[test]
    fn bl3355_flash_colour_is_selected() {
        assert_eq!(FLASH_COLOUR_TOKEN, "selected");
    }

    // -- Encoding labels --------------------------------------------------

    #[test]
    fn bl3355_encoding_labels() {
        assert_eq!(Encoding::Utf8.label(), "UTF-8");
        assert_eq!(Encoding::Utf16Le.label(), "UTF-16LE");
        assert_eq!(Encoding::Iso8859_1.label(), "ISO-8859-1");
    }

    #[test]
    fn bl3355_encoding_cycle_order() {
        let mut enc = Encoding::Utf8;
        assert_eq!(enc.next(), Encoding::Utf16Le);
        enc = enc.next();
        assert_eq!(enc.next(), Encoding::Iso8859_1);
        enc = enc.next();
        assert_eq!(enc.next(), Encoding::Utf8); // wraps
    }

    #[test]
    fn bl3355_encoding_count() {
        assert_eq!(Encoding::COUNT, 3);
    }

    // -- Line ending labels -----------------------------------------------

    #[test]
    fn bl3355_line_ending_labels() {
        assert_eq!(LineEnding::Lf.label(), "LF");
        assert_eq!(LineEnding::Crlf.label(), "CRLF");
    }

    #[test]
    fn bl3355_line_ending_toggle() {
        assert_eq!(LineEnding::Lf.toggle(), LineEnding::Crlf);
        assert_eq!(LineEnding::Crlf.toggle(), LineEnding::Lf);
    }

    // -- Indicator defaults -----------------------------------------------

    #[test]
    fn bl3355_default_is_utf8_lf() {
        let ind = EncodingIndicator::new();
        assert_eq!(ind.encoding, Encoding::Utf8);
        assert_eq!(ind.line_ending, LineEnding::Lf);
        assert!(ind.encoding_flash_at.is_none());
        assert!(ind.line_ending_flash_at.is_none());
    }

    // -- Click encoding ---------------------------------------------------

    #[test]
    fn bl3355_click_encoding_cycles_and_flashes() {
        let mut ind = EncodingIndicator::new();
        let now = Instant::now();
        ind.click_encoding(now);
        assert_eq!(ind.encoding, Encoding::Utf16Le);
        assert_eq!(ind.encoding_flash_at, Some(now));
        assert!(ind.encoding_flash_visible(now));
    }

    #[test]
    fn bl3355_click_encoding_full_cycle() {
        let mut ind = EncodingIndicator::new();
        let t0 = Instant::now();

        ind.click_encoding(t0);
        assert_eq!(ind.encoding_label(), "UTF-16LE");

        ind.click_encoding(t0 + Duration::from_millis(100));
        assert_eq!(ind.encoding_label(), "ISO-8859-1");

        ind.click_encoding(t0 + Duration::from_millis(200));
        assert_eq!(ind.encoding_label(), "UTF-8"); // wrapped
    }

    // -- Click line ending ------------------------------------------------

    #[test]
    fn bl3355_click_line_ending_toggles_and_flashes() {
        let mut ind = EncodingIndicator::new();
        let now = Instant::now();
        ind.click_line_ending(now);
        assert_eq!(ind.line_ending, LineEnding::Crlf);
        assert_eq!(ind.line_ending_flash_at, Some(now));
        assert!(ind.line_ending_flash_visible(now));
    }

    #[test]
    fn bl3355_click_line_ending_round_trip() {
        let mut ind = EncodingIndicator::new();
        let t0 = Instant::now();

        ind.click_line_ending(t0);
        assert_eq!(ind.line_ending_label(), "CRLF");

        ind.click_line_ending(t0 + Duration::from_millis(100));
        assert_eq!(ind.line_ending_label(), "LF");
    }

    // -- Flash visibility -------------------------------------------------

    #[test]
    fn bl3355_flash_visible_within_duration() {
        let mut ind = EncodingIndicator::new();
        let t0 = Instant::now();
        ind.click_encoding(t0);

        // At t0: visible.
        assert!(ind.encoding_flash_visible(t0));
        // At t0 + 40ms: still visible.
        assert!(ind.encoding_flash_visible(t0 + Duration::from_millis(40)));
        // At t0 + 80ms: still visible (boundary).
        assert!(ind.encoding_flash_visible(t0 + Duration::from_millis(80)));
        // At t0 + 81ms: no longer visible.
        assert!(!ind.encoding_flash_visible(t0 + Duration::from_millis(81)));
    }

    #[test]
    fn bl3355_flash_not_visible_before_click() {
        let ind = EncodingIndicator::new();
        let now = Instant::now();
        assert!(!ind.encoding_flash_visible(now));
        assert!(!ind.line_ending_flash_visible(now));
    }

    #[test]
    fn bl3355_line_ending_flash_timing() {
        let mut ind = EncodingIndicator::new();
        let t0 = Instant::now();
        ind.click_line_ending(t0);

        assert!(ind.line_ending_flash_visible(t0 + Duration::from_millis(79)));
        assert!(!ind.line_ending_flash_visible(t0 + Duration::from_millis(81)));
    }

    // -- Independent flash timers -----------------------------------------

    #[test]
    fn bl3355_encoding_and_line_ending_flash_independent() {
        let mut ind = EncodingIndicator::new();
        let t0 = Instant::now();

        ind.click_encoding(t0);
        ind.click_line_ending(t0 + Duration::from_millis(50));

        // At t0+50ms: encoding flash still visible, line-ending just started.
        assert!(ind.encoding_flash_visible(t0 + Duration::from_millis(50)));
        assert!(ind.line_ending_flash_visible(t0 + Duration::from_millis(50)));

        // At t0+90ms: encoding flash expired, line-ending still visible.
        assert!(!ind.encoding_flash_visible(t0 + Duration::from_millis(90)));
        assert!(ind.line_ending_flash_visible(t0 + Duration::from_millis(90)));

        // At t0+131ms: both expired.
        assert!(!ind.encoding_flash_visible(t0 + Duration::from_millis(131)));
        assert!(!ind.line_ending_flash_visible(t0 + Duration::from_millis(131)));
    }

    // -- Full workflow: open UTF-8 LF, click encoding → UTF-16LE ----------

    #[test]
    fn bl3355_full_workflow_encoding_change() {
        let mut ind = EncodingIndicator::with(Encoding::Utf8, LineEnding::Lf);
        assert_eq!(ind.encoding_label(), "UTF-8");

        let now = Instant::now();
        ind.click_encoding(now);

        assert_eq!(
            ind.encoding_label(),
            "UTF-16LE",
            "BL3355: clicking encoding must cycle to UTF-16LE"
        );
        assert!(
            ind.encoding_flash_visible(now),
            "BL3355: flash must be visible immediately after click"
        );
        assert!(
            ind.encoding_flash_visible(now + Duration::from_millis(80)),
            "BL3355: flash must persist for full 80 ms"
        );
        assert!(
            !ind.encoding_flash_visible(now + Duration::from_millis(81)),
            "BL3355: flash must expire after 80 ms"
        );
    }

    // -- Full workflow: click line-ending → CRLF --------------------------

    #[test]
    fn bl3355_full_workflow_line_ending_change() {
        let mut ind = EncodingIndicator::with(Encoding::Utf8, LineEnding::Lf);
        assert_eq!(ind.line_ending_label(), "LF");

        let now = Instant::now();
        ind.click_line_ending(now);

        assert_eq!(
            ind.line_ending_label(),
            "CRLF",
            "BL3355: clicking line-ending must toggle to CRLF"
        );
        assert!(ind.line_ending_flash_visible(now));
    }

    // -- Full workflow: both indicators changed independently -------------

    #[test]
    fn bl3355_full_workflow_both_indicators() {
        let mut ind = EncodingIndicator::new();
        let t0 = Instant::now();

        // Change encoding to UTF-16LE.
        ind.click_encoding(t0);
        assert_eq!(ind.encoding_label(), "UTF-16LE");
        assert_eq!(ind.line_ending_label(), "LF"); // unchanged

        // Change line ending to CRLF.
        ind.click_line_ending(t0 + Duration::from_millis(100));
        assert_eq!(ind.encoding_label(), "UTF-16LE"); // unchanged
        assert_eq!(ind.line_ending_label(), "CRLF");

        // Verify both flashes are independent.
        assert!(!ind.encoding_flash_visible(t0 + Duration::from_millis(100)));
        assert!(ind.line_ending_flash_visible(t0 + Duration::from_millis(100)));
    }
}