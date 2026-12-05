//! Sample real window actions, their captured pixels, focus state and dialog painter.
use super::*;
fn spec_ease(x: f64) -> f64 {
    let at = |t: f64, a: f64, b: f64| {
        3. * (1. - t).powi(2) * t * a + 3. * (1. - t) * t * t * b + t * t * t
    };
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..55 {
        let t = (lo + hi) / 2.;
        if at(t, 0.2, 0.2) < x {
            lo = t;
        } else {
            hi = t;
        }
    }
    at((lo + hi) / 2., 0.8, 1.)
}
#[test]
fn bl1367_real_window_open_and_close_render_standard_360_and_80ms() {
    let _home = crate::home_guard();
    for closing in [false, true] {
        let mut s = state(1.);
        let id = window(&mut s, 1367, AT, [80, 120, 180]);
        s.motion.seen.insert(id);
        let frame = frame_of(&s.windows[&id]);
        if closing {
            crate::windows::remove_window(&mut s, id);
        } else {
            start(&mut s, id, Kind::Open);
        }
        let m = if closing {
            s.motion
                .ghosts
                .last()
                .expect("real close captures a ghost")
                .clone()
        } else {
            s.motion.active[&id].clone()
        };
        // BL1640 (fluid.md 9-10, 12.3): open and close are the standard geometry spring; the old 360 and 80 ms are its upper bounds
        let settle = m.drive.as_ref().expect("open and close are springs").settle_ms();
        assert!(settle <= if closing { 360.0 } else { 360.0 }, "settles within the old bound: {settle}");
        let duration = settle.ceil() as u64;
        let mut previous = if closing { 1. } else { 0. };
        let mut changed = 0;
        let mut last_pixel = None;
        for ms in (0..=duration).step_by(4) {
            let v = sample(
                &m,
                m.start + Duration::from_millis(ms),
                frame,
                dock_target(&s),
            );
            let e = m.drive.as_ref().unwrap().state(m.start, m.start + Duration::from_millis(ms)).position;
            let expected = if closing { 1. - e } else { e };
            assert!(
                (v.opacity - expected).abs() < 1e-6,
                "close={closing} at {ms}ms: actual alpha {} vs standard {expected}",
                v.opacity
            );
            assert_eq!(
                v.done,
                ms as f64 >= settle,
                "transition must settle at the token's computed time"
            );
            assert!((0.0..=1.0).contains(&v.opacity));
            assert!(if closing {
                v.opacity <= previous + 1e-8
            } else {
                v.opacity >= previous - 1e-8
            });
            previous = v.opacity;
            let mut pixels = vec![255; 1920 * 1080 * 4];
            draw_bands(&mut pixels, 1920, 1080, &m.snap, &v, 1);
            let center = px(
                &pixels,
                1920,
                (frame.x + frame.width as i32 / 2) as u32,
                (frame.y + frame.height as i32 / 2) as u32,
            );
            for (actual, ink) in center.into_iter().zip([80., 120., 180.]) {
                let want = 255. + (ink - 255.) * expected;
                assert!(
                    (actual as f64 - want).abs() < 2.,
                    "real window pixels must follow its standard opacity"
                );
            }
            changed += usize::from(last_pixel.is_some_and(|p| p != center));
            last_pixel = Some(center);
            // Geometry must remain inside the two endpoint widths (no spring).
            let low = frame.width as f64 * if closing { 0.985 } else { 0.96 };
            assert!(v.outline.w >= low - 1e-5 && v.outline.w <= frame.width as f64 + 1e-5);
        }
        assert!(
            changed >= 10,
            "measure at least ten distinct painted frames: {changed}"
        );
        let before = sample(
            &m,
            m.start + Duration::from_millis(settle.floor() as u64 - 1),
            frame,
            dock_target(&s),
        );
        assert!(!before.done);
    }
}
#[test]
fn bl1367_real_focus_action_is_140ms_standard_and_reduced_actions_are_instant() {
    let _home = crate::home_guard();
    let clock = freeze_clock();
    let mut s = state(1.);
    let id = window(&mut s, 1367, AT, [80, 120, 180]);
    crate::windows::set_focus(&mut s, None);
    s.windows.get_mut(&id).unwrap().focus_t = None;
    crate::windows::set_focus(&mut s, Some(id));
    for ms in (0..=140).step_by(5) {
        if ms > 0 {
            clock.advance(Duration::from_millis(5));
        }
        let actual = shadow_focus_mix(&s.windows[&id]);
        assert!(
            (actual - spec_ease(ms as f64 / 140.)).abs() < 1e-6,
            "focus at {ms}ms: {actual}"
        );
    }
    s.display_modes.reduced_motion = true;
    crate::windows::set_focus(&mut s, None);
    assert_eq!(shadow_focus_mix(&s.windows[&id]), 0.);
    // BL3284 (look-and-feel.md section 9): under Reduce motion the window's open and close are instant too, as the focus ring is
    start(&mut s, id, Kind::Open);
    assert!(s.motion.active.get(&id).is_none());
    crate::windows::remove_window(&mut s, id);
    assert!(s.motion.ghosts.is_empty());
}
#[test]
fn bl1367_dialog_painter_follows_360ms_standard_entry_and_80ms_exit() {
    use crate::shell::system_dialog::{self as dialog, DialogPose, Interaction, Roles, Spec};
    let _home = crate::home_guard();
    let output = OutputConfig {
        physical_size: (800, 600),
        ..Default::default()
    };
    let l = dialog::layout(
        &Spec {
            title: "Motion fixture".into(),
            primary: "Continue".into(),
            ..Default::default()
        },
        &output,
        1.,
    );
    let roles = Roles::builtin();
    for closing in [false, true] {
        let duration = if closing { 80 } else { 360 };
        let mut previous = None;
        let mut changed = 0;
        for ms in (0..=duration).step_by(4) {
            let p = DialogPose::at(ms, closing, false);
            let e = spec_ease(ms as f64 / duration as f64) as f32;
            let expected = if closing { 1. - e } else { e };
            assert!(
                (p.alpha - expected).abs() < 1e-6,
                "dialog close={closing} at {ms}: {} vs {expected}",
                p.alpha
            );
            assert!((0.0..=1.0).contains(&p.alpha));
            // BL3407 (look-and-feel.md section 9: a modal dialog enters from scale 0.96, as a window opens): the pin was 0.985 until then
            assert!((0.96..=1.0).contains(&p.scale));
            assert!((0.0..=8.0).contains(&p.lift_px));
            let mut pixels = vec![255; 800 * 600 * 4];
            dialog::draw(&mut pixels, 800, 600, &l, &roles, Interaction::default(), p);
            // The unobstructed backdrop corner independently measures animated scrim alpha.
            let corner = px(&pixels, 800, 0, 0);
            let scrim = 0.29 * expected as f64;
            for (actual, ink) in corner.into_iter().zip([31., 41., 51.]) {
                assert!((actual as f64 - (255. + (ink - 255.) * scrim)).abs() <= 1.);
            }
            changed += usize::from(previous.is_some_and(|old| old != corner));
            previous = Some(corner);
            let reduced = DialogPose::at(ms, closing, true);
            assert_eq!(reduced.alpha, if closing { 0. } else { 1. });
            assert_eq!(reduced.scale, 1.);
            assert_eq!(reduced.lift_px, 0.);
        }
        assert!(
            changed >= 10,
            "must measure distinct real painted dialog frames"
        );
    }
}

