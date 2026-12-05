//! The Sankasi sound theme (freedesktop sound theme, `/usr/share/sounds/Sankasi`, source `design/sound-theme/Sankasi`) and
//! `play_event(name)`.
//!
//! Event names follow the freedesktop sound naming spec: `desktop-login`, `message-new-instant` (notification),
//! `audio-volume-change` (volume tick), `dialog-error`, `screen-capture` (shutter), `trash-empty`, ...
//! `play_event` honours the person's sound-effects setting (`$XDG_CONFIG_HOME/sankasi/sound-effects.json`,
//! `{"enabled": true, "volume": 0.7}`; Settings writes it) and `SANKASI_SOUND_EVENTS=off`. Playback goes through the system's
//! own player (`pw-play`, then `paplay`, then `aplay`), so no audio library is linked into the apps.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A test's own player and settings: set for the calling thread by `testing::FakePlayer::install`, so tests running side by side
/// on other threads (cargo's default) never share a player, a settings file, a throttle or a clock. Nothing is read from or written to
/// the process environment for it.
struct Sink {
    script: PathBuf,
    config: PathBuf,
    last: HashMap<String, Instant>,
    skew: Duration,
}

thread_local! {
    static SINK: RefCell<Option<Sink>> = const { RefCell::new(None) };
}

fn sink_script() -> Option<PathBuf> {
    SINK.with(|s| s.borrow().as_ref().map(|k| k.script.clone()))
}

/// The person's sound-effects setting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundSettings {
    /// Master switch for event sounds.
    pub enabled: bool,
    /// Event sound volume, 0.0 to 1.0.
    pub volume: f32,
}

impl Default for SoundSettings {
    fn default() -> Self {
        SoundSettings { enabled: true, volume: 0.7 }
    }
}

impl SoundSettings {
    fn clamped(mut self) -> Self {
        self.volume = if self.volume.is_finite() { self.volume.clamp(0.0, 1.0) } else { 0.7 };
        self
    }

    /// Where Settings keeps it.
    pub fn path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("sankasi/sound-effects.json"))
    }

    /// The setting in force; defaults when the file is absent or unreadable. `SANKASI_SOUND_EVENTS=off` disables.
    pub fn load() -> Self {
        // a test's own sink: its own settings file, and the environment of other tests is none of its business
        if let Some(path) = SINK.with(|s| s.borrow().as_ref().map(|k| k.config.join("sankasi/sound-effects.json"))) {
            let mut s = Self::load_from(&path).unwrap_or_default();
            if std::env::var("SANKASI_SOUND_EVENTS").is_ok_and(|v| matches!(v.as_str(), "off" | "0" | "false" | "mute")) {
                s.enabled = false;
            }
            return s;
        }
        let mut s = Self::path().and_then(|p| Self::load_from(&p)).unwrap_or_default();
        if std::env::var("SANKASI_SOUND_EVENTS").is_ok_and(|v| matches!(v.as_str(), "off" | "0" | "false" | "mute")) {
            s.enabled = false;
        }
        s
    }

    pub fn load_from(path: &Path) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
        let d = Self::default();
        Some(
            SoundSettings {
                enabled: v.get("enabled").and_then(|b| b.as_bool()).unwrap_or(d.enabled),
                volume: v.get("volume").and_then(|n| n.as_f64()).map(|n| n as f32).unwrap_or(d.volume),
            }
            .clamped(),
        )
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let s = self.clamped();
        std::fs::write(path, format!("{{\"enabled\": {}, \"volume\": {:.2}}}\n", s.enabled, s.volume))
    }

    /// True when an event sound would actually be heard.
    pub fn audible(&self) -> bool {
        self.enabled && self.volume > 0.0
    }
}

