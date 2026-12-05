//! BL4424 (design review 17:39, `20-settings-focus-ring.png`): the keyboard-focus ring is gone; only the persistent
//! selection shows. Since BL4411 the window shown is the glass frame, and its black and white passes were drawn with a
//! throwaway focus manager: nothing was focused there, so the ring the normal frame drew never reached the screen. Driven
//! here with Tab, as a person does, and checked on the glass frame that is presented.
use super::*;
use sankasi_toolkit::{icons::IconCache, render::Renderer, text::FontCache, window::Modifiers};
use sankasi_ui::theme::Theme;

const KEY_TAB: u32 = 15;
const W: u32 = 1280;
const H: u32 = 800;

fn glass(state: &SettingsState, theme: &Theme, focus: Option<&FocusManager>, now: std::time::Instant) -> Vec<u32> {
    let (mut black, mut white, mut scratch) = (Renderer::new(W, H), Renderer::new(W, H), Renderer::new(1, 1));
    crate::glass_frame(&mut black, &mut white, &mut scratch, theme, &mut FontCache::new(13.0), &mut IconCache::new(), state, None, now, focus)
}

#[test]
fn bl4424_tab_shows_a_2px_focus_ring_on_the_glass_frame_apart_from_the_selection() {
    for theme in [Theme::dark(), Theme::light()] {
        let state = SettingsState::new();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let now = std::time::Instant::now();
        // the normal frame registers the controls; Tab twice: the search field, then the selected sidebar row
        let mut fm = FocusManager::new();
        let mut image = Renderer::new(W, H);
        crate::draw_frame(&mut image, &theme, &mut font, &mut icons, &state, &mut fm);
        for _ in 0..2 {
            fm.handle_key(KEY_TAB, &Modifiers::default());
            crate::draw_frame(&mut image, &theme, &mut font, &mut icons, &state, &mut fm);
        }
        assert!(fm.focus_visible, "Tab makes the focus visible");
        let key = fm.focused_key().map(str::to_string).expect("Tab focused a control");
        let rect = fm.accessible_nodes().into_iter().find(|n| n.5).map(|n| n.3).expect("the focused target");
        let with = glass(&state, &theme, Some(&fm), now);
        let without = glass(&state, &theme, None, now);
        let differs = |x: i32, y: i32| {
            let i = (y as u32 * W + x as u32) as usize;
            with[i] != without[i]
        };
        let (x0, y0, x1, y1) = (rect.x as i32, rect.y as i32, (rect.x + rect.w) as i32, (rect.y + rect.h) as i32);
        let (mx, my) = ((x0 + x1) / 2, (y0 + y1) / 2);
        // the ring is on all four edges of the focused control (within 3 px of its outline) ...
        let near = |a: i32, b: i32| (a - 3..=a + 3).any(|v| differs(v, b));
        let near_y = |a: i32, b: i32| (b - 3..=b + 3).any(|v| differs(a, v));
        assert!(near(x0, my) && near(x1, my) && near_y(mx, y0) && near_y(mx, y1), "{key}: no ring around {rect:?} on the glass frame");
        // ... 2 px thick: the opaque ring pixels across its left edge (the glass frame's soft halo and antialiasing around it are
        // translucent), and not a fill of the control: the selection stays the selection ...
        let left: Vec<i32> = (x0 - 4..x0 + 6)
            .filter(|&x| differs(x, my) && with[(my as u32 * W + x as u32) as usize] >> 24 >= 0xC0)
            .collect();
        assert!((2..=3).contains(&left.len()), "{key}: the ring's left edge is {} px thick: {left:?}", left.len());
        assert!(!differs(mx, my), "{key}: the ring does not change the inside of the control (the selection)");
        // ... and pointer input hides it again
        let mut pointer = fm.clone();
        pointer.focus_visible = false;
        assert_eq!(glass(&state, &theme, Some(&pointer), now), without, "{key}: no ring after the pointer took over");
    }
}
