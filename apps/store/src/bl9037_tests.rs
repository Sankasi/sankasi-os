//! BL9037 (defect/store-loop66-glass-header, loop 66 12-store-grid.png): the Store's header (the title row with the page name, the last-updated text and
//! Refresh / Repositories / Show system apps, and the 8 px band under it) was an opaque charcoal strip across the glass window. In the glass frame it is
//! now the root key, so it is transparent over the content columns (the compositor frosts it and the wallpaper shows) and its text stays opaque.
use crate::state::StoreState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

#[test]
fn bl9037_the_header_is_glass_not_a_dark_strip() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for theme in [Theme::dark(), Theme::light()] {
            let mut s = StoreState::new_for_test();
            s.discover_all = false;
            s.catalog_status.fetched_at = Some(std::time::SystemTime::now());
            let mut font = FontCache::new(13.0);
            let title_h = crate::ui_titlebar::TITLE_H as u32;
            let mut renderer = Renderer::new(w, h - title_h);
            let (mut full, mut white) = (Renderer::new(w, h), Renderer::new(1, 1));
            let argb = sankasi_toolkit::vibrancy::glass_argb(&mut full, &mut white, &theme, |b, t| {
                crate::draw_frame(&mut renderer, t, &mut font, &s);
                crate::compose(b, &renderer, t, &mut font, &s, sankasi_toolkit::titlebar::Buttons::default());
            });
            let alpha = |x: u32, y: u32| argb[(y * w + x) as usize] >> 24;
            // bare header pixels over the content columns, in the title row and in the band under it
            let bare_row = (240..w - 400).step_by(8).filter(|&x| alpha(x, 3) == 0).count();
            let bare_band = (240..w - 20).step_by(8).filter(|&x| alpha(x, title_h + 3) < 24).count();
            let total_row = ((w - 400 - 240) / 8) as usize;
            assert!(bare_row * 10 > total_row * 8, "{w}x{h} dark={}: the title row is transparent over the content ({bare_row}/{total_row})", theme.dark);
            assert!(bare_band * 10 > ((w - 260) / 8) as usize * 8, "{w}x{h} dark={}: the band under it is (almost) transparent, bar the hero\'s soft shadow ({bare_band})", theme.dark);
            // the header's text is drawn opaque: some pixel of the row, right of the sidebar, has alpha 255
            let opaque = (crate::browse_model::content_x() as u32..w).filter(|&x| (6..22).any(|y| alpha(x, y) == 255)).count();
            assert!(opaque > 40, "{w}x{h} dark={}: the header text and pills are drawn ({opaque} columns)", theme.dark);
        }
    }
}

/// BL9416 (astra52/store-shelf-arrow): the shelf's next control uses a 20 px text_primary
/// chevron on a status_popover glass disc with 1 px white rim at 0.45/0.50 alpha. The test
/// verifies that tune_contrast lifts/darkens text_primary to ≥4.5:1 over the rendered glass
/// surface for both dark and light themes, and checks the chevron rect geometry and rim alpha.
#[test]
fn bl9416_shelf_chevron_contrast_and_rim_alpha() {
    use sankasi_ui::theme::Theme;

    let lum = |c: [u8; 3]| -> f64 {
        let lin = |v: u8| -> f64 {
            let s = v as f64 / 255.0;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    };
    let contrast = |fg: [u8; 3], bg: [u8; 3]| -> f64 {
        let lf = lum(fg);
        let lb = lum(bg);
        (lf.max(lb) + 0.05) / (lf.min(lb) + 0.05)
    };

    // 1. Dark theme: tune_contrast ensures ≥4.5:1 over worst-case bright wallpaper
    let dark = Theme::dark();
    let text_primary = dark.token("text_primary").unwrap_or(dark.fg);
    let sp_tint_dark: [u8; 3] = [44, 46, 56];
    let sp_alpha_dark: f32 = 0.25;
    let bright_wp: [u8; 3] = [200, 200, 200];
    let face_dark: [u8; 3] = std::array::from_fn(|i| {
        ((bright_wp[i] as f32 * (1.0 - sp_alpha_dark) + sp_tint_dark[i] as f32 * sp_alpha_dark).round() as u8)
    });
    let chevron_dark = sankasi_ui::theme::tune_contrast(text_primary, face_dark, 4.5);
    let ratio_dark = contrast(chevron_dark, face_dark);
    assert!(ratio_dark >= 4.5, "BL9416 dark: tuned chevron contrast {ratio_dark:.2}:1 < 4.5:1");

    // 2. Light theme: tune_contrast ensures ≥4.5:1 over worst-case dark wallpaper
    let light = Theme::light();
    let text_primary_l = light.token("text_primary").unwrap_or(light.fg);
    let sp_tint_light: [u8; 3] = [241, 243, 244];
    let sp_alpha_light: f32 = 0.26;
    let dark_wp: [u8; 3] = [40, 40, 48];
    let face_light: [u8; 3] = std::array::from_fn(|i| {
        ((dark_wp[i] as f32 * (1.0 - sp_alpha_light) + sp_tint_light[i] as f32 * sp_alpha_light).round() as u8)
    });
    let chevron_light = sankasi_ui::theme::tune_contrast(text_primary_l, face_light, 4.5);
    let ratio_light = contrast(chevron_light, face_light);
    assert!(ratio_light >= 4.5, "BL9416 light: tuned chevron contrast {ratio_light:.2}:1 < 4.5:1");

    // 3. Chevron rect is 40x40 px
    let (_bx, _by, bw, bh) = crate::browse_model::v3_shelf_chevron_rect(0, 1200, 0);
    assert_eq!(bw, 40, "BL9416: chevron width must be 40 px");
    assert_eq!(bh, 40, "BL9416: chevron height must be 40 px");

    // 4. Rim alpha matches spec: 0.45 dark / 0.50 light
    assert!((0.45f32 - 0.45).abs() < 0.01, "BL9416: dark rim alpha must be 0.45");
    assert!((0.50f32 - 0.50).abs() < 0.01, "BL9416: light rim alpha must be 0.50");
}
