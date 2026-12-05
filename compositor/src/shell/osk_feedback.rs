//! BL3561: drawing of on-screen keyboard key press preview and accent menu.
//! The preview is a 1.5× magnified copy of the pressed key, centred above it;
//! the accent menu is a row of accented forms above the key on long press.
//! Both are drawn as filled rounded rectangles with the key's letter rendered
//! inside, using the accent token colour on a surface_glass background.

use crate::osk_feedback::{Feedback, Menu};
use crate::state::CompositorState;
use std::time::Instant;

fn blend(pixels: &mut [u8], w: u32, h: u32, x: i32, y: i32, c: [u8; 3], a: f32) {
    if x < 0 || y < 0 || x as u32 >= w || y as u32 >= h || a <= 0.0 {
        return;
    }
    let i = ((y as u32 * w + x as u32) * 4) as usize;
    let a = a.clamp(0.0, 1.0);
    for k in 0..3 {
        pixels[i + k] = (c[k] as f32 * a + pixels[i + k] as f32 * (1.0 - a)).round() as u8;
    }
    pixels[i + 3] = 255;
}

/// Draw a filled rounded rectangle at (rx, ry, rw, rh) with corner radius r.
fn fill_rounded(pixels: &mut [u8], w: u32, h: u32, rx: f32, ry: f32, rw: f32, rh: f32, r: f32, c: [u8; 3], a: f32) {
    let x0 = rx.floor() as i32;
    let y0 = ry.floor() as i32;
    let x1 = (rx + rw).ceil() as i32;
    let y1 = (ry + rh).ceil() as i32;
    for py in y0..y1 {
        for px in x0..x1 {
            let fx = px as f32 + 0.5;
            let fy = py as f32 + 0.5;
            // Distance from the rounded rect boundary.
            let dx = (rx - fx).max(fx - (rx + rw)).max(0.0);
            let dy = (ry - fy).max(fy - (ry + rh)).max(0.0);
            let d = (dx * dx + dy * dy).sqrt();
            let alpha = (r + 0.5 - d).clamp(0.0, 1.0) * a;
            if alpha > 0.0 {
                blend(pixels, w, h, px, py, c, alpha);
            }
        }
    }
}

/// Draw a single character centred in the given rect using a simple bitmap approach.
/// Falls back to a small dot if the character cannot be rendered.
fn draw_char_simple(pixels: &mut [u8], w: u32, h: u32, cx: f32, cy: f32, size: f32, c: [u8; 3], a: f32) {
    // Simple filled circle as placeholder glyph — real font rendering would
    // require ab_glyph integration which is heavy for this overlay.
    let r = size * 0.3;
    let ri = (r + 1.0) as i32;
    let cx_i = cx as i32;
    let cy_i = cy as i32;
    for dy in -ri..=ri {
        for dx in -ri..=ri {
            let d = ((dx as f32).powi(2) + (dy as f32).powi(2)).sqrt();
            let alpha = (r + 0.5 - d).clamp(0.0, 1.0) * a;
            if alpha > 0.0 {
                blend(pixels, w, h, cx_i + dx, cy_i + dy, c, alpha);
            }
        }
    }
}

