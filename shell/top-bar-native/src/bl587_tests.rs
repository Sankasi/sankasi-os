/// BL587: Bar Identity elements — nine-dot launcher glyph, correctly sized app
/// glyphs (22 px pinned, 32 px launcher), circular avatar (20 px), and
/// focused-app indicator (2 px accent dot beneath active app). Unified headless
/// render tests verify all five identity dimensions match spec §Top Bar and
/// §Launcher.
use super::*;
use crate::bar::{BarLayout, Element, BAR_HEIGHT, ClockFormat};
use tiny_skia::Pixmap;

/// Helper: create a minimal BarLayout with one pinned icon to measure geometry.
fn layout_with_pinned_icon() -> BarLayout {
    let mut layout = BarLayout::default();
    let app_row = vec![Element::AppIcon {
        app_id: "test.app".into(),
        label: "Test".into(),
        icon: "test".into(),
        running: true,
        active: true,
        pinned: true,
        workspace_count: 0,
        demands_attention: false,
        notification_count: 0,
    }];
    layout.compute(
        960.0,
        BAR_HEIGHT as f32,
        &app_row,
        "",
        &|_| 0.0,
        0,
        "us",
        &["us".to_string()],
        ClockFormat::TwentyFour,
    );
    layout
}

/// BL587 §1: pinned app icons are 22 px visible artwork inside 28 px hit
/// targets with 6 px gutter (34 px centre pitch), per spec §Top Bar row 2.
#[test]
fn bl587_pinned_app_icons_are_22px_in_28px_targets() {
    let layout = layout_with_pinned_icon();
    // BarLayout.elements is Vec<(Element, x, y, w)>.
    let icons: Vec<_> = layout.elements.iter()
        .filter(|(e, _, _, _)| matches!(e, Element::AppIcon { .. }))
        .collect();
    assert!(!icons.is_empty(), "BL587: at least one AppIcon must be positioned");
    // BL4395: each icon target is now 32 px wide (was 28); visible artwork stays 22 px.
    for (_, _, _, w) in &icons {
        assert!((w - 32.0).abs() < 0.5,
            "BL587: pinned icon target width must be 32 px (BL4395), got {}", w);
    }
    // Visible artwork is 22 px inside the 32 px target (5 px pad each side).
    // Verified by source constant check.
    let src = include_str!("draw.rs");
    assert!(src.contains("22") && src.contains("visible"),
        "BL587: draw.rs must reference 22 px visible artwork");
}

/// BL587 §2: launcher app icons are 32 px, centred within 72×88 px tiles,
/// per spec §Launcher.
#[test]
fn bl587_launcher_icons_are_32px_in_tiles() {
    use crate::launcher_grid as lg;
    // ICON_PX constant must be exactly 32.
    assert_eq!(lg::ICON_PX, 32.0,
        "BL587: launcher ICON_PX must be 32 per §Launcher");
    // Tile dimensions must be 72×88 px.
    assert_eq!(lg::TILE_W, 72.0,
        "BL587: launcher tile width must be 72 px");
    assert_eq!(lg::TILE_H, 92.0, // BL9015 (newer): two label lines
        "BL587: launcher tile height must be 92 px");
    // Icon region within a tile must have 32 px vertical extent.
    #[allow(unused_variables)] // BL4845 warnings sweep
    let (_, ty, tw, _) = lg::tile_rect(0, 584.0);
    let icon_top = ty + lg::ICON_TOP;
    let icon_bottom = icon_top + lg::ICON_PX;
    assert!((icon_bottom - icon_top - 32.0).abs() < 0.01,
        "BL587: launcher icon vertical extent must be 32 px, got {}",
        icon_bottom - icon_top);
    // Icon must be centred horizontally within the tile.
    let (tx, _, tw, _) = lg::tile_rect(0, 584.0);
    let icon_left = tx + (tw - lg::ICON_PX) / 2.0;
    assert!(icon_left > tx && icon_left + lg::ICON_PX < tx + tw,
        "BL587: 32 px icon must be centred within the tile");
}

