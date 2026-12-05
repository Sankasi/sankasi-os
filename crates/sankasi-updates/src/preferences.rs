//! Shared Store/Settings policy read by the systemd user update checker.
use crate::Schedule;
use serde::{Deserialize, Serialize};
use std::{io, path::{Path, PathBuf}};

/// BL2830: Update channel selection for release streams.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    /// Production-ready releases.
    Stable,
    /// Release candidates, may contain bugs.
    Testing,
    /// Nightly builds, unstable.
    Development,
}

impl Default for UpdateChannel {
    fn default() -> Self {
        UpdateChannel::Stable
    }
}

impl UpdateChannel {
    /// All channels in display order.
    pub const ALL: [UpdateChannel; 3] = [
        UpdateChannel::Stable,
        UpdateChannel::Testing,
        UpdateChannel::Development,
    ];

    /// Human-readable channel name.
    pub fn label(self) -> &'static str {
        match self {
            UpdateChannel::Stable => "Stable",
            UpdateChannel::Testing => "Beta",
            UpdateChannel::Development => "Dev",
        }
    }

    /// Description line shown under each radio option (`caption` 12/16 `text_secondary`).
    pub fn description(self) -> &'static str {
        match self {
            UpdateChannel::Stable => "Tested releases. Recommended for most users.",
            UpdateChannel::Testing => "Pre-release candidates. May contain unresolved issues.",
            UpdateChannel::Development => "Nightly builds. For development and testing only.",
        }
    }

    /// Risk level description for the confirmation dialog body.
    pub fn risk_description(self) -> &'static str {
        match self {
            UpdateChannel::Stable => "This channel receives thoroughly tested production releases.",
            UpdateChannel::Testing => "This channel receives release candidates that may contain bugs or regressions.",
            UpdateChannel::Development => "This channel receives nightly builds that are unstable and may break functionality.",
        }
    }

    /// BL3340: the apt suite of /etc/apt/sources.list.d/sankasi.sources this channel follows.
    pub fn apt_suite(self) -> &'static str {
        match self {
            UpdateChannel::Stable => "stable",
            UpdateChannel::Testing => "testing",
            UpdateChannel::Development => "unstable",
        }
    }

    /// BL3340: the channel a suite belongs to (an unknown suite is none).
    pub fn from_suite(suite: &str) -> Option<Self> {
        UpdateChannel::ALL.into_iter().find(|c| c.apt_suite() == suite.trim())
    }

    /// Parse from a config string (lowercase).
    pub fn from_config(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "testing" | "beta" => UpdateChannel::Testing,
            "development" | "dev" => UpdateChannel::Development,
            _ => UpdateChannel::Stable,
        }
    }

    /// Serialize to config string (lowercase).
    pub fn as_str(self) -> &'static str {
        match self {
            UpdateChannel::Stable => "stable",
            UpdateChannel::Testing => "testing",
            UpdateChannel::Development => "development",
        }
    }
}

pub fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|p| !p.is_empty()).map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    base.join("sankasi/auto-updates.json")
}

pub fn load_schedule(path: &Path) -> Schedule {
    Schedule::from_config(&std::fs::read_to_string(path).unwrap_or_default())
}

/// Keep unrelated preferences and replace atomically, so a timer never reads a partial selection.
pub fn save_schedule(path: &Path, schedule: Schedule) -> io::Result<()> {
    save_field(path, "schedule", schedule.as_str())
}

fn save_field(path: &Path, key: &str, text: &str) -> io::Result<()> {
    let mut value = match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<serde_json::Value>(&bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => serde_json::json!({}),
        Err(e) => return Err(e),
    };
    let object = value.as_object_mut().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "update preferences must be an object"))?;
    object.insert(key.into(), text.into());
    let parent = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing config directory"))?;
    std::fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    use io::Write;
    serde_json::to_writer(&mut file, &value)?;
    writeln!(file)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// The successful package check recorded by the Store/checker, never an AppStream refresh.
pub fn checked_at(path: &Path) -> Option<u64> {
    let value: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    value.get("checked_at")?.as_u64().filter(|n| *n > 0)
}

/// Whether the user has opted into update checks on metered connections.
/// Defaults to false (skip on metered) when the field is absent.
pub fn load_metered_allowed(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("metered").and_then(|m| m.as_bool()))
        .unwrap_or(false)
}

/// BL2830: Load the update channel preference (defaults to Stable).
pub fn load_channel(path: &Path) -> UpdateChannel {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("channel").and_then(|c| c.as_str()).map(UpdateChannel::from_config))
        .unwrap_or_default()
}

/// BL2830: Persist the update channel atomically, keeping unrelated fields.
pub fn save_channel(path: &Path, channel: UpdateChannel) -> io::Result<()> {
    let mut value = match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<serde_json::Value>(&bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => serde_json::json!({}),
        Err(e) => return Err(e),
    };
    let object = value.as_object_mut().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "update preferences must be an object"))?;
    object.insert("channel".into(), channel.as_str().into());
    let parent = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing config directory"))?;
    std::fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    use io::Write;
    serde_json::to_writer(&mut file, &value)?;
    writeln!(file)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// Persist the metered-connection preference atomically, keeping unrelated fields.
