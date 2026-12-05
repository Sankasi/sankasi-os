//! BL3988: Status popover elevation and volume rebalance — source assertions
//! verifying e2_lifted shadow for Power/User/Volume/Wi-Fi popovers and volume
//! percentage inline with heading per uplift-plan.md roadmap item 9.

/// BL3988: layers_for_lifted function exists in elevation.rs.
#[test]
fn bl3988_layers_for_lifted_exists() {
    let src = include_str!("../src/shell/elevation.rs");
    assert!(
        src.contains("pub fn layers_for_lifted(dark: bool)"),
        "elevation.rs must export layers_for_lifted for e2_lifted shadow"
    );
}

/// BL3988: layers_for_lifted uses 1.25× alpha multiplier.
#[test]
fn bl3988_lifted_alpha_multiplier() {
    let src = include_str!("../src/shell/elevation.rs");
    assert!(
        src.contains("alpha * 1.25"),
        "layers_for_lifted must apply 1.25× alpha multiplier to e2 base"
    );
}

/// BL3988: layers_for_lifted calls layers_for(2, dark) as base.
#[test]
fn bl3988_lifted_based_on_e2() {
    let src = include_str!("../src/shell/elevation.rs");
    assert!(
        src.contains("layers_for(2, dark)"),
        "layers_for_lifted must use e2 (level 2) as its base geometry"
    );
}

/// BL3988: layer_shadow_for wires e2_lifted for sankasi-battery-menu.
#[test]
fn bl3988_battery_menu_uses_lifted() {
    let src = include_str!("../src/shell/mod.rs");
    assert!(
        src.contains("sankasi-battery-menu") && src.contains("e2_lifted"),
        "layer_shadow_for must assign e2_lifted to sankasi-battery-menu"
    );
}

/// BL3988: layer_shadow_for wires e2_lifted for sankasi-user-menu.
#[test]
fn bl3988_user_menu_uses_lifted() {
    let src = include_str!("../src/shell/mod.rs");
    assert!(
        src.contains("sankasi-user-menu") && src.contains("e2_lifted"),
        "layer_shadow_for must assign e2_lifted to sankasi-user-menu"
    );
}

/// BL3988: layer_shadow_for wires e2_lifted for sankasi-volume-menu.
#[test]
fn bl3988_volume_menu_uses_lifted() {
    let src = include_str!("../src/shell/mod.rs");
    assert!(
        src.contains("sankasi-volume-menu") && src.contains("e2_lifted"),
        "layer_shadow_for must assign e2_lifted to sankasi-volume-menu"
    );
}

/// BL3988: layer_shadow_for wires e2_lifted for sankasi-wifi-menu.
#[test]
fn bl3988_wifi_menu_uses_lifted() {
    let src = include_str!("../src/shell/mod.rs");
    assert!(
        src.contains("sankasi-wifi-menu") && src.contains("e2_lifted"),
        "layer_shadow_for must assign e2_lifted to sankasi-wifi-menu"
    );
}

/// BL3988: layer_shadow_for calls elevation::layers_for_lifted.
#[test]
fn bl3988_layer_shadow_calls_lifted() {
    let src = include_str!("../src/shell/mod.rs");
    assert!(
        src.contains("elevation::layers_for_lifted(dark)"),
        "layer_shadow_for must call elevation::layers_for_lifted"
    );
}

/// BL3988: look-and-feel.md §2.4 documents e2_lifted shadow.
#[test]
fn bl3988_spec_documents_e2_lifted() {
    let src = include_str!("../../docs/design/look-and-feel.md");
    assert!(
        src.contains("e2_lifted") && src.contains("2.4"),
        "look-and-feel.md §2.4 must document e2_lifted shadow for status popovers"
    );
}

/// BL3988: look-and-feel.md §2.4 documents inline volume percentage.
#[test]
fn bl3988_spec_documents_inline_volume() {
    let src = include_str!("../../docs/design/look-and-feel.md");
    assert!(
        src.contains("inline") && src.contains("Volume"),
        "look-and-feel.md §2.4 must document volume percentage inline with heading"
    );
}

/// BL3988: draw_volume_master formats heading with inline percentage.
#[test]
fn bl3988_volume_heading_inline_percentage() {
    let src = include_str!("../../shell/top-bar-native/src/draw.rs");
    assert!(
        src.contains("Volume · {pct_label}") || src.contains("Volume · "),
        "draw_volume_master must format heading as 'Volume · N%' inline"
    );
}

/// BL3988: draw_volume_master has BL3988 comment.
#[test]
fn bl3988_volume_heading_comment() {
    let src = include_str!("../../shell/top-bar-native/src/draw.rs");
    assert!(
        src.contains("BL3988") && src.contains("inline"),
        "draw_volume_master must have BL3988 comment documenting inline percentage"
    );
}

/// BL3988: elevation.rs has BL3988 comment on layers_for_lifted.
#[test]
fn bl3988_elevation_comment() {
    let src = include_str!("../src/shell/elevation.rs");
    assert!(
        src.contains("BL3988") && src.contains("e2_lifted"),
        "elevation.rs must have BL3988 comment on layers_for_lifted"
    );
}

/// BL3988: mod.rs has BL3988 comment on status popover shadow wiring.
#[test]
fn bl3988_mod_comment() {
    let src = include_str!("../src/shell/mod.rs");
    assert!(
        src.contains("BL3988") && src.contains("e2_lifted"),
        "mod.rs must have BL3988 comment on status popover e2_lifted wiring"
    );
}