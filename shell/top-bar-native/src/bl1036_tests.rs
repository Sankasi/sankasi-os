/// BL1036: Top bar user avatar — circular 20 px avatar from AccountsService
/// replaces outline glyph. Headless render tests assert circular clip and
/// correct dimensions by exercising blit_avatar_circle (the same code path
/// draw_user_button uses when state.system.avatar_path is set).
use super::*;
use tiny_skia::Pixmap;

fn write_test_png(path: &std::path::Path, w: u32, h: u32, rgb: [u8; 3]) {
    let f = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(f, w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut wr = enc.write_header().unwrap();
    let data: Vec<u8> = (0..w * h).flat_map(|_| rgb).collect();
    wr.write_image_data(&data).unwrap();
}

fn pixel_alpha(pm: &Pixmap, x: u32, y: u32) -> u8 {
    pm.pixel(x, y).map(|p| p.alpha()).unwrap_or(0)
}

/// BL1036 §1: avatar renders as a 20 px diameter circle with circular clip.
/// Pixels at the bounding-box corners must be fully transparent (clipped),
/// while the centre pixel must be opaque and carry the source image colour.
#[test]
fn bl1036_avatar_is_circular_20px_with_clip() {
    let dir = std::env::temp_dir().join(format!("bl1036-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let png_path = dir.join("avatar.png");
    // Use a distinctive colour so we can verify the image was actually blitted.
    write_test_png(&png_path, 64, 64, [220, 40, 40]);

    for scale in [1.0_f32, 2.0] {
        let size = 20.0_f32;
        let pad = 4.0_f32;
        let dim = ((size + pad * 2.0) * scale) as u32;
        let mut pm = Pixmap::new(dim, dim).unwrap();
        let ok = blit_avatar_circle(&mut pm, pad, pad, size, png_path.to_str().unwrap(), scale, [80, 85, 93]);
        assert!(ok, "BL1036: avatar must load at {}x", scale);

        let px = |v: f32| (v * scale) as u32;

        // Centre of the 20px circle must be opaque and reddish (source image).
        let cx = px(pad + size / 2.0);
        let cy = px(pad + size / 2.0);
        let centre = pm.pixel(cx, cy).expect("BL1036: centre pixel");
        assert_eq!(centre.alpha(), 255, "BL1036: centre must be opaque at {}x", scale);
        assert!(centre.red() > 150 && centre.green() < 100,
            "BL1036: centre must show source image colour at {}x, got ({},{},{})",
            scale, centre.red(), centre.green(), centre.blue());

        // All four bounding-box corners are outside the inscribed circle and
        // must remain fully transparent — proving circular clip, not square.
        for (lx, ly) in [(pad, pad), (pad + size - 1.0, pad),
                          (pad, pad + size - 1.0), (pad + size - 1.0, pad + size - 1.0)] {
            assert_eq!(pixel_alpha(&pm, px(lx), px(ly)), 0,
                "BL1036: corner ({},{}) must be clipped at {}x", lx, ly, scale);
        }

        // No pixels drawn outside the 20×20 logical bounding box.
        for yy in 0..pm.height() {
            for xx in 0..pm.width() {
                let fx = xx as f32 / scale;
                let fy = yy as f32 / scale;
                if fx < pad - 0.5 || fx > pad + size + 0.5
                    || fy < pad - 0.5 || fy > pad + size + 0.5 {
                    assert_eq!(pixel_alpha(&pm, xx, yy), 0,
                        "BL1036: stray pixel at ({},{}) outside 20px box at {}x", xx, yy, scale);
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// BL1036 §2: avatar dimensions are exactly 20 logical pixels regardless of
/// source image size. A 128×128 source and a 32×32 source both produce the
/// same 20px output, confirming the AccountsService icon is scaled to spec.
#[test]
fn bl1036_avatar_is_20px_regardless_of_source_size() {
    let dir = std::env::temp_dir().join(format!("bl1036-sz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    for (label, src_dim) in [("small", 32u32), ("large", 128u32)] {
        let png_path = dir.join(format!("{label}.png"));
        write_test_png(&png_path, src_dim, src_dim, [40, 180, 60]);

        let size = 20.0_f32;
        let mut pm = Pixmap::new(28, 28).unwrap();
        let ok = blit_avatar_circle(&mut pm, 4.0, 4.0, size, png_path.to_str().unwrap(), 1.0, [70, 75, 83]);
        assert!(ok, "BL1036: {label} source must load");

        // Scan for the horizontal extent of non-transparent pixels at the
        // vertical centre of the avatar (y = 4 + 10 = 14).
        let cy = 14u32;
        let mut min_x = u32::MAX;
        let mut max_x = 0u32;
        for xx in 0..pm.width() {
            if pixel_alpha(&pm, xx, cy) > 0 {
                min_x = min_x.min(xx);
                max_x = max_x.max(xx);
            }
        }
        let measured_width = max_x - min_x + 1;
        // Allow ±1px tolerance for anti-aliased border ring.
        assert!((measured_width as i32 - 20).unsigned_abs() <= 1,
            "BL1036: {label} source must produce 20px width, got {measured_width}px");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// BL1036 §3: the 1px border ring is present around the circular avatar,
/// confirming the spec's "1 px border ring" requirement. A pixel at the
/// circle's edge midpoint must carry the border colour, not the image colour.
#[test]
fn bl1036_avatar_has_1px_border_ring() {
    let dir = std::env::temp_dir().join(format!("bl1036-ring-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let png_path = dir.join("face.png");
    // Bright green image so the red border is distinguishable.
    write_test_png(&png_path, 64, 64, [40, 220, 40]);

    let border: [u8; 3] = [200, 50, 50];
    let mut pm = Pixmap::new(28, 28).unwrap();
    let ok = blit_avatar_circle(&mut pm, 4.0, 4.0, 20.0, png_path.to_str().unwrap(), 1.0, border);
    assert!(ok, "BL1036: avatar must load for ring check");

    // Left-edge midpoint of the circle (x=4, y=14) should be the border colour.
    let edge = pm.pixel(4, 14).expect("BL1036: edge pixel");
    assert!(edge.red() > 150 && edge.green() < 100,
        "BL1036: left edge must be border colour, got ({},{},{})",
        edge.red(), edge.green(), edge.blue());

    // Right-edge midpoint (x=23, y=14) should also be the border colour.
    let edge_r = pm.pixel(23, 14).expect("BL1036: right edge pixel");
    assert!(edge_r.red() > 150 && edge_r.green() < 100,
        "BL1036: right edge must be border colour, got ({},{},{})",
        edge_r.red(), edge_r.green(), edge_r.blue());
    let _ = std::fs::remove_dir_all(&dir);
}