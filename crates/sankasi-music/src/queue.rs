//! The playback queue (BL2875): upcoming tracks with a 48 x 48 cover, title, artist and duration; drag reorder; swipe right removes; "Add
//! to Queue" on any track; shuffle and repeat; kept across restarts. The panel slides up from the bottom in 300 ms on the standard
//! curve (the design tokens' `standard`, cubic-bezier(0.2, 0.8, 0.2, 1)); Reduce motion shows it at once.
use crate::Track;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const PANEL_SLIDE_MS: u32 = 300;
pub const STANDARD_CURVE: (f32, f32, f32, f32) = (0.2, 0.8, 0.2, 1.0);
pub const COVER: f32 = 48.0;

/// The panel slide: its duration, 0 under Reduce motion.
pub fn panel_slide_ms(reduce_motion: bool) -> u32 {
    if reduce_motion { 0 } else { PANEL_SLIDE_MS }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Queue {
    pub items: Vec<Track>,
    /// the index of the track playing
    pub current: Option<usize>,
    pub shuffle: bool,
    pub repeat: Repeat,
    seed: u64,
    /// indices already played in this shuffle round
    played: Vec<usize>,
}

/// What the context menu's "Add to Queue" does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Add {
    /// at the end
    Last,
    /// right after the track playing
    Next,
}

impl Queue {
    pub fn new(seed: u64) -> Queue {
        Queue { seed: seed | 1, ..Default::default() }
    }

    pub fn add(&mut self, t: Track, how: Add) {
        match (how, self.current) {
            (Add::Next, Some(c)) => self.items.insert(c + 1, t),
            _ => self.items.push(t),
        }
    }

    pub fn add_all(&mut self, ts: impl IntoIterator<Item = Track>) {
        for t in ts {
            self.add(t, Add::Last);
        }
    }

    /// The upcoming tracks: what the panel lists.
    pub fn upcoming(&self) -> &[Track] {
        match self.current {
            Some(c) if c + 1 <= self.items.len() => &self.items[c + 1..],
            _ => &self.items[..],
        }
    }

    pub fn current_track(&self) -> Option<&Track> {
        self.current.and_then(|c| self.items.get(c))
    }

    /// Drag reorder: the item at `from` goes to `to`; the playing track stays the same track.
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        if from >= self.items.len() || to >= self.items.len() {
            return false;
        }
        let playing = self.current;
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.current = playing.map(|c| {
            if c == from {
                to
            } else if from < c && to >= c {
                c - 1
            } else if from > c && to <= c {
                c + 1
            } else {
                c
            }
        });
        self.played.clear();
        true
    }

    /// Swipe right (or the remove control) on item `index`.
    pub fn remove(&mut self, index: usize) -> Option<Track> {
        if index >= self.items.len() {
            return None;
        }
        let t = self.items.remove(index);
        self.current = match self.current {
            Some(c) if c == index => (index < self.items.len()).then_some(index),
            Some(c) if c > index => Some(c - 1),
            c => c,
        };
        self.played.clear();
        Some(t)
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.current = None;
        self.played.clear();
    }

    fn rand(&mut self, n: usize) -> usize {
        // xorshift64*: a fixed seed repeats, which a test needs; the app seeds from the clock
        self.seed ^= self.seed >> 12;
        self.seed ^= self.seed << 25;
        self.seed ^= self.seed >> 27;
        ((self.seed.wrapping_mul(0x2545F4914F6CDD1D) >> 33) as usize) % n.max(1)
    }

    /// The track after the one playing; None at the end with Repeat off. Repeat one plays the same again.
    pub fn next(&mut self) -> Option<&Track> {
        let n = self.items.len();
        if n == 0 {
            return None;
        }
        let Some(cur) = self.current else {
            self.current = Some(0);
            self.played = vec![0];
            return self.items.first();
        };
        if self.repeat == Repeat::One {
            return self.items.get(cur);
        }
        let next = if self.shuffle {
            if !self.played.contains(&cur) {
                self.played.push(cur);
            }
            let left: Vec<usize> = (0..n).filter(|i| !self.played.contains(i)).collect();
            if left.is_empty() {
                if self.repeat == Repeat::All {
                    self.played = vec![cur];
                    let pool: Vec<usize> = (0..n).filter(|i| *i != cur || n == 1).collect();
                    let k = self.rand(pool.len());
                    Some(pool[k])
                } else {
                    None
                }
            } else {
                let k = self.rand(left.len());
                Some(left[k])
            }
        } else if cur + 1 < n {
            Some(cur + 1)
        } else if self.repeat == Repeat::All {
            Some(0)
        } else {
            None
        };
        if let Some(i) = next {
            self.current = Some(i);
            if self.shuffle && !self.played.contains(&i) {
                self.played.push(i);
            }
        }
        next.and_then(|i| self.items.get(i))
    }

    pub fn previous(&mut self) -> Option<&Track> {
        let cur = self.current?;
        let prev = if cur > 0 { Some(cur - 1) } else if self.repeat == Repeat::All { self.items.len().checked_sub(1) } else { None };
        if let Some(i) = prev {
            self.current = Some(i);
        }
        prev.and_then(|i| self.items.get(i))
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec(self).map_err(std::io::Error::other)?)?;
        std::fs::rename(tmp, path)
    }

    /// The queue as the last run left it; an empty one when the file is missing or damaged.
    pub fn load(path: &Path) -> Queue {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| Queue::new(0x9E37_79B9))
    }
}

