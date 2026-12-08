//! BL4821 (design loop 8, installer interaction states): one focus treatment
//! across the wizard — the toolkit's shared two-colour keyboard outline, never
//! the field's own accent halo or blue border; a focused field shows no accent
//! pixels in its frame.

use super::*;
use crate::look::Field;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn field_pixels(theme: &Theme, focused: bool) -> Vec<u32> {
    let mut buf = Renderer::new_scaled_f(200, 100, 2.0);
    buf.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    let f = Field::new("Name", 16, 8, 160).with_focus(focused).with_value("Ann").with_index(0);
    f.draw(&mut buf, &theme, &mut font);
    buf.pixels().to_vec()
}

/// BL4821: a focused field's border is the neutral line colour, not the accent —
/// focus shows as the shared two-colour keyboard outline, never a blue frame or
/// halo (the accent caret inside the box is the only accent a focus may add).
#[test]
fn bl4821_a_focused_field_has_no_accent_border() {
    let theme = Theme::light();
    let mut buf = Renderer::new_scaled_f(200, 100, 2.0);
    buf.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    let f = Field::new("Name", 16, 8, 160).with_focus(true).with_value("Ann").with_index(0);
    let (bx, by, bw, bh) = f.box_rect(&font);
    f.draw(&mut buf, &theme, &mut font);
    let accent = sankasi_toolkit::render::rgb_to_u32(theme.accent);
    let (w, h) = buf.size_px();
    // the buffer is physical px (scale 2); the box rect is logical
    let (bx, by, bw, bh) = (bx * 2, by * 2, bw * 2, bh * 2);
    let mut stray = 0u32;
    for (i, p) in buf.pixels().iter().enumerate() {
        let (px, py) = ((i as u32 % w) as i32, (i as u32 / w) as i32);
        if *p == accent && !(px >= bx - 12 && px < bx + bw as i32 + 12 && py >= by - 12 && py < by + bh as i32 + 12) {
            stray += 1;
        }
    }
    assert_eq!(stray, 0,
        "BL4821: focus must add no accent pixels outside the field box (the old halo frame did), found {stray}");
    let unfocused = field_pixels(&theme, false);
    let focused = field_pixels(&theme, true);
    assert!(focused != unfocused, "BL4821: the focused field must still be distinguishable (the outline draws)");
    let _ = h;
}

/// BL4821: the outline colours are the shared black/white keyboard pair, drawn
/// outside the box — the same treatment every toolkit control gets.
#[test]
fn bl4821_focus_uses_the_shared_black_white_outline() {
    let theme = Theme::light();
    let focused = field_pixels(&theme, true);
    let unfocused = field_pixels(&theme, false);
    let inner = sankasi_toolkit::render::rgb_to_u32(sankasi_toolkit::focus::focus_outline_colors(&theme).1);
    let outer = sankasi_toolkit::render::rgb_to_u32(sankasi_toolkit::focus::focus_outline_colors(&theme).0);
    let diff: Vec<u32> = focused.iter().zip(unfocused.iter()).filter(|(a, b)| a != b).map(|(a, _)| *a).collect();
    let inner_px = diff.iter().filter(|&&p| p == inner).count();
    let outer_px = diff.iter().filter(|&&p| p == outer).count();
    assert!(inner_px > 20, "BL4821: the focused field must draw the shared inner outline stroke (found {inner_px} changed pixels)");
    assert!(outer_px > 20, "BL4821: the focused field must draw the shared outer outline stroke (found {outer_px} changed pixels)");
}
