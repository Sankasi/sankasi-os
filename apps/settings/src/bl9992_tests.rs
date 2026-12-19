//! BL9992 (owner/settings-light-sidebar-title-band, P0): VERIFY FAIL of part of BL9973 on PC5, light — the title band
//! over the content is light and readable, but its part over the sidebar (the window buttons and the Search field) is
//! dark grey with dark Search text: the content band measures #FAFBFC while the sidebar's measures #5C607F, the
//! compositor's frost over a dark wallpaper. Wanted: one light band across the whole window.
//!
//! The fail was this window's title row being filled on the opaque path only: on the glass path (`glass_frame`, the
//! black and white passes of a real window turned into the premultiplied ARGB the compositor shows) the row's sidebar
//! half was left to the compositor's frost. Every test here measures that frame, which is what the compositor shows.
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// One frame of the unified window drawn as glass at `scale`, as the compositor receives it, with the Search field's
/// laid-out rect.
fn glass(theme: &Theme, w: u32, h: u32, scale: f32) -> (Vec<u32>, Option<(i32, i32, u32, u32)>) {
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let state = crate::SettingsState::new();
    let (mut black, mut white) = (
        Renderer::new_scaled_f(w, h, scale),
        Renderer::new_scaled_f(w, h, scale),
    );
    let mut scratch = Renderer::new(1, 1);
    crate::layout::set_unified(true);
    let f = crate::glass_frame(
        &mut black, &mut white, &mut scratch, theme, &mut font, &mut icons, &state, None,
        std::time::Instant::now(), None,
    );
    let field = crate::title_row_rect(crate::layout::ToolItem::Search);
    crate::layout::set_unified(false);
    (f, field)
}

/// The frame's pixel at a logical point (the compositor's view: premultiplied ARGB).
fn at(f: &[u32], w: u32, x: u32, y: u32) -> (u32, [u8; 3]) {
    let p = f[((y * w + x) as usize).min(f.len() - 1)];
    (p >> 24, [((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8])
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// Relative luminance 0..=255, the reviewer's "light" and "dark" in one number.
fn luma(c: [u8; 3]) -> u32 {
    (c[0] as u32 * 2126 + c[1] as u32 * 7152 + c[2] as u32 * 722) / 10_000
}

/// Light: the band over the sidebar is the same opaque near-white surface as the band over the content — over the
/// window buttons and along the row's top and bottom edges — at 1x and at the 2x PC5 runs. A pixel that is not opaque
/// is a hole in the window: the compositor's frost shows through it.
#[test]
fn bl9992_the_light_title_band_is_one_opaque_band_across_the_sidebar_and_the_content() {
    let theme = Theme::light();
    let want = theme.token("window").unwrap_or(theme.panel);
    for (scale, (w, h)) in [(1.0f32, (1280u32, 800u32)), (2.0, (640, 400))] {
        let (f, _) = glass(&theme, w, h, scale);
        let pw = (w as f32 * scale) as u32;
        let k = scale as u32;
        for (name, x, y) in [
            ("over the window buttons", 20, 2),
            ("over the window buttons", 20, 14),
            ("over the window buttons", 20, 26),
            ("right of the buttons", 60, 14),
            ("over the content", 700, 14),
        ] {
            let (a, c) = at(&f, pw, x * k, y * k);
            assert_eq!(
                a, 255,
                "BL9992: at {scale}x the band {name} is a hole in the window (alpha {a}): the compositor's frost shows through it"
            );
            assert_eq!(
                hex(c), hex(want),
                "BL9992: at {scale}x the band {name} must be the window surface {}, not {}",
                hex(want), hex(c)
            );
        }
    }
}

/// Light: the Search field stands on the band, not on a dark input slab of its own — its body is light and the placeholder
/// reads as the tertiary ink on it (BL9992 named "dark Search text" on the dark slab).
#[test]
fn bl9992_the_light_search_field_sits_on_the_band_not_on_a_dark_slab() {
    let theme = Theme::light();
    let (f, field) = glass(&theme, 1280, 800, 1.0);
    let (fx, fy, fw, fh) = field.expect("BL9992: the unified row lays out the Search field");
    let (a, c) = at(&f, 1280, (fx + fw as i32 / 2) as u32, (fy + 3) as u32);
    assert_eq!(a, 255, "BL9992: the Search field's body is a hole in the window (alpha {a})");
    assert!(
        luma(c) >= 200,
        "BL9992: the Search field's body must be light on the light band, not {} (luma {}/255)",
        hex(c), luma(c)
    );
}

/// Dark keeps its own band: the row's sidebar half on the sidebar's colour, opaque, never the frost.
#[test]
fn bl9992_the_dark_title_band_over_the_sidebar_stays_opaque() {
    let theme = Theme::dark();
    let side = theme.token("sidebar").unwrap_or(theme.side);
    let (f, _) = glass(&theme, 1280, 800, 1.0);
    let (a, c) = at(&f, 1280, 20, 14);
    assert_eq!(a, 255, "BL9992: Dark's band over the sidebar is a hole in the window (alpha {a})");
    assert_eq!(c, side, "BL9992: Dark's band over the sidebar keeps the sidebar's own colour {side:?}, not {c:?}");
}