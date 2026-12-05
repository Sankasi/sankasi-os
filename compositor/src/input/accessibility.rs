//! BL462: physical keyboard filters. Output still passes through the seat's
//! lock/consent routing; delayed device keys never become injected events.
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    sticky_keys: bool,
    slow_keys: bool,
    slow_keys_delay_ms: u64,
    bounce_keys: bool,
    bounce_keys_interval_ms: u64,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            sticky_keys: false,
            slow_keys: false,
            slow_keys_delay_ms: 300,
            bounce_keys: false,
            bounce_keys_interval_ms: 100,
        }
    }
}

#[derive(Default)]
pub(super) struct KeyboardFilter {
    prefs: Preferences,
    physical: HashSet<u32>,
    suppressed: HashSet<u32>,
    delivered: HashSet<u32>,
    pending: Vec<(u32, Instant)>,
    released: HashMap<u32, Instant>,
    latched: HashSet<u32>,
    used: HashSet<u32>,
    release_with: HashMap<u32, Vec<u32>>,
    cancelled_tap: HashSet<u32>,
    path: Option<PathBuf>,
    stamp: Option<(SystemTime, u64)>,
    poll_after: Option<Instant>,
}
fn modifier(key: u32) -> bool {
    matches!(key, 29 | 42 | 54 | 56 | 97 | 100 | 125 | 126)
}

impl KeyboardFilter {
    pub(super) fn session() -> Self {
        let home = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")));
        Self {
            path: home.map(|p| p.join("sankasi/accessibility.json")),
            ..Self::default()
        }
    }
    #[cfg(test)]
    pub(super) fn with_path(path: PathBuf) -> Self {
        Self {
            path: Some(path),
            ..Self::default()
        }
    }
    fn reset(&mut self) -> Vec<(u32, bool)> {
        let mut keys: Vec<_> = self.delivered.drain().map(|k| (k, false)).collect();
        keys.sort_unstable();
        self.suppressed.extend(self.physical.drain());
        self.pending.clear();
        self.released.clear();
        self.latched.clear();
        self.used.clear();
        self.release_with.clear();
        self.cancelled_tap.clear();
        keys
    }
    pub(super) fn cancel(&mut self) -> Vec<(u32, bool)> {
        self.reset()
    }
    pub(super) fn poll(&mut self, now: Instant) -> Vec<(u32, bool)> {
        let mut out = Vec::new();
        // Re-read before accepting a delayed key: disabling the filter must
        // cancel pending presses even inside the normal metadata poll interval.
        if self.poll_after.is_none_or(|at| now >= at) || self.pending.iter().any(|(_, at)| *at <= now) {
            self.poll_after = Some(now + Duration::from_millis(250));
            if let Some(path) = &self.path {
                let stamp = std::fs::metadata(path)
                    .ok()
                    .and_then(|m| Some((m.modified().ok()?, m.len())));
                if stamp != self.stamp {
                    let prefs = if stamp.is_none() {
                        Some(Preferences::default())
                    } else {
                        std::fs::read(path)
                            .ok()
                            .and_then(|v| serde_json::from_slice::<Preferences>(&v).ok())
                    };
                    if let Some(prefs) = prefs {
                        self.stamp = stamp;
                        if prefs != self.prefs {
                            out.extend(self.reset());
                            self.prefs = prefs;
                        }
                    }
                }
            }
        }
        out.extend(self.due(now));
        out
    }
    pub(super) fn refresh_before_key(&mut self) { self.poll_after = None; }
    pub(super) fn sticky_enabled(&self) -> bool { self.prefs.sticky_keys }

