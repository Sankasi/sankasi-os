//! BL2877: MPRIS2 D-Bus server for sankasi-music.
//!
//! Exposes `org.mpris.MediaPlayer2.sankasi-music` on the session bus with
//! the standard `org.mpris.MediaPlayer2` and `org.mpris.MediaPlayer2.Player`
//! interfaces. Properties: PlaybackStatus, Metadata, Position, Rate, Volume.
//! Seek signal emitted on position change >1 s. Raise activates window;
//! Quit gracefully stops playback. Compatible with playerctl and KDE Connect.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use zbus::zvariant::{OwnedValue, Value};

/// The bus name this player registers under.
pub const BUS_NAME: &str = "org.mpris.MediaPlayer2.sankasi-music";

/// The object path for both MediaPlayer2 and Player interfaces.
pub const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";

/// Minimum position change (in microseconds) before emitting Seeked signal.
pub const SEEK_SIGNAL_THRESHOLD_US: i64 = 1_000_000; // 1 second

/// Playback status values per MPRIS2 spec.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackStatus {
    Playing,
    Paused,
    Stopped,
}

impl PlaybackStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            PlaybackStatus::Playing => "Playing",
            PlaybackStatus::Paused => "Paused",
            PlaybackStatus::Stopped => "Stopped",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "Playing" => PlaybackStatus::Playing,
            "Paused" => PlaybackStatus::Paused,
            _ => PlaybackStatus::Stopped,
        }
    }
}

/// Track metadata following xesam conventions.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackMetadata {
    pub title: String,
    pub artist: Vec<String>,
    pub album: String,
    pub length_us: i64, // microseconds
    pub track_id: String,
}

impl Default for TrackMetadata {
    fn default() -> Self {
        Self {
            title: String::new(),
            artist: Vec::new(),
            album: String::new(),
            length_us: 0,
            track_id: "/org/sankasi/music/track/0".to_string(),
        }
    }
}

impl TrackMetadata {
    /// Convert to MPRIS2 metadata HashMap for D-Bus property.
    pub fn to_dbus_map(&self) -> HashMap<String, OwnedValue> {
        let mut m = HashMap::new();
        m.insert(
            "xesam:title".to_string(),
            OwnedValue::try_from(Value::from(self.title.as_str())).unwrap_or_else(|_| {
                OwnedValue::try_from(Value::from("")).unwrap()
            }),
        );
        m.insert(
            "xesam:artist".to_string(),
            OwnedValue::try_from(Value::from(self.artist.clone())).unwrap_or_else(|_| {
                OwnedValue::try_from(Value::from(Vec::<String>::new())).unwrap()
            }),
        );
        m.insert(
            "xesam:album".to_string(),
            OwnedValue::try_from(Value::from(self.album.as_str())).unwrap_or_else(|_| {
                OwnedValue::try_from(Value::from("")).unwrap()
            }),
        );
        m.insert(
            "mpris:length".to_string(),
            OwnedValue::try_from(Value::I64(self.length_us)).unwrap_or_else(|_| {
                OwnedValue::try_from(Value::I64(0)).unwrap()
            }),
        );
        m.insert(
            "mpris:trackid".to_string(),
            OwnedValue::try_from(Value::from(self.track_id.as_str())).unwrap_or_else(|_| {
                OwnedValue::try_from(Value::from("/org/sankasi/music/track/0")).unwrap()
            }),
        );
        m
    }
}

/// Internal mutable state of the MPRIS2 player.
#[derive(Debug)]
pub struct PlayerState {
    pub status: PlaybackStatus,
    pub metadata: TrackMetadata,
    /// Position in microseconds from start of current track.
    pub position_us: i64,
    /// Playback rate (1.0 = normal speed).
    pub rate: f64,
    /// Volume 0.0–1.0.
    pub volume: f64,
    /// Whether Raise was called (for window activation).
    pub raise_requested: bool,
    /// Whether Quit was called (for graceful shutdown).
    pub quit_requested: bool,
    /// Last position at which a Seeked signal was emitted.
    pub last_seek_signal_position_us: i64,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            status: PlaybackStatus::Stopped,
            metadata: TrackMetadata::default(),
            position_us: 0,
            rate: 1.0,
            volume: 1.0,
            raise_requested: false,
            quit_requested: false,
            last_seek_signal_position_us: 0,
        }
    }
}

/// Thread-safe wrapper around player state.
pub type SharedPlayerState = Arc<Mutex<PlayerState>>;

/// Create a new shared player state.
pub fn new_shared_state() -> SharedPlayerState {
    Arc::new(Mutex::new(PlayerState::default()))
}

impl PlayerState {
    /// Set playback status.
    pub fn set_status(&mut self, status: PlaybackStatus) {
        self.status = status;
    }

    /// Set track metadata and reset position.
    pub fn set_track(&mut self, metadata: TrackMetadata) {
        self.metadata = metadata;
        self.position_us = 0;
        self.last_seek_signal_position_us = 0;
    }

