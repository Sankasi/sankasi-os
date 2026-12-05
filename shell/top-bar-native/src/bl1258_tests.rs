//! Frame-clock tests use the production control sampler and the actual painters.
use super::*;
use crate::motion::{notification_frame, HighlightTransition};
use std::time::{Duration, Instant};

// Independent inversion of the specified CSS curve (not the production solver).
fn reference(t: f64) -> f64 {
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..48 {
        let s = (lo + hi) / 2.;
        let x = 0.6 * (1. - s) * s + s * s * s;
        if x < t {
            lo = s;
        } else {
            hi = s;
        }
    }
    let s = (lo + hi) / 2.;
    2.4 * (1. - s).powi(2) * s + 3. * (1. - s) * s * s + s.powi(3)
}
fn paint(theme: &sankasi_ui::theme::Theme, tab: f32, knob: f32) -> Pixmap {
    let mut p = Pixmap::new(640, 280).unwrap();
    let mut text = crate::text::TextRenderer::new(13.);
    let pal = crate::today_draw::Palette {
        fg: theme.fg,
        muted: theme.mut_,
        accent: theme.accent,
        accent2: theme.accent,
        hover: theme.hover,
        border: theme.line,
    };
    crate::today_draw::draw_tabs(&mut p, &mut text, &pal, 320., tab, 2.);
    draw_status_switch(&mut p, 262., 104., knob, theme, 2.);
    p
}
fn centre(p: &Pixmap, y: usize, from: usize, to: usize, test: impl Fn([u8; 4]) -> bool) -> f64 {
    let xs: Vec<_> = (from..to)
        .filter(|x| {
            test(
                p.data()[(y * 640 + x) * 4..(y * 640 + x) * 4 + 4]
                    .try_into()
                    .unwrap(),
            )
        })
        .collect();
    assert!(!xs.is_empty(), "control ink must actually be present");
    (*xs.first().unwrap() + *xs.last().unwrap() + 1) as f64 / 4.
}
fn positions(p: &Pixmap, theme: &sankasi_ui::theme::Theme, expected_knob: f64) -> (f64, f64) {
    let y = ((crate::today::TAB_TOP + 4.) * 2.) as usize;
    // BL2395: the trough is an opaque quiet fill, so the pill is the hover fill lifted off it (BL1742)
    let pill_fill = crate::today_draw::active_segment_fill(theme.hover, theme.line);
    let pill = centre(p, y, 0, 640, |c| {
        c == [pill_fill[0], pill_fill[1], pill_fill[2], 255]
    });
    let y = 228;
    // BL1711: the knob is white at every point of the slide (only its position moves)
    let _ = expected_knob;
    let expected: [u8; 3] = [255; 3];
    let knob = centre(p, y, 524, 596, |c| {
        (0..3).all(|i| c[i].abs_diff(expected[i]) <= 1)
    });
    (pill, knob)
}
#[test]
fn bl1258_rendered_tab_and_dnd_follow_fast_standard_without_overshoot() {
    let out = std::env::temp_dir().join("sankasi-bl1258-motion");
    std::fs::create_dir_all(&out).unwrap();
    for (name, theme) in [
        ("dark", sankasi_ui::theme::Theme::dark()),
        ("light", sankasi_ui::theme::Theme::light()),
    ] {
        let now = Instant::now();
        let mut tab = HighlightTransition::settled(false, now);
        let mut dnd = HighlightTransition::settled(false, now);
        tab.retarget(true, now, false);
        let mut sequence = Pixmap::new(640, 280 * 15).unwrap();
        for step in 0..=14 {
            let ms = step * 10;
            let at = now + Duration::from_millis(ms);
            let (t, k) = notification_frame(&mut tab, &mut dnd, true, at, false);
            let p = paint(&theme, t, k);
            let eased = reference(ms as f64 / 140.);
            let (pill, knob) = positions(&p, &theme, eased);
            // The measured pill centres travel 142 px, the switch thumb 16 px.
            assert!(
                (pill - (89. + 142. * eased)).abs() < 0.6,
                "{name} {ms}ms tab ink {pill}, ease {eased}"
            );
            assert!(
                (knob - (272. + 16. * eased)).abs() < 0.7,
                "{name} {ms}ms knob ink {knob}, ease {eased}"
            );
            assert!((89. - 0.6..=231. + 0.6).contains(&pill));
            assert!((272. - 0.7..=288. + 0.7).contains(&knob));
            if step == 7 {
                assert!(
                    pill > 210.,
                    "halfway must visibly differ from linear travel"
                );
            }
            sequence.draw_pixmap(
                0,
                step as i32 * 280,
                p.as_ref(),
                &Default::default(),
                Transform::identity(),
                None,
            );
        }
        assert!(!tab.needs_frame(now + Duration::from_millis(140), false));
        assert!(!dnd.needs_frame(now + Duration::from_millis(140), false));
        sequence
            .save_png(out.join(format!("{name}-forward.png")))
            .unwrap();
        let start = now + Duration::from_millis(200);
        tab.retarget(false, start, false);
        for step in 0..=14 {
            let at = start + Duration::from_millis(step * 10);
            let (t, k) = notification_frame(&mut tab, &mut dnd, false, at, false);
            let e = reference(step as f64 / 14.);
            let (pill, knob) = positions(&paint(&theme, t, k), &theme, 1. - e);
            assert!((pill - (231. - 142. * e)).abs() < 0.6);
            assert!((knob - (288. - 16. * e)).abs() < 0.7);
        }
    }
}
#[test]
fn bl1258_reversal_and_live_reduce_motion_keep_the_displayed_endpoint() {
    let theme = sankasi_ui::theme::Theme::dark();
    let now = Instant::now();
    let mut tab = HighlightTransition::settled(false, now);
    let mut dnd = HighlightTransition::settled(false, now);
    tab.retarget(true, now, false);
    notification_frame(&mut tab, &mut dnd, true, now, false);
    let at = now + Duration::from_millis(30);
    let (t, k) = notification_frame(&mut tab, &mut dnd, true, at, false);
    let before = paint(&theme, t, k);
    tab.retarget(false, at, false);
    let (t, k) = notification_frame(&mut tab, &mut dnd, false, at, false);
    assert!(
        before.data() == paint(&theme, t, k).data(),
        "reversal must start at the displayed pixels"
    );
    let (t, k) = notification_frame(&mut tab, &mut dnd, false, at, true);
    assert!(paint(&theme, t, k).data() == paint(&theme, 0., 0.).data());
    assert!(!tab.needs_frame(at, true) && !dnd.needs_frame(at, true));
    tab.retarget(true, at, true);
    let (t, k) = notification_frame(&mut tab, &mut dnd, true, at, true);
    assert!(paint(&theme, t, k).data() == paint(&theme, 1., 1.).data());
    // Turning reduced motion off must not replay the discarded phase.
    let (t, k) = notification_frame(
        &mut tab,
        &mut dnd,
        true,
        at + Duration::from_millis(1),
        false,
    );
    assert!(paint(&theme, t, k).data() == paint(&theme, 1., 1.).data());
    assert!(!tab.needs_frame(at, false) && !dnd.needs_frame(at, false));
}
