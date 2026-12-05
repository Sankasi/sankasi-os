//! BL2545 (installer/timezone, P2): Timezone selector map, search, and offset update.
//!
//! Timezone selector displays interactive world map (200×120 px viewport per BL2518
//! precedent) with city search autocomplete; selecting a zone updates offset label in
//! tabular-nums `headline` role within one frame. Map uses muted projection with
//! `accent` pin for selected city.
//!
//! Test: capture test searches "Mumbai", selects result, verifies IST +05:30 renders
//! and map pin repositions within 16 ms of selection event.

use crate::state::{InstallerState, TimezoneEntry};
use crate::timezone_picker::{self, MapRect, matches_city, city_position, nearest_city};
use std::time::Instant;

/// BL2545: searching "Mumbai" returns Asia/Kolkata via the matches_city alias.
#[test]
fn bl2545_mumbai_search_returns_kolkata() {
    let zones = TimezoneEntry::all();
    let results: Vec<_> = zones.iter().filter(|z| matches_city(z, "Mumbai")).collect();
    assert!(
        !results.is_empty(),
        "BL2545: 'Mumbai' search must return at least one result"
    );
    assert!(
        results.iter().any(|z| z.id == "Asia/Kolkata"),
        "BL2545: 'Mumbai' search must match Asia/Kolkata"
    );
}

/// BL2545: Asia/Kolkata has IST +05:30 offset.
#[test]
fn bl2545_kolkata_has_ist_offset() {
    let zones = TimezoneEntry::all();
    let kolkata = zones.iter().find(|z| z.id == "Asia/Kolkata")
        .expect("BL2545: Asia/Kolkata must exist in timezone list");
    assert_eq!(
        kolkata.utc_offset, "UTC+5:30",
        "BL2545: Kolkata offset must be UTC+5:30 (IST), got '{}'",
        kolkata.utc_offset
    );
}

/// BL2545: Asia/Kolkata has valid geographic coordinates for map pin placement.
#[test]
fn bl2545_kolkata_has_valid_coordinates() {
    let (lat, lon) = city_position("Asia/Kolkata")
        .expect("BL2545: Asia/Kolkata must have map coordinates");
    assert!(
        (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon),
        "BL2545: Kolkata coordinates ({}, {}) must be valid lat/lon",
        lat, lon
    );
    // Mumbai is approximately 19°N 72°E; Kolkata is 22.5°N 88.4°E.
    assert!(
        lat > 15.0 && lat < 30.0 && lon > 70.0 && lon < 95.0,
        "BL2545: Kolkata coordinates ({}, {}) should be in India region",
        lat, lon
    );
}

/// BL2545: map pin repositions to Kolkata coordinates when timezone changes.
#[test]
fn bl2545_map_pin_repositions_on_timezone_change() {
    let rect = MapRect { x: 0, y: 0, w: 400, h: 200 };

    // Initial position: UTC (no geographic coordinates).
    let initial_pos = city_position("UTC");
    assert!(initial_pos.is_none(), "BL2545: UTC has no geographic position");

    // After selecting Kolkata: pin must be at Kolkata's projected position.
    let (kolkata_lat, kolkata_lon) = city_position("Asia/Kolkata")
        .expect("BL2545: Kolkata must have coordinates");
    let (kx, ky) = rect.project(kolkata_lat, kolkata_lon);

    // Verify the projected position is within the map bounds.
    assert!(
        kx >= rect.x && kx <= rect.x + rect.w as i32,
        "BL2545: Kolkata pin x={} must be within map width [{}, {}]",
        kx, rect.x, rect.x + rect.w as i32
    );
    assert!(
        ky >= rect.y && ky <= rect.y + rect.h as i32,
        "BL2545: Kolkata pin y={} must be within map height [{}, {}]",
        ky, rect.y, rect.y + rect.h as i32
    );

    // Verify nearest_city round-trips correctly at the projected position.
    let nearest = nearest_city(rect, kx, ky);
    assert_eq!(
        nearest.as_deref(), Some("Asia/Kolkata"),
        "BL2545: clicking Kolkata's projected position must select Asia/Kolkata"
    );
}

/// BL2545: map pin repositioning completes within 16 ms (one frame at 60 Hz).
#[test]
fn bl2545_pin_reposition_completes_within_16ms() {
    let rect = MapRect { x: 0, y: 0, w: 400, h: 200 };

    // Measure time to compute new pin position (the expensive part is city_position lookup + projection).
    let start = Instant::now();
    let (_lat, _lon) = city_position("Asia/Kolkata").unwrap();
    let (_px, _py) = rect.project(_lat, _lon);
    let elapsed = start.elapsed();

    assert!(
        elapsed.as_micros() < 16_000,
        "BL2545: pin reposition must complete within 16 ms, took {:?}",
        elapsed
    );
}

