//! BL3086: persist selected display modes to `~/.config/sankasi/compositor/outputs.toml`.
//! The compositor reads this file on startup to restore per-output resolution and refresh rate
//! without waiting for the user to re-select them in Settings. The format is one `[output]`
//! table per connector, keyed by name, with `width`, `height` and `refresh_hz` fields.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::collections::BTreeMap;
use std::path::PathBuf;

/// One output's persisted mode.
#[derive(Clone, Debug, PartialEq)]
pub struct OutputMode {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
}

/// The path to the outputs.toml file, respecting `$XDG_CONFIG_HOME`.
pub fn path() -> PathBuf {
    let base = crate::tenv::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/root".into());
            PathBuf::from(home).join(".config")
        });
    base.join("sankasi").join("compositor").join("outputs.toml")
}

/// Save (or update) the mode for one output. Other outputs' entries are preserved.
pub fn save_mode(name: &str, width: u32, height: u32, refresh_hz: u32) -> Result<(), String> {
    let p = path();
    let mut map = load().unwrap_or_default();
    map.insert(name.to_string(), OutputMode { width, height, refresh_hz });
    write(&p, &map)
}

/// Load all persisted output modes from disk. Returns `None` when the file does not exist or cannot be parsed.
pub fn load() -> Option<BTreeMap<String, OutputMode>> {
    let p = path();
    let text = std::fs::read_to_string(&p).ok()?;
    parse(&text)
}

/// Parse a TOML string into output modes. Pure.
pub fn parse(text: &str) -> Option<BTreeMap<String, OutputMode>> {
    let mut map = BTreeMap::new();
    let mut current_name: Option<String> = None;
    let mut current_mode = OutputMode { width: 0, height: 0, refresh_hz: 0 };
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        // [output."DP-1"] or [output.DP-1]
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            // flush previous
            if let Some(ref n) = current_name {
                if current_mode.width > 0 && current_mode.height > 0 {
                    map.insert(n.clone(), current_mode.clone());
                }
            }
            let inner = &trimmed[1..trimmed.len() - 1];
            // strip optional "output." prefix
            let key = inner.strip_prefix("output.").unwrap_or(inner);
            // strip surrounding quotes
            let key = key.trim_matches('"').trim_matches('\'');
            current_name = Some(key.to_string());
            current_mode = OutputMode { width: 0, height: 0, refresh_hz: 0 };
            continue;
        }
        if current_name.is_none() {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let k = k.trim();
            let v = v.trim();
            if let Ok(n) = v.parse::<u32>() {
                match k {
                    "width" => current_mode.width = n,
                    "height" => current_mode.height = n,
                    "refresh_hz" => current_mode.refresh_hz = n,
                    _ => {}
                }
            }
        }
    }
    // flush last
    if let Some(ref n) = current_name {
        if current_mode.width > 0 && current_mode.height > 0 {
            map.insert(n.clone(), current_mode);
        }
    }
    if map.is_empty() { None } else { Some(map) }
}

fn write(p: &std::path::Path, map: &BTreeMap<String, OutputMode>) -> Result<(), String> {
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {}", parent.display(), e))?;
    }
    let mut out = String::new();
    out.push_str("# Sankasi OS display mode preferences (BL3086)\n");
    out.push_str("# Written by Settings > Display; read by the compositor on startup.\n\n");
    for (name, mode) in map {
        out.push_str(&format!("[output.\"{}\"]\n", name));
        out.push_str(&format!("width = {}\n", mode.width));
        out.push_str(&format!("height = {}\n", mode.height));
        out.push_str(&format!("refresh_hz = {}\n\n", mode.refresh_hz));
    }
    std::fs::write(p, out).map_err(|e| format!("cannot write {}: {}", p.display(), e))
}

/// Format a mode as the dropdown label: "2560×1440 @ 144 Hz".
pub fn format_mode(w: u32, h: u32, hz: f64) -> String {
    if hz > 0.0 {
        format!("{}\u{d7}{} @ {} Hz", w, h, hz.round() as u32)
    } else {
        format!("{}\u{d7}{}", w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl3086_format_mode_includes_refresh_suffix() {
        assert_eq!(format_mode(2560, 1440, 144.0), "2560\u{d7}1440 @ 144 Hz");
    }

    #[test]
    fn bl3086_format_mode_without_refresh_omits_suffix() {
        assert_eq!(format_mode(1920, 1080, 0.0), "1920\u{d7}1080");
    }

    #[test]
    fn bl3086_parse_round_trips() {
        let input = r#"# comment
[output."DP-1"]
width = 2560
height = 1440
refresh_hz = 144

[output."HDMI-A-1"]
width = 1920
height = 1080
refresh_hz = 60
"#;
        let map = parse(input).expect("must parse valid TOML");
        assert_eq!(map.len(), 2);
        let dp1 = map.get("DP-1").unwrap();
        assert_eq!((dp1.width, dp1.height, dp1.refresh_hz), (2560, 1440, 144));
        let hdmi = map.get("HDMI-A-1").unwrap();
        assert_eq!((hdmi.width, hdmi.height, hdmi.refresh_hz), (1920, 1080, 60));
    }

    #[test]
    fn bl3086_save_and_load_persists_mode() {
        let dir = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
        save_mode("DP-1", 2560, 1440, 144).unwrap();
        let map = load().expect("must load after save");
        let m = map.get("DP-1").unwrap();
        assert_eq!((m.width, m.height, m.refresh_hz), (2560, 1440, 144));
        // second save preserves first
        save_mode("HDMI-A-1", 1920, 1080, 60).unwrap();
        let map = load().unwrap();
        assert_eq!(map.len(), 2);
        crate::tenv::remove_var("XDG_CONFIG_HOME");
    }

    #[test]
    fn bl3086_save_updates_existing_entry() {
        let dir = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
        save_mode("DP-1", 1920, 1080, 60).unwrap();
        save_mode("DP-1", 2560, 1440, 144).unwrap();
        let map = load().unwrap();
        assert_eq!(map.len(), 1);
        let m = map.get("DP-1").unwrap();
        assert_eq!((m.width, m.height, m.refresh_hz), (2560, 1440, 144));
        crate::tenv::remove_var("XDG_CONFIG_HOME");
    }

    #[test]
    fn bl3086_path_respects_xdg_config_home() {
        let dir = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
        let p = path();
        assert!(p.starts_with(dir.path()));
        assert!(p.ends_with("sankasi/compositor/outputs.toml"));
        crate::tenv::remove_var("XDG_CONFIG_HOME");
    }
}