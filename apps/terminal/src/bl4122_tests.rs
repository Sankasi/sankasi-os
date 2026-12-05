//! BL4122 (docs/design/dark-elevation.md addendum 4): the Terminal canvas stays Obsidian whatever the window's focus.
use super::*;
use sankasi_ui::theme::luminance_y;

/// Check 2: the canvas centre of the production frame at 900x508 scale 2 is Y <= 0.012 linear, focused and unfocused.
#[test]
fn bl4122_the_terminal_canvas_is_obsidian_focused_or_not() {
    let theme = Theme::dark();
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, 900, 508);
    tabs.new_tab(&config);
    for active in [true, false] {
        sankasi_toolkit::window_focus::set_active(active);
        let mut buf = Renderer::new_scaled(900, 508, 2);
        draw_frame_hover(&mut buf, &theme, &mut FontCache::new(13.0), &tabs, None, std::time::Instant::now() + std::time::Duration::from_secs(1));
        let (w, h) = buf.size_px();
        let c = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(h as usize * 3 / 4) * w as usize + w as usize * 3 / 4]);
        let y = luminance_y(c);
        assert!(y <= 0.012, "active={active}: the canvas is Y {y:.4} ({c:?}), Obsidian is <= 0.012");
    }
}