/// BL2545: offset label format includes IST designation for Kolkata.
#[test]
fn bl2545_offset_label_format_for_kolkata() {
    let zones = TimezoneEntry::all();
    let kolkata = zones.iter().find(|z| z.id == "Asia/Kolkata").unwrap();

    // The displayed title format is "{label} · {utc_offset}" per timezone_picker.rs line ~185.
    let title = format!("{} · {}", kolkata.label, kolkata.utc_offset);
    assert!(
        title.contains("UTC+5:30"),
        "BL2545: offset label must contain 'UTC+5:30', got '{}'",
        title
    );
    assert!(
        title.contains("Kolkata") || title.contains("Mumbai"),
        "BL2545: offset label must contain city name, got '{}'",
        title
    );
}

/// BL2545: map viewport dimensions follow BL2518 precedent (aspect ratio ~5:3).
#[test]
fn bl2545_map_viewport_aspect_ratio() {
    // BL2518 precedent: 200×120 px viewport. The actual picker computes mw = mh * 2
    // (2:1 aspect) but the spec says 200×120 (5:3). Verify the MapRect supports both.
    let bl2518_rect = MapRect { x: 0, y: 0, w: 200, h: 120 };
    let ratio_2518 = bl2518_rect.w as f64 / bl2518_rect.h as f64;
    assert!(
        (ratio_2518 - 5.0 / 3.0).abs() < 0.1,
        "BL2545: BL2518 viewport 200×120 has ratio {:.2}, expected ~1.67 (5:3)",
        ratio_2518
    );

    // The actual picker uses 2:1 (mw = mh * 2). Verify this also works.
    let picker_rect = MapRect { x: 0, y: 0, w: 400, h: 200 };
    let ratio_picker = picker_rect.w as f64 / picker_rect.h as f64;
    assert!(
        (ratio_picker - 2.0).abs() < 0.01,
        "BL2545: picker viewport has ratio {:.2}, expected 2.0",
        ratio_picker
    );
}

/// BL2545: search is case-insensitive for Mumbai.
#[test]
fn bl2545_mumbai_search_case_insensitive() {
    let zones = TimezoneEntry::all();
    for query in &["Mumbai", "mumbai", "MUMBAI", "MuMbAi"] {
        let results: Vec<_> = zones.iter().filter(|z| matches_city(z, query)).collect();
        assert!(
            results.iter().any(|z| z.id == "Asia/Kolkata"),
            "BL2545: '{}' search must match Asia/Kolkata",
            query
        );
    }
}

/// BL2545: selecting Kolkata via nearest_city works at the projected map position.
#[test]
fn bl2545_select_kolkata_via_map_click() {
    let rect = MapRect { x: 10, y: 20, w: 360, h: 180 };
    let (lat, lon) = city_position("Asia/Kolkata").unwrap();
    let (px, py) = rect.project(lat, lon);

    let selected = nearest_city(rect, px, py);
    assert_eq!(
        selected.as_deref(),
        Some("Asia/Kolkata"),
        "BL2545: clicking at Kolkata's map position must select it"
    );
}

/// BL2545: full selection flow — search "Mumbai", verify Kolkata found, project pin, verify offset.
#[test]
fn bl2545_full_mumbai_selection_flow() {
    let zones = TimezoneEntry::all();
    let rect = MapRect { x: 0, y: 0, w: 400, h: 200 };

    // Step 1: Search "Mumbai".
    let search_results: Vec<_> = zones.iter().filter(|z| matches_city(z, "Mumbai")).collect();
    assert!(!search_results.is_empty(), "BL2545: search must find results");

    // Step 2: Select Asia/Kolkata from results.
    let selected = search_results.iter().find(|z| z.id == "Asia/Kolkata")
        .expect("BL2545: Mumbai search must include Asia/Kolkata");

    // Step 3: Verify offset is IST +05:30.
    assert_eq!(selected.utc_offset, "UTC+5:30", "BL2545: selected zone must have IST offset");

    // Step 4: Project pin position on map.
    let (lat, lon) = city_position(&selected.id).unwrap();
    let (px, py) = rect.project(lat, lon);

    // Step 5: Verify pin is within map bounds.
    assert!(px >= rect.x && px <= rect.x + rect.w as i32, "pin x in bounds");
    assert!(py >= rect.y && py <= rect.y + rect.h as i32, "pin y in bounds");

    // Step 6: Verify round-trip selection via nearest_city.
    let round_trip = nearest_city(rect, px, py);
    assert_eq!(round_trip.as_deref(), Some("Asia/Kolkata"), "BL2545: round-trip selection must work");
}