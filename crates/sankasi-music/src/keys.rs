//! Media keys (BL2876): Play/Pause, Next and Previous control playback wherever the focus is; the response is under 50 ms; a skip shows an
//! OSD toast with the track (cover 64 x 64, title, artist) for 2 s; the lock screen's media controls call the same functions.
use crate::queue::Queue;
use crate::Track;
use std::time::{Duration, Instant};

pub const TOAST_COVER: f32 = 64.0;
pub const TOAST_MS: u32 = 2000;
pub const RESPONSE_BUDGET: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKey {
    PlayPause,
    Next,
    Previous,
}

/// The XF86 keysyms the compositor binds globally.
pub fn key_of_keysym(keysym: u32) -> Option<MediaKey> {
    match keysym {
        0x1008_ff14 => Some(MediaKey::PlayPause), // XF86AudioPlay
        0x1008_ff31 => Some(MediaKey::PlayPause), // XF86AudioPause
        0x1008_ff17 => Some(MediaKey::Next),      // XF86AudioNext
        0x1008_ff16 => Some(MediaKey::Previous),  // XF86AudioPrev
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Stopped,
    Playing,
    Paused,
}

/// The OSD toast of a skip.
#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub cover_px: f32,
    pub cover: Option<std::path::PathBuf>,
    pub title: String,
    pub artist: String,
    pub duration_ms: u32,
}

impl Toast {
    pub fn of(t: &Track) -> Toast {
        Toast { cover_px: TOAST_COVER, cover: t.cover.clone(), title: t.title.clone(), artist: t.artist.clone(), duration_ms: TOAST_MS }
    }
}

/// The player the keys drive: the queue and the playback state.
#[derive(Debug, Default)]
pub struct Player {
    pub queue: Queue,
    pub status: Status,
    /// position in the current track, in microseconds
    pub position_us: i64,
    /// toasts shown, newest last (the shell takes them)
    pub toasts: Vec<Toast>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Handled {
    pub status: Status,
    pub toast: Option<Toast>,
    pub took: Duration,
}

impl Player {
    pub fn new(queue: Queue) -> Player {
        Player { queue, ..Default::default() }
    }

    pub fn play_pause(&mut self) {
        self.status = match self.status {
            Status::Playing => Status::Paused,
            _ => {
                if self.queue.current.is_none() {
                    self.queue.next();
                }
                if self.queue.current_track().is_some() { Status::Playing } else { Status::Stopped }
            }
        };
    }

    pub fn pause(&mut self) {
        if self.status == Status::Playing {
            self.status = Status::Paused;
        }
    }

    pub fn play(&mut self) {
        if self.status != Status::Playing {
            self.play_pause();
        }
    }

    pub fn stop(&mut self) {
        self.status = Status::Stopped;
        self.position_us = 0;
    }

    pub fn next(&mut self) -> Option<Toast> {
        let t = self.queue.next().cloned();
        self.position_us = 0;
        match t {
            Some(t) => {
                self.status = Status::Playing;
                let toast = Toast::of(&t);
                self.toasts.push(toast.clone());
                Some(toast)
            }
            None => {
                self.status = Status::Stopped;
                None
            }
        }
    }

    pub fn previous(&mut self) -> Option<Toast> {
        let t = self.queue.previous().cloned();
        self.position_us = 0;
        let t = t?;
        self.status = Status::Playing;
        let toast = Toast::of(&t);
        self.toasts.push(toast.clone());
        Some(toast)
    }
}

/// The one place a media key, a lock screen button or an MPRIS call arrives: all three go through [`Router::handle`].
pub struct Router;

impl Router {
    pub fn handle(player: &mut Player, key: MediaKey) -> Handled {
        let t0 = Instant::now();
        let toast = match key {
            MediaKey::PlayPause => {
                player.play_pause();
                None
            }
            MediaKey::Next => player.next(),
            MediaKey::Previous => player.previous(),
        };
        Handled { status: player.status, toast, took: t0.elapsed() }
    }
}

/// The lock screen's media row: its three buttons are the same keys, active only while the Music app is the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockButton {
    Previous,
    PlayPause,
    Next,
}

