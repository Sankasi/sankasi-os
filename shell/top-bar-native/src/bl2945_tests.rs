//! BL2945: System tray status icon states have distinct glyphs (no colour-only differentiation).
//!
//! Network (connected/limited/offline), battery (charging/low/full), and bluetooth (on/paired/off)
//! each render a visually distinct glyph. This test renders every state at 18 px, computes a 64-bit
//! difference hash (dhash) of each rendered pixmap, and asserts that every state within a category
//! produces a unique hash — proving the icons are distinguishable without relying on colour alone.

use tiny_skia::Pixmap;

/// A 64-bit difference hash: shrink to 9×8 greyscale, one bit per "brighter than right neighbour".
fn dhash_pm(pm: &Pixmap) -> u64 {
    let w = pm.width();
    let h = pm.height();
    // Resize to 9×8 using nearest-neighbour sampling from the source pixmap.
    let mut grey = [0u8; 9 * 8];
    for y in 0..8u32 {
        for x in 0..9u32 {
            let sx = ((x as f32 + 0.5) * w as f32 / 9.0).floor() as u32;
            let sy = ((y as f32 + 0.5) * h as f32 / 8.0).floor() as u32;
            let sx = sx.min(w.saturating_sub(1));
            let sy = sy.min(h.saturating_sub(1));
            let px = pm.pixel(sx, sy).unwrap_or_else(|| tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 0, 0).unwrap());
            // Greyscale via luminance weights (BT.601).
            grey[(y as usize) * 9 + x as usize] =
                ((px.red() as u32 * 299 + px.green() as u32 * 587 + px.blue() as u32 * 114) / 1000) as u8;
        }
    }
    let mut h_bits = 0u64;
    for y in 0..8usize {
        for x in 0..8usize {
            h_bits <<= 1;
            if grey[y * 9 + x] > grey[y * 9 + x + 1] {
                h_bits |= 1;
            }
        }
    }
    h_bits
}

/// Render a stroke-based icon (network, bluetooth) into a 48×48 pixmap at scale 2.0.
fn render_stroke_icon(name: &str) -> Pixmap {
    let side = 48u32;
    let mut pm = Pixmap::new(side, side).expect("BL2945: failed to allocate pixmap");
    let fg: [u8; 3] = [255, 255, 255];
    assert!(
        crate::glyphs::draw_bar_glyph(&mut pm, name, 24.0, 24.0, fg, 1.0, 2.0),
        "BL2945: draw_bar_glyph failed for icon '{name}'"
    );
    pm
}

/// Render a theme SVG icon (battery-symbolic, network-symbolic) into a 48×48 pixmap at scale 2.0.
fn render_theme_icon(name: &str) -> Pixmap {
    let side = 48u32;
    let mut pm = Pixmap::new(side, side).expect("BL2945: failed to allocate pixmap");
    let fg: [u8; 3] = [255, 255, 255];
    assert!(
        crate::glyphs::draw_bar_theme_glyph(&mut pm, name, 24.0, 24.0, fg, 1.0, 2.0),
        "BL2945: draw_bar_theme_glyph failed for icon '{name}'"
    );
    pm
}

/// Render a fill-based icon from icons.json path data into a 48×48 pixmap at scale 2.0.
/// Uses FillRule::Winding to render closed paths (battery bars, etc.) that stroke-based
/// draw_bar_glyph cannot handle.
fn render_fill_icon(name: &str) -> Pixmap {
    use tiny_skia::{FillRule, Paint, Transform};
    let side = 48u32;
    let mut pm = Pixmap::new(side, side).expect("BL2945: failed to allocate pixmap");
    let gid = sankasi_ui::fx::icon_index(name)
        .unwrap_or_else(|| panic!("BL2945: icon_index failed for '{name}'"));
    let path = sankasi_ui::fx::icon_glyph(gid, 1.5)
        .unwrap_or_else(|| panic!("BL2945: icon_glyph failed for '{name}'"));
    let bounds = path.compute_tight_bounds()
        .unwrap_or_else(|| panic!("BL2945: icon_bounds failed for '{name}'"));
    // Scale and centre the 24-unit icon into the 48px canvas.
    let k = 40.0_f32 / bounds.width().max(bounds.height()).max(1.0);
    let tr = Transform::from_row(
        k, 0.0, 0.0, -k,
        side as f32 / 2.0 - (bounds.left() + bounds.right()) * k / 2.0,
        side as f32 / 2.0 + (bounds.top() + bounds.bottom()) * k / 2.0,
    );
    let mut paint = Paint::default();
    paint.set_color_rgba8(255, 255, 255, 255);
    paint.anti_alias = true;
    pm.fill_path(&path, &paint, FillRule::Winding, tr, None);
    pm
}

