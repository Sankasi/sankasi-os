//! BL2274 (settings/tests, P2): Real Appearance through the settings portal — switching Dark and
//! Light in Appearance changes the gsettings colour-scheme value that a real GTK or Qt client reads,
//! and the change propagates without restart. A session test records the colour-scheme value before
//! and after each switch via real `gsettings get`, asserts both values differ and match the expected
//! scheme, and asserts the change completes within one second of the apply command returning.
//!
//! All assertions run in a single sequential test to avoid races on the shared gsettings key.
//!
//! BL2449: the test runs against its own HOME and XDG_CONFIG_HOME and the gsettings keyfile backend, so it changes nothing of the
//! build host user's: it used to leave `theme_mode: light` in the real ~/.config/sankasi/desktop.json (and the real colour
//! scheme), which every real-bar test of any later run then wore.

use std::process::Command;
use std::time::{Duration, Instant};

/// The test's own home: the settings binary, `gsettings` and the keyfile backend all live under it.
fn home() -> &'static std::path::Path {
    static HOME: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    HOME.get_or_init(|| tempfile::tempdir().expect("a private home")).path()
}

/// Point a command at that home: nothing of the real user's config or colour scheme is read or written.
fn private(cmd: &mut Command) -> &mut Command {
    cmd.env("HOME", home())
        .env("XDG_CONFIG_HOME", home().join(".config"))
        .env("XDG_DATA_HOME", home().join(".local/share"))
        .env("GSETTINGS_BACKEND", "keyfile")
}

/// Read the current gsettings colour-scheme value (strips surrounding quotes).
fn colour_scheme() -> String {
    let mut cmd = Command::new("gsettings");
    private(&mut cmd).args(["get", "org.gnome.desktop.interface", "color-scheme"]);
    let out = cmd
        .output()
        .expect("gsettings must be available");
    assert!(out.status.success(), "gsettings get failed: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().trim_matches('\'').to_string()
}

/// The built sankasi-settings binary in the cargo target directory.
fn settings_bin() -> std::path::PathBuf {
    // CARGO_TARGET_DIR may be set to a shared target dir outside the worktree.
    if let Ok(dir) = std::env::var("CARGO_TARGET_DIR") {
        return std::path::PathBuf::from(dir).join("debug").join("sankasi-settings");
    }
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest.parent().and_then(|p| p.parent()).unwrap_or(manifest);
    workspace_root.join("target").join("debug").join("sankasi-settings")
}

/// Apply a theme mode via the real sankasi-settings CLI and return how long it took.
fn apply_theme(mode: &str) -> Duration {
    let bin = settings_bin();
    assert!(bin.exists(), "sankasi-settings binary must be built at {:?}", bin);
    let start = Instant::now();
    let mut cmd = Command::new(&bin);
    let status = private(&mut cmd)
        .args(["--apply", &format!("theme:{mode}")])
        .status()
        .expect("sankasi-settings --apply must be available");
    assert!(status.success(), "sankasi-settings --apply theme:{mode} failed with status {status}");
    start.elapsed()
}

#[test]
fn bl2274_appearance_switches_propagate_colour_scheme_within_one_second() {
    // Phase 1: dark switch
    let elapsed_dark = apply_theme("dark");
    let dark = colour_scheme();
    assert_eq!(dark, "prefer-dark", "dark mode must set gsettings color-scheme to prefer-dark");
    assert!(elapsed_dark < Duration::from_secs(1), "dark switch must complete within 1 s, took {:?}", elapsed_dark);

    // Phase 2: light switch (must differ from dark)
    let elapsed_light = apply_theme("light");
    let light = colour_scheme();
    assert_eq!(light, "prefer-light", "light mode must set gsettings color-scheme to prefer-light");
    assert_ne!(dark, light, "colour-scheme must change after switching from dark to light");
    assert!(elapsed_light < Duration::from_secs(1), "light switch must complete within 1 s, took {:?}", elapsed_light);

    // Phase 3: auto switch (must differ from light)
    let elapsed_auto = apply_theme("auto");
    let auto = colour_scheme();
    assert_eq!(auto, "default", "auto mode must set gsettings color-scheme to default");
    assert_ne!(light, auto, "colour-scheme must change after switching from light to auto");
    assert!(elapsed_auto < Duration::from_secs(1), "auto switch must complete within 1 s, took {:?}", elapsed_auto);

    // Phase 4: round-trip back to dark then light again
    let _ = apply_theme("dark");
    let dark_again = colour_scheme();
    assert_eq!(dark_again, "prefer-dark", "round-trip back to dark must restore prefer-dark");
    assert_ne!(auto, dark_again, "switching from auto to dark must change the scheme");

    let _ = apply_theme("light");
    let light_again = colour_scheme();
    assert_eq!(light_again, "prefer-light", "round-trip back to light must restore prefer-light");
    assert_ne!(dark_again, light_again, "switching from dark to light must change the scheme again");
}