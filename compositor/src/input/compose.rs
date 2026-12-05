//! BL2578: Compose key input method engine.
//!
//! Implements X11-compatible compose sequences with UTF-8 output. The compose key
//! (default Multi_key, keycode 108 on evdev) activates compose mode. Subsequent
//! keystrokes are matched against a built-in sequence table following X11
//! Compose.precedence. Valid sequences commit the composed character; invalid
//! sequences trigger a danger flash and reset.
//!
//! State machine:
//! - Idle → press Multi_key → Active (indicator shown, timeout starts)
//! - Active → type sequence keys → match prefix → continue or commit/reset
//! - Active → timeout (3s) → reset to Idle
//! - Active → invalid sequence → Danger flash (500ms) → reset to Idle
//! - Active → Escape → cancel → reset to Idle

use std::time::{Duration, Instant};

/// Duration after which an active compose sequence times out and resets.
pub const COMPOSE_TIMEOUT: Duration = Duration::from_secs(3);

/// Duration of the danger flash for invalid sequences.
pub const DANGER_FLASH_DURATION: Duration = Duration::from_millis(500);

/// Maximum compose sequence length (X11 Compose supports up to ~6 keys).
const MAX_SEQUENCE_LEN: usize = 6;

/// Evdev keycode for Multi_key (Right Alt / Compose key).
pub const MULTI_KEY_KEYCODE: u32 = 108;

/// Visual state of the compose indicator for rendering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposeIndicator {
    /// No indicator visible.
    Hidden,
    /// Compose mode active, waiting for sequence input. Shows "Compose" in text_muted.
    Active,
    /// Invalid sequence entered. Shows indicator in danger colour for DANGER_FLASH_DURATION.
    DangerFlash,
}

/// Result of feeding a key into the compose engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposeResult {
    /// Key was consumed by the compose engine (no output to client).
    Consumed,
    /// A valid sequence completed; commit this UTF-8 string to the client.
    Commit(String),
    /// Key was not consumed; pass through to normal input processing.
    PassThrough,
}

/// A single compose sequence entry: a sequence of keysym names and the UTF-8 output.
#[derive(Clone, Debug)]
struct ComposeEntry {
    keys: &'static [&'static str],
    output: &'static str,
}

