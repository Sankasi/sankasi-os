//! BL4184 (ux-audit-apps-2dec.md): disabled Back/Next buttons render normal fill+text
//! at 40 % alpha with no hover/focus ring. This render test draws the welcome app at
//! 900x508 scale 2 on a step where Back is disabled (step 0) and verifies the Back
//! button pixels are mixed 60% toward bg (= 40% opacity equivalent).

use crate::{WelcomeState, WelcomeStep};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

#[test]
fn bl4184_disabled_buttons_render_at_40_percent_alpha() {
 for theme in [Theme::dark(), Theme::light()] {
 let mut state = WelcomeState::default();
 // Step 0 → Back is disabled.
 state.step = WelcomeStep::Language;
 state.language_touched = true; // Next enabled so we only test Back.

 let (w, h) = (900u32, 508u32);
 let mut buf = Renderer::new_scaled(w, h, 2);
 let bg = theme.token("bg").unwrap_or(theme.bg);
 buf.clear(bg);

 let mut font = FontCache::new(13.0);
 state.draw(&mut buf, &theme, &mut font);

 let pixels = buf.pixels();
 let (bw_u32, bh_u32) = buf.size_px();
 let bw = bw_u32 as usize;
 let bh = bh_u32 as usize;

 // Layout for w=900, h=508:
 // card_w=800, card_x=50, card_h=388, card_y=96
 // FOOTER_INSET=24, BTN_W=120, BTN_H=40
 // btn_y = 96+388-24-40 = 420
 // back_rect.x = 50+24 = 74
 // At scale 2: physical back button at (148, 840) size (240, 80).
 // Sample centre of the Back button, inset from edges.
 let bx = 148usize + 30;
 let by = 840usize + 15;

 // The Back button uses `surface` fill. When disabled, it's mixed 60% toward bg.
 let surface = theme.token("surface").unwrap_or([40, 40, 40]);
 let expected_fill = [
 (surface[0] as f32 * 0.4 + bg[0] as f32 * 0.6).round() as u8,
 (surface[1] as f32 * 0.4 + bg[1] as f32 * 0.6).round() as u8,
 (surface[2] as f32 * 0.4 + bg[2] as f32 * 0.6).round() as u8,
 ];

 // Count pixels near the expected mixed colour.
 let mut match_count = 0usize;
 let mut total = 0usize;
 for dy in 0..30usize {
 for dx in 0..100usize {
 let px = bx + dx;
 let py = by + dy;
 if px < bw && py < bh {
 let idx = py * bw + px;
 if idx < pixels.len() {
 let p = sankasi_toolkit::render::u32_to_rgb(pixels[idx]);
 total += 1;
 // Check if pixel is within ±15 of expected mixed colour on all channels.
 let near = (0..3).all(|c| (p[c] as i32 - expected_fill[c] as i32).abs() <= 15);
 if near {
 match_count += 1;
 }
 }
 }
 }
 }

 assert!(total > 100, "BL4184: sampled {} pixels in Back button area", total);
 let ratio = match_count as f64 / total as f64;
 assert!(
 ratio > 0.3,
 "BL4184 ({:?}): disabled Back button should have ≥30% pixels near mixed colour {:?}; got {}/{} ({:.1}%)",
 if theme.dark { "dark" } else { "light" },
 expected_fill, match_count, total, ratio * 100.0
 );
 }
}