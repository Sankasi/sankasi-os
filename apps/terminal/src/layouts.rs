//! TM3: saved layouts. A layout is the tabs of a window: for each tab its panes' working directories, the split
//! direction, the pane weights and the focused pane. `~/.config/sankasi/terminal-layouts.json` keeps named layouts;
//! "Save layout" and "Restore layout" in the palette use the one named `default`.

use crate::tabs::SplitDirection;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct SavedTab {
    pub title: String,
    /// One working directory per pane (pane 0 first).
    pub cwds: Vec<String>,
    pub direction: Option<SplitDirection>,
    pub weights: Vec<f32>,
    pub active_pane: usize,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SavedLayout {
    pub tabs: Vec<SavedTab>,
    pub active_tab: usize,
}

fn dir_str(d: Option<SplitDirection>) -> &'static str {
    match d {
        Some(SplitDirection::Horizontal) => "horizontal",
        Some(SplitDirection::Vertical) => "vertical",
        None => "none",
    }
}

fn dir_from(s: &str) -> Option<SplitDirection> {
    match s {
        "horizontal" => Some(SplitDirection::Horizontal),
        "vertical" => Some(SplitDirection::Vertical),
        _ => None,
    }
}

impl SavedLayout {
    pub fn to_value(&self) -> Value {
        json!({
            "active_tab": self.active_tab,
            "tabs": self.tabs.iter().map(|t| json!({
                "title": t.title,
                "cwds": t.cwds,
                "direction": dir_str(t.direction),
                "weights": t.weights,
                "active_pane": t.active_pane,
            })).collect::<Vec<_>>(),
        })
    }

    /// Read a layout; a malformed entry gives None, never a panic. Weights are repaired to one positive number per
    /// pane and the focused pane is clamped.
    pub fn from_value(v: &Value) -> Option<SavedLayout> {
        let tabs = v.get("tabs")?.as_array()?;
        let mut out = Vec::new();
        for t in tabs {
            let cwds: Vec<String> = t.get("cwds")?.as_array()?.iter().map(|c| c.as_str().unwrap_or("").to_string()).collect();
            if cwds.is_empty() || cwds.len() > 16 {
                return None;
            }
            let mut weights: Vec<f32> = t
                .get("weights")
                .and_then(|w| w.as_array())
                .map(|a| a.iter().map(|x| x.as_f64().unwrap_or(1.0) as f32).collect())
                .unwrap_or_default();
            weights.resize(cwds.len(), 1.0);
            for w in &mut weights {
                if !(*w > 0.0) || !w.is_finite() {
                    *w = 1.0;
                }
            }
            let direction = if cwds.len() > 1 { dir_from(t.get("direction").and_then(|d| d.as_str()).unwrap_or("")) } else { None };
            if cwds.len() > 1 && direction.is_none() {
                return None;
            }
            out.push(SavedTab {
                title: t.get("title").and_then(|s| s.as_str()).unwrap_or("").to_string(),
                active_pane: (t.get("active_pane").and_then(|n| n.as_u64()).unwrap_or(0) as usize).min(cwds.len() - 1),
                cwds,
                direction,
                weights,
            });
        }
        let active_tab = (v.get("active_tab").and_then(|n| n.as_u64()).unwrap_or(0) as usize).min(out.len().saturating_sub(1));
        Some(SavedLayout { tabs: out, active_tab })
    }
}

pub fn default_path() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/sankasi/terminal-layouts.json"))
}

fn read_all(path: &Path) -> BTreeMap<String, Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Save `layout` under `name` in `path`, keeping the other layouts there.
pub fn save_to(path: &Path, name: &str, layout: &SavedLayout) -> std::io::Result<()> {
    let mut all = read_all(path);
    all.insert(name.to_string(), layout.to_value());
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(&all).unwrap_or_default())
}

pub fn load_from(path: &Path, name: &str) -> Option<SavedLayout> {
    SavedLayout::from_value(read_all(path).get(name)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SavedLayout {
        SavedLayout {
            tabs: vec![
                SavedTab { title: "bash".into(), cwds: vec!["/tmp".into()], direction: None, weights: vec![1.0], active_pane: 0 },
                SavedTab {
                    title: "work".into(),
                    cwds: vec!["/usr".into(), "/var".into(), "/etc".into()],
                    direction: Some(SplitDirection::Vertical),
                    weights: vec![2.0, 1.0, 1.0],
                    active_pane: 2,
                },
            ],
            active_tab: 1,
        }
    }

    #[test]
    fn a_layout_round_trips_through_json() {
        let l = sample();
        assert_eq!(SavedLayout::from_value(&l.to_value()), Some(l));
    }

    #[test]
    fn malformed_layouts_are_refused_and_odd_numbers_repaired() {
        assert_eq!(SavedLayout::from_value(&json!({})), None);
        assert_eq!(SavedLayout::from_value(&json!({"tabs": [{"cwds": []}]})), None, "a tab with no pane");
        assert_eq!(SavedLayout::from_value(&json!({"tabs": [{"cwds": ["/a", "/b"], "direction": "sideways"}]})), None, "a split with no direction");
        let l = SavedLayout::from_value(&json!({"active_tab": 9, "tabs": [{"cwds": ["/a", "/b"], "direction": "horizontal", "weights": [-1, "x"], "active_pane": 7}]})).unwrap();
        assert_eq!(l.active_tab, 0, "clamped");
        assert_eq!(l.tabs[0].weights, vec![1.0, 1.0], "bad weights repaired");
        assert_eq!(l.tabs[0].active_pane, 1, "clamped");
    }

    #[test]
    fn named_layouts_share_one_file_and_missing_ones_are_none() {
        let dir = std::env::temp_dir().join(format!("sk-layouts-{}", std::process::id()));
        let f = dir.join("nested/terminal-layouts.json");
        assert_eq!(load_from(&f, "default"), None, "no file");
        save_to(&f, "default", &sample()).unwrap();
        let mut other = sample();
        other.active_tab = 0;
        save_to(&f, "other", &other).unwrap();
        assert_eq!(load_from(&f, "default"), Some(sample()), "saving `other` kept `default`");
        assert_eq!(load_from(&f, "other"), Some(other));
        assert_eq!(load_from(&f, "nope"), None);
        std::fs::write(&f, "not json").unwrap();
        assert_eq!(load_from(&f, "default"), None, "a corrupt file is not a crash");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
