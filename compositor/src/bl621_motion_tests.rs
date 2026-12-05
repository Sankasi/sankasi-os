//! BL621: real SSD pixels and CPU/GPU invalidation at presentation timestamps.
use crate::{
    shell, ssd,
    state::{CompositorState, OutputConfig, Rect, WindowId, WindowState},
    windows,
};
use std::time::Duration;
const ID: WindowId = WindowId(621);
fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (640, 480),
        scale: 1.0,
        ..Default::default()
    });
    windows::add_window(
        &mut s,
        ID,
        "Timing fixture".into(),
        Rect {
            x: 100,
            y: 120,
            width: 400,
            height: 220,
        },
        "bl621".into(),
    );
    windows::set_focus(&mut s, Some(ID));
    let ws = s.windows.get_mut(&ID).unwrap();
    ws.geometry = Rect {
        x: 100,
        y: 120,
        width: 400,
        height: 220,
    };
    ws.chrome = true;
    ws.maximized = false;
    ws.fullscreen = false;
    ws.tiled = false;
    ws.focus_t = None;
    ws.focus_from = None;
    s.motion.active.clear();
    s.motion.ghosts.clear();
    s.animation_trace.clear();
    s
}
fn paint(ws: &WindowState, look: &shell::SsdLook) -> Vec<u8> {
    let mut pixels = vec![0; 640 * 480 * 4];
    shell::draw_window_edge(&mut pixels, 640, 480, ws, 1, (0, 0), look);
    shell::draw_ssd(&mut pixels, 640, 480, ws, 1, look);
    pixels
}

#[test]
fn bl621_ssd_press_uses_presented_frames_gpu_keys_and_one_terminal_frame() {
    let _home = crate::home_guard();
    for hz in [60u64, 120, 144] {
        let mut s = state();
        let clock = windows::motion::freeze_clock();
        let look = shell::SsdLook::for_state(&s);
        windows::set_pressed_button(&mut s, ID, Some(2));
        assert_eq!(s.windows[&ID].press_ms, 80);
        let rest = paint(&s.windows[&ID], &look);
        let mut previous = rest.clone();
        let mut scene = windows::scene_key(&s);
        let mut gpu = crate::gpu::layers::deco_parts(&s.windows[&ID], 1, &look).1;
        let mut elapsed = Duration::ZERO;
        let mut changed_frames = 0;
        let mut samples = 0;
        for index in 1..=16 {
            let at = Duration::from_nanos(index * 1_000_000_000 / hz);
            clock.advance(at - elapsed);
            elapsed = at;
            let active = windows::motion::tick(&mut s);
            let next_scene = windows::scene_key(&s);
            let next_gpu = crate::gpu::layers::deco_parts(&s.windows[&ID], 1, &look).1;
            let actual = paint(&s.windows[&ID], &look);
            if at < Duration::from_millis(80) {
                assert!(
                    active,
                    "{hz} Hz: press must request another frame at {at:?}"
                );
                assert_ne!(
                    next_scene, scene,
                    "CPU cache must observe each presentation pose"
                );
                assert_ne!(
                    next_gpu, gpu,
                    "GPU decoration must observe each presentation pose"
                );
                let p = ssd::press_progress(&s.windows[&ID]);
                assert!(p > 0.0 && p < 1.0);
            } else {
                assert!(active, "the endpoint needs one final redraw");
                assert!(s.windows[&ID].press_t.is_none());
                assert_eq!(ssd::press_progress(&s.windows[&ID]), 1.0);
                assert!(
                    !windows::motion::tick(&mut s),
                    "held feedback must become idle"
                );
                assert!(actual != rest, "measure actual pressed pixels");
            }
            changed_frames += usize::from(actual != previous);
            previous = actual;
            scene = next_scene;
            gpu = next_gpu;
            samples += 1;
            if at >= Duration::from_millis(80) {
                break;
            }
        }
        assert!(
            changed_frames >= 3,
            "{hz} Hz: actual SSD press pixels must change"
        );
        assert!(samples >= 5);
        println!(
            "BL621_SSD_PRESS,hz={hz},terminal_ms={:.3},pixel_frames={changed_frames}",
            elapsed.as_secs_f64() * 1000.0
        );
    }
}

#[test]
fn bl621_live_reduce_motion_retires_a_running_press_and_never_resumes_it() {
    let _home = crate::home_guard();
    for held in [false, true] {
        let mut s = state();
        let clock = windows::motion::freeze_clock();
        windows::set_pressed_button(&mut s, ID, Some(2));
        clock.advance(Duration::from_millis(17));
        if !held {
            windows::set_pressed_button(&mut s, ID, None);
        }
        assert!(s.windows[&ID].press_t.is_some());
        s.display_modes.reduced_motion = true;
        assert!(
            windows::motion::tick(&mut s),
            "snap must request its endpoint frame"
        );
        assert!(s.windows[&ID].press_t.is_none());
        assert_eq!(ssd::press_progress(&s.windows[&ID]), held as u8 as f32);
        assert!(!windows::motion::tick(&mut s));
        let look = shell::SsdLook::for_state(&s);
        let snapped = paint(&s.windows[&ID], &look);
        s.display_modes.reduced_motion = false;
        clock.advance(Duration::from_millis(1));
        assert!(!windows::motion::tick(&mut s));
        assert!(
            paint(&s.windows[&ID], &look) == snapped,
            "settled pixels cannot resume"
        );
    }
}

#[test]
fn bl621_focus_pixels_follow_standard_easing_for_all_140ms() {
    let _home = crate::home_guard();
    for focused in [false, true] {
        let mut s = state();
        let clock = windows::motion::freeze_clock();
        if focused {
            windows::set_focus(&mut s, None);
            s.windows.get_mut(&ID).unwrap().focus_t = None;
            windows::set_focus(&mut s, Some(ID));
        } else {
            windows::set_focus(&mut s, None);
        }
        assert_eq!(s.windows[&ID].focus_ms, 140);
        let look = shell::SsdLook::for_state(&s);
        let curve = sankasi_motion::Curve::Bezier([0.2, 0.8, 0.2, 1.0]);
        for ms in (0..=140).step_by(10) {
            if ms != 0 {
                clock.advance(Duration::from_millis(10));
            }
            let eased = curve.eval(ms as f64 / 140.0);
            let expected = if focused { eased } else { 1.0 - eased };
            let ws = &s.windows[&ID];
            assert!(
                (windows::motion::shadow_focus_mix(ws) - expected).abs() < 1e-6,
                "focus={focused}, {ms} ms must use standard easing"
            );
            let actual = paint(ws, &look);
            assert!(
                actual.iter().any(|v| *v != 0),
                "measure a visible SSD fixture"
            );
            // Independently pose the SSD at the expected blend at phase zero;
            // compare the real border/ring painter, not merely the registry value.
            let mut reference = ws.clone();
            reference.focus_t = Some(windows::motion::now());
            reference.focus_from = Some(expected);
            let reference = paint(&reference, &look);
            assert!(
                actual
                    .iter()
                    .zip(&reference)
                    .all(|(a, b)| a.abs_diff(*b) <= 1),
                "focus pixels at {ms} ms"
            );
        }
        assert!(windows::motion::tick(&mut s));
        assert!(!windows::motion::tick(&mut s));
    }
}