fn theme_roots() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = std::env::var_os("SANKASI_SOUND_THEME_DIR") {
        v.push(PathBuf::from(d));
    }
    if let Some(h) = std::env::var_os("XDG_DATA_HOME") {
        v.push(PathBuf::from(h).join("sounds/Sankasi"));
    }
    v.push(PathBuf::from("/usr/local/share/sounds/Sankasi"));
    v.push(PathBuf::from("/usr/share/sounds/Sankasi"));
    #[cfg(debug_assertions)]
    v.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../design/sound-theme/Sankasi"));
    v
}

/// The sound file for an event name: `<theme>/stereo/<name>.{oga,ogg,wav}`.
pub fn find_sound(name: &str) -> Option<PathBuf> {
    find_sound_in(&theme_roots(), name)
}

pub fn find_sound_in(roots: &[PathBuf], name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains('/') || name.contains("..") {
        return None;
    }
    for r in roots {
        for ext in ["oga", "ogg", "wav"] {
            let p = r.join("stereo").join(format!("{name}.{ext}"));
            if p.exists() {
                return Some(p);
            }
        }
    }
    None
}

fn on_path(prog: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(prog).is_file()))
}

/// The command line that plays `file` at `volume` (0..1) with the first player `have` says exists. `aplay` cannot change the
/// volume, so it is used only at (nearly) full volume rather than ignoring the setting.
pub fn player_command(file: &Path, volume: f32, have: &dyn Fn(&str) -> bool) -> Option<Vec<String>> {
    let f = file.to_string_lossy().to_string();
    let v = volume.clamp(0.0, 1.0);
    // SANKASI_SOUND_PLAYER=<program>: run that instead of the system players, as `<program> <volume 0..1> <file>`.
    // Tests give it a script that logs its arguments (a fake player); an admin can point it at another player.
    if let Some(p) = sink_script() {
        return Some(vec![p.to_string_lossy().to_string(), format!("{v:.2}"), f]);
    }
    if let Some(p) = std::env::var_os("SANKASI_SOUND_PLAYER").filter(|p| !p.is_empty()) {
        return Some(vec![p.to_string_lossy().to_string(), format!("{v:.2}"), f]);
    }
    if have("pw-play") {
        return Some(vec!["pw-play".into(), format!("--volume={v:.2}"), f]);
    }
    if have("paplay") {
        return Some(vec!["paplay".into(), format!("--volume={}", (v * 65536.0).round() as u32), f]);
    }
    if have("aplay") && v >= 0.95 {
        return Some(vec!["aplay".into(), "-q".into(), f]);
    }
    None
}

/// What `play_event` would run for `name` under `settings` (None: muted, unknown event, or no player). Pure, for tests.
pub fn plan_event(name: &str, settings: &SoundSettings, roots: &[PathBuf], have: &dyn Fn(&str) -> bool) -> Option<Vec<String>> {
    if !settings.audible() {
        return None;
    }
    let file = find_sound_in(roots, name)?;
    player_command(&file, settings.volume, have)
}

static LAST: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
/// The throttle's clock runs this far ahead of the wall clock: zero in the apps; a test moves it (`testing::FakePlayer::advance`)
/// instead of sleeping, so what it asserts never depends on how fast the machine is.
static SKEW: Mutex<Duration> = Mutex::new(Duration::ZERO);

