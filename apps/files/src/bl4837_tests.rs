//! BL4837 (loop8/core-store-and-files: "navigation, file names, app descriptions
//! and primary actions remain clearly readable over glass"): the Files sidebar's
//! secondary text is tuned against the surface it actually lands on — the
//! sidebar card backing when opaque, the compositor glass tint at
//! BACKING_SIDEBAR when frosted — so muted and secondary reach at least 4.5:1
//! there, and the shipped draw paints the destinations with that tuned ink.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn draw_sidebar_frosted(frosted: bool) -> Renderer {
    draw_sidebar_frosted_with_theme(Theme::dark(), frosted)
}

fn draw_sidebar_frosted_with_theme(theme: Theme, frosted: bool) -> Renderer {
    let mut buf = Renderer::new(400, 1000);
    buf.clear(theme.bg);
    let s = crate::sidebar::Sidebar::new();
    crate::controls::clear();
    if frosted {
        s.draw_frosted(&mut buf, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 232, None);
    } else {
        s.draw(&mut buf, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 232, None);
    }
    buf
}

#[test]
fn bl4837_secondary_tones_meet_451_on_the_sidebar_surface() {
    let theme = Theme::dark();
    let surface = sankasi_toolkit::window_focus::glass_tint(&theme, sankasi_toolkit::window_focus::BACKING_SIDEBAR)
        .unwrap_or_else(|| crate::sidebar::sidebar_card_fallback(&theme));
    // the shipped tone path: the same computation draw_surface_rows performs
    let muted = sankasi_ui::theme::tune_contrast(theme.token("mut").unwrap_or(theme.mut_), surface, 4.5);
    let secondary = theme.token("secondary")
        .map(|c| sankasi_ui::theme::tune_contrast(c, surface, 4.5))
        .unwrap_or_else(|| sankasi_ui::theme::tune_contrast(theme.mut_, surface, 4.5));
    assert!(sankasi_ui::theme::contrast(muted, surface) >= 4.5, "muted {muted:?} at {} on {surface:?}", sankasi_ui::theme::contrast(muted, surface));
    assert!(sankasi_ui::theme::contrast(secondary, surface) >= 4.5, "secondary at {}", sankasi_ui::theme::contrast(secondary, surface));
}

#[test]
fn bl5074_the_frosted_sidebar_tones_meet_451_in_light_mode() {
    // BL5074 (loop21/files-sidebar-labels): the row demands stable label
    // contrast on light wallpapers too — the same tune-against-the-glass-
    // backing guarantee BL4837 pins for dark, re-pinned for the light theme.
    let theme = Theme::light();
    let surface = sankasi_toolkit::window_focus::glass_tint(&theme, sankasi_toolkit::window_focus::BACKING_SIDEBAR)
        .unwrap_or_else(|| crate::sidebar::sidebar_card_fallback(&theme));
    let muted = sankasi_ui::theme::tune_contrast(theme.token("mut").unwrap_or(theme.mut_), surface, 4.5);
    let secondary = theme.token("secondary")
        .map(|c| sankasi_ui::theme::tune_contrast(c, surface, 4.5))
        .unwrap_or_else(|| sankasi_ui::theme::tune_contrast(theme.mut_, surface, 4.5));
    assert!(sankasi_ui::theme::contrast(muted, surface) >= 4.5, "light muted {muted:?} at {} on {surface:?}", sankasi_ui::theme::contrast(muted, surface));
    assert!(sankasi_ui::theme::contrast(secondary, surface) >= 4.5, "light secondary at {}", sankasi_ui::theme::contrast(secondary, surface));
}

#[test]
fn bl5074_the_light_frosted_sidebar_paints_destination_labels_at_451() {
    // BL5074: the drawn frosted sidebar in light mode — labels over the light
    // glass backing must also reach 4.5:1, over both dark and light wall-
    // paper keys (the glass key simulates the wallpaper tint washing through).
    for key in [[0xF4, 0xF6, 0xFA], [0xD8, 0xE4, 0xEE], [0xC8, 0xD4, 0xE6]] {
        let theme = Theme::light();
        sankasi_toolkit::window_focus::set_glass_key(Some(key));
        let surface = sankasi_toolkit::window_focus::glass_tint(&theme, sankasi_toolkit::window_focus::BACKING_SIDEBAR)
            .unwrap_or_else(|| crate::sidebar::sidebar_card_fallback(&theme));
        let buf = draw_sidebar_frosted_with_theme(theme, true);
        let (pw, ph) = buf.size_px();
        let best = (0..ph).flat_map(|y| (0..232.min(pw)).map(move |x| (x, y)))
            .map(|(x, y)| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * pw + x) as usize]))
            .map(|c| sankasi_ui::theme::contrast(c, surface))
            .fold(0.0f32, f32::max);
        assert!(best >= 4.5, "glass key {key:?}: the light sidebar ink reaches only {best:.2}:1");
    }
    sankasi_toolkit::window_focus::set_glass_key(None);
}

#[test]
fn bl4837_the_frosted_sidebar_paints_destination_labels_at_451() {
    // over glass the drawn PLACES header and destination labels must carry ink
    // reaching 4.5:1 against the sidebar card backing
    let theme = Theme::dark();
    let surface = sankasi_toolkit::window_focus::glass_tint(&theme, sankasi_toolkit::window_focus::BACKING_SIDEBAR)
        .unwrap_or_else(|| crate::sidebar::sidebar_card_fallback(&theme));
    let buf = draw_sidebar_frosted(true);
    let (pw, ph) = buf.size_px();
    let best = (0..ph).flat_map(|y| (0..232.min(pw)).map(move |x| (x, y)))
        .map(|(x, y)| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * pw + x) as usize]))
        .map(|c| sankasi_ui::theme::contrast(c, surface))
        .fold(0.0f32, f32::max);
    assert!(best >= 4.5, "the drawn sidebar ink reaches {best:.2}:1 over the glass backing");
}
