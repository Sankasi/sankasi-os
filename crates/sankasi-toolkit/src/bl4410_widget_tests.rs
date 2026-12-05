//! BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every shared toolkit control reacts to the pointer through the one hover
//! component (`crate::hover`): the `hover` token fill over the `shell.hover` fade (look-and-feel section 4: 140 ms, standard), instant under
//! Reduce motion. Per control kind: at rest, the pointer coming over it changes its pixels, and the pointer leaving restores them.
use crate::render::Renderer;
use crate::text::FontCache;
use crate::window::WindowEvent;
use sankasi_ui::theme::Theme;
use sankasi_ui::theme::TextSurface;
use std::time::{Duration, Instant};

type Paint = Box<dyn Fn(&mut Renderer, &Theme, &mut FontCache)>;

/// The kinds, each with where the pointer goes to hover it.
fn kinds() -> Vec<(&'static str, (f64, f64), Paint)> {
    vec![
        ("button", (60.0, 36.0), Box::new(|b, t, _| crate::controls::draw_button_body(b, t, 20, 20, 120, 32))),
        ("primary button", (60.0, 36.0), Box::new(|b, t, _| crate::controls::draw_button_primary(b, t, 20, 20, 120, 32))),
        ("checkbox", (28.0, 28.0), Box::new(|b, t, _| crate::controls::draw_checkbox(b, t, 20, 20, false, false))),
        ("switch", (30.0, 30.0), Box::new(|b, t, _| crate::controls::draw_switch(b, t, 20, 20, 0.0, false))),
        ("slider", (100.0, 30.0), Box::new(|b, t, _| { crate::controls::draw_slider(b, t, 20, 20, 200, 0.4, false); })),
        ("segmented", (200.0, 36.0), Box::new(|b, t, f| crate::controls::draw_segmented(b, t, f, 20, 20, 240, &["One", "Two", "Three"], 0.0, false))),
        ("segmented pill", (200.0, 36.0), Box::new(|b, t, f| crate::controls::draw_segmented_pill(b, t, f, 20, 20, 240, &["One", "Two", "Three"], 0.0, false))),
        ("dropdown", (60.0, 36.0), Box::new(|b, t, f| crate::controls::draw_dropdown(b, t, f, 20, 20, 200, "Automatic", false, false))),
        ("link", (40.0, 32.0), Box::new(|b, t, f| { crate::link::draw_link(b, t, f, 20, 40, "Learn more", TextSurface::Opaque, crate::link::LinkState::Rest); })),
    ]
}

fn render(buf: &mut Renderer, theme: &Theme, paint: &Paint) -> Vec<u32> {
    buf.clear(theme.bg);
    paint(buf, theme, &mut FontCache::new(13.0));
    buf.pixels().to_vec()
}

#[test]
fn bl4410_every_control_kind_shows_hover_and_restores_when_the_pointer_leaves() {
    for (name, at, paint) in kinds() {
        crate::hover::reset();
        let mut theme = Theme::dark();
        theme.reduce_motion = true; // instant: the hover look itself
        let mut buf = Renderer::new(300, 80);
        let rest = render(&mut buf, &theme, &paint);
        buf.press.event(&WindowEvent::PointerMotion { x: at.0, y: at.1 });
        let hovered = render(&mut buf, &theme, &paint);
        assert_ne!(rest, hovered, "{name}: the pointer over it changes nothing");
        buf.press.event(&WindowEvent::PointerMotion { x: 290.0, y: 75.0 });
        let away = render(&mut buf, &theme, &paint);
        assert_eq!(rest, away, "{name}: the pointer leaving does not restore its rest look");
    }
}

