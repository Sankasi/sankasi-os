use super::*;
use crate::{
    control_center::{Row2, TileState},
    motion,
};

#[test]
fn bl1368_control_center_press_pixels_are_stationary_under_reduced_motion() {
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        for scale in [1., 2.] {
            let render = |elapsed: f64, release: Option<f64>, reduced: bool| {
                let mut pm = Pixmap::new((220. * scale) as u32, (140. * scale) as u32).unwrap();
                let zoom = motion::press_scale(elapsed, release, reduced);
                // Same centred transformation and production painter as draw_popup.
                let r = Row2 {
                    x: 20. + 90. * (1. - zoom),
                    y: 20. + 50. * (1. - zoom),
                    w: 180. * zoom,
                    h: 100. * zoom,
                };
                draw_cc_tile_bg(
                    &mut pm,
                    &r,
                    TileState::On,
                    false,
                    theme.accent,
                    theme.hover,
                    theme.fg,
                    scale,
                );
                pm
            };
            let final_frame = render(400., Some(300.), true);
            assert!(final_frame.data().chunks_exact(4).any(|p| p[3] > 0));
            for (ms, release) in [
                (0., None),
                (25., None),
                (65., None),
                (65., Some(0.)),
                (100., Some(35.)),
            ] {
                assert!(
                    render(ms, release, true).data() == final_frame.data(),
                    "reduced press must not shrink or spring back"
                );
            }
            assert!(
                render(65., None, false).data() != final_frame.data(),
                "normal pressed tile must still visibly shrink"
            );
        }
    }
}

#[test]
fn bl1368_bar_hover_focus_press_and_switch_pixels_snap_on_the_first_paint() {
    use std::time::{Duration, Instant};
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        for scale in [1., 2.] {
            let t0 = Instant::now();
            let render = |hover: &mut motion::HighlightTransition,
                          press: &mut motion::PressTransition,
                          now: Instant,
                          reduced: bool| {
                let alpha = hover.frame_value(now, reduced) as f32;
                let pushed = press.frame_value(now, reduced);
                let mut pm = Pixmap::new((150. * scale) as u32, (60. * scale) as u32).unwrap();
                let st = motion::button_state(alpha as f64, pushed, false);
                glyphs::draw_button_states(
                    &mut pm,
                    10.,
                    10.,
                    28.,
                    28.,
                    st,
                    theme.hover,
                    theme.token("selected").unwrap_or(theme.hover),
                    theme.accent,
                    scale,
                );
                glyphs::draw_focus_ring(&mut pm, 10., 10., 28., 28., theme.accent, alpha, scale);
                sankasi_toolkit::controls_skia::draw_switch(
                    &mut pm, scale, &theme, 70., 12., alpha,
                );
                pm
            };
            let mut hover = motion::HighlightTransition::settled(false, t0);
            let mut press = motion::PressTransition::new(t0);
            hover.retarget(true, t0, true);
            press.retarget(true, t0, true);
            let first = render(&mut hover, &mut press, t0, true);
            let final_frame = render(&mut hover, &mut press, t0 + Duration::from_secs(1), true);
            assert!(
                first.data() == final_frame.data(),
                "all reduced feedback must already be painted at its endpoint"
            );
            assert!(!hover.needs_frame(t0, true) && !press.needs_frame(true));
            hover.retarget(false, t0, true);
            press.retarget(false, t0, true);
            let released = render(&mut hover, &mut press, t0, true);
            assert!(
                released.data() != first.data(),
                "on and off must actually paint different pixels"
            );
            assert!(
                released.data()
                    == render(&mut hover, &mut press, t0 + Duration::from_secs(1), true).data()
            );
            hover.retarget(true, t0, false);
            press.retarget(true, t0, false);
            let moving = render(
                &mut hover,
                &mut press,
                t0 + Duration::from_millis(25),
                false,
            );
            assert!(
                moving.data() != first.data(),
                "normal feedback retains its measured intermediate frame"
            );
            let snapped = render(&mut hover, &mut press, t0 + Duration::from_millis(25), true);
            assert!(
                snapped.data() == first.data(),
                "live Reduce Motion settles the actual picture immediately"
            );
            let restored = render(
                &mut hover,
                &mut press,
                t0 + Duration::from_millis(26),
                false,
            );
            assert!(
                restored.data() == first.data(),
                "disabling Reduced Motion cannot replay a painted transition"
            );
        }
    }
}
