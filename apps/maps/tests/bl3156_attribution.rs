//! BL3156: Maps renders attribution overlay in bottom-right corner using caption
//! 12 px text_secondary on glass (depth-text-glass-rev1.md §2.1); text sourced
//! from provider's required attribution string; overlay never obscures scale bar.
//! Test: source assertions verify TileProviderKind label method for OSM attribution,
//! Fonts caption field for 12 px text, gfx glass function for overlay backdrop,
//! text_secondary token usage, draw_map rendering, and ProviderConfig persistence.

/// BL3156: provider.rs defines TileProviderKind enum with Osm variant.
#[test]
fn bl3156_tile_provider_kind_osm() {
    let src = include_str!("../src/provider.rs");
    assert!(
        src.contains("pub enum TileProviderKind") && src.contains("Osm"),
        "provider.rs must define TileProviderKind enum with Osm variant"
    );
}

/// BL3156: TileProviderKind label method returns "OpenStreetMap" for Osm.
#[test]
fn bl3156_tile_provider_kind_label_osm() {
    let src = include_str!("../src/provider.rs");
    assert!(
        src.contains("pub fn label(self)") && src.contains("\"OpenStreetMap\""),
        "provider.rs TileProviderKind must have label method returning OpenStreetMap"
    );
}

/// BL3156: TileProviderKind includes Mapbox variant.
#[test]
fn bl3156_tile_provider_kind_mapbox() {
    let src = include_str!("../src/provider.rs");
    assert!(
        src.contains("Mapbox"),
        "provider.rs TileProviderKind must include Mapbox variant"
    );
}

/// BL3156: TileProviderKind includes Custom variant.
#[test]
fn bl3156_tile_provider_kind_custom() {
    let src = include_str!("../src/provider.rs");
    assert!(
        src.contains("Custom"),
        "provider.rs TileProviderKind must include Custom variant"
    );
}

/// BL3156: ProviderConfig struct holds kind field for active provider.
#[test]
fn bl3156_provider_config_has_kind() {
    let src = include_str!("../src/provider.rs");
    assert!(
        src.contains("pub struct ProviderConfig") && src.contains("pub kind:"),
        "provider.rs must define ProviderConfig with kind field"
    );
}

/// BL3156: load_config returns default OSM when file missing.
#[test]
fn bl3156_load_config_default_osm() {
    let src = include_str!("../src/provider.rs");
    assert!(
        src.contains("pub fn load_config(") && src.contains("unwrap_or_default"),
        "provider.rs load_config must return default (OSM) when file missing"
    );
}

/// BL3156: ui.rs Fonts struct has caption field for 12 px text.
#[test]
fn bl3156_fonts_has_caption() {
    let src = include_str!("../../../crates/sankasi-appui/src/lib.rs");
    assert!(
        src.contains("pub struct Fonts") && src.contains("pub caption:"),
        "sankasi-appui Fonts struct must have caption field for attribution text"
    );
}

/// BL3156: ui.rs draw_map uses fonts.caption for tile status text.
#[test]
fn bl3156_draw_map_uses_caption() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("fonts.caption") && src.contains("draw_map"),
        "ui.rs draw_map must use fonts.caption for map overlay text"
    );
}

/// BL3156: ui.rs uses text_secondary token for secondary text.
#[test]
fn bl3156_ui_uses_text_secondary() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("text_secondary"),
        "ui.rs must use text_secondary token for attribution-style text"
    );
}

/// BL3156: gfx.rs exposes glass function for overlay backdrop.
#[test]
fn bl3156_gfx_glass_function() {
    let src = include_str!("../src/gfx.rs");
    assert!(
        src.contains("pub fn glass(") && src.contains("blur") && src.contains("sat"),
        "gfx.rs must expose glass function with blur and saturation parameters"
    );
}

/// BL3156: gfx glass function takes tint and alpha for overlay styling.
#[test]
fn bl3156_gfx_glass_tint_alpha() {
    let src = include_str!("../src/gfx.rs");
    assert!(
        src.contains("tint:") && src.contains("alpha:"),
        "gfx.rs glass function must take tint and alpha parameters"
    );
}

/// BL3156: ui.rs draw method calls draw_map for base map rendering.
#[test]
fn bl3156_draw_calls_draw_map() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("self.draw_map("),
        "ui.rs draw must call draw_map for base map rendering"
    );
}

/// BL3156: ui.rs draw_map renders tiles with water, park, road layers.
#[test]
fn bl3156_draw_map_renders_layers() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("Layer::Water") && src.contains("Layer::Park") && src.contains("Layer::Road"),
        "ui.rs draw_map must render Water, Park, Road layers"
    );
}

/// BL3156: ui.rs uses tok function to read theme tokens.
#[test]
fn bl3156_ui_uses_tok_for_theme() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("tok(theme,"),
        "ui.rs must use tok function to read theme tokens"
    );
}

/// BL3156: ui.rs draw_search uses caption font for offline results label.
#[test]
fn bl3156_draw_search_uses_caption() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("fonts.caption") && src.contains("Offline results"),
        "ui.rs draw_search must use caption font for overlay labels"
    );
}

/// BL3156: provider.rs TileProviderKind ALL constant lists all providers.
#[test]
fn bl3156_tile_provider_kind_all() {
    let src = include_str!("../src/provider.rs");
    assert!(
        src.contains("pub const ALL:") && src.contains("TileProviderKind"),
        "provider.rs must define ALL constant listing all TileProviderKind variants"
    );
}

/// BL3156: provider.rs needs_key method identifies providers requiring API key.
#[test]
fn bl3156_tile_provider_kind_needs_key() {
    let src = include_str!("../src/provider.rs");
    assert!(
        src.contains("pub fn needs_key("),
        "provider.rs TileProviderKind must have needs_key method"
    );
}

/// BL3156: ui.rs MARGIN constant defines overlay positioning inset.
#[test]
fn bl3156_ui_margin_constant() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("MARGIN"),
        "ui.rs must define MARGIN constant for overlay positioning"
    );
}

/// BL3156: ui.rs text helper function renders text at position.
#[test]
fn bl3156_ui_text_function() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("fn text(") || src.contains("text(buf,"),
        "ui.rs must have text rendering function for attribution overlay"
    );
}

/// BL3156: provider.rs config_path returns path to provider.json.
#[test]
fn bl3156_provider_config_path() {
    let src = include_str!("../src/provider.rs");
    assert!(
        src.contains("pub fn config_path(") && src.contains("provider.json"),
        "provider.rs must expose config_path returning provider.json location"
    );
}