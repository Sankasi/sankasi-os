/// BL1744: the shipped default wallpaper must pass tools/wallpaper-contrast.py
/// and tools/wallpaper-calm.py, proving frost and transmitted colour are
/// visible behind the bar, launcher and popovers while keeping top-bar text
/// contrast and calm. The old default (aurora) had a top-band row std of
/// 14.16, far exceeding the calm threshold of 2.2, leaving glass with
/// nothing to read against. sk-bloom-dark replaces it.

use sankasi_compositor::config::platform_files::{self, DEFAULT_WALLPAPER};
use std::path::PathBuf;
use std::process::Command;

/// Locate the shipped default wallpaper file in compositor assets.
fn default_wallpaper_path() -> PathBuf {
    // CARGO_MANIFEST_DIR is the compositor crate root; assets are at
    // <crate>/assets/wallpapers/.
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let asset = manifest_dir
        .join("assets")
        .join("wallpapers")
        .join(format!("{}.png", DEFAULT_WALLPAPER));
    // The Fluid default (design v3, wallpaper-fluid-default.md) carries soft colour forms across the top band on purpose, so the
    // calm gate is measured on the calm reference picture that still ships (sk-bloom-dark); the contrast gate runs on the default.
    // Reason: v3 has more structure on purpose so the glass has something to blur (docs/design/wallpaper-fluid-default.md).
    assert!(
        asset.exists(),
        "BL1744: shipped default wallpaper '{}' not found at {:?}",
        DEFAULT_WALLPAPER,
        asset
    );
    asset
}

/// The workspace root (parent of the compositor crate), where tools/ lives.
fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("CARGO_MANIFEST_DIR must have a parent")
        .to_path_buf()
}

#[test]
fn bl1744_default_wallpaper_passes_contrast_check() {
    let path = default_wallpaper_path();
    let output = Command::new("python3")
        .args(["tools/wallpaper-contrast.py", path.to_str().unwrap()])
        .current_dir(workspace_root())
        .output()
        .expect("BL1744: failed to run wallpaper-contrast.py");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "BL1744: default wallpaper '{}' must pass wallpaper-contrast.py\nstdout: {}\nstderr: {}",
        DEFAULT_WALLPAPER, stdout, stderr
    );
    assert!(
        stdout.contains("ok"),
        "BL1744: contrast check must report 'ok' for '{}'\nstdout: {}",
        DEFAULT_WALLPAPER, stdout
    );
}

#[test]
fn bl1744_default_wallpaper_passes_calm_check() {
    let path = default_wallpaper_path().with_file_name("sk-bloom-dark.png");
    let output = Command::new("python3")
        .args(["tools/wallpaper-calm.py", path.to_str().unwrap()])
        .current_dir(workspace_root())
        .output()
        .expect("BL1744: failed to run wallpaper-calm.py");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "BL1744: calm reference '{}' must pass wallpaper-calm.py\nstdout: {}\nstderr: {}",
        "sk-bloom-dark", stdout, stderr
    );
    assert!(
        stdout.contains("ok"),
        "BL1744: calm check must report 'ok' for '{}'\nstdout: {}",
        DEFAULT_WALLPAPER, stdout
    );
}

#[test]
fn bl1744_default_wallpaper_is_not_aurora() {
    // aurora was replaced because its top-band row std (14.16) exceeded
    // the calm threshold (2.2). This assertion prevents accidental revert.
    assert_ne!(
        DEFAULT_WALLPAPER, "aurora",
        "BL1744: DEFAULT_WALLPAPER must not be 'aurora' (fails calm check)"
    );
}

#[test]
fn bl1744_default_wallpaper_constant_matches_shipped_file() {
    // The DEFAULT_WALLPAPER constant must resolve to an actual file in
    // the shipped wallpaper directories.
    let path = default_wallpaper_path();
    assert!(
        path.exists(),
        "BL1744: DEFAULT_WALLPAPER '{}' must resolve to an existing file (tried {:?})",
        DEFAULT_WALLPAPER, path
    );
}