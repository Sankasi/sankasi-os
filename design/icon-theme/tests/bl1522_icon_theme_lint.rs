//! BL1522 (design, P1): Sankasi colour icon theme lint.
//!
//! Contract:
//!   - index.theme declares Inherits=hicolor,Adwaita so third-party apps
//!     fall through to the system theme.
//!   - Every first-party app (Files, Terminal, Settings, Store, Browser,
//!     Mail, Calendar, Docs, Sheets, Code, Welcome, Installer) ships a
//!     colour icon AND a symbolic counterpart in scalable/apps.
//!   - Each first-party app also ships 16x16 and 24x24 raster variants
//!     of the colour icon for panels and small UI contexts.
//!
//! This test reads the theme directory from the source tree so it runs
//! without installing the theme.

use std::path::Path;

/// First-party apps that must have icons per BL1522.
const FIRST_PARTY_APPS: &[&str] = &[
    "files", "terminal", "settings", "store", "browser",
    "mail", "calendar", "docs", "sheets", "code",
    "welcome", "installer",
];

/// The icon theme root: Sankasi/ sits next to this crate's Cargo.toml.
fn theme_root() -> std::path::PathBuf {
    let manifest = env!("CARGO_MANIFEST_DIR");
    Path::new(manifest).join("Sankasi")
}

// ---------------------------------------------------------------------------
// index.theme contract
// ---------------------------------------------------------------------------

#[test]
fn bl1522_index_theme_inherits_hicolor_adwaita() {
    let index = theme_root().join("index.theme");
    let content = std::fs::read_to_string(&index)
        .unwrap_or_else(|e| panic!("BL1522: cannot read {}: {}", index.display(), e));

    // Must contain exactly Inherits=hicolor,Adwaita (order matters for fallback).
    assert!(
        content.lines().any(|l| l.trim() == "Inherits=hicolor,Adwaita"),
        "BL1522: index.theme must declare Inherits=hicolor,Adwaita for third-party fallback"
    );
}

#[test]
fn bl1522_index_theme_name_is_sankasi() {
    let index = theme_root().join("index.theme");
    let content = std::fs::read_to_string(&index)
        .unwrap_or_else(|e| panic!("BL1522: cannot read {}: {}", index.display(), e));

    assert!(
        content.lines().any(|l| l.trim() == "Name=Sankasi"),
        "BL1522: index.theme must declare Name=Sankasi"
    );
}

// ---------------------------------------------------------------------------
// Per-app icon coverage
// ---------------------------------------------------------------------------

#[test]
fn bl1522_every_first_party_app_has_scalable_colour_icon() {
    let apps_dir = theme_root().join("scalable/apps");
    for app in FIRST_PARTY_APPS {
        let icon = apps_dir.join(format!("sankasi-{}.svg", app));
        assert!(
            icon.exists(),
            "BL1522: missing scalable colour icon for '{}': {}",
            app, icon.display()
        );
        // Colour icons must not be named *-symbolic* or *-symbolic-symbolic*.
        let name = icon.file_name().unwrap().to_str().unwrap();
        assert!(
            !name.contains("symbolic"),
            "BL1522: '{}' scalable icon must be a colour variant, not symbolic: {}",
            app, name
        );
    }
}

#[test]
fn bl1522_every_first_party_app_has_symbolic_icon() {
    let apps_dir = theme_root().join("scalable/apps");
    for app in FIRST_PARTY_APPS {
        // Accept either sankasi-{app}-symbolic.svg or sankasi-{app}-symbolic-symbolic.svg
        let sym = apps_dir.join(format!("sankasi-{}-symbolic.svg", app));
        let sym2 = apps_dir.join(format!("sankasi-{}-symbolic-symbolic.svg", app));
        assert!(
            sym.exists() || sym2.exists(),
            "BL1522: missing symbolic icon for '{}': checked {} and {}",
            app, sym.display(), sym2.display()
        );
    }
}

#[test]
fn bl1522_every_first_party_app_has_16x16_colour_icon() {
    let apps_dir = theme_root().join("16x16/apps");
    for app in FIRST_PARTY_APPS {
        let icon = apps_dir.join(format!("sankasi-{}.svg", app));
        assert!(
            icon.exists(),
            "BL1522: missing 16x16 colour icon for '{}': {}",
            app, icon.display()
        );
    }
}

#[test]
fn bl1522_every_first_party_app_has_24x24_colour_icon() {
    let apps_dir = theme_root().join("24x24/apps");
    for app in FIRST_PARTY_APPS {
        let icon = apps_dir.join(format!("sankasi-{}.svg", app));
        assert!(
            icon.exists(),
            "BL1522: missing 24x24 colour icon for '{}': {}",
            app, icon.display()
        );
    }
}

// ---------------------------------------------------------------------------
// Consistency: colour and symbolic counts match
// ---------------------------------------------------------------------------

#[test]
fn bl1522_colour_and_symbolic_counts_match_for_first_party_apps() {
    let apps_dir = theme_root().join("scalable/apps");
    let mut colour_count = 0usize;
    let mut symbolic_count = 0usize;

    for app in FIRST_PARTY_APPS {
        let colour = apps_dir.join(format!("sankasi-{}.svg", app));
        if colour.exists() {
            colour_count += 1;
        }
        let sym = apps_dir.join(format!("sankasi-{}-symbolic.svg", app));
        let sym2 = apps_dir.join(format!("sankasi-{}-symbolic-symbolic.svg", app));
        if sym.exists() || sym2.exists() {
            symbolic_count += 1;
        }
    }

    assert_eq!(
        colour_count, symbolic_count,
        "BL1522: first-party app colour count ({}) must equal symbolic count ({})",
        colour_count, symbolic_count
    );
    assert_eq!(
        colour_count,
        FIRST_PARTY_APPS.len(),
        "BL1522: expected {} first-party apps with icons, found {}",
        FIRST_PARTY_APPS.len(),
        colour_count
    );
}

// ---------------------------------------------------------------------------
// SVG well-formedness: each icon is valid XML with an svg root
// ---------------------------------------------------------------------------

#[test]
fn bl1522_scalable_icons_are_valid_svg() {
    let apps_dir = theme_root().join("scalable/apps");
    for app in FIRST_PARTY_APPS {
        let icon = apps_dir.join(format!("sankasi-{}.svg", app));
        let content = std::fs::read_to_string(&icon)
            .unwrap_or_else(|e| panic!("BL1522: cannot read {}: {}", icon.display(), e));
        assert!(
            content.contains("<svg") && content.contains("</svg>"),
            "BL1522: '{}' scalable icon must be valid SVG with <svg> root element",
            app
        );
    }
}

#[test]
fn bl1522_symbolic_icons_are_valid_svg() {
    let apps_dir = theme_root().join("scalable/apps");
    for app in FIRST_PARTY_APPS {
        let sym = apps_dir.join(format!("sankasi-{}-symbolic.svg", app));
        let sym2 = apps_dir.join(format!("sankasi-{}-symbolic-symbolic.svg", app));
        let path = if sym.exists() { &sym } else { &sym2 };
        let content = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("BL1522: cannot read {}: {}", path.display(), e));
        assert!(
            content.contains("<svg") && content.contains("</svg>"),
            "BL1522: '{}' symbolic icon must be valid SVG with <svg> root element",
            app
        );
    }
}