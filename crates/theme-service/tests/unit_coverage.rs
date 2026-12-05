//! Comprehensive unit coverage for every public function, struct, enum, constant,
//! and error path in sankasi_theme_service not already exercised by the existing
//! inline tests and integration tests.

use sankasi_theme_service::*;
use serde_json::json;
use std::path::Path;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

#[test]
fn theme_cache_path_is_run_sankasi() {
    assert_eq!(THEME_CACHE_PATH, "/run/sankasi/theme.json");
}

#[test]
fn system_theme_dir_is_usr_share() {
    assert_eq!(SYSTEM_THEME_DIR, "/usr/share/sankasi/themes");
}

#[test]
fn user_theme_dir_is_var_lib() {
    assert_eq!(USER_THEME_DIR, "/var/lib/sankasi/theme");
}

#[test]
fn theme_changed_event_name() {
    assert_eq!(THEME_CHANGED_EVENT, "sankasi.theme.changed");
}

// ---------------------------------------------------------------------------
// ThemeServiceError variants and Display
// ---------------------------------------------------------------------------

#[test]
fn error_io_display() {
    let e = ThemeServiceError::Io(std::io::Error::new(std::io::ErrorKind::NotFound, "gone"));
    assert!(format!("{e}").contains("gone"));
}

#[test]
fn error_json_display() {
    let bad: std::result::Result<serde_json::Value, _> = serde_json::from_str("{bad");
    let e = ThemeServiceError::Json(bad.unwrap_err());
    assert!(format!("{e}").contains("JSON"));
}

#[test]
fn error_validation_display() {
    let e = ThemeServiceError::Validation("bad field".into());
    assert!(format!("{e}").contains("bad field"));
}

#[test]
fn error_package_not_found_display() {
    let e = ThemeServiceError::PackageNotFound("mercury".into());
    assert!(format!("{e}").contains("mercury"));
}

// ---------------------------------------------------------------------------
// Default impls – field-level checks
// ---------------------------------------------------------------------------

#[test]
fn default_theme_colours_match_graphite_dark_tokens() {
    let c = ThemeColours::default();
    assert_eq!(c.accent, "#3569BD");
    assert_eq!(c.surface, "#21262E");
    assert_eq!(c.surface_alt, "#191D23");
    assert_eq!(c.on_surface, "#F4F6F9");
    assert_eq!(c.outline, "#292E36");
    assert_eq!(c.error, "#D76E7B");
    assert_eq!(c.glass_tint, "#21262E");
    assert!((c.glass_opacity - 0.82).abs() < f64::EPSILON);
}

#[test]
fn default_radii_values() {
    let r = ThemeRadii::default();
    assert_eq!(r.window, 8);
    assert_eq!(r.button, 6);
    assert_eq!(r.panel, 10);
    assert_eq!(r.dialog, 12);
}

#[test]
fn default_motion_values() {
    let m = ThemeMotion::default();
    assert_eq!(m.duration_ms, 200);
    assert_eq!(m.curve, "ease-out-cubic");
    assert!(!m.reduce_motion);
}

#[test]
fn default_typography_values() {
    let t = ThemeTypography::default();
    assert_eq!(t.family, "Sankasi Sans");
    assert_eq!(t.scale, vec![12, 14, 16, 20, 24, 32]);
    assert!((t.line_height - 1.4).abs() < f64::EPSILON);
    assert!((t.body_size - 13.0).abs() < f64::EPSILON);
}

#[test]
fn default_brand_assistant_name() {
    let b = ThemeBrand::default();
    assert_eq!(b.assistant_name, "Ask Sankasi");
}

#[test]
fn default_theme_identity_fields() {
    let t = Theme::default();
    assert_eq!(t.schema, 1);
    assert_eq!(t.id, "obsidian-black");
    assert_eq!(t.name, "Obsidian Black");
    assert_eq!(t.variant, "dark");
    assert_eq!(t.tile_colors, serde_json::Value::Null);
}

#[test]
fn default_theme_clone_equality() {
    let t1 = Theme::default();
    let t2 = t1.clone();
    assert_eq!(t1, t2);
}

#[test]
fn default_theme_debug_format() {
    let d = format!("{:?}", Theme::default());
    assert!(d.contains("obsidian-black"));
}

// ---------------------------------------------------------------------------
// Serde defaults: missing fields fill from default functions
// ---------------------------------------------------------------------------

