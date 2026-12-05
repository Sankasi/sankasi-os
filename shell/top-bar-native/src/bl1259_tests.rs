//! Actual worker/result state and production-painted power row sequences.
use super::*;
use crate::power_feedback::{Feedback, Operation, RowFrame};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
fn at(now: Instant, ms: u64) -> Instant {
    now + Duration::from_millis(ms)
}
fn completion(feedback: &mut Feedback, now: Instant) -> crate::power_feedback::Completion {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(done) = feedback.poll(now) {
            return done;
        }
        assert!(Instant::now() < deadline, "mock worker did not complete");
        std::thread::sleep(Duration::from_millis(1));
    }
}
#[test]
fn bl1259_pointer_press_is_immediate_and_release_cancels_outside() {
    let now = Instant::now();
    let mut feedback = Feedback::default();
    assert_eq!(feedback.pointer(true, Some(3)), None);
    assert!(feedback.row(3, now, false).pressed);
    assert!(
        feedback.row(3, now, true).pressed,
        "reduced motion preserves immediate press"
    );
    assert_eq!(feedback.pointer(false, None), None);
    assert!(!feedback.row(3, now, false).pressed);
    feedback.pointer(true, Some(3));
    assert_eq!(
        feedback.pointer(false, Some(4)),
        None,
        "release over another row must cancel"
    );
    feedback.pointer(true, Some(3));
    assert_eq!(feedback.pointer(false, Some(3)), Some(3));
    let (_send, gate) = mpsc::channel();
    feedback.begin(
        Operation::Confirm(crate::state::HubConfirmAction::Suspend),
        3,
        "Requesting confirmation…".into(),
        move || gate.recv().unwrap_or_else(|_| Err("cancelled".into())),
    );
    assert_eq!(feedback.pointer(true, Some(4)), None);
    assert!(
        !feedback.row(4, now, false).pressed,
        "busy operations suppress duplicate presses"
    );
    assert_eq!(feedback.pointer(false, Some(4)), None);
}
#[test]
fn bl1259_pending_worker_is_nonblocking_and_rejects_duplicate_actions() {
    let now = Instant::now();
    let mut feedback = Feedback::default();
    let (send, gate) = mpsc::channel();
    assert!(
        feedback.begin(Operation::Profile(0), 0, "Applying…".into(), move || gate
            .recv()
            .unwrap())
    );
    assert!(feedback.busy());
    assert!(
        feedback.poll(now).is_none(),
        "UI must remain usable before service reply"
    );
    assert!(
        !feedback.begin(Operation::Profile(1), 1, "duplicate".into(), || panic!(
            "duplicate work ran"
        ))
    );
    assert_eq!(
        feedback.row(0, now, false).text.as_deref(),
        Some("Applying…")
    );
    assert_eq!(
        feedback.row(0, now, false).alpha,
        1.0,
        "pending feedback is immediate"
    );
    assert_eq!(
        feedback.checks("balanced", now, false),
        [0.0, 1.0, 0.0],
        "no optimistic applied check"
    );
    send.send(Ok(())).unwrap();
    let done = completion(&mut feedback, now);
    assert_eq!(done.operation, Operation::Profile(0));
    assert!(done.result.is_ok() && done.current_view);
    assert!(!feedback.busy());
    assert_eq!(feedback.row(0, now, false).text.as_deref(), Some("Applied"));
    assert_eq!(feedback.row(0, now, false).alpha, 0.0);
    assert_eq!(
        feedback.row(0, now, false).previous.as_deref(),
        Some("Applying…"),
        "incoming result crossfades from the actual pending label"
    );
    assert_eq!(feedback.row(0, at(now, 140), false).alpha, 1.0);
    let mid = feedback.row(0, at(now, 1470), false).alpha;
    assert!((mid - (1.0 - crate::motion::standard_ease(0.5)) as f32).abs() < 1e-6);
    assert!(feedback.expire(at(now, 1540), false));
    assert!(feedback.row(0, at(now, 1540), false).text.is_none());
}
#[test]
fn bl1259_failure_and_stale_confirmation_do_not_report_applied_or_close_new_view() {
    let now = Instant::now();
    let mut feedback = Feedback::default();
    assert!(
        feedback.begin(Operation::Profile(0), 0, "Applying…".into(), || Err(
            "denied".into()
        ))
    );
    let done = completion(&mut feedback, now);
    assert_eq!(done.result, Err("denied".into()));
    assert_eq!(
        feedback.row(0, at(now, 140), false).text.as_deref(),
        Some("denied") // BL1881: the row says why
    );
    assert_eq!(
        feedback.checks("balanced", at(now, 140), false),
        [0.0, 1.0, 0.0]
    );
    let (send, gate) = mpsc::channel();
    assert!(feedback.begin(
        Operation::Confirm(crate::state::HubConfirmAction::Restart),
        5,
        "Requesting confirmation…".into(),
        move || gate.recv().unwrap()
    ));
    feedback.dismiss();
    send.send(Ok(())).unwrap();
    assert!(
        !completion(&mut feedback, now).current_view,
        "old reply must not close a newer popup"
    );
    assert!(feedback.row(5, now, false).text.is_none());
}
#[test]
fn bl1259_checkmark_timing_easing_reversal_and_reduced_endpoints() {
    let now = Instant::now();
    let mut feedback = Feedback::default();
    assert_eq!(feedback.checks("balanced", now, false), [0.0, 1.0, 0.0]);
    assert_eq!(feedback.checks("performance", now, false), [0.0, 1.0, 0.0]);
    let mid = feedback.checks("performance", at(now, 70), false);
    assert!((mid[0] - crate::motion::standard_ease(0.5) as f32).abs() < 1e-6);
    assert!((mid[0] + mid[1] - 1.0).abs() < 1e-6);
    assert_eq!(
        feedback.checks("balanced", at(now, 70), false),
        mid,
        "reverse from displayed value"
    );
    assert_eq!(
        feedback.checks("balanced", at(now, 210), false),
        [0.0, 1.0, 0.0]
    );
    assert!(
        !feedback.needs_frame(at(now, 210), false),
        "retire after endpoint paint"
    );
    assert_eq!(
        feedback.checks("performance", at(now, 210), true),
        [1.0, 0.0, 0.0]
    );
    assert!(!feedback.needs_frame(at(now, 210), true));
    assert_eq!(
        feedback.checks("performance", at(now, 211), false),
        [1.0, 0.0, 0.0],
        "no replay when reduced motion is disabled"
    );
    feedback.begin(Operation::Profile(0), 0, "Applying…".into(), || Ok(()));
    completion(&mut feedback, now);
    assert_eq!(feedback.row(0, now, true).alpha, 1.0);
    assert!(
        !feedback.needs_frame(now, true),
        "reduced feedback must not run a fade timer"
    );
    assert!(feedback.expire(at(now, 1400), true));
}
fn frame(
    theme: &sankasi_ui::theme::Theme,
    scale: f32,
    checks: [f32; 3],
    row: Option<(usize, RowFrame)>,
) -> Pixmap {
    let mut pm = Pixmap::new((280.0 * scale) as u32, (160.0 * scale) as u32).unwrap();
    pm.fill(Color::from_rgba8(
        theme.panel[0],
        theme.panel[1],
        theme.panel[2],
        255,
    ));
    let mut text = crate::text::TextRenderer::new(13.0);
    for (i, (label, icon)) in [
        ("Performance", "gauge"),
        ("Balanced", "sliders"),
        ("Power Saver", "leaf"),
        ("Restart", "refresh-cw"),
    ]
    .iter()
    .enumerate()
    {
        let idle = RowFrame::default();
        let feedback = row
            .as_ref()
            .filter(|(r, _)| *r == i)
            .map(|(_, f)| f)
            .unwrap_or(&idle);
        draw_power_row(
            &mut pm,
            &mut text,
            theme,
            (12.0, 12.0 + i as f32 * 34.0, 256.0, 32.0),
            label,
            icon,
            false,
            false,
            i == 3,
            checks.get(i).copied(),
            feedback,
            scale,
        );
    }
    pm
}
#[test]
fn bl1259_native_power_frames_crossfade_check_and_show_press_pending_and_result() {
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let now = Instant::now();
            let mut feedback = Feedback::default();
            feedback.checks("balanced", now, false);
            let before = frame(&theme, scale, [0.0, 1.0, 0.0], None);
            let mut sequence = vec![("before".to_string(), before.clone())];
            for ms in [0, 35, 70, 140] {
                let checks = feedback.checks("performance", at(now, ms), false);
                sequence.push((
                    format!("applied-{ms}ms"),
                    frame(&theme, scale, checks, None),
                ));
            }
            assert_eq!(sequence[0].1.data(), sequence[1].1.data());
            assert_ne!(sequence[1].1.data(), sequence[2].1.data());
            assert_ne!(sequence[2].1.data(), sequence[3].1.data());
            assert_ne!(sequence[3].1.data(), sequence[4].1.data());
            let end = frame(&theme, scale, [1.0, 0.0, 0.0], None);
            assert_eq!(end.data(), sequence[4].1.data());
            let reduced = feedback.checks("performance", at(now, 140), true);
            assert_eq!(frame(&theme, scale, reduced, None).data(), end.data());
            let mut result = Feedback::default();
            result.begin(Operation::Profile(0), 0, "Applying…".into(), || Ok(()));
            let pending = frame(
                &theme,
                scale,
                [0.0, 1.0, 0.0],
                Some((0, result.row(0, now, false))),
            );
            completion(&mut result, now);
            let reply0 = frame(
                &theme,
                scale,
                [0.0, 1.0, 0.0],
                Some((0, result.row(0, now, false))),
            );
            assert_eq!(
                pending.data(),
                reply0.data(),
                "service completion starts from the displayed pending label"
            );
            sequence.push(("profile-pending".into(), pending));
            for ms in [70, 140, 1470, 1540] {
                sequence.push((
                    format!("profile-result-{ms}ms"),
                    frame(
                        &theme,
                        scale,
                        [1.0, 0.0, 0.0],
                        Some((0, result.row(0, at(now, ms), false))),
                    ),
                ));
            }
            for (name, feedback) in [
                (
                    "session-pressed",
                    RowFrame {
                        pressed: true,
                        ..Default::default()
                    },
                ),
                (
                    "session-pending",
                    RowFrame {
                        text: Some("Requesting confirmation…".into()),
                        alpha: 1.0,
                        ..Default::default()
                    },
                ),
                (
                    "session-error",
                    RowFrame {
                        text: Some("Could not apply".into()),
                        alpha: 1.0,
                        ..Default::default()
                    },
                ),
            ] {
                let pm = frame(&theme, scale, [0.0, 1.0, 0.0], Some((3, feedback)));
                assert_ne!(pm.data(), before.data(), "visible {name}");
                sequence.push((name.into(), pm));
            }
            if let Some(dir) =
                std::env::var_os("SANKASI_BL1259_EVIDENCE").filter(|_| scale == 1.0 || scale == 2.0)
            {
                let dir = std::path::PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                for (name, pm) in sequence {
                    pm.save_png(dir.join(format!(
                        "{}-{scale}x-{name}.png",
                        if theme.dark { "dark" } else { "light" }
                    )))
                    .unwrap();
                }
            }
        }
    }
}

#[test]
fn bl1259_fractional_label_fade_preserves_absolute_glyph_positions() {
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        let mut text = crate::text::TextRenderer::new(13.0);
        let mut full = Pixmap::new((280.0 * scale) as u32, (120.0 * scale) as u32).unwrap();
        let mut half = full.clone();
        power_label(
            &mut full,
            &mut text,
            (54.0, 46.0, 178.0, 32.0),
            "Applying…",
            [230, 232, 235],
            1.0,
            scale,
        );
        power_label(
            &mut half,
            &mut text,
            (54.0, 46.0, 178.0, 32.0),
            "Applying…",
            [230, 232, 235],
            0.5,
            scale,
        );
        assert!(full.pixels().iter().any(|p| p.alpha() > 200));
        for (i, (a, b)) in full.pixels().iter().zip(half.pixels()).enumerate() {
            assert!(
                (b.alpha() as f32 - a.alpha() as f32 * 0.5).abs() <= 1.0,
                "fade moved glyph coverage at scale={scale} pixel={i}: {} -> {}",
                a.alpha(),
                b.alpha()
            );
        }
    }
}
