//! Timers (BL2890): several at once, each with its own countdown and ring, pause and resume, presets, and a history of the ones that
//! finished in this session. The clock is an argument (milliseconds on a monotonic clock), so the timers are the same in the window,
//! in the service and in a test.

use serde::{Deserialize, Serialize};

pub const PRESET_MINUTES: [u32; 5] = [1, 3, 5, 10, 30];

/// Milliseconds on a monotonic clock.
pub type Millis = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Running { ends_at: Millis },
    Paused { remaining: Millis },
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timer {
    pub id: u32,
    pub label: String,
    pub total: Millis,
    pub state: State,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finished {
    pub id: u32,
    pub label: String,
    pub total: Millis,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Timers {
    pub list: Vec<Timer>,
    /// finished in this session, newest first
    pub history: Vec<Finished>,
    next_id: u32,
}

/// "03:00", "00:07", "1:02:03".
pub fn format_remaining(ms: Millis) -> String {
    // a countdown shows the second still to run: 2.5 s left reads 00:03
    let s = ms.div_ceil(1000);
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) }
}

impl Timers {
    pub fn new() -> Timers {
        Timers { next_id: 1, ..Default::default() }
    }

    /// Start a timer of `minutes` (a preset, or any length).
    pub fn start(&mut self, minutes: u32, label: &str, now: Millis) -> u32 {
        self.start_ms(minutes as u64 * 60_000, label, now)
    }

    pub fn start_ms(&mut self, total: Millis, label: &str, now: Millis) -> u32 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        let label = if label.trim().is_empty() { format!("{} timer", format_remaining(total).trim_start_matches('0').trim_start_matches(':')) } else { label.to_string() };
        self.list.push(Timer { id, label, total, state: State::Running { ends_at: now + total } });
        id
    }

    /// A timer of `minutes` that waits for Play: the full countdown shows and the ring is whole (the "+" button of the Timers tab).
    pub fn start_paused(&mut self, minutes: u32, label: &str) -> u32 {
        let total = minutes as u64 * 60_000;
        let id = self.start_ms(total, label, 0);
        if let Some(t) = self.list.iter_mut().find(|t| t.id == id) {
            t.state = State::Paused { remaining: total };
        }
        id
    }

    pub fn get(&self, id: u32) -> Option<&Timer> {
        self.list.iter().find(|t| t.id == id)
    }

    pub fn remaining(&self, id: u32, now: Millis) -> Millis {
        match self.get(id).map(|t| t.state) {
            Some(State::Running { ends_at }) => ends_at.saturating_sub(now),
            Some(State::Paused { remaining }) => remaining,
            _ => 0,
        }
    }

    /// How much of the ring is used: 0.0 at the start, 1.0 when done. The ring shows what is left, so the arc is `1.0 - progress`.
    pub fn progress(&self, id: u32, now: Millis) -> f32 {
        match self.get(id) {
            Some(t) if t.total > 0 => 1.0 - self.remaining(id, now) as f32 / t.total as f32,
            _ => 1.0,
        }
    }

    pub fn pause(&mut self, id: u32, now: Millis) -> bool {
        let rem = self.remaining(id, now);
        match self.list.iter_mut().find(|t| t.id == id) {
            Some(t) if matches!(t.state, State::Running { .. }) => {
                t.state = State::Paused { remaining: rem };
                true
            }
            _ => false,
        }
    }

    pub fn resume(&mut self, id: u32, now: Millis) -> bool {
        match self.list.iter_mut().find(|t| t.id == id) {
            Some(Timer { state: State::Paused { remaining }, .. }) => {
                let r = *remaining;
                self.list.iter_mut().find(|t| t.id == id).unwrap().state = State::Running { ends_at: now + r };
                true
            }
            _ => false,
        }
    }

    /// Give a timer a new length (a preset under its card) and start it from `now`, whatever it was doing.
    pub fn set_duration(&mut self, id: u32, minutes: u32, now: Millis) -> bool {
        match self.list.iter_mut().find(|t| t.id == id) {
            Some(t) => {
                t.total = minutes as u64 * 60_000;
                t.state = State::Running { ends_at: now + t.total };
                true
            }
            None => false,
        }
    }

    pub fn remove(&mut self, id: u32) -> bool {
        let n = self.list.len();
        self.list.retain(|t| t.id != id);
        self.list.len() != n
    }

    /// The timers that ran out by `now`: they leave the list for the history and come back so the caller can notify (and play the sound).
    pub fn tick(&mut self, now: Millis) -> Vec<Finished> {
        let mut done = Vec::new();
        self.list.retain(|t| match t.state {
            State::Running { ends_at } if ends_at <= now => {
                done.push(Finished { id: t.id, label: t.label.clone(), total: t.total });
                false
            }
            _ => true,
        });
        for f in done.iter().rev() {
            self.history.insert(0, f.clone());
        }
        done
    }

    /// When the next running timer ends (the service sleeps until then).
    pub fn next_end(&self) -> Option<Millis> {
        self.list.iter().filter_map(|t| match t.state { State::Running { ends_at } => Some(ends_at), _ => None }).min()
    }
}