#[test]
fn deserialize_minimal_json_fills_defaults() {
    let json = "{\"accent\":\"#000000\",\"surface\":\"#111111\",\"onSurface\":\"#FFFFFF\"}";
    let c: ThemeColours = serde_json::from_str(json).unwrap();
    assert_eq!(c.accent, "#000000");
    assert_eq!(c.surface, "#111111");
    assert_eq!(c.surface_alt, "#191D23"); // default
    assert_eq!(c.on_surface, "#FFFFFF");
    assert_eq!(c.outline, "#292E36"); // default
    assert!((c.glass_opacity - 0.82).abs() < f64::EPSILON);
}

#[test]
fn deserialize_empty_object_fills_all_defaults() {
    let t: Theme = serde_json::from_str("{}").unwrap();
    assert_eq!(t.id, "obsidian-black");
    assert_eq!(t.schema, 1);
    assert_eq!(t.brand.assistant_name, "Ask Sankasi");
}

#[test]
fn serialize_round_trip_preserves_tile_colors() {
    let mut t = Theme::default();
    t.tile_colors = json!({"gradient": ["#FF0000", "#00FF00"]});
    let json = serde_json::to_string(&t).unwrap();
    let t2: Theme = serde_json::from_str(&json).unwrap();
    assert_eq!(t, t2);
}

// ---------------------------------------------------------------------------
// validate_theme – edge cases beyond existing tests
// ---------------------------------------------------------------------------

#[test]
fn validate_rejects_schema_zero() {
    let mut t = Theme::default();
    t.schema = 0;
    assert!(validate_theme(&t).is_err());
}

#[test]
fn validate_rejects_schema_two() {
    let mut t = Theme::default();
    t.schema = 2;
    assert!(validate_theme(&t).is_err());
}

#[test]
fn validate_accepts_rrggbbaa_hex() {
    let mut t = Theme::default();
    t.colours.accent = "#FF0000FF".into();
    assert!(validate_theme(&t).is_ok());
}

#[test]
fn validate_rejects_short_hex() {
    let mut t = Theme::default();
    t.colours.accent = "#FFF".into();
    assert!(validate_theme(&t).is_err());
}

#[test]
fn validate_rejects_no_hash_prefix() {
    let mut t = Theme::default();
    t.colours.surface = "FF0000".into();
    assert!(validate_theme(&t).is_err());
}

#[test]
fn validate_rejects_non_hex_chars() {
    let mut t = Theme::default();
    t.colours.outline = "#GGGGGG".into();
    assert!(validate_theme(&t).is_err());
}

#[test]
fn validate_rejects_glass_opacity_negative() {
    let mut t = Theme::default();
    t.colours.glass_opacity = -0.1;
    assert!(validate_theme(&t).is_err());
}

#[test]
fn validate_accepts_glass_opacity_zero() {
    let mut t = Theme::default();
    t.colours.glass_opacity = 0.0;
    assert!(validate_theme(&t).is_ok());
}

#[test]
fn validate_accepts_glass_opacity_one() {
    let mut t = Theme::default();
    t.colours.glass_opacity = 1.0;
    assert!(validate_theme(&t).is_ok());
}

#[test]
fn validate_rejects_equal_scale_elements() {
    let mut t = Theme::default();
    t.typography.scale = vec![12, 12, 14];
    assert!(validate_theme(&t).is_err());
}

#[test]
fn validate_accepts_single_element_scale() {
    let mut t = Theme::default();
    t.typography.scale = vec![14];
    assert!(validate_theme(&t).is_ok());
}

#[test]
fn validate_error_message_contains_field_name() {
    let mut t = Theme::default();
    t.colours.error = "bad".into();
    let err = validate_theme(&t).unwrap_err();
    assert!(format!("{err}").contains("colours.error"));
}

// ---------------------------------------------------------------------------
// theme_hash
// ---------------------------------------------------------------------------

#[test]
fn theme_hash_is_64_char_hex() {
    let h = theme_hash(&Theme::default());
    assert_eq!(h.len(), 64);
    assert!(h.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn theme_hash_differs_for_different_id() {
    let mut t = Theme::default();
    t.id = "mercury-light".into();
    assert_ne!(theme_hash(&Theme::default()), theme_hash(&t));
}

// ---------------------------------------------------------------------------
// load_theme_file – error paths
// ---------------------------------------------------------------------------

#[test]
fn load_theme_file_missing_returns_io_error() {
    let r = load_theme_file(Path::new("/nonexistent/path/theme.json"));
    assert!(r.is_err());
    assert!(matches!(r.unwrap_err(), ThemeServiceError::Io(_)));
}

#[test]
fn load_theme_file_invalid_json_returns_json_error() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("bad.json");
    std::fs::write(&p, "{not valid json").unwrap();
    let r = load_theme_file(&p);
    assert!(r.is_err());
    assert!(matches!(r.unwrap_err(), ThemeServiceError::Json(_)));
}

#[test]
fn load_theme_file_invalid_theme_returns_validation_error() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("invalid.json");
    std::fs::write(&p, r#"{"schema":99}"#).unwrap();
    let r = load_theme_file(&p);
    assert!(r.is_err());
    assert!(matches!(r.unwrap_err(), ThemeServiceError::Validation(_)));
}

#[test]
fn load_theme_file_valid_returns_theme() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ok.json");
    let t = Theme::default();
    std::fs::write(&p, serde_json::to_string(&t).unwrap()).unwrap();
    let loaded = load_theme_file(&p).unwrap();
    assert_eq!(loaded, t);
}

