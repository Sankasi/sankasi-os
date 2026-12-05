//! Every legacy (pre-rename) name Sankasi OS still recognises, in one place.
//!
//! Sankasi OS was developed under an earlier name, and machines installed before the rename keep that name in their
//! environment, folders and saved settings. These names are read only to carry such machines over; nothing new is
//! written under them. Each constant says where it is used. They can go once upgrades from pre-rename installs are no
//! longer supported. See CHANGELOG.md, "Rename to Sankasi".

/// Environment variables: `SANKASI_X` is read first and this prefix (`<prefix>X`) as the fallback (`crate::var`).
pub const ENV_PREFIX: &str = "CIYORA_";
/// The wallpaper override's legacy name; tests clear it so a value in the caller's environment cannot leak in.
pub const WALLPAPER_ENV: &str = "CIYORA_WALLPAPER";
/// The folder name under `~/.config`, `~/.local/share`, `~/.local/state`, `~/.cache`, `/etc` and `/var/lib` that is moved
/// to `sankasi` on the first start after the upgrade (`crate::migrate`, the sankasi-desktop postinst).
pub const DIR: &str = "ciyora";
/// App id prefixes rewritten to `org.sankasi.` in saved settings (`crate::migrate::ids`) and still accepted where apps
/// are matched by id (top bar pins).
pub const APP_ID_PREFIXES: &[&str] = &["com.ciyora.sankasi.", "com.ciyora.", "org.ciyora."];
/// Theme ids rewritten in saved settings (`crate::migrate::ids`).
pub const THEME_IDS: &[(&str, &str)] = &[("ciyora-silver", "sankasi-silver"), ("ciyora-graphite", "sankasi-graphite")];
/// The compositor binary's old name: sankasi-desktop installs it as a symlink to sankasi-compositor.
pub const COMPOSITOR_BINARY: &str = "ciyora-compositor";
/// Cursor theme names a saved setting may still hold; they follow the light/dark appearance (compositor seat::themed).
pub const CURSOR_THEMES: &[&str] = &["ciyora-light", "ciyora-dark"];
/// The consent log's record type before the rename: records already on disk keep it and are still read
/// (permissions consent); new records are `sankasi.consent.decision.v1`.
pub const CONSENT_RECORD_TYPE: &str = "ciyora.consent.decision.v1";
/// The old engine shell's app id, still skipped when choosing a window to focus (compositor input).
pub const SHELL_APP_ID: &str = "ciyora.shell";
/// The prefix of desktop-file stems and package names from before the rename, still mapped or grouped with the
/// sankasi ones (compositor platform_client, Store and update checker).
pub const NAME_PREFIX: &str = "ciyora-";
/// The assistant's settings keys in `desktop.json` before it was called Ask Sankasi, with their current names. They are
/// renamed on the first start after the upgrade (`crate::migrate::assistant`); the assistant service still reads the old
/// key if the file was not migrated yet.
pub const ASSISTANT_SETTING_KEYS: &[(&str, &str)] = &[
    ("ask_ciya_enabled", "ask_sankasi_enabled"),
    ("ask_ciya_backend", "ask_sankasi_backend"),
    ("ask_ciya_allow_network", "ask_sankasi_allow_network"),
];
/// The assistant name a saved theme may still hold (`brand.assistantName`); it is read as the current default name.
pub const ASSISTANT_NAME: &str = "Hey Ciya";
/// The assistant service's first settings file (from before Settings had the switch): read once into desktop.json and
/// removed (sankasi-assistant `FileSettings`).
pub const ASSISTANT_FIRST_FILE: &str = "ask-ciya.json";

/// `<legacy prefix><suffix>`, e.g. `env_name("GPU")` for the fallback of `SANKASI_GPU`.
pub fn env_name(suffix: &str) -> String {
    format!("{ENV_PREFIX}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_legacy_names_are_the_ones_the_migrations_use() {
        assert_eq!(crate::LEGACY_PREFIX, ENV_PREFIX);
        assert_eq!(crate::migrate::LEGACY_DIR, DIR);
        assert_eq!(env_name("WALLPAPER"), WALLPAPER_ENV);
        for p in APP_ID_PREFIXES {
            assert!(crate::migrate::ids::ID_RENAMES.iter().any(|(old, _)| old == p), "{p} is migrated");
        }
        for (old, new) in THEME_IDS {
            assert!(crate::migrate::ids::ID_RENAMES.contains(&(*old, *new)), "{old} is migrated");
        }
    }
}
