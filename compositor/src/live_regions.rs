//! BL2986: the desktop's transient toasts (the media-key toast, the volume and brightness bars, the layout and Caps Lock pills, the
//! workspace name, a newly connected display) are live regions for a screen reader: each one is a node of the compositor's own
//! accessibility tree, `status` for information and `alert` for an error, which appears when the toast does and is gone when it is
//! dismissed or its time is up. Only one is in the tree at a time: toasts that arrive together are queued and the next is announced when
//! the one before has finished (an error does not wait: it replaces what is being read). The tree is published as
//! `$XDG_RUNTIME_DIR/sankasi/a11y/sankasi-compositor.json`, the same place and format as an app's (crates/sankasi-a11y), which the AT-SPI
//! provider and the AI driver read.
//!
//! [`LiveRegions`] is the model (time is passed in, so a test runs it); [`announce`], [`announce_error`] and [`tick`] are the process's.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;

/// AT-SPI role numbers (crates/sankasi-a11y `atspi_role`): ALERT and STATUS_BAR, APPLICATION and FRAME for the root.
const ALERT: u32 = 2;
const STATUS_BAR: u32 = 54;
const APPLICATION: u32 = 75;
const FRAME: u32 = 23;
/// AT-SPI state bits of a visible, showing, enabled, sensitive node (`atspi_state`: VISIBLE 30, SHOWING 25, ENABLED 8, SENSITIVE 24).
const STATES: u64 = (1 << 30) | (1 << 25) | (1 << 8) | (1 << 24);

/// The app id the tree is published under.
pub const APP_ID: &str = "sankasi-compositor";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: u64,
    pub text: String,
    /// an error: `alert`, which does not wait its turn
    pub assertive: bool,
    /// how long it is in the tree (the toast's own time on screen)
    pub dwell_ms: u64,
}

#[derive(Debug, Default)]
pub struct LiveRegions {
    queue: VecDeque<Item>,
    /// the one in the tree, and when it went in
    current: Option<(Item, u64)>,
    next_id: u64,
}

impl LiveRegions {
    /// A toast appeared: `text` is what is read, `dwell_ms` how long the toast is up. A repeat of what is being read (a held volume key)
    /// only keeps it up; one equal to the last queued is not queued twice.
    pub fn announce(&mut self, now_ms: u64, text: &str, assertive: bool, dwell_ms: u64) {
        if text.trim().is_empty() {
            return;
        }
        if let Some((cur, since)) = self.current.as_mut() {
            if cur.text == text && cur.assertive == assertive {
                // the same toast again: the node stays, for the new time
                *since = now_ms;
                cur.dwell_ms = dwell_ms;
                return;
            }
        }
        if self.queue.back().is_some_and(|q| q.text == text && q.assertive == assertive) {
            return;
        }
        self.next_id += 1;
        let item = Item { id: self.next_id, text: text.to_string(), assertive, dwell_ms };
        if assertive {
            // an error interrupts: it is read now, what it replaced is not read again
            self.current = Some((item, now_ms));
        } else {
            self.queue.push_back(item);
            self.step(now_ms);
        }
    }

    /// The toast went away before its time (it was dismissed, or replaced by another kind): its node is removed.
    pub fn dismiss(&mut self, now_ms: u64) {
        self.current = None;
        self.step(now_ms);
    }

    /// Advance to `now_ms`: the node of a toast whose time is up goes, the next in line comes. True when the tree changed.
    pub fn tick(&mut self, now_ms: u64) -> bool {
        let before = self.current.as_ref().map(|(i, _)| i.id);
        if self.current.as_ref().is_some_and(|(i, since)| now_ms.saturating_sub(*since) >= i.dwell_ms) {
            self.current = None;
        }
        self.step(now_ms);
        before != self.current.as_ref().map(|(i, _)| i.id)
    }

    fn step(&mut self, now_ms: u64) {
        if self.current.is_none() {
            if let Some(next) = self.queue.pop_front() {
                self.current = Some((next, now_ms));
            }
        }
    }

    /// The live region in the tree now, if any.
    pub fn current(&self) -> Option<&Item> {
        self.current.as_ref().map(|(i, _)| i)
    }

    /// How many toasts are waiting their turn.
    pub fn waiting(&self) -> usize {
        self.queue.len()
    }

