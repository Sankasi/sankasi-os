//! CG10 retained animations: declared enter and exit motion of layer surfaces, played on the compositor's clock from
//! the surface's last buffer, whatever its client does; windows' declared open and close.

use super::*;
use crate::state::{
    ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId,
};
use std::time::Duration;

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "T".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        });
    s.retained.off = false;
    s.cursor_position = (5.0, 5.0);
    s
}

fn buffer(r: Rect, rgb: [u8; 3]) -> ClientBufferPixels {
    let mut pixels = Vec::new();
    for _ in 0..r.width * r.height {
        pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    ClientBufferPixels {
        width: r.width,
        height: r.height,
        scale: 1,
        pixels,
    }
}

/// A layer surface the way wayland_socket makes one: registered, declared (if `d`), then its first buffer.
fn layer(
    s: &mut CompositorState,
    id: u64,
    kind: ShellKind,
    z: u32,
    r: Rect,
    d: Option<Decl>,
    rgb: [u8; 3],
) {
    let id = ShellSurfaceId(id);
    crate::layer_shell::register_layer_surface(s, id, kind, r, z, 0, None, String::new());
    if let Some(d) = d {
        declare_layer(s, id, d);
    }
    crate::layer_shell::set_layer_buffer(s, id, buffer(r, rgb));
}

#[path = "bl1313_tests.rs"]
mod bl1313_tests;
#[path = "bl1644_tests.rs"]
mod bl1644_tests;

const DOCK: Rect = Rect {
    x: 600,
    y: 960,
    width: 720,
    height: 104,
};
const LAUNCHER: Rect = Rect {
    x: 0,
    y: 0,
    width: 1920,
    height: 1080,
};
const PANEL: Rect = Rect {
    x: 1512,
    y: 52,
    width: 400,
    height: 640,
};

/// Rewind a motion so that `ms` have passed (the compositor's clock is the frame's time).
fn age(p: &mut Play, ms: u64) {
    p.start = Instant::now() - Duration::from_millis(ms);
}

fn px(f: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [f[i], f[i + 1], f[i + 2]]
}

#[test]
fn defaults_follow_where_a_surface_sits() {
    let mut s = state();
    layer(
        &mut s,
        1,
        ShellKind::TopBar,
        20,
        Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 44,
        },
        None,
        [1, 1, 1],
    );
    layer(&mut s, 2, ShellKind::Dock, 20, DOCK, None, [2, 2, 2]);
    layer(
        &mut s,
        3,
        ShellKind::Launcher,
        50,
        LAUNCHER,
        None,
        [3, 3, 3],
    );
    layer(
        &mut s,
        4,
        ShellKind::ControlCentre,
        30,
        PANEL,
        None,
        [4, 4, 4],
    );
    layer(
        &mut s,
        5,
        ShellKind::Wallpaper,
        0,
        LAUNCHER,
        None,
        [5, 5, 5],
    );
    // Home: a full-screen client below the windows
    layer(
        &mut s,
        6,
        ShellKind::ControlCentre,
        10,
        LAUNCHER,
        None,
        [6, 6, 6],
    );
    // a small non-control-centre surface in the top half: the position default still drops it
    layer(&mut s, 7, ShellKind::Launcher, 50, PANEL, None, [7, 7, 7]);
    let e = |id: u64| {
        s.retained
            .entering
            .get(&ShellSurfaceId(id))
            .map(|p| p.effect)
    };
    assert_eq!(e(1), Some(Effect::Drop), "the top bar drops in");
    assert_eq!(e(2), Some(Effect::Rise), "the dock rises");
    assert_eq!(e(3), Some(Effect::Scale), "the launcher scales up");
    // MO41 (b762b3f539): a control-centre panel gets the quick_settings 8 px Rise reveal, not the position default
    assert_eq!(
        e(4),
        Some(Effect::Rise),
        "a control-centre panel rises in (MO41)"
    );
    assert_eq!(e(7), Some(Effect::Drop), "a panel under the top bar drops");
    assert_eq!(e(5), None, "the wallpaper just shows");
    assert_eq!(e(6), None, "Home below the windows just shows");
    let tb = s.shell_surfaces[&ShellSurfaceId(1)].clone();
    assert_eq!(
        resolve_layer(Effect::Default, &tb, (1920, 1080), false),
        Effect::Fade,
        "the top bar leaves with a fade"
    );
}

