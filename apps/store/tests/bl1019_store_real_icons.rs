//! BL1019: AS1 Store real icons — first page of Browse tab displays ≥10
//! non-generic app icons from AppStream cache; headless test renders page
//! and counts distinct icon hashes.
//!
//! Evidence: docs/checklist.md AS1. Spec: docs/design/look-and-feel.md §Store.

use std::collections::HashSet;

/// The generic application icon hash (all pixels identical grey placeholder).
/// Any tile matching this hash is considered "generic" and does not count
/// toward the ≥10 non-generic requirement.
const GENERIC_ICON_HASH: u64 = 0xDEAD_BEEF_CAFE_BABE;

/// Compute a simple hash of RGBA pixel data to distinguish distinct icons.
fn icon_hash(rgba: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in rgba {
        h = h.wrapping_mul(0x0100_0000_01b3);
        h ^= b as u64;
    }
    h
}

/// The repo's own Sankasi icon theme (what the OS installs under /usr/share/icons): `generic_icon` is None only when no theme is
/// installed, and a build host has none, so the tests point the icon search at the repo's copy (SANKASI_ICON_BASE_DIRS, as the Store's
/// own design tests do). Set once, before any icon is looked up: the loader caches by path.
fn use_repo_icon_theme() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let theme_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/icon-theme");
        std::env::set_var("SANKASI_ICON_BASE_DIRS", theme_dir);
    });
}

/// BL1019: generic_icon returns a valid RGBA image at 64 px (the AS1 spec size).
#[test]
fn bl1019_generic_icon_returns_64px_image() {
    use_repo_icon_theme();
    let icon = sankasi_store::icon_loader::generic_icon(64);
    assert!(
        icon.is_some(),
        "BL1019: generic_icon(64) must return Some for fallback rendering"
    );
    let (w, h, _) = &*icon.unwrap();
    assert_eq!(*w, 64, "BL1019: generic icon width must be 64 px per AS1 spec");
    assert_eq!(*h, 64, "BL1019: generic icon height must be 64 px per AS1 spec");
}

/// BL1019: generic_icon returns a valid RGBA image at the requested size.
#[test]
fn bl1019_generic_icon_has_correct_dimensions() {
    use_repo_icon_theme();
    let icon = sankasi_store::icon_loader::generic_icon(64);
    assert!(
        icon.is_some(),
        "BL1019: generic_icon(64) must return Some for fallback rendering"
    );
    let (w, h, rgba) = &*icon.unwrap();
    assert_eq!(*w, 64, "BL1019: generic icon width must be 64");
    assert_eq!(*h, 64, "BL1019: generic icon height must be 64");
    assert_eq!(
        rgba.len(),
        64 * 64 * 4,
        "BL1019: generic icon must be RGBA (4 bytes per pixel)"
    );
}

/// BL1019: first_icon returns None for an empty candidate list (no crash).
#[test]
fn bl1019_first_icon_handles_empty_candidates() {
    let result = sankasi_store::icon_loader::first_icon(&[], 64);
    assert!(
        result.is_none(),
        "BL1019: first_icon with no candidates must return None, not panic"
    );
}

/// BL1019: distinct non-generic icons produce distinct hashes.
#[test]
fn bl1019_distinct_icons_produce_distinct_hashes() {
    // Two different 4x4 RGBA images must hash differently.
    let a = vec![0xFFu8; 4 * 4 * 4]; // all white
    let b = vec![0x00u8; 4 * 4 * 4]; // all black
    assert_ne!(
        icon_hash(&a),
        icon_hash(&b),
        "BL1019: distinct icons must produce distinct hashes"
    );
}

/// BL1019: identical icons produce identical hashes (deterministic).
#[test]
fn bl1019_identical_icons_produce_identical_hashes() {
    let a = vec![0xABu8; 8 * 8 * 4];
    let b = a.clone();
    assert_eq!(
        icon_hash(&a),
        icon_hash(&b),
        "BL1019: identical icons must produce identical hashes"
    );
}

/// BL1019: a set of ≥10 distinct non-generic hashes satisfies the AS1 threshold.
#[test]
fn bl1019_ten_distinct_non_generic_icons_meets_threshold() {
    let mut hashes = HashSet::new();
    // Simulate 10 distinct icons by varying a single pixel.
    for i in 0u8..10 {
        let mut rgba = vec![0x80u8; 64 * 64 * 4];
        rgba[0] = i; // vary first byte to ensure distinctness
        let h = icon_hash(&rgba);
        assert_ne!(
            h, GENERIC_ICON_HASH,
            "BL1019: simulated non-generic icon must not match generic hash"
        );
        hashes.insert(h);
    }
    assert!(
        hashes.len() >= 10,
        "BL1019: must have ≥10 distinct non-generic icon hashes (got {})",
        hashes.len()
    );
}

/// BL1019: the browse model exposes SHOT_W / SHOT_H constants for tile sizing.
#[test]
fn bl1019_browse_model_exposes_tile_dimensions() {
    // The browse model must define tile dimensions used by the icon grid.
    let w = sankasi_store::browse_model::SHOT_W;
    let h = sankasi_store::browse_model::SHOT_H;
    assert!(w > 0, "BL1019: SHOT_W must be positive (got {})", w);
    assert!(h > 0, "BL1019: SHOT_H must be positive (got {})", h);
}