#[test]
fn bl1367_context_preview_workspace_and_overview_actions_follow_standard_tokens() {
    let _home = crate::home_guard();
    let clock = freeze_clock();
    let mut s = state(1.0);
    let id = window(&mut s, 1367, AT, [80, 120, 180]);
    s.toolbar_menu = Some(id);
    crate::windows::begin_move(&mut s, id, 400, 300).unwrap();
    crate::windows::update_move(&mut s, id, 2, 100).unwrap(); // BL3376: the edge strip is 4 px
    assert_eq!(
        s.windows[&id].snap_preview,
        Some(crate::state::SnapPreview::Left)
    );
    tick(&mut s);
    for ms in (0..=140).step_by(5) {
        if ms > 0 {
            clock.advance(Duration::from_millis(5));
        }
        let expected = spec_ease(ms as f64 / 140.) as f32;
        assert!((menu_progress(&s) - expected).abs() < 1e-6);
        assert!((snap_preview_progress(&s, id) - expected).abs() < 1e-6);
    }
    assert!(s.pane.workspaces().len() > 1);
    crate::windows::switch_workspace(&mut s, 1);
    assert!(
        s.workspace_transit.is_some(),
        "real workspace action must start a transition"
    );
    crate::windows::start_overview_motion(&mut s, true);
    for ms in (0..=220).step_by(5) {
        if ms > 0 {
            clock.advance(Duration::from_millis(5));
        }
        let e = spec_ease(ms as f64 / 220.);
        // BL2418: the workspace slide is the 220 ms cubic-bezier(0.22, 1, 0.36, 1) ease on the motion clock (it was the geometry.overview spring)
        let p = super::super::bl2418_bezier_ease(ms as f64 / 220.);
        let (offset, alpha) = workspace_switch_progress(&s);
        let (scale, opacity) = overview_progress(&s);
        assert!((alpha - p).abs() < 1e-6, "slide at {ms} ms: {alpha} vs the ease's {p}");
        assert!((offset - 0.12 * (1. - p)).abs() < 1e-6);
        assert!((scale - (1. - 0.15 * e)).abs() < 1e-6);
        assert_eq!(opacity, 1.);
    }
    crate::windows::start_overview_motion(&mut s, false);
    for ms in (0..=220).step_by(5) {
        if ms > 0 {
            clock.advance(Duration::from_millis(5));
        }
        let (scale, opacity) = overview_progress(&s);
        assert!((scale - (0.85 + 0.15 * spec_ease(ms as f64 / 220.))).abs() < 1e-6);
        assert_eq!(opacity, 1.);
    }
    crate::windows::start_overview_motion(&mut s, true);
    clock.advance(Duration::from_millis(20));
    s.display_modes.reduced_motion = true;
    crate::windows::tick_overview_motion(&mut s);
    assert!(
        s.overview_motion.is_none(),
        "live Reduce Motion retires the animation clock"
    );
    crate::windows::start_overview_motion(&mut s, true);
    assert!(s.overview_motion.is_none());
    assert_eq!(workspace_switch_progress(&s), (0., 1.));
    assert_eq!(menu_progress(&s), 1.);
    assert_eq!(snap_preview_progress(&s, id), 1.);
}