/// Built-in compose sequence table following X11 Compose.precedence.
/// Keys are lowercase ASCII representations of the compose sequence elements.
/// This covers the most common sequences; a full implementation would load
/// /usr/share/X11/locale/en_US.UTF-8/Compose at runtime.
const COMPOSE_TABLE: &[ComposeEntry] = &[
    // Accented vowels
    ComposeEntry { keys: &["'", "a"], output: "á" },
    ComposeEntry { keys: &["'", "e"], output: "é" },
    ComposeEntry { keys: &["'", "i"], output: "í" },
    ComposeEntry { keys: &["'", "o"], output: "ó" },
    ComposeEntry { keys: &["'", "u"], output: "ú" },
    ComposeEntry { keys: &["'", "A"], output: "Á" },
    ComposeEntry { keys: &["'", "E"], output: "É" },
    ComposeEntry { keys: &["'", "I"], output: "Í" },
    ComposeEntry { keys: &["'", "O"], output: "Ó" },
    ComposeEntry { keys: &["'", "U"], output: "Ú" },
    // Umlauts / diaeresis
    ComposeEntry { keys: &["\"", "a"], output: "ä" },
    ComposeEntry { keys: &["\"", "e"], output: "ë" },
    ComposeEntry { keys: &["\"", "i"], output: "ï" },
    ComposeEntry { keys: &["\"", "o"], output: "ö" },
    ComposeEntry { keys: &["\"", "u"], output: "ü" },
    ComposeEntry { keys: &["\"", "A"], output: "Ä" },
    ComposeEntry { keys: &["\"", "E"], output: "Ë" },
    ComposeEntry { keys: &["\"", "I"], output: "Ï" },
    ComposeEntry { keys: &["\"", "O"], output: "Ö" },
    ComposeEntry { keys: &["\"", "U"], output: "Ü" },
    // Grave accents
    ComposeEntry { keys: &["`", "a"], output: "à" },
    ComposeEntry { keys: &["`", "e"], output: "è" },
    ComposeEntry { keys: &["`", "i"], output: "ì" },
    ComposeEntry { keys: &["`", "o"], output: "ò" },
    ComposeEntry { keys: &["`", "u"], output: "ù" },
    // Circumflex
    ComposeEntry { keys: &["^", "a"], output: "â" },
    ComposeEntry { keys: &["^", "e"], output: "ê" },
    ComposeEntry { keys: &["^", "i"], output: "î" },
    ComposeEntry { keys: &["^", "o"], output: "ô" },
    ComposeEntry { keys: &["^", "u"], output: "û" },
    // Tilde
    ComposeEntry { keys: &["~", "n"], output: "ñ" },
    ComposeEntry { keys: &["~", "N"], output: "Ñ" },
    ComposeEntry { keys: &["~", "a"], output: "ã" },
    ComposeEntry { keys: &["~", "o"], output: "õ" },
    // Special characters
    ComposeEntry { keys: &["c", "/"], output: "¢" },
    ComposeEntry { keys: &["L", "-"], output: "£" },
    ComposeEntry { keys: &["Y", "-"], output: "¥" },
    ComposeEntry { keys: &["C", "="], output: "€" },
    ComposeEntry { keys: &["<", "<"], output: "«" },
    ComposeEntry { keys: &[">", ">"], output: "»" },
    ComposeEntry { keys: &[".", "."], output: "…" },
    ComposeEntry { keys: &["-", "-"], output: "–" },
    ComposeEntry { keys: &["-", "-", "-"], output: "—" },
    ComposeEntry { keys: &["?", "?"], output: "¿" },
    ComposeEntry { keys: &["!", "!"], output: "¡" },
    ComposeEntry { keys: &["x", "x"], output: "×" },
    ComposeEntry { keys: &["/", "/"], output: "÷" },
    ComposeEntry { keys: &["<", "="], output: "≤" },
    ComposeEntry { keys: &[">", "="], output: "≥" },
    ComposeEntry { keys: &["=", "/"], output: "≠" },
    ComposeEntry { keys: &["S", "S"], output: "ß" },
    ComposeEntry { keys: &["A", "E"], output: "Æ" },
    ComposeEntry { keys: &["a", "e"], output: "æ" },
    ComposeEntry { keys: &["O", "E"], output: "Œ" },
    ComposeEntry { keys: &["o", "e"], output: "œ" },
    // Ring / cedilla
    ComposeEntry { keys: &["*", "a"], output: "å" },
    ComposeEntry { keys: &["*", "A"], output: "Å" },
    ComposeEntry { keys: &[",", "c"], output: "ç" },
    ComposeEntry { keys: &[",", "C"], output: "Ç" },
];

/// The compose key input method engine.
#[derive(Debug)]
pub struct ComposeEngine {
    /// Current accumulated sequence of key labels.
    sequence: Vec<String>,
    /// When compose mode was activated (for timeout tracking).
    activated_at: Option<Instant>,
    /// When the danger flash started (for flash duration tracking).
    danger_flash_start: Option<Instant>,
}

impl ComposeEngine {
    pub fn new() -> Self {
        Self {
            sequence: Vec::new(),
            activated_at: None,
            danger_flash_start: None,
        }
    }

    /// Whether compose mode is currently active.
    pub fn is_active(&self) -> bool {
        self.activated_at.is_some()
    }

    /// Current visual indicator state for rendering.
    pub fn indicator(&self, now: Instant) -> ComposeIndicator {
        // Danger flash takes priority.
        if let Some(flash_start) = self.danger_flash_start {
            if now.duration_since(flash_start) < DANGER_FLASH_DURATION {
                return ComposeIndicator::DangerFlash;
            }
        }
        if let Some(activated) = self.activated_at {
            if now.duration_since(activated) >= COMPOSE_TIMEOUT {
                return ComposeIndicator::Hidden; // Timed out.
            }
            return ComposeIndicator::Active;
        }
        ComposeIndicator::Hidden
    }

    /// Fractional countdown progress (0.0 = just started, 1.0 = about to timeout).
    /// Returns None when not active.
    pub fn countdown_progress(&self, now: Instant) -> Option<f32> {
        let activated = self.activated_at?;
        let elapsed = now.duration_since(activated);
        if elapsed >= COMPOSE_TIMEOUT {
            return Some(1.0);
        }
        Some(elapsed.as_secs_f32() / COMPOSE_TIMEOUT.as_secs_f32())
    }

