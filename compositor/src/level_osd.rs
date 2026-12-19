//! BL9946: the volume and brightness display, whoever changes the level.
//!
//! The keys show it themselves (`input::handle_volume_key`, `handle_brightness_key`). A change made anywhere else (a Control
//! Centre slider, Settings, `brightnessctl`, `wpctl`) comes in through [`tell`]: the backlight from [`watch_backlight`], which
//! sleeps until the kernel reports a change, and the volume from the top bar, which already follows PipeWire and sends
//! `level volume PERCENT on|muted` on the launch socket. The main loop applies it with [`apply`].
use crate::state::{BrightnessOsd, CompositorState, HudKind, VolumeOsd, OSD_FADE_MS};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Volume { percent: u8, muted: bool },
    Brightness { percent: u8 },
    KeyboardLight { percent: u8 },
}

/// A key's own change comes back from the kernel and from PipeWire a moment later, and while the key is held an echo can be
/// older than what is shown: reports this soon after a key are not shown.
const ECHO: Duration = Duration::from_millis(500);

/// PipeWire and the backlight get their saved levels back at login: changes this soon after the compositor started are not shown.
const LOGIN: Duration = Duration::from_secs(10);

/// A change from a slider of the bar (the Sound menu's or Control Centre's): it updates the level without
/// the bottom HUD (BL10032). A change from anywhere else raises the HUD as before.
static PENDING: Mutex<Vec<(Level, bool /* from a bar slider */)>> = Mutex::new(Vec::new());

/// A level changed outside the keys (any thread); the main loop shows it.
pub fn tell(level: Level) {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).push((level, false));
    crate::wake::poke();
}

/// BL10032: a level the bar's own slider changed; the main loop notes it without the HUD.
pub fn tell_menu(level: Level) {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).push((level, true));
    crate::wake::poke();
}

/// Show what [`tell`] was given since the last pass.
pub fn apply(state: &mut CompositorState) {
    let told = std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()));
    for (level, from_menu) in told {
        if from_menu {
            state.show_level_from_menu(level);
        } else {
            state.show_level_change(level);
        }
    }
}

/// The launch socket's `level volume PERCENT on|muted`.
pub fn parse(line: &str) -> Option<Level> {
    let (level, from_menu) = parse_source(line)?;
    (!from_menu).then_some(level)
}

/// BL10032: the launch socket's `level volume PERCENT on|muted`, with the bar's slider sources tagged: a
/// trailing `menu` marks a change the bar's own Sound menu or Control Centre slider made (no HUD); without
/// it the change came from anywhere else (a key's echo through PipeWire, `wpctl`, the Settings app) and the
/// HUD shows it. The pair is (the level, whether it came from a bar slider).
pub fn parse_source(line: &str) -> Option<(Level, bool)> {
    let mut words = line.trim().strip_prefix("level volume ")?.split(' ');
    let percent = words.next()?.parse::<u8>().ok().filter(|p| *p <= 100)?;
    let muted = match words.next()? {
        "on" => false,
        "muted" => true,
        _ => return None,
    };
    let level = Level::Volume { percent, muted };
    match words.next() {
        None => Some((level, false)),
        Some("menu") if words.next().is_none() => Some((level, true)),
        _ => None,
    }
}

impl CompositorState {
    /// Show the level display for a key press. A press while it is up keeps it up instead of fading it in again.
    pub fn show_level_for_key(&mut self, level: Level) {
        self.level_key_at = Some(Instant::now());
        self.level_is_new(level);
        self.show_level(level);
    }

    /// BL10032: menu and Control Centre sliders update the control only;
    /// unlike hardware keys they must not raise the bottom HUD. The level is
    /// noted, so the bar's watcher echo of the same change (untagged, a moment
    /// later, through PipeWire) is not a new level and raises no HUD either.
    pub fn show_level_from_menu(&mut self, level: Level) {
        if matches!(level, Level::Volume { .. }) {
            self.level_is_new(level);
            self.volume_osd = None;
        }
    }

    /// Show the level display for a change made elsewhere: only a level other than the last one known (a key's own change comes back
    /// through the kernel and PipeWire, sometimes late), not the echo of a key and not what login restores.
    pub fn show_level_change(&mut self, level: Level) {
        if self.level_key_at.is_some_and(|t| t.elapsed() < ECHO) {
            return;
        }
        if self.level_is_new(level) && self.level_started.elapsed() >= LOGIN {
            self.show_level(level);
        }
    }

    /// Note `level` as the one its source has now; whether it differs from the last one noted.
    fn level_is_new(&mut self, level: Level) -> bool {
        let of = |l: &Level| std::mem::discriminant(l) == std::mem::discriminant(&level);
        match self.levels_known.iter_mut().find(|l| of(l)) {
            Some(known) => std::mem::replace(known, level) != level,
            None => {
                self.levels_known.push(level);
                true
            }
        }
    }

    /// How opaque the level display is now (0: not on the screen).
    pub fn level_opacity(&self) -> f32 {
        crate::shell::osd::level_look(self).map_or(0.0, |l| l.2)
    }