// ---------------------------------------------------------------------------
// merge_overrides
// ---------------------------------------------------------------------------

#[test]
fn merge_overrides_preserves_base_identity() {
    let base = Theme::default();
    let overrides = Theme::default();
    let merged = merge_overrides(&base, &overrides);
    assert_eq!(merged.schema, base.schema);
    assert_eq!(merged.id, base.id);
    assert_eq!(merged.name, base.name);
    assert_eq!(merged.variant, base.variant);
}

#[test]
fn merge_overrides_takes_all_override_colours() {
    let base = Theme::default();
    let mut ov = Theme::default();
    ov.colours.accent = "#AA0000".into();
    ov.colours.surface = "#BB0000".into();
    ov.colours.surface_alt = "#CC0000".into();
    ov.colours.on_surface = "#DD0000".into();
    ov.colours.outline = "#EE0000".into();
    ov.colours.error = "#FF0000".into();
    ov.colours.glass_tint = "#112233".into();
    ov.colours.glass_opacity = 0.5;
    let m = merge_overrides(&base, &ov);
    assert_eq!(m.colours.accent, "#AA0000");
    assert_eq!(m.colours.surface, "#BB0000");
    assert_eq!(m.colours.surface_alt, "#CC0000");
    assert_eq!(m.colours.on_surface, "#DD0000");
    assert_eq!(m.colours.outline, "#EE0000");
    assert_eq!(m.colours.error, "#FF0000");
    assert_eq!(m.colours.glass_tint, "#112233");
    assert!((m.colours.glass_opacity - 0.5).abs() < f64::EPSILON);
}

#[test]
fn merge_overrides_takes_override_radii_motion_typography_brand() {
    let base = Theme::default();
    let mut ov = Theme::default();
    ov.radii.window = 99;
    ov.motion.reduce_motion = true;
    ov.typography.body_size = 20.0;
    ov.brand.assistant_name = "Custom".into();
    ov.tile_colors = json!({"x": 1});
    let m = merge_overrides(&base, &ov);
    assert_eq!(m.radii.window, 99);
    assert!(m.motion.reduce_motion);
    assert!((m.typography.body_size - 20.0).abs() < f64::EPSILON);
    assert_eq!(m.brand.assistant_name, "Custom");
    assert_eq!(m.tile_colors, json!({"x": 1}));
}

// ---------------------------------------------------------------------------
// write_cache – edge cases
// ---------------------------------------------------------------------------

#[test]
fn write_cache_creates_parent_dirs() {
    let dir = tempfile::tempdir().unwrap();
    let nested = dir.path().join("a/b/c/theme.json");
    write_cache(&Theme::default(), &nested).unwrap();
    assert!(nested.exists());
}

#[test]
fn write_cache_content_is_valid_json() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("theme.json");
    write_cache(&Theme::default(), &p).unwrap();
    let contents = std::fs::read_to_string(&p).unwrap();
    let _: Theme = serde_json::from_str(&contents).unwrap();
}

// ---------------------------------------------------------------------------
// merge_json
// ---------------------------------------------------------------------------

#[test]
fn merge_json_objects_deep_merge() {
    let mut target = json!({"a": {"b": 1, "c": 2}});
    let source = json!({"a": {"b": 10, "d": 3}});
    merge_json(&mut target, &source);
    assert_eq!(target, json!({"a": {"b": 10, "c": 2, "d": 3}}));
}

#[test]
fn merge_json_non_object_replaces() {
    let mut target = json!(42);
    let source = json!("hello");
    merge_json(&mut target, &source);
    assert_eq!(target, json!("hello"));
}

#[test]
fn merge_json_source_object_into_non_object_target() {
    let mut target = json!(42);
    let source = json!({"key": "val"});
    merge_json(&mut target, &source);
    assert_eq!(target, json!({"key": "val"}));
}

#[test]
fn merge_json_new_keys_added() {
    let mut target = json!({});
    let source = json!({"x": 1, "y": 2});
    merge_json(&mut target, &source);
    assert_eq!(target, json!({"x": 1, "y": 2}));
}

