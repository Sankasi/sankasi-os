//! BL2623 BL2624: what the lock screen reads from outside while it is up: the current MPRIS player and the battery, polled every two
//! seconds on a thread of their own (a D-Bus call or a sysfs read never waits on the frame), and the media button a person pressed, sent to
//! the player on another. [`apply`] puts a reading into the state; the rest is the thread plumbing.

use super::battery_notify::{BatteryBackend, BatteryInfo, SysfsBattery};
use super::mpris::{self, Command, PlayerInfo, Status};
use crate::state::CompositorState;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// BL3455: the card follows the player within 500 ms (a skipped track, the bar's position).
pub const POLL_EVERY: Duration = Duration::from_millis(500);

/// BL3455: the cover is 128 x 128 on the card.
pub const COVER_SIDE: u32 = 128;

#[derive(Debug, Clone, Default)]
pub struct Reading {
    pub player: Option<PlayerInfo>,
    pub battery: Option<BatteryInfo>,
    /// BL3139: 48×48 cover art pixels for the lock-screen media card.
    pub cover: Option<std::sync::Arc<crate::state::CoverPixels>>,
    /// BL3455: the track's position and length in microseconds.
    pub position_us: i64,
    pub length_us: i64,
}

/// Put a reading into the state the lock frame draws from. Returns whether anything changed.
pub fn apply(state: &mut CompositorState, r: &Reading) -> bool {
    apply_at(state, r, crate::session::lock_extras::now())
}

/// [`apply`] at the time `now`: a player that starts begins the card's 360 ms entrance, one that stops leaves its card for the 140 ms exit.
pub fn apply_at(state: &mut CompositorState, r: &Reading, now: Instant) -> bool {
    let was_on = !state.mpris_title.is_empty() && matches!(state.mpris_playback_status.as_str(), "Playing" | "Paused");
    let on = r.player.as_ref().is_some_and(|p| !p.title.is_empty() && p.status != Status::Stopped);
    if was_on && !on {
        state.mpris_ghost = Some(crate::state::MediaGhost {
            title: state.mpris_title.clone(),
            artist: state.mpris_artist.clone(),
            playing: state.mpris_playback_status == "Playing",
            cover: state.mpris_cover.clone(),
            position_us: state.mpris_position_us,
            length_us: state.mpris_length_us,
            since: now,
        });
        state.mpris_card_since = None;
    } else if !was_on && on {
        state.mpris_card_since = Some(now);
        state.mpris_ghost = None;
    }
    if state.mpris_ghost.as_ref().is_some_and(|g| now.saturating_duration_since(g.since).as_millis() as u64 >= crate::session::mpris::LOCK_MEDIA_HIDE_MS) {
        state.mpris_ghost = None;
    }
    let moved = on && (state.mpris_position_us != r.position_us || state.mpris_length_us != r.length_us);
    state.mpris_position_us = r.position_us;
    state.mpris_length_us = r.length_us;
    state.mpris_read_at = Some(now);
    let entering = was_on != on;
    let (title, artist, status, bus) = match &r.player {
        Some(p) => (
            p.title.clone(),
            p.artist.clone(),
            match p.status {
                Status::Playing => "Playing",
                Status::Paused => "Paused",
                Status::Stopped => "",
            }
            .to_string(),
            p.bus_name.clone(),
        ),
        None => (String::new(), String::new(), String::new(), String::new()),
    };
    let battery = r.battery.clone().filter(|b| b.present);
    // BL3139: cover art changes when the track changes (title differs) or the player goes away.
    let cover_changed = r.cover.is_some() != state.mpris_cover.is_some()
        || (r.cover.is_some() && state.mpris_cover.is_some()
            && !std::ptr::eq(r.cover.as_ref().unwrap().as_ref(), state.mpris_cover.as_ref().unwrap().as_ref()));
    let changed = entering || moved || state.mpris_title != title || state.mpris_artist != artist || state.mpris_playback_status != status || state.mpris_bus != bus || state.lock_battery != battery || cover_changed;
    state.mpris_title = title;
    state.mpris_artist = artist;
    state.mpris_playback_status = status;
    state.mpris_bus = bus;
    state.mpris_cover = r.cover.clone();
    state.lock_battery = battery;
    changed
}

#[derive(Default)]
pub struct LockPoller {
    last: Option<Instant>,
    shared: Arc<Mutex<Option<Reading>>>,
    busy: Arc<std::sync::atomic::AtomicBool>,
}

/// The decoded cover of the last address seen: the same track's cover is read from the disk once, not every 500 ms.
static COVER_CACHE: std::sync::Mutex<Option<(String, Option<Arc<crate::state::CoverPixels>>)>> = std::sync::Mutex::new(None);

fn cover_for(url: Option<&str>) -> Option<Arc<crate::state::CoverPixels>> {
    let url = url?;
    if let Ok(g) = COVER_CACHE.lock() {
        if let Some((u, c)) = g.as_ref() {
            if u == url {
                return c.clone();
            }
        }
    }
    let c = mpris::art_path(url)
        .and_then(|p| crate::decode::wallpaper(&p, COVER_SIDE, COVER_SIDE))
        .map(|rgba| Arc::new(crate::state::CoverPixels { side: COVER_SIDE, rgba }));
    if let Ok(mut g) = COVER_CACHE.lock() {
        *g = Some((url.to_string(), c.clone()));
    }
    c
}

