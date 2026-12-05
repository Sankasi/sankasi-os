//! BL1275: real snap input/state, palette pixels and cache decisions, on a
//! presentation clock. No the test machine access; floating shadow styling is not assessed.
use crate::{
    gpu, shell, ssd,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, SnapRequest, WindowId},
    wayland_socket::WaylandSocket,
    windows::{self, motion},
};
use std::time::Duration;
const A: WindowId = WindowId(12750);
const B: WindowId = WindowId(12751);
struct Environment {
    old: Vec<(&'static str, Option<std::ffi::OsString>)>,
    _dir: tempfile::TempDir,
}
impl Environment {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let rt = dir.path().join("runtime");
        std::fs::create_dir(&rt).unwrap();
        let old = [
            "HOME",
            "XDG_CONFIG_HOME",
            "XDG_RUNTIME_DIR",
            "SANKASI_NO_XWAYLAND",
        ]
        .into_iter()
        .map(|k| (k, sankasi_env::var_os(k)))
        .collect();
        std::env::set_var("HOME", dir.path());
        std::env::set_var("XDG_CONFIG_HOME", dir.path().join("config"));
        std::env::set_var("XDG_RUNTIME_DIR", rt);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        Self { old, _dir: dir }
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        for (k, v) in &self.old {
            if let Some(v) = v {
                std::env::set_var(k, v);
            } else {
                std::env::remove_var(k);
            }
        }
    }
}
fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (640, 480),
        ..Default::default()
    });
    for (id, x) in [(A, 40), (B, 350)] {
        windows::add_window(
            &mut s,
            id,
            "Motion fixture".into(),
            Rect {
                x,
                y: 120,
                width: 200,
                height: 180,
            },
            "bl1275".into(),
        );
        let ws = s.windows.get_mut(&id).unwrap();
        ws.chrome = true;
        ws.maximized = false;
        ws.tiled = false;
        ws.geometry = Rect {
            x,
            y: 120,
            width: 200,
            height: 180,
        };
        ws.client_pixels = Some(ClientBufferPixels {
            width: 200,
            height: 180,
            scale: 1,
            pixels: [60, 90, 120, 255].repeat(200 * 180),
        });
    }
    windows::set_focus(&mut s, Some(A));
    for ws in s.windows.values_mut() {
        ws.focus_t = None;
        ws.focus_from = None;
    }
    s.motion.active.clear();
    s.motion.seen.extend([A, B]);
    s.motion.ghosts.clear();
    s.display_modes.reduced_motion = false;
    s
}
fn pose(s: &CompositorState, id: WindowId) -> motion::Visual {
    motion::sample(
        &s.motion.active[&id],
        motion::now(),
        motion::frame_of(&s.windows[&id]),
        Rect {
            x: 200,
            y: 450,
            width: 32,
            height: 24,
        },
    )
}
fn bars(s: &CompositorState) -> Vec<Vec<u8>> {
    let look = shell::SsdLook::for_state(s);
    [A, B]
        .into_iter()
        .map(|id| {
            let ws = &s.windows[&id];
            let tb = ssd::titlebar_rect(ws);
            let mut p = vec![0; tb.width as usize * tb.height as usize * 4];
            shell::draw_ssd_at(&mut p, tb.width, tb.height, ws, 1, (tb.x, tb.y), &look);
            p
        })
        .collect()
}
fn near(a: motion::FRect, b: motion::FRect) {
    assert!(
        (a.x - b.x).abs() < 1e-6
            && (a.y - b.y).abs() < 1e-6
            && (a.w - b.w).abs() < 1e-6
            && (a.h - b.h).abs() < 1e-6,
        "{a:?} != {b:?}"
    );
}
#[test]
fn bl1275_real_snap_restore_is_220ms_standard_and_retarget_continuous() {
    let _home = crate::home_guard();
    let _environment = Environment::new();
    for hz in [60u64, 120, 144] {
        let mut s = state();
        let clock = motion::freeze_clock();
        let mut socket = WaylandSocket::bind_with_output(&s.output).unwrap();
        let originals = [A, B].map(|id| s.windows[&id].geometry);
        s.pending_snap
            .extend([(A, SnapRequest::Left), (B, SnapRequest::Right)]);
        socket.apply_snaps(&mut s);
        for id in [A, B] {
            let m = &s.motion.active[&id];
            assert!(matches!(m.kind, motion::Kind::Snap(_)));
            assert_eq!(m.plan.duration_ms, 220.0);
            assert_eq!(m.plan.curve, sankasi_motion::registry().curve("standard"));
            assert_eq!(pose(&s, id).opacity, 1.0);
        }
        let initial = [A, B].map(|id| pose(&s, id).outline);
        let target = [A, B].map(|id| motion::FRect::from(motion::frame_of(&s.windows[&id])));
        let mut elapsed = Duration::ZERO;
        let mut previous = initial;
        for frame in 1..=64 {
            let at = Duration::from_nanos(frame * 1_000_000_000 / hz);
            clock.advance(at - elapsed);
            elapsed = at;
            for (index, id) in [A, B].into_iter().enumerate() {
                let p = pose(&s, id);
                let e = motion::standard((at.as_secs_f64() * 1000.0 / 220.0).min(1.0));
                let (a, b) = (initial[index], target[index]);
                near(
                    p.outline,
                    motion::FRect {
                        x: a.x + (b.x - a.x) * e,
                        y: a.y + (b.y - a.y) * e,
                        w: a.w + (b.w - a.w) * e,
                        h: a.h + (b.h - a.h) * e,
                    },
                );
                assert_eq!(p.done, at >= Duration::from_millis(220));
                if at < Duration::from_millis(220) {
                    assert_ne!(p.outline, previous[index]);
                }
                previous[index] = p.outline;
            }
            if at >= Duration::from_millis(220) {
                break;
            }
        }
        motion::tick(&mut s);
        s.pending_snap.push((A, SnapRequest::Restore));
        socket.apply_snaps(&mut s);
        assert!(matches!(
            s.motion.active[&A].kind,
            motion::Kind::ResizeRestore(_)
        ));
        assert_eq!(s.windows[&A].geometry, originals[0]);
        assert_eq!(s.motion.active[&A].plan.duration_ms, 220.0);
        near(pose(&s, A).outline, target[0]); // no teleport to a dock icon
        clock.advance(Duration::from_millis(70));
        let before = pose(&s, A).outline;
        s.pending_snap.push((A, SnapRequest::Right));
        socket.apply_snaps(&mut s);
        near(pose(&s, A).outline, before);
        clock.advance(Duration::from_millis(220));
        assert!(pose(&s, A).done);
        near(
            pose(&s, A).outline,
            motion::FRect::from(motion::frame_of(&s.windows[&A])),
        );
    }
}
#[test]
fn bl1275_two_window_palette_fades_for_140ms_and_reverses_without_a_jump() {
    let _home = crate::home_guard();
    let _environment = Environment::new();
    for hz in [60u64, 120, 144] {
        for hovered in [false, true] {
            let mut s = state();
            if hovered {
                s.windows.get_mut(&A).unwrap().hovered_button = Some(2);
            }
            let clock = motion::freeze_clock();
            let old = bars(&s);
            windows::set_focus(&mut s, Some(B));
            assert_eq!(
                bars(&s),
                old,
                "focus targets must not switch palette before the first animation sample"
            );
            for id in [A, B] {
                assert_eq!(s.windows[&id].focus_ms, 140);
            }
            let mut previous = old.clone();
            let mut changed = [0u32; 2];
            let mut elapsed = Duration::ZERO;
            let mut key = windows::scene_key(&s);
            let look = shell::SsdLook::for_state(&s);
            let mut gpu_keys = [A, B].map(|id| gpu::layers::bar_parts(&s.windows[&id], 1, &look));
            let mut deco_keys =
                [A, B].map(|id| gpu::layers::deco_parts(&s.windows[&id], 1, &look).1);
            for frame in 1..=40 {
                let at = Duration::from_nanos(frame * 1_000_000_000 / hz);
                clock.advance(at - elapsed);
                elapsed = at;
                let images = bars(&s);
                let eased = motion::standard((at.as_secs_f64() * 1000.0 / 140.0).min(1.0));
                for (i, id) in [A, B].into_iter().enumerate() {
                    let expected = if i == 0 { 1.0 - eased } else { eased };
                    assert!((motion::shadow_focus_mix(&s.windows[&id]) - expected).abs() < 1e-6);
                    if at < Duration::from_millis(140) {
                        if images[i] != previous[i] {
                            changed[i] += 1;
                        }
                        let next = gpu::layers::bar_parts(&s.windows[&id], 1, &look);
                        assert_ne!(next, gpu_keys[i]);
                        gpu_keys[i] = next;
                        let next_deco = gpu::layers::deco_parts(&s.windows[&id], 1, &look).1;
                        assert_ne!(
                            next_deco, deco_keys[i],
                            "decoration title images must track the palette"
                        );
                        deco_keys[i] = next_deco;
                    }
                }
                if at < Duration::from_millis(140) {
                    assert_ne!(windows::scene_key(&s), key);
                    key = windows::scene_key(&s);
                }
                previous = images;
                if at >= Duration::from_millis(140) {
                    break;
                }
            }
            for n in changed {
                assert!(
                    n >= (hz as u32 * 140 / 1000) / 2,
                    "palette must render multiple intermediate images, not only its endpoints"
                );
            }
            let end = bars(&s);
            assert!(
                motion::tick(&mut s),
                "the completed palette needs a final redraw"
            );
            assert!([A, B]
                .into_iter()
                .all(|id| s.windows[&id].focus_t.is_none()));
            assert!(
                !motion::tick(&mut s),
                "settled palettes must stop requesting frames"
            );
            assert_ne!(end[0], old[0]);
            assert_ne!(end[1], old[1]);
            windows::set_focus(&mut s, Some(A));
            clock.advance(Duration::from_millis(40));
            let mid = bars(&s);
            windows::set_focus(&mut s, Some(B));
            assert_eq!(
                bars(&s),
                mid,
                "palette reversal must retain actual displayed pixels"
            );
            clock.advance(Duration::from_millis(140));
            assert_eq!(bars(&s), end);
        }
    }
}
#[test]
fn bl1275_reduced_motion_has_final_geometry_and_palette_immediately() {
    let _home = crate::home_guard();
    let _environment = Environment::new();
    let mut s = state();
    let _clock = motion::freeze_clock();
    s.display_modes.reduced_motion = true;
    let mut socket = WaylandSocket::bind_with_output(&s.output).unwrap();
    let original = s.windows[&A].geometry;
    s.pending_snap
        .extend([(A, SnapRequest::Left), (B, SnapRequest::Right)]);
    socket.apply_snaps(&mut s);
    assert!(s.motion.active.is_empty());
    s.pending_snap.push((A, SnapRequest::Restore));
    socket.apply_snaps(&mut s);
    assert_eq!(s.windows[&A].geometry, original);
    assert!(s.motion.active.is_empty());
    windows::set_focus(&mut s, Some(B));
    for id in [A, B] {
        assert!(s.windows[&id].focus_t.is_none());
    }
    let end = bars(&s);
    assert_eq!(motion::shadow_focus_mix(&s.windows[&A]), 0.0);
    assert_eq!(motion::shadow_focus_mix(&s.windows[&B]), 1.0);
    assert_eq!(bars(&s), end);
}

