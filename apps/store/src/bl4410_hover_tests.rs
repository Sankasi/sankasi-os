//! BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every Store button and registered click target on the screen it opens on
//! reacts to the pointer: with the pointer at its centre (Reduce motion) its rectangle differs from the frame with the pointer away.
use super::*;
use sankasi_toolkit::window::WindowEvent;

#[test]
fn bl4410_every_visible_store_control_reacts_to_the_pointer() {
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let (w, h) = (1280u32, 800u32);
    let state = StoreState::new();
    let draw = |at: Option<(i32, i32)>| {
        sankasi_toolkit::hover::reset();
        let mut img = Renderer::new(w, h);
        if let Some((x, y)) = at {
            img.press.event(&WindowEvent::PointerMotion { x: x as f64, y: y as f64 });
        }
        draw_frame(&mut img, &theme, &mut FontCache::new(13.0), &state);
        img
    };
    let rest = draw(None);
    let mut rects: Vec<(i32, i32, i32, i32)> = state.focus_buttons.borrow().iter().filter(|b| b.enabled).map(|b| (b.rect.x as i32, b.rect.y as i32, b.rect.w as i32, b.rect.h as i32)).collect();
    rects.extend(hover_targets(&state));
    let mut seen = std::collections::HashSet::new();
    let (mut total, mut dead) = (0, Vec::new());
    for (x, y, rw, rh) in rects {
        if rw <= 0 || rh <= 0 || x < 0 || y < 0 || x + rw > w as i32 || y + rh > h as i32 || !seen.insert((x, y, rw, rh)) {
            continue;
        }
        total += 1;
        let img = draw(Some((x + rw / 2, y + rh / 2)));
        let changed = (y..y + rh).any(|yy| (x..x + rw).any(|xx| {
            let k = (yy as u32 * w + xx as u32) as usize;
            img.pixels()[k] != rest.pixels()[k]
        }));
        if !changed {
            dead.push((x, y, rw, rh));
        }
    }
    assert!(total > 0, "the Store registered controls on its opening screen");
    assert!(dead.is_empty(), "{} of {total} visible Store controls show no hover: {dead:?}", dead.len());
}