    /// Milliseconds until the tree next changes by itself (the node of the current toast going), for the loop's sleep.
    pub fn wake_in(&self, now_ms: u64) -> Option<u64> {
        self.current.as_ref().map(|(i, since)| i.dwell_ms.saturating_sub(now_ms.saturating_sub(*since)))
    }

    /// The tree in the format of `sankasi_a11y::Tree::to_json`: the compositor as an application with a window, and under it the live
    /// region.
    pub fn tree_json(&self) -> String {
        let children: Vec<serde_json::Value> = self
            .current
            .iter()
            .map(|(i, _)| {
                serde_json::json!({
                    "active_descendant": null,
                    "key": format!("live-{}", i.id),
                    "role": if i.assertive { ALERT } else { STATUS_BAR },
                    "role_name": if i.assertive { "alert" } else { "status bar" },
                    "name": i.text,
                    "x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0,
                    "states": STATES,
                    "enabled": true,
                    "focused": false,
                    "parent": null,
                    "selected": false,
                    "text": null, "caret": null, "selection": null, "value": null,
                    "position": null, "columns": null, "level": null, "sortable": false, "sort": null,
                })
            })
            .collect();
        serde_json::json!({
            "app": APP_ID,
            "title": "Desktop",
            "role": APPLICATION,
            "window_role": FRAME,
            "children": children,
        })
        .to_string()
    }
}

/// Where the tree is written: `$SANKASI_A11Y_DIR`, else `$XDG_RUNTIME_DIR/sankasi/a11y`.
pub fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("SANKASI_A11Y_DIR") {
        return PathBuf::from(d);
    }
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("sankasi").join("a11y")
}

/// Write `json` as `<dir>/sankasi-compositor.json`, atomically; false when it could not be written.
pub fn write_tree(dir: &std::path::Path, json: &str) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let tmp = dir.join(format!(".{APP_ID}.json.tmp"));
    std::fs::write(&tmp, json).is_ok() && std::fs::rename(&tmp, dir.join(format!("{APP_ID}.json"))).is_ok()
}

struct Process {
    regions: LiveRegions,
    started: std::time::Instant,
    published: Option<String>,
}

static PROCESS: Mutex<Option<Process>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Process, u64) -> R) -> R {
    let mut g = PROCESS.lock().unwrap_or_else(|e| e.into_inner());
    let p = g.get_or_insert_with(|| Process { regions: LiveRegions::default(), started: std::time::Instant::now(), published: None });
    let now = p.started.elapsed().as_millis() as u64;
    f(p, now)
}

fn publish(p: &mut Process) {
    // the unit tests of this crate show toasts all the time: they do not write the desktop's tree
    if cfg!(test) {
        return;
    }
    let json = p.regions.tree_json();
    if p.published.as_deref() != Some(json.as_str()) && write_tree(&dir(), &json) {
        p.published = Some(json);
    }
}

/// An information toast of `dwell_ms` is on the screen: a `status` live region.
pub fn announce(text: &str, dwell_ms: u64) {
    with(|p, now| {
        p.regions.announce(now, text, false, dwell_ms);
        publish(p);
    });
}

/// An error toast: an `alert` live region, read at once.
pub fn announce_error(text: &str, dwell_ms: u64) {
    with(|p, now| {
        p.regions.announce(now, text, true, dwell_ms);
        publish(p);
    });
}

/// The toast went away before its time (dismissed, kept or reverted): its node is removed, and the next one in line comes.
pub fn dismiss() {
    with(|p, now| {
        p.regions.dismiss(now);
        publish(p);
    });
}

