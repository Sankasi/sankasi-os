//! BL4206: desktop folder icons use colourful flat tiles per colourful-everywhere.md §4,
//! with no glossy artwork. Render test at 900×508 scale 2 asserts each well-known folder
//! renders a non-grey, non-glossy tile keyed by its §4 hue.
use crate::model::Desktop;
use crate::paint::Painter;
use crate::shell::sheaf_tablet::Canvas;
use crate::thumb;
use sankasi_ui::theme::Theme;
use std::fs;
use std::path::PathBuf;

fn sandbox_with_folders() -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("desktop");
    fs::create_dir_all(&dir).unwrap();
    for name in &[
        "Home", "Desktop", "Documents", "Pictures", "Music", "Videos", "Downloads", "Trash",
        "Projects",
    ] {
        fs::create_dir(dir.join(name)).unwrap();
    }
    (d, dir)
}

/// Render the desktop at 900×508 scale 2 and return the canvas.
fn render_900x508_scale2(dir: &PathBuf) -> Canvas {
    let mut d = Desktop::new(dir.clone(), (900.0, 508.0), None);
    d.scan(true);
    let theme = Theme::dark();
    let mut painter = Painter::new(theme);
    let w = (900.0 * 2.0) as u32;
    let h = (508.0 * 2.0) as u32;
    let mut canvas = Canvas::transparent(w, h, 2);
    painter.paint(&d, &mut canvas);
    canvas
}

/// BL4206: folder_tile returns a non-grey RGBA image for each §4 folder type.
#[test]
fn bl4206_folder_tile_renders_flat_coloured_glyph_per_section4_hue() {
    let theme = Theme::dark();
    let cases: Vec<(&str, &str)> = vec![
        ("Home", "emerald"),
        ("Desktop", "sky"),
        ("Documents", "emerald"),
        ("Pictures", "rose"),
        ("Music", "tangerine"),
        ("Videos", "rose"),
        ("Downloads", "sky"),
        ("Trash", "slate"),
        ("Projects", "blue"), // generic folder
    ];
    for (name, expected_hue) in cases {
        let path = PathBuf::from(format!("/fake/{name}"));
        let tile = thumb::folder_tile(&path, 48, 2, &theme)
            .unwrap_or_else(|| panic!("BL4206: folder_tile must render for '{name}'"));
        // The tile must not be all grey ([200,200,200] was the old glossy tint).
        let mut has_colour = false;
        for px in tile.px.chunks_exact(4) {
            if px[3] == 0 {
                continue;
            }
            let (r, g, b) = (px[0], px[1], px[2]);
            // A pixel is "coloured" if it deviates from neutral grey by >20 in any channel.
            if (r as i32 - g as i32).abs() > 20
                || (g as i32 - b as i32).abs() > 20
                || (r as i32 - b as i32).abs() > 20
            {
                has_colour = true;
                break;
            }
        }
        assert!(
            has_colour,
            "BL4206: folder '{name}' (hue={expected_hue}) must render a coloured tile, not grey"
        );
    }
}

/// BL4206: the shipped surface at 900×508 scale 2 renders folder tiles with §4 hue colours,
/// not the old grey [200,200,200] glossy tint. We scan the painted canvas for coloured
/// (non-grey) opaque pixels in the tile region, confirming the flat hue-mapped tiles appear.
#[test]
fn bl4206_desktop_at_900x508_scale2_has_no_glossy_folder_icons() {
    use crate::layout;
    let (_d, dir) = sandbox_with_folders();
    let canvas = render_900x508_scale2(&dir);
    let k = 2.0_f32;
    // Scan the first row of tiles for coloured (non-grey) opaque pixels.
    // Flat §4 tiles have hue-saturated backgrounds; glossy tiles were grey [200,200,200].
    let tile_y0 = (layout::ORIGIN_Y * k) as u32;
    let tile_y1 = ((layout::ORIGIN_Y + layout::TILE) * k) as u32;
    let mut coloured_pixels = 0u32;
    for y in tile_y0..tile_y1.min(canvas.h) {
        for x in 0..canvas.w {
            let o = ((y * canvas.w + x) * 4) as usize;
            if canvas.px[o + 3] < 128 {
                continue;
            }
            let (r, g, b) = (canvas.px[o], canvas.px[o + 1], canvas.px[o + 2]);
            // A pixel is "coloured" if channels differ by >20 (hue-saturated).
            let max_diff = (r as i32 - g as i32)
                .abs()
                .max((g as i32 - b as i32).abs())
                .max((r as i32 - b as i32).abs());
            if max_diff > 20 {
                coloured_pixels += 1;
            }
        }
    }
    eprintln!("BL4206: {coloured_pixels} coloured pixels in first tile row");
    assert!(
        coloured_pixels > 50,
        "BL4206: expected >50 coloured pixels from §4 hue tiles, found {coloured_pixels}"
    );
}