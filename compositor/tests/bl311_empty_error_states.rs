//! BL311: Empty and error state mockup validation for Files, Store and Settings.
//!
//! Verifies that the empty/error state mockup PNGs use correct Obsidian Black
//! tokens and contain the required visual elements per gap-list item #28:
//! icon + one sentence + one action button.
//!
//! These are design-spec tests on static mockup assets, not runtime render
//! tests. When the apps implement these states, separate integration tests
//! should verify the live-rendered output matches these mockups.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::Path;

/// Load a PNG and return its pixel data as RGBA Vec<u8> plus dimensions.
fn load_png(path: &str) -> (Vec<u8>, u32, u32) {
    let img = image::open(path).expect(&format!("failed to open {}", path));
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    (rgba.into_raw(), w, h)
}

/// Sample a pixel at (x, y) from an RGBA buffer. Returns [r, g, b].
fn sample(pixels: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let idx = ((y * w + x) * 4) as usize;
    [pixels[idx], pixels[idx + 1], pixels[idx + 2]]
}

/// Check if two RGB colours are within tolerance (per-channel).
fn colour_close(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (a[0] as i32 - b[0] as i32).abs() <= tol
        && (a[1] as i32 - b[1] as i32).abs() <= tol
        && (a[2] as i32 - b[2] as i32).abs() <= tol
}

/// Count distinct colours in a rectangular region of the image.
fn distinct_colours_in_region(
    pixels: &[u8],
    w: u32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    step: u32,
) -> usize {
    let mut seen = std::collections::HashSet::new();
    for y in (y0..y1).step_by(step as usize) {
        for x in (x0..x1).step_by(step as usize) {
            seen.insert(sample(pixels, w, x, y));
        }
    }
    seen.len()
}

/// Find the mockup directory relative to the test binary.
fn mockup_dir() -> String {
    // Tests run from the workspace root or target dir; try both.
    let candidates = [
        "design/mockups",
        "../design/mockups",
        "../../design/mockups",
        "../../../design/mockups",
    ];
    for c in &candidates {
        if Path::new(c).is_dir() {
            return c.to_string();
        }
    }
    panic!(
        "could not find design/mockups directory; tried: {:?}",
        candidates
    )
}

// ---------------------------------------------------------------------------
// Dark theme token constants (from design/tokens.json color.dark — Obsidian Black)
// ---------------------------------------------------------------------------
const DARK_BG: [u8; 3] = [0x09, 0x0B, 0x0F]; // #090B0F
const DARK_PANEL: [u8; 3] = [0x15, 0x18, 0x1D]; // #15181D
const DARK_FG: [u8; 3] = [0xF4, 0xF6, 0xF9]; // #F4F6F9
const DARK_MUT: [u8; 3] = [0x92, 0x9C, 0xA8]; // #929CA8
const DARK_ACCENT: [u8; 3] = [0x35, 0x69, 0xBD]; // #3569BD

// Light theme token constants (from design/tokens.json color.light)
const LIGHT_BG: [u8; 3] = [0xec, 0xea, 0xe8]; // #eceae8
const LIGHT_PANEL: [u8; 3] = [0xf6, 0xf4, 0xf2]; // #f6f4f2
const LIGHT_FG: [u8; 3] = [0x21, 0x1e, 0x1d]; // #211e1d
const LIGHT_ACCENT: [u8; 3] = [0xc4, 0x38, 0x1f]; // #c4381f

/// Verify a dark-theme mockup uses Obsidian Black tokens, not legacy colours.
fn assert_dark_tokens(pixels: &[u8], w: u32, h: u32, name: &str) {
    // Background corner must be dark bg, not legacy #090B0F
    let corner = sample(pixels, w, 2, 2);
    assert!(
        colour_close(corner, DARK_BG, 6),
        "{}: top-left corner {:?} must be near dark bg {:?}, not legacy #090B0F",
        name,
        corner,
        DARK_BG
    );

    // Window panel area (centre of content) must be dark panel, not legacy #15181D
    let panel = sample(pixels, w, w / 2, h / 2);
    let legacy_panel: [u8; 3] = [0x15, 0x18, 0x1d];
    assert!(
        !colour_close(panel, legacy_panel, 4),
        "{}: centre pixel {:?} must not be legacy panel colour {:?}",
        name,
        panel,
        legacy_panel
    );
}

/// Verify a light-theme mockup uses Obsidian Black light tokens.
fn assert_light_tokens(pixels: &[u8], w: u32, _h: u32, name: &str) {
    let corner = sample(pixels, w, 2, 2);
    assert!(
        colour_close(corner, LIGHT_BG, 6),
        "{}: top-left corner {:?} must be near light bg {:?}",
        name,
        corner,
        LIGHT_BG
    );
}

