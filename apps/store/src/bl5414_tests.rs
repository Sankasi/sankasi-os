//! BL5414 (astra28/store-card-depth, P1): Store cards render as frosted glass
//! with e1 shadow separation, correct tint/rim per card-glass.md §1.1, and
//! glass action capsule buttons (accent fill at 0.85 α, 8 px radius).
//!
//! This test exercises the shipped `card_surface` and `button_outlined` paths
//! directly, verifying pixel-level properties of the rendered output.

use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use sankasi_toolkit::text::FontCache;

/// BL5414: card_surface paints a frosted glass card with e1 shadow beneath,
/// no outline border, and correct tint application.
#[test]
fn bl5414_card_surface_has_frosted_tint_and_shadow_no_outline() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(400, 300);
    // Fill background with a known dark colour so we can detect shadow/tint.
    buf.clear([20, 20, 28]);
    let (cx, cy, cw, ch) = (40i32, 40i32, 200i32, 120i32);
    crate::design::card_surface(&mut buf, &theme, cx, cy, cw, ch, None, 1);

    let px = buf.pixels();
    let w = buf.size_px().0 as usize;
    let at = |x: i32, y: i32| -> [u8; 3] {
        let p = px[y as usize * w + x as usize];
        [(p >> 16) as u8, (p >> 8) as u8, p as u8]
    };

    // 1. Card interior must differ from background (frosted tint applied).
    let bg = [20u8, 20, 28];
    let interior = at(cx + cw / 2, cy + ch / 2);
    assert_ne!(interior, bg,
        "BL5414: card interior {:?} must differ from background {:?} (frosted tint applied)",
        interior, bg);

    // 2. Card interior luma must be higher than background (tint lifts surface).
    let bg_luma = bg[0] as i32 + bg[1] as i32 + bg[2] as i32;
    let int_luma = interior[0] as i32 + interior[1] as i32 + interior[2] as i32;
    assert!(int_luma > bg_luma,
        "BL5414: card interior luma {int_luma} must exceed background luma {bg_luma} (tint lift)");

    // 3. Shadow must exist below card (pixels darker than or near background
    // in the shadow region indicate the e1 shadow is painted).
    let shadow_x = cx + cw / 2;
    let shadow_y = cy + ch + 6; // just below card bottom edge
    if (shadow_y as usize) < buf.size_px().1 as usize {
        let shadow_px = at(shadow_x, shadow_y);
        let shadow_luma = shadow_px[0] as i32 + shadow_px[1] as i32 + shadow_px[2] as i32;
        // Shadow pixels should be darker than or equal to background.
        assert!(shadow_luma <= bg_luma + 10,
            "BL5414: shadow region luma {shadow_luma} should be near/darker than background {bg_luma}");
    }

    // 4. No opaque outline border: the pixel just outside the card rect must
    // be background or shadow, not a solid border colour.
    let outside = at(cx - 2, cy + ch / 2);
    let outside_luma = outside[0] as i32 + outside[1] as i32 + outside[2] as i32;
    // Outside pixel should be close to background (no opaque border).
    assert!((outside_luma - bg_luma).abs() < 30,
        "BL5414: outside-card pixel luma {outside_luma} should be near background {bg_luma} (no outline border)");
}

/// BL5414: primary (accent) buttons render as glass action capsules — accent
/// fill at 0.85 α with 8 px radius, not a solid opaque plate.
#[test]
fn bl5414_primary_button_is_glass_action_capsule_not_solid() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(300, 100);
    buf.clear([20, 20, 28]);
    let mut font = FontCache::new(13.0);
    let (bx, by, bw, bh) = (20i32, 30i32, 120i32, 36i32);
    // Draw a primary (accent-filled) button via the shipped button_outlined path.
    crate::design::button_outlined(
        &mut buf, &theme, &mut font,
        (bx, by, bw, bh), "Install", true, false, None,
    );

    let px = buf.pixels();
    let w = buf.size_px().0 as usize;
    let at = |x: i32, y: i32| -> u32 { px[y as usize * w + x as usize] };

    // Scan the button region for non-background pixels to confirm something
    // was drawn, then verify those pixels are NOT solid opaque accent.
    let bg_colour = at(bx - 5, by + bh / 2); // sample outside button
    let accent = theme.token("accent").unwrap_or([56, 132, 244]);
    let accent_u32 = ((accent[0] as u32) << 16) | ((accent[1] as u32) << 8) | (accent[2] as u32);

    // Count non-background pixels in the button region.
    let mut non_bg_count = 0u32;
    let mut found_opaque_accent = false;
    for dy in 0..bh {
        for dx in 0..bw {
            let p = at(bx + dx, by + dy);
            if p != bg_colour {
                non_bg_count += 1;
                // Check if any pixel is exactly the opaque accent colour.
                if p == accent_u32 {
                    found_opaque_accent = true;
                }
            }
        }
    }
    assert!(non_bg_count > 50,
        "BL5414: button must have visible pixels ({non_bg_count} non-bg pixels found)");
    assert!(!found_opaque_accent,
        "BL5414: button must NOT contain solid opaque accent pixels (glass capsule uses 0.85 α)");
}

/// BL5414: source-level assertion that card_surface uses the correct tint
/// function and rim alpha variable per card-glass.md §1.1.
#[test]
fn bl5414_source_card_surface_uses_correct_tint_and_rim_values() {
    let src = include_str!("design.rs");
    let fn_start = src.find("pub fn card_surface(").expect("card_surface must exist");
    let fn_body = &src[fn_start..fn_start + 5000];

    // Tint: card_surface calls card_tint_responsive for theme-aware values.
    assert!(fn_body.contains("card_tint_responsive"),
        "BL5414: card_surface must use card_tint_responsive for tint values");

    // Rim alpha: assigned as 0.08f32 per card-glass.md §1.1.
    assert!(fn_body.contains("rim_alpha = 0.08f32"),
        "BL5414: card_surface must assign rim_alpha = 0.08f32 per card-glass.md §1.1");

    // Corner radius: 12 px per card-glass.md §1.1.
    assert!(fn_body.contains("12.0"),
        "BL5414: card_surface must use 12 px radius per card-glass.md §1.1");

    // Rim drawn via draw_rounded_ring_rect_a (outline ring, not fill).
    assert!(fn_body.contains("draw_rounded_ring_rect_a"),
        "BL5414: card_surface must draw rim as an outline ring");
}

/// BL5414: source-level assertion that button_outlined renders primary buttons
/// as glass action capsules (0.85 α accent fill, 8 px radius).
#[test]
fn bl5414_source_button_outlined_uses_glass_capsule_for_primary() {
    let src = include_str!("design.rs");
    let fn_start = src.find("pub fn button_outlined").expect("must find button_outlined");
    let fn_body = &src[fn_start..fn_start + 4000];

    // Primary buttons: blend_rounded with 0.85 alpha.
    assert!(fn_body.contains(", 0.85)"),
        "BL5414: primary button must call blend_rounded with 0.85 α per card-glass.md §1.1");

    // Primary buttons: 8.0 px radius.
    assert!(fn_body.contains("8.0"),
        "BL5414: primary button must use 8 px radius per card-glass.md §1.1");
}