    fn show_level(&mut self, level: Level) {
        let now = Instant::now();
        // it goes on from the opacity the pill in its place has: one fade in, no dip when a change comes while it is up or fading out
        let reduced = crate::windows::motion::reduced(self);
        let hud = self.hud_osd.as_ref().filter(|h| !matches!(h.kind, HudKind::Track(_))).and_then(|h| h.look(reduced)).map_or(0.0, |l| l.0);
        let up = self.level_opacity().max(hud);
        let at = now.checked_sub(Duration::from_millis((up * OSD_FADE_MS as f32).ceil() as u64)).unwrap_or(now);
        // one display at a time: they share the place
        self.volume_osd = None;
        self.brightness_osd = None;
        if !matches!(self.hud_osd.as_ref().map(|h| &h.kind), Some(HudKind::Track(_))) {
            self.hud_osd = None;
        }
        let (said, ms) = match level {
            Level::Volume { percent, muted } => {
                self.volume_osd = Some(VolumeOsd { at, volume: percent, muted, drawn: false });
                (if muted { "Muted".to_string() } else { format!("Volume {percent}%") }, VolumeOsd::SHOWN_MS)
            }
            Level::Brightness { percent } => {
                self.brightness_osd = Some(BrightnessOsd { at, brightness: percent, keyboard: false, drawn: false });
                (format!("Brightness {percent}%"), BrightnessOsd::SHOWN_MS)
            }
            Level::KeyboardLight { percent } => {
                self.brightness_osd = Some(BrightnessOsd { at, brightness: percent, keyboard: true, drawn: false });
                (format!("Keyboard backlight {percent}%"), BrightnessOsd::SHOWN_MS)
            }
        };
        // BL2986: the display is a live region for a screen reader
        crate::live_regions::announce(&said, ms as u64);
        self.wayland_dirty = true;
    }

    /// Whether the volume or brightness display is on the screen now.
    pub fn level_osd_shown(&self) -> bool {
        self.volume_osd.as_ref().is_some_and(|o| o.text().is_some()) || self.brightness_osd.as_ref().is_some_and(|o| o.text().is_some())
    }

    /// Whether a frame is due because the display came, changed or went. Asking marks it as asked for.
    pub fn level_osd_frame_due(&mut self) -> bool {
        let shown = self.level_osd_shown();
        let mut due = std::mem::replace(&mut self.level_osd_up, shown) != shown;
        for drawn in [self.volume_osd.as_mut().map(|o| &mut o.drawn), self.brightness_osd.as_mut().map(|o| &mut o.drawn)].into_iter().flatten() {
            due |= !std::mem::replace(drawn, true);
        }
        due
    }

    /// How long an idle loop may sleep before the display starts to fade, or must go. None while none is up.
    pub fn level_osd_wake_in(&self) -> Option<u64> {
        let left = [self.volume_osd.as_ref().map(|o| o.remaining_ms()), self.brightness_osd.as_ref().map(|o| o.remaining_ms())].into_iter().flatten().max()?;
        let fade = OSD_FADE_MS as u64;
        (left > 0).then(|| if left > fade { left - fade } else { left })
    }
}

/// The backlight's level in percent, from its sysfs directory.
fn read_percent(dir: &Path) -> Option<u8> {
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).ok()?.trim().parse::<u64>().ok();
    let max = read("max_brightness").filter(|m| *m > 0)?;
    Some((read("brightness")? as f64 / max as f64 * 100.0).round().min(100.0) as u8)
}

/// Follow a level: `wait` returns after something happened (false: stop), `read` reads it, `tell` hears each new value. The
/// level it starts at is not a change.
fn follow(mut read: impl FnMut() -> Option<u8>, mut wait: impl FnMut() -> bool, mut tell: impl FnMut(u8)) {
    let mut last = read();
    while wait() {
        let now = read();
        if let (Some(_), Some(now)) = (last, now.filter(|_| now != last)) {
            tell(now);
        }
        last = now.or(last);
    }
}

/// Tell the main loop of every change of the first backlight under `root`, on a thread that sleeps in `poll`: the kernel
/// signals `actual_brightness` for each write to the backlight, from a key or a program.
pub fn watch_backlight(root: PathBuf) {
    let spawned = std::thread::Builder::new().name("backlight-watch".into()).spawn(move || {
        use std::io::{Read, Seek};
        use std::os::fd::AsRawFd;
        let Some(dir) = std::fs::read_dir(&root).ok().and_then(|d| d.flatten().map(|e| e.path()).find(|p| p.join("brightness").exists())) else {
            return;
        };
        let Ok(mut signal) = std::fs::File::open(dir.join("actual_brightness")) else { return };
        // a sysfs file must be read before poll reports its next change
        let mut arm = move || {
            let mut s = String::new();
            signal.rewind().and_then(|_| signal.read_to_string(&mut s)).map(|_| signal.as_raw_fd())
        };
        let Ok(mut fd) = arm() else { return };
        tracing::info!(device = %dir.display(), "BL9946: following the backlight");
        follow(
            || read_percent(&dir),
            || loop {
                let mut p = libc::pollfd { fd, events: libc::POLLPRI | libc::POLLERR, revents: 0 };
                // SAFETY: one valid pollfd for the length of the call; `arm` owns the open file
                let n = unsafe { libc::poll(&mut p, 1, -1) };
                if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                let Ok(again) = arm() else { return false };
                fd = again;
                return n > 0 && p.revents & libc::POLLNVAL == 0;
            },
            |percent| tell(Level::Brightness { percent }),
        );
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "BL9946: no backlight watch");
    }
}

#[cfg(test)]
#[path = "bl9946_tests.rs"]
mod bl9946_tests;

#[cfg(test)]
#[path = "bl10032_tests.rs"]
mod bl10032_tests;
