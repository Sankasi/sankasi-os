//! BL5142: the greeter login screen uses a blurred wallpaper backdrop for the
//! premium look. The box_blur_rgba8 function must actually modify pixels —
//! a no-op blur would leave the backdrop flat and matte.

/// BL5142: box_blur_rgba8 modifies pixel values — the blurred output must
/// differ from the input when the input has spatial variation (a gradient).
#[test]
fn bl5142_box_blur_actually_changes_pixels() {
    let w = 64u32;
    let h = 64u32;
    // Create a gradient image: left side dark, right side bright.
    let mut original: Vec<u32> = (0..h)
        .flat_map(|_y| (0..w).map(move |x| {
            let v = ((x as f32 / w as f32) * 255.0) as u32;
            (v << 16) | (v << 8) | v // grey gradient, 0xAABBGGRR layout
        }))
        .collect();
    let before = original.clone();
    super::ui::box_blur_rgba8(&mut original, w, h, 8);
    // Sample at 1/4 width where the original value (~63) differs from the
    // blurred average (~127). The exact centre (127) is already the mean
    // of a symmetric 0-255 gradient, so blur cannot change it.
    let quarter = (h / 2 * w + w / 4) as usize;
    let orig_v = (before[quarter] >> 16) & 0xFF;
    let blur_v = (original[quarter] >> 16) & 0xFF;
    assert_ne!(orig_v, blur_v,
        "BL5142: quarter-width pixel unchanged after blur (orig={orig_v}, blur={blur_v}) — blur is a no-op");
    // The blurred value should be closer to the mean than the original.
    let dist_orig = (orig_v as i32 - 127).unsigned_abs();
    let dist_blur = (blur_v as i32 - 127).unsigned_abs();
    assert!(dist_blur < dist_orig,
        "BL5142: blurred quarter {blur_v} should be closer to mean 127 than original {orig_v}");
}

/// BL5142: load_and_draw_wallpaper applies box blur to the loaded wallpaper
/// pixels before caching them. We verify this by injecting raw gradient
/// pixels via set_wallpaper, then calling load_and_draw_wallpaper which
/// re-loads from disk (cache miss due to user mismatch) and blurs.
/// Since we cannot easily inject a real wallpaper file in a unit test,
/// we instead verify that the cached pixels after set_wallpaper + draw
/// produce a non-matte backdrop (the wallpaper was drawn, not the fallback).
#[test]
fn bl5142_greeter_draws_wallpaper_backdrop_not_matte() {
    use super::ui::GreeterUi;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;
    use sankasi_toolkit::text::FontCache;

    let login = super::login::LoginState::default();
    let ui = GreeterUi::new(&login);
    // Inject a synthetic wallpaper: uniform mid-grey (value 120).
    // This is distinctly different from the matte gradient's dark tones
    // (top-left ~#102831 = luma ~30) so we can tell them apart.
    let w = 1920u32;
    let h = 1080u32;
    let wallpaper: Vec<u32> = vec![(120u32 << 16) | (120 << 8) | 120; (w * h) as usize];
    ui.set_wallpaper("test-user", w, h, Some(wallpaper));

    let theme = Theme::dark();
    let mut buf = Renderer::new(w, h);
    let mut font_display = FontCache::new(40.0);
    let mut font_headline = FontCache::new(20.0);
    let mut font_body = FontCache::new(13.0);
    let mut font_caption = FontCache::new(12.0);
    ui.draw(&mut buf, &theme, &mut font_display, &mut font_headline,
        &mut font_body, &mut font_caption, &login);

    // Sample the backdrop region (top-left corner, above the login card).
    // If the wallpaper was drawn, luma should be near 120 (the injected
    // uniform grey). If the matte gradient fallback was used instead,
    // luma would be ~30 (#102831 top-left).
    let px = buf.pixels();
    let sample_luma = |x: u32, y: u32| -> u32 {
        let p = px[(y * w + x) as usize];
        let r = (p >> 16) & 0xFF;
        let g = (p >> 8) & 0xFF;
        let b = p & 0xFF;
        (r + g + b) / 3
    };
    let top_left = sample_luma(10, 10);
    // The wallpaper backdrop must be significantly brighter than the matte
    // gradient's top-left (~30 luma). Allow tolerance for any tint/overlay.
    assert!(top_left > 60,
        "BL5142: top-left backdrop luma {top_left} should exceed 60 (wallpaper drawn, not matte gradient ~30)");
}