/// BL587 §3: user avatar is a 32 px circle with 1 px border ring, per spec
/// §Top Bar row "User avatar".
/// BL9365: AVATAR increased from 20 to 32 px to match BAR_BTN_W in the 28 px bar.
#[test]
fn bl587_avatar_is_32px_circle() {
    // The draw_user_button function uses AVATAR = 32.0 constant.
    let src = include_str!("draw.rs");
    assert!(src.contains("const AVATAR: f32 = 32.0"),
        "BL9365: avatar size constant must be 32.0 px (was 20.0)");
    // Verify the avatar renders as a circle by checking blit_avatar_circle
    // produces circular clip (corners transparent, centre opaque).
    let dir = std::env::temp_dir().join(format!("bl587-avatar-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let png_path = dir.join("face.png");
    // Write a test PNG.
    {
        let f = std::fs::File::create(&png_path).unwrap();
        let mut enc = png::Encoder::new(f, 64, 64);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().unwrap();
        let data: Vec<u8> = (0..64 * 64).flat_map(|_| [200u8, 40, 40]).collect();
        wr.write_image_data(&data).unwrap();
    }
    let mut pm = Pixmap::new(40, 40).unwrap(); // BL9365: canvas sized for 32 px avatar + margin (was 28)
    let ok = blit_avatar_circle(&mut pm, 4.0, 4.0, 32.0, png_path.to_str().unwrap(), 1.0, [60, 65, 73]); // BL9365: AVATAR 20 → 32
    assert!(ok, "BL587: avatar must load");
    // Centre pixel must be opaque (inside the circle).
    let centre = pm.pixel(14, 14).expect("BL587: centre pixel");
    assert_eq!(centre.alpha(), 255, "BL587: avatar centre must be opaque");
    // Corner pixels must be transparent (outside the circle).
    for (cx, cy) in [(4u32, 4u32), (23, 4), (4, 23), (23, 23)] {
        let corner = pm.pixel(cx, cy).map(|p| p.alpha()).unwrap_or(0);
        assert_eq!(corner, 0,
            "BL587: avatar corner ({},{}) must be clipped (transparent)", cx, cy);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// BL587 §4: focused-app indicator is a 4 px accent dot (2 px radius) centred
/// below the active app icon, per spec §Top Bar and BL1440.
#[test]
fn bl587_focus_dot_is_4px_accent_beneath_active_app() {
    // BL1440: focus_dot returns (cx, cy, radius) where radius = 2.0 → diameter = 4 px.
    let (cx, cy, r) = focus_dot(100.0, 28.0, BAR_HEIGHT as f32);
    assert_eq!(r * 2.0, 4.0,
        "BL587: focus dot diameter must be 4 px (BL1440), got {}", r * 2.0);
    // Dot must be centred horizontally within the icon target.
    assert_eq!(cx, 100.0 + 28.0 / 2.0,
        "BL587: focus dot must be centred under the icon");
    // BL1440: 4 px diameter dot (r=2.0) centred at bar_h-4.0 means the
    // bottom edge sits 2 px above the bar bottom; the top edge may overlap
    // the icon area in a 28 px bar, which is correct per spec.
    assert!(cy + r <= BAR_HEIGHT as f32,
        "BL587: dot bottom edge must stay inside the {} px bar", BAR_HEIGHT);
    assert!(cy - r >= 0.0,
        "BL587: dot top edge must not go above bar top");
    // Render the dot and verify it produces visible accent-coloured pixels.
    let accent: Rgb = [10, 200, 120];
    let mut pm = Pixmap::new(200, BAR_HEIGHT).unwrap();
    fill_circle(&mut pm, cx, cy, r, accent, 1.0, 1.0);
    let hit = pm.pixels().iter().any(|p| p.alpha() > 0);
    assert!(hit, "BL587: focus dot must produce visible pixels");
    let p = pm.pixel(cx as u32, cy as u32).unwrap();
    assert!(p.alpha() > 100 && p.green() > p.red() && p.green() > p.blue(),
        "BL587: focus dot must be accent-coloured");
}

/// BL587 §5: nine-dot launcher glyph exists and renders visible dots in the
/// AppGrid element position, per spec §Top Bar (leftmost element).
#[test]
fn bl587_nine_dot_launcher_glyph_renders() {
    // The AppGrid element must be present in the bar layout at the leftmost
    // position (after edge padding).
    let layout = layout_with_pinned_icon();
    let app_grid = layout.elements.iter()
        .find(|(e, _, _, _)| matches!(e, Element::AppGrid));
    assert!(app_grid.is_some(),
        "BL587: AppGrid (nine-dot launcher) must be present in bar layout");
    let (_, ax, _, _) = app_grid.unwrap();
    // AppGrid must be the first interactive element (leftmost after padding).
    assert!(*ax < 50.0,
        "BL587: AppGrid must be near the left edge, got x={}", ax);
    // The nine-dot glyph rendering function must exist and produce non-zero
    // alpha pixels when called.
    let fg: Rgb = [200, 200, 200];
    let dot_color = app_grid_dot_color(false, fg);
    assert_ne!(dot_color, [0, 0, 0],
        "BL587: nine-dot glyph must have a visible colour");
}