#[test]
fn a_declared_enter_plays_from_the_first_buffer_and_lands_in_place() {
    let mut s = state();
    let d = Decl {
        enter: Effect::Rise,
        enter_ms: 300,
        ..Default::default()
    };
    layer(&mut s, 7, ShellKind::Dock, 20, DOCK, Some(d), [200, 30, 30]);
    let p = s.retained.entering[&ShellSurfaceId(7)].clone();
    assert_eq!((p.effect, p.ms), (Effect::Rise, 300));
    let at = |ms: u64| {
        let mut q = p.clone();
        age(&mut q, ms);
        sample(&q, Instant::now())
    };
    let v0 = at(0);
    assert!(
        v0.opacity < 0.05 && (v0.bands[0].dst.y - (DOCK.y as f64 + TRAVEL)).abs() < 1.0,
        "starts below, clear: {v0:?}"
    );
    let v1 = at(150);
    assert!(
        v1.bands[0].dst.y > DOCK.y as f64 && v1.bands[0].dst.y < DOCK.y as f64 + TRAVEL,
        "halfway up: {v1:?}"
    );
    assert!(v1.opacity > 0.9, "the fade is quicker than the move");
    let v2 = at(300);
    assert!(
        v2.done && v2.opacity == 1.0 && v2.bands[0].dst.y == DOCK.y as f64,
        "in place: {v2:?}"
    );
    // the frame loop ends it on its own clock
    if let Some(q) = s.retained.entering.get_mut(&ShellSurfaceId(7)) {
        age(q, 300);
    }
    assert!(!tick(&mut s));
    assert!(s.retained.entering.is_empty());
}

#[test]
fn the_motion_does_not_depend_on_the_client_or_on_how_often_frames_come() {
    // a stalled client commits nothing after its first buffer and answers no frame callback: the compositor samples
    // the same curve whether it draws every 4 ms, every 16 ms or skips 200 ms, and ends at the declared time
    let mut s = state();
    layer(
        &mut s,
        8,
        ShellKind::Launcher,
        50,
        LAUNCHER,
        None,
        [10, 10, 10],
    );
    let base = s.retained.entering[&ShellSurfaceId(8)].clone();
    let at = |ms: f64| {
        let mut q = base.clone();
        q.start = Instant::now() - Duration::from_secs_f64(ms / 1000.0);
        sample(&q, Instant::now())
    };
    for t in [0.0, 37.0, 101.0, 250.0, 333.0] {
        let a = at(t).bands[0].dst;
        let b = at(t).bands[0].dst;
        assert!((a.w - b.w).abs() < 0.5, "same frame time, same picture");
    }
    let mut prev = 0.0;
    for t in (0..=base.ms).step_by(16) {
        let w = at(t as f64).bands[0].dst.w;
        assert!(
            w + 0.5 >= prev || w > LAUNCHER.width as f64 * 0.999,
            "grows smoothly at {t} ms: {w} after {prev}"
        );
        prev = w;
    }
    assert!(at(base.ms as f64).done, "ends at {} ms", base.ms);
    assert!(base.ms <= MAX_MS);
}