/// Once per loop: nodes of finished toasts go, the next in line comes. Returns when to look again (ms), if a toast is up.
pub fn tick() -> Option<u64> {
    with(|p, now| {
        if p.regions.tick(now) {
            publish(p);
        }
        p.regions.wake_in(now)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(r: &LiveRegions) -> Option<String> {
        r.current().map(|i| i.text.clone())
    }

    #[test]
    fn a_toast_is_a_status_node_for_its_time_and_then_gone() {
        let mut r = LiveRegions::default();
        assert!(r.current().is_none());
        r.announce(1000, "Volume 40%", false, 2000);
        assert_eq!(names(&r).as_deref(), Some("Volume 40%"));
        let tree: serde_json::Value = serde_json::from_str(&r.tree_json()).unwrap();
        let nodes = tree["children"].as_array().unwrap();
        assert_eq!(nodes.len(), 1);
        assert_eq!((nodes[0]["role"].as_u64(), nodes[0]["role_name"].as_str(), nodes[0]["name"].as_str()), (Some(54), Some("status bar"), Some("Volume 40%")));
        assert_eq!(tree["app"], APP_ID);
        assert!(!r.tick(2999), "still up");
        assert!(r.tick(3000), "its time is up: the node goes");
        assert!(r.current().is_none());
        assert_eq!(serde_json::from_str::<serde_json::Value>(&r.tree_json()).unwrap()["children"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn toasts_that_arrive_together_are_queued_one_node_at_a_time_and_each_is_announced_when_the_one_before_is_done() {
        let mut r = LiveRegions::default();
        r.announce(0, "Now playing: Blue in Green, Miles Davis", false, 2000);
        r.announce(10, "Caps Lock On", false, 1420);
        r.announce(20, "Volume 50%", false, 2000);
        assert_eq!(names(&r).as_deref(), Some("Now playing: Blue in Green, Miles Davis"));
        assert_eq!(r.waiting(), 2, "queued, not stacked");
        assert_eq!(serde_json::from_str::<serde_json::Value>(&r.tree_json()).unwrap()["children"].as_array().unwrap().len(), 1, "one live node at a time");
        assert!(r.tick(2000));
        assert_eq!(names(&r).as_deref(), Some("Caps Lock On"), "the second after the first is done");
        assert!(r.tick(2000 + 1420));
        assert_eq!(names(&r).as_deref(), Some("Volume 50%"));
        assert!(r.tick(2000 + 1420 + 2000));
        assert!(r.current().is_none());
    }

    #[test]
    fn an_error_is_an_alert_that_is_read_at_once_and_does_not_wait() {
        let mut r = LiveRegions::default();
        r.announce(0, "Volume 50%", false, 2000);
        r.announce(5, "Caps Lock On", false, 1420);
        r.announce(100, "Graphics acceleration unavailable", true, 5000);
        assert_eq!(names(&r).as_deref(), Some("Graphics acceleration unavailable"));
        let tree: serde_json::Value = serde_json::from_str(&r.tree_json()).unwrap();
        assert_eq!((tree["children"][0]["role"].as_u64(), tree["children"][0]["role_name"].as_str()), (Some(2), Some("alert")));
        assert_eq!(r.waiting(), 1, "the information toast still waits its turn");
        assert!(r.tick(5100));
        assert_eq!(names(&r).as_deref(), Some("Caps Lock On"));
    }

    #[test]
    fn a_held_key_repeating_a_toast_keeps_one_node_and_a_dismissal_removes_it() {
        let mut r = LiveRegions::default();
        r.announce(0, "Volume 40%", false, 2000);
        let id = r.current().unwrap().id;
        for t in [200, 400, 600, 800] {
            r.announce(t, "Volume 40%", false, 2000);
        }
        assert_eq!(r.current().unwrap().id, id, "the same node");
        assert_eq!(r.waiting(), 0);
        assert!(!r.tick(2500), "kept up by the repeats until 800 + 2000");
        r.dismiss(1000);
        assert!(r.current().is_none(), "dismissed: the live region is gone");
        // a toast waiting behind it comes up when it is dismissed
        r.announce(1000, "A", false, 2000);
        r.announce(1000, "B", false, 2000);
        r.dismiss(1500);
        assert_eq!(names(&r).as_deref(), Some("B"));
    }

    #[test]
    fn empty_text_is_not_announced_and_the_wake_time_is_the_nodes_remaining_time() {
        let mut r = LiveRegions::default();
        r.announce(0, "  ", false, 2000);
        assert!(r.current().is_none());
        assert_eq!(r.wake_in(0), None);
        r.announce(100, "Brightness 70%", false, 2000);
        assert_eq!(r.wake_in(600), Some(1500));
    }

    #[test]
    fn the_tree_is_written_where_the_provider_reads_it() {
        let d = std::env::temp_dir().join(format!("bl2986-{}", std::process::id()));
        let mut r = LiveRegions::default();
        r.announce(0, "Caps Lock On", false, 1420);
        assert!(write_tree(&d, &r.tree_json()));
        let back: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(d.join("sankasi-compositor.json")).unwrap()).unwrap();
        assert_eq!(back["children"][0]["name"], "Caps Lock On");
        r.dismiss(10);
        assert!(write_tree(&d, &r.tree_json()));
        let back: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(d.join("sankasi-compositor.json")).unwrap()).unwrap();
        assert_eq!(back["children"].as_array().unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(&d);
    }
}
