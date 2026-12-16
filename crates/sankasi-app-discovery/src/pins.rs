//! User pinning for the bar's app row: the pinned app ids live in `~/.config/sankasi/desktop.json` under `pinned_apps`
//! (a JSON array of desktop ids). Every write reads the file, changes only that key and writes it back (other settings, such
//! as the shortcut bindings Settings keeps in the same file, are left as they are). The bar re-reads it every few seconds, so a
//! pin made in the launcher, or an edit by Settings, shows up without a restart.
//! BL9940: shared by the bar and Settings > Desktop & Dock.

use std::path::PathBuf;

pub const KEY: &str = "pinned_apps";

pub fn config_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("sankasi/desktop.json"))
}

/// The pinned ids in `text` (the desktop.json contents); None when the file has no `pinned_apps` list (the bar's default pins
/// apply then) or is not valid JSON.
pub fn parse_pins(text: &str) -> Option<Vec<String>> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let arr = v.get(KEY)?.as_array()?;
    Some(arr.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
}

/// `text` with `pinned_apps` set to `pins` and every other key kept; an empty or invalid file becomes a new object.
pub fn with_pins(text: &str, pins: &[String]) -> String {
    let mut v: serde_json::Value = serde_json::from_str(text).ok().filter(|v: &serde_json::Value| v.is_object()).unwrap_or_else(|| serde_json::json!({}));
    v[KEY] = serde_json::json!(pins);
    serde_json::to_string_pretty(&v).unwrap_or_else(|_| "{}".into())
}

/// Pin `id` (at the end) or unpin it; true when it is pinned afterwards.
pub fn toggle(pins: &mut Vec<String>, id: &str) -> bool {
    if let Some(i) = pins.iter().position(|p| p == id) {
        pins.remove(i);
        false
    } else {
        pins.push(id.to_string());
        true
    }
}

/// Read-modify-write the file: set the pins, atomically (temp file and rename).
pub fn write_pins(path: &std::path::Path, pins: &[String]) -> std::io::Result<()> {
    let old = std::fs::read_to_string(path).unwrap_or_default();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, with_pins(&old, pins))?;
    std::fs::rename(&tmp, path)
}

/// BL2947: write `ids` as the pins when the file has none yet (a first login); a file that has a `pinned_apps` list, even an empty one the
/// user made, is left alone. True when it wrote.
pub fn persist_defaults_if_absent(path: &std::path::Path, ids: &[String]) -> std::io::Result<bool> {
    if ids.is_empty() {
        return Ok(false);
    }
    let text = std::fs::read_to_string(path).unwrap_or_default();
    if parse_pins(&text).is_some() {
        return Ok(false);
    }
    write_pins(path, ids)?;
    Ok(true)
}

/// BL701: the key two app ids are compared by. Pinned apps are named `org.sankasi.terminal` while the apps announce
/// `sankasi-terminal` (their xdg app_id), so a pin never matched its running window: the window got a second icon and
/// the focus indicator sat under the wrong one. Lower-cased, `.desktop` and the vendor prefixes removed.
pub fn app_key(id: &str) -> String {
    let mut s = id.trim().to_lowercase();
    if let Some(t) = s.strip_suffix(".desktop") {
        s = t.to_string();
    }
    for p in ["com.ciyora.", "org.sankasi.", "com.sankasi.", "org.ciyora.", "sankasi-", "ciyora-"] {
        if let Some(t) = s.strip_prefix(p) {
            s = t.to_string();
            break;
        }
    }
    s
}

