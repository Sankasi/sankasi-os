//! Sound effects (the Sankasi sound theme's event sounds): the master switch and the volume live in
//! `$XDG_CONFIG_HOME/sankasi/sound-effects.json` (`{"enabled": true, "volume": 0.7}`), the file the toolkit's
//! `sound_theme::play_event` reads. Settings changes it read-modify-write (other keys stay) and plays a short preview tick.

use std::path::PathBuf;

/// The preview sound: the volume tick of the sound theme.
pub const PREVIEW_EVENT: &str = "audio-volume-change";

pub fn path() -> PathBuf {
    let base = crate::tenv::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/root".into())).join(".config"));
    base.join("sankasi").join("sound-effects.json")
}

fn read() -> serde_json::Map<String, serde_json::Value> {
    std::fs::read_to_string(path())
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// (enabled, volume 0..1); defaults on, 0.7.
pub fn load() -> (bool, f32) {
    let m = read();
    let enabled = m.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
    let volume = m.get("volume").and_then(|v| v.as_f64()).map(|v| v as f32).unwrap_or(0.7).clamp(0.0, 1.0);
    (enabled, volume)
}

fn write(mut m: serde_json::Map<String, serde_json::Value>, enabled: bool, volume: f32) -> Result<(), String> {
    m.insert("enabled".into(), serde_json::Value::Bool(enabled));
    m.insert("volume".into(), serde_json::json!((volume.clamp(0.0, 1.0) as f64 * 100.0).round() / 100.0));
    let p = path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&serde_json::Value::Object(m)).map_err(|e| e.to_string())?;
    std::fs::write(&p, text + "\n").map_err(|e| e.to_string())
}

/// Turn the effects on or off; turning them on plays the preview tick.
pub fn set_enabled(on: bool) -> Result<(), String> {
    let (_, v) = load();
    write(read(), on, v)?;
    if on {
        preview();
    }
    Ok(())
}

/// Set the effects volume (0..1) and play the preview tick at it.
pub fn set_volume(v: f32) -> Result<(), String> {
    let (on, _) = load();
    write(read(), on, v)?;
    preview();
    Ok(())
}

fn preview() {
    if !cfg!(test) {
        // the toolkit reads the file just written; it throttles repeats (a drag does not stack ticks)
        sankasi_toolkit::sound_theme::play_event(PREVIEW_EVENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_then_round_trip_keeps_other_keys() {
        assert_eq!(load(), (true, 0.7));
        let p = path();
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "{\"enabled\": true, \"volume\": 0.5, \"theme\": \"Sankasi\"}").unwrap();
        set_enabled(false).unwrap();
        assert_eq!(load(), (false, 0.5));
        set_volume(0.25).unwrap();
        assert_eq!(load(), (false, 0.25));
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v["theme"], "Sankasi", "unknown keys survive");
        assert_eq!(v["enabled"], false);
        set_volume(7.0).unwrap();
        assert_eq!(load().1, 1.0, "clamped");
    }

    #[test]
    fn the_file_is_the_one_the_toolkit_reads() {
        let p = path();
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        set_enabled(false).unwrap();
        set_volume(0.4).unwrap();
        let s = sankasi_toolkit::sound_theme::SoundSettings::load_from(&p).unwrap();
        assert!(!s.enabled);
        assert!((s.volume - 0.4).abs() < 0.001);
    }
}