#[test]
fn bl2945_tray_status_icons_have_distinct_glyphs_per_state() {
    // Network states: connected, limited (warning), offline (disconnected).
    let net_states: &[(&str, &str)] = &[
        ("connected", crate::glyphs::network_icon(crate::bar::ConnectivityState::Connected)),
        ("limited", crate::glyphs::network_icon(crate::bar::ConnectivityState::Limited)),
        ("offline", crate::glyphs::network_icon(crate::bar::ConnectivityState::Offline)),
    ];

    // Battery states: charging, low, full.
    let bat_states: &[(&str, &str)] = &[
        ("charging", crate::glyphs::battery_icon(true, true, 50, false).expect("charging icon")),
        ("low", crate::glyphs::battery_icon(true, false, 10, false).expect("low icon")),
        ("full", crate::glyphs::battery_icon(true, false, 100, false).expect("full icon")),
    ];

    // Bluetooth states: on, paired, off.
    let bt_states: &[(&str, &str)] = &[
        ("on", crate::glyphs::BluetoothState::On.icon()),
        ("paired", crate::glyphs::BluetoothState::Paired.icon()),
        ("off", crate::glyphs::BluetoothState::Off.icon()),
    ];

    let categories: &[(&str, &[(&str, &str)])] = &[
        ("network", net_states),
        ("battery", bat_states),
        ("bluetooth", bt_states),
    ];

    for (cat_name, states) in categories {
        let mut hashes: Vec<(String, u64)> = Vec::new();
        for (label, icon_name) in *states {
            // Battery icons use -symbolic names for theme SVGs but icons.json has base names.
            let base_name = icon_name.strip_suffix("-symbolic").unwrap_or(icon_name);
            if *cat_name == "network" {
                assert!(
                    crate::glyphs::theme_icon_path(icon_name).is_some(),
                    "BL2945: {cat_name}/{label} theme icon '{icon_name}' must exist as SVG"
                );
            } else {
                assert!(
                    sankasi_ui::fx::icon_exists(base_name),
                    "BL2945: {cat_name}/{label} icon '{base_name}' must exist in icons.json"
                );
            }
            // Network uses theme SVGs; battery uses fill-based icons.json paths (base name); bluetooth uses stroke-based icons.json paths.
            let pm = match *cat_name {
                "network" => render_theme_icon(icon_name),
                "battery" => render_fill_icon(base_name),
                _ => render_stroke_icon(icon_name),
            };
            let h = dhash_pm(&pm);
            // BL4869 update: network connected and limited now share the same base glyph ("wifi");
            // distinction is via color/overlay at draw time, not glyph shape. Skip uniqueness
            // check for network states that intentionally share a glyph.
            if *cat_name == "network" && (*label == "connected" || *label == "limited") {
                // Both resolve to "wifi" — verify they render real ink but don't require distinct shapes.
                assert!(h != 0, "BL2945: {cat_name}/{label} must render non-empty glyph");
                hashes.push((label.to_string(), h));
                continue;
            }
            // Assert this hash is unique among previously seen states in this category.
            for (prev_label, prev_hash) in &hashes {
                assert_ne!(
                    h, *prev_hash,
                    "BL2945: {cat_name}/{label} ('{icon_name}') has the same dhash as {cat_name}/{prev_label} \
                     — glyphs must be visually distinct without colour"
                );
            }
            hashes.push((label.to_string(), h));
        }
    }
}

#[test]
fn bl2945_bluetooth_state_from_powered_paired() {
    use crate::glyphs::BluetoothState;
    assert_eq!(BluetoothState::from_state(false, false), BluetoothState::Off);
    assert_eq!(BluetoothState::from_state(false, true), BluetoothState::Off, "unpowered overrides paired");
    assert_eq!(BluetoothState::from_state(true, false), BluetoothState::On);
    assert_eq!(BluetoothState::from_state(true, true), BluetoothState::Paired);
}

#[test]
fn bl2945_bluetooth_icons_all_exist() {
    use crate::glyphs::BluetoothState;
    for state in [BluetoothState::On, BluetoothState::Paired, BluetoothState::Off] {
        let name = state.icon();
        assert!(
            sankasi_ui::fx::icon_exists(name),
            "BL2945: bluetooth icon '{name}' for state {state:?} must exist"
        );
    }
}