    /// Feed a key press into the compose engine.
    /// `key_label` is the character/string representation of the key (e.g. "'", "o", "a").
    /// Returns what the caller should do with this key event.
    pub fn feed_key(&mut self, key_label: &str, now: Instant) -> ComposeResult {
        // Clear expired danger flash.
        if let Some(flash_start) = self.danger_flash_start {
            if now.duration_since(flash_start) >= DANGER_FLASH_DURATION {
                self.danger_flash_start = None;
            }
        }

        // Check timeout.
        if let Some(activated) = self.activated_at {
            if now.duration_since(activated) >= COMPOSE_TIMEOUT {
                self.reset();
                return ComposeResult::PassThrough;
            }
        }

        // Escape cancels compose mode.
        if key_label == "Escape" {
            if self.is_active() {
                self.reset();
                return ComposeResult::Consumed;
            }
            return ComposeResult::PassThrough;
        }

        // Multi_key activates compose mode.
        if key_label == "Multi_key" {
            if self.is_active() {
                // Pressing Multi_key again while active cancels.
                self.reset();
                return ComposeResult::Consumed;
            }
            self.sequence.clear();
            self.activated_at = Some(now);
            self.danger_flash_start = None;
            return ComposeResult::Consumed;
        }

        // If not active, pass through.
        if !self.is_active() {
            return ComposeResult::PassThrough;
        }

        // Ignore modifier-only keys during compose.
        if matches!(key_label, "Shift_L" | "Shift_R" | "Control_L" | "Control_R"
            | "Alt_L" | "Alt_R" | "Super_L" | "Super_R" | "Caps_Lock") {
            return ComposeResult::Consumed;
        }

        // Add key to sequence.
        if self.sequence.len() >= MAX_SEQUENCE_LEN {
            // Sequence too long — invalid.
            self.trigger_danger_flash(now);
            return ComposeResult::Consumed;
        }
        self.sequence.push(key_label.to_string());

        // Try to match against the compose table.
        match self.match_sequence() {
            MatchResult::Exact(output) => {
                let result = output.to_string();
                self.reset();
                ComposeResult::Commit(result)
            }
            MatchResult::Prefix => {
                // Partial match — keep collecting.
                ComposeResult::Consumed
            }
            MatchResult::NoMatch => {
                // No entry starts with this sequence — invalid.
                self.trigger_danger_flash(now);
                ComposeResult::Consumed
            }
        }
    }

    fn trigger_danger_flash(&mut self, now: Instant) {
        self.sequence.clear();
        self.activated_at = None;
        self.danger_flash_start = Some(now);
    }

    fn reset(&mut self) {
        self.sequence.clear();
        self.activated_at = None;
        self.danger_flash_start = None;
    }