    /// BL2479: the modifiers latched right now (released alone, waiting for the next key), by name in the order Ctrl, Shift, Alt, Super
    /// joined with "+" ("Shift", "Ctrl+Shift"); empty when none. The top bar shows them.
    pub(super) fn latched_names(&self) -> String {
        let mut names: Vec<&str> = Vec::new();
        for key in &self.latched {
            let name = match key {
                29 | 97 => "Ctrl",
                42 | 54 => "Shift",
                56 | 100 => "Alt",
                125 | 126 => "Super",
                _ => continue,
            };
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names.sort_by_key(|n| ["Ctrl", "Shift", "Alt", "Super"].iter().position(|m| m == n));
        names.join("+")
    }

    pub(super) fn next_wake(&self, now: Instant) -> Option<Duration> {
        self.pending
            .iter()
            .map(|(_, at)| at.saturating_duration_since(now))
            .min()
    }
    fn due(&mut self, now: Instant) -> Vec<(u32, bool)> {
        let pending = std::mem::take(&mut self.pending);
        let mut out = Vec::new();
        for (key, at) in pending {
            if at <= now {
                // BL2480: audible tick on slow-keys acceptance so the person
                // knows the key was accepted after the delay.
                if self.prefs.slow_keys {
                    crate::sounds::slow_keys_tick();
                }
                out.extend(self.accept_press(key));
            } else {
                self.pending.push((key, at));
            }
        }
        out
    }
    pub(super) fn key(&mut self, key: u32, pressed: bool, now: Instant) -> Vec<(u32, bool)> {
        let mut out = self.due(now);
        if self.suppressed.contains(&key) {
            if !pressed { self.suppressed.remove(&key); }
            return out;
        }
        if !self.prefs.sticky_keys && !self.prefs.slow_keys && !self.prefs.bounce_keys {
            if pressed {
                self.physical.insert(key);
                self.delivered.insert(key);
            } else {
                self.physical.remove(&key);
                self.delivered.remove(&key);
            }
            out.push((key, pressed));
            return out;
        }
        if pressed {
            if !self.physical.insert(key) {
                return out;
            }
            if self.prefs.bounce_keys
                && self.released.get(&key).is_some_and(|at| {
                    now.saturating_duration_since(*at)
                        < Duration::from_millis(self.prefs.bounce_keys_interval_ms.clamp(10, 1000))
                })
            {
                return out;
            }
            if self.prefs.slow_keys {
                self.pending.push((
                    key,
                    now + Duration::from_millis(self.prefs.slow_keys_delay_ms.clamp(50, 2000)),
                ));
            } else {
                out.extend(self.accept_press(key));
            }
        } else {
            self.physical.remove(&key);
            if self.pending.iter().any(|(k, _)| *k == key) {
                self.pending.retain(|(k, _)| *k != key);
                return out;
            }
            if self.cancelled_tap.remove(&key) {
                return out;
            }
            if !self.delivered.contains(&key) {
                return out;
            }
            self.released.insert(key, now);
            if self.prefs.sticky_keys && modifier(key) && !self.used.remove(&key) {
                self.latched.insert(key);
                // BL3023: audible beep when a modifier latches (Sticky Keys feedback).
                crate::sounds::sticky_keys_beep();
            } else {
                self.delivered.remove(&key);
                out.push((key, false));
            }
            if let Some(mods) = self.release_with.remove(&key) {
                for m in mods {
                    if self.delivered.remove(&m) {
                        out.push((m, false));
                    }
                }
            }
        }
        out
    }
    fn accept_press(&mut self, key: u32) -> Vec<(u32, bool)> {
        if self.prefs.sticky_keys {
            if modifier(key) && self.latched.remove(&key) {
                self.delivered.remove(&key);
                self.cancelled_tap.insert(key);
                return vec![(key, false)];
            }
            if modifier(key) && self.physical.iter().any(|k| !modifier(*k)) {
                self.used.insert(key);
            }
            if !modifier(key) {
                self.used
                    .extend(self.physical.iter().copied().filter(|k| modifier(*k)));
                let mut mods: Vec<_> = self.latched.drain().collect();
                mods.sort_unstable();
                if !mods.is_empty() {
                    self.release_with.insert(key, mods);
                }
            }
        }
        self.delivered.insert(key);
        vec![(key, true)]
    }
}

#[cfg(test)]
mod bl462_tests;
#[cfg(test)]
mod bl2479_tests;
#[cfg(test)]
mod bl2480_tests;
#[cfg(test)]
mod bl3023_tests;