/// Where the queue is kept: `$XDG_STATE_HOME/sankasi-music/queue.json`.
pub fn queue_path(state_home: &Path) -> PathBuf {
    state_home.join("sankasi-music").join("queue.json")
}

/// One row of the panel: cover 48 x 48, title, artist, duration as m:ss.
pub fn row_text(t: &Track) -> (String, String, String) {
    let s = t.duration_ms / 1000;
    (t.title.clone(), t.artist.clone(), format!("{}:{:02}", s / 60, s % 60))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(i: usize) -> Track {
        Track { path: PathBuf::from(format!("/m/{i}.mp3")), title: format!("Song {i}"), artist: "A".into(), album: "B".into(), album_artist: "A".into(), year: 2000, track_no: i as u32, disc_no: 1, duration_ms: 185_000, disc_id: None, modified: 0, size: 0, added: 0, cover: None }
    }

    fn titles(q: &Queue) -> Vec<String> {
        q.items.iter().map(|t| t.title.clone()).collect()
    }

    #[test]
    fn ten_tracks_added_then_the_eighth_dragged_to_the_second() {
        let mut q = Queue::new(1);
        q.add_all((1..=10).map(t));
        assert!(q.move_item(7, 1));
        assert_eq!(titles(&q)[..4], ["Song 1", "Song 8", "Song 2", "Song 3"]);
        assert_eq!(q.items.len(), 10);
        assert!(!q.move_item(0, 10));
    }

    #[test]
    fn dragging_does_not_change_which_track_is_playing() {
        let mut q = Queue::new(1);
        q.add_all((1..=6).map(t));
        q.current = Some(2);
        q.move_item(5, 0);
        assert_eq!(q.current_track().unwrap().title, "Song 3");
        q.move_item(0, 5);
        assert_eq!(q.current_track().unwrap().title, "Song 3");
        q.move_item(2, 4);
        assert_eq!(q.current_track().unwrap().title, "Song 3");
    }

    #[test]
    fn swipe_right_removes_a_track_and_the_playing_one_follows() {
        let mut q = Queue::new(1);
        q.add_all((1..=5).map(t));
        q.current = Some(3);
        assert_eq!(q.remove(0).unwrap().title, "Song 1");
        assert_eq!(q.current_track().unwrap().title, "Song 4");
        assert_eq!(q.remove(9), None);
        q.remove(2);
        assert_eq!(q.current_track().unwrap().title, "Song 5", "the playing one was removed: the next takes its place");
    }

    #[test]
    fn add_to_queue_puts_a_track_last_or_next() {
        let mut q = Queue::new(1);
        q.add_all((1..=3).map(t));
        q.current = Some(0);
        q.add(t(9), Add::Next);
        q.add(t(10), Add::Last);
        assert_eq!(titles(&q), ["Song 1", "Song 9", "Song 2", "Song 3", "Song 10"]);
        assert_eq!(q.upcoming().len(), 4);
    }

    #[test]
    fn the_queue_comes_back_after_a_restart() {
        let d = tempfile::tempdir().unwrap();
        let path = queue_path(d.path());
        let mut q = Queue::new(7);
        q.add_all((1..=4).map(t));
        q.current = Some(2);
        q.shuffle = true;
        q.repeat = Repeat::All;
        q.save(&path).unwrap();
        let back = Queue::load(&path);
        assert_eq!(back, q);
        std::fs::write(&path, b"{ not json").unwrap();
        assert!(Queue::load(&path).items.is_empty(), "a damaged file is an empty queue, not a crash");
    }

    #[test]
    fn shuffle_picks_the_next_track_out_of_order_and_plays_each_once_per_round() {
        let mut q = Queue::new(0xC0FFEE);
        q.add_all((1..=20).map(t));
        q.shuffle = true;
        q.current = Some(0);
        let mut order = vec![0usize];
        while let Some(tr) = q.next().map(|x| x.track_no as usize - 1) {
            order.push(tr);
        }
        assert_eq!(order.len(), 20, "every track once");
        let mut sorted = order.clone();
        sorted.sort();
        assert_eq!(sorted, (0..20).collect::<Vec<_>>());
        assert_ne!(order, (0..20).collect::<Vec<_>>(), "not sequential");
        assert!(order.windows(2).any(|w| w[1] != w[0] + 1));
    }

    #[test]
    fn repeat_modes() {
        let mut q = Queue::new(1);
        q.add_all((1..=3).map(t));
        q.current = Some(2);
        assert!(q.next().is_none(), "off: the end");
        q.repeat = Repeat::All;
        assert_eq!(q.next().unwrap().title, "Song 1");
        q.repeat = Repeat::One;
        assert_eq!(q.next().unwrap().title, "Song 1");
        assert_eq!(q.next().unwrap().title, "Song 1");
        q.repeat = Repeat::Off;
        q.current = Some(0);
        assert!(q.previous().is_none());
        q.repeat = Repeat::All;
        assert_eq!(q.previous().unwrap().title, "Song 3");
    }

    #[test]
    fn the_panel_slides_in_300_ms_and_at_once_under_reduce_motion() {
        assert_eq!(panel_slide_ms(false), 300);
        assert_eq!(panel_slide_ms(true), 0);
        assert_eq!(STANDARD_CURVE, (0.2, 0.8, 0.2, 1.0));
        assert_eq!(COVER, 48.0);
    }

    #[test]
    fn a_row_shows_title_artist_and_the_duration() {
        assert_eq!(row_text(&t(1)), ("Song 1".into(), "A".into(), "3:05".into()));
    }
}