pub fn lock_press(player: &mut Player, music_active: bool, b: LockButton) -> Option<Handled> {
    if !music_active {
        return None;
    }
    let key = match b {
        LockButton::Previous => MediaKey::Previous,
        LockButton::PlayPause => MediaKey::PlayPause,
        LockButton::Next => MediaKey::Next,
    };
    Some(Router::handle(player, key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn t(i: usize) -> Track {
        Track { path: PathBuf::from(format!("/m/{i}.mp3")), title: format!("Song {i}"), artist: "Artist".into(), album: "B".into(), album_artist: "A".into(), year: 0, track_no: i as u32, disc_no: 1, duration_ms: 1000, disc_id: None, modified: 0, size: 0, added: 0, cover: Some(PathBuf::from("/m/cover.jpg")) }
    }

    fn player() -> Player {
        let mut q = Queue::new(1);
        q.add_all((1..=3).map(t));
        let mut p = Player::new(q);
        p.queue.current = Some(0);
        p.status = Status::Playing;
        p
    }

    #[test]
    fn next_while_another_app_has_the_focus_advances_the_track_and_shows_the_toast() {
        let mut p = player();
        // the key arrives from the compositor, not from the Music window: nothing here depends on a focused window
        let h = Router::handle(&mut p, MediaKey::Next);
        assert_eq!(p.queue.current_track().unwrap().title, "Song 2");
        let toast = h.toast.expect("a skip shows the OSD");
        assert_eq!((toast.cover_px, toast.title.as_str(), toast.artist.as_str(), toast.duration_ms), (64.0, "Song 2", "Artist", 2000));
        assert_eq!(p.toasts.len(), 1);
    }

    #[test]
    fn play_pause_toggles_with_no_toast_and_previous_goes_back() {
        let mut p = player();
        assert_eq!(Router::handle(&mut p, MediaKey::PlayPause).status, Status::Paused);
        let h = Router::handle(&mut p, MediaKey::PlayPause);
        assert_eq!((h.status, h.toast), (Status::Playing, None));
        Router::handle(&mut p, MediaKey::Next);
        let h = Router::handle(&mut p, MediaKey::Previous);
        assert_eq!(p.queue.current_track().unwrap().title, "Song 1");
        assert!(h.toast.is_some());
    }

    #[test]
    fn a_key_is_handled_within_50_ms() {
        let mut p = player();
        for k in [MediaKey::Next, MediaKey::PlayPause, MediaKey::Previous] {
            let h = Router::handle(&mut p, k);
            assert!(h.took <= RESPONSE_BUDGET, "{k:?} took {:?}", h.took);
        }
    }

    #[test]
    fn the_xf86_keysyms_map_to_the_three_keys() {
        assert_eq!(key_of_keysym(0x1008_ff14), Some(MediaKey::PlayPause));
        assert_eq!(key_of_keysym(0x1008_ff17), Some(MediaKey::Next));
        assert_eq!(key_of_keysym(0x1008_ff16), Some(MediaKey::Previous));
        assert_eq!(key_of_keysym(0x61), None);
    }

    #[test]
    fn the_lock_screen_pause_button_stops_playback_like_the_keyboard_key_when_music_is_the_player() {
        let mut p = player();
        assert_eq!(lock_press(&mut p, false, LockButton::PlayPause), None, "another player: not ours");
        assert_eq!(p.status, Status::Playing);
        let h = lock_press(&mut p, true, LockButton::PlayPause).unwrap();
        assert_eq!(h.status, Status::Paused);
        let mut q = player();
        assert_eq!(Router::handle(&mut q, MediaKey::PlayPause).status, h.status);
        lock_press(&mut p, true, LockButton::Next);
        assert_eq!(p.queue.current_track().unwrap().title, "Song 2");
    }

    #[test]
    fn next_at_the_end_of_the_queue_stops_without_a_toast() {
        let mut p = player();
        p.queue.current = Some(2);
        let h = Router::handle(&mut p, MediaKey::Next);
        assert_eq!((h.status, h.toast), (Status::Stopped, None));
    }
}