#[test]
fn bl4410_the_hover_fades_in_over_the_shell_hover_token_and_reduce_motion_jumps() {
    let paint: Paint = Box::new(|b, t, _| crate::controls::draw_button_body(b, t, 20, 20, 120, 32));
    let t0 = Instant::now();
    // the full hover look (Reduce motion)
    crate::hover::reset();
    let mut reduced = Theme::dark();
    reduced.reduce_motion = true;
    let mut buf = Renderer::new(300, 80);
    let rest = render(&mut buf, &reduced, &paint);
    buf.press.event(&WindowEvent::PointerMotion { x: 60.0, y: 36.0 });
    let full = render(&mut buf, &reduced, &paint);
    // with motion: at the moment the pointer comes over it nothing has changed yet, half way it is between, after 140 ms it is the full look
    crate::hover::reset();
    let theme = Theme::dark();
    let mut buf = Renderer::new(300, 80);
    crate::hover::set_clock(Some(t0));
    render(&mut buf, &theme, &paint);
    buf.press.event(&WindowEvent::PointerMotion { x: 60.0, y: 36.0 });
    let start = render(&mut buf, &theme, &paint);
    assert_eq!(start, rest, "the fade starts from the rest look");
    crate::hover::set_clock(Some(t0 + Duration::from_millis(70)));
    let mid = render(&mut buf, &theme, &paint);
    assert!(mid != rest && mid != full, "half way the face is between rest and hover");
    assert!(crate::hover::animating(t0 + Duration::from_millis(70)), "the window keeps its frame tick during the fade");
    assert!(crate::window_focus::animating(t0 + Duration::from_millis(70)), "through the toolkit's frame hook");
    crate::hover::set_clock(Some(t0 + Duration::from_millis(140)));
    let end = render(&mut buf, &theme, &paint);
    assert_eq!(end, full, "after the 140 ms shell.hover token it is the full hover look");
    assert!(!crate::hover::animating(t0 + Duration::from_millis(141)), "and the fade is over");
    crate::hover::set_clock(None);
}

#[test]
fn bl4410_the_pointer_crossing_a_controls_edge_asks_for_a_repaint() {
    crate::hover::reset();
    let theme = Theme::dark();
    let mut buf = Renderer::new(300, 80);
    buf.press.event(&WindowEvent::PointerMotion { x: 290.0, y: 75.0 });
    crate::controls::draw_button_body(&mut buf, &theme, 20, 20, 120, 32);
    assert!(!buf.press.event(&WindowEvent::PointerMotion { x: 280.0, y: 70.0 }), "moving outside every control is not a repaint");
    assert!(buf.press.event(&WindowEvent::PointerMotion { x: 60.0, y: 36.0 }), "coming over the button repaints");
    assert!(!buf.press.event(&WindowEvent::PointerMotion { x: 62.0, y: 37.0 }), "moving inside it is not");
    assert!(buf.press.event(&WindowEvent::PointerMotion { x: 280.0, y: 70.0 }), "leaving it repaints");
}

#[test]
fn bl4410_a_control_without_its_own_hover_gets_the_overlay_and_one_with_it_does_not() {
    crate::hover::reset();
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let mut buf = Renderer::new(300, 80);
    let rect = (20, 20, 120, 32);
    let paint = |buf: &mut Renderer, handled: bool| {
        buf.clear(theme.bg);
        crate::hover::begin_frame();
        if handled {
            crate::hover::note_handled(rect);
        }
        crate::hover::overlay_unhandled(buf, &theme, &[rect], 6.0);
        buf.pixels().to_vec()
    };
    let rest = paint(&mut buf, false);
    buf.press.event(&WindowEvent::PointerMotion { x: 60.0, y: 36.0 });
    assert_ne!(paint(&mut buf, false), rest, "an unhandled control lifts under the pointer");
    assert_eq!(paint(&mut buf, true), rest, "a control that drew its own hover is left alone");
}

#[test]
fn bl4410_hover_shows_in_both_glass_passes() {
    crate::hover::reset();
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    // `both`: each pass renderer is given the pointer; otherwise only the window's renderer (the black pass) has it, as in an app
    let frame = |pointer: Option<(f64, f64)>, both: bool| {
        let (mut black, mut white) = (Renderer::new(300, 80), Renderer::new(300, 80));
        if let Some((x, y)) = pointer {
            black.press.event(&WindowEvent::PointerMotion { x, y });
            if both {
                white.press.event(&WindowEvent::PointerMotion { x, y });
            }
        }
        crate::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| crate::controls::draw_button_body(b, t, 20, 20, 120, 32))
    };
    let rest = frame(None, false);
    let hovered = frame(Some((60.0, 36.0)), false);
    assert_ne!(rest, hovered, "the glass frame shows the hover");
    assert_eq!(hovered, frame(Some((60.0, 36.0)), true), "the white pass drew the hover too (it sees the window's pointer)");
}