fn read_now() -> Reading {
    let battery = Some(SysfsBattery.read_battery());
    // one thread, one connection: the player, the track's position and length and the cover's address come from one read
    let playback = std::thread::Builder::new()
        .name("lock-mpris".into())
        .spawn(|| {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
            rt.block_on(async {
                let conn = zbus::Connection::session().await.ok()?;
                mpris::current_playback(&conn).await
            })
        })
        .ok()
        .and_then(|h| h.join().ok())
        .flatten();
    let cover = playback.as_ref().and_then(|p| cover_for(p.art_url.as_deref()));
    let (position_us, length_us) = playback.as_ref().map_or((0, 0), |p| (p.position_us, p.length_us));
    Reading { player: playback.map(|p| p.info), battery, cover, position_us, length_us }
}

impl LockPoller {
    /// While locked: start a reading when the last is two seconds old, and take a finished one into `state`. Returns whether the frame changed.
    pub fn tick(&mut self, state: &mut CompositorState, locked: bool, now: Instant) -> bool {
        use std::sync::atomic::Ordering;
        if !locked {
            self.last = None;
            // BL3455: the next lock starts from what the player says then, not from the last lock's card (or a reading still in flight)
            if let Ok(mut g) = self.shared.lock() {
                g.take();
            }
            if !state.mpris_title.is_empty() || !state.mpris_playback_status.is_empty() || state.mpris_ghost.is_some() {
                apply_at(state, &Reading::default(), now);
                state.mpris_ghost = None;
                state.mpris_card_since = None;
            }
            return false;
        }
        let mut changed = false;
        if let Some(r) = self.shared.lock().ok().and_then(|mut g| g.take()) {
            changed = apply(state, &r);
        }
        if self.last.is_none_or(|t| now.duration_since(t) >= POLL_EVERY) && !self.busy.swap(true, Ordering::SeqCst) {
            self.last = Some(now);
            let (shared, busy) = (self.shared.clone(), self.busy.clone());
            let spawned = std::thread::Builder::new().name("lock-poll".into()).spawn(move || {
                let r = read_now();
                if let Ok(mut g) = shared.lock() {
                    *g = Some(r);
                }
                busy.store(false, Ordering::SeqCst);
            });
            if spawned.is_err() {
                self.busy.store(false, Ordering::SeqCst);
            }
        }
        changed
    }
}

/// Send a pressed media button to `bus_name`'s player, on a thread (nothing waits for the answer).
pub fn send(bus_name: String, cmd: Command) {
    let _ = std::thread::Builder::new().name("lock-mpris-cmd".into()).spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
        rt.block_on(async {
            if let Ok(conn) = zbus::Connection::session().await {
                let _ = mpris::command(&conn, &bus_name, cmd).await;
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> CompositorState {
        CompositorState::new(crate::state::OutputConfig { name: "T".into(), physical_size: (800, 600), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() })
    }

    #[test]
    fn bl2623_a_reading_fills_the_media_and_battery_state_and_clears_them_when_the_player_goes() {
        let mut s = state();
        let r = Reading {
            player: Some(PlayerInfo { bus_name: "org.mpris.MediaPlayer2.x".into(), title: "T".into(), artist: "A".into(), status: Status::Paused }),
            battery: Some(BatteryInfo { present: true, percent: 25, charging: false, on_ac: false }),
            cover: None,
            ..Default::default()
        };
        assert!(apply(&mut s, &r));
        assert_eq!((s.mpris_title.as_str(), s.mpris_artist.as_str(), s.mpris_playback_status.as_str(), s.mpris_bus.as_str()), ("T", "A", "Paused", "org.mpris.MediaPlayer2.x"));
        assert_eq!(s.lock_battery.as_ref().map(|b| b.percent), Some(25));
        assert!(!apply(&mut s, &r), "the same reading changes nothing");
        assert!(apply(&mut s, &Reading::default()));
        assert!(s.mpris_title.is_empty() && s.mpris_playback_status.is_empty() && s.lock_battery.is_none(), "no player, no battery: nothing");
    }

    #[test]
    fn bl3455_unlocking_clears_the_card_so_the_next_lock_starts_from_the_player_then() {
        let mut s = state();
        let r = Reading { player: Some(PlayerInfo { bus_name: "org.mpris.MediaPlayer2.x".into(), title: "T".into(), artist: "A".into(), status: Status::Playing }), position_us: 5_000_000, length_us: 60_000_000, ..Default::default() };
        let now = Instant::now();
        apply_at(&mut s, &r, now);
        assert!(s.mpris_card_since.is_some() && s.mpris_position_us == 5_000_000 && s.mpris_length_us == 60_000_000);
        let mut poller = LockPoller::default();
        poller.tick(&mut s, false, now);
        assert!(s.mpris_title.is_empty() && s.mpris_playback_status.is_empty() && s.mpris_ghost.is_none() && s.mpris_card_since.is_none());
    }
}
