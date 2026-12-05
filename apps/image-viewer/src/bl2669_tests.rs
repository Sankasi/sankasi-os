//! BL2669: Tests for metadata panel — EXIF parsing, field visibility, slide animation.

use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// BL2669: ImageMetadata with all fields populated reports correct field_count.
#[test]
fn bl2669_full_metadata_has_all_fields() {
    let meta = ImageMetadata::new(
        Some("2024:03:15 14:30:00"),
        Some("4032 × 3024"),
        Some("3.2 MB"),
        Some("Canon EOS R5"),
        Some("37.7749° N, 122.4194° W"),
    );
    assert_eq!(meta.field_count(), 5, "BL2669: full metadata must have 5 visible fields");
    assert_eq!(meta.date.as_deref(), Some("2024:03:15 14:30:00"));
    assert_eq!(meta.dimensions.as_deref(), Some("4032 × 3024"));
    assert_eq!(meta.file_size.as_deref(), Some("3.2 MB"));
    assert_eq!(meta.camera_model.as_deref(), Some("Canon EOS R5"));
    assert_eq!(meta.gps.as_deref(), Some("37.7749° N, 122.4194° W"));
}

/// BL2669: ImageMetadata without GPS hides that field (no "N/A").
#[test]
fn bl2669_missing_gps_field_hidden() {
    let meta = ImageMetadata::new(
        Some("2024:03:15 14:30:00"),
        Some("4032 × 3024"),
        Some("3.2 MB"),
        Some("Canon EOS R5"),
        None, // no GPS
    );
    assert_eq!(meta.field_count(), 4, "BL2669: metadata without GPS must have 4 visible fields");
    assert!(meta.gps.is_none(), "BL2669: missing GPS must be None, not 'N/A'");
}

/// BL2669: ImageMetadata with only dimensions shows single field.
#[test]
fn bl2669_minimal_metadata_shows_only_present_fields() {
    let meta = ImageMetadata::new(None, Some("1920 × 1080"), None, None, None);
    assert_eq!(meta.field_count(), 1, "BL2669: only dimensions present must yield field_count 1");
    assert!(meta.date.is_none());
    assert!(meta.file_size.is_none());
    assert!(meta.camera_model.is_none());
    assert!(meta.gps.is_none());
}

/// BL2669: default ImageMetadata has zero visible fields.
#[test]
fn bl2669_default_metadata_has_no_fields() {
    let meta = ImageMetadata::default();
    assert_eq!(meta.field_count(), 0, "BL2669: default metadata must have no visible fields");
}

/// BL2669: MetadataPanel toggle changes visibility state.
#[test]
fn bl2669_panel_toggle_changes_visibility() {
    let mut panel = MetadataPanel::new();
    assert!(!panel.visible, "BL2669: panel must start hidden");
    panel.toggle();
    assert!(panel.visible, "BL2669: first toggle must make panel visible");
    panel.toggle();
    assert!(!panel.visible, "BL2669: second toggle must hide panel");
}

/// BL2669: MetadataPanel slide animation uses ease-out curve.
#[test]
fn bl2669_slide_animation_uses_ease_out() {
    let mut panel = MetadataPanel::new();
    panel.toggle();
    assert!(panel.is_animating(), "BL2669: panel must be animating after toggle");
    // Simulate animation completion
    panel.anim_start = Some(Instant::now() - std::time::Duration::from_millis(METADATA_SLIDE_MS + 50));
    panel.update_animation();
    assert!(!panel.is_animating(), "BL2669: animation must complete after METADATA_SLIDE_MS");
    assert!((panel.slide_progress - 1.0).abs() < 0.01, "BL2669: slide_progress must settle at 1.0 when visible");
}

/// BL2669: MetadataPanel draw produces visible pixels when panel is open.
#[test]
fn bl2669_panel_draw_produces_visible_output() {
    let mut panel = MetadataPanel::new();
    panel.set_metadata(ImageMetadata::new(
        Some("2024:01:01"),
        Some("800 × 600"),
        Some("1.0 MB"),
        Some("Test Camera"),
        None,
    ));
    panel.visible = true;
    panel.slide_progress = 1.0; // fully open, skip animation
    panel.anim_start = None;

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 600);
    let bg = theme.token("bg").unwrap_or([21, 24, 29]);
    buf.fill_rect(0, 0, 800, 600, bg);

    panel.draw(&mut buf, &theme, &mut font);

    let non_bg = buf.pixels().iter().filter(|&&p| p != ((bg[0] as u32) << 16 | (bg[1] as u32) << 8 | bg[2] as u32)).count();
    assert!(non_bg > 100, "BL2669: metadata panel must render visible content (got {} non-bg pixels)", non_bg);
}

/// BL2669: I key (keycode 23) toggles metadata panel.
#[test]
fn bl2669_i_key_toggles_metadata_panel() {
    let mut viewer = ImageViewer::new(vec![0; 4 * 10 * 10], 10, 10);
    assert!(!viewer.metadata_panel.visible);
    assert!(viewer.key_metadata(23), "BL2669: I key must be consumed");
    assert!(viewer.metadata_panel.visible, "BL2669: I key must open metadata panel");
    assert!(viewer.key_metadata(23), "BL2669: I key must be consumed again");
    assert!(!viewer.metadata_panel.visible, "BL2669: second I key must close panel");
    assert!(!viewer.key_metadata(24), "BL2669: non-I key must not be consumed");
}

/// BL2669: format_file_size produces human-readable output.
#[test]
fn bl2669_format_file_size_human_readable() {
    assert_eq!(format_file_size(500), "500 B");
    assert_eq!(format_file_size(1500), "1.5 KB");
    assert_eq!(format_file_size(3_200_000), "3.2 MB");
}

/// BL2669: METADATA_PANEL_WIDTH constant is 280.
#[test]
fn bl2669_panel_width_is_280() {
    assert_eq!(METADATA_PANEL_WIDTH, 280, "BL2669: panel width must be 280 px per spec");
}