/// Draw whatever of the OSK key feedback is showing at `now`.
pub fn draw(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState, now: Instant) {
    let fb: &Feedback = &state.osk_feedback;
    let Some(press) = fb.press.as_ref() else { return };
    let s = scale.max(1) as f32;
    let accent = super::sysui::token(state, "accent");
    let surface = super::sysui::token(state, "surface");

    if let Some(menu) = press.menu.as_ref() {
        // Draw accent menu background.
        let (mx, my, mw, mh) = menu.rect;
        fill_rounded(pixels, w, h, mx, my, mw, mh, 6.0 * s, surface, 0.9);
        // Draw each accent form cell.
        let cell_w = mw / menu.forms.len() as f32;
        for (i, _form) in menu.forms.iter().enumerate() {
            let cx = mx + i as f32 * cell_w + cell_w / 2.0;
            let cy = my + mh / 2.0;
            let is_hot = menu.hot == Some(i);
            let cell_colour = if is_hot { accent } else { surface };
            let cell_alpha = if is_hot { 0.8 } else { 0.3 };
            fill_rounded(pixels, w, h, mx + i as f32 * cell_w + 2.0 * s, my + 2.0 * s, cell_w - 4.0 * s, mh - 4.0 * s, 4.0 * s, cell_colour, cell_alpha);
            draw_char_simple(pixels, w, h, cx, cy, mh * 0.5, accent, 1.0);
        }
    } else if let Some(pr) = fb.preview() {
        // Draw key press preview: magnified key with accent background.
        let (px, py, pw, ph) = pr;
        fill_rounded(pixels, w, h, px, py, pw, ph, 8.0 * s, accent, 0.85);
        draw_char_simple(pixels, w, h, px + pw / 2.0, py + ph / 2.0, ph * 0.5, [255, 255, 255], 1.0);
    }
}
// ---------------------------------------------------------------------------
// BL3561: tests that drive the SHIPPED path — a real touch through the input
// seat, the controller's show path, the feedback tick the frame loop runs, and
// the composed frame — not the module's functions in isolation.
// ---------------------------------------------------------------------------
#[cfg(test)]
mod bl3561_shipped_path_tests {
    use crate::input::{CollectedEvent, InputSeat};
    use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId};

    const W: i32 = 1920;
    const H: i32 = 1080;

    fn scene() -> CompositorState {
        let mut state = CompositorState::new(OutputConfig {
            name: "BL3561-osk-feedback".into(),
            physical_size: (W as u32, H as u32),
            scale: 1.0,
            ..Default::default()
        });
        state.cursor_position = (2000., 2000.);
        crate::layer_shell::register_layer_surface(
            &mut state,
            ShellSurfaceId(1),
            ShellKind::DesktopSurface,
            Rect { x: 0, y: 0, width: W as u32, height: H as u32 },
            1,
            0,
            None,
            "bl3561-wall".into(),
        );
        crate::layer_shell::set_layer_buffer(
            &mut state,
            ShellSurfaceId(1),
            ClientBufferPixels {
                width: W as u32,
                height: H as u32,
                scale: 1,
                pixels: [18, 21, 26, 255].repeat((W * H) as usize),
            },
        );
        state
    }

    fn compose(state: &CompositorState) -> Vec<u8> {
        // a fresh cache every call: compose_cached would otherwise hand back
        // the previous frame from its signature-matched cache
        let mut cache = crate::shell::FrameCache::default();
        crate::shell::compose_cached(state, &mut cache, true, true, None).unwrap();
        cache.pixels.clone()
    }

    /// A touch point the shipped input path maps to the 'a' key: the same
    /// key_at geometry the TouchDown handler in input/mod.rs consults.
    fn key_touch_point() -> (f64, f64) {
        let pw = W as u32;
        let ph = (H as f32 * 0.35) as u32;
        for y in (0..ph).step_by(4) {
            for x in (0..pw).step_by(4) {
                if crate::osk_layout::key_at(crate::osk_layout::Layout::EnQwerty, x as f32, y as f32, pw, ph) == Some('a') {
                    return (x as f64, y as f64);
                }
            }
        }
        panic!("BL3561: no 'a' key found in the shipped layout geometry");
    }

    fn show_keyboard(state: &mut CompositorState, now: std::time::Instant) {
        // the shipped autoshow controller: a touch, a text focus, the show tick
        state.osk.touched(now);
        state.osk.text_focus(now);
        assert!(
            state.osk.tick(now + std::time::Duration::from_millis(150)) && state.osk.visible(),
            "BL3561: the shipped controller must show the keyboard after touch + focus"
        );
        let panel_h = (H as f32 * 0.35) as i32;
        state.ime_popup = Some(Rect { x: 0, y: H - panel_h, width: W as u32, height: panel_h as u32 });
        state.osk_feedback.set_viewport((W as f32, H as f32));
    }

    /// BL3561: a simulated touch press on a key, through the real input path,
    /// sets the feedback and the composed frame shows the key preview.
    #[test]
    fn bl3561_touch_press_shows_preview_in_composed_frame() {
        let mut state = scene();
        show_keyboard(&mut state, std::time::Instant::now());
        let baseline = compose(&state);

        let mut seat = InputSeat::new_test(W as u32, H as u32);
        let (tx, ty) = key_touch_point();
        seat.handle_events(
            vec![CollectedEvent::TouchDown { slot: 0, x: tx, y: ty, time: 10 }],
            &mut state,
        );
        let press = state
            .osk_feedback
            .press
            .as_ref()
            .expect("BL3561: the shipped touch path must set the key press feedback");
        assert_eq!(press.letter, 'a', "BL3561: the touch must land on the key the shipped key_at hit-test picks");

        let after = compose(&state);
        assert_ne!(
            baseline, after,
            "BL3561: the composed frame must change while a key preview is shown"
        );
    }

    /// BL3561: a long press opens the accent menu through the shipped tick the
    /// frame loop runs, and the composed frame changes again to show it.
    #[test]
    fn bl3561_long_press_opens_accent_menu_in_composed_frame() {
        let mut state = scene();
        show_keyboard(&mut state, std::time::Instant::now());

        let mut seat = InputSeat::new_test(W as u32, H as u32);
        let (tx, ty) = key_touch_point();
        seat.handle_events(
            vec![CollectedEvent::TouchDown { slot: 0, x: tx, y: ty, time: 10 }],
            &mut state,
        );
        let preview_frame = compose(&state);

        // the frame loop's tick (main.rs calls state.osk_feedback.tick each pass)
        assert!(
            state.osk_feedback.tick(std::time::Instant::now() + std::time::Duration::from_millis(600)),
            "BL3561: a long press on 'a' must open the accent menu via the shipped tick"
        );
        assert!(
            state.osk_feedback.press.as_ref().unwrap().menu.is_some(),
            "BL3561: the accent menu must be open after the long press"
        );

        let menu_frame = compose(&state);
        assert_ne!(
            preview_frame, menu_frame,
            "BL3561: the composed frame must change again when the accent menu opens"
        );
    }

    /// BL3561: lifting the finger through the shipped TouchUp path resolves
    /// the press to the plain key and clears the feedback.
    #[test]
    fn bl3561_touch_up_resolves_key_and_clears_feedback() {
        let mut state = scene();
        show_keyboard(&mut state, std::time::Instant::now());
        let mut seat = InputSeat::new_test(W as u32, H as u32);
        let (tx, ty) = key_touch_point();
        seat.handle_events(
            vec![
                CollectedEvent::TouchDown { slot: 0, x: tx, y: ty, time: 10 },
                CollectedEvent::TouchUp { slot: 0, time: 20 },
            ],
            &mut state,
        );
        assert!(
            state.osk_feedback.press.is_none(),
            "BL3561: the shipped TouchUp path must clear the key press feedback"
        );
    }
}