fn now() -> Instant {
    let own = SINK.with(|s| s.borrow().as_ref().map(|k| k.skew));
    Instant::now() + own.unwrap_or_else(|| *SKEW.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A repeat of the same event within `gap` is dropped (a held volume key does not stack ticks). The key includes the player in
/// force, so a fake player's test is not throttled by another test's earlier tick.
fn throttled(name: &str, gap: Duration) -> bool {
    let at = now();
    // a test's sink keeps its own throttle
    let own = SINK.with(|s| {
        s.borrow_mut().as_mut().map(|k| {
            if k.last.get(name).is_some_and(|t| at.saturating_duration_since(*t) < gap) {
                true
            } else {
                k.last.insert(name.to_string(), at);
                false
            }
        })
    });
    if let Some(dropped) = own {
        return dropped;
    }
    let key = format!("{name}\0{}", std::env::var("SANKASI_SOUND_PLAYER").unwrap_or_default());
    let mut g = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    let now = now();
    if m.get(&key).is_some_and(|t| now.saturating_duration_since(*t) < gap) {
        return true;
    }
    m.insert(key, now);
    false
}

/// Play the event sound `name` (non-blocking). False when nothing was started: muted, unknown event, no player, or a repeat
/// of the same event within 60 ms.
pub fn play_event(name: &str) -> bool {
    play_event_min_gap(name, Duration::from_millis(60))
}

/// The alert volume (0.0 to 1.0): `alert_volume` of the sound-effects file (the `alert-volume` setting), the event sound volume when the file has none.
pub fn alert_volume() -> f32 {
    let path = SINK
        .with(|s| s.borrow().as_ref().map(|k| k.config.join("sankasi/sound-effects.json")))
        .or_else(SoundSettings::path);
    let own = path
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("alert_volume").and_then(|n| n.as_f64()))
        .map(|n| n as f32);
    own.filter(|n| n.is_finite()).map_or_else(|| SoundSettings::load().volume, |n| n.clamp(0.0, 1.0))
}

/// Whether an alert sound would be heard: event sounds on (`event-sounds-enabled`) and an alert volume above zero.
pub fn alert_audible() -> bool {
    SoundSettings::load().enabled && alert_volume() > 0.0
}

/// Play the alert sound `name` at the alert volume (non-blocking); false when muted, unknown, or no player.
pub fn play_alert(name: &str) -> bool {
    let mut settings = SoundSettings::load();
    settings.volume = alert_volume();
    play_with(name, Duration::from_millis(60), settings)
}

/// [`play_event`] that also drops a repeat of the same event within `gap` (a held volume key plays a tick at most every
/// 80 ms or so).
pub fn play_event_min_gap(name: &str, gap: Duration) -> bool {
    play_with(name, gap, SoundSettings::load())
}

fn play_with(name: &str, gap: Duration, settings: SoundSettings) -> bool {
    let have = |p: &str| sink_script().is_some() || std::env::var_os("SANKASI_SOUND_PLAYER").is_some_and(|v| !v.is_empty()) || on_path(p);
    let Some(cmd) = plan_event(name, &settings, &theme_roots(), &have) else {
        return false;
    };
    if throttled(name, gap) {
        return false;
    }
    match std::process::Command::new(&cmd[0])
        .args(&cmd[1..])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            true
        }
        Err(_) => false,
    }
}