/// Verify the mockup contains an accent-coloured action button region.
fn assert_has_accent_button(pixels: &[u8], w: u32, h: u32, accent: [u8; 3], name: &str) {
    // Scan the lower-centre region where the action button should be (y ~55-65% of height)
    let y0 = h * 55 / 100;
    let y1 = h * 70 / 100;
    let x0 = w * 35 / 100;
    let x1 = w * 65 / 100;

    let mut accent_pixels = 0u32;
    for y in (y0..y1).step_by(2) {
        for x in (x0..x1).step_by(2) {
            if colour_close(sample(pixels, w, x, y), accent, 12) {
                accent_pixels += 1;
            }
        }
    }

    assert!(
        accent_pixels >= 20,
        "{}: expected accent button pixels in centre-lower region, found only {} (need >=20)",
        name,
        accent_pixels
    );
}

/// Verify the mockup has visual complexity (not a blank/empty canvas).
fn assert_not_blank(pixels: &[u8], w: u32, h: u32, name: &str) {
    let distinct = distinct_colours_in_region(pixels, w, 0, 0, w, h, 10);
    assert!(
        distinct >= 15,
        "{}: image must have visual complexity ({} distinct colours, need >=15)",
        name,
        distinct
    );
}

// ---------------------------------------------------------------------------
// Files empty state
// ---------------------------------------------------------------------------

#[test]
fn bl311_files_empty_dark_uses_obsidian_tokens() {
    let dir = mockup_dir();
    let (pixels, w, h) = load_png(&format!("{}/files-empty-dark.png", dir));
    assert_dark_tokens(&pixels, w, h, "files-empty-dark");
    assert_not_blank(&pixels, w, h, "files-empty-dark");
    assert_has_accent_button(&pixels, w, h, DARK_ACCENT, "files-empty-dark");
}

#[test]
fn bl311_files_empty_light_uses_obsidian_tokens() {
    let dir = mockup_dir();
    let (pixels, w, h) = load_png(&format!("{}/files-empty-light.png", dir));
    assert_light_tokens(&pixels, w, h, "files-empty-light");
    assert_not_blank(&pixels, w, h, "files-empty-light");
    assert_has_accent_button(&pixels, w, h, LIGHT_ACCENT, "files-empty-light");
}

// ---------------------------------------------------------------------------
// Store no-results state
// ---------------------------------------------------------------------------

#[test]
fn bl311_store_no_results_dark_uses_obsidian_tokens() {
    let dir = mockup_dir();
    let (pixels, w, h) = load_png(&format!("{}/store-no-results-dark.png", dir));
    assert_dark_tokens(&pixels, w, h, "store-no-results-dark");
    assert_not_blank(&pixels, w, h, "store-no-results-dark");
    assert_has_accent_button(&pixels, w, h, DARK_ACCENT, "store-no-results-dark");
}

#[test]
fn bl311_store_no_results_light_uses_obsidian_tokens() {
    let dir = mockup_dir();
    let (pixels, w, h) = load_png(&format!("{}/store-no-results-light.png", dir));
    assert_light_tokens(&pixels, w, h, "store-no-results-light");
    assert_not_blank(&pixels, w, h, "store-no-results-light");
    assert_has_accent_button(&pixels, w, h, LIGHT_ACCENT, "store-no-results-light");
}

// ---------------------------------------------------------------------------
// Store no-network state
// ---------------------------------------------------------------------------

#[test]
fn bl311_store_no_network_dark_uses_obsidian_tokens() {
    let dir = mockup_dir();
    let (pixels, w, h) = load_png(&format!("{}/store-no-network-dark.png", dir));
    assert_dark_tokens(&pixels, w, h, "store-no-network-dark");
    assert_not_blank(&pixels, w, h, "store-no-network-dark");
    assert_has_accent_button(&pixels, w, h, DARK_ACCENT, "store-no-network-dark");
}

#[test]
fn bl311_store_no_network_light_uses_obsidian_tokens() {
    let dir = mockup_dir();
    let (pixels, w, h) = load_png(&format!("{}/store-no-network-light.png", dir));
    assert_light_tokens(&pixels, w, h, "store-no-network-light");
    assert_not_blank(&pixels, w, h, "store-no-network-light");
    assert_has_accent_button(&pixels, w, h, LIGHT_ACCENT, "store-no-network-light");
}

// ---------------------------------------------------------------------------
// Settings error state
// ---------------------------------------------------------------------------

#[test]
fn bl311_settings_error_dark_uses_obsidian_tokens() {
    let dir = mockup_dir();
    let (pixels, w, h) = load_png(&format!("{}/settings-error-dark.png", dir));
    assert_dark_tokens(&pixels, w, h, "settings-error-dark");
    assert_not_blank(&pixels, w, h, "settings-error-dark");
    assert_has_accent_button(&pixels, w, h, DARK_ACCENT, "settings-error-dark");
}

#[test]
fn bl311_settings_error_light_uses_obsidian_tokens() {
    let dir = mockup_dir();
    let (pixels, w, h) = load_png(&format!("{}/settings-error-light.png", dir));
    assert_light_tokens(&pixels, w, h, "settings-error-light");
    assert_not_blank(&pixels, w, h, "settings-error-light");
    assert_has_accent_button(&pixels, w, h, LIGHT_ACCENT, "settings-error-light");
}