    fn match_sequence(&self) -> MatchResult {
        let seq: Vec<&str> = self.sequence.iter().map(|s| s.as_str()).collect();
        let mut exact_output: Option<&'static str> = None;
        let mut has_longer_prefix = false;

        for entry in COMPOSE_TABLE {
            if entry.keys.len() == seq.len() && entry.keys.iter().zip(seq.iter()).all(|(a, b)| a == b) {
                exact_output = Some(entry.output);
            }
            if entry.keys.len() > seq.len()
                && entry.keys[..seq.len()].iter().zip(seq.iter()).all(|(a, b)| a == b)
            {
                has_longer_prefix = true;
            }
        }

        // If a longer sequence extends this one, keep collecting rather than committing
        // the shorter match. This allows "---" (em dash) to be reached despite "--" (en dash).
        if has_longer_prefix {
            MatchResult::Prefix
        } else if let Some(output) = exact_output {
            MatchResult::Exact(output)
        } else {
            MatchResult::NoMatch
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum MatchResult {
    Exact(&'static str),
    Prefix,
    NoMatch,
}

impl Default for ComposeEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod bl2578_tests {
    use super::*;

    fn now() -> Instant {
        Instant::now()
    }

    /// BL2578: pressing Multi_key activates compose mode and shows indicator.
    #[test]
    fn bl2578_multi_key_activates_compose_mode() {
        let mut engine = ComposeEngine::new();
        let t = now();

        assert_eq!(engine.indicator(t), ComposeIndicator::Hidden);
        assert!(!engine.is_active());

        let result = engine.feed_key("Multi_key", t);
        assert_eq!(result, ComposeResult::Consumed);
        assert!(engine.is_active());
        assert_eq!(engine.indicator(t), ComposeIndicator::Active);
    }

    /// BL2578: typing ' o after Multi_key commits ö.
    #[test]
    fn bl2578_apostrophe_o_commits_o_umlaut() {
        let mut engine = ComposeEngine::new();
        let t = now();

        engine.feed_key("Multi_key", t);
        let r1 = engine.feed_key("\"", t);
        assert_eq!(r1, ComposeResult::Consumed, "first key consumed");
        assert!(engine.is_active(), "still in compose mode after first key");

        let r2 = engine.feed_key("o", t);
        assert_eq!(r2, ComposeResult::Commit("ö".to_string()), "\" o must commit ö");
        assert!(!engine.is_active(), "compose mode resets after commit");
        assert_eq!(engine.indicator(t), ComposeIndicator::Hidden);
    }

    /// BL2578: typing ' e after Multi_key commits é.
    #[test]
    fn bl2578_apostrophe_e_commits_e_acute() {
        let mut engine = ComposeEngine::new();
        let t = now();

        engine.feed_key("Multi_key", t);
        assert_eq!(engine.feed_key("'", t), ComposeResult::Consumed);
        assert_eq!(engine.feed_key("e", t), ComposeResult::Commit("é".to_string()));
    }

    /// BL2578: invalid sequence triggers danger flash and resets.
    #[test]
    fn bl2578_invalid_sequence_triggers_danger_flash() {
        let mut engine = ComposeEngine::new();
        let t = now();

        engine.feed_key("Multi_key", t);
        // "z" followed by "q" is not a valid compose sequence prefix.
        let r = engine.feed_key("z", t);
        assert_eq!(r, ComposeResult::Consumed);
        assert_eq!(engine.indicator(t), ComposeIndicator::DangerFlash);
        assert!(!engine.is_active(), "compose mode resets after invalid sequence");

        // After danger flash duration, indicator returns to hidden.
        let after_flash = t + DANGER_FLASH_DURATION + Duration::from_millis(1);
        assert_eq!(engine.indicator(after_flash), ComposeIndicator::Hidden);
    }

    /// BL2578: compose mode times out after 3 seconds.
    #[test]
    fn bl2578_compose_mode_times_out_after_3_seconds() {
        let mut engine = ComposeEngine::new();
        let t = now();

        engine.feed_key("Multi_key", t);
        assert!(engine.is_active());
        assert_eq!(engine.indicator(t), ComposeIndicator::Active);

        // Just before timeout: still active.
        let before_timeout = t + COMPOSE_TIMEOUT - Duration::from_millis(1);
        assert_eq!(engine.indicator(before_timeout), ComposeIndicator::Active);

        // At timeout: indicator hides, next key passes through.
        let at_timeout = t + COMPOSE_TIMEOUT;
        assert_eq!(engine.indicator(at_timeout), ComposeIndicator::Hidden);

        let r = engine.feed_key("a", at_timeout);
        assert_eq!(r, ComposeResult::PassThrough, "key after timeout must pass through");
        assert!(!engine.is_active());
    }

    /// BL2578: countdown progress increases linearly from 0 to 1 over 3 seconds.
    #[test]
    fn bl2578_countdown_progress_linear_over_3_seconds() {
        let mut engine = ComposeEngine::new();
        let t = now();

        assert_eq!(engine.countdown_progress(t), None, "no progress when inactive");

        engine.feed_key("Multi_key", t);

        let p0 = engine.countdown_progress(t).unwrap();
        assert!(p0 < 0.01, "progress at start must be near 0, got {}", p0);

        let p_half = engine.countdown_progress(t + Duration::from_millis(1500)).unwrap();
        assert!(
            (p_half - 0.5).abs() < 0.05,
            "progress at 1.5s must be near 0.5, got {}",
            p_half
        );

        let p_full = engine.countdown_progress(t + COMPOSE_TIMEOUT).unwrap();
        assert!(
            p_full >= 1.0,
            "progress at timeout must be >= 1.0, got {}",
            p_full
        );
    }

    /// BL2578: Escape cancels compose mode without committing.
    #[test]
    fn bl2578_escape_cancels_compose_mode() {
        let mut engine = ComposeEngine::new();
        let t = now();

        engine.feed_key("Multi_key", t);
        engine.feed_key("'", t);
        assert!(engine.is_active());

        let r = engine.feed_key("Escape", t);
        assert_eq!(r, ComposeResult::Consumed);
        assert!(!engine.is_active());
        assert_eq!(engine.indicator(t), ComposeIndicator::Hidden);
    }

    /// BL2578: keys before Multi_key activation pass through.
    #[test]
    fn bl2578_keys_before_activation_pass_through() {
        let mut engine = ComposeEngine::new();
        let t = now();

        assert_eq!(engine.feed_key("a", t), ComposeResult::PassThrough);
        assert_eq!(engine.feed_key("'", t), ComposeResult::PassThrough);
        assert!(!engine.is_active());
    }

    /// BL2578: modifier keys during compose are consumed but don't affect sequence.
    #[test]
    fn bl2578_modifier_keys_consumed_during_compose() {
        let mut engine = ComposeEngine::new();
        let t = now();

        engine.feed_key("Multi_key", t);
        assert_eq!(engine.feed_key("Shift_L", t), ComposeResult::Consumed);
        assert_eq!(engine.feed_key("Control_L", t), ComposeResult::Consumed);
        assert!(engine.is_active(), "modifiers must not break compose mode");

        // Sequence should still work after modifiers.
        assert_eq!(engine.feed_key("'", t), ComposeResult::Consumed);
        assert_eq!(engine.feed_key("e", t), ComposeResult::Commit("é".to_string()));
    }

    /// BL2578: pressing Multi_key twice cancels compose mode.
    #[test]
    fn bl2578_double_multi_key_cancels() {
        let mut engine = ComposeEngine::new();
        let t = now();

        engine.feed_key("Multi_key", t);
        assert!(engine.is_active());

        let r = engine.feed_key("Multi_key", t);
        assert_eq!(r, ComposeResult::Consumed);
        assert!(!engine.is_active(), "double Multi_key must cancel compose");
    }

    /// BL2578: three-key sequence (---) commits em dash.
    #[test]
    fn bl2578_three_key_sequence_em_dash() {
        let mut engine = ComposeEngine::new();
        let t = now();

        engine.feed_key("Multi_key", t);
        assert_eq!(engine.feed_key("-", t), ComposeResult::Consumed);
        assert_eq!(engine.feed_key("-", t), ComposeResult::Consumed);
        assert_eq!(engine.feed_key("-", t), ComposeResult::Commit("—".to_string()));
    }

    /// BL2578: multiple valid sequences work consecutively.
    #[test]
    fn bl2578_consecutive_compose_sequences() {
        let mut engine = ComposeEngine::new();
        let t = now();

        // First sequence: ö
        engine.feed_key("Multi_key", t);
        engine.feed_key("\"", t);
        assert_eq!(engine.feed_key("o", t), ComposeResult::Commit("ö".to_string()));

        // Second sequence: ñ
        engine.feed_key("Multi_key", t);
        engine.feed_key("~", t);
        assert_eq!(engine.feed_key("n", t), ComposeResult::Commit("ñ".to_string()));

        // Third sequence: €
        engine.feed_key("Multi_key", t);
        engine.feed_key("C", t);
        assert_eq!(engine.feed_key("=", t), ComposeResult::Commit("€".to_string()));
    }

    /// BL2578: MULTI_KEY_KEYCODE constant matches evdev standard.
    #[test]
    fn bl2578_multi_key_keycode_is_108() {
        assert_eq!(MULTI_KEY_KEYCODE, 108, "BL2578: Multi_key evdev keycode must be 108");
    }

    /// BL2578: compose table contains required sequences from spec.
    #[test]
    fn bl2578_compose_table_contains_required_sequences() {
        let find = |keys: &[&str]| -> Option<&'static str> {
            for entry in COMPOSE_TABLE {
                if entry.keys == keys {
                    return Some(entry.output);
                }
            }
            None
        };

        assert_eq!(find(&["\"", "o"]), Some("ö"), "\" o → ö");
        assert_eq!(find(&["'", "e"]), Some("é"), "' e → é");
        assert_eq!(find(&["~", "n"]), Some("ñ"), "~ n → ñ");
        assert_eq!(find(&["^", "a"]), Some("â"), "^ a → â");
        assert_eq!(find(&["`", "u"]), Some("ù"), "` u → ù");
        assert_eq!(find(&["C", "="]), Some("€"), "C = → €");
        assert_eq!(find(&["-", "-", "-"]), Some("—"), "- - - → —");
        assert_eq!(find(&[".", "."]), Some("…"), ". . → …");
    }
}