/// A fake player for tests (also in other crates' tests): a script that appends the volume and sound file it was asked to play to a log,
/// and an empty settings directory (default settings: enabled, volume 0.7). It belongs to the calling thread, which is the test's: a sound
/// played by that thread goes to this player and to no other test's, so tests may run in parallel and need no `serial_test`. (A sound
/// played from a thread the test spawned does not see it: use [`FakePlayer::install_process_wide`], which sets the process environment.)
pub mod testing {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    pub struct FakePlayer {
        dir: PathBuf,
        /// the environment the process-wide kind changed, put back on drop
        saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
        process_wide: bool,
    }

    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    impl FakePlayer {
        fn make_dir() -> (PathBuf, PathBuf) {
            use std::os::unix::fs::PermissionsExt;
            let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("sankasi-fake-player-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("config")).unwrap();
            let script = dir.join("player.sh");
            std::fs::write(&script, format!("#!/bin/sh\necho \"$1 $(basename \"$2\")\" >> '{}'\n", dir.join("played.log").display())).unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            (dir, script)
        }

        /// This test's own player and settings, for sounds played by the calling thread.
        pub fn install() -> FakePlayer {
            let (dir, script) = Self::make_dir();
            super::SINK.with(|s| {
                *s.borrow_mut() = Some(super::Sink { script, config: dir.join("config"), last: Default::default(), skew: Duration::ZERO });
            });
            FakePlayer { dir, saved: Vec::new(), process_wide: false }
        }

        /// The old kind: the player and settings are in the process environment, so a sound played from any thread reaches it. Tests that
        /// use it must not run in parallel with each other (`serial_test`).
        pub fn install_process_wide() -> FakePlayer {
            let (dir, script) = Self::make_dir();
            let keys = ["SANKASI_SOUND_PLAYER", "XDG_CONFIG_HOME", "SANKASI_SOUND_EVENTS"];
            let saved = keys.iter().map(|k| (*k, std::env::var_os(k))).collect();
            std::env::set_var("SANKASI_SOUND_PLAYER", &script);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("config"));
            std::env::remove_var("SANKASI_SOUND_EVENTS");
            // a fresh throttle and clock for this test
            *super::LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *super::SKEW.lock().unwrap_or_else(|e| e.into_inner()) = Duration::ZERO;
            FakePlayer { dir, saved, process_wide: true }
        }

        /// Move the throttle's clock forward (what a test would otherwise sleep for): a repeat of an event after `by` is not a
        /// repeat within the 60 ms gap.
        pub fn advance(&self, by: Duration) {
            if self.process_wide {
                *super::SKEW.lock().unwrap_or_else(|e| e.into_inner()) += by;
            } else {
                super::SINK.with(|s| {
                    if let Some(k) = s.borrow_mut().as_mut() {
                        k.skew += by;
                    }
                });
            }
        }

        /// Write the sound-effects setting the fake run uses.
        pub fn set(&self, s: super::SoundSettings) {
            s.save_to(&self.dir.join("config/sankasi/sound-effects.json")).unwrap();
        }

        /// Write the sound-effects file with an `alert_volume` too (the `alert-volume` setting).
        pub fn set_alerts(&self, enabled: bool, volume: f32, alert_volume: f32) {
            let path = self.dir.join("config/sankasi/sound-effects.json");
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, format!("{{\"enabled\": {enabled}, \"volume\": {volume:.2}, \"alert_volume\": {alert_volume:.2}}}\n")).unwrap();
        }