#[test]
fn merge_json_empty_source_no_change() {
    let mut target = json!({"a": 1});
    let source = json!({});
    merge_json(&mut target, &source);
    assert_eq!(target, json!({"a": 1}));
}

#[test]
fn merge_json_null_source_replaces() {
    let mut target = json!({"a": 1});
    let source = serde_json::Value::Null;
    merge_json(&mut target, &source);
    assert_eq!(target, serde_json::Value::Null);
}

// ---------------------------------------------------------------------------
// materialize – edge cases beyond existing test
// ---------------------------------------------------------------------------

#[test]
fn materialize_empty_layers_returns_default() {
    assert_eq!(materialize(&[]), Theme::default());
}

#[test]
fn materialize_all_invalid_layers_returns_default() {
    let bad1 = json!({"colours": {"accent": 123}});
    let bad2 = json!({"schema": 99});
    let t = materialize(&[bad1, bad2]);
    assert_eq!(t, Theme::default());
}

#[test]
fn materialize_valid_layer_applied() {
    let layer = json!({"id": "custom-id", "name": "Custom"});
    let t = materialize(&[layer]);
    assert_eq!(t.id, "custom-id");
    assert_eq!(t.name, "Custom");
}

#[test]
fn materialize_multiple_layers_later_wins() {
    let l1 = json!({"colours": {"accent": "#AA0000"}});
    let l2 = json!({"colours": {"accent": "#BB0000"}});
    let t = materialize(&[l1, l2]);
    assert_eq!(t.colours.accent, "#BB0000");
}

#[test]
fn materialize_normalises_surface_primary_alias() {
    let layer = json!({"colours": {"surface_primary": "#ABCDEF"}});
    let t = materialize(&[layer]);
    assert_eq!(t.colours.surface, "#ABCDEF");
}

#[test]
fn materialize_normalises_text_primary_alias() {
    let layer = json!({"colours": {"text_primary": "#112233"}});
    let t = materialize(&[layer]);
    assert_eq!(t.colours.on_surface, "#112233");
}

#[test]
fn materialize_normalises_border_alias() {
    let layer = json!({"colours": {"border": "#AABBCC"}});
    let t = materialize(&[layer]);
    assert_eq!(t.colours.outline, "#AABBCC");
}

#[test]
fn materialize_normalises_camel_case_aliases() {
    let layer = json!({"colours": {
        "surfacePrimary": "#111111",
        "surfaceSecondary": "#222222",
        "textPrimary": "#333333",
        "glassTint": "#444444",
        "glassOpacity": 0.9
    }});
    let t = materialize(&[layer]);
    assert_eq!(t.colours.surface, "#111111");
    assert_eq!(t.colours.surface_alt, "#222222");
    assert_eq!(t.colours.on_surface, "#333333");
    assert_eq!(t.colours.glass_tint, "#444444");
    assert!((t.colours.glass_opacity - 0.9).abs() < f64::EPSILON);
}

#[test]
fn materialize_normalises_snake_case_aliases() {
    let layer = json!({"colours": {
        "surface_alt": "#AAAAAA",
        "on_surface": "#BBBBBB",
        "glass_tint": "#CCCCCC"
    }});
    let t = materialize(&[layer]);
    assert_eq!(t.colours.surface_alt, "#AAAAAA");
    assert_eq!(t.colours.on_surface, "#BBBBBB");
    assert_eq!(t.colours.glass_tint, "#CCCCCC");
}

#[test]
fn materialize_layer_without_colours_key_still_merges_other_fields() {
    let layer = json!({"variant": "light"});
    let t = materialize(&[layer]);
    assert_eq!(t.variant, "light");
    // colours remain default
    assert_eq!(t.colours, ThemeColours::default());
}

#[test]
fn materialize_result_always_valid() {
    let layers = vec![
        json!({"colours": {"accent": "#FF0000"}}),
        json!({"radii": {"window": 20}}),
        json!({"typography": {"bodySize": 16.0}}),
    ];
    let t = materialize(&layers);
    assert!(validate_theme(&t).is_ok());
}

// ---------------------------------------------------------------------------
// resolve_active_theme (behaviour-based: no system files in test env)
// ---------------------------------------------------------------------------

#[test]
fn resolve_active_theme_in_test_env_equals_default() {
    // In CI/test environments, neither SYSTEM_THEME_DIR nor USER_THEME_DIR exist.
    let t = resolve_active_theme();
    assert_eq!(t, Theme::default());
}

#[test]
fn resolve_active_theme_has_graphite_dark_id() {
    let t = resolve_active_theme();
    assert_eq!(t.id, "obsidian-black");
    assert_eq!(t.variant, "dark");
}