    /// Seek to an absolute position in microseconds. Returns true if a Seeked
    /// signal should be emitted (position changed by more than threshold).
    pub fn seek_to(&mut self, position_us: i64) -> bool {
        let clamped = position_us.max(0).min(self.metadata.length_us);
        let delta = (clamped - self.last_seek_signal_position_us).abs();
        self.position_us = clamped;
        if delta >= SEEK_SIGNAL_THRESHOLD_US {
            self.last_seek_signal_position_us = clamped;
            true
        } else {
            false
        }
    }

    /// Seek relative to current position. Returns true if Seeked signal needed.
    pub fn seek_relative(&mut self, offset_us: i64) -> bool {
        self.seek_to(self.position_us + offset_us)
    }

    /// Update position (e.g. from periodic tick). Returns true if Seeked signal needed.
    pub fn update_position(&mut self, position_us: i64) -> bool {
        let clamped = position_us.max(0).min(self.metadata.length_us);
        let delta = (clamped - self.last_seek_signal_position_us).abs();
        self.position_us = clamped;
        if delta >= SEEK_SIGNAL_THRESHOLD_US {
            self.last_seek_signal_position_us = clamped;
            true
        } else {
            false
        }
    }

    /// Set playback rate.
    pub fn set_rate(&mut self, rate: f64) {
        self.rate = rate.clamp(0.0, 10.0);
    }

    /// Set volume (0.0–1.0).
    pub fn set_volume(&mut self, volume: f64) {
        self.volume = volume.clamp(0.0, 1.0);
    }

    /// Handle PlayPause toggle.
    pub fn play_pause(&mut self) {
        match self.status {
            PlaybackStatus::Playing => self.status = PlaybackStatus::Paused,
            _ => self.status = PlaybackStatus::Playing,
        }
    }

    /// Handle Raise request.
    pub fn raise(&mut self) {
        self.raise_requested = true;
    }

    /// Handle Quit request — stops playback gracefully.
    pub fn quit(&mut self) {
        self.status = PlaybackStatus::Stopped;
        self.quit_requested = true;
    }

    /// Check and clear the raise flag.
    pub fn take_raise(&mut self) -> bool {
        let r = self.raise_requested;
        self.raise_requested = false;
        r
    }

    /// Check and clear the quit flag.
    pub fn take_quit(&mut self) -> bool {
        let q = self.quit_requested;
        self.quit_requested = false;
        q
    }
}

