//! The MPRIS2 object of the Music app (BL2877): `org.mpris.MediaPlayer2.sankasi-music` with the `org.mpris.MediaPlayer2` and
//! `org.mpris.MediaPlayer2.Player` interfaces. This is the object itself, transport free: properties as D-Bus values, methods as calls,
//! signals as a queue the bus binding drains. The D-Bus binding (the session bus, introspection) wraps `Mpris::get`, `set`, `call`
//! and `take_signals` and is a thin layer.
use crate::keys::{Player, Router, Status};
use std::collections::BTreeMap;

pub const BUS_NAME: &str = "org.mpris.MediaPlayer2.sankasi-music";
pub const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";
pub const SEEK_SIGNAL_THRESHOLD_US: i64 = 1_000_000;

/// The D-Bus values the properties and arguments use.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    I64(i64),
    F64(f64),
    Str(String),
    StrArray(Vec<String>),
    ObjectPath(String),
    Dict(BTreeMap<String, Value>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Signal {
    /// `Seeked(x)`: the position, in microseconds, after a jump
    Seeked(i64),
    /// `PropertiesChanged` names
    PropertiesChanged(Vec<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Call {
    Raise,
    Quit,
    Next,
    Previous,
    Pause,
    PlayPause,
    Stop,
    Play,
    /// relative, microseconds
    Seek(i64),
    /// absolute, microseconds (the track id is checked)
    SetPosition(String, i64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum CallError {
    NoSuchTrack,
    NotSeekable,
}

pub struct Mpris {
    pub player: Player,
    pub volume: f64,
    pub rate: f64,
    /// asked for by `Raise`: the shell activates the window
    pub raise_requested: bool,
    /// asked for by `Quit`
    pub quit_requested: bool,
    /// the position the clock would reach by itself, to tell a jump from time passing
    expected_us: i64,
    signals: Vec<Signal>,
}

fn track_id(i: usize) -> String {
    format!("/org/sankasi/music/track/{i}")
}

impl Mpris {
    pub fn new(player: Player) -> Mpris {
        Mpris { player, volume: 1.0, rate: 1.0, raise_requested: false, quit_requested: false, expected_us: 0, signals: vec![] }
    }

    pub fn take_signals(&mut self) -> Vec<Signal> {
        std::mem::take(&mut self.signals)
    }

    /// Time passes while playing: the position moves by itself and is not a seek.
    pub fn tick(&mut self, elapsed_us: i64) {
        if self.player.status == Status::Playing {
            let adv = (elapsed_us as f64 * self.rate) as i64;
            self.player.position_us += adv;
            self.expected_us = self.player.position_us;
        }
    }

    /// The position as the audio engine counts it: the clock itself, so no Seeked signal.
    pub fn clock_position(&mut self, us: i64) {
        self.player.position_us = us;
        self.expected_us = us;
    }

    /// The position changed by something other than the clock (the scrub bar, `Seek`, `SetPosition`): the `Seeked` signal when the
    /// jump is more than a second.
    pub fn position_changed(&mut self, new_us: i64) {
        let new_us = new_us.max(0);
        let jump = (new_us - self.expected_us).abs();
        self.player.position_us = new_us;
        self.expected_us = new_us;
        if jump > SEEK_SIGNAL_THRESHOLD_US {
            self.signals.push(Signal::Seeked(new_us));
        }
    }

    /// The window changed what plays (it set the queue and the state itself): tell the bus the named properties changed.
    pub fn changed(&mut self, names: &[&str]) {
        self.expected_us = self.player.position_us;
        self.signals.push(Signal::PropertiesChanged(names.iter().map(|n| n.to_string()).collect()));
    }

    pub fn playback_status(&self) -> &'static str {
        match self.player.status {
            Status::Playing => "Playing",
            Status::Paused => "Paused",
            Status::Stopped => "Stopped",
        }
    }

    pub fn metadata(&self) -> BTreeMap<String, Value> {
        let mut m = BTreeMap::new();
        if let (Some(c), Some(t)) = (self.player.queue.current, self.player.queue.current_track()) {
            m.insert("mpris:trackid".into(), Value::ObjectPath(track_id(c)));
            m.insert("mpris:length".into(), Value::I64(t.duration_ms as i64 * 1000));
            if let Some(cover) = &t.cover {
                m.insert("mpris:artUrl".into(), Value::Str(format!("file://{}", cover.display())));
            }
            m.insert("xesam:title".into(), Value::Str(t.title.clone()));
            m.insert("xesam:artist".into(), Value::StrArray(vec![t.artist.clone()]));
            m.insert("xesam:album".into(), Value::Str(t.album.clone()));
            m.insert("xesam:albumArtist".into(), Value::StrArray(vec![t.album_artist.clone()]));
            m.insert("xesam:trackNumber".into(), Value::I64(t.track_no as i64));
            m.insert("xesam:url".into(), Value::Str(format!("file://{}", t.path.display())));
        }
        m
    }

    /// A property of either interface.
    pub fn get(&self, interface: &str, name: &str) -> Option<Value> {
        let has_track = self.player.queue.current_track().is_some();
        Some(match (interface, name) {
            ("org.mpris.MediaPlayer2", "CanQuit") => Value::Bool(true),
            ("org.mpris.MediaPlayer2", "CanRaise") => Value::Bool(true),
            ("org.mpris.MediaPlayer2", "HasTrackList") => Value::Bool(false),
            ("org.mpris.MediaPlayer2", "Identity") => Value::Str("Music".into()),
            ("org.mpris.MediaPlayer2", "DesktopEntry") => Value::Str("sankasi-music".into()),
            ("org.mpris.MediaPlayer2", "SupportedUriSchemes") => Value::StrArray(vec!["file".into()]),
            ("org.mpris.MediaPlayer2", "SupportedMimeTypes") => Value::StrArray(["audio/flac", "audio/mpeg", "audio/aac", "audio/mp4", "audio/ogg", "audio/wav"].map(String::from).to_vec()),
            ("org.mpris.MediaPlayer2.Player", "PlaybackStatus") => Value::Str(self.playback_status().into()),
            ("org.mpris.MediaPlayer2.Player", "Metadata") => Value::Dict(self.metadata()),
            ("org.mpris.MediaPlayer2.Player", "Position") => Value::I64(self.player.position_us),
            ("org.mpris.MediaPlayer2.Player", "Rate") => Value::F64(self.rate),
            ("org.mpris.MediaPlayer2.Player", "MinimumRate") => Value::F64(1.0),
            ("org.mpris.MediaPlayer2.Player", "MaximumRate") => Value::F64(1.0),
            ("org.mpris.MediaPlayer2.Player", "Volume") => Value::F64(self.volume),
            ("org.mpris.MediaPlayer2.Player", "LoopStatus") => Value::Str(match self.player.queue.repeat {
                crate::queue::Repeat::Off => "None",
                crate::queue::Repeat::All => "Playlist",
                crate::queue::Repeat::One => "Track",
            }.into()),
            ("org.mpris.MediaPlayer2.Player", "Shuffle") => Value::Bool(self.player.queue.shuffle),
            ("org.mpris.MediaPlayer2.Player", "CanGoNext") => Value::Bool(self.player.queue.current.map_or(!self.player.queue.items.is_empty(), |c| c + 1 < self.player.queue.items.len() || self.player.queue.repeat != crate::queue::Repeat::Off)),
            ("org.mpris.MediaPlayer2.Player", "CanGoPrevious") => Value::Bool(self.player.queue.current.is_some_and(|c| c > 0 || self.player.queue.repeat == crate::queue::Repeat::All)),
            ("org.mpris.MediaPlayer2.Player", "CanPlay") | ("org.mpris.MediaPlayer2.Player", "CanPause") => Value::Bool(has_track || !self.player.queue.items.is_empty()),
            ("org.mpris.MediaPlayer2.Player", "CanSeek") => Value::Bool(has_track),
            ("org.mpris.MediaPlayer2.Player", "CanControl") => Value::Bool(true),
            _ => return None,
        })
    }

    /// The writable properties: Volume, LoopStatus, Shuffle (Rate is fixed at 1).
    pub fn set(&mut self, interface: &str, name: &str, v: Value) -> bool {
        use crate::queue::Repeat;
        match (interface, name, v) {
            ("org.mpris.MediaPlayer2.Player", "Volume", Value::F64(x)) => {
                self.volume = x.clamp(0.0, 1.0);
                self.signals.push(Signal::PropertiesChanged(vec!["Volume".into()]));
                true
            }
            ("org.mpris.MediaPlayer2.Player", "Shuffle", Value::Bool(b)) => {
                self.player.queue.shuffle = b;
                self.signals.push(Signal::PropertiesChanged(vec!["Shuffle".into()]));
                true
            }
            ("org.mpris.MediaPlayer2.Player", "LoopStatus", Value::Str(s)) => {
                self.player.queue.repeat = match s.as_str() {
                    "None" => Repeat::Off,
                    "Playlist" => Repeat::All,
                    "Track" => Repeat::One,
                    _ => return false,
                };
                self.signals.push(Signal::PropertiesChanged(vec!["LoopStatus".into()]));
                true
            }
            _ => false,
        }
    }

    /// A method call. Transport calls go through the same router as the media keys, so a key and `playerctl next` do the same.
    pub fn call(&mut self, c: Call) -> Result<(), CallError> {
        use crate::keys::MediaKey;
        let before = (self.player.status, self.player.queue.current);
        match c {
            Call::Raise => self.raise_requested = true,
            // Quit stops playback first, then asks the app to close
            Call::Quit => {
                self.player.stop();
                self.quit_requested = true;
            }
            Call::Next => {
                Router::handle(&mut self.player, MediaKey::Next);
            }
            Call::Previous => {
                Router::handle(&mut self.player, MediaKey::Previous);
            }
            Call::PlayPause => {
                Router::handle(&mut self.player, MediaKey::PlayPause);
            }
            Call::Pause => self.player.pause(),
            Call::Play => self.player.play(),
            Call::Stop => self.player.stop(),
            Call::Seek(offset) => {
                if self.player.queue.current_track().is_none() {
                    return Err(CallError::NotSeekable);
                }
                let len = self.player.queue.current_track().map_or(0, |t| t.duration_ms as i64 * 1000);
                let target = (self.player.position_us + offset).clamp(0, len);
                self.position_changed(target);
            }
            Call::SetPosition(id, pos) => {
                let cur = self.player.queue.current.ok_or(CallError::NotSeekable)?;
                if id != track_id(cur) {
                    return Err(CallError::NoSuchTrack);
                }
                let len = self.player.queue.current_track().map_or(0, |t| t.duration_ms as i64 * 1000);
                if pos < 0 || pos > len {
                    return Ok(());
                }
                self.position_changed(pos);
            }
        }
        if (self.player.status, self.player.queue.current) != before {
            let mut names = vec!["PlaybackStatus".to_string()];
            if self.player.queue.current != before.1 {
                names.push("Metadata".into());
                self.expected_us = 0;
            }
            self.signals.push(Signal::PropertiesChanged(names));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::Queue;
    use crate::Track;
    use std::path::PathBuf;

    fn t(i: usize, secs: u64) -> Track {
        Track { path: PathBuf::from(format!("/m/{i}.mp3")), title: format!("Song {i}"), artist: "Miles Davis".into(), album: "Kind of Blue".into(), album_artist: "Miles Davis".into(), year: 1959, track_no: i as u32, disc_no: 1, duration_ms: secs * 1000, disc_id: None, modified: 0, size: 0, added: 0, cover: None }
    }

    fn mpris() -> Mpris {
        let mut q = Queue::new(1);
        q.add_all([t(1, 300), t(2, 200), t(3, 100)]);
        q.current = Some(0);
        let mut p = Player::new(q);
        p.status = Status::Playing;
        Mpris::new(p)
    }

    const P: &str = "org.mpris.MediaPlayer2.Player";

    #[test]
    fn the_bus_name_and_path_are_the_music_apps() {
        assert_eq!(BUS_NAME, "org.mpris.MediaPlayer2.sankasi-music");
        assert_eq!(OBJECT_PATH, "/org/mpris/MediaPlayer2");
    }

    #[test]
    fn metadata_during_playback_has_the_title_and_artist_playerctl_prints() {
        let m = mpris();
        let Some(Value::Dict(md)) = m.get(P, "Metadata") else { panic!("no metadata") };
        assert_eq!(md["xesam:title"], Value::Str("Song 1".into()));
        assert_eq!(md["xesam:artist"], Value::StrArray(vec!["Miles Davis".into()]));
        assert_eq!(md["mpris:length"], Value::I64(300_000_000));
        assert_eq!(m.get(P, "PlaybackStatus"), Some(Value::Str("Playing".into())));
        assert_eq!(m.get(P, "Rate"), Some(Value::F64(1.0)));
        assert_eq!(m.get(P, "Volume"), Some(Value::F64(1.0)));
        assert!(matches!(m.get(P, "Position"), Some(Value::I64(0))));
    }

    #[test]
    fn seek_60_moves_the_position_and_emits_seeked() {
        let mut m = mpris();
        m.tick(10_000_000);
        m.take_signals();
        m.call(Call::Seek(60_000_000)).unwrap();
        assert_eq!(m.get(P, "Position"), Some(Value::I64(70_000_000)));
        assert_eq!(m.take_signals(), vec![Signal::Seeked(70_000_000)]);
    }

    #[test]
    fn time_passing_or_a_jump_of_a_second_or_less_is_not_a_seek() {
        let mut m = mpris();
        m.tick(5_000_000);
        assert!(m.take_signals().is_empty(), "playing is not seeking");
        m.position_changed(5_000_000 + 900_000);
        assert!(m.take_signals().is_empty(), "under a second");
        m.position_changed(5_900_000 + 5_000_000);
        assert_eq!(m.take_signals(), vec![Signal::Seeked(10_900_000)], "a manual scrub over a second");
    }

    #[test]
    fn set_position_checks_the_track_id_and_the_bounds() {
        let mut m = mpris();
        assert_eq!(m.call(Call::SetPosition("/wrong".into(), 1_000_000)), Err(CallError::NoSuchTrack));
        m.call(Call::SetPosition(track_id(0), 120_000_000)).unwrap();
        assert_eq!(m.get(P, "Position"), Some(Value::I64(120_000_000)));
        m.call(Call::SetPosition(track_id(0), 999_000_000)).unwrap();
        assert_eq!(m.get(P, "Position"), Some(Value::I64(120_000_000)), "past the end is ignored");
        m.call(Call::Seek(-999_000_000)).unwrap();
        assert_eq!(m.get(P, "Position"), Some(Value::I64(0)), "a seek back stops at the start");
    }

    #[test]
    fn transport_calls_use_the_same_path_as_the_media_keys() {
        let mut m = mpris();
        m.call(Call::Next).unwrap();
        assert_eq!(m.player.queue.current, Some(1));
        let sig = m.take_signals();
        assert!(matches!(&sig[..], [Signal::PropertiesChanged(n)] if n.contains(&"Metadata".to_string())));
        m.call(Call::Pause).unwrap();
        assert_eq!(m.get(P, "PlaybackStatus"), Some(Value::Str("Paused".into())));
        m.call(Call::Play).unwrap();
        assert_eq!(m.get(P, "PlaybackStatus"), Some(Value::Str("Playing".into())));
        m.call(Call::Stop).unwrap();
        assert_eq!(m.get(P, "PlaybackStatus"), Some(Value::Str("Stopped".into())));
        assert_eq!(m.get(P, "CanGoNext"), Some(Value::Bool(true)));
    }

    #[test]
    fn raise_asks_for_the_window_and_quit_stops_playback_then_closes() {
        let mut m = mpris();
        m.call(Call::Raise).unwrap();
        assert!(m.raise_requested && !m.quit_requested);
        m.call(Call::Quit).unwrap();
        assert_eq!(m.player.status, Status::Stopped);
        assert!(m.quit_requested);
        assert_eq!(m.get("org.mpris.MediaPlayer2", "CanRaise"), Some(Value::Bool(true)));
        assert_eq!(m.get("org.mpris.MediaPlayer2", "CanQuit"), Some(Value::Bool(true)));
        assert_eq!(m.get("org.mpris.MediaPlayer2", "Identity"), Some(Value::Str("Music".into())));
    }

    #[test]
    fn volume_loop_and_shuffle_are_writable() {
        let mut m = mpris();
        assert!(m.set(P, "Volume", Value::F64(0.4)));
        assert_eq!(m.get(P, "Volume"), Some(Value::F64(0.4)));
        assert!(m.set(P, "Volume", Value::F64(7.0)));
        assert_eq!(m.get(P, "Volume"), Some(Value::F64(1.0)));
        assert!(m.set(P, "LoopStatus", Value::Str("Playlist".into())));
        assert_eq!(m.get(P, "LoopStatus"), Some(Value::Str("Playlist".into())));
        assert!(!m.set(P, "LoopStatus", Value::Str("Sideways".into())));
        assert!(m.set(P, "Shuffle", Value::Bool(true)));
        assert_eq!(m.get(P, "Shuffle"), Some(Value::Bool(true)));
        assert!(!m.set(P, "Rate", Value::F64(2.0)), "the rate is fixed at 1");
        assert_eq!(m.get(P, "Nonsense"), None);
    }

    #[test]
    fn with_nothing_queued_there_is_no_metadata_and_no_seek() {
        let mut m = Mpris::new(Player::new(Queue::new(1)));
        assert!(m.metadata().is_empty());
        assert_eq!(m.call(Call::Seek(1_000_000)), Err(CallError::NotSeekable));
        assert_eq!(m.get(P, "CanSeek"), Some(Value::Bool(false)));
    }
}
