//! BL1522: Sankasi colour icon theme lint.
//!
//! Every first-party Sankasi app must ship:
//! - A full-colour SVG in scalable/apps/<app-id>.svg
//! - A symbolic SVG in scalable/apps/<app-id>-symbolic.svg
//! - Raster PNGs at 16, 22, 24, 32, 48, 64, 128, 256, 512 px in
//!   <size>x<size>/apps/<app-id>.png
//!
//! Third-party apps are not checked (they keep their own hicolor icons).
//! The .desktop Icon= key must resolve to a coloured (not -symbolic) icon.

use std::path::Path;

/// First-party app IDs extracted from shipped .desktop files.
const FIRST_PARTY_APPS: &[&str] = &[
    "sankasi-files",
    "sankasi-terminal",
    "sankasi-settings",
    "sankasi-store",
    "sankasi-welcome",
    "sankasi-installer",
    "sankasi-text",
    "sankasi-notifications",
];

/// Required raster sizes per the freedesktop icon theme spec and BL1522.
const REQUIRED_PNG_SIZES: &[u32] = &[16, 22, 24, 32, 48, 64, 128, 256, 512];

fn theme_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../design/icon-theme/Sankasi")
}

#[test]
fn bl1522_every_first_party_app_has_scalable_colour_and_symbolic_svgs() {
    let root = theme_root();
    let mut missing: Vec<String> = Vec::new();

    for app in FIRST_PARTY_APPS {
        let colour = root.join("scalable/apps").join(format!("{app}.svg"));
        let symbolic = root.join("scalable/apps").join(format!("{app}-symbolic.svg"));

        if !colour.is_file() {
            missing.push(format!("{app}: missing scalable/apps/{app}.svg (colour)"));
        }
        if !symbolic.is_file() {
            missing.push(format!("{app}: missing scalable/apps/{app}-symbolic.svg"));
        }
    }

    assert!(
        missing.is_empty(),
        "BL1522: missing scalable icons:\n{}",
        missing.join("\n")
    );
}

#[test]
fn bl1522_every_first_party_app_has_pngs_at_all_required_sizes() {
    let root = theme_root();
    let mut missing: Vec<String> = Vec::new();

    for app in FIRST_PARTY_APPS {
        for &size in REQUIRED_PNG_SIZES {
            let png = root
                .join(format!("{size}x{size}/apps"))
                .join(format!("{app}.png"));
            if !png.is_file() {
                missing.push(format!(
                    "{app}: missing {size}x{size}/apps/{app}.png"
                ));
            }
        }
    }

    assert!(
        missing.is_empty(),
        "BL1522: missing raster PNGs:\n{}",
        missing.join("\n")
    );
}

#[test]
fn bl1522_index_theme_inherits_hicolor_then_adwaita() {
    let root = theme_root();
    let content = std::fs::read_to_string(root.join("index.theme"))
        .expect("BL1522: index.theme must exist");

    let inherits_line = content
        .lines()
        .find(|l| l.starts_with("Inherits="))
        .expect("BL1522: index.theme must have an Inherits= line");

    assert_eq!(
        inherits_line, "Inherits=hicolor,Adwaita",
        "BL1522: Inherits must be exactly hicolor,Adwaita"
    );
}

#[test]
fn bl1522_index_theme_declares_all_required_size_directories() {
    let root = theme_root();
    let content = std::fs::read_to_string(root.join("index.theme"))
        .expect("BL1522: index.theme must exist");

    let dirs_line = content
        .lines()
        .find(|l| l.starts_with("Directories="))
        .expect("BL1522: index.theme must have a Directories= line");

    let declared: Vec<&str> = dirs_line
        .trim_start_matches("Directories=")
        .split(',')
        .collect();

    let mut missing: Vec<String> = Vec::new();
    for &size in REQUIRED_PNG_SIZES {
        let expected = format!("{size}x{size}/apps");
        if !declared.contains(&expected.as_str()) {
            missing.push(expected);
        }
    }

    assert!(
        missing.is_empty(),
        "BL1522: index.theme Directories= missing size directories:\n{}",
        missing.join("\n")
    );
}

#[test]
fn bl1522_colour_svgs_are_not_symbolic_monochrome() {
    let root = theme_root();
    let mut problems: Vec<String> = Vec::new();

    for app in FIRST_PARTY_APPS {
        let colour_path = root.join("scalable/apps").join(format!("{app}.svg"));
        if !colour_path.is_file() {
            continue; // caught by the other test
        }
        let svg = std::fs::read_to_string(&colour_path).unwrap();

        // A colour icon should contain at least one non-currentColor fill or
        // stroke (i.e., actual colour values). Symbolic icons use only
        // currentColor; colour icons use hex/named colours or gradient refs.
        let has_real_colour = svg.contains("#")
            || svg.contains("rgb(")
            || svg.contains("url(#");

        if !has_real_colour {
            problems.push(format!(
                "{app}: scalable/apps/{app}.svg appears monochrome \
                 (no colour values found)"
            ));
        }
    }

    assert!(
        problems.is_empty(),
        "BL1522: colour icons that look symbolic:\n{}",
        problems.join("\n")
    );
}