#[test]
fn durations_are_clamped_and_reduce_motion_is_instant() {
    let mut s = state();
    let d = |ms| Decl {
        enter: Effect::Drop,
        enter_ms: ms,
        exit: Effect::Drop,
        exit_ms: ms,
    };
    layer(
        &mut s,
        9,
        ShellKind::ControlCentre,
        30,
        PANEL,
        Some(d(60_000)),
        [1, 1, 1],
    );
    layer(
        &mut s,
        10,
        ShellKind::ControlCentre,
        30,
        PANEL,
        Some(d(1)),
        [1, 1, 1],
    );
    assert_eq!(
        s.retained.entering[&ShellSurfaceId(9)].ms,
        MAX_MS,
        "a client cannot hold the screen"
    );
    assert_eq!(s.retained.entering[&ShellSurfaceId(10)].ms, MIN_MS);
    s.display_modes.reduced_motion = true;
    layer(
        &mut s,
        11,
        ShellKind::ControlCentre,
        30,
        PANEL,
        Some(d(400)),
        [1, 1, 1],
    );
    let p = s.retained.entering[&ShellSurfaceId(11)].clone();
    assert!(p.reduced && p.ms == 0, "§9 requires zero duration");
    let v = sample(&p, p.start);
    assert!(v.done, "the very first sample must already be final");
    assert_eq!(
        v.bands[0].dst.y, PANEL.y as f64,
        "Reduce Motion: no travel and no fade"
    );
    // look-and-feel section 9: the fade is 0 ms under Reduce motion, so the surface is fully shown at once
    assert_eq!(v.opacity, 1.0);
}

#[test]
fn a_gone_surface_leaves_from_its_last_buffer_and_takes_no_input() {
    let mut s = state();
    let d = Decl {
        enter: Effect::None,
        exit: Effect::Rise,
        exit_ms: 240,
        ..Default::default()
    };
    layer(
        &mut s,
        12,
        ShellKind::Dock,
        20,
        DOCK,
        Some(d),
        [220, 40, 40],
    );
    assert!(
        s.retained.entering.is_empty(),
        "declared none: shows at once"
    );
    // the client went away (killed, crashed, or its process was stopped)
    crate::layer_shell::remove_layer_surface(&mut s, ShellSurfaceId(12));
    assert!(!s.shell_surfaces.contains_key(&ShellSurfaceId(12)));
    assert_eq!(s.retained.exiting.len(), 1, "kept for its exit");
    assert!(
        crate::shell::client_surface_at(&s, 900.0, 1000.0).is_none(),
        "the pointer reaches what is below at once"
    );
    let (w, h) = (1920, 1080);
    let frame_at = |s: &mut CompositorState, ms: u64| {
        let now = s.retained.exiting[0].start + Duration::from_millis(ms);
        let mut f = vec![0u8; (w * h * 4) as usize];
        draw_exiting_at(&mut f, w, h, s, 1, true, now); // the dock's layer is above the windows
        f
    };
    let f = frame_at(&mut s, 0);
    assert_eq!(
        px(&f, w, 900, 970),
        [220, 40, 40],
        "where it was, opaque, when it goes"
    );
    let f = frame_at(&mut s, 160);
    let c = px(&f, w, 900, 1050);
    assert!(c[0] > 10 && c[0] < 200, "sinking and fading: {c:?}");
    assert_eq!(
        px(&f, w, 900, 962),
        [0, 0, 0],
        "its top edge has moved down"
    );
    age(&mut s.retained.exiting[0], 240);
    assert!(!tick(&mut s));
    assert!(s.retained.exiting.is_empty(), "gone when the exit ends");
}

#[test]
fn the_full_frame_draws_the_enter_and_the_exit() {
    let mut s = state();
    layer(
        &mut s,
        13,
        ShellKind::Dock,
        20,
        DOCK,
        Some(Decl {
            enter: Effect::Rise,
            enter_ms: MAX_MS,
            exit: Effect::Rise,
            exit_ms: MAX_MS,
        }),
        [30, 200, 30],
    );
    let id = ShellSurfaceId(13);
    age(s.retained.entering.get_mut(&id).unwrap(), 0);
    let t0 = Instant::now();
    let f = crate::shell::capture_screenshot(&s).unwrap();
    // the frame reads the clock itself: a debug frame on a loaded machine can take long, so only a prompt one counts
    if t0.elapsed() < Duration::from_millis(600) {
        assert_ne!(
            px(&f, 1920, 900, 961),
            [30, 200, 30],
            "not yet in place at the start of its enter"
        );
    } else {
        eprintln!(
            "frame took {:?}: the start-of-enter check is skipped",
            t0.elapsed()
        );
    }
    age(s.retained.entering.get_mut(&id).unwrap(), 2000);
    let f = crate::shell::capture_screenshot(&s).unwrap();
    assert_eq!(
        px(&f, 1920, 900, 970),
        [30, 200, 30],
        "in place once it ended"
    );
    tick(&mut s);
    crate::layer_shell::remove_layer_surface(&mut s, id);
    age(&mut s.retained.exiting[0], 0);
    let f = crate::shell::capture_screenshot(&s).unwrap();
    let c = px(&f, 1920, 900, 970);
    assert!(
        c[1] > 150 && c[0] < 40,
        "still drawn as it starts to leave (a debug frame takes a while): {c:?}"
    );
}