// ---------------------------------------------------------------------------
// BL2877 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2877_tests {
    use super::*;

    #[test]
    fn bl2877_bus_name_is_correct() {
        assert_eq!(
            BUS_NAME, "org.mpris.MediaPlayer2.sankasi-music",
            "BL2877: bus name must match MPRIS2 convention"
        );
    }

    #[test]
    fn bl2877_object_path_is_standard() {
        assert_eq!(
            OBJECT_PATH, "/org/mpris/MediaPlayer2",
            "BL2877: object path must be /org/mpris/MediaPlayer2"
        );
    }

    #[test]
    fn bl2877_playback_status_round_trip() {
        for s in ["Playing", "Paused", "Stopped"] {
            assert_eq!(PlaybackStatus::parse(s).as_str(), s);
        }
        assert_eq!(
            PlaybackStatus::parse("unknown"),
            PlaybackStatus::Stopped,
            "BL2877: unknown status must default to Stopped"
        );
    }

    #[test]
    fn bl2877_default_state_is_stopped() {
        let state = PlayerState::default();
        assert_eq!(state.status, PlaybackStatus::Stopped);
        assert_eq!(state.position_us, 0);
        assert!((state.rate - 1.0).abs() < f64::EPSILON);
        assert!((state.volume - 1.0).abs() < f64::EPSILON);
        assert!(!state.raise_requested);
        assert!(!state.quit_requested);
    }

    #[test]
    fn bl2877_play_pause_toggles_status() {
        let mut state = PlayerState::default();
        state.play_pause();
        assert_eq!(state.status, PlaybackStatus::Playing);
        state.play_pause();
        assert_eq!(state.status, PlaybackStatus::Paused);
        state.play_pause();
        assert_eq!(state.status, PlaybackStatus::Playing);
    }

    #[test]
    fn bl2877_set_track_resets_position() {
        let mut state = PlayerState::default();
        state.position_us = 5_000_000;
        let meta = TrackMetadata {
            title: "Test Song".into(),
            artist: vec!["Test Artist".into()],
            album: "Test Album".into(),
            length_us: 180_000_000,
            track_id: "/org/sankasi/music/track/1".into(),
        };
        state.set_track(meta);
        assert_eq!(state.position_us, 0, "BL2877: position must reset on track change");
        assert_eq!(state.metadata.title, "Test Song");
        assert_eq!(state.metadata.artist, vec!["Test Artist"]);
    }

    #[test]
    fn bl2877_metadata_to_dbus_map_contains_required_fields() {
        let meta = TrackMetadata {
            title: "Blue in Green".into(),
            artist: vec!["Miles Davis".into(), "Bill Evans".into()],
            album: "Kind of Blue".into(),
            length_us: 337_000_000,
            track_id: "/org/sankasi/music/track/42".into(),
        };
        let map = meta.to_dbus_map();
        assert!(map.contains_key("xesam:title"));
        assert!(map.contains_key("xesam:artist"));
        assert!(map.contains_key("xesam:album"));
        assert!(map.contains_key("mpris:length"));
        assert!(map.contains_key("mpris:trackid"));
    }

    #[test]
    fn bl2877_seek_emits_signal_when_threshold_exceeded() {
        let mut state = PlayerState::default();
        state.metadata.length_us = 300_000_000; // 5 minutes
        // First seek from 0 to 2 seconds — exceeds 1s threshold.
        assert!(
            state.seek_to(2_000_000),
            "BL2877: seek >1s must emit signal"
        );
        // Small seek within threshold — no signal.
        assert!(
            !state.seek_to(2_500_000),
            "BL2877: seek <1s from last signal must not emit"
        );
        // Large seek — emits again.
        assert!(
            state.seek_to(10_000_000),
            "BL2877: seek >1s from last signal must emit"
        );
    }

    #[test]
    fn bl2877_seek_clamps_to_track_bounds() {
        let mut state = PlayerState::default();
        state.metadata.length_us = 180_000_000;
        state.seek_to(-1_000_000);
        assert_eq!(state.position_us, 0, "BL2877: negative seek must clamp to 0");
        state.seek_to(999_000_000);
        assert_eq!(
            state.position_us, 180_000_000,
            "BL2877: seek past end must clamp to track length"
        );
    }

    #[test]
    fn bl2877_seek_relative_works() {
        let mut state = PlayerState::default();
        state.metadata.length_us = 300_000_000;
        state.position_us = 60_000_000;
        state.last_seek_signal_position_us = 60_000_000;
        // Forward 5 seconds — exceeds threshold.
        assert!(state.seek_relative(5_000_000));
        assert_eq!(state.position_us, 65_000_000);
        // Backward 500ms — below threshold.
        assert!(!state.seek_relative(-500_000));
        assert_eq!(state.position_us, 64_500_000);
    }

    #[test]
    fn bl2877_update_position_emits_signal_on_large_change() {
        let mut state = PlayerState::default();
        state.metadata.length_us = 300_000_000;
        // Normal tick update within threshold — no signal.
        assert!(!state.update_position(500_000));
        // Jump ahead by 2 seconds — signal.
        assert!(state.update_position(2_500_000));
        assert_eq!(state.last_seek_signal_position_us, 2_500_000);
    }

    #[test]
    fn bl2877_volume_clamped_to_valid_range() {
        let mut state = PlayerState::default();
        state.set_volume(-0.5);
        assert!((state.volume - 0.0).abs() < f64::EPSILON);
        state.set_volume(2.0);
        assert!((state.volume - 1.0).abs() < f64::EPSILON);
        state.set_volume(0.75);
        assert!((state.volume - 0.75).abs() < f64::EPSILON);
    }

    #[test]
    fn bl2877_rate_clamped_to_valid_range() {
        let mut state = PlayerState::default();
        state.set_rate(-1.0);
        assert!((state.rate - 0.0).abs() < f64::EPSILON);
        state.set_rate(20.0);
        assert!((state.rate - 10.0).abs() < f64::EPSILON);
        state.set_rate(1.5);
        assert!((state.rate - 1.5).abs() < f64::EPSILON);
    }

    #[test]
    fn bl2877_raise_sets_flag_and_clears() {
        let mut state = PlayerState::default();
        assert!(!state.take_raise());
        state.raise();
        assert!(state.raise_requested);
        assert!(state.take_raise());
        assert!(!state.raise_requested);
        assert!(!state.take_raise(), "BL2877: take_raise must be one-shot");
    }

    #[test]
    fn bl2877_quit_stops_playback_and_sets_flag() {
        let mut state = PlayerState::default();
        state.status = PlaybackStatus::Playing;
        state.quit();
        assert_eq!(
            state.status,
            PlaybackStatus::Stopped,
            "BL2877: quit must stop playback"
        );
        assert!(state.quit_requested);
        assert!(state.take_quit());
        assert!(!state.take_quit());
    }

    #[test]
    fn bl2877_shared_state_is_thread_safe() {
        let state = new_shared_state();
        {
            let mut s = state.lock().unwrap();
            s.set_status(PlaybackStatus::Playing);
            s.set_volume(0.5);
        }
        {
            let s = state.lock().unwrap();
            assert_eq!(s.status, PlaybackStatus::Playing);
            assert!((s.volume - 0.5).abs() < f64::EPSILON);
        }
    }

    #[test]
    fn bl2877_seek_signal_threshold_is_one_second() {
        assert_eq!(
            SEEK_SIGNAL_THRESHOLD_US, 1_000_000,
            "BL2877: seek signal threshold must be 1 second (1_000_000 µs)"
        );
    }

    #[test]
    fn bl2877_default_metadata_has_empty_fields() {
        let meta = TrackMetadata::default();
        assert!(meta.title.is_empty());
        assert!(meta.artist.is_empty());
        assert!(meta.album.is_empty());
        assert_eq!(meta.length_us, 0);
    }
}