//! BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): the editor's own buttons and status-bar switches react to the pointer: with the
//! pointer at a control's centre (Reduce motion) its rectangle differs from the frame with the pointer away.
use crate::app::App;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::window::WindowEvent;

#[test]
fn bl4410_the_editors_buttons_and_status_switches_react_to_the_pointer() {
    let mut theme = sankasi_ui::theme::Theme::dark();
    theme.reduce_motion = true;
    let (w, h) = (900u32, 600u32);
    let mut app = App::new(crate::Document::default());
    // the find bar is open so its previous / next buttons are drawn too
    app.find.open = true;
    let mut font = FontCache::new(13.0);
    let mut first = Renderer::new(w, h);
    app.draw(&mut first, &theme, &mut font);
    let mut rects: Vec<(i32, i32, i32, i32)> = app.buttons.iter().map(|b| (b.0, b.1, b.2, b.3)).collect();
    rects.extend(app.line_ending_label_rect);
    rects.extend(app.encoding_label_rect);
    let mut draw = |at: Option<(i32, i32)>| {
        sankasi_toolkit::hover::reset();
        let mut img = Renderer::new(w, h);
        if let Some((x, y)) = at {
            img.press.event(&WindowEvent::PointerMotion { x: x as f64, y: y as f64 });
        }
        app.draw(&mut img, &theme, &mut font);
        img
    };
    let rest = draw(None);
    let (mut total, mut dead) = (0, Vec::new());
    for (x, y, rw, rh) in rects {
        if rw <= 0 || rh <= 0 || x < 0 || y < 0 || x + rw > w as i32 || y + rh > h as i32 {
            continue;
        }
        total += 1;
        let img = draw(Some((x + rw / 2, y + rh / 2)));
        let changed = (y..y + rh).any(|yy| (x..x + rw).any(|xx| img.pixels()[(yy as u32 * w + xx as u32) as usize] != rest.pixels()[(yy as u32 * w + xx as u32) as usize]));
        if !changed {
            dead.push((x, y, rw, rh));
        }
    }
    assert!(total >= 2, "the editor drew its status-bar switches: {total}");
    assert!(dead.is_empty(), "{} of {total} editor controls show no hover: {dead:?}", dead.len());
}