#[test]
fn a_newer_buffer_replaces_the_picture_of_an_enter_in_progress() {
    let mut s = state();
    layer(
        &mut s,
        14,
        ShellKind::Launcher,
        50,
        LAUNCHER,
        None,
        [10, 10, 10],
    );
    let id = ShellSurfaceId(14);
    let started = s.retained.entering[&id].start;
    crate::layer_shell::set_layer_buffer(&mut s, id, buffer(LAUNCHER, [90, 90, 90]));
    let p = &s.retained.entering[&id];
    assert_eq!(p.start, started, "the motion keeps its time");
    assert_eq!(
        &p.snap.pixels[..3],
        &[90, 90, 90],
        "and shows what the client drew last"
    );
}

#[test]
fn none_and_the_off_switch_show_and_remove_at_once() {
    let mut s = state();
    let none = Decl {
        enter: Effect::None,
        exit: Effect::None,
        ..Default::default()
    };
    layer(&mut s, 15, ShellKind::Dock, 20, DOCK, Some(none), [1, 1, 1]);
    crate::layer_shell::remove_layer_surface(&mut s, ShellSurfaceId(15));
    assert!(s.retained.entering.is_empty() && s.retained.exiting.is_empty());
    s.retained.off = true;
    layer(&mut s, 16, ShellKind::Dock, 20, DOCK, None, [1, 1, 1]);
    crate::layer_shell::remove_layer_surface(&mut s, ShellSurfaceId(16));
    assert!(
        s.retained.entering.is_empty() && s.retained.exiting.is_empty(),
        "off: as before CG10"
    );
    assert!(!tick(&mut s));
}

#[test]
fn the_switch_reads_layout_json() {
    let on: crate::config::LayoutConfig =
        serde_json::from_value(serde_json::json!({"schema": 1})).unwrap();
    assert_eq!(on.motion.retained, None, "on unless turned off");
    let off: crate::config::LayoutConfig =
        serde_json::from_value(serde_json::json!({"schema": 1, "motion": {"retained": false}}))
            .unwrap();
    assert_eq!(off.motion.retained, Some(false));
}