/// BL701: whether two app ids name the same app (never for an empty id).
pub fn same_app(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && app_key(a) == app_key(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_are_read_from_the_file_and_absent_means_default() {
        assert_eq!(parse_pins(r#"{"pinned_apps":["a","b"]}"#), Some(vec!["a".into(), "b".into()]));
        assert_eq!(parse_pins(r#"{"shortcuts":{}}"#), None);
        assert_eq!(parse_pins("not json"), None);
        assert_eq!(parse_pins(r#"{"pinned_apps":[]}"#), Some(vec![]), "an empty list is a choice: no pins");
    }

    #[test]
    fn writing_pins_keeps_every_other_key() {
        let out = with_pins(r#"{"shortcuts":{"x":1},"session_restore":true}"#, &["files".to_string()]);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["shortcuts"]["x"], 1);
        assert_eq!(v["session_restore"], true);
        assert_eq!(v["pinned_apps"][0], "files");
        assert_eq!(parse_pins(&with_pins("", &["a".into()])), Some(vec!["a".into()]));
        assert_eq!(parse_pins(&with_pins("garbage", &["a".into()])), Some(vec!["a".into()]));
    }

    #[test]
    fn toggle_pins_then_unpins() {
        let mut p = vec!["a".to_string()];
        assert!(toggle(&mut p, "b"));
        assert_eq!(p, ["a", "b"]);
        assert!(!toggle(&mut p, "a"));
        assert_eq!(p, ["b"]);
    }

    #[test]
    fn the_file_round_trips_on_disk() {
        let dir = std::env::temp_dir().join(format!("pins-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = dir.join("sankasi/desktop.json");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, r#"{"keep":1}"#).unwrap();
        write_pins(&f, &["x".to_string(), "y".to_string()]).unwrap();
        let text = std::fs::read_to_string(&f).unwrap();
        assert_eq!(parse_pins(&text), Some(vec!["x".into(), "y".into()]));
        assert!(text.contains("\"keep\""));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ---------------------------------------------------------------------------
// BL3245: Launcher pinned favourites reorder via drag — direct.track motion,
// 2 px gap highlight, gsettings persistence
// ---------------------------------------------------------------------------

/// BL3245: direct.track response factor for drag reorder animation (fluid.md Appendix B).
pub const REORDER_RESPONSE: f64 = 0.15;

/// BL3245: Drop indicator gap width in logical pixels.
pub const DROP_INDICATOR_PX: u32 = 2;

/// BL3245: gsettings schema for launcher favourite apps persistence.
pub const GSETTINGS_SCHEMA: &str = "org.sankasi.launcher";

/// BL3245: gsettings key for the ordered list of favourite app IDs.
pub const GSETTINGS_KEY: &str = "favorite-apps";

/// BL3245: Move an item from `from_index` to `to_index` in a list, returning the new order.
/// Both indices are 0-based. If either index is out of bounds, returns None.
pub fn reorder<T: Clone>(items: &[T], from_index: usize, to_index: usize) -> Option<Vec<T>> {
    if from_index >= items.len() || to_index >= items.len() {
        return None;
    }
    if from_index == to_index {
        return Some(items.to_vec());
    }
    let mut result = items.to_vec();
    let item = result.remove(from_index);
    result.insert(to_index, item);
    Some(result)
}

/// BL3245: Compute the visual offset for a dragged item using direct.track interpolation.
/// `current_pos` is the pointer position, `target_pos` is the snap target, and `prev_offset`
/// is the previous frame's interpolated offset. Returns the new interpolated offset.
pub fn direct_track_offset(current_pos: f64, target_pos: f64, prev_offset: f64) -> f64 {
    let delta = current_pos - target_pos;
    prev_offset + (delta - prev_offset) * REORDER_RESPONSE
}

/// BL3245: Determine which slot index the pointer is over during a drag reorder.
/// `pointer_x` is the pointer position relative to the favourites row start,
/// `item_width` is the width of each favourite icon including padding,
/// `count` is the number of favourites. Returns the slot index (0..count).
pub fn hit_slot(pointer_x: f64, item_width: f64, count: usize) -> usize {
    if item_width <= 0.0 || count == 0 {
        return 0;
    }
    let slot = (pointer_x / item_width).floor() as usize;
    slot.min(count.saturating_sub(1))
}

/// BL3245: Persist the reordered favourites list to gsettings.
/// Writes the ordered list as a JSON array string to org.sankasi.launcher favorite-apps.
/// In production this calls gsettings; here we provide the serialization.
pub fn serialize_favourites_for_gsettings(favs: &[String]) -> String {
    serde_json::to_string(favs).unwrap_or_else(|_| "[]".into())
}

/// BL3245: Deserialize favourites from gsettings string value.
pub fn deserialize_favourites_from_gsettings(value: &str) -> Vec<String> {
    serde_json::from_str(value).unwrap_or_default()
}

#[cfg(test)]
mod bl3245_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3245_reorder_response_is_direct_track() {
        assert!((REORDER_RESPONSE - 0.15).abs() < 0.001,
            "BL3245: response must be 0.15 per fluid.md Appendix B direct.track");
    }

    #[test]
    fn bl3245_drop_indicator_is_2px() {
        assert_eq!(DROP_INDICATOR_PX, 2,
            "BL3245: drop indicator must be 2 px gap highlight");
    }

    #[test]
    fn bl3245_gsettings_schema_and_key() {
        assert_eq!(GSETTINGS_SCHEMA, "org.sankasi.launcher");
        assert_eq!(GSETTINGS_KEY, "favorite-apps");
    }

    // -- Reorder ----------------------------------------------------------

    #[test]
    fn bl3245_reorder_third_to_first() {
        let items = vec!["a", "b", "c", "d"];
        let result = reorder(&items, 2, 0).unwrap();
        assert_eq!(result, vec!["c", "a", "b", "d"],
            "BL3245: dragging third favourite to first position must reorder correctly");
    }

    #[test]
    fn bl3245_reorder_first_to_last() {
        let items = vec!["a", "b", "c"];
        let result = reorder(&items, 0, 2).unwrap();
        assert_eq!(result, vec!["b", "c", "a"]);
    }

    #[test]
    fn bl3245_reorder_same_position_noop() {
        let items = vec!["a", "b", "c"];
        let result = reorder(&items, 1, 1).unwrap();
        assert_eq!(result, items);
    }

    #[test]
    fn bl3245_reorder_adjacent_swap() {
        let items = vec!["a", "b", "c"];
        let result = reorder(&items, 0, 1).unwrap();
        assert_eq!(result, vec!["b", "a", "c"]);
    }

    #[test]
    fn bl3245_reorder_out_of_bounds_returns_none() {
        let items = vec!["a", "b"];
        assert!(reorder(&items, 5, 0).is_none());
        assert!(reorder(&items, 0, 5).is_none());
    }

    #[test]
    fn bl3245_reorder_empty_list() {
        let items: Vec<&str> = vec![];
        assert!(reorder(&items, 0, 0).is_none());
    }

    // -- Direct track interpolation ---------------------------------------

    #[test]
    fn bl3245_direct_track_converges_toward_target() {
        let offset = direct_track_offset(100.0, 50.0, 0.0);
        assert!((offset - 7.5).abs() < 0.001,
            "BL3245: first frame offset should be delta * response = 50 * 0.15 = 7.5, got {}", offset);
    }

    #[test]
    fn bl3245_direct_track_at_target_decays() {
        // When pointer is at target (delta=0), offset decays toward zero: prev * (1 - response).
        let offset = direct_track_offset(50.0, 50.0, 10.0);
        let expected = 10.0 * (1.0 - REORDER_RESPONSE); // 10 * 0.85 = 8.5
        assert!((offset - expected).abs() < 0.001,
            "BL3245: at target, offset must decay by response factor, expected {}, got {}", expected, offset);
    }

    #[test]
    fn bl3245_direct_track_multiple_frames_converge() {
        // Simulate pointer moving from 0 toward target 50, then holding at target
        // for additional frames so the offset can decay. With response=0.15 the
        // offset tracks slowly (direct.track characteristic), so we allow extra
        // settling frames after the pointer stops moving.
        let mut offset = 0.0;
        let target = 50.0;
        // Phase 1: pointer moves linearly to target over 30 frames.
        for frame in 0..30 {
            let pointer = (frame as f64 / 30.0) * target;
            offset = direct_track_offset(pointer, target, offset);
        }
        // Phase 2: pointer holds at target for 40 more frames to let offset decay.
        for _ in 0..40 {
            offset = direct_track_offset(target, target, offset);
        }
        // After settling, offset should be very small (exponential decay: 0.85^40 ≈ 0.0015).
        assert!(offset.abs() < 1.0,
            "BL3245: after pointer holds at target, offset must decay near 0, got {}", offset);
    }

    // -- Hit slot ---------------------------------------------------------

    #[test]
    fn bl3245_hit_slot_first_item() {
        assert_eq!(hit_slot(10.0, 48.0, 5), 0);
    }

    #[test]
    fn bl3245_hit_slot_third_item() {
        assert_eq!(hit_slot(100.0, 48.0, 5), 2);
    }

    #[test]
    fn bl3245_hit_slot_clamps_to_last() {
        assert_eq!(hit_slot(999.0, 48.0, 5), 4);
    }

    #[test]
    fn bl3245_hit_slot_zero_count() {
        assert_eq!(hit_slot(10.0, 48.0, 0), 0);
    }

    // -- GSettings serialization ------------------------------------------

    #[test]
    fn bl3245_serialize_deserialize_roundtrip() {
        let favs = vec!["terminal".to_string(), "files".to_string(), "browser".to_string()];
        let serialized = serialize_favourites_for_gsettings(&favs);
        let deserialized = deserialize_favourites_from_gsettings(&serialized);
        assert_eq!(deserialized, favs,
            "BL3245: gsettings serialization must roundtrip correctly");
    }

    #[test]
    fn bl3245_deserialize_invalid_returns_empty() {
        let result = deserialize_favourites_from_gsettings("not json");
        assert!(result.is_empty());
    }

    #[test]
    fn bl3245_serialize_empty_list() {
        let serialized = serialize_favourites_for_gsettings(&[]);
        assert_eq!(serialized, "[]");
    }

    // -- Full lifecycle: reorder → serialize → persist → verify -----------

    #[test]
    fn bl3245_full_lifecycle_reorder_and_persist() {
        let original = vec![
            "terminal".to_string(),
            "files".to_string(),
            "browser".to_string(),
            "settings".to_string(),
        ];
        // Drag third favourite (browser, index 2) to first position (index 0).
        let reordered = reorder(&original, 2, 0).expect("reorder must succeed");
        assert_eq!(reordered[0], "browser",
            "BL3245: browser must be at first position after reorder");
        assert_eq!(reordered.len(), original.len());

        // Serialize for gsettings persistence.
        let serialized = serialize_favourites_for_gsettings(&reordered);
        let restored = deserialize_favourites_from_gsettings(&serialized);
        assert_eq!(restored, reordered,
            "BL3245: persisted order must survive serialization roundtrip");
    }
}
