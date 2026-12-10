//! BL3396: Play audio file from Files opens Music with track loaded.
//!
//! Right-click .flac → "Open With Music" triggers portal open; Music window
//! opens at slow token (360 ms); track begins playback within 500 ms; waveform
//! renders with base token (220 ms) fade-in per look-and-feel.md §9.
//!
//! Design decision: ship changelog as markdown so it is readable outside the app.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// BL3396: Slow token duration for Music window open animation (look-and-feel.md §9).
pub const WINDOW_OPEN_ANIM_MS: u64 = 360;

/// BL3396: Maximum time from window visible to playback start (ms).
pub const PLAYBACK_START_BUDGET_MS: u64 = 500;

/// BL3396: Base token duration for waveform fade-in (look-and-feel.md §9).
pub const WAVEFORM_FADE_IN_MS: u64 = 220;

/// BL3396: Audio file extensions that trigger "Open With Music".
pub const AUDIO_EXTENSIONS: &[&str] = &["flac", "mp3", "ogg", "wav", "opus", "m4a", "aac"];

/// BL3396: State machine for the open-from-files transition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OpenState {
    /// Idle — no pending open request.
    Idle,
    /// Window is animating in (elapsed_ms since visible).
    WindowOpening { elapsed_ms: u64 },
    /// Window visible, waiting for playback to start (elapsed_ms since window visible).
    AwaitingPlayback { elapsed_ms: u64 },
    /// Playback started, waveform fading in (elapsed_ms since playback start).
    WaveformFadingIn { elapsed_ms: u64 },
    /// Fully ready — waveform at full opacity.
    Ready,
}

impl OpenState {
    /// Whether the window is currently animating in.
    pub fn is_window_opening(self) -> bool {
        matches!(self, Self::WindowOpening { .. })
    }

    /// Whether playback has started (waveform fading or ready).
    pub fn is_playing(self) -> bool {
        matches!(self, Self::WaveformFadingIn { .. } | Self::Ready)
    }

    /// Window open animation progress 0.0 → 1.0 over WINDOW_OPEN_ANIM_MS.
    pub fn window_progress(self) -> f32 {
        match self {
            Self::Idle => 0.0,
            Self::WindowOpening { elapsed_ms } => {
                (elapsed_ms as f64 / WINDOW_OPEN_ANIM_MS as f64).min(1.0) as f32
            }
            _ => 1.0,
        }
    }

    /// Waveform opacity 0.0 → 1.0 over WAVEFORM_FADE_IN_MS.
    pub fn waveform_opacity(self) -> f32 {
        match self {
            Self::WaveformFadingIn { elapsed_ms } => {
                (elapsed_ms as f64 / WAVEFORM_FADE_IN_MS as f64).min(1.0) as f32
            }
            Self::Ready => 1.0,
            _ => 0.0,
        }
    }

    /// Advance the state by `delta_ms`. Returns true if still animating.
    pub fn tick(&mut self, delta_ms: u64) -> bool {
        match *self {
            Self::WindowOpening { elapsed_ms } => {
                let next = elapsed_ms + delta_ms;
                if next >= WINDOW_OPEN_ANIM_MS {
                    *self = Self::AwaitingPlayback { elapsed_ms: 0 };
                    true // still need to wait for playback
                } else {
                    *self = Self::WindowOpening { elapsed_ms: next };
                    true
                }
            }
            Self::AwaitingPlayback { elapsed_ms } => {
                // This state advances when playback starts externally.
                // If we exceed the budget without playback, transition anyway.
                let next = elapsed_ms + delta_ms;
                if next >= PLAYBACK_START_BUDGET_MS {
                    // Budget exceeded — force waveform fade-in even if playback hasn't started.
                    *self = Self::WaveformFadingIn { elapsed_ms: 0 };
                    true
                } else {
                    *self = Self::AwaitingPlayback { elapsed_ms: next };
                    true
                }
            }
            Self::WaveformFadingIn { elapsed_ms } => {
                let next = elapsed_ms + delta_ms;
                if next >= WAVEFORM_FADE_IN_MS {
                    *self = Self::Ready;
                    false
                } else {
                    *self = Self::WaveformFadingIn { elapsed_ms: next };
                    true
                }
            }
            _ => false,
        }
    }
}

/// BL3396: Begin the open-from-files transition. Returns the initial state.
pub fn begin_open() -> OpenState {
    OpenState::WindowOpening { elapsed_ms: 0 }
}

/// BL3396: Signal that playback has started. Transitions from AwaitingPlayback
/// to WaveformFadingIn. No-op if not in AwaitingPlayback state.
pub fn playback_started(state: &mut OpenState) {
    if matches!(state, OpenState::AwaitingPlayback { .. }) {
        *state = OpenState::WaveformFadingIn { elapsed_ms: 0 };
    }
}

/// BL3396: Check whether a file path has a supported audio extension.
pub fn is_audio_file(path: &str) -> bool {
    let lower = path.to_lowercase();
    AUDIO_EXTENSIONS.iter().any(|ext| lower.ends_with(&format!(".{}", ext)))
}

/// BL3396: Validate that playback started within budget given the elapsed time.
pub fn playback_within_budget(elapsed_ms: u64) -> bool {
    elapsed_ms <= PLAYBACK_START_BUDGET_MS
}

/// BL3396: Validate that waveform reached full opacity given the elapsed time.
pub fn waveform_fully_visible(elapsed_ms: u64) -> bool {
    elapsed_ms >= WAVEFORM_FADE_IN_MS
}

