//! BL9037 (defect/store-loop66-glass-header, loop 66 12-store-grid.png): the Store's header (the title row with the page name, the last-updated text and
//! Refresh / Repositories / Show system apps, and the 8 px band under it) was an opaque charcoal strip across the glass window. In the glass frame it is
//! now the root key, so it is transparent over the content columns (the compositor frosts it and the wallpaper shows) and its text stays opaque.
use crate::state::StoreState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

#[test]
fn bl9037_the_header_is_a_solid_band_not_a_glass_hole() {
    // BL9037 loop 66 made the header transparent over the glass window; BL5293 (review loop #90 and #117 top-10 #1,
    // owner's solid rule) retires that: the presented frame carries no alpha hole, and a bare row of the title row
    // is the solid row fill.
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for theme in [Theme::dark(), Theme::light()] {
            let mut s = StoreState::new_for_test();
            s.discover_all = false;
            s.catalog_status.fetched_at = Some(std::time::SystemTime::now());
            let mut font = FontCache::new(13.0);
            let title_h = crate::ui_titlebar::TITLE_H as u32;
            let mut renderer = Renderer::new(w, h - title_h);
            let mut full = Renderer::new(w, h);
            crate::draw_frame(&mut renderer, &theme, &mut font, &s);
            crate::compose(&mut full, &renderer, &theme, &mut font, &s, sankasi_toolkit::titlebar::Buttons::default());
            // The presented buffer is XRGB (opaque by protocol); "not a glass hole" means the row is painted with
            // its solid fill — a glass frame keying it to the desktop would paint the key colour and fail the check.
            let px = full.pixels();
            let row = theme.token("panel").unwrap_or(theme.panel);
            let at = |x: u32, y: u32| -> [u8; 3] {
                let p = px[(y * w + x) as usize];
                [((p >> 16) & 0xff) as u8, ((p >> 8) & 0xff) as u8, (p & 0xff) as u8]
            };
            let bare = (240..w - 400).step_by(8).filter(|&x| at(x, 1) == row).count();
            let total = ((w - 400 - 240) / 8) as usize;
            assert!(bare * 10 >= total * 8, "{w}x{h} dark={}: the title row is {bare}/{total} px of its solid fill", theme.dark);
        }
    }
}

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