        /// The `<volume> <file>` lines the player was started with so far (waits up to `wait` for at least `n` of them).
        pub fn played_n(&self, n: usize, wait: Duration) -> Vec<String> {
            let t = Instant::now();
            loop {
                let v: Vec<String> = std::fs::read_to_string(self.dir.join("played.log")).unwrap_or_default().lines().map(String::from).collect();
                if v.len() >= n || t.elapsed() > wait {
                    return v;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        /// Everything played, after giving a started player 300 ms to log (use for "nothing was played" checks too).
        pub fn played(&self) -> Vec<String> {
            std::thread::sleep(Duration::from_millis(300));
            self.played_n(0, Duration::ZERO)
        }
    }

    impl Drop for FakePlayer {
        fn drop(&mut self) {
            if self.process_wide {
                for (k, v) in &self.saved {
                    match v {
                        Some(v) => std::env::set_var(k, v),
                        None => std::env::remove_var(k),
                    }
                }
                *super::SKEW.lock().unwrap_or_else(|e| e.into_inner()) = Duration::ZERO;
            } else {
                super::SINK.with(|s| *s.borrow_mut() = None);
            }
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../design/sound-theme/Sankasi")
    }

    const EVENTS: &[&str] = &[
        "desktop-login", "desktop-logout", "service-login", "service-logout", "message-new-instant", "message", "notification",
        "audio-volume-change", "dialog-error", "dialog-warning", "dialog-information", "bell", "complete", "screen-capture",
        "trash-empty", "power-plug", "power-unplug", "device-added", "device-removed",
    ];

    /// (channels, rate, bits, interleaved samples) of a PCM WAV.
    fn read_wav(p: &Path) -> (u16, u32, u16, Vec<i16>) {
        let b = std::fs::read(p).unwrap();
        assert_eq!(&b[0..4], b"RIFF");
        assert_eq!(&b[8..12], b"WAVE");
        let (mut ch, mut rate, mut bits, mut data) = (0u16, 0u32, 0u16, Vec::new());
        let mut o = 12;
        while o + 8 <= b.len() {
            let id = &b[o..o + 4];
            let len = u32::from_le_bytes(b[o + 4..o + 8].try_into().unwrap()) as usize;
            let body = &b[o + 8..(o + 8 + len).min(b.len())];
            if id == b"fmt " {
                assert_eq!(u16::from_le_bytes(body[0..2].try_into().unwrap()), 1, "PCM");
                ch = u16::from_le_bytes(body[2..4].try_into().unwrap());
                rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
                bits = u16::from_le_bytes(body[14..16].try_into().unwrap());
            } else if id == b"data" {
                data = body.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
            }
            o += 8 + len + (len & 1);
        }
        (ch, rate, bits, data)
    }

    #[test]
    fn every_event_has_a_sound_in_the_theme() {
        for e in EVENTS {
            assert!(find_sound_in(&[root()], e).is_some(), "no sound for {e}");
        }
        let idx = std::fs::read_to_string(root().join("index.theme")).unwrap();
        assert!(idx.contains("[Sound Theme]") && idx.contains("Name=Sankasi") && idx.contains("Directories=stereo"));
        assert!(root().join("LICENSE").is_file());
    }

    #[test]
    fn sounds_are_short_quiet_clean_and_not_silent() {
        for e in EVENTS {
            let p = find_sound_in(&[root()], e).unwrap();
            let (ch, rate, bits, s) = read_wav(&p);
            assert_eq!((ch, rate, bits), (2, 44100, 16), "{e}");
            let secs = s.len() as f32 / 2.0 / rate as f32;
            let max = if *e == "audio-volume-change" { 0.12 } else { 2.5 };
            assert!(secs > 0.03 && secs <= max, "{e} lasts {secs:.2}s");
            let peak = s.iter().map(|v| v.unsigned_abs() as f32 / 32768.0).fold(0.0, f32::max);
            assert!(peak > 0.08 && peak < 0.75, "{e} peak {peak:.2} (audible, with headroom)");
            let rms = (s.iter().map(|v| (*v as f32 / 32768.0).powi(2)).sum::<f32>() / s.len() as f32).sqrt();
            assert!(rms > 0.01, "{e} is nearly silent (rms {rms:.4})");
            let mean = s.iter().map(|v| *v as f32).sum::<f32>() / s.len() as f32 / 32768.0;
            assert!(mean.abs() < 0.02, "{e} has a DC offset {mean:.3}");
            // ends in silence (no click when playback stops)
            let tail = &s[s.len() - 2 * 44..];
            assert!(tail.iter().all(|v| v.unsigned_abs() < 300), "{e} ends with a click");
            // starts softly
            assert!(s[0].unsigned_abs() < 2000, "{e} starts with a click");
        }
    }

    /// ITU-R BS.1770 K-weighted loudness (dB) of the left channel's active part (to the last sample above -50 dB re its peak), the same
    /// measure tools/sounds/gen_sound_theme.py normalises to: so what is asserted here is what the generator aimed for.
    fn loudness_lu(s: &[i16]) -> f32 {
        let x: Vec<f64> = s.chunks_exact(2).map(|c| c[0] as f64 / 32768.0).collect();
        let fs = 44100.0f64;
        let biquad = |x: &[f64], b: [f64; 3], a: [f64; 3]| -> Vec<f64> {
            let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
            x.iter()
                .map(|&v| {
                    let o = b[0] * v + b[1] * x1 + b[2] * x2 - a[1] * y1 - a[2] * y2;
                    x2 = x1;
                    x1 = v;
                    y2 = y1;
                    y1 = o;
                    o
                })
                .collect()
        };
        let (g, f0, q) = (3.999843853973347f64, 1681.9744509555319f64, 0.7071752369554196f64);
        let k = (std::f64::consts::PI * f0 / fs).tan();
        let vh = 10f64.powf(g / 20.0);
        let vb = vh.powf(0.4996667741545416);
        let a0 = 1.0 + k / q + k * k;
        let y = biquad(&x, [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0], [1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0]);
        let (f0, q) = (38.13547087602444f64, 0.5003270373238773f64);
        let k = (std::f64::consts::PI * f0 / fs).tan();
        let a0 = 1.0 + k / q + k * k;
        let y = biquad(&y, [1.0, -2.0, 1.0], [1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0]);
        let peak = x.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let last = x.iter().rposition(|v| v.abs() > peak * 10f64.powf(-50.0 / 20.0)).unwrap_or(0);
        let p = y[..=last].iter().map(|v| v * v).sum::<f64>() / (last + 1) as f64;
        (-0.691 + 10.0 * p.max(1e-12).log10()) as f32
    }

    fn lu_of(event: &str) -> f32 {
        loudness_lu(&read_wav(&find_sound_in(&[root()], event).unwrap()).3)
    }

    /// Audit (26 Nov): the error was 7 dB louder than the login and the tick as loud as a chime. Now every event is brought to its own
    /// perceived-loudness target: chimes together, the error no louder than a notification, the tick a quiet tick.
    #[test]
    fn loudness_is_balanced_across_the_events() {
        let chimes = ["desktop-login", "desktop-logout", "message-new-instant", "notification", "bell", "complete", "message"];
        let lus: Vec<f32> = chimes.iter().map(|e| lu_of(e)).collect();
        let (lo, hi) = (lus.iter().cloned().fold(f32::MAX, f32::min), lus.iter().cloned().fold(f32::MIN, f32::max));
        assert!(hi - lo <= 2.0, "chimes within 2 dB of each other: {chimes:?} {lus:?}");
        let reference = lu_of("message-new-instant");
        assert!((-27.0..=-23.0).contains(&reference), "reference loudness {reference}");
        let err = lu_of("dialog-error");
        assert!(err <= reference + 1.5 && err >= reference - 1.5, "the error ({err}) is as loud as a notification ({reference}), not louder");
        assert!(lu_of("dialog-warning") <= reference + 1.5);
        let tick = lu_of("audio-volume-change");
        assert!(tick <= reference - 4.0 && tick >= -34.0, "the volume tick is quiet ({tick}) next to a chime ({reference}) but audible");
        for e in ["screen-capture", "trash-empty", "dialog-information", "power-plug", "power-unplug"] {
            let v = lu_of(e);
            assert!(v >= reference - 5.0 && v <= reference + 1.5, "{e}: {v} against {reference}");
        }
    }

    #[test]
    fn different_events_sound_different() {
        let a = read_wav(&find_sound_in(&[root()], "dialog-error").unwrap()).3;
        let b = read_wav(&find_sound_in(&[root()], "message-new-instant").unwrap()).3;
        let c = read_wav(&find_sound_in(&[root()], "screen-capture").unwrap()).3;
        assert!(a != b && b != c && a != c);
        // the shutter is noise-like (many zero crossings), the chimes are tonal
        let zc = |v: &[i16]| v.windows(2).filter(|w| (w[0] >= 0) != (w[1] >= 0)).count() as f32 / v.len() as f32;
        assert!(zc(&c) > zc(&a), "shutter {:.3} vs error {:.3}", zc(&c), zc(&a));
    }

    #[test]
    #[serial_test::serial]
    fn settings_roundtrip_clamp_and_defaults() {
        let d = std::env::temp_dir().join(format!("a16-snd-{}", std::process::id()));
        let p = d.join("sound-effects.json");
        assert!(SoundSettings::load_from(&p).is_none());
        SoundSettings { enabled: false, volume: 0.35 }.save_to(&p).unwrap();
        assert_eq!(SoundSettings::load_from(&p), Some(SoundSettings { enabled: false, volume: 0.35 }));
        std::fs::write(&p, r#"{"volume": 7.5}"#).unwrap();
        assert_eq!(SoundSettings::load_from(&p), Some(SoundSettings { enabled: true, volume: 1.0 }));
        std::fs::write(&p, "not json").unwrap();
        assert!(SoundSettings::load_from(&p).is_none());
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(SoundSettings::default(), SoundSettings { enabled: true, volume: 0.7 });
    }

    #[test]
    #[serial_test::serial]
    fn muted_or_silent_settings_play_nothing() {
        let have = |_: &str| true;
        let on = SoundSettings { enabled: true, volume: 0.5 };
        assert!(plan_event("dialog-error", &on, &[root()], &have).is_some());
        assert!(plan_event("dialog-error", &SoundSettings { enabled: false, volume: 0.5 }, &[root()], &have).is_none());
        assert!(plan_event("dialog-error", &SoundSettings { enabled: true, volume: 0.0 }, &[root()], &have).is_none());
        assert!(plan_event("no-such-event", &on, &[root()], &have).is_none());
        assert!(plan_event("../index", &on, &[root()], &have).is_none());
    }

    #[test]
    #[serial_test::serial]
    fn the_volume_reaches_the_player() {
        let f = Path::new("/x/a.wav");
        let pw = player_command(f, 0.5, &|p| p == "pw-play").unwrap();
        assert_eq!(pw, ["pw-play", "--volume=0.50", "/x/a.wav"]);
        let pa = player_command(f, 0.5, &|p| p == "paplay").unwrap();
        assert_eq!(pa, ["paplay", "--volume=32768", "/x/a.wav"]);
        // aplay cannot change the volume: refused below full volume instead of playing too loud
        assert!(player_command(f, 0.5, &|p| p == "aplay").is_none());
        assert_eq!(player_command(f, 1.0, &|p| p == "aplay").unwrap()[0], "aplay");
        assert!(player_command(f, 1.0, &|_| false).is_none());
        // pw-play is preferred when several exist
        assert_eq!(player_command(f, 0.5, &|_| true).unwrap()[0], "pw-play");
    }

    #[test]
    #[serial_test::serial]
    fn play_event_runs_the_player_with_the_volume_and_honours_mute() {
        let fp = testing::FakePlayer::install();
        fp.set(SoundSettings { enabled: true, volume: 0.5 });
        assert!(play_event_min_gap("dialog-error", Duration::ZERO));
        let p = fp.played_n(1, Duration::from_secs(3));
        assert_eq!(p, ["0.50 dialog-error.wav"]);
        fp.set(SoundSettings { enabled: false, volume: 0.5 });
        assert!(!play_event_min_gap("dialog-error", Duration::ZERO));
        fp.set(SoundSettings { enabled: true, volume: 0.5 });
        std::env::set_var("SANKASI_SOUND_EVENTS", "off");
        assert!(!play_event_min_gap("dialog-error", Duration::ZERO));
        std::env::remove_var("SANKASI_SOUND_EVENTS");
        assert!(!play_event_min_gap("no-such-event", Duration::ZERO));
        assert_eq!(fp.played().len(), 1, "muted and unknown events started nothing");
    }

    #[test]
    #[serial_test::serial]
    fn a_held_key_is_rate_limited() {
        let fp = testing::FakePlayer::install();
        let n = "audio-volume-change";
        assert!(play_event_min_gap(n, Duration::from_millis(250)));
        assert!(!play_event_min_gap(n, Duration::from_millis(250)));
        std::thread::sleep(Duration::from_millis(280));
        assert!(play_event_min_gap(n, Duration::from_millis(250)));
        assert_eq!(fp.played_n(2, Duration::from_secs(3)).len(), 2);
    }

    #[test]
    fn repeats_within_the_gap_are_dropped() {
        let n = format!("t-{}", std::process::id());
        assert!(!throttled(&n, Duration::from_millis(500)));
        assert!(throttled(&n, Duration::from_millis(500)));
        assert!(!throttled(&format!("{n}-other"), Duration::from_millis(500)));
    }
}