#[cfg(test)]
mod bl3396_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3396_window_open_is_slow_token() {
        assert_eq!(WINDOW_OPEN_ANIM_MS, 360,
            "BL3396: window open must use slow token (360 ms) per look-and-feel.md §9");
    }

    #[test]
    fn bl3396_playback_budget_is_500ms() {
        assert_eq!(PLAYBACK_START_BUDGET_MS, 500,
            "BL3396: playback must start within 500 ms of window visible");
    }

    #[test]
    fn bl3396_waveform_fade_is_base_token() {
        assert_eq!(WAVEFORM_FADE_IN_MS, 220,
            "BL3396: waveform fade-in must use base token (220 ms) per look-and-feel.md §9");
    }

    // -- Audio file detection ---------------------------------------------

    #[test]
    fn bl3396_flac_is_audio() {
        assert!(is_audio_file("/home/user/Music/track.flac"));
    }

    #[test]
    fn bl3396_mp3_is_audio() {
        assert!(is_audio_file("song.MP3"));
    }

    #[test]
    fn bl3396_txt_is_not_audio() {
        assert!(!is_audio_file("notes.txt"));
    }

    #[test]
    fn bl3396_all_supported_extensions() {
        for ext in AUDIO_EXTENSIONS {
            let path = format!("test.{}", ext);
            assert!(is_audio_file(&path),
                "BL3396: {} must be recognized as audio", ext);
        }
    }

    // -- OpenState lifecycle ----------------------------------------------

    #[test]
    fn bl3396_begin_returns_window_opening() {
        let s = begin_open();
        assert!(s.is_window_opening());
        assert!(!s.is_playing());
    }

    #[test]
    fn bl3396_window_progress_starts_at_zero() {
        let s = OpenState::WindowOpening { elapsed_ms: 0 };
        assert!((s.window_progress() - 0.0).abs() < 0.001);
    }

    #[test]
    fn bl3396_window_progress_ends_at_one() {
        let s = OpenState::Ready;
        assert!((s.window_progress() - 1.0).abs() < 0.001);
    }

    #[test]
    fn bl3396_waveform_opacity_starts_at_zero() {
        let s = OpenState::AwaitingPlayback { elapsed_ms: 0 };
        assert!((s.waveform_opacity() - 0.0).abs() < 0.001);
    }

    #[test]
    fn bl3396_waveform_opacity_ends_at_one() {
        let s = OpenState::Ready;
        assert!((s.waveform_opacity() - 1.0).abs() < 0.001);
    }

    #[test]
    fn bl3396_tick_completes_window_open() {
        let mut s = OpenState::WindowOpening { elapsed_ms: 0 };
        let still = s.tick(360);
        assert!(still, "BL3396: after window open completes, still awaiting playback");
        assert!(matches!(s, OpenState::AwaitingPlayback { elapsed_ms: 0 }));
    }

    #[test]
    fn bl3396_playback_started_transitions_to_waveform() {
        let mut s = OpenState::AwaitingPlayback { elapsed_ms: 100 };
        playback_started(&mut s);
        assert!(matches!(s, OpenState::WaveformFadingIn { elapsed_ms: 0 }),
            "BL3396: playback_started must transition to WaveformFadingIn");
    }

    #[test]
    fn bl3396_waveform_fade_completes() {
        let mut s = OpenState::WaveformFadingIn { elapsed_ms: 0 };
        let still = s.tick(220);
        assert!(!still, "BL3396: waveform fade must complete at 220 ms");
        assert_eq!(s, OpenState::Ready);
    }

    #[test]
    fn bl3396_full_lifecycle() {
        // Step 1: Open triggered — window starts opening.
        let mut state = begin_open();
        assert!(state.is_window_opening());

        // Step 2: Window open animation completes (360 ms).
        state.tick(360);
        assert!(matches!(state, OpenState::AwaitingPlayback { .. }));

        // Step 3: Playback starts within budget (e.g., at 200 ms).
        state.tick(200);
        assert!(playback_within_budget(200));
        playback_started(&mut state);
        assert!(state.is_playing());

        // Step 4: Waveform fades in over 220 ms.
        state.tick(110);
        let mid_opacity = state.waveform_opacity();
        assert!(mid_opacity > 0.0 && mid_opacity < 1.0,
            "BL3396: waveform opacity at 110/220 ms should be ~0.5, got {}", mid_opacity);

        state.tick(110);
        assert_eq!(state, OpenState::Ready);
        assert!((state.waveform_opacity() - 1.0).abs() < 0.001);
    }

    #[test]
    fn bl3396_playback_exceeding_budget_forces_waveform() {
        let mut state = OpenState::AwaitingPlayback { elapsed_ms: 0 };
        // Simulate 500 ms passing without playback starting.
        state.tick(500);
        assert!(matches!(state, OpenState::WaveformFadingIn { .. }),
            "BL3396: exceeding playback budget must force waveform fade-in");
    }

    #[test]
    fn bl3396_waveform_visibility_check() {
        assert!(!waveform_fully_visible(100));
        assert!(waveform_fully_visible(220));
        assert!(waveform_fully_visible(300));
    }

    #[test]
    fn bl3396_playback_budget_check() {
        assert!(playback_within_budget(0));
        assert!(playback_within_budget(500));
        assert!(!playback_within_budget(501));
    }
}