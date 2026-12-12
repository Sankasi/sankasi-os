//! BL5228: focused card raises rim α to 0.14 and applies e2 shadow per card-glass.md §4.4.
use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

#[test]
fn bl5228_focused_card_draws_e2_shadow_pixels() {
    let theme = Theme::dark();
    // Draw one card with focus and one without; the focused card must have
    // darker pixels below it from the e2 shadow layers.
    let mut buf_focused = Renderer::new(200, 120);
    buf_focused.clear(theme.bg);
    set_focused_rect(Some((10, 10, 60, 40)));
    draw_card(&mut buf_focused, &theme, 10, 10, 180, 80);

    let mut buf_unfocused = Renderer::new(200, 120);
    buf_unfocused.clear(theme.bg);
    set_focused_rect(None);
    draw_card(&mut buf_unfocused, &theme, 10, 10, 180, 80);

    // Sample below the card bottom (y=95) where only the focused card has shadow.
    let (w, _) = buf_focused.size_px();
    let shadow_y = 95u32;
    let sample_x = 100u32;
    let fp = buf_focused.pixels()[(shadow_y * w + sample_x) as usize];
    let up = buf_unfocused.pixels()[(shadow_y * w + sample_x) as usize];
    let lum = |px: u32| -> f32 {
        let r = ((px >> 16) & 255) as f32;
        let g = ((px >> 8) & 255) as f32;
        let b = (px & 255) as f32;
        0.299 * r + 0.587 * g + 0.114 * b
    };
    // Focused card's shadow region must be darker than unfocused (background).
    assert!(lum(fp) < lum(up),
        "BL5228: focused card shadow ({:.1}) must be darker than unfocused ({:.1})",
        lum(fp), lum(up));
    set_focused_rect(None);
}

#[test]
fn bl5228_no_focus_means_no_shadow() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(200, 120);
    buf.clear(theme.bg);
    set_focused_rect(None);
    draw_card(&mut buf, &theme, 10, 10, 180, 80);
    // Below the card, pixels should be background (no shadow).
    let (w, _) = buf.size_px();
    let px = buf.pixels()[(95 * w + 100) as usize];
    assert_eq!(px, sankasi_toolkit::render::rgb_to_u32(theme.bg),
        "BL5228: no shadow below unfocused card");
}

#[test]
fn bl5228_set_and_clear_focused_rect() {
    // Verify the thread-local setter/getter round-trips correctly.
    set_focused_rect(Some((5, 10, 50, 30)));
    assert!(card_contains_focus(0, 0, 100, 100),
        "BL5228: card at (0,0,100,100) must contain focus centre (30,25)");
    assert!(!card_contains_focus(50, 50, 100, 100),
        "BL5228: card at (50,50,100,100) must not contain focus centre (30,25)");
    set_focused_rect(None);
    assert!(!card_contains_focus(0, 0, 100, 100),
        "BL5228: no focus means no card matches");
}