#[test]
fn windows_declare_none_or_fade_for_their_open_and_close() {
    use crate::state::WindowId;
    let mut s = state();
    let add = |s: &mut CompositorState, id: u64, d: Option<Decl>| {
        let wid = WindowId(id);
        let at = Rect {
            x: 100 + id as i32 * 10,
            y: 100,
            width: 400,
            height: 300,
        };
        crate::windows::add_window(s, wid, format!("W{id}"), at, String::new());
        s.windows.get_mut(&wid).unwrap().client_pixels = Some(buffer(at, [9, 9, 9]));
        if let Some(d) = d {
            declare_window(s, wid, d);
        }
        wid
    };
    let plain = add(&mut s, 1, None);
    let instant = add(
        &mut s,
        2,
        Some(Decl {
            enter: Effect::None,
            exit: Effect::None,
            ..Default::default()
        }),
    );
    let soft = add(
        &mut s,
        3,
        Some(Decl {
            enter: Effect::Fade,
            exit: Effect::Fade,
            ..Default::default()
        }),
    );
    crate::windows::motion::tick(&mut s);
    assert!(
        !s.motion.active[&plain].reduced,
        "the window's own open motion"
    );
    assert!(
        !s.motion.active.contains_key(&instant),
        "declared none: no open motion"
    );
    // BL677 (d08e7318c): a declared fade replaces the spatial motion with opacity at the desktop's own open/close timing, so
    // with Reduce motion off it is a motion (in fade mode: `reduced`), and it is only immediate under Reduce motion (below)
    assert!(s.motion.active[&soft].reduced, "declared fade: the window fades in instead of the spatial open");
    let ws = s.windows.remove(&instant).unwrap();
    crate::windows::motion::window_closed(&mut s, &ws);
    assert!(s.motion.ghosts.is_empty(), "declared none: gone at once");
    let ws = s.windows.remove(&soft).unwrap();
    crate::windows::motion::window_closed(&mut s, &ws);
    assert!(s.motion.ghosts.iter().all(|g| g.reduced) && !s.motion.ghosts.is_empty(), "declared fade: it fades out");
    // under the system Reduce motion everything is instant, a declared fade included (BL3284: look-and-feel.md section 9, 0 ms)
    s.display_modes.reduced_motion = true;
    let calm = add(
        &mut s,
        4,
        Some(Decl { enter: Effect::Fade, exit: Effect::Fade, ..Default::default() }),
    );
    crate::windows::motion::tick(&mut s);
    assert!(!s.motion.active.contains_key(&calm), "declared fade under Reduce motion: instant, no cross-fade");
    // and a window that declared none stays instant even then
    let still = add(&mut s, 5, Some(Decl { enter: Effect::None, exit: Effect::None, ..Default::default() }));
    crate::windows::motion::tick(&mut s);
    assert!(!s.motion.active.contains_key(&still), "declared none under Reduce motion: instant");
    s.motion.ghosts.clear();
    let ws = s.windows.remove(&still).unwrap();
    crate::windows::motion::window_closed(&mut s, &ws);
    assert!(s.motion.ghosts.is_empty(), "declared none under Reduce motion: gone at once");
    let ws = s.windows.remove(&calm).unwrap();
    crate::windows::motion::window_closed(&mut s, &ws);
    assert!(s.motion.ghosts.is_empty(), "declared fade under Reduce motion: gone at once");
    tick(&mut s);
    assert!(
        s.retained.window_decl.is_empty(),
        "declarations of closed windows are dropped"
    );
}

#[test]
fn the_engine_and_the_compositor_speak_the_same_protocol() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let ours = std::fs::read_to_string(root.join("protocols/sankasi-motion-v1.xml")).unwrap();
    let engine =
        std::fs::read_to_string(root.join("../crates/sankasi-ui/protocols/sankasi-motion-v1.xml")).unwrap();
    assert_eq!(
        ours, engine,
        "copy compositor/protocols/sankasi-motion-v1.xml to engine/protocols"
    );
    for (name, v) in [
        ("none", 0),
        ("default", 1),
        ("fade", 2),
        ("rise", 3),
        ("drop", 4),
        ("scale", 5),
    ] {
        assert!(
            ours.contains(&format!("name=\"{name}\" value=\"{v}\"")),
            "{name}"
        );
        assert_eq!(Effect::from_wire(v), Effect::parse(name).unwrap());
    }
}

#[test]
fn mo41_quick_settings_ms_comes_from_the_token() {
    assert_eq!(super::quick_settings_ms(), 180);
    assert_eq!(super::duration(Effect::QuickSettings, 0, true, false), 180);
}

#[test]
fn mo41_default_durations_come_from_tokens() {
    assert_eq!(
        super::duration(Effect::Fade, 0, true, false),
        sankasi_motion::token_ms("normal") as u32
    );
    assert_eq!(
        super::duration(Effect::Rise, 0, false, false),
        sankasi_motion::token_ms("window") as u32
    );
}

