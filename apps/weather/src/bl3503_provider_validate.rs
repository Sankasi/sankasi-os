//! BL3503: Weather provider API key validation.
//!
//! API key field validates asynchronously with 5 s timeout; Open-Meteo
//! selection disables key field with caption "No key required" in text_muted;
//! valid key shows success checkmark 16 px within instant (80 ms) per
//! look-and-feel.md §9; invalid key shows inline danger caption per
//! installer-and-notifications.md §2.2.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::time::Duration;

// ---------------------------------------------------------------------------
// Validation timing
// ---------------------------------------------------------------------------

/// Async validation timeout: 5 seconds per BL3503 spec.
pub const VALIDATION_TIMEOUT: Duration = Duration::from_secs(5);

/// Success checkmark appearance animation: `instant` token = 80 ms per
/// look-and-feel.md §9.
pub const CHECKMARK_ANIMATION_MS: u64 = 80;

/// Success checkmark size in logical pixels.
pub const CHECKMARK_SIZE_PX: u32 = 16;

// ---------------------------------------------------------------------------
// Provider definitions
// ---------------------------------------------------------------------------

/// Supported weather providers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeatherProvider {
    /// Open-Meteo: free, no API key required.
    OpenMeteo,
    /// wttr.in: requires API key.
    WttrIn,
    /// OpenWeatherMap: requires API key.
    OpenWeatherMap,
}

impl WeatherProvider {
    /// Whether this provider requires an API key.
    pub fn requires_key(self) -> bool {
        !matches!(self, Self::OpenMeteo)
    }

    /// Display name for the provider selector.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::OpenMeteo => "Open-Meteo",
            Self::WttrIn => "wttr.in",
            Self::OpenWeatherMap => "OpenWeatherMap",
        }
    }

    /// Caption shown below the key field when this provider is selected.
    pub fn key_field_caption(self) -> Option<&'static str> {
        match self {
            Self::OpenMeteo => Some("No key required"),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Validation result
// ---------------------------------------------------------------------------

/// Outcome of an asynchronous API key validation attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyValidationResult {
    /// Validation succeeded; show checkmark.
    Valid,
    /// Validation failed; show inline danger caption.
    Invalid(String),
    /// Validation timed out after VALIDATION_TIMEOUT.
    TimedOut,
    /// Validation is still in progress.
    Pending,
    /// No validation needed (provider doesn't require a key).
    NotRequired,
}

impl KeyValidationResult {
    /// Whether the result indicates a successful validation.
    pub fn is_valid(&self) -> bool {
        matches!(self, Self::Valid | Self::NotRequired)
    }

    /// The danger caption to show inline, if any.
    pub fn danger_caption(&self) -> Option<&str> {
        match self {
            Self::Invalid(msg) => Some(msg.as_str()),
            Self::TimedOut => Some("Validation timed out"),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Validation state machine
// ---------------------------------------------------------------------------

/// Tracks the current validation state for the settings UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyValidationState {
    /// The provider currently selected.
    pub provider: WeatherProvider,
    /// Current validation result.
    pub result: KeyValidationResult,
    /// Whether the key field should be enabled.
    pub field_enabled: bool,
}

impl KeyValidationState {
    /// Create initial state for a given provider.
    pub fn new(provider: WeatherProvider) -> Self {
        let field_enabled = provider.requires_key();
        let result = if field_enabled {
            KeyValidationResult::Pending
        } else {
            KeyValidationResult::NotRequired
        };
        Self {
            provider,
            result,
            field_enabled,
        }
    }

    /// Transition to a new provider; resets validation state.
    pub fn set_provider(&mut self, provider: WeatherProvider) {
        self.provider = provider;
        self.field_enabled = provider.requires_key();
        self.result = if self.field_enabled {
            KeyValidationResult::Pending
        } else {
            KeyValidationResult::NotRequired
        };
    }

    /// Record a completed validation result.
    pub fn set_result(&mut self, result: KeyValidationResult) {
        self.result = result;
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3503_tests {
    use super::*;

    #[test]
    fn bl3503_validation_timeout_is_5_seconds() {
        assert_eq!(VALIDATION_TIMEOUT, Duration::from_secs(5));
    }

    #[test]
    fn bl3503_checkmark_animation_is_instant_token() {
        assert_eq!(CHECKMARK_ANIMATION_MS, 80,
            "BL3503: checkmark must appear within instant token (80 ms)");
    }

    #[test]
    fn bl3503_checkmark_size_is_16px() {
        assert_eq!(CHECKMARK_SIZE_PX, 16);
    }

    #[test]
    fn bl3503_open_meteo_requires_no_key() {
        assert!(!WeatherProvider::OpenMeteo.requires_key());
        assert_eq!(WeatherProvider::OpenMeteo.key_field_caption(), Some("No key required"));
    }

    #[test]
    fn bl3503_wttr_in_requires_key() {
        assert!(WeatherProvider::WttrIn.requires_key());
        assert_eq!(WeatherProvider::WttrIn.key_field_caption(), None);
    }

    #[test]
    fn bl3503_openweathermap_requires_key() {
        assert!(WeatherProvider::OpenWeatherMap.requires_key());
        assert_eq!(WeatherProvider::OpenWeatherMap.key_field_caption(), None);
    }

    #[test]
    fn bl3503_initial_state_disables_field_for_open_meteo() {
        let state = KeyValidationState::new(WeatherProvider::OpenMeteo);
        assert!(!state.field_enabled);
        assert_eq!(state.result, KeyValidationResult::NotRequired);
    }

    #[test]
    fn bl3503_initial_state_enables_field_for_wttr_in() {
        let state = KeyValidationState::new(WeatherProvider::WttrIn);
        assert!(state.field_enabled);
        assert_eq!(state.result, KeyValidationResult::Pending);
    }

    #[test]
    fn bl3503_set_provider_resets_validation() {
        let mut state = KeyValidationState::new(WeatherProvider::WttrIn);
        state.set_result(KeyValidationResult::Valid);
        state.set_provider(WeatherProvider::OpenMeteo);
        assert!(!state.field_enabled);
        assert_eq!(state.result, KeyValidationResult::NotRequired);
    }

    #[test]
    fn bl3503_switch_to_keyed_provider_re_enables_field() {
        let mut state = KeyValidationState::new(WeatherProvider::OpenMeteo);
        state.set_provider(WeatherProvider::WttrIn);
        assert!(state.field_enabled);
        assert_eq!(state.result, KeyValidationResult::Pending);
    }

    #[test]
    fn bl3503_danger_caption_for_invalid() {
        let r = KeyValidationResult::Invalid("Bad key".into());
        assert_eq!(r.danger_caption(), Some("Bad key"));
        assert!(!r.is_valid());
    }

    #[test]
    fn bl3503_danger_caption_for_timeout() {
        let r = KeyValidationResult::TimedOut;
        assert_eq!(r.danger_caption(), Some("Validation timed out"));
        assert!(!r.is_valid());
    }

    #[test]
    fn bl3503_valid_and_not_required_are_valid() {
        assert!(KeyValidationResult::Valid.is_valid());
        assert!(KeyValidationResult::NotRequired.is_valid());
        assert!(!KeyValidationResult::Pending.is_valid());
    }

    #[test]
    fn bl3503_display_names_are_correct() {
        assert_eq!(WeatherProvider::OpenMeteo.display_name(), "Open-Meteo");
        assert_eq!(WeatherProvider::WttrIn.display_name(), "wttr.in");
        assert_eq!(WeatherProvider::OpenWeatherMap.display_name(), "OpenWeatherMap");
    }
}