#[test]
fn bl1275_headless_frame_sequence_has_distinct_geometry_and_palette_frames() {
    let _home = crate::home_guard();
    let _environment = Environment::new();
    let temporary = tempfile::tempdir().unwrap();
    let dir = std::env::var_os("BL1275_EVIDENCE_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| temporary.path().to_owned());
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = state();
    let clock = motion::freeze_clock();
    let mut socket = WaylandSocket::bind_with_output(&s.output).unwrap();
    s.pending_snap
        .extend([(A, SnapRequest::Left), (B, SnapRequest::Right)]);
    socket.apply_snaps(&mut s);
    let mut records = Vec::new();
    let mut previous = None;
    let mut elapsed = 0;
    for ms in [0u64, 55, 110, 165, 220] {
        clock.advance(Duration::from_millis(ms - elapsed));
        elapsed = ms;
        let mut pixels = [20, 24, 30, 255].repeat(640 * 480);
        let mut outlines = Vec::new();
        for id in [A, B] {
            let v = pose(&s, id);
            outlines.push([v.outline.x, v.outline.y, v.outline.w, v.outline.h]);
            motion::draw_bands(&mut pixels, 640, 480, &s.motion.active[&id].snap, &v, 1);
        }
        if let Some(before) = previous {
            assert_ne!(
                pixels, before,
                "snap evidence must contain distinct actual frames"
            );
        }
        previous = Some(pixels.clone());
        image::save_buffer(
            dir.join(format!("snap-{ms:03}.png")),
            &pixels,
            640,
            480,
            image::ColorType::Rgba8,
        )
        .unwrap();
        records.push(serde_json::json!({"phase":"snap","ms":ms,"outlines":outlines}));
    }
    motion::tick(&mut s);
    windows::set_focus(&mut s, Some(B));
    elapsed = 0;
    previous = None;
    for ms in [0u64, 35, 70, 105, 140] {
        clock.advance(Duration::from_millis(ms - elapsed));
        elapsed = ms;
        let images = bars(&s);
        let mut pixels = [20, 24, 30, 255].repeat(640 * 64);
        for (i, id) in [A, B].into_iter().enumerate() {
            let tb = ssd::titlebar_rect(&s.windows[&id]);
            for y in 0..tb.height as usize {
                let src = y * tb.width as usize * 4;
                let dst = ((y + i * 32) * 640) * 4;
                pixels[dst..dst + tb.width as usize * 4]
                    .copy_from_slice(&images[i][src..src + tb.width as usize * 4]);
            }
        }
        if let Some(before) = previous {
            assert_ne!(
                pixels, before,
                "palette evidence must contain distinct actual frames"
            );
        }
        previous = Some(pixels.clone());
        image::save_buffer(
            dir.join(format!("palette-{ms:03}.png")),
            &pixels,
            640,
            64,
            image::ColorType::Rgba8,
        )
        .unwrap();
        records.push(serde_json::json!({"phase":"palette","ms":ms,"mix":[motion::shadow_focus_mix(&s.windows[&A]),motion::shadow_focus_mix(&s.windows[&B])]}));
    }
    std::fs::write(
        dir.join("frames.json"),
        serde_json::to_vec_pretty(&records).unwrap(),
    )
    .unwrap();
}