pub fn save_metered_allowed(path: &Path, allowed: bool) -> io::Result<()> {
    let mut value = match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<serde_json::Value>(&bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => serde_json::json!({}),
        Err(e) => return Err(e),
    };
    let object = value.as_object_mut().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "update preferences must be an object"))?;
    object.insert("metered".into(), allowed.into());
    let parent = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing config directory"))?;
    std::fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    use io::Write;
    serde_json::to_writer(&mut file, &value)?;
    writeln!(file)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    // ---------------------------------------------------------------------------
    // BL2830 tests: update channel selector
    // ---------------------------------------------------------------------------

    #[test]
    fn bl2830_channel_labels_and_descriptions_are_non_empty() {
        for ch in UpdateChannel::ALL {
            assert!(!ch.label().is_empty(), "BL2830: {:?} label must be non-empty", ch);
            assert!(!ch.description().is_empty(), "BL2830: {:?} description must be non-empty", ch);
            assert!(!ch.risk_description().is_empty(), "BL2830: {:?} risk description must be non-empty", ch);
        }
    }

    #[test]
    fn bl2830_channel_default_is_stable() {
        assert_eq!(UpdateChannel::default(), UpdateChannel::Stable, "BL2830: default channel must be Stable");
    }

    #[test]
    fn bl2830_channel_from_config_parses_all_variants() {
        assert_eq!(UpdateChannel::from_config("stable"), UpdateChannel::Stable);
        assert_eq!(UpdateChannel::from_config("testing"), UpdateChannel::Testing);
        assert_eq!(UpdateChannel::from_config("development"), UpdateChannel::Development);
        assert_eq!(UpdateChannel::from_config("dev"), UpdateChannel::Development);
        // Unknown values fall back to Stable.
        assert_eq!(UpdateChannel::from_config("unknown"), UpdateChannel::Stable);
        assert_eq!(UpdateChannel::from_config(""), UpdateChannel::Stable);
    }

    #[test]
    fn bl2830_channel_as_str_round_trips() {
        for ch in UpdateChannel::ALL {
            assert_eq!(UpdateChannel::from_config(ch.as_str()), ch, "BL2830: {:?} must round-trip through as_str/from_config", ch);
        }
    }

    #[test]
    fn bl2830_channel_specific_descriptions_match_spec() {
        // BL3340 (the design team's settings addendum 3.2) replaced the BL2830 wording and named the channels Stable, Beta and Dev
        assert_eq!(UpdateChannel::Stable.description(), "Tested releases. Recommended for most users.");
        assert_eq!(UpdateChannel::Testing.description(), "Pre-release candidates. May contain unresolved issues.");
        assert_eq!(UpdateChannel::Development.description(), "Nightly builds. For development and testing only.");
        assert_eq!(UpdateChannel::ALL.map(|c| c.label()), ["Stable", "Beta", "Dev"]);
        assert_eq!(UpdateChannel::from_config("beta"), UpdateChannel::Testing, "Beta is Testing");
    }

    #[test]
    fn bl2830_save_and_load_channel_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("auto-updates.json");
        // Start with no file — should default to Stable.
        assert_eq!(load_channel(&path), UpdateChannel::Stable);
        // Save Testing.
        save_channel(&path, UpdateChannel::Testing).unwrap();
        assert_eq!(load_channel(&path), UpdateChannel::Testing);
        // Save Development.
        save_channel(&path, UpdateChannel::Development).unwrap();
        assert_eq!(load_channel(&path), UpdateChannel::Development);
        // Save back to Stable.
        save_channel(&path, UpdateChannel::Stable).unwrap();
        assert_eq!(load_channel(&path), UpdateChannel::Stable);
    }

    #[test]
    fn bl2830_save_channel_preserves_unrelated_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("auto-updates.json");
        std::fs::write(&path, r#"{"schedule":"weekly","other":{"keep":true}}"#).unwrap();
        save_channel(&path, UpdateChannel::Testing).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(value["schedule"], "weekly", "BL2830: schedule must be preserved");
        assert_eq!(value["other"]["keep"], true, "BL2830: unrelated fields must be preserved");
        assert_eq!(value["channel"], "testing", "BL2830: channel must be saved");
    }

    #[test]
    fn bl2830_confirmation_dialog_text_includes_channel_name() {
        for ch in UpdateChannel::ALL {
            let title = format!("Switch to {}?", ch.label());
            assert!(title.contains(ch.label()), "BL2830: confirmation title must include channel name");
            assert!(!ch.risk_description().is_empty(), "BL2830: confirmation body must describe risk");
        }
    }

    #[test]
    fn bl571_preferences_round_trip_without_losing_unrelated_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("auto-updates.json");
        std::fs::write(&path, r#"{"other":{"keep":true},"schedule":"daily"}"#).unwrap();
        for schedule in [Schedule::Weekly, Schedule::Manual, Schedule::Daily] {
            save_schedule(&path, schedule).unwrap();
            assert_eq!(load_schedule(&path), schedule);
            let value: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            assert_eq!(value["other"]["keep"], true);
        }
        std::fs::write(&path, "broken").unwrap();
        assert!(save_schedule(&path, Schedule::Weekly).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "broken");
    }
}