#[test]
fn bl4410_the_pointer_wears_the_i_beam_over_a_field_and_the_hand_over_a_link() {
    use crate::hover::{commit_frame, cursor_at, Cursor};
    let theme = Theme::dark();
    let mut buf = Renderer::new(400, 120);
    crate::controls::draw_field_body(&mut buf, &theme, 20, 20, 200, 32, false);
    crate::link::draw_link(&mut buf, &theme, &mut FontCache::new(13.0), 20, 90, "Learn more", TextSurface::Opaque, crate::link::LinkState::Rest);
    // the frame is not presented yet: the cursor is still the last frame's
    assert_eq!(cursor_at(60.0, 36.0), Cursor::Default, "regions count once their frame is presented");
    commit_frame();
    assert_eq!(cursor_at(60.0, 36.0), Cursor::Text, "the I-beam over the field");
    assert_eq!(cursor_at(30.0, 84.0), Cursor::Pointer, "the hand over the link");
    assert_eq!(cursor_at(350.0, 110.0), Cursor::Default, "the arrow elsewhere");
    // the next frame without the field: its region is gone
    commit_frame();
    assert_eq!(cursor_at(60.0, 36.0), Cursor::Default, "a field no longer drawn no longer has the I-beam");
}

/// BL4410: every app's renderer follows the window's pointer (so the toolkit's controls hover in apps that never fed it the events), the
/// pointer crossing a hover-aware control's edge asks for a frame, and an app that feeds its renderer itself keeps its own.
#[test]
fn bl4410_the_window_pointer_reaches_every_renderer_and_crossings_ask_for_a_frame() {
    use crate::press::{follow, lend, Press};
    use crate::window::WindowEvent;
    let t0 = std::time::Instant::now();
    crate::hover::set_clock(Some(t0));
    crate::hover::reset();
    // a control at (100, 100, 80, 30) showed its hover state last frame (it asked `level`)
    let mut seen = Renderer::new(400, 300);
    let _ = crate::hover::level(&seen, (100, 100, 80, 30), true);
    // the window follows its pointer: motion outside the control asks for nothing, motion onto it asks for a frame
    let mut window = Press::default();
    let mut ev = vec![WindowEvent::PointerMotion { x: 20.0, y: 20.0 }];
    follow(&mut window, &mut ev, t0);
    assert!(!ev.iter().any(|e| matches!(e, WindowEvent::RedrawNeeded)), "idle motion away from controls asks for no frame");
    let mut ev = vec![WindowEvent::PointerMotion { x: 120.0, y: 110.0 }];
    follow(&mut window, &mut ev, t0);
    assert!(ev.iter().any(|e| matches!(e, WindowEvent::RedrawNeeded)), "the pointer entering a control asks for a frame");
    // a renderer the app never fed takes the window's pointer, and keeps following it frame after frame
    let mut lent = Press::default();
    lend(&mut seen.press, window, &mut lent);
    assert!(seen.press.state((100, 100, 80, 30)).hovered, "the window's pointer reached the app's renderer");
    let mut ev = vec![WindowEvent::PointerLeave];
    follow(&mut window, &mut ev, t0);
    assert!(ev.iter().any(|e| matches!(e, WindowEvent::RedrawNeeded)), "the pointer leaving a hovered control asks for a frame");
    lend(&mut seen.press, window, &mut lent);
    assert!(!seen.press.state((100, 100, 80, 30)).hovered, "the renderer followed the pointer out");
    // an app that feeds its renderer the events itself keeps its own pointer
    let mut own = Renderer::new(400, 300);
    own.press.event(&WindowEvent::PointerMotion { x: 300.0, y: 200.0 });
    let before = own.press;
    lend(&mut own.press, window, &mut lent);
    assert_eq!(own.press, before, "an app's own pointer is not overwritten");
    crate::hover::set_clock(None);
    crate::hover::reset();
}
