//! BL2630: the Accessibility choices that act on the display, read live from `accessibility.json` (what Settings writes): the screen
//! magnification (1.0 to 4.0 in 0.25 steps), the pointer size in px (24, 32, 48 or 64) and "visual alerts" (an alert that would play a
//! sound flashes the screen border too). The file is looked at every 250 ms (a stat); a change is reported once, so a magnifier step on
//! the keyboard in between is not undone until the person changes the setting again.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

/// How often the file is looked at.
pub const POLL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub zoom_factor: f32,
    pub cursor_size_px: u32,
    pub visual_alerts: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { zoom_factor: 1.0, cursor_size_px: 24, visual_alerts: false }
    }
}

impl Prefs {
    /// The prefs of a file's text, each value held inside what the compositor can do (zoom on the 0.25 grid from 1.0 to 4.0, the
    /// pointer one of the four sizes).
    pub fn parse(text: &str) -> Option<Prefs> {
        let mut p: Prefs = serde_json::from_str(text).ok()?;
        p.zoom_factor = if p.zoom_factor.is_finite() { snap_zoom(p.zoom_factor) } else { 1.0 };
        p.cursor_size_px = [24, 32, 48, 64].into_iter().min_by_key(|s| (*s as i64 - p.cursor_size_px as i64).abs()).unwrap_or(24);
        Some(p)
    }
}

fn snap_zoom(z: f32) -> f32 {
    ((z / crate::zoom::STEP).round() * crate::zoom::STEP).clamp(crate::zoom::MIN, crate::zoom::MAX)
}

pub struct Watch {
    path: Option<PathBuf>,
    stamp: Option<(SystemTime, u64)>,
    checked: Option<Instant>,
}

impl Watch {
    pub fn session() -> Watch {
        let home = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")));
        Watch::at(home.map(|p| p.join("sankasi/accessibility.json")))
    }

    pub fn at(path: Option<PathBuf>) -> Watch {
        Watch { path, stamp: None, checked: None }
    }

    /// The prefs when the file changed since the last look (a missing file is no news: nothing was chosen), at most every 250 ms.
    pub fn poll(&mut self, now: Instant) -> Option<Prefs> {
        if self.checked.is_some_and(|c| now.saturating_duration_since(c) < POLL) {
            return None;
        }
        self.checked = Some(now);
        let path = self.path.as_ref()?;
        let m = std::fs::metadata(path).ok()?;
        let stamp = (m.modified().ok()?, m.len());
        if self.stamp == Some(stamp) {
            return None;
        }
        let prefs = Prefs::parse(&std::fs::read_to_string(path).ok()?)?;
        self.stamp = Some(stamp);
        Some(prefs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_held_inside_what_the_compositor_can_do() {
        let p = Prefs::parse(r#"{"zoom_factor": 2.0, "cursor_size_px": 48, "visual_alerts": true, "sticky_keys": true}"#).unwrap();
        assert_eq!((p.zoom_factor, p.cursor_size_px, p.visual_alerts), (2.0, 48, true));
        let p = Prefs::parse(r#"{"zoom_factor": 9.0, "cursor_size_px": 50}"#).unwrap();
        assert_eq!((p.zoom_factor, p.cursor_size_px), (4.0, 48), "the top of the range, the nearest pointer size");
        let p = Prefs::parse(r#"{"zoom_factor": 2.1}"#).unwrap();
        assert_eq!(p.zoom_factor, 2.0, "on the 0.25 grid");
        assert_eq!(Prefs::parse("{}").unwrap(), Prefs::default());
        assert!(Prefs::parse("not json").is_none());
    }

    #[test]
    fn a_change_is_reported_once_within_250_ms_and_a_missing_file_is_no_news() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("accessibility.json");
        let mut w = Watch::at(Some(path.clone()));
        let t0 = Instant::now();
        assert!(w.poll(t0).is_none(), "no file: nothing chosen");
        std::fs::write(&path, r#"{"zoom_factor": 2.0}"#).unwrap();
        assert!(w.poll(t0 + Duration::from_millis(100)).is_none(), "not looked at again before 250 ms");
        let got = w.poll(t0 + Duration::from_millis(260)).expect("the change shows within 250 ms of looking");
        assert_eq!(got.zoom_factor, 2.0);
        assert!(w.poll(t0 + Duration::from_millis(600)).is_none(), "reported once");
        std::fs::write(&path, r#"{"zoom_factor": 3.5, "cursor_size_px": 64}"#).unwrap();
        let got = w.poll(t0 + Duration::from_millis(900)).unwrap();
        assert_eq!((got.zoom_factor, got.cursor_size_px), (3.5, 64));
        assert!(POLL < Duration::from_millis(500) && crate::zoom::MAX == 4.0);
    }
}
