//! BL2941: Every preinstalled app has a themed icon — all .desktop files in the repo
//! reference an Icon= key that resolves to an SVG in the Sankasi icon theme.
//! No generic gear or missing-icon glyph allowed in launcher or dock.
//! Test: enumerate sankasi-*.desktop files, resolve Icon= against scalable/ directory,
//! assert 100% hit rate; fail on any fallback.

use std::path::Path;

/// Collect all sankasi-*.desktop files from the workspace.
fn desktop_files() -> Vec<std::path::PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
    let mut files = Vec::new();
    for dir in &["apps", "image", "crates"] {
        let base = root.join(dir);
        if !base.exists() {
            continue;
        }
        for entry in walkdir::WalkDir::new(&base).max_depth(2).into_iter().filter_map(|e| e.ok()) {
            if let Some(name) = entry.file_name().to_str() {
                if name.starts_with("sankasi-") && name.ends_with(".desktop") {
                    files.push(entry.into_path());
                }
            }
        }
    }
    files
}

/// Extract the Icon= value from a .desktop file.
fn icon_key(path: &Path) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    for line in content.lines() {
        if let Some(val) = line.strip_prefix("Icon=") {
            return Some(val.trim().to_string());
        }
    }
    None
}

/// Check whether an icon name resolves to an SVG in the Sankasi scalable directory.
fn icon_exists_in_theme(icon_name: &str) -> bool {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let scalable = root.join("Sankasi").join("scalable");
    // Search recursively for <icon_name>.svg
    for entry in walkdir::WalkDir::new(&scalable).into_iter().filter_map(|e| e.ok()) {
        if let Some(name) = entry.file_name().to_str() {
            if name == format!("{}.svg", icon_name) {
                return true;
            }
        }
    }
    false
}

/// BL2941: every preinstalled .desktop file has an Icon= key that resolves in the Sankasi theme.
#[test]
fn bl2941_all_preinstalled_apps_have_themed_icons() {
    let desktops = desktop_files();
    assert!(!desktops.is_empty(), "BL2941: must find at least one sankasi-*.desktop file");

    let mut missing = Vec::new();
    for path in &desktops {
        let icon = icon_key(path).unwrap_or_else(|| {
            missing.push(format!("{}: no Icon= key", path.display()));
            return String::new();
        });
        if icon.is_empty() {
            continue;
        }
        if !icon_exists_in_theme(&icon) {
            missing.push(format!("{}: Icon={} not found in Sankasi theme", path.display(), icon));
        }
    }

    assert!(
        missing.is_empty(),
        "BL2941: {} app(s) missing themed icons:\n{}",
        missing.len(),
        missing.join("\n")
    );
}

/// BL2941: no .desktop file uses a generic fallback icon name.
#[test]
fn bl2941_no_generic_fallback_icons() {
    let forbidden = ["application-x-executable", "exec", "generic", "missing-image", "gtk-missing"];
    let desktops = desktop_files();

    for path in &desktops {
        if let Some(icon) = icon_key(path) {
            assert!(
                !forbidden.contains(&icon.as_str()),
                "BL2941: {} uses forbidden generic icon '{}'",
                path.display(),
                icon
            );
        }
    }
}

/// BL2941: at least 16 preinstalled apps ship desktop files (coverage sanity check).
#[test]
fn bl2941_minimum_preinstalled_app_count() {
    let desktops = desktop_files();
    assert!(
        desktops.len() >= 16,
        "BL2941: expected at least 16 preinstalled apps, found {}",
        desktops.len()
    );
}