#[test]
fn bl1368_reduced_retained_layer_first_and_dismissed_frames_are_final_pixels() {
    let mut s=state();
    s.display_modes.reduced_motion=true;
    s.display_modes.reduced_transparency=true;
    let r=Rect{x:400,y:160,width:240,height:160};
    let baseline=crate::shell::capture_screenshot(&s).unwrap();
    layer(&mut s,1368,ShellKind::ControlCentre,30,r,Some(Decl{enter:Effect::Rise,exit:Effect::Fade,enter_ms:400,exit_ms:400}),[30,200,30]);
    let id=ShellSurfaceId(1368);
    // Freeze the first instant: the renderer's own CPU work must not consume
    // an incorrect fade before the test can inspect its first pixels.
    s.retained.entering.get_mut(&id).unwrap().start=Instant::now()+Duration::from_secs(10);
    let first=crate::shell::capture_screenshot(&s).unwrap();
    age(s.retained.entering.get_mut(&id).unwrap(),2000);
    let settled=crate::shell::capture_screenshot(&s).unwrap();
    crate::shell::bl1368_capture_tests::save("retained-layer-reduced-first.png",1920,1080,&first);
    crate::shell::bl1368_capture_tests::save("retained-layer-reduced-final.png",1920,1080,&settled);
    assert_eq!(px(&first,1920,500,220),[30,200,30],"real composed popover must already show its full client colour");
    for y in r.y as u32..(r.y+r.height as i32) as u32 {
        for x in r.x as u32..(r.x+r.width as i32) as u32 { assert_eq!(px(&first,1920,x,y),px(&settled,1920,x,y)); }
    }
    crate::layer_shell::remove_layer_surface(&mut s,id);
    if let Some(exit)=s.retained.exiting.last_mut() { exit.start=Instant::now()+Duration::from_secs(10); }
    let gone=crate::shell::capture_screenshot(&s).unwrap();
    crate::shell::bl1368_capture_tests::save("retained-layer-reduced-dismissed.png",1920,1080,&gone);
    for y in r.y as u32..(r.y+r.height as i32) as u32 {
        for x in r.x as u32..(r.x+r.width as i32) as u32 { assert_eq!(px(&gone,1920,x,y),px(&baseline,1920,x,y),"no retained exit ghost"); }
    }
    assert!(!tick(&mut s),"no reduced animation ticks remain");
}

#[test]
fn bl1368_live_reduce_motion_finishes_a_retained_layer_before_its_next_frame() {
    let mut s=state();
    let r=Rect{x:400,y:160,width:240,height:160};
    layer(&mut s,1368,ShellKind::ControlCentre,30,r,None,[30,200,30]);
    s.retained.entering.get_mut(&ShellSurfaceId(1368)).unwrap().start=Instant::now()+Duration::from_secs(10);
    s.display_modes.reduced_motion=true;
    let frame=crate::shell::capture_screenshot(&s).unwrap();
    assert_eq!(px(&frame,1920,500,220),[30,200,30],"live preference must affect the very next composed frame");
    assert!(!tick(&mut s));
    s.display_modes.reduced_motion=false;
    assert!(s.retained.entering.is_empty()&&s.retained.exiting.is_empty(),"finished motion cannot replay when the preference is disabled");
}

/// BL2027: the launcher's (a layer surface's) transitions report logical completion and removal.
#[test]
fn bl2027_a_layer_surface_enter_completes_and_its_exit_completes_before_it_is_removed() {
    use sankasi_motion::completion::AnimationEvent as E;
    let mut s = state();
    s.retained.off = false;
    layer(&mut s, 2027, ShellKind::Dock, 20, DOCK, Some(Decl { enter: Effect::Rise, enter_ms: 240, exit: Effect::Rise, exit_ms: 240, ..Default::default() }), [200, 30, 30]);
    let id = ShellSurfaceId(2027);
    assert!(s.retained.entering.contains_key(&id), "the enter is playing");
    tick(&mut s);
    assert!(s.completion.take_events().is_empty(), "not complete while it plays");
    age(s.retained.entering.get_mut(&id).unwrap(), 300);
    tick(&mut s);
    assert_eq!(s.completion.take_events(), vec![E::LogicallyComplete("layer.2027.enter".into())]);
    // it goes: the exit plays, and the surface's removal waits for it to complete
    crate::layer_shell::remove_layer_surface(&mut s, id);
    assert_eq!(s.retained.exiting.len(), 1);
    tick(&mut s);
    assert!(s.completion.take_events().is_empty(), "the surface is gone but its exit has not completed");
    age(&mut s.retained.exiting[0], 300);
    tick(&mut s);
    assert_eq!(s.completion.take_events(), vec![E::LogicallyComplete("layer.2027.exit".into()), E::Removed("layer.2027.exit".into())], "complete before removed");
}
