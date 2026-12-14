//! BL5178 (loop47/material-rims-shadows): pixel tests proving the Liquid Glass rim
//! highlight and bottom inner shadow are applied to vibrancy regions on the CPU path.
//! The compositor's motion.rs dispatches `liquid_surface_lights` after every
//! `draw_vibrancy` call, so popovers, launcher, notifications, cards and window
//! bodies all carry the same curved rim + soft shadow finish as lock_card and CC.

/// Render a synthetic vibrancy region through the CPU draw_vibrancy + liquid_surface_lights
/// path and assert the rim highlight brightens the top-left edge and the bottom shadow
/// darkens the bottom edge relative to the region interior.
#[test]
fn bl5178_cpu_vibrancy_region_has_rim_highlight_and_bottom_shadow() {
    use crate::shell::glass;

    let (w, h) = (200u32, 120u32);
    // A dark backdrop simulates a typical wallpaper region so the rim's white
    // blend creates measurable luminance contrast against the frosted output.
    let backdrop: Vec<u8> = vec![40u8; (w * h * 4) as usize];
    // Output buffer initialised to black.
    let mut pixels = vec![0u8; (w * h * 4) as usize];

    let region = crate::state::Rect { x: 20, y: 10, width: 160, height: 100 };
    let tint = [16u8, 16, 22];
    let alpha = 0.40f32;
    let saturate = 1.5f32;
    let blur_r = 28u32;
    let scale = 1u32;
    let lift = 0.0f32;
    let highlight = 0.0f32;
    let adapt = (true, (0.0f32, 0.0f32, 0.0f32)); // dark mode, no adapt

    // Draw the vibrancy region (popover material).
    glass::draw_vibrancy(
        &mut pixels,
        &backdrop,
        w,
        h,
        region,
        0,
        blur_r,
        saturate,
        tint,
        alpha,
        highlight,
        scale,
        lift,
        adapt,
        1, // BL9175: popover material (uniform tint, no edge zone)
    );

    // Apply rim and shadow — this is what motion.rs now does after draw_vibrancy.
    let rx = region.x.max(0) as u32;
    let ry = region.y.max(0) as u32;
    let rw = region.width.min(w.saturating_sub(rx));
    let rh = region.height.min(h.saturating_sub(ry));
    let rad = (rw.min(rh) / 4).max(1);
    glass::liquid_surface_lights(&mut pixels, w, h, (rx, ry, rw, rh), rad, "popover", true);

    // Sample luminance at three points:
    //   - top-left interior (just inside the rim): should be brighter due to rim highlight
    //   - centre interior: baseline
    //   - bottom interior (just above the bottom edge): should be darker due to bottom shadow
    let lum = |x: u32, y: u32| -> f64 {
        let idx = ((y * w + x) * 4) as usize;
        let r = pixels[idx] as f64;
        let g = pixels[idx + 1] as f64;
        let b = pixels[idx + 2] as f64;
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };

    // The rim highlight is a 2 px inner band along the rounded-rect SDF edge.
    // Scan the left edge just below the corner arc where the SDF boundary falls.
    let centre_lum = lum(rx + rw / 2, ry + rh / 2);
    let mut top_left_lum = 0.0f64;
    for dy in 0..10u32 {
        for dx in 0..3u32 {
            let lx = rx + dx;
            let ly = ry + rad + dy;
            if lx < w && ly < h {
                top_left_lum = top_left_lum.max(lum(lx, ly));
            }
        }
    }
    // The bottom shadow reaches 10 px up from the edge; scan the bottom-centre region.
    let mut bottom_lum = f64::MAX;
    for dy in 0..6u32 {
        for dx in (rw / 4)..(3 * rw / 4) {
            let lx = rx + dx;
            let ly = ry + rh - 1 - dy;
            if lx < w && ly < h {
                bottom_lum = bottom_lum.min(lum(lx, ly));
            }
        }
    }

    // The rim highlight must make the top-left measurably brighter than centre.
    assert!(
        top_left_lum > centre_lum + 1.0,
        "BL5178: rim highlight not detected — top-left lum {:.1} should exceed centre {:.1}",
        top_left_lum,
        centre_lum,
    );
    // The bottom shadow must make the bottom measurably darker than centre.
    assert!(
        bottom_lum < centre_lum - 1.0,
        "BL5178: bottom shadow not detected — bottom lum {:.1} should be below centre {:.1}",
        bottom_lum,
        centre_lum,
    );
}

/// Verify that materials without rim_light tokens produce no rim effect (the API
/// gracefully no-ops when the token is absent). This guards against accidentally
/// applying rim to surfaces that shouldn't have it.
#[test]
fn bl5178_material_without_rim_token_produces_no_rim_effect() {
    use crate::shell::glass;

    let (w, h) = (100u32, 80u32);
    let mut pixels = vec![100u8; (w * h * 4) as usize];
    let before = pixels.clone();

    // "hud" has no rim_light token in design/tokens.json.
    glass::liquid_surface_lights(&mut pixels, w, h, (10, 10, 80, 60), 12, "hud", true);

    // Pixels should be unchanged — no rim or shadow applied.
    assert_eq!(pixels, before, "BL5178: material without rim_light token must not alter pixels");
}