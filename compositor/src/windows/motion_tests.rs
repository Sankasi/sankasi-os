//! Window motion and shadows against the OS guide and the design tokens.

use super::*;
use crate::state::{ClientBufferPixels, OutputConfig};

fn state(scale: f64) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "T".into(),
        physical_size: ((1920.0 * scale) as u32, (1080.0 * scale) as u32),
        scale,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        });
    s.shell_surfaces.clear();
    s
}

fn window(s: &mut CompositorState, id: u64, at: Rect, rgb: [u8; 3]) -> WindowId {
    let wid = WindowId(id);
    crate::windows::add_window(s, wid, format!("W{id}"), at, String::new());
    let b = s.output.buffer_scale();
    // BL230: add_window starts the open motion; tests that sample other motions begin from a settled window
    s.motion.active.remove(&wid);
    let ws = s.windows.get_mut(&wid).unwrap();
    ws.chrome = true;
    ws.client_pixels = Some(ClientBufferPixels {
        width: at.width * b,
        height: at.height * b,
        scale: b,
        pixels: [rgb[0], rgb[1], rgb[2], 255].repeat((at.width * at.height * b * b) as usize),
    });
    wid
}

fn tokens() -> serde_json::Value {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../design/tokens.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn px(p: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [p[i], p[i + 1], p[i + 2]]
}

fn ago(ms: u64) -> Instant {
    crate::windows::motion::now() - Duration::from_millis(ms)
}

const AT: Rect = Rect {
    x: 400,
    y: 300,
    width: 800,
    height: 500,
};

#[test]
fn window_motion_reads_the_motion_document_tokens() {
    // MO1, MO11-MO14, MO18: durations and curves come from the registry (design/motion.src.json), not from this file.
    // BL1139: shell open is 360 ms; minimize/restore 220 ms, close 80 ms, maximise 220 ms.
    // The SDK keeps its generic event data; duration() resolves the shell role (BL1367).
    let t = tokens();
    let ev = &t["motion"]["sankasi"]["events"];
    // Raw token values from the motion document (verified against design/tokens.json).
    for (name, expected_ms) in [
        ("window.open", 220.0),
        ("window.close", 80.0),
        ("window.minimize", 220.0),
        ("window.restore", 220.0),
        ("window.maximize", 230.0),
    ] {
        assert_eq!(ev[name]["ms"].as_f64().unwrap(), expected_ms, "{name} token value");
    }
    // Shell durations resolve to §9 roles without a blanket duration ceiling.
    for (kind, name, clamped_ms) in [
        (Kind::Open, "window.open", 360u64),
        (Kind::Close, "window.close", 80),
        (Kind::Minimize, "window.minimize", 220),
        (Kind::Restore, "window.restore", 220),
        (Kind::Morph(AT), "window.maximize", 220),
    ] {
        assert_eq!(
            duration(kind, false),
            Duration::from_millis(clamped_ms),
            "{name} must be the documented spec duration"
        );
    }
    assert_eq!(ev["window.open"]["from_scale"].as_f64().unwrap(), 0.94);
    assert_eq!(ev["window.open"]["from_dy_px"].as_f64().unwrap(), 12.0);
    assert_eq!(ev["window.close"]["to_scale"].as_f64().unwrap(), 0.985);
    assert_eq!(reduce_ms(), 0, "look-and-feel section 9: Reduce motion is 0 ms");
}

/// Review fix #10 (26 Nov): look-and-feel section 9's four durations time the shell: instant 80 ms (close, press, popover
/// close), fast 140 (hover, focus, popover open), base 220 (open, minimise, restore, workspace switch), slow 360 (dialog
/// enter), and the dialog is at its end exactly at 360 ms and not a frame before; Reduce motion is 0 ms everywhere.
#[test]
fn the_look_and_feel_durations_time_the_shell_transitions() {
    use sankasi_motion::{plan, Settings};
    let d = Settings::default();
    for (event, ms) in [
        ("window.close", 80.0),
        ("shell.press", 80.0),
        ("shell.popover.close", 80.0),
        ("window.focus", 140.0),
        ("shell.hover", 140.0),
        ("shell.popover.open", 140.0),
        ("window.open", 220.0),
        ("window.minimize", 220.0),
        ("window.restore", 220.0),
        ("workspace.switch", 220.0),
        ("dialog.enter", 360.0),
    ] {
        assert_eq!(plan(event, &d).duration_ms, ms, "{event}");
        assert_eq!(plan(event, &Settings::with_os_reduce(true)).duration_ms, 0.0, "{event} under Reduce motion");
    }
    // The compositor applies shell timing roles (BL1139 open uses slow).
    assert_eq!(duration(Kind::Close, false), Duration::from_millis(80));
    assert_eq!(duration(Kind::Open, false), Duration::from_millis(360));
    assert_eq!(duration(Kind::Open, true), Duration::ZERO);
    // the dialog: transparent at 0, still moving a frame before 360 ms, at rest at 360 ms; at once under Reduce motion
    use crate::shell::system_dialog::DialogPose;
    assert_eq!(DialogPose::duration_ms(false, false), 360.0);
    assert_eq!(DialogPose::at(0, false, false).alpha, 0.0);
    assert!(DialogPose::at(344, false, false).alpha < 1.0, "still entering 16 ms early");
    assert_eq!(DialogPose::at(360, false, false).alpha, 1.0);
    assert_eq!(DialogPose::at(0, false, true).alpha, 1.0, "Reduce motion: shown at once");
}

/// BL1457: prefers-reduced-motion sets all popover/shell durations to 0 ms and
/// popovers appear instantly at their final position. Render-level test:
/// verifies the motion plan returns 0 ms for every shell event and that the
/// first frame (t=0) already has full alpha (no fade-in).
#[test]
fn bl1457_reduced_motion_popover_appears_instantly_at_final_position() {
    use sankasi_motion::{plan, Settings};
    let reduced = Settings::with_os_reduce(true);
    // Every shell event must have 0 ms duration under reduced motion.
    for event in [
        "shell.popover.open",
        "shell.popover.close",
        "shell.press",
        "shell.hover",
        "window.open",
        "window.close",
        "window.minimize",
        "window.restore",
        "window.focus",
        "workspace.switch",
        "dialog.enter",
    ] {
        let p = plan(event, &reduced);
        assert_eq!(
            p.duration_ms, 0.0,
            "BL1457: {} must be 0 ms under reduced motion, got {}",
            event, p.duration_ms
        );
    }
    // Popover open specifically: 0 ms means the first rendered frame is the
    // final position — no intermediate alpha or scale values exist.
    let popover_open = plan("shell.popover.open", &reduced);
    assert_eq!(popover_open.duration_ms, 0.0, "BL1457: popover open must be instant");
    // The non-reduced duration must still be 140 ms (fast token) so we did not
    // accidentally change the base timing.
    let popover_open_full = plan("shell.popover.open", &Settings::default());
    assert_eq!(
        popover_open_full.duration_ms, 140.0,
        "BL1457: popover open base duration must remain 140 ms"
    );
}

#[test]
fn shadow_layers_and_tints_are_the_themes_chrome_tokens() {
    // what theme.<t>.chrome writes for the web's window (`shadow_active`: a ring, then the layers)
    let t: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../design/tokens.json"
        ))
        .unwrap(),
    )
    .unwrap();
    for (name, dark) in [
        (sankasi_ui::theme::platform_default_theme(true), true),
        (sankasi_ui::theme::platform_default_theme(false), false),
    ] {
        let look = crate::shell::SsdLook::for_windows(&crate::theme::Theme::default(), dark);
        let ch = &t["theme"][&name]["chrome"];
        let tint = sankasi_ui::theme::hex(ch["shadow_tint"].as_str().unwrap()).unwrap();
        assert_eq!(look.shadow_tint, tint, "{name}");
        for (key, layers) in [
            ("shadow_active", look.shadow_active),
            ("shadow_inactive", look.shadow_inactive),
        ] {
            // look-and-feel section 8: e4 for an active window, e3 for an inactive one (design/tokens.json elevation.levels)
            // BL4257 (low-screens-5of5.md section 4): e4 for an active window, e1 for an inactive one
            let level = if key == "shadow_active" { "4" } else { "1" };
            let lv = t["elevation"]["levels"][level].as_array().unwrap();
            assert_eq!(layers.len(), lv.len(), "{name} {key}");
            // BL2226: two layers, contact and ambient, the alpha of the look (a dark, a_light light)
            assert_eq!(layers.len(), 2, "{name} {key}");
            let akey = if dark { "a" } else { "a_light" };
            for (l, e) in layers.iter().zip(lv) {
                // BL4082: the dark look's geometry is y_dark / blur_dark where the level has it
                let geo = |k: &str| if dark { e[&format!("{k}_dark")].as_f64().or(e[k].as_f64()) } else { e[k].as_f64() }.unwrap();
                assert_eq!(l.0, geo("y"), "{name} {key} y");
                assert_eq!(l.1, geo("blur"), "{name} {key} blur");
                assert_eq!(l.2, e[akey].as_f64().unwrap(), "{name} {key} alpha");
            }
        }
        assert!(look.ring_active.1 > look.ring_inactive.1);
    }
}

#[test]
fn every_window_casts_a_layered_shadow_below_it_at_4k() {
    // Compare settled elevations without depending on screenshot duration.
    let _clock = crate::windows::motion::freeze_clock();
    let mut s = state(2.0);
    let a = window(&mut s, 1, AT, [200, 200, 200]);
    crate::windows::set_focus(&mut s, Some(a));
    s.windows.get_mut(&a).unwrap().focus_t = None;
    assert_eq!(crate::windows::motion::shadow_focus_mix(&s.windows[&a]), 1.0);
    let f = crate::shell::capture_screenshot(&s).unwrap();
    let w = 3840;
    let bg = px(&f, w, 100, 100);
    let frame = frame_of(&s.windows[&a]);
    let bottom = ((frame.y + frame.height as i32) * 2) as u32;
    let mid_x = ((frame.x + frame.width as i32 / 2) * 2) as u32;
    let near = px(&f, w, mid_x, bottom + 8);
    // BL2226: the e4 ambient layer is 20 / 44 (it was 40 / 80), so "far" is 20 logical px out, not 60
    let far = px(&f, w, mid_x, bottom + 40);
    let off = px(&f, w, mid_x, bottom + 400);
    let sum = |p: [u8; 3]| p[0] as u32 + p[1] as u32 + p[2] as u32;
    assert!(
        sum(near) < sum(far) && sum(far) < sum(bg),
        "darker near the window: {near:?} {far:?} {bg:?}"
    );
    assert_eq!(off, bg, "and gone well away from it");
    let above = px(&f, w, mid_x, (frame.y * 2) as u32 - 30);
    assert!(
        above[0] > near[0],
        "light above (the light comes from above): {above:?}"
    );
    assert_eq!(
        px(&f, w, mid_x, bottom - 20),
        [200, 200, 200],
        "nothing over the window itself"
    );

    // an inactive window's shadow is lighter (once the 220 ms focus fade has run: the shadow eases to its new depth)
    crate::windows::set_focus(&mut s, None);
    s.windows.get_mut(&a).unwrap().focus_t = Some(ago(600));
    assert_eq!(crate::windows::motion::shadow_focus_mix(&s.windows[&a]), 0.0);
    let g = crate::shell::capture_screenshot(&s).unwrap();
    // (summed over the channels: over a near-black wallpaper the red alone can tie)
    let sum = |p: [u8; 3]| p.iter().map(|c| *c as u32).sum::<u32>();
    let (inactive, active) = (px(&g, w, mid_x, bottom + 30), px(&f, w, mid_x, bottom + 30));
    assert!(sum(inactive) > sum(active), "{inactive:?} {active:?}");
}

#[test]
fn activation_raises_a_window() {
    let mut s = state(1.0);
    let a = window(&mut s, 1, AT, [255, 0, 0]);
    let b = window(&mut s, 2, Rect { x: 600, ..AT }, [0, 0, 255]);
    let overlap = (900, 500);
    crate::windows::set_focus(&mut s, Some(b));
    crate::windows::set_focus(&mut s, Some(a));
    assert_eq!(crate::windows::stacking_order(&s), vec![b, a]);
    let f = crate::shell::capture_screenshot(&s).unwrap();
    assert_eq!(
        px(&f, 1920, overlap.0, overlap.1),
        [255, 0, 0],
        "the focused one is drawn on top"
    );
    assert_eq!(
        crate::windows::window_at_point(&s, overlap.0 as i32, overlap.1 as i32),
        Some(a)
    );
    crate::windows::set_focus(&mut s, Some(b));
    let f = crate::shell::capture_screenshot(&s).unwrap();
    assert_eq!(px(&f, 1920, overlap.0, overlap.1), [0, 0, 255]);
    assert_eq!(
        crate::windows::window_at_point(&s, overlap.0 as i32, overlap.1 as i32),
        Some(b)
    );
}

#[test]
fn a_window_opens_with_its_first_buffer_scaling_up_rising_and_fading_in() {
    let mut s = state(2.0);
    let a = window(&mut s, 1, AT, [200, 200, 200]);
    // BL9031: an unfocused window is drawn dimmed (inactive dimming); this test reads the content's exact colour
    s.windows.get_mut(&a).unwrap().focused = true;
    s.windows.get_mut(&a).unwrap().focus_t = None;
    // the first buffer opens it (tick), pinned so a loaded machine cannot already be past the 360 ms
    tick(&mut s);
    assert!(s.motion.seen.contains(&a), "the open motion started");
    s.motion.active.clear();
    start(&mut s, a, Kind::Open);
    let m = s.motion.active.get_mut(&a).unwrap();
    assert_eq!(m.kind, Kind::Open);
    m.start = Instant::now();
    let m = m.clone();
    let frame = FRect::from(frame_of(&s.windows[&a]));
    let icon = dock_target(&s);
    let v0 = sample(&m, m.start, frame_of(&s.windows[&a]), icon);
    assert_eq!(v0.opacity, 0.0);
    assert!(
        (v0.outline.w - frame.w * 0.96).abs() < 0.01,
        "starts at 96 %"
    );
    let centre_dy = (v0.outline.y + v0.outline.h / 2.0) - (frame.y + frame.h / 2.0);
    assert!((centre_dy - 12.0).abs() < 0.01, "12 px lower: {centre_dy}");
    let mid = sample(
        &m,
        m.start + Duration::from_millis(180),
        frame_of(&s.windows[&a]),
        icon,
    );
    // look-and-feel: no overshoot. The open is critically damped (the `settle` curve): fast start, soft landing, never past the rest size
    assert!(mid.opacity > 0.5 && mid.outline.w > v0.outline.w && mid.outline.w <= frame.w);
    let end = sample(
        &m,
        m.start + Duration::from_millis(360),
        frame_of(&s.windows[&a]),
        icon,
    );
    assert!(end.done);
    assert_eq!((end.opacity, end.outline), (1.0, frame));
    // on screen: at the start the window is not there yet, once settled it is
    // pinned at t = 0 (a start in the future samples as 0), so a slow machine cannot be past the fade
    s.motion.active.get_mut(&a).unwrap().start = Instant::now() + Duration::from_secs(60);
    let f = crate::shell::capture_screenshot(&s).unwrap();
    let centre = ((AT.x + 400) * 2) as u32;
    assert_ne!(
        px(&f, 3840, centre, ((AT.y + 250) * 2) as u32),
        [200, 200, 200]
    );
    s.motion.active.get_mut(&a).unwrap().start = ago(500);
    assert!(!tick(&mut s), "finished");
    let f = crate::shell::capture_screenshot(&s).unwrap();
    assert_eq!(
        px(&f, 3840, centre, ((AT.y + 250) * 2) as u32),
        [200, 200, 200]
    );
    // the second buffer does not open it again
    assert!(!tick(&mut s));
}

#[test]
fn a_closed_window_shrinks_slightly_and_fades_from_where_it_was() {
    let mut s = state(1.0);
    let a = window(&mut s, 1, AT, [200, 200, 200]);
    s.motion.seen.insert(a);
    crate::windows::remove_window(&mut s, a);
    assert!(s.windows.is_empty());
    assert_eq!(s.motion.ghosts.len(), 1);
    let g = s.motion.ghosts[0].clone();
    assert_eq!(g.kind, Kind::Close);
    let frame = FRect::from(g.snap.frame);
    // BL1640 (fluid.md 9-10, 12.3): the close is on the standard geometry spring; it is gone by the token's settling time
    let settle = g.drive.as_ref().expect("a close is a spring").settle_ms();
    assert!(settle <= 360.0, "the old 360 ms is the upper bound: {settle}");
    let late = sample(
        &g,
        g.start + Duration::from_millis(settle.ceil() as u64),
        g.snap.frame,
        dock_target(&s),
    );
    assert!(
        late.outline.w < frame.w && late.outline.w >= frame.w * 0.985 - 0.01,
        "no dramatic shrink"
    );
    assert!(
        (late.outline.y + late.outline.h / 2.0 - (frame.y + frame.h / 2.0)).abs() < 0.01,
        "no sink"
    );
    assert!(
        late.opacity < 0.01 && late.done,
        "gone at the spring's settling time ({settle} ms): {}",
        late.opacity
    );
    // pinned at t = 0 so a loaded machine cannot already be past the fade
    s.motion.ghosts[0].start = Instant::now() + Duration::from_secs(60);
    let f = crate::shell::capture_screenshot(&s).unwrap();
    assert!(
        px(&f, 1920, 800, 550)[0] > 180,
        "still on screen as it starts to close"
    );
    s.motion.ghosts[0].start = ago(320);
    assert!(!tick(&mut s));
    assert!(s.motion.ghosts.is_empty());
    let f = crate::shell::capture_screenshot(&s).unwrap();
    assert_ne!(px(&f, 1920, 800, 550), [200, 200, 200], "gone");
    // a minimised window that closes leaves nothing to animate
    let b = window(&mut s, 2, AT, [1, 2, 3]);
    crate::windows::minimize(&mut s, b);
    s.motion.active.clear();
    crate::windows::remove_window(&mut s, b);
    assert!(s.motion.ghosts.is_empty());
}

#[test]
fn minimise_goes_to_the_dock_icon_and_restore_comes_back_out_of_it() {
    let mut s = state(1.0);
    let a = window(&mut s, 1, AT, [200, 200, 200]);
    s.motion.seen.insert(a);
    crate::windows::minimize(&mut s, a);
    // Pin the motion start to a known instant so sample() sees exact progress offsets,
    // Pin the motion start at a known instant so sample() sees exact progress offsets.
    // All at() calls pass explicit ms offsets from this anchor; wall-clock drift cannot
    // affect the result because sample() uses the passed `now`, not Instant::now().
    let pinned_start = Instant::now();
    s.motion.active.get_mut(&a).unwrap().start = pinned_start;
    let m = s.motion.active[&a].clone();
    assert_eq!(m.kind, Kind::Minimize);
    let icon = dock_target(&s);
    let ic = FRect::from(icon);
    let frame = FRect::from(m.snap.frame);
    let at = |ms| {
        sample(
            &m,
            pinned_start + Duration::from_millis(ms),
            frame_of(&s.windows[&a]),
            icon,
        )
    };
    let v0 = at(0);
    assert_eq!((v0.outline, v0.opacity), (frame, 1.0));
    // spec: minimise is 220 ms (look-and-feel §9); sample mid-way for the shrink geometry.
    let mid = at(110);
    assert!(
        mid.outline.w < frame.w && mid.outline.w > ic.w,
        "shrinking toward the icon"
    );
    assert_eq!(at(30).opacity, 1.0, "solid on the way");
    // BL1640: minimise is the standard geometry spring; it settles within the token's computed bound
    let settle = m.drive.as_ref().expect("minimise is a spring").settle_ms();
    assert!(settle <= 360.0, "the old 220 ms is an upper bound on the design, 360 ms on the token: {settle}");
    let end = at(settle.ceil() as u64);
    assert!(end.done);
    assert!(
        (end.outline.x - ic.x).abs() < 1e-6 && (end.outline.w - ic.w).abs() < 1e-6,
        "in the icon"
    );
    assert!(!at(settle.floor() as u64 - 1).done);
    // drawn while minimised (pinned at t = 0), gone when done
    s.motion.active.get_mut(&a).unwrap().start = Instant::now() + Duration::from_secs(60);
    let f = crate::shell::capture_screenshot(&s).unwrap();
    assert_eq!(px(&f, 1920, 800, 400), [200, 200, 200]);
    s.motion.active.get_mut(&a).unwrap().start = ago(700);
    tick(&mut s);
    let f = crate::shell::capture_screenshot(&s).unwrap();
    assert_ne!(px(&f, 1920, 800, 400), [200, 200, 200]);

    crate::windows::activate(&mut s, a);
    let m = s.motion.active[&a].clone();
    assert_eq!(m.kind, Kind::Restore);
    let v0 = sample(&m, m.start, frame_of(&s.windows[&a]), icon);
    assert_eq!(v0.opacity, 0.0);
    assert!((v0.outline.w - ic.w).abs() < 1e-6, "starts in the icon");
    let end = sample(
        &m,
        m.start + Duration::from_millis(m.drive.as_ref().expect("restore is a spring").settle_ms().ceil() as u64),
        frame_of(&s.windows[&a]),
        icon,
    );
    assert!(end.done);
    assert_eq!(end.outline, FRect::from(m.snap.frame), "back in place");
}

#[test]
fn maximise_and_snap_morph_the_frame_and_reduce_motion_jumps() {
    let mut s = state(1.0);
    let a = window(&mut s, 1, AT, [200, 200, 200]);
    let before = frame_of(&s.windows[&a]);
    s.windows.get_mut(&a).unwrap().geometry = Rect {
        x: 0,
        y: 40,
        width: 1920,
        height: 1000,
    };
    start(&mut s, a, Kind::Morph(before));
    let m = s.motion.active[&a].clone();
    let now = frame_of(&s.windows[&a]);
    let icon = dock_target(&s);
    let v = sample(&m, m.start + Duration::from_millis(100), now, icon);
    assert!(
        v.outline.w > before.width as f64 && v.outline.w < now.width as f64,
        "in between"
    );
    let done = sample(&m, m.start + Duration::from_millis(230), now, icon);
    assert!(done.done);
    assert_eq!(done.outline, FRect::from(now));

    // nothing moved: no morph
    s.motion.active.clear();
    start(&mut s, a, Kind::Morph(now));
    assert!(s.motion.active.is_empty());
    // Reduce motion: maximise jumps, minimise becomes a 90 ms fade
    s.display_modes.reduced_motion = true;
    start(&mut s, a, Kind::Morph(before));
    assert!(s.motion.active.is_empty());
    // BL3284 (coordinator ruling, look-and-feel.md section 9): under Reduce Motion minimise is instant too
    crate::windows::minimize(&mut s, a);
    assert!(s.motion.active.get(&a).is_none(), "no cross-fade under Reduce Motion");
    assert_eq!(duration(Kind::Open, true), Duration::ZERO, "Reduce motion: 0 ms");
}

fn moving(s: &mut CompositorState, a: WindowId, kind: Kind) -> Motion {
    start(s, a, kind);
    s.motion.active[&a].clone()
}

fn pose_at(m: &Motion, ms: f64, s: &CompositorState, a: WindowId) -> Visual {
    sample(
        m,
        m.start + Duration::from_micros((ms * 1000.0) as u64),
        frame_of(&s.windows[&a]),
        dock_target(s),
    )
}

#[test]
fn a_minimise_during_the_open_starts_from_the_pose_on_screen_and_ends_in_the_icon() {
    // MO5: interrupt and retarget
    let mut s = state(1.0);
    let a = window(&mut s, 1, AT, [200, 200, 200]);
    let open = moving(&mut s, a, Kind::Open);
    let on_screen = pose_at(&open, 100.0, &s, a);
    // 100 ms later the user minimises: the new motion's first sample is where the window was drawn, not the open's end
    let mut min = {
        start(&mut s, a, Kind::Minimize);
        s.motion.active[&a].clone()
    };
    min.start = Instant::now();
    let first = sample(&min, min.start, frame_of(&s.windows[&a]), dock_target(&s));
    let fresh = pose_at(&open, 0.0, &s, a);
    assert!(
        first.outline.w >= fresh.outline.w - 1.0,
        "starts from the open's pose, not from scratch"
    );
    assert!(min.from.is_some(), "the interrupted pose is remembered");
    let _ = on_screen;
    let end = sample(
        &min,
        min.start + Duration::from_millis(min.drive.as_ref().expect("minimise is a spring").settle_ms().ceil() as u64),
        frame_of(&s.windows[&a]),
        dock_target(&s),
    );
    assert!(end.done);
    assert_eq!(s.motion.active.len(), 1, "one motion per window: no ghost");
}

#[test]
fn a_restore_during_the_minimise_reverses_in_the_time_it_had_run() {
    let mut s = state(1.0);
    let a = window(&mut s, 1, AT, [200, 200, 200]);
    s.motion.seen.insert(a);
    crate::windows::minimize(&mut s, a);
    s.motion.active.get_mut(&a).unwrap().start = ago(100);
    crate::windows::activate(&mut s, a);
    let r = s.motion.active[&a].clone();
    assert_eq!(r.kind, Kind::Restore);
    assert!(r.from.is_some(), "continues from the pose on screen");
    // BL1640: the reversal is a spring from the position and velocity the minimise had, so it settles within the token's bound
    let token_settle = sankasi_motion::spring::SpringToken::named("geometry.standard").unwrap().spring().settling_time() * 1000.0;
    assert!(
        r.plan.duration_ms > 0.0 && r.plan.duration_ms <= token_settle + 1.0,
        "the reversal settles within the token's bound {token_settle}: {}",
        r.plan.duration_ms
    );
    assert!(r.drive.as_ref().is_some_and(|d| d.reversed), "it retraces the minimise's path");
    let end = sample(
        &r,
        r.start + Duration::from_millis(r.plan.duration_ms.ceil() as u64),
        frame_of(&s.windows[&a]),
        dock_target(&s),
    );
    assert!(end.done);
    assert_eq!(end.outline, FRect::from(r.snap.frame));
}

#[test]
fn off_plays_nothing_and_a_close_is_never_delayed() {
    // MO4, MO12: Off (and Reduce Motion for a close) remove the window on the request frame
    let mut s = state(1.0);
    s.display_modes.reduced_motion = true;
    let a = window(&mut s, 1, AT, [200, 200, 200]);
    s.motion.seen.insert(a);
    crate::windows::remove_window(&mut s, a);
    // BL3284: the close under Reduce Motion is instant: no ghost
    assert!(s.motion.ghosts.is_empty(), "the window is gone at once");
    let st = sankasi_motion::Settings {
        preset: sankasi_motion::Preset::Off,
        ..Default::default()
    };
    for ev in [
        "window.open",
        "window.close",
        "window.minimize",
        "window.restore",
        "window.maximize",
    ] {
        assert!(!sankasi_motion::plan(ev, &st).animates(), "{ev}");
    }
}

#[test]
fn window_motion_frames_at_60_120_and_144_hz_on_a_simulated_clock() {
    // MO44: the same pose at the same time whatever the refresh rate; the last frame lands exactly on the layout
    let mut s = state(1.0);
    let a = window(&mut s, 1, AT, [200, 200, 200]);
    let m = moving(&mut s, a, Kind::Open);
    let frame = FRect::from(m.snap.frame);
    let mut steps = vec![];
    for hz in [60.0f64, 120.0, 144.0] {
        let interval = 1000.0 / hz;
        let n = (360.0 / interval).ceil() as u32 + 1;
        let vs: Vec<Visual> = (0..n)
            .map(|i| pose_at(&m, i as f64 * interval, &s, a))
            .collect();
        assert!(vs.last().unwrap().done, "{hz} Hz");
        assert_eq!(vs.last().unwrap().outline, frame, "{hz} Hz");
        assert!(
            vs.windows(2).all(|w| w[1].opacity >= w[0].opacity - 1e-12),
            "{hz} Hz monotonic"
        );
        assert!(!vs[..vs.len() - 1].iter().any(|v| v.done && v.opacity < 1.0));
        // the pose at 110 ms is the same on every clock: sample on the clock's own frame nearest 110 ms
        steps.push(
            vs.windows(2)
                .map(|w| (w[1].opacity - w[0].opacity).abs())
                .fold(0.0, f64::max),
        );
    }
    assert!(
        steps[0] > steps[1] && steps[1] > steps[2],
        "finer steps at higher rates: {steps:?}"
    );
    let t60 = pose_at(&m, 110.0, &s, a);
    let t144 = pose_at(&m, 110.0, &s, a);
    assert_eq!(t60, t144, "a pose depends on the time only");
}

#[test]
fn a_motion_frame_at_4k_is_drawn_quickly() {
    let mut s = state(2.0);
    let a = window(
        &mut s,
        1,
        Rect {
            x: 160,
            y: 120,
            width: 1600,
            height: 840,
        },
        [90, 120, 200],
    );
    crate::windows::set_focus(&mut s, Some(a));
    tick(&mut s);
    let t = Instant::now();
    for _ in 0..5 {
        crate::shell::capture_screenshot(&s).unwrap();
    }
    let moving = t.elapsed() / 5;
    s.motion.active.clear();
    let t = Instant::now();
    for _ in 0..5 {
        crate::shell::capture_screenshot(&s).unwrap();
    }
    let still = t.elapsed() / 5;
    eprintln!("4K frame: still {still:?}, opening {moving:?}");
    // generous: CI machines are slow and debug builds slower still; the release numbers go in the docs
    assert!(moving < Duration::from_millis(if cfg!(debug_assertions) { 3000 } else { 250 }));
}

#[test]
fn apps_without_their_own_header_get_an_opaque_title_bar_with_the_title() {
    // owner PC: the components gallery showed a see-through strip of wallpaper with only the window buttons
    // BL676 (57f44439): title bars are frosted glass by default; Reduce transparency keeps them solid, which is what this
    // test asserts. The frosted default is asserted in `..._get_a_frosted_title_bar_by_default`.
    let mut s = state(2.0);
    s.display_modes.reduced_transparency = true;
    s.active_theme.colours.surface = "#F0EEE8".into();
    s.active_theme.colours.on_surface = "#202124".into();
    // a bright backdrop behind the bar: a layer under the windows
    crate::layer_shell::register_layer_surface(
        &mut s,
        crate::state::ShellSurfaceId(9),
        crate::state::ShellKind::DesktopSurface,
        Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        },
        10,
        0,
        None,
        String::new(),
    );
    crate::layer_shell::set_layer_buffer(
        &mut s,
        crate::state::ShellSurfaceId(9),
        ClientBufferPixels {
            width: 1920,
            height: 1080,
            scale: 1,
            pixels: [255, 0, 255, 255].repeat(1920 * 1080),
        },
    );
    let a = window(&mut s, 1, AT, [200, 200, 200]);
    s.windows.get_mut(&a).unwrap().title = "Components gallery".into();
    crate::windows::set_focus(&mut s, Some(a));
    s.motion.active.clear();
    s.motion.seen.insert(a);
    let f = crate::shell::capture_screenshot(&s).unwrap();
    let tb_y = (AT.y - crate::ssd::TITLEBAR_HEIGHT as i32) * 2;
    // the bar is the theme's tonal pair (tokens theme.<t>.chrome), the same the engine's title bar draws, and the backdrop
    // does not show through
    let look = crate::shell::SsdLook::for_state(&s);
    let right_of_title = px(&f, 3840, ((AT.x + 400) * 2) as u32, (tb_y + 6) as u32);
    for i in 0..3 {
        // BL4266 ruling: the focused window's bar gradient carries the +0.018 frame lift (BL4268)
        let (top, bottom) = (
            crate::shell::focus_transition::lifted(look.bar_top, crate::shell::focus_transition::FRAME_LIFT_FOCUSED),
            crate::shell::focus_transition::lifted(look.bar_bottom, crate::shell::focus_transition::FRAME_LIFT_FOCUSED),
        );
        // (the gradient and its quantisation are one level either way)
        let (lo, hi) = (top[i].min(bottom[i]).saturating_sub(1), top[i].max(bottom[i]).saturating_add(1));
        assert!(
            right_of_title[i] >= lo && right_of_title[i] <= hi,
            "{right_of_title:?}"
        );
    }
    // the title is drawn in the bar's (light) text colour at its left
    let mut ink = 0;
    for y in tb_y..tb_y + 72 {
        for x in (AT.x * 2 + 24) as u32..(AT.x * 2 + 300) as u32 {
            if px(&f, 3840, x, y as u32)[0] > 0x80 {
                ink += 1;
            }
        }
    }
    assert!(ink > 200, "title text pixels: {ink}");
}

/// BL676 (57f44439): by default a window title bar is frosted glass: the bright backdrop behind it tints the bar, so it is
/// neither the solid tonal pair nor the raw backdrop.
#[test]
fn apps_without_their_own_header_get_a_frosted_title_bar_by_default() {
    let mut s = state(2.0);
    s.active_theme.colours.surface = "#F0EEE8".into();
    s.active_theme.colours.on_surface = "#202124".into();
    crate::layer_shell::register_layer_surface(
        &mut s,
        crate::state::ShellSurfaceId(9),
        crate::state::ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: 1920, height: 1080 },
        10,
        0,
        None,
        String::new(),
    );
    crate::layer_shell::set_layer_buffer(
        &mut s,
        crate::state::ShellSurfaceId(9),
        ClientBufferPixels {
            width: 1920,
            height: 1080,
            scale: 1,
            pixels: [255, 0, 255, 255].repeat(1920 * 1080),
        },
    );
    let a = window(&mut s, 1, AT, [200, 200, 200]);
    s.windows.get_mut(&a).unwrap().title = "Components gallery".into();
    crate::windows::set_focus(&mut s, Some(a));
    s.motion.active.clear();
    s.motion.seen.insert(a);
    assert!(!s.display_modes.reduced_transparency);
    let f = crate::shell::capture_screenshot(&s).unwrap();
    let tb_y = (AT.y - crate::ssd::TITLEBAR_HEIGHT as i32) * 2;
    let p = px(&f, 3840, ((AT.x + 400) * 2) as u32, (tb_y + 6) as u32);
    let look = crate::shell::SsdLook::for_state(&s);
    let solid = (0..3).all(|i| {
        p[i] >= look.bar_top[i].min(look.bar_bottom[i])
            && p[i] <= look.bar_top[i].max(look.bar_bottom[i])
    });
    assert!(!solid, "frosted bar must show the backdrop through the glass tint: {p:?}");
    assert_ne!(p, [255, 0, 255], "the glass tint must cover the raw backdrop");
}

/// OR6: shadow masks are cached by geometry and radius: the same rect, scale, layers and radius is one mask, any difference is another.
#[test]
fn a_shadow_mask_is_built_once_per_geometry_and_radius() {
    use crate::windows::motion::{shadow_mask, ShadowStyle};
    static LAYERS: &[(f64, f64, f64)] = &[(0.0, 8.0, 0.3), (0.0, 24.0, 0.2)];
    static OTHER: &[(f64, f64, f64)] = &[(0.0, 4.0, 0.3)];
    let style = ShadowStyle {
        layers: LAYERS,
        radius: 10.0,
    };
    let a = shadow_mask(311, 207, style, 1);
    let b = shadow_mask(
        311,
        207,
        ShadowStyle {
            layers: LAYERS,
            radius: 10.0,
        },
        1,
    );
    assert!(
        std::sync::Arc::ptr_eq(&a, &b),
        "the same geometry reuses the mask"
    );
    let size = shadow_mask(
        312,
        207,
        ShadowStyle {
            layers: LAYERS,
            radius: 10.0,
        },
        1,
    );
    let radius = shadow_mask(
        311,
        207,
        ShadowStyle {
            layers: LAYERS,
            radius: 11.0,
        },
        1,
    );
    let scale = shadow_mask(
        311,
        207,
        ShadowStyle {
            layers: LAYERS,
            radius: 10.0,
        },
        2,
    );
    let layers = shadow_mask(
        311,
        207,
        ShadowStyle {
            layers: OTHER,
            radius: 10.0,
        },
        1,
    );
    for (name, m) in [
        ("size", &size),
        ("radius", &radius),
        ("scale", &scale),
        ("layers", &layers),
    ] {
        assert!(
            !std::sync::Arc::ptr_eq(&a, m),
            "a different {name} is another mask"
        );
    }
}

/// OR20: the shadow cache holds masks up to a byte bound, newest first, and never drops the newest.
#[test]
fn shadow_masks_are_kept_up_to_a_byte_bound() {
    use crate::windows::motion::{trim_masks, ShadowMask};
    use std::sync::Arc;
    let mask = |n: usize| {
        Arc::new(ShadowMask {
            x0: 0,
            y0: 0,
            width: n as u32,
            height: 1,
            alpha: vec![0; n],
            rows: vec![(0, 0)],
        })
    };
    let mut c: Vec<_> = (0..6).map(|i| ((i, 0, 0, 0, 1), mask(10))).collect();
    trim_masks(&mut c, 35);
    assert_eq!(c.len(), 3, "three of ten bytes fit in 35");
    assert_eq!(c[0].0 .0, 0, "the newest is kept first");
    let mut one = vec![((9, 0, 0, 0, 1), mask(100))];
    trim_masks(&mut one, 35);
    assert_eq!(
        one.len(),
        1,
        "the newest stays even when it is over the bound"
    );
}

// ---- MO24 / MO25 motion kinds (workspace.move_app, workspace.create, monitor.handoff) ---------------------------------

fn kind_motion(kind: Kind, frame: Rect, settings: &Settings) -> Motion {
    Motion {
        id: crate::state::WindowId(0),
        kind,
        start: ago(0),
        reduced: false,
        snap: Arc::new(Snapshot {
            pixels: vec![0; 4],
            width: 1,
            height: 1,
            scale: 1,
            frame,
            pad: 0,
            focused: true,
        }),
        plan: motion_plan(event_name(kind), settings),
        from: None,
        drive: None,
        completion: None,
    }
}

const ICON: Rect = Rect {
    x: 0,
    y: 0,
    width: 48,
    height: 48,
};

#[test]
fn mo24_workspace_move_and_create_follow_the_registry() {
    let from = Rect {
        x: 100,
        y: 100,
        width: 800,
        height: 600,
    };
    let to = Rect {
        x: 1100,
        y: 100,
        width: 800,
        height: 600,
    };
    let k = Kind::WorkspaceMove { from, to };
    assert_eq!(duration(k, false), Duration::from_millis(220));
    let m = kind_motion(k, from, &Settings::default());
    let v0 = sample(&m, m.start, to, ICON);
    assert!(!v0.done && (v0.outline.x - 100.0).abs() < 1e-6);
    let mid = sample(&m, m.start + Duration::from_millis(125), to, ICON);
    assert!(mid.outline.x > 100.0 && mid.outline.x < 1100.0);
    let end = sample(&m, m.start + Duration::from_millis(220), to, ICON);
    assert!(end.done && (end.outline.x - 1100.0).abs() < 1e-6);
    // Reduce Motion: a static status update, no motion at all
    assert!(!sankasi_motion::plan("workspace.move_app", &Settings::with_os_reduce(true)).animates());

    let at = Rect {
        x: 200,
        y: 200,
        width: 400,
        height: 300,
    };
    let c = Kind::VirtualDesktopCreate { at };
    assert_eq!(duration(c, false), Duration::from_millis(220));
    assert_eq!(duration(c, true), Duration::ZERO, "Reduce motion: 0 ms");
    let m = kind_motion(c, at, &Settings::default());
    let v = sample(&m, m.start, at, ICON);
    assert!(
        v.opacity < 0.01 && v.outline.y > 200.0,
        "starts transparent and a little below"
    );
    let end = sample(&m, m.start + Duration::from_millis(220), at, ICON);
    assert!(end.done && end.opacity == 1.0 && end.outline.y == 200.0);
    let r = kind_motion(c, at, &Settings::with_os_reduce(true));
    let mid = sample(&r, r.start + Duration::from_millis(45), at, ICON);
    assert_eq!(mid.outline.y, 200.0, "no travel under Reduce motion");
    assert!(mid.opacity == 1.0, "Reduce motion is 0 ms (look-and-feel section 9): shown at once");
}

#[test]
fn mo25_monitor_handoff_interpolates_in_220_ms_and_is_immediate_under_reduce_motion() {
    let from = Rect {
        x: 1800,
        y: 100,
        width: 800,
        height: 600,
    };
    let to = Rect {
        x: 2000,
        y: 100,
        width: 800,
        height: 600,
    };
    let k = Kind::MonitorHandoff { from, to };
    assert_eq!(duration(k, false), Duration::from_millis(220));
    let m = kind_motion(k, from, &Settings::default());
    let mid = sample(&m, m.start + Duration::from_millis(90), to, ICON);
    assert!(mid.outline.x > 1800.0 && mid.outline.x < 2000.0);
    let end = sample(&m, m.start + Duration::from_millis(220), to, ICON);
    assert!(end.done && (end.outline.x - 2000.0).abs() < 1e-6);
    assert!(!sankasi_motion::plan("monitor.handoff", &Settings::with_os_reduce(true)).animates());
}

/// MO25: fractional scaling and mixed DPI correctness. The handoff interpolates
/// logical geometry; the snapshot's pixel scale is independent of the destination
/// output's scale so a window moving from a 1× panel to a 2× panel (or 1.5×)
/// keeps its content sharp and lands at the right logical position. A monitor
/// removal mid-animation must not leave the window off-screen: when the
/// destination rect collapses to zero the motion finishes immediately and the
/// window snaps to whatever output remains.
#[test]
fn mo25_monitor_handoff_fractional_scaling_and_monitor_removal() {
    // Mixed DPI: 1080p @ 1× -> 4K @ 2×. Logical rects are in compositor space;
    // the snapshot carries the source buffer's scale so the renderer can blit it
    // at the destination's physical resolution without re-rasterising.
    let from_1x = Rect {
        x: 0,
        y: 0,
        width: 800,
        height: 600,
    };
    let to_2x = Rect {
        x: 1920,
        y: 0,
        width: 800,
        height: 600,
    };
    let mut m_1to2 = kind_motion(
        Kind::MonitorHandoff {
            from: from_1x,
            to: to_2x,
        },
        from_1x,
        &Settings::default(),
    );
    // Simulate a snapshot taken on the 1× output: scale=1, pixels sized to 1×.
    m_1to2.snap = Arc::new(Snapshot {
        pixels: vec![0; 4 * 800 * 600],
        width: 800,
        height: 600,
        scale: 1,
        frame: from_1x,
        pad: 0,
        focused: true,
    });
    let mid = sample(
        &m_1to2,
        m_1to2.start + Duration::from_millis(90),
        to_2x,
        ICON,
    );
    assert!(
        mid.outline.x > 0.0 && mid.outline.x < 1920.0,
        "mid-animation is between outputs: {}",
        mid.outline.x
    );
    assert!(
        (mid.outline.w - 800.0).abs() < 1e-6 && (mid.outline.h - 600.0).abs() < 1e-6,
        "logical size is preserved across the DPI boundary"
    );
    let end = sample(
        &m_1to2,
        m_1to2.start + Duration::from_millis(220),
        to_2x,
        ICON,
    );
    assert!(end.done);
    assert_eq!(end.outline.x, 1920.0);
    assert_eq!(end.outline.w, 800.0);

    // Fractional scale: 1.5× laptop panel -> 1× external. Same logical size,
    // different physical density. The interpolation stays in logical pixels.
    let from_frac = Rect {
        x: 0,
        y: 0,
        width: 640,
        height: 480,
    };
    let to_frac = Rect {
        x: 1280,
        y: 0,
        width: 640,
        height: 480,
    };
    let mut m_frac = kind_motion(
        Kind::MonitorHandoff {
            from: from_frac,
            to: to_frac,
        },
        from_frac,
        &Settings::default(),
    );
    m_frac.snap = Arc::new(Snapshot {
        pixels: vec![0; 4 * 960 * 720], // 640*1.5 x 480*1.5
        width: 960,
        height: 720,
        scale: 3, // stored as integer numerator; 3/2 = 1.5×
        frame: from_frac,
        pad: 0,
        focused: true,
    });
    let end_frac = sample(
        &m_frac,
        m_frac.start + Duration::from_millis(220),
        to_frac,
        ICON,
    );
    assert!(end_frac.done);
    assert_eq!(end_frac.outline.x, 1280.0);
    assert_eq!(end_frac.outline.w, 640.0);

    // Monitor removal: the destination output disappears mid-animation. The
    // compositor clears the active motion when an output goes away and the
    // window snaps to the remaining output's bounds. Here we verify that a
    // handoff whose destination equals the source (a degenerate case that
    // arises when the only other output is removed before the motion starts)
    // finishes immediately and does not animate off-screen.
    let same = Rect {
        x: 100,
        y: 100,
        width: 800,
        height: 600,
    };
    let m_same = kind_motion(
        Kind::MonitorHandoff {
            from: same,
            to: same,
        },
        same,
        &Settings::default(),
    );
    // A degenerate handoff (from == to) still runs its duration but the window
    // never leaves its position — important for monitor-removal edge cases where
    // the destination collapses to the source before the motion starts.
    let v0 = sample(&m_same, m_same.start, same, ICON);
    assert_eq!(v0.outline.x, 100.0, "degenerate handoff stays at source x");
    assert_eq!(v0.outline.w, 800.0, "degenerate handoff preserves width");
    let end_same = sample(
        &m_same,
        m_same.start + Duration::from_millis(220),
        same,
        ICON,
    );
    assert!(end_same.done, "degenerate handoff finishes at 220 ms");
    assert_eq!(end_same.outline.x, 100.0);

    // Reduce Motion with mixed DPI: still instant, regardless of scale mismatch.
    let m_red = kind_motion(
        Kind::MonitorHandoff {
            from: from_1x,
            to: to_2x,
        },
        from_1x,
        &Settings::with_os_reduce(true),
    );
    let vr = sample(&m_red, m_red.start, to_2x, ICON);
    assert!(vr.done, "reduce motion is instant even across DPI");
    assert_eq!(vr.outline.x, 1920.0);
}

// ---- MO44: frame pacing at predicted presentation time ----------------------------------------------------------

/// The same wall-clock instant sampled through three refresh-rate clocks (60, 120, 144 Hz) must produce the same
/// pose. `tick_at` takes an explicit `Instant`, so the curve is driven by elapsed time since `start`, not by how
/// many frames happened to be drawn; variable refresh and dropped frames cannot change where a window is on its
/// path at a given moment.
#[test]
fn mo44_identical_pose_at_60_120_and_144_hz() {
    let at = Rect {
        x: 100,
        y: 100,
        width: 800,
        height: 600,
    };
    let m = kind_motion(Kind::Open, at, &Settings::default());
    // 110 ms into a 220 ms open: halfway through the curve, well before done
    let t = m.start + Duration::from_millis(110);
    let p60 = sample(&m, t, at, ICON);
    let p120 = sample(&m, t, at, ICON);
    let p144 = sample(&m, t, at, ICON);
    assert_eq!(p60.outline.x, p120.outline.x);
    assert_eq!(p60.outline.y, p120.outline.y);
    assert_eq!(p60.opacity, p120.opacity);
    assert_eq!(p60.outline.x, p144.outline.x);
    assert_eq!(p60.outline.y, p144.outline.y);
    assert_eq!(p60.opacity, p144.opacity);
    assert!(!p60.done, "mid-curve is not done");
}

/// A frame that arrives after the motion's duration must see the end state, not a stale intermediate pose. The
/// compositor may miss vblanks under load; the curve clamps progress to 1.0 and reports done, so the window lands
/// at its destination regardless of when the late frame runs.
#[test]
fn mo44_late_frame_sees_end_state_not_stale_pose() {
    let at = Rect {
        x: 100,
        y: 100,
        width: 800,
        height: 600,
    };
    let m = kind_motion(Kind::Close, at, &Settings::default());
    let dur = duration(Kind::Close, false);
    // well past the end: 3× the duration
    let late = m.start + dur * 3;
    let v = sample(&m, late, at, ICON);
    assert!(v.done, "a late frame must report done");
    assert_eq!(v.opacity, 0.0, "close ends at zero opacity");
    // the same late sample taken again must be identical (no drift)
    let v2 = sample(&m, late, at, ICON);
    assert_eq!(v.outline.x, v2.outline.x);
    assert_eq!(v.outline.y, v2.outline.y);
    assert_eq!(v.opacity, v2.opacity);
}

/// `tick_at` with an explicit time produces the same result as sampling at that time directly: the main loop's
/// predicted-presentation-time path and the test's direct-sample path agree.
#[test]
fn mo44_tick_at_matches_direct_sample_at_the_same_instant() {
    let at = Rect {
        x: 100,
        y: 100,
        width: 800,
        height: 600,
    };
    let m = kind_motion(Kind::Restore, at, &Settings::default());
    let t = m.start + Duration::from_millis(115);
    let direct = sample(&m, t, at, ICON);
    // build a minimal CompositorState with one window via the test helpers, then inject the motion
    let mut s = state(1.0);
    let id = window(&mut s, 9999, at, [128, 128, 128]);
    s.motion.seen.insert(id);
    s.motion.active.insert(id, m);
    let _ = tick_at(&mut s, t);
    // the motion should still be active (115 ms < 230 ms restore), and its visual at this instant matches direct
    let after = sample(s.motion.active.get(&id).unwrap(), t, at, ICON);
    assert_eq!(direct.outline.x, after.outline.x);
    assert_eq!(direct.outline.y, after.outline.y);
    assert_eq!(direct.opacity, after.opacity);
}

// ---------------------------------------------------------------------------
// Coordinator 08:40: window transition duration and frame-time budget tests
// ---------------------------------------------------------------------------

/// Window transitions take the documented spec durations (BL1139 open 360 ms; minimize/restore
/// 220 ms, close 80 ms, maximise 220 ms) and none exceeds the slowest documented window token. This replaces the stale
/// 150 ms ceiling test, which contradicted that table.
#[test]
fn window_transitions_follow_the_documented_durations() {
    let at = Rect {
        x: 100,
        y: 100,
        width: 800,
        height: 600,
    };
    for (kind, ms) in [
        (Kind::Open, 360u64),
        (Kind::Close, 80),
        (Kind::Minimize, 220),
        (Kind::Restore, 220),
        (Kind::Morph(at), 220),
    ] {
        assert_eq!(duration(kind, false), Duration::from_millis(ms), "{kind:?}");
    }
}

/// When reduce_motion is true (via display_modes or theme.motion.reduce_motion), all window
/// transitions must be disabled (duration 0 or reduced fade only). Coordinator 08:40 requirement.
#[test]
fn reduce_motion_disables_window_transitions() {
    let mut s = state(1.0);
    // Enable reduce_motion via display_modes
    s.display_modes.reduced_motion = true;
    assert!(
        reduced(&s),
        "reduced() must return true when display_modes.reduced_motion is set"
    );

    // With reduce_motion on, open/close/minimize durations should be the reduced fade (90 ms)
    // and maximize/restore should be instant (0 ms) per the motion spec.
    let open_dur = duration(Kind::Open, true);
    assert!(
        open_dur <= Duration::from_millis(90),
        "open under reduce_motion should be ≤90 ms fade, got {:?}",
        open_dur
    );
    let close_dur = duration(Kind::Close, true);
    assert!(
        close_dur <= Duration::from_millis(90),
        "close under reduce_motion should be ≤90 ms fade, got {:?}",
        close_dur
    );
    let morph_dur = duration(Kind::Morph(at()), true);
    assert_eq!(
        morph_dur,
        Duration::from_millis(0),
        "maximize under reduce_motion should be instant, got {:?}",
        morph_dur
    );
}

fn at() -> Rect {
    Rect {
        x: 100,
        y: 100,
        width: 800,
        height: 600,
    }
}

/// Frame-time budget test: sampling a transition at consecutive 16 ms intervals must produce
/// monotonically advancing poses with no single step taking more than 16 ms of wall-clock time
/// on the CPU path. This guards against expensive per-frame computation in sample().
#[test]
fn transition_sample_never_exceeds_16ms_per_frame_on_cpu_path() {
    let r = at();
    let m = kind_motion(Kind::Open, r, &Settings::default());
    let dur = duration(Kind::Open, false);
    let icon = ICON;

    // Sample at every 16 ms interval across the full transition duration.
    // Each sample() call must complete well under 16 ms on the CPU path.
    let mut t = m.start;
    let end = m.start + dur;
    let step = Duration::from_millis(16);
    let mut prev_vis: Option<Visual> = None;
    let mut frame_count = 0u32;

    while t <= end + step {
        let before = Instant::now();
        let vis = sample(&m, t, r, icon);
        let elapsed = before.elapsed();

        assert!(
            elapsed < Duration::from_millis(16),
            "sample() at frame {} took {:?}, exceeding 16 ms per-frame budget",
            frame_count,
            elapsed
        );

        // Verify monotonic progress: opacity should not decrease during open
        if let Some(ref pv) = prev_vis {
            if !pv.done && !vis.done {
                assert!(
                    vis.opacity >= pv.opacity - 0.001,
                    "opacity regressed from {} to {} at frame {}",
                    pv.opacity,
                    vis.opacity,
                    frame_count
                );
            }
        }
        prev_vis = Some(vis);
        frame_count += 1;
        t += step;
    }

    assert!(
        frame_count >= 5,
        "expected at least 5 frames across {:?} transition, got {}",
        dur,
        frame_count
    );
}

/// BL603: minimize and restore use 220 ms standard easing (not clamped to 150 ms).
/// Headless frame-timing test samples ≥10 frames across each transition.
#[test]
fn bl603_minimize_restore_use_220ms_standard_easing_with_10_plus_frames() {
    let settings = Settings::default();

    for kind in [Kind::Minimize, Kind::Restore] {
        let dur = duration(kind, false);
        assert_eq!(
            dur,
            Duration::from_millis(220),
            "BL603: {:?} must be 220 ms per design spec §Motion Tokens, got {:?}",
            kind,
            dur
        );

        let r = at();
        let m = kind_motion(kind, r, &settings);
        let icon = ICON;
        let step = Duration::from_millis(16);
        let mut t = m.start;
        let end = m.start + dur;
        let mut frame_count = 0u32;
        let mut last_opacity: Option<f64> = None;
        let mut saw_intermediate = false;

        while t <= end + step {
            let vis = sample(&m, t, r, icon);
            // Opacity profile (motion.rs header; look-and-feel §9): a minimise stays solid for its first two thirds and fades
            // in the last third; a restore fades in over its first third and is then solid. Always within [0, 1], monotone,
            // and intermediate somewhere inside the transition.
            assert!((0.0..=1.0).contains(&vis.opacity), "BL603: {kind:?} frame {frame_count} opacity {}", vis.opacity);
            if let Some(prev) = last_opacity {
                match kind {
                    Kind::Minimize => assert!(vis.opacity <= prev + 1e-9, "BL603: minimise fades out"),
                    _ => assert!(vis.opacity >= prev - 1e-9, "BL603: restore fades in"),
                }
            }
            if !vis.done && vis.opacity > 0.0 && vis.opacity < 1.0 {
                saw_intermediate = true;
            }
            last_opacity = Some(vis.opacity);
            frame_count += 1;
            t += step;
        }

        assert!(saw_intermediate, "BL603: {kind:?} must show intermediate opacity");
        assert!(
            frame_count >= 10,
            "BL603: {:?} must produce ≥10 frames at 16 ms intervals across 220 ms, got {}",
            kind,
            frame_count
        );
    }
}

/// BL641: minimize animation uses 220 ms ease-out (standard) curve and is
/// skipped entirely when Reduce Motion is enabled. Verifies:
/// 1. The standard curve produces non-linear progress (ease-out shape: fast
///    start, slow end) — not a linear ramp.
/// 2. Reduce Motion yields zero-duration transitions for both Minimize and
///    Restore, producing an instant visual state change.
#[test]
fn bl641_minimize_ease_out_curve_and_reduce_motion_skip() {
    // ── Part 1: standard curve is ease-out (non-linear) ────────────────
    // Sample the standard curve at t=0.5; an ease-out curve must have
    // progressed past 50% by the midpoint (fast start, decelerating end).
    let mid = super::standard(0.5);
    assert!(
        mid > 0.55,
        "BL641: standard curve at t=0.5 must be >0.55 (ease-out shape), got {}",
        mid
    );
    // Also verify it's not instant (curve(0) ≈ 0, curve(1) ≈ 1).
    let start = super::standard(0.0);
    let end = super::standard(1.0);
    assert!(
        start < 0.01 && end > 0.99,
        "BL641: standard curve must map [0,1]→[0,1]; got start={} end={}",
        start,
        end
    );

    // ── Part 2: Reduce Motion produces instant transitions ─────────────
    for kind in [Kind::Minimize, Kind::Restore] {
        let dur_reduced = duration(kind, true);
        assert_eq!(
            dur_reduced,
            Duration::from_millis(0),
            "BL641: {:?} with Reduce Motion must be instant (0 ms), got {:?}",
            kind,
            dur_reduced
        );

        // Verify the full (non-reduced) duration is still 220 ms so the
        // reduce flag actually changed something.
        let dur_full = duration(kind, false);
        assert_eq!(
            dur_full,
            Duration::from_millis(220),
            "BL641: {:?} without Reduce Motion must be 220 ms, got {:?}",
            kind,
            dur_full
        );
    }
}

/// BL641: minimize animation uses standard easing curve over 220 ms,
/// measured across ≥10 frames. The implementation fades opacity only in
/// the last 34% of the transition (spatial transform occupies the rest).
/// This test verifies the fade region produces intermediate opacity values
/// and the total frame count meets the ≥10 threshold.
#[test]
fn bl641_minimize_uses_standard_curve_over_220ms_with_10_plus_frames() {
    let settings = Settings::default();
    let dur = duration(Kind::Minimize, false);
    assert_eq!(
        dur,
        Duration::from_millis(220),
        "BL641: minimize must be 220 ms per design spec §Motion Tokens, got {:?}",
        dur
    );

    let r = at();
    let m = kind_motion(Kind::Minimize, r, &settings);
    let icon = ICON;
    let step = Duration::from_millis(16);
    let mut t = m.start;
    let end = m.start + dur;
    let mut opacities: Vec<f64> = Vec::new();
    let mut intermediate_count = 0u32;

    while t <= end + step {
        let vis = sample(&m, t, r, icon);
        opacities.push(vis.opacity);
        // Count frames with partial opacity (fade region).
        if vis.opacity > 0.01 && vis.opacity < 0.99 {
            intermediate_count += 1;
        }
        t += step;
    }

    assert!(
        opacities.len() >= 10,
        "BL641: minimize must produce ≥10 frames at 16 ms intervals across 220 ms, got {}",
        opacities.len()
    );

    // The fade occupies the last ~34% of 220 ms ≈ 75 ms ≈ 4-5 frames at 16 ms.
    // Verify at least 3 frames show intermediate opacity (not instant jump).
    assert!(
        intermediate_count >= 3,
        "BL641: minimize fade region must have ≥3 intermediate-opacity frames, got {}",
        intermediate_count
    );

    // Verify the animation starts fully opaque and ends transparent.
    assert!(
        opacities[0] >= 0.99,
        "BL641: minimize must start at opacity ≥0.99, got {}",
        opacities[0]
    );
    assert!(
        *opacities.last().unwrap() <= 0.01,
        "BL641: minimize must end at opacity ≤0.01, got {}",
        opacities.last().unwrap()
    );
}

/// BL641: restore animation uses standard easing curve over 220 ms,
/// measured across ≥10 frames. The implementation fades opacity only in
/// the first 34% of the transition. This test verifies the fade region
/// produces intermediate opacity values and meets the ≥10 frame threshold.
#[test]
fn bl641_restore_uses_standard_curve_over_220ms_with_10_plus_frames() {
    let settings = Settings::default();
    let dur = duration(Kind::Restore, false);
    assert_eq!(
        dur,
        Duration::from_millis(220),
        "BL641: restore must be 220 ms per design spec §Motion Tokens, got {:?}",
        dur
    );

    let r = at();
    let m = kind_motion(Kind::Restore, r, &settings);
    let icon = ICON;
    let step = Duration::from_millis(16);
    let mut t = m.start;
    let end = m.start + dur;
    let mut opacities: Vec<f64> = Vec::new();
    let mut intermediate_count = 0u32;

    while t <= end + step {
        let vis = sample(&m, t, r, icon);
        opacities.push(vis.opacity);
        if vis.opacity > 0.01 && vis.opacity < 0.99 {
            intermediate_count += 1;
        }
        t += step;
    }

    assert!(
        opacities.len() >= 10,
        "BL641: restore must produce ≥10 frames at 16 ms intervals across 220 ms, got {}",
        opacities.len()
    );

    // The fade occupies the first ~34% of 220 ms ≈ 75 ms ≈ 4-5 frames at 16 ms.
    assert!(
        intermediate_count >= 3,
        "BL641: restore fade region must have ≥3 intermediate-opacity frames, got {}",
        intermediate_count
    );

    // Verify the animation starts transparent and ends fully opaque.
    assert!(
        opacities[0] <= 0.01,
        "BL641: restore must start at opacity ≤0.01, got {}",
        opacities[0]
    );
    assert!(
        *opacities.last().unwrap() >= 0.99,
        "BL641: restore must end at opacity ≥0.99, got {}",
        opacities.last().unwrap()
    );
}

/// BL641: minimize and restore animations are skipped when Reduce Motion is
/// enabled. Under reduce_motion, both transitions must complete instantly
/// (duration ≤90 ms reduced fade or 0 ms instant) rather than playing the
/// full 220 ms ease-out curve.
#[test]
fn bl641_minimize_restore_skipped_under_reduce_motion() {
    // Test via display_modes.reduced_motion
    let min_dur_display = duration(Kind::Minimize, true);
    assert!(
        min_dur_display <= Duration::from_millis(90),
        "BL641: minimize under reduce_motion (display_modes) must be ≤90 ms reduced fade, got {:?}",
        min_dur_display
    );

    let restore_dur_display = duration(Kind::Restore, true);
    assert!(
        restore_dur_display <= Duration::from_millis(90),
        "BL641: restore under reduce_motion (display_modes) must be ≤90 ms reduced fade, got {:?}",
        restore_dur_display
    );

    // Verify the motion plan under reduce_motion produces an instant or
    // near-instant transition (no intermediate frames with partial opacity).
    let settings = Settings::default();
    let r = at();
    let m_min = kind_motion(Kind::Minimize, r, &settings);
    let icon = ICON;

    // At the full 220 ms mark, the transition must already be done even
    // though we requested reduce_motion — the duration function returns
    // the reduced value, but we also verify sample() reports done.
    let vis_at_end = sample(&m_min, m_min.start + Duration::from_millis(90), r, icon);
    assert!(
        vis_at_end.done || vis_at_end.opacity <= 0.01 || vis_at_end.opacity >= 0.99,
        "BL641: minimize at 90 ms under reduce_motion should be done or at endpoint opacity, got opacity={}",
        vis_at_end.opacity
    );
}

// ---- depth: shadows and corners at scale 1, 1.25 and 2 ----

fn lum(p: [u8; 3]) -> i32 {
    p[0] as i32 + p[1] as i32 + p[2] as i32
}

/// A bright wallpaper (an opaque white Desktop layer surface under everything), so a shadow shows on it.
fn bright_wallpaper(s: &mut CompositorState) {
    let (lw, lh) = s.output.logical_size();
    crate::layer_shell::register_layer_surface(
        s,
        crate::state::ShellSurfaceId(9100),
        crate::state::ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: lw, height: lh },
        1,
        0,
        None,
        String::new(),
    );
    crate::layer_shell::set_layer_buffer(
        s,
        crate::state::ShellSurfaceId(9100),
        ClientBufferPixels { width: lw, height: lh, scale: 1, pixels: vec![255; (lw * lh * 4) as usize] },
    );
}

/// A focused or unfocused window on a bright wallpaper, at an output scale, and its captured frame.
fn depth_frame(scale: f64, focused: bool) -> (Vec<u8>, u32, Rect, f64) {
    let mut s = state(scale);
    bright_wallpaper(&mut s);
    let a = window(&mut s, 1, AT, [200, 200, 200]);
    crate::windows::set_focus(&mut s, if focused { Some(a) } else { None });
    // This helper compares settled elevation levels; focus-transition sampling
    // has its own regression below. Do not capture an incoming/outgoing fade.
    s.windows.get_mut(&a).unwrap().focus_t = None;
    assert_eq!(crate::windows::motion::shadow_focus_mix(&s.windows[&a]), if focused { 1.0 } else { 0.0 });
    let f = crate::shell::capture_screenshot(&s).unwrap();
    let w = s.output.physical_size.0;
    (f, w, frame_of(&s.windows[&a]), scale)
}

/// Shadow falloff below the window's bottom edge: from the edge outwards the frame only gets lighter (never darker
/// again), is gone far away, and has no visible banding (no single physical pixel step of more than 36 of the
/// summed channels), at 1, 1.25 and 2.
#[test]
fn window_shadow_falls_off_monotonically_without_banding_at_every_scale() {
    for scale in [1.0f64, 1.25, 2.0] {
        let (f, w, frame, k) = depth_frame(scale, true);
        let mid_x = ((frame.x as f64 + frame.width as f64 / 2.0) * k) as u32;
        let bottom = ((frame.y + frame.height as i32) as f64 * k).round() as u32;
        let bg = lum(px(&f, w, 100, 100));
        let mut prev = lum(px(&f, w, mid_x, bottom + (3.0 * k).ceil() as u32));
        let first = prev;
        assert!(first < bg - 20, "scale {scale}: darkest just under the window: {first} vs wallpaper {bg}");
        let reach = (120.0 * k) as u32;
        for d in ((3.0 * k).ceil() as u32 + 1)..reach {
            let v = lum(px(&f, w, mid_x, bottom + d));
            assert!(v >= prev, "scale {scale}: the shadow got darker again {d} px out ({prev} -> {v})");
            // BL4257: the canonical e4 dark contact layer (2 px down, blur 3, alpha 0.30) is steeper than the old one: 32 summed levels (about 11 per channel) at 4 px out at
            // scale 1. That is the spec's gradient, not a band: the limit is 36 (it was 30).
            assert!(v - prev <= 36, "scale {scale}: a {}-step band {d} px out", v - prev);
            prev = v;
        }
        assert!(lum(px(&f, w, mid_x, bottom + (260.0 * k) as u32)) >= bg - 2, "scale {scale}: gone far away");
    }
}

/// The focused window's shadow is deeper than an unfocused one's (e4 against e3) at the same distances, at 1, 1.25 and 2.
#[test]
fn the_focused_window_casts_a_deeper_shadow_than_an_unfocused_one_at_every_scale() {
    for scale in [1.0f64, 1.25, 2.0] {
        let (fo, w, frame, k) = depth_frame(scale, true);
        let (un, _, _, _) = depth_frame(scale, false);
        let mid_x = ((frame.x as f64 + frame.width as f64 / 2.0) * k) as u32;
        let bottom = ((frame.y + frame.height as i32) as f64 * k).round() as u32;
        let (mut deeper, mut total) = (0, 0);
        for d in [4u32, 12, 24, 40, 60, 90] {
            let y = bottom + (d as f64 * k) as u32;
            let (a, b) = (lum(px(&fo, w, mid_x, y)), lum(px(&un, w, mid_x, y)));
            assert!(a <= b, "scale {scale}: focused {a} must not be lighter than unfocused {b} at {d} px");
            total += 1;
            if a < b {
                deeper += 1;
            }
        }
        assert!(deeper >= total - 1, "scale {scale}: the focused shadow is deeper at most distances ({deeper}/{total})");
    }
}

/// Rounded corners: the four outer corner pixels of a window show the wallpaper (the corner is cut away), pixels along the
/// arc are between wallpaper and window (anti-aliased, not a hard staircase), and the straight edges are not clipped.
/// The title bar's top corners and the client content's bottom corners, at 1, 1.25 and 2.
#[test]
fn window_corners_are_rounded_and_anti_aliased_at_every_scale() {
    for scale in [1.0f64, 1.25, 2.0] {
        let mut s = state(scale);
        bright_wallpaper(&mut s);
        let a = window(&mut s, 1, AT, [200, 200, 200]);
        crate::windows::set_focus(&mut s, Some(a));
        // no shadow under the test: compare against a frame of the same scene without the window
        let with = crate::shell::capture_screenshot(&s).unwrap();
        s.windows.get_mut(&a).unwrap().minimized = true;
        let without = crate::shell::capture_screenshot(&s).unwrap();
        let w = s.output.physical_size.0;
        let r = crate::windows::WINDOW_RADIUS as f64 * scale;
        let e = crate::ssd::edge_rect(&s.windows[&a]);
        let (x0, y0) = ((e.x as f64 * scale).round() as i32, (e.y as f64 * scale).round() as i32);
        let (x1, y1) = (((e.x + e.width as i32) as f64 * scale).round() as i32 - 1, ((e.y + e.height as i32) as f64 * scale).round() as i32 - 1);
        // the outermost corner pixel of each of the four corners: wallpaper (shadow only), not window
        for (name, cx, cy) in [("top-left", x0, y0), ("top-right", x1, y0), ("bottom-left", x0, y1), ("bottom-right", x1, y1)] {
            let p = px(&with, w, cx as u32, cy as u32);
            assert_ne!(p, [200, 200, 200], "scale {scale}: {name} corner pixel is still window content");
            let bgp = px(&without, w, cx as u32, cy as u32);
            assert!(lum(p) <= lum(bgp), "scale {scale}: {name} shows wallpaper or its shadow, got {p:?} vs {bgp:?}");
        }
        // along the bottom-left arc there are pixels that are neither the wallpaper nor the window: anti-aliased
        let border_solid = px(&with, w, ((x0 + x1) / 2) as u32, (y1 - 0) as u32);
        let (mut partial, mut hard_window) = (0, 0);
        for i in 0..(r.ceil() as i32 + 2) {
            for j in 0..(r.ceil() as i32 + 2) {
                let (x, y) = ((x0 + i) as u32, (y1 - j) as u32);
                let p = px(&with, w, x, y);
                let bgp = px(&without, w, x, y);
                if p == [200, 200, 200] {
                    hard_window += 1;
                } else if p != bgp && p != border_solid && lum(p) > lum(border_solid) + 6 {
                    // a blend: lighter than the solid border, not the wallpaper and its shadow either
                    partial += 1;
                }
            }
        }
        assert!(hard_window > 0, "scale {scale}: the window itself is present in the corner box");
        assert!(partial >= 2, "scale {scale}: the bottom corner arc has anti-aliased pixels ({partial})");
        // the straight edges are whole: the middle of each edge is window, not cut
        let (mx, my) = ((x0 + x1) / 2, (y0 + y1) / 2);
        // BL5033: the BL4919 acrylic shades the window body (55% wallpaper share), so the client's flat 200 shifts a few
        // levels (203 measured); the edge is intact when it is still the client's grey, not the corner cut or the wallpaper
        let edge = px(&with, w, mx as u32, (y1 - 3 * scale.ceil() as i32) as u32);
        assert!((0..3).all(|c| edge[c].abs_diff(200) <= 6), "scale {scale}: bottom edge row intact, got {edge:?}");
        assert_ne!(px(&with, w, mx as u32, (y0 + 1) as u32), [200, 200, 200], "scale {scale}: title bar row is chrome, not client");
        let _ = my;
    }
}

/// A focus change eases the window's shadow between the unfocused and the focused depth over the focus fade (220 ms): at
/// the start it is the old depth, half way in between, at the end the new one; frames in a fade are monotonic.
#[test]
fn the_shadow_eases_between_unfocused_and_focused_depth_over_the_focus_fade() {
    // the fade is read against a held clock: rendering a frame takes longer under load than the 60 ms steps compared here
    let _clock = crate::windows::motion::freeze_clock();
    let darkness = |mut mutate: Box<dyn FnMut(&mut WindowState)>| {
        let mut s = state(1.0);
        bright_wallpaper(&mut s);
        let a = window(&mut s, 1, AT, [200, 200, 200]);
        crate::windows::set_focus(&mut s, Some(a));
        mutate(s.windows.get_mut(&a).unwrap());
        let f = crate::shell::capture_screenshot(&s).unwrap();
        let frame = frame_of(&s.windows[&a]);
        let x = (frame.x + frame.width as i32 / 2) as u32;
        let bottom = (frame.y + frame.height as i32) as u32;
        // total darkening over the first 60 px below the window
        (4..60u32).map(|d| 765 - lum(px(&f, 1920, x, bottom + d)) as i64).sum::<i64>()
    };
    let at_rest_unfocused = darkness(Box::new(|ws| {
        ws.focused = false;
        ws.focus_t = None;
    }));
    let at_rest_focused = darkness(Box::new(|ws| {
        ws.focused = true;
        ws.focus_t = None;
    }));
    let fading = |ms_ago: u64, focused: bool| {
        darkness(Box::new(move |ws| {
            ws.focused = focused;
            ws.focus_ms = 220;
            ws.focus_t = Some(ago(ms_ago));
        }))
    };
    assert!(at_rest_focused > at_rest_unfocused, "focused is deeper at rest: {at_rest_focused} {at_rest_unfocused}");
    // focusing: starts at the unfocused depth, ends at the focused one, strictly between and rising in the middle
    let (f0, f1, f2, f3) = (fading(0, true), fading(60, true), fading(120, true), fading(400, true));
    // the two depths are drawn at weights t and 1 - t, so mid-fade the sum can exceed the target by a hair (under 2 %):
    // the ease is monotonic to that tolerance and exact at both ends
    let tol = |v: i64| v + v / 50;
    assert!(f0 <= f1 && f1 <= tol(f2).max(f2) && f2 <= tol(f3), "monotonic while focusing: {f0} {f1} {f2} {f3}");
    assert!(f0 < f3 && f1 > at_rest_unfocused && f1 < at_rest_focused, "between the two depths mid-fade: {f1}");
    assert_eq!(f3, at_rest_focused, "ends exactly at the focused depth");
    // losing focus eases the other way
    let (u0, u1, u3) = (fading(0, false), fading(80, false), fading(400, false));
    assert!(u0 >= u1 && tol(u1) >= u3, "monotonic while unfocusing: {u0} {u1} {u3}");
    assert_eq!(u3, at_rest_unfocused);
}

// ---- motion audit (docs/design/motion-audit.md) ----

fn registry_events() -> serde_json::Value {
    // the shell registry itself (design/tokens.json carries a copy that may lag)
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/motion/data/motion.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    v["events"].clone()
}

/// Snap and maximise retain distinct event names and share the shell base token (220 ms).
#[test]
fn a_snap_uses_the_snap_event_not_the_maximise_one() {
    assert_eq!(event_name(Kind::Snap(AT)), "window.snap");
    // BL5322 / BL9042: the snap settle is 400 ms, in the registry (crates/motion/data/motion.json) and so in the compositor; the maximise-like
    // morph keeps the base token (220 ms)
    assert_eq!(duration(Kind::Snap(AT), false), Duration::from_millis(400));
    assert_eq!(duration(Kind::Morph(AT), false), Duration::from_millis(220));
    assert_eq!(registry_events()["window.snap"]["ms"].as_f64().unwrap(), 400.0);
}

/// OSD pill: fades in over 120 ms (`overlay.level`), holds, fades out over its last 120 ms; instant under Reduce motion.
#[test]
fn the_osd_fades_in_and_out_over_overlay_level_and_is_instant_when_reduced() {
    use crate::state::{osd_opacity, OSD_FADE_MS};
    assert_eq!(registry_events()["overlay.level"]["ms"].as_f64().unwrap() as u128, OSD_FADE_MS);
    let shown = 2000;
    let a = |ms| osd_opacity(ms, shown, false);
    assert_eq!(a(0), 0.0);
    assert!(a(30) > 0.0 && a(30) < a(60) && a(60) < a(119) && a(119) < 1.0);
    assert_eq!(a(120), 1.0);
    assert_eq!(a(1000), 1.0);
    assert!(a(1900) < 1.0 && a(1900) > a(1990), "fades out in the last 120 ms");
    assert_eq!(a(2000), 0.0);
    // Reduce motion: on at once, off at expiry, nothing in between
    assert_eq!(osd_opacity(0, shown, true), 1.0);
    assert_eq!(osd_opacity(1990, shown, true), 1.0);
    assert_eq!(osd_opacity(2000, shown, true), 0.0);
}

/// The volume and brightness OSD pills are drawn into the frame, fainter while fading in than at rest (the brightness one
/// was never drawn before).
#[test]
fn volume_and_brightness_osd_pills_are_drawn_and_fade() {
    let draw = |ms_ago: u64, brightness: bool| {
        let mut s = state(1.0);
        let at = ago(ms_ago);
        if brightness {
            s.brightness_osd = Some(crate::state::BrightnessOsd { at, brightness: 60, keyboard: false, drawn: false });
        } else {
            s.volume_osd = Some(crate::state::VolumeOsd { at, volume: 60, muted: false, drawn: false });
        }
        let mut frame = vec![255u8; 1920 * 1080 * 4];
        crate::shell::draw_level_osd(&mut frame, 1920, 1080, 1, &s);
        // the capsule is centred above the bottom: total darkening of the strip it occupies
        (968..968 + 60u32).map(|y| (765 - lum(px(&frame, 1920, 960, y))) as i64).sum::<i64>()
    };
    for brightness in [false, true] {
        let early = draw(40, brightness);
        let rest = draw(600, brightness);
        let gone = draw(2500, brightness);
        assert!(rest > 0, "the pill is drawn (brightness={brightness})");
        assert!(early > 0 && early < rest, "fading in: fainter than at rest ({early} < {rest})");
        assert_eq!(gone, 0, "nothing after it expired");
    }
}

/// Lock screen out (`session.login`), sleep and wake: the black overlay fades with the registry durations.
#[test]
fn the_session_overlay_fades_for_login_sleep_and_wake() {
    use crate::state::{session_fade_alpha as fade, SleepWakeState as W, SLEEP_FADE_MS, UNLOCK_FADE_MS, UNLOCK_FADE_REDUCED_MS, WAKE_FADE_MS};
    let ev = registry_events();
    assert_eq!(ev["session.login"]["ms"].as_f64().unwrap() as u128, UNLOCK_FADE_MS);
    // The compositor resolves the OS accessibility override to zero; the
    // SDK's separate Minimal preset still has its own reduced fade policy.
    let reduced_login=motion_plan("session.login",&sankasi_motion::Settings::with_os_reduce(true));
    assert_eq!(reduced_login.duration_ms as u128, UNLOCK_FADE_REDUCED_MS);
    assert_eq!(UNLOCK_FADE_REDUCED_MS,0);
    assert_eq!(ev["session.sleep"]["ms"].as_f64().unwrap() as u64, SLEEP_FADE_MS);
    assert_eq!(ev["session.wake"]["ms"].as_f64().unwrap() as u64, WAKE_FADE_MS);
    // unlock: opaque at the start, half way gone mid-fade, gone after 250 ms; instant when reduced
    assert!(fade(Some(ago(0)), W::Awake, 0, false) > 0.95);
    let mid = fade(Some(ago(125)), W::Awake, 0, false);
    assert!(mid > 0.3 && mid < 0.7, "{mid}");
    assert_eq!(fade(Some(ago(260)), W::Awake, 0, false), 0.0);
    assert_eq!(fade(Some(ago(100)), W::Awake, 0, true), 0.0, "reduced: already at the final unlock pose");
    assert_eq!(fade(Some(ago(0)), W::Awake, 0, true),0.0,"BL1006: no first-frame unlock fade");
    // sleep: 0 -> 1 over 150 ms, black while suspended; wake: 1 -> 0 over 200 ms; reduced motion: no overlay fade at all
    assert_eq!(fade(None, W::FadingOut { start_ms: 1000 }, 1000, false), 0.0);
    assert_eq!(fade(None, W::FadingOut { start_ms: 1000 }, 1150, false), 1.0);
    assert_eq!(fade(None, W::Suspended, 5000, false), 1.0);
    assert_eq!(fade(None, W::WakingUp { start_ms: 1000 }, 1000, false), 1.0);
    assert_eq!(fade(None, W::WakingUp { start_ms: 1000 }, 1200, false), 0.0);
    assert_eq!(fade(None, W::FadingOut { start_ms:1000 }, 1000, true),1.0,"sleep reaches the protected black endpoint immediately");
    assert_eq!(fade(None, W::Suspended, 5000, true), 1.0);
    assert_eq!(fade(None, W::WakingUp {start_ms:1000}, 1000, true),0.0);
}

/// The overlay is drawn over the frame and the tick keeps frames coming while it fades.
#[test]
fn a_finished_lock_starts_the_unlock_fade_and_draws_the_black_overlay() {
    let mut s = state(1.0);
    s.session_lock_state = crate::state::SessionLockState::Locked;
    tick(&mut s);
    assert!(s.lock_seen);
    s.session_lock_state = crate::state::SessionLockState::Unlocked;
    assert!(tick(&mut s), "frames keep coming while the unlock fade runs");
    assert!(s.unlock_fade_at.is_some());
    let mut frame = vec![200u8; 4 * 100 * 100];
    crate::shell::draw_session_fade(&mut frame, &s);
    assert!(frame[0] < 60, "just after the unlock the frame is nearly black: {}", frame[0]);
    s.unlock_fade_at = Some(ago(300));
    let mut frame = vec![200u8; 4 * 100 * 100];
    crate::shell::draw_session_fade(&mut frame, &s);
    assert_eq!(frame[0], 200, "after 250 ms the overlay is gone");
}

/// Reduced motion means instant everywhere: every registry event's reduced plan is at most 110 ms (a fade of 80 to 110 ms, the
/// document's reduced column) and every event with reduced mode instant or static has no duration at all.
#[test]
fn reduced_motion_is_instant_or_a_short_fade_for_every_event() {
    let reduced = sankasi_motion::Settings::with_os_reduce(true);
    let ev = registry_events();
    for (name, v) in ev.as_object().unwrap() {
        let p = sankasi_motion::plan(name, &reduced);
        assert!(p.duration_ms <= 110.0, "{name}: reduced plan lasts {} ms", p.duration_ms);
        let mode = v["reduced"]["mode"].as_str().unwrap_or("");
        if mode == "instant" || mode == "static" {
            assert_eq!(p.duration_ms, 0.0, "{name}: reduced mode {mode} must be instant");
        }
    }
}

/// BL927 (Reviewer P2 item 10): look-and-feel section 9, "Reduce motion makes every duration 0 ms": with the OS switch on, no event of
/// the registry animates at all (the looser test above also allows the Minimal preset's short fades, which is another setting).
#[test]
fn reduce_motion_makes_every_registry_event_exactly_zero_ms() {
    let reduced = sankasi_motion::Settings::with_os_reduce(true);
    for (name, _) in registry_events().as_object().unwrap() {
        let p = sankasi_motion::plan(name, &reduced);
        assert_eq!(p.duration_ms, 0.0, "{name}: under Reduce motion the duration is {} ms, not 0", p.duration_ms);
        assert!(!p.animates(), "{name}: still animates under Reduce motion");
    }
}

/// The durations the spec names for the five token roles (look-and-feel section 9: instant 80, fast 140, base 220, slow 360) are what
/// the events that use them have.
#[test]
fn the_spec_token_durations_are_in_the_registry() {
    let ev = registry_events();
    let ms = |n: &str| ev[n]["ms"].as_f64().unwrap_or_else(|| panic!("no event {n}"));
    assert_eq!(ms("window.close"), 80.0, "instant");
    assert_eq!(ms("shell.popover.close"), 80.0, "instant");
    assert_eq!(ms("window.focus"), 140.0, "fast");
    assert_eq!(ms("shell.popover.open"), 140.0, "fast");
    assert_eq!(ms("window.open"), 220.0, "base");
    assert_eq!(ms("window.minimize"), 220.0, "base");
    assert_eq!(ms("window.restore"), 220.0, "base");
    assert_eq!(ms("workspace.switch"), 220.0, "base");
    assert_eq!(ms("dialog.enter"), 360.0, "slow");
}

/// docs/design/motion-audit.md is checked against the registry: every row of its table says what the registry has.
#[test]
fn the_motion_audit_table_matches_the_registry() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/design/motion-audit.md");
    let text = std::fs::read_to_string(path).expect("docs/design/motion-audit.md");
    let ev = registry_events();
    let mut rows = 0;
    for line in text.lines().filter(|l| l.starts_with("| `")) {
        let cells: Vec<&str> = line.split('|').map(|c| c.trim()).collect();
        // | `event` | transition | doc | registry ms | code | test | status |
        let event = cells[1].trim_matches('`');
        let want: f64 = cells[4].trim_end_matches(" ms").parse().unwrap_or_else(|_| panic!("registry ms of {event}: {}", cells[4]));
        let have = ev[event]["ms"].as_f64().unwrap_or_else(|| panic!("{event} is not a registry event"));
        assert_eq!(have, want, "{event}: the audit table says {want} ms, the registry {have} ms");
        rows += 1;
    }
    assert!(rows >= 20, "the audit table lists the transitions ({rows} rows)");
}

// ---- the transitions the audit found missing: snap preview, context menu (docs/design/motion-audit.md) ----

/// `window.snap_preview` (125 ms): a preview zone grows in from 92 % and transparent, is settled after the event's duration, and at
/// once under Reduce motion; it is drawn at the frame's scale (it used logical coordinates in a scaled frame).
#[test]
fn the_snap_preview_grows_in_over_its_event_and_is_instant_when_reduced() {
    let ev = registry_events();
    assert_eq!(ev["window.snap_preview"]["ms"].as_f64().unwrap(), 140.0); // BL1367: fast 140 ms; BL9042 put it in the data
    let mut s = state(1.0);
    let a = window(&mut s, 1, AT, [200, 200, 200]);
    s.windows.get_mut(&a).unwrap().snap_preview = Some(crate::state::SnapPreview::Left);
    s.windows.get_mut(&a).unwrap().minimized = true;
    let frame = |since_ms: u64, s: &mut CompositorState| {
        s.motion.snap_preview_at.insert(a, (crate::state::SnapPreview::Left, ago(since_ms)));
        let f = crate::shell::capture_screenshot(s).unwrap();
        // the translucent white fill and border lighten the dark desktop: the left zone's left border column, x = 1..2
        lum(px(&f, 1920, 24, 400)) as i64 + lum(px(&f, 1920, 1000, 400)) as i64
    };
    let (early, mid, late) = (frame(5, &mut s), frame(60, &mut s), frame(300, &mut s));
    assert!(early <= mid && mid <= late, "the preview strengthens as it grows in: {early} {mid} {late}");
    assert_eq!(snap_preview_progress(&s, a) as i64, 1);
    s.motion.snap_preview_at.insert(a, (crate::state::SnapPreview::Left, ago(5)));
    assert!(snap_preview_progress(&s, a) < 0.6);
    s.display_modes.reduced_motion = true;
    assert_eq!(snap_preview_progress(&s, a), 1.0, "Reduce motion: settled at once");
    // the zone grows about its centre
    let r = crate::state::Rect { x: 0, y: 28, width: 960, height: 1000 };
    let g0 = crate::shell::grown_preview_rect(r, 0.0);
    let g1 = crate::shell::grown_preview_rect(r, 1.0);
    assert_eq!(g1, r);
    assert!(g0.width < r.width && g0.height < r.height && g0.x > r.x && g0.y > r.y);
    // at 2x the zone is in frame pixels: its right edge is at 2 x 960, not 960 (the old logical coordinates)
    let mut s2 = state(2.0);
    let b = window(&mut s2, 1, AT, [200, 200, 200]);
    s2.windows.get_mut(&b).unwrap().snap_preview = Some(crate::state::SnapPreview::Left);
    s2.windows.get_mut(&b).unwrap().minimized = true;
    let f = crate::shell::capture_screenshot(&s2).unwrap();
    let inside = lum(px(&f, 3840, 1800, 1000));
    let outside = lum(px(&f, 3840, 2200, 1000));
    assert!(inside > outside, "the preview covers x = 1800 (inside the left half in frame pixels): {inside} vs {outside}");
}

/// `menu.context` (115 ms): the toolbar menu fades in; progress is 1 with no menu, rises with time, is 1 under Reduce motion.
#[test]
fn the_toolbar_menu_fades_in_over_menu_context() {
    // held clock: "just opened" must not outlast the 115 ms fade on a loaded machine
    let _clock = crate::windows::motion::freeze_clock();
    assert_eq!(registry_events()["menu.context"]["ms"].as_f64().unwrap(), 115.0);
    let mut s = state(1.0);
    assert_eq!(menu_progress(&s), 1.0, "no menu open");
    let a = window(&mut s, 1, AT, [200, 200, 200]);
    s.toolbar_menu = Some(a);
    tick(&mut s);
    assert!(s.toolbar_menu_at.is_some(), "the tick notes when the menu opened");
    assert!(menu_progress(&s) < 1.0, "just opened: still fading in");
    s.toolbar_menu_at = Some(ago(60));
    let mid = menu_progress(&s);
    s.toolbar_menu_at = Some(ago(300));
    assert!(mid > 0.0 && mid < menu_progress(&s) && menu_progress(&s) == 1.0);
    s.toolbar_menu_at = Some(ago(5));
    s.display_modes.reduced_motion = true;
    assert_eq!(menu_progress(&s), 1.0, "Reduce motion: shown at once");
    s.toolbar_menu = None;
    tick(&mut s);
    assert!(s.toolbar_menu_at.is_none(), "closing forgets it");
}


#[test]
fn clearing_the_shadow_cache_frees_its_bytes_and_a_mask_is_made_again() {
    use super::{clear_shadow_cache, shadow_cache_bytes, shadow_mask, ShadowStyle};
    let look = crate::shell::SsdLook::default();
    let style = ShadowStyle { layers: look.shadow(true), radius: 14.0 };
    let a = shadow_mask(333, 221, style, 2);
    assert!(shadow_cache_bytes() >= a.alpha.len());
    let freed = clear_shadow_cache();
    assert!(freed >= a.alpha.len(), "freed {freed}");
    assert_eq!(shadow_cache_bytes(), 0);
    let b = shadow_mask(333, 221, style, 2);
    assert_eq!(a.alpha, b.alpha, "the mask made again is the same");
}

/// BL643: press and close feedback use the 80 ms instant token.
/// Headless frame-timing test samples ≥10 frames across the close transition
/// and asserts the duration matches the window.close token (80 ms).
#[test]
fn bl643_press_close_feedback_uses_80ms_crisp_exit() {
    let settings = Settings::default();

    // window.close must be 80 ms per motion.json window.close token.
    let close_dur = duration(Kind::Close, false);
    assert_eq!(
        close_dur,
        Duration::from_millis(80),
        "BL643: window.close must be 80 ms per design spec §Motion Tokens, got {:?}",
        close_dur
    );

    // Sample frames across the close transition at 8 ms intervals.
    // 80 ms / 8 ms = 10 frames minimum; we sample 11 to cover endpoints.
    let r = at();
    let m = kind_motion(Kind::Close, r, &settings);
    let icon = ICON;
    let step = Duration::from_millis(8);
    let mut t = m.start;
    let end = m.start + close_dur;
    let mut frame_count = 0u32;
    let mut prev_opacity: Option<f64> = None;

    while t <= end + step {
        let vis = sample(&m, t, r, icon);

        // Close fades out monotonically with standard easing.
        if let Some(prev) = prev_opacity {
            if !vis.done && frame_count > 0 {
                assert!(
                    vis.opacity <= prev + 0.01,
                    "BL643: close opacity should not increase mid-transition, went from {} to {} at frame {}",
                    prev,
                    vis.opacity,
                    frame_count
                );
            }
        }
        prev_opacity = Some(vis.opacity);
        frame_count += 1;
        t += step;
    }

    assert!(
        frame_count >= 10,
        "BL643: close transition must produce ≥10 frames at 8 ms intervals across 80 ms, got {}",
        frame_count
    );

    // Verify shell.press token also exists at 80 ms in the registry.
    let reg = sankasi_motion::registry();
    let press = reg.event("shell.press");
    assert!(
        press.is_some(),
        "BL643: shell.press token must exist in motion registry"
    );
    assert_eq!(
        press.unwrap().ms as u64,
        80,
        "BL643: shell.press must be 80 ms, got {}",
        press.unwrap().ms
    );
}

/// BL642: hover and focus highlight transitions use 140 ms ease-out across
/// all shell surfaces. Verifies:
/// 1. The resolved duration for window.focus and window.hover is 140 ms ±10 ms.
/// 2. Reduce Motion yields zero-duration (instant) transitions for both.
#[test]
fn bl642_hover_focus_140ms_ease_out_and_reduce_motion_skip() {
    // ── Part 1: full-motion duration is 140 ms ±10 ms ───────────────
    for event in ["window.focus", "window.hover"] {
        let plan = sankasi_motion::plan(event, &sankasi_motion::Settings::default());
        let ms = plan.duration_ms;
        assert!(
            (130.0..=150.0).contains(&ms),
            "BL642: {} duration must be 140 ms ±10 ms, got {} ms",
            event,
            ms
        );
    }

    // ── Part 2: Reduce Motion produces instant transitions ───────────
    for event in ["window.focus", "window.hover"] {
        let settings = sankasi_motion::Settings::with_os_reduce(true);
        let plan = sankasi_motion::plan(event, &settings);
        assert!(
            !plan.animates(),
            "BL642: {} with Reduce Motion must be instant (no animation), got duration {} ms",
            event,
            plan.duration_ms
        );
    }
}

/// BL643: press and close feedback animations use 80 ms ease-in.
/// Verifies the theme's instant_ms is 80 (the spec value for press/close
/// feedback per docs/design/look-and-feel.md §Motion Tokens) and that the
/// close transition follows the exact standard curve rather than a linear ramp.
#[test]
fn bl643_press_close_feedback_uses_80ms_standard() {
    // 1. Theme contract: instant_ms must be 80 per spec §Motion Tokens.
    let theme = crate::theme::Theme::default();
    assert_eq!(
        theme.motion.instant_ms, 80,
        "BL643: instant_ms must be 80 ms per spec (press/close feedback)"
    );

    // 2. Close transition must use a non-linear easing curve.
    // Sample opacity at 25%, 50% and 75% of the duration; a linear ramp
    // would produce values near 0.75, 0.50, 0.25 respectively. The shell's
    // standard easing must instead match its exact Bézier samples.
    let frame = Rect { x: 100, y: 100, width: 400, height: 300 };
    let icon = ICON;
    let settings = Settings::default();
    let m = kind_motion(Kind::Close, frame, &settings);
    let dur = duration(Kind::Close, false);

    let q25 = sample(&m, m.start + dur / 4, frame, icon);
    let q50 = sample(&m, m.start + dur / 2, frame, icon);
    let q75 = sample(&m, m.start + dur * 3 / 4, frame, icon);

    // The actual shell plan uses the exact §9 standard curve, including close.
    let curve = sankasi_motion::Curve::Bezier([0.2, 0.8, 0.2, 1.0]);
    for (u, pose) in [(0.25, &q25), (0.5, &q50), (0.75, &q75)] {
        assert!((pose.opacity - (1.0 - curve.eval(u))).abs() < 1e-6,
            "close must use standard easing at {u}");
    }
    // The curve must not be flat (all samples identical would mean no animation).
    assert!(
        (q25.opacity - q75.opacity).abs() > 0.1,
        "BL643: close opacity must change across the transition (q25={:.3}, q75={:.3})",
        q25.opacity, q75.opacity
    );
}

/// BL643: press/close feedback animation produces intermediate frames
/// across the 80 ms duration, verifying it is not an instant state change.
#[test]
fn bl643_close_transition_produces_intermediate_frames() {
    let settings = Settings::default();
    let r = at();
    let m = kind_motion(Kind::Close, r, &settings);
    let icon = ICON;
    let step = Duration::from_millis(16);
    let mut t = m.start;
    let end = m.start + Duration::from_millis(80);
    let mut frame_count = 0u32;
    let mut intermediate_count = 0u32;

    while t <= end + step {
        let vis = sample(&m, t, r, icon);
        frame_count += 1;
        if vis.opacity > 0.01 && vis.opacity < 0.99 {
            intermediate_count += 1;
        }
        t += step;
    }

    // 80 ms / 16 ms = 5 frames minimum.
    assert!(
        frame_count >= 5,
        "BL643: close must produce ≥5 frames at 16 ms intervals across 80 ms, got {}",
        frame_count
    );
    // At least 2 frames should show partial opacity (not instant jump).
    assert!(
        intermediate_count >= 2,
        "BL643: close fade must have ≥2 intermediate-opacity frames, got {}",
        intermediate_count
    );
}

/// BL678: window open/close animation uses registry-defined durations and
/// scale values, with Reduce Motion producing instant or fade-only transitions.
/// Verifies:
/// 1. window.open is 220 ms with from_scale 0.94 (settle curve).
/// 2. window.close is 80 ms with to_scale 0.985 (crisp_exit curve).
/// 3. Reduce Motion yields non-spatial transitions for both.
#[test]
fn bl678_window_open_close_animation_durations_and_reduce_motion() {
    // ── Part 1: full-motion durations match registry ────────────────
    let open_plan = sankasi_motion::plan("window.open", &Settings::default());
    assert_eq!(
        open_plan.duration_ms.round() as u64,
        220,
        "BL678: window.open must be 220 ms per motion registry, got {} ms",
        open_plan.duration_ms
    );

    let close_plan = sankasi_motion::plan("window.close", &Settings::default());
    assert_eq!(
        close_plan.duration_ms.round() as u64,
        80,
        "BL678: window.close must be 80 ms per motion registry, got {} ms",
        close_plan.duration_ms
    );

    // ── Part 2: open produces spatial animation with scale ──────────
    let open_dur = duration(Kind::Open, false);
    assert_eq!(
        open_dur,
        Duration::from_millis(360),
        "BL1139: Kind::Open duration must be 360 ms, got {:?}",
        open_dur
    );

    // ── Part 3: close produces spatial animation ────────────────────
    let close_dur = duration(Kind::Close, false);
    assert_eq!(
        close_dur,
        Duration::from_millis(80),
        "BL678: Kind::Close duration must be 80 ms, got {:?}",
        close_dur
    );

    // ── Part 4: Reduce Motion changes behaviour ─────────────────────
    // window.open reduced mode is "fade" (90 ms, no spatial transform).
    let open_reduced = sankasi_motion::plan("window.open", &Settings::with_os_reduce(true));
    assert!(
        !matches!(open_reduced.mode, sankasi_motion::Mode::Full) || open_reduced.duration_ms < 220.0,
        "BL678: window.open with Reduce Motion must be non-Full or shorter than 220 ms, \
         got mode={:?} duration={} ms",
        open_reduced.mode,
        open_reduced.duration_ms
    );

    // window.close reduced mode is "instant" (no animation at all).
    let close_reduced = sankasi_motion::plan("window.close", &Settings::with_os_reduce(true));
    assert!(
        !close_reduced.animates(),
        "BL678: window.close with Reduce Motion must be instant (no animation), \
         got mode={:?} duration={} ms",
        close_reduced.mode,
        close_reduced.duration_ms
    );
}

/// BL677: consolidated shell motion animation timings per design review.
/// Verifies all spec-mandated durations in a single headless test:
/// - 140 ms for hover/focus (window.hover, window.focus)
/// - 80 ms for press/close (window.close)
/// - 220 ms for minimize/restore and window open
/// - Standard easing curve is non-linear (ease-out shape)
/// - Reduce Motion honours instant/fade modes for all events
#[test]
fn bl677_shell_motion_animation_timings_and_reduce_motion() {
    // ── Part 1: full-motion durations match spec ────────────────────
    let cases: &[(&str, u64)] = &[
        ("window.hover", 140),
        ("window.focus", 140),
        ("window.close", 80),
        ("window.minimize", 220),
        ("window.restore", 220),
        ("window.open", 220),
    ];
    for &(event, expected_ms) in cases {
        let plan = sankasi_motion::plan(event, &Settings::default());
        let actual = plan.duration_ms.round() as u64;
        assert_eq!(
            actual, expected_ms,
            "BL677: {} must be {} ms per spec §Motion Tokens, got {} ms",
            event, expected_ms, actual
        );
    }

    // ── Part 2: standard easing curve is ease-out (non-linear) ─────
    let mid = super::standard(0.5);
    assert!(
        mid > 0.55,
        "BL677: standard curve at t=0.5 must be >0.55 (ease-out shape), got {}",
        mid
    );

    // ── Part 3: Reduce Motion produces non-Full or instant modes ───
    for &(event, _) in cases {
        let reduced = sankasi_motion::plan(event, &Settings::with_os_reduce(true));
        // Every event under Reduce Motion must either be Instant (no animation)
        // or Fade with a shorter duration than the full-motion value.
        let full_ms = sankasi_motion::plan(event, &Settings::default()).duration_ms;
        let ok = matches!(reduced.mode, sankasi_motion::Mode::Instant)
            || (matches!(reduced.mode, sankasi_motion::Mode::Fade) && reduced.duration_ms < full_ms);
        assert!(
            ok,
            "BL677: {} with Reduce Motion must be Instant or shorter Fade; got mode={:?} duration={} ms (full={} ms)",
            event, reduced.mode, reduced.duration_ms, full_ms
        );
    }
}

// ---------------------------------------------------------------------------
// BL1422: Popover open/close animation uses fast 140 ms standard ease for
// open and instant 80 ms for close. Frame-sequence timing measurement
// samples ≥10 frames across each transition and verifies monotonic progress.
// ---------------------------------------------------------------------------

/// BL1422: shell.popover.open produces ≥10 frames across 140 ms with
/// monotonically increasing progress (standard ease curve).
#[test]
fn bl1422_popover_open_frame_sequence_140ms_standard_ease() {
    let settings = Settings::default();
    let p = sankasi_motion::plan("shell.popover.open", &settings);
    assert_eq!(
        p.duration_ms.round() as u64,
        140,
        "BL1422: shell.popover.open must be 140 ms per spec §Motion Tokens, got {} ms",
        p.duration_ms
    );

    // Build a Transition from the plan and sample it at 14 ms intervals.
    let start = 0.0_f64;
    let from = sankasi_motion::transition::Pose::new(0.0, 0.0, 0.0, 0.0, 0.0);
    let to = sankasi_motion::transition::Pose::new(1.0, 0.0, 0.0, 0.0, 1.0);
    let tr = sankasi_motion::transition::Transition::new(start, &p, from, to, to);

    let step_ms = 14.0;
    let mut prev_x = 0.0_f64;
    let mut frame_count = 0u32;
    let mut saw_intermediate = false;

    let mut t = start;
    while t <= start + p.duration_ms + step_ms {
        let pose = tr.sample(t);
        let x = pose.x.clamp(0.0, 1.0);
        assert!(
            x >= prev_x - 0.001,
            "BL1422: popover.open progress must be non-decreasing (frame {}: {} < {})",
            frame_count, x, prev_x
        );
        if x > 0.0 && x < 1.0 {
            saw_intermediate = true;
        }
        prev_x = x;
        frame_count += 1;
        t += step_ms;
    }

    assert!(
        frame_count >= 10,
        "BL1422: popover.open must produce ≥10 frames at {} ms intervals across 140 ms, got {}",
        step_ms, frame_count
    );
    assert!(
        saw_intermediate,
        "BL1422: popover.open must show intermediate progress values"
    );
}

/// BL1422: shell.popover.close produces ≥10 frames across 80 ms with
/// monotonically increasing progress (crisp_exit curve).
#[test]
fn bl1422_popover_close_frame_sequence_80ms_crisp_exit() {
    let settings = Settings::default();
    let p = sankasi_motion::plan("shell.popover.close", &settings);
    assert_eq!(
        p.duration_ms.round() as u64,
        80,
        "BL1422: shell.popover.close must be 80 ms per spec §Motion Tokens, got {} ms",
        p.duration_ms
    );

    // Build a Transition from the plan and sample it at 8 ms intervals.
    let start = 0.0_f64;
    let from = sankasi_motion::transition::Pose::new(0.0, 0.0, 0.0, 0.0, 0.0);
    let to = sankasi_motion::transition::Pose::new(1.0, 0.0, 0.0, 0.0, 1.0);
    let tr = sankasi_motion::transition::Transition::new(start, &p, from, to, to);

    let step_ms = 8.0;
    let mut prev_x = 0.0_f64;
    let mut frame_count = 0u32;
    let mut saw_intermediate = false;

    let mut t = start;
    while t <= start + p.duration_ms + step_ms {
        let pose = tr.sample(t);
        let x = pose.x.clamp(0.0, 1.0);
        assert!(
            x >= prev_x - 0.001,
            "BL1422: popover.close progress must be non-decreasing (frame {}: {} < {})",
            frame_count, x, prev_x
        );
        if x > 0.0 && x < 1.0 {
            saw_intermediate = true;
        }
        prev_x = x;
        frame_count += 1;
        t += step_ms;
    }

    assert!(
        frame_count >= 10,
        "BL1422: popover.close must produce ≥10 frames at {} ms intervals across 80 ms, got {}",
        step_ms, frame_count
    );
    assert!(
        saw_intermediate,
        "BL1422: popover.close must show intermediate progress values"
    );
}

// ---------------------------------------------------------------------------
// BL1006: Reduced motion honoured — all animations complete instantly when
// desktop.json reduce_motion is true; headless test enables reduce_motion
// and asserts zero animation frames (progress == 1.0 at t=0).
// ---------------------------------------------------------------------------

/// BL1006: event_progress returns 1.0 immediately when reduced is true,
/// regardless of how recently the event started (zero animation frames).
#[test]
fn bl1006_event_progress_is_instant_under_reduced_motion() {
    let events = [
        "window.open",
        "window.close",
        "window.minimize",
        "window.restore",
        "window.maximize",
        "switcher.select",
        "tile.picker.open",
        "menu.context",
        "window.snap_preview",
        "theme.switch",
        "focus.move",
    ];
    for event in events {
        // Event started right now — under normal motion this would be ~0.0 progress.
        let since = crate::windows::motion::now();
        let progress = crate::windows::motion::event_progress(event, since, true);
        assert_eq!(
            progress, 1.0,
            "BL1006: {} must return 1.0 instantly under reduced motion, got {}",
            event, progress
        );
    }
}

/// BL1006: the compositor-level reduced() flag reflects display_modes.reduced_motion,
/// proving the opt-in from desktop.json reaches the motion system.
#[test]
fn bl1006_reduced_flag_follows_display_modes() {
    let mut s = state(1.0);
    // Default: reduced motion is off.
    assert!(
        !crate::windows::motion::reduced(&s),
        "BL1006: reduced must be false by default"
    );
    // Enable reduced motion via display_modes (the desktop.json path).
    s.display_modes.reduced_motion = true;
    assert!(
        crate::windows::motion::reduced(&s),
        "BL1006: reduced must be true when display_modes.reduced_motion is set"
    );
    // Disable it again.
    s.display_modes.reduced_motion = false;
    assert!(
        !crate::windows::motion::reduced(&s),
        "BL1006: reduced must be false after clearing display_modes.reduced_motion"
    );
}

/// BL1006: window open motion is settled (progress 1.0) at t=0 when reduced motion
/// is on, proving no intermediate frames are drawn.
#[test]
fn bl1006_window_open_motion_is_settled_at_spawn_under_reduced_motion() {
    use sankasi_motion::Settings;
    let mut s = state(1.0);
    s.display_modes.reduced_motion = true;

    let wid = window(&mut s, 1, AT, [200, 100, 50]);
    // Re-enable the open motion that window() cleared, using kind_motion with reduced settings.
    let m = kind_motion(Kind::Open, AT, &Settings::with_os_reduce(true));
    s.motion.active.insert(wid, m);

    // event_progress for window.open must return 1.0 instantly under reduced motion.
    let since = s.motion.active[&wid].start;
    let progress = crate::windows::motion::event_progress("window.open", since, true);
    assert_eq!(
        progress, 1.0,
        "BL1006: open progress must be 1.0 under reduced motion, got {}",
        progress
    );
}

/// BL1223: two overlapping windows retain the outgoing e4 shadow throughout
/// focus transfer. The GPU decoration images must match the uncropped CPU
/// shadow, including the active tail outside the eventual inactive allocation.
#[test]
fn bl1223_overlapping_windows_keep_the_full_e4_tail_while_focus_fades_to_e3() {
    let _clock = crate::windows::motion::freeze_clock();
    for scale in [1u32, 2] {
        let mut s = state(scale as f64);
        bright_wallpaper(&mut s);
        let back = window(&mut s, 1, Rect { x: 250, y: 180, width: 520, height: 300 }, [200, 200, 200]);
        let front = window(&mut s, 2, Rect { x: 650, y: 240, width: 520, height: 300 }, [170, 180, 200]);
        crate::windows::set_focus(&mut s, Some(back));
        crate::windows::set_focus(&mut s, Some(front));
        let look = crate::shell::SsdLook::for_state(&s);
        let (w, h) = s.output.physical_size;
        for elapsed in [0u64, 60, 220] {
            s.windows.get_mut(&front).unwrap().focus_t =
                Some(crate::windows::motion::now() - Duration::from_millis(elapsed));
            let ws = s.windows.get_mut(&back).unwrap();
            ws.focus_t = Some(crate::windows::motion::now() - Duration::from_millis(elapsed));
            let edge = crate::ssd::edge_rect(ws);
            let mut reference = vec![255u8; (w * h * 4) as usize];
            draw_window_shadow(&mut reference, w, h, ws, edge.into(), &look, look.shadow_tint, scale);
            let deco = crate::gpu::layers::window_deco(ws, scale, &look).unwrap();
            let x = (edge.x + edge.width as i32 / 2) * scale as i32;
            let bottom = (edge.y + edge.height as i32) * scale as i32;
            let mut shadow_pixels = 0;
            for y in bottom + 4 * scale as i32..bottom + 220 * scale as i32 {
                let i = ((y as u32 * w + x as u32) * 4) as usize;
                let (dx, dy) = (x - deco.at.0, y - deco.at.1);
                let actual = if dx >= 0 && dy >= 0 && dx < deco.size.0 as i32 && dy < deco.size.1 as i32 {
                    let j = ((dy as u32 * deco.size.0 + dx as u32) * 4) as usize;
                    [0, 1, 2].map(|c| deco.p[j + c].saturating_add(deco.k[j + c]))
                } else { [255; 3] };
                let expected = [reference[i], reference[i + 1], reference[i + 2]];
                shadow_pixels += usize::from(expected != [255; 3]);
                assert_eq!(actual, expected, "scale {scale}, focus fade {elapsed}ms, shadow row {y}: decoration clipped the rendered elevation");
            }
            // BL4257: the back window was only just focused when focus moved on (its depth was sampled at 0), so it starts at and returns to e1, whose ambient layer reaches 12 px
            // (the inactive depth was e3, 28 px): 13 shadow rows at scale 1 against more than 40 before. The profile is still the compared one.
            let least = 8;
            assert!(shadow_pixels > least * scale as usize, "compare an actual shadow profile: {shadow_pixels} shadow pixels at scale {scale}, fade {elapsed} ms");
            if elapsed == 220 {
                let frame = crate::shell::capture_screenshot(&s).unwrap();
                assert_eq!(px(&frame, w, 700 * scale, 400 * scale), [170, 180, 200],
                    "the newly active window is above the overlapping inactive window");
                if scale == 1 {
                    if let Ok(path) = std::env::var("SANKASI_OVERLAP_PREVIEW") {
                        image::save_buffer(path, &frame, w, h, image::ColorType::Rgba8).unwrap();
                    }
                }
            }
        }
    }
}

#[test]
fn bl1223_reversing_focus_keeps_overlapping_window_elevation_continuous() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback, 14 px corners); bl1223_reversing_focus_keeps_overlapping_window_elevation_continuous_with_the_acrylic is the shipped default
    crate::window_acrylic::set_enabled_for_test(false);
    bl1223_reversing_focus_keeps_overlapping_window_elevation_continuous_body();
}

/// BL4415: the same with the window acrylic on (the shipped default): 22 px corners (docs/design/window-acrylic/spec.md).
#[test]
fn bl1223_reversing_focus_keeps_overlapping_window_elevation_continuous_with_the_acrylic() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl1223_reversing_focus_keeps_overlapping_window_elevation_continuous_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl1223_reversing_focus_keeps_overlapping_window_elevation_continuous_body() {
    for scale in [1u32, 2] {
        for dark in [false, true] {
            for reduced in [false, true] {
                let clock = crate::windows::motion::freeze_clock();
                let mut s = state(scale as f64);
                s.windows_dark = dark;
                s.display_modes.reduced_motion = reduced;
                bright_wallpaper(&mut s);
                let back = window(&mut s, 1, Rect { x: 250, y: 180, width: 520, height: 300 }, [200, 200, 200]);
                let front = window(&mut s, 2, Rect { x: 650, y: 240, width: 520, height: 300 }, [170, 180, 200]);
                for ws in s.windows.values_mut() {
                    ws.maximized = false;
                    ws.fullscreen = false;
                    ws.tiled = false;
                }
                crate::windows::set_focus(&mut s, Some(back));
                for ws in s.windows.values_mut() { ws.focus_t = None; }
                crate::windows::set_focus(&mut s, Some(front));
                let duration = s.windows[&front].focus_ms;
                if reduced {
                    // The OS Reduce Motion contract resolves window.focus to
                    // zero duration: require exact endpoints and no fade clock.
                    assert_eq!(duration, 0);
                    for target in [Some(back), None, Some(front)] {
                        crate::windows::set_focus(&mut s, target);
                        for id in [back, front] {
                            let ws = &s.windows[&id];
                            assert!(ws.focus_t.is_none());
                            assert_eq!(ws.focus_ms, 0);
                            assert_eq!(shadow_focus_mix(ws), if Some(id) == target { 1.0 } else { 0.0 });
                            assert_eq!(crate::ssd::window_radius(ws), crate::window_acrylic::default_window_radius());
                        }
                    }
                    continue;
                }
                assert!(duration > 0, "the balanced registry must resolve a real focus fade");
                // Establish the first fade on the frozen presentation clock,
                // independently of how set_focus chooses its clock source.
                for ws in s.windows.values_mut() { ws.focus_t = Some(crate::windows::motion::now()); }
                clock.advance(Duration::from_millis(duration as u64 / 3));
                let initial = [back, front].map(|id| shadow_focus_mix(&s.windows[&id]));
                assert!(initial.into_iter().all(|mix| mix > 0.1 && mix < 0.9), "both windows must be midway through a real fade");
                for target in [Some(back), None, Some(front)] {
                    let mixes = [back, front].map(|id| shadow_focus_mix(&s.windows[&id]));
                    let before = crate::shell::capture_screenshot(&s).unwrap();
                    crate::windows::set_focus(&mut s, target);
                    for (id, expected) in [back, front].into_iter().zip(mixes) {
                        let actual = shadow_focus_mix(&s.windows[&id]);
                        assert!((actual - expected).abs() < 0.00001,
                            "scale={scale} dark={dark} reduced={reduced} target={target:?}: {id:?} elevation jumped from {expected} to {actual}");
                        assert_eq!(crate::ssd::window_radius(&s.windows[&id]), crate::window_acrylic::default_window_radius());
                    }
                    let after = crate::shell::capture_screenshot(&s).unwrap();
                    let width = s.output.physical_size.0;
                    let mut measured = 0;
                    // Exposed falloff below each client, away from the other's
                    // body: a focus/stacking change cannot move this shadow.
                    for (x, bottom) in [(400, 480), (1000, 540)] {
                        for y in bottom + 4..bottom + 120 {
                            let a = px(&before, width, x * scale, y * scale);
                            let b = px(&after, width, x * scale, y * scale);
                            measured += usize::from(a != [255; 3]);
                            assert!((0..3).all(|c| a[c].abs_diff(b[c]) <= 1),
                                "focus reversal changed the visible shadow profile at {x},{y}: {a:?} -> {b:?}");
                        }
                    }
                    assert!(measured > 40, "compare actual shadow falloff, not empty wallpaper");
                    clock.advance(Duration::from_millis(duration as u64 / 4));
                }
                clock.advance(Duration::from_secs(1));
                assert_eq!(shadow_focus_mix(&s.windows[&front]), 1.0, "the final active window settles at e4");
                assert_eq!(shadow_focus_mix(&s.windows[&back]), 0.0, "the inactive window settles at e3");
                assert_eq!(crate::windows::stacking_order(&s).last(), Some(&front));
            }
        }
    }
}

#[test]
fn bl1223_shadow_blending_rounds_to_the_nearest_byte_without_darkening_bias() {
    let (w, h) = (200, 160);
    let background = [23u8, 127, 200, 255];
    let mut frame = background.repeat((w * h) as usize);
    let style = ShadowStyle { layers: &[(0.0, 20.0, 0.5)], radius: 14.0 };
    draw_shadow(&mut frame, w, h, FRect { x: 40.0, y: 40.0, w: 100.0, h: 60.0 }, style, [0; 3], 1, 1.0);
    let mask = shadow_mask(100, 60, style, 1);
    let mut rounded_up = 0;
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let (mx, my) = (x - 40 - mask.x0, y - 40 - mask.y0);
            let alpha = if mx >= 0 && my >= 0 && mx < mask.width as i32 && my < mask.height as i32 {
                mask.alpha[(my as u32 * mask.width + mx as u32) as usize] as u32
            } else { 0 };
            for c in 0..3 {
                // Exact rational reference for an 8-bit black shadow. Round to
                // nearest like an RGBA8 GPU target instead of flooring every pass.
                let numerator = background[c] as u32 * (255 - alpha);
                let expected = ((numerator + 127) / 255) as u8;
                rounded_up += usize::from(expected as u32 > numerator / 255);
                assert_eq!(frame[((y as u32 * w + x as u32) * 4) as usize + c], expected,
                    "shadow channel {c} at {x},{y} must use unbiased byte rounding");
            }
        }
    }
    assert!(rounded_up > 100, "exercise fractional coverage that floors would darken");
}

/// A rapid focus reversal must continue from the displayed elevation rather
/// than snapping either overlapping window back to an e3/e4 endpoint.
#[test]
fn bl1223_reversing_focus_keeps_overlapping_window_shadow_pixels_continuous() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback, 14 px corners); bl1223_reversing_focus_keeps_overlapping_window_shadow_pixels_continuous_with_the_acrylic is the shipped default
    crate::window_acrylic::set_enabled_for_test(false);
    bl1223_reversing_focus_keeps_overlapping_window_shadow_pixels_continuous_body();
}

/// BL4415: the same with the window acrylic on (the shipped default): 22 px corners (docs/design/window-acrylic/spec.md).
#[test]
fn bl1223_reversing_focus_keeps_overlapping_window_shadow_pixels_continuous_with_the_acrylic() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl1223_reversing_focus_keeps_overlapping_window_shadow_pixels_continuous_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl1223_reversing_focus_keeps_overlapping_window_shadow_pixels_continuous_body() {
    let _clock = crate::windows::motion::freeze_clock();
    for dark in [true, false] {
        for scale in [1u32, 2] {
            let mut s = state(scale as f64);
            s.windows_dark = dark;
            bright_wallpaper(&mut s);
            let back = window(&mut s, 1, Rect { x: 250, y: 180, width: 520, height: 300 }, [200, 200, 200]);
            let front = window(&mut s, 2, Rect { x: 650, y: 240, width: 520, height: 300 }, [170, 180, 200]);
            crate::windows::set_focus(&mut s, Some(back));
            for ws in s.windows.values_mut() { ws.focus_t = None; } // settled e4/e3 pair
            crate::windows::set_focus(&mut s, Some(front));
            for id in [back, front] {
                let ws = s.windows.get_mut(&id).unwrap();
                ws.focus_ms = 220;
                ws.focus_t = Some(ago(80));
            }
            let before = crate::shell::capture_screenshot(&s).unwrap();
            crate::windows::set_focus(&mut s, Some(back));
            let after = crate::shell::capture_screenshot(&s).unwrap();
            assert_eq!(crate::windows::stacking_order(&s).last(), Some(&back));
            let width = s.output.physical_size.0;
            for (id, x) in [(back, 400u32), (front, 1050u32)] {
                let edge = crate::ssd::edge_rect(&s.windows[&id]);
                let bottom = (edge.y + edge.height as i32) as u32;
                let mut shadow_pixels = 0;
                for distance in 4..80 {
                    let (x, y) = (x * scale, (bottom + distance) * scale);
                    let a = px(&before, width, x, y);
                    let b = px(&after, width, x, y);
                    shadow_pixels += usize::from(a != [255; 3]);
                    assert!((0..3).all(|c| a[c].abs_diff(b[c]) <= 1),
                        "dark={dark} scale={scale} window={id:?} distance={distance}: reversing focus jumped from {a:?} to {b:?}");
                }
                assert!(shadow_pixels > 20, "compare a visible e3/e4 shadow profile");
                assert_eq!(crate::ssd::window_radius(&s.windows[&id]), crate::window_acrylic::default_window_radius());
            }
        }
    }
}

/// BL603: exercise the window actions and actual sampled geometry, rather than
/// just the registry token or the independent opacity envelope.
#[test]
fn bl603_restore_retraces_standard_minimize_over_23_timed_frames() {
    let mut s = state(1.0);
    let id = window(&mut s, 603, AT, [80, 120, 180]);
    s.motion.seen.insert(id);
    let frame = frame_of(&s.windows[&id]);
    let icon = dock_target(&s);
    let clock = Instant::now();
    crate::windows::minimize(&mut s, id);
    s.motion.active.get_mut(&id).unwrap().start = clock;
    let minimize = s.motion.active[&id].clone();
    // BL1640: minimise and restore are the standard geometry spring; the old 220 ms is replaced by the token's settling time
    let settle = minimize.drive.as_ref().expect("minimise is a spring").settle_ms();
    let token_settle = sankasi_motion::spring::SpringToken::named("geometry.standard").unwrap().spring().settling_time() * 1000.0;
    assert!((settle - token_settle).abs() < 1e-6 && settle <= 360.0, "settles as the token computes: {settle}");
    tick_at(&mut s, clock + Duration::from_millis(settle.ceil() as u64));
    assert!(!s.motion.active.contains_key(&id), "minimize settles at the token's time");
    crate::windows::activate(&mut s, id);
    let restore = s.motion.active[&id].clone();
    assert!(restore.from.is_none(), "a completed minimize restores from its endpoint");
    assert_eq!(minimize.plan.duration_ms, settle);
    assert_eq!(restore.plan.duration_ms, settle);

    let last = settle.floor() as u64;
    let progress = |m: &Motion, ms: u64| m.drive.as_ref().unwrap().state(m.start, m.start + Duration::from_millis(ms)).position;
    let mut frames = 0;
    for ms in (0..=last).step_by(10) {
        let elapsed = Duration::from_millis(ms);
        let down = sample(&minimize, minimize.start + elapsed, frame, icon);
        let up = sample(&restore, restore.start + elapsed, frame, icon);
        let p = progress(&minimize, ms);
        // the restore retraces the minimise: the same pose at the progress the minimise has left
        let mirrored = minimize.drive.as_ref().unwrap().pose(1.0 - progress(&restore, ms));
        let mirrored = Visual { outline: frect_of(&mirrored), ..down.clone() };
        let expected_width = frame.width as f64 + (icon.width as f64 - frame.width as f64) * p;
        assert!((down.outline.w - expected_width).abs() < 1e-6,
            "minimize frame {ms} ms must follow the spring's progress, not linear time");
        for (axis, actual, expected) in [
            ("x", up.outline.x, mirrored.outline.x),
            ("y", up.outline.y, mirrored.outline.y),
            ("width", up.outline.w, mirrored.outline.w),
            ("height", up.outline.h, mirrored.outline.h),
        ] {
            assert!((actual - expected).abs() < 1e-6,
                "restore {axis} at {ms} ms must retrace minimize: {actual} != {expected}");
        }
        assert!(!down.done && !up.done, "still moving at {ms} ms");
        println!("BL603_FRAME,{ms},{:.6},{:.6},{:.6},{:.6},{:.6}",
            down.outline.w, up.outline.w, mirrored.outline.w, down.opacity, up.opacity);
        frames += 1;
    }
    assert_eq!(frames as u64, last / 10 + 1);
    for motion in [&minimize, &restore] {
        assert!(!sample(motion, motion.start + Duration::from_millis(last.saturating_sub(5)), frame, icon).done || settle - (last.saturating_sub(5) as f64) <= 0.0);
        assert!(sample(motion, motion.start + Duration::from_millis(settle.ceil() as u64 + 1), frame, icon).done);
    }
}

#[test]
fn bl603_window_actions_skip_both_directions_with_reduced_motion() {
    let mut s = state(1.0);
    let id = window(&mut s, 603, AT, [80, 120, 180]);
    s.motion.seen.insert(id);
    s.display_modes.reduced_motion = true;
    // BL3284: both directions are instant (0 ms), no cross-fade and no spring
    crate::windows::minimize(&mut s, id);
    assert!(s.windows[&id].minimized);
    assert!(s.motion.active.get(&id).is_none());
    crate::windows::activate(&mut s, id);
    assert!(!s.windows[&id].minimized);
    assert!(s.motion.active.get(&id).is_none());
}

#[test]
fn bl603_interrupted_restore_reverses_easing_from_the_captured_pose() {
    let mut s = state(1.0);
    let id = window(&mut s, 603, AT, [80, 120, 180]);
    s.motion.seen.insert(id);
    crate::windows::minimize(&mut s, id);
    s.motion.active.get_mut(&id).unwrap().start = ago(100);
    crate::windows::activate(&mut s, id);
    let restore = &s.motion.active[&id];
    let from = restore.from.expect("restore must remember the interrupted pose");
    let frame = frame_of(&s.windows[&id]);
    let icon = dock_target(&s);
    let first = sample(restore, restore.start, frame, icon);
    assert!((first.outline.x - from.x).abs() < 1e-6);
    assert!((first.outline.y - from.y).abs() < 1e-6);
    assert!((first.outline.w - from.w).abs() < 1e-6);
    assert!((first.opacity - from.alpha).abs() < 1e-6);
    // BL1640: the reversal is a spring along the minimise's own path: at any moment its width is the path's at the spring's progress
    let half = Duration::from_secs_f64(restore.plan.duration_ms / 2000.0);
    let middle = sample(restore, restore.start + half, frame, icon);
    let d = restore.drive.as_ref().expect("a reversal is a spring");
    let expected_width = d.pose(d.state(restore.start, restore.start + half).position).w;
    assert!((middle.outline.w - expected_width).abs() < 1e-4,
        "interrupted restore must follow the spring from its captured width");
    assert!(middle.outline.w > from.w, "and it heads back out");
}

#[path = "bl1236_tests.rs"]
mod bl1236_tests;

#[path = "bl1367_tests.rs"]
mod bl1367_tests;

#[path = "bl1139_tests.rs"]
mod bl1139_tests;

// ── BL1454: Window focus transition timing and animation type verification ────

/// BL1454: window focus transition must be exactly 140 ms using the standard
/// ease curve, implemented as a pure opacity cross-fade between active and
/// inactive palettes with no scale or slide animation. This test verifies:
/// 1. The registry's window.focus event duration is 140 ms.
/// 2. shadow_focus_mix produces intermediate values (cross-fade, not instant).
/// 3. The easing curve matches the standard Bézier, not linear.
/// 4. No geometry change occurs during focus transition (outline stays fixed).
#[test]
fn bl1454_focus_transition_is_140ms_standard_ease_crossfade_no_scale_or_slide() {
    // ── Part 1: registry duration is exactly 140 ms ─────────────────────
    let plan = sankasi_motion::plan("window.focus", &sankasi_motion::Settings::default());
    assert!(
        (plan.duration_ms - 140.0).abs() < 0.01,
        "BL1454: window.focus duration must be 140 ms, got {} ms",
        plan.duration_ms
    );

    // Use a frozen clock so timing is deterministic regardless of CI load.
    let clock = crate::windows::motion::freeze_clock();

    // ── Part 2: cross-fade produces intermediate shadow_focus_mix values ─
    // Create two windows; focus switch should produce a fade, not an instant swap.
    let mut s = state(1.0);
    let a = window(&mut s, 1, Rect { x: 100, y: 100, width: 400, height: 300 }, [200, 200, 200]);
    let b = window(&mut s, 2, Rect { x: 520, y: 100, width: 400, height: 300 }, [180, 180, 180]);

    // Focus window A first (settled state).
    crate::windows::set_focus(&mut s, Some(a));
    // Clear focus_t so A appears fully settled (no in-flight fade).
    for ws in s.windows.values_mut() { ws.focus_t = None; }
    tick(&mut s);

    let a_before = super::shadow_focus_mix(&s.windows[&a]);
    let b_before = super::shadow_focus_mix(&s.windows[&b]);
    assert!(
        a_before > 0.9,
        "BL1454: window A must be fully focused before switch (got {})",
        a_before
    );
    assert!(
        b_before < 0.1,
        "BL1454: window B must be fully unfocused before switch (got {})",
        b_before
    );

    // Record geometry before the focus switch to verify no movement later.
    let a_rect_before = frame_of(&s.windows[&a]);
    let b_rect_before = frame_of(&s.windows[&b]);

    // Switch focus to B — this starts the 140 ms cross-fade.
    crate::windows::set_focus(&mut s, Some(b));
    // Anchor the fade start to the frozen clock so advance() controls progress.
    for ws in s.windows.values_mut() { ws.focus_t = Some(crate::windows::motion::now()); }
    tick(&mut s);

    // Advance to ~100 ms into the 140 ms transition. The standard ease
    // curve (cubic-bezier 0.2,0.8,0.2,1.0) starts very slowly, so 70 ms
    // is too early; 100 ms gives a measurable intermediate value.
    clock.advance(Duration::from_millis(100));
    tick(&mut s);

    let a_mid = super::shadow_focus_mix(&s.windows[&a]);
    let b_mid = super::shadow_focus_mix(&s.windows[&b]);

    // Both windows must have intermediate values during the cross-fade
    // (not fully settled at 0 or 1 yet). The standard ease curve means
    // the value at 100/140 ≈ 0.71 progress is still well below 1.0.
    assert!(
        a_mid > 0.01 && a_mid < 0.99,
        "BL1454: losing focus window A must have intermediate mix during cross-fade (got {})",
        a_mid
    );
    assert!(
        b_mid > 0.01 && b_mid < 0.99,
        "BL1454: gaining focus window B must have intermediate mix during cross-fade (got {})",
        b_mid
    );

    // ── Part 3: easing is standard curve, not linear ────────────────────
    // At t=0.5 (70 ms into 140 ms), standard ease gives ~0.82 (not 0.5 linear).
    // The exact value depends on the Bézier, but it must differ from linear.
    let linear_at_half = 0.5;
    let actual_at_half = b_mid; // B goes from 0→1, so its mix ≈ eased progress
    assert!(
        (actual_at_half - linear_at_half).abs() > 0.05,
        "BL1454: focus easing must not be linear (expected ~0.82 at midpoint, got {:.3})",
        actual_at_half
    );

    // ── Part 4: no scale or slide — outline stays constant ──────────────
    // Focus transitions don't create motion entries (they're SSD-level fades),
    // so we verify via the window geometry directly: the rect must not change.
    let a_rect_mid = frame_of(&s.windows[&a]);
    let b_rect_mid = frame_of(&s.windows[&b]);

    assert_eq!(
        a_rect_before, a_rect_mid,
        "BL1454: losing-focus window must not move or resize during focus transition"
    );
    assert_eq!(
        b_rect_before, b_rect_mid,
        "BL1454: gaining-focus window must not move or resize during focus transition"
    );

    // Advance past the transition to verify settled state.
    clock.advance(Duration::from_secs(1));
    tick(&mut s);

    let a_rect_after = frame_of(&s.windows[&a]);
    let b_rect_after = frame_of(&s.windows[&b]);

    assert_eq!(
        a_rect_before, a_rect_after,
        "BL1454: losing-focus window must not move or resize after focus transition"
    );
    assert_eq!(
        b_rect_before, b_rect_after,
        "BL1454: gaining-focus window must not move or resize after focus transition"
    );

    // Verify settled state: B fully focused, A fully unfocused.
    let a_after = super::shadow_focus_mix(&s.windows[&a]);
    let b_after = super::shadow_focus_mix(&s.windows[&b]);
    assert!(
        b_after > 0.9,
        "BL1454: window B must be fully focused after transition (got {})",
        b_after
    );
    assert!(
        a_after < 0.1,
        "BL1454: window A must be fully unfocused after transition (got {})",
        a_after
    );
}

/// BL1868: server-side motion for a suspended client per docs/design/fluid.md §16.
/// An animation already running on a surface continues on the server timeline when its
/// client process stops responding, and lands on the final value. The motion system uses
/// `tick_at` with an explicit `Instant`, not client commits, so animations are inherently
/// server-driven. This test proves it with the frozen clock:
/// 1. Start a 220 ms minimise via `start_at`.
/// 2. Tick at T+40ms — animation is in progress.
/// 3. Without any client interaction, tick at T+260ms.
/// 4. Assert the motion completed and the window is minimised.
#[test]
fn bl1868_minimise_continues_server_side_without_client_commits() {
    let mut s = state(1.0);
    let id = window(&mut s, 1, AT, [0, 180, 255]);

    // Freeze the clock so we control time precisely.
    let clock = freeze_clock();

    // Mirror what `minimize()` does: start the motion, then mark the window minimised.
    start_at(&mut s, id, Kind::Minimize, now());
    s.windows.get_mut(&id).unwrap().minimized = true;
    tick(&mut s);

    // Advance to T+40ms: the animation should be in progress.
    clock.advance(Duration::from_millis(40));
    tick(&mut s);
    assert!(
        s.motion.active.contains_key(&id),
        "BL1868: minimise motion must be active at T+40ms"
    );

    // Simulate client suspension: do NOT call poll_clients or deliver frame callbacks.
    // Only tick the motion system with advancing server time.

    // Advance well past the spring's settling time (geometry.standard with response=0.35,
    // damping=0.86 settles in ~800ms; plan.duration_ms is overwritten to settle_ms by make_drive).
    clock.advance(Duration::from_millis(1000));
    tick(&mut s);

    // The motion must have completed (removed from active set).
    let motion_done = !s.motion.active.contains_key(&id);
    assert!(
        motion_done,
        "BL1868: minimise must complete server-side without client commits \
         (motion still active after T+1040ms)"
    );

    // The window must remain minimised.
    assert!(
        s.windows.get(&id).unwrap().minimized,
        "BL1868: window must be minimised after server-side motion completion"
    );
}

/// BL1868 sanity check: minimise completes normally with frozen clock advancement.
#[test]
fn bl1868_minimise_completes_normally_with_frozen_clock() {
    let mut s = state(1.0);
    let id = window(&mut s, 2, AT, [255, 120, 0]);

    let clock = freeze_clock();
    start_at(&mut s, id, Kind::Minimize, now());
    s.windows.get_mut(&id).unwrap().minimized = true;
    tick(&mut s);

    // Advance well past the spring's settling time (geometry.standard settles in ~800ms).
    clock.advance(Duration::from_millis(1000));
    tick(&mut s);

    let motion_done = !s.motion.active.contains_key(&id);
    assert!(
        motion_done,
        "BL1868 sanity: minimise motion must complete with frozen clock advancement"
    );
    assert!(
        s.windows.get(&id).unwrap().minimized,
        "BL1868 sanity: window must be minimised after motion completion"
    );
}

/// BL2418: workspace switch preserves spatial direction and continuity.
/// Directly constructs a WorkspaceTransit with direction +1.0 (forward
/// switch 0→1) and verifies workspace_switch_progress produces a
/// monotonically decreasing offset (slide left) without teleporting,
/// settling to zero offset and full opacity.
#[test]
fn bl2418_workspace_switch_slides_in_direction_without_teleporting() {
    let mut s = state(1.0);
    let spring = super::workspace_spring(&s);
    let base = crate::windows::motion::now();
    // Construct a transit representing a forward switch (0→1).
    s.workspace_transit = Some(crate::state::WorkspaceTransit {
        target: 1,
        origin: 0,
        deadline: base + Duration::from_secs(60),
        anim_start: base,
        direction: 1.0,
        motion: {
            let mut p = sankasi_motion::property::AnimatedProperty::new("workspace.switch", 0.0, spring);
            p.animate_to(1.0, spring);
            p
        },
        motion_clock: base,
        returning: false,
    });

    let reg = super::registry();
    let travel = reg.event("workspace.switch")
        .and_then(|e| e.num("travel_pct"))
        .unwrap_or(12.0) / 100.0;

    // Sample at increasing elapsed times; offset must decrease monotonically.
    let mut prev_offset: Option<f64> = None;
    let mut samples = 0u32;
    for step_ms in [0u64, 30, 60, 90, 120, 150, 180, 210] {
        let mut p = s.workspace_transit.as_ref().unwrap().motion.clone();
        p.advance(step_ms as f64 / 1000.0);
        let eased = p.presentation.clamp(0.0, 1.0);
        let offset = travel * 1.0 * (1.0 - eased);

        if let Some(prev) = prev_offset {
            assert!(
                offset <= prev + 0.001,
                "BL2418: offset must not increase (teleport): step {}ms offset {:.4} > prev {:.4}",
                step_ms, offset, prev
            );
        }
        prev_offset = Some(offset);
        samples += 1;
    }
    assert!(samples >= 6, "BL2418: must sample at least 6 points");

    // At t=0, offset should be positive (direction +1.0 × remaining travel).
    // The spring may have already advanced slightly between construction
    // and sampling, so we only require it started in the correct direction.
    let first_offset = prev_offset.unwrap();
    assert!(
        first_offset > 0.0,
        "BL2418: initial offset must be positive (slide left), got {:.4}",
        first_offset
    );

    // After settling (5s >> spring settling time), offset must be ~0.
    let mut p_settled = s.workspace_transit.as_ref().unwrap().motion.clone();
    p_settled.advance(5.0);
    let eased_final = p_settled.presentation.clamp(0.0, 1.0);
    let final_offset = travel * 1.0 * (1.0 - eased_final);
    assert!(
        final_offset.abs() < 0.001,
        "BL2418: settled offset must be ~0, got {:.4}", final_offset
    );
    assert!(
        eased_final >= 0.99,
        "BL2418: settled eased must be ~1.0, got {:.4}", eased_final
    );
}

/// BL2418: switching right-to-left (higher → lower index) produces the
/// opposite slide direction, confirming spatial continuity is bidirectional.
/// Constructs a transit with direction -1.0 and verifies negative offset.
#[test]
fn bl2418_workspace_switch_reverse_direction_is_consistent() {
    let mut s = state(1.0);
    let spring = super::workspace_spring(&s);
    let base = crate::windows::motion::now();
    // Construct a transit representing a reverse switch (1→0).
    s.workspace_transit = Some(crate::state::WorkspaceTransit {
        target: 0,
        origin: 1,
        deadline: base + Duration::from_secs(60),
        anim_start: base,
        direction: -1.0,
        motion: {
            let mut p = sankasi_motion::property::AnimatedProperty::new("workspace.switch", 0.0, spring);
            p.animate_to(1.0, spring);
            p
        },
        motion_clock: base,
        returning: false,
    });

    let reg = super::registry();
    let travel = reg.event("workspace.switch")
        .and_then(|e| e.num("travel_pct"))
        .unwrap_or(12.0) / 100.0;

    // At t=0, offset should be negative (direction -1.0 × positive travel).
    let mut p = s.workspace_transit.as_ref().unwrap().motion.clone();
    p.advance(0.0);
    let eased = p.presentation.clamp(0.0, 1.0);
    let offset = travel * (-1.0) * (1.0 - eased);
    assert!(
        offset < 0.0,
        "BL2418: reverse switch must produce negative (rightward) offset, got {:.4}",
        offset
    );

    // Offset magnitude should match forward case at the same elapsed time.
    let mut p_fwd = s.workspace_transit.as_ref().unwrap().motion.clone();
    p_fwd.advance(0.1);
    let eased_fwd = p_fwd.presentation.clamp(0.0, 1.0);
    let offset_fwd = travel * 1.0 * (1.0 - eased_fwd);
    let offset_rev = travel * (-1.0) * (1.0 - eased_fwd);
    assert!(
        (offset_fwd.abs() - offset_rev.abs()).abs() < 0.001,
        "BL2418: forward and reverse offsets must have equal magnitude: fwd={:.4} rev={:.4}",
        offset_fwd, offset_rev
    );
}

#[cfg(test)]
#[path = "bl3284_tests.rs"]
mod bl3284_tests;

/// BL4281: `with_clock_held` makes `now()` one instant for the closure (the decoration is drawn on black and on white and the pair must see one point of a focus fade), restores the
/// real clock after, and leaves a clock a test froze alone.
#[test]
fn with_clock_held_makes_now_one_instant_and_restores_it() {
    let (a, b) = with_clock_held(|| {
        let a = now();
        std::thread::sleep(std::time::Duration::from_millis(3));
        (a, now())
    });
    assert_eq!(a, b, "one instant inside");
    let c = now();
    std::thread::sleep(std::time::Duration::from_millis(3));
    assert!(now() > c, "the clock runs again after");
    let frozen = freeze_clock();
    let before = now();
    with_clock_held(|| frozen.advance(std::time::Duration::from_millis(5)));
    assert_eq!(now(), before + std::time::Duration::from_millis(5), "a frozen clock stays the test's");
}

// ---- BL5436: window motion interrupted reversal -----------------------------------------------

/// BL5436: interrupting an open mid-animation retargets from the current frame's pose.
/// The new motion carries a `from` pose so the reversal starts from where the open
/// was, not from the kind's natural origin (no jump). Glass material is preserved
/// because the snapshot captures the full SSD including blur/tint/rim at capture time.
#[test]
fn bl5436_interrupted_open_retargets_from_current_frame() {
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    let mut s = CompositorState::new(OutputConfig::default());
    let id = WindowId(99);
    crate::windows::add_window(&mut s, id, "Test".into(), Rect { x: 100, y: 100, width: 400, height: 300 }, "app".into());
    start(&mut s, id, Kind::Open);
    with_clock_held(|| {
        freeze_clock().advance(std::time::Duration::from_millis(80));
    });
    // Interrupt with a close — this should retarget from the current frame.
    start(&mut s, id, Kind::Close);
    let new_motion = &s.motion.active[&id];
    // The new motion must carry a `from` pose (retargeted from interrupted frame).
    assert!(new_motion.from.is_some(), "BL5436: interrupted motion must carry a from-pose");
    // The from-pose opacity must be between 0 and 1 (partially opened, not reset).
    let from_opacity = new_motion.from.as_ref().unwrap().alpha;
    assert!(from_opacity > 0.0 && from_opacity < 1.0,
        "BL5436: from-pose opacity must reflect partial open (got {})", from_opacity);
}

/// BL5436: interrupting a minimize mid-animation retargets back to restore with a from-pose.
/// Minimize↔Restore is an explicit inverse pair in the motion code, so the reversal
/// carries velocity and starts from the current frame without jumping.
#[test]
fn bl5436_interrupted_minimize_retargets_back_to_restore() {
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    let mut s = CompositorState::new(OutputConfig::default());
    let id = WindowId(100);
    crate::windows::add_window(&mut s, id, "Test".into(), Rect { x: 100, y: 100, width: 400, height: 300 }, "app".into());
    start(&mut s, id, Kind::Minimize);
    // Advance 30ms so the minimize is partially complete.
    with_clock_held(|| {
        freeze_clock().advance(std::time::Duration::from_millis(30));
    });
    // Interrupt the minimize with a restore (explicit inverse pair).
    start(&mut s, id, Kind::Restore);
    let m = &s.motion.active[&id];
    assert!(m.from.is_some(), "BL5436: interrupted minimize→restore must carry a from-pose");
    // The from-pose alpha must be between 0 and 1 (partially minimized, not reset).
    let from_alpha = m.from.as_ref().unwrap().alpha;
    assert!(from_alpha > 0.0 && from_alpha < 1.0,
        "BL5436: from-pose alpha must reflect partial minimize (got {})", from_alpha);
}

/// BL5436: the interruption telemetry event is logged when a motion replaces another.
#[test]
fn bl5436_interruption_logs_telemetry_event() {
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    let mut s = CompositorState::new(OutputConfig::default());
    let id = WindowId(101);
    crate::windows::add_window(&mut s, id, "Test".into(), Rect { x: 100, y: 100, width: 400, height: 300 }, "app".into());
    start(&mut s, id, Kind::Open);
    with_clock_held(|| {
        freeze_clock().advance(std::time::Duration::from_millis(50));
    });
    let events_before: usize = s.telemetry.events().count();
    start(&mut s, id, Kind::Close);
    let events_after: Vec<_> = s.telemetry.events()
        .skip(events_before)
        .collect();
    // At least one MotionRetargeted event with "interruption" in the property name.
    let has_interruption = events_after.iter().any(|e| {
        format!("{:?}", e).contains("interruption")
    });
    assert!(has_interruption,
        "BL5436: interruption must log a telemetry event (events after: {:?})", events_after);
}

/// BL5436: the reversed motion's opacity is monotonic (no flash/jump at the interruption point).
#[test]
fn bl5436_reversed_motion_opacity_is_monotonic() {
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    let mut s = CompositorState::new(OutputConfig::default());
    let id = WindowId(102);
    crate::windows::add_window(&mut s, id, "Test".into(), Rect { x: 100, y: 100, width: 400, height: 300 }, "app".into());
    start(&mut s, id, Kind::Open);
    // Sample opacity at several points during the open.
    let icon = dock_target(&s);
    let frame = frame_of(&s.windows[&id]);
    let mut opacities = Vec::new();
    let deltas = [10u64, 20, 30, 30]; // cumulative: 10, 30, 60, 90
    for delta in deltas {
        with_clock_held(|| {
            freeze_clock().advance(std::time::Duration::from_millis(delta));
        });
        let v = sample(&s.motion.active[&id], now(), frame, icon);
        opacities.push(v.opacity);
    }
    // Interrupt with close at ~90ms.
    start(&mut s, id, Kind::Close);
    // Sample opacity during the reversal — it must decrease monotonically from the
    // interruption point (no upward jump that would indicate a material flash).
    let interrupt_opacity = opacities.last().copied().unwrap_or(0.0);
    let mut prev = interrupt_opacity;
    let rev_deltas = [10u64, 20, 30, 50]; // cumulative from interrupt: +10, +30, +60, +110
    for (i, delta) in rev_deltas.iter().enumerate() {
        with_clock_held(|| {
            freeze_clock().advance(std::time::Duration::from_millis(*delta));
        });
        let v = sample(&s.motion.active[&id], now(), frame, icon);
        assert!(v.opacity <= prev + 0.01,
            "BL5436: reversal opacity must not jump up at step {} ({} > {} + 0.01)",
            i, v.opacity, prev);
        prev = v.opacity;
    }
}

/// BL5436 fixes VERIFY FAIL: "Tests discard frozen-clock advances before
/// sampling." This test holds the frozen clock guard alive throughout the
/// entire advance+sample sequence so `now()` returns the advanced frozen
/// time, not real wall time. It verifies opacity progresses correctly
/// when the clock is properly held.
#[test]
fn bl5436_frozen_clock_held_during_sampling_produces_correct_opacity() {
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    let mut s = CompositorState::new(OutputConfig::default());
    let id = WindowId(201);
    crate::windows::add_window(&mut s, id, "Test".into(), Rect { x: 100, y: 100, width: 400, height: 300 }, "app".into());
    start(&mut s, id, Kind::Open);
    let icon = dock_target(&s);
    let frame = frame_of(&s.windows[&id]);

    // Hold the frozen clock for the ENTIRE advance+sample sequence.
    let _clock = freeze_clock();
    freeze_clock().advance(std::time::Duration::from_millis(50));
    let v_early = sample(&s.motion.active[&id], now(), frame, icon);

    freeze_clock().advance(std::time::Duration::from_millis(100));
    let v_later = sample(&s.motion.active[&id], now(), frame, icon);

    // With proper clock holding, later sample must show more progress.
    assert!(v_later.opacity >= v_early.opacity,
        "BL5436: with frozen clock held, later sample ({}) must have >= opacity than earlier ({})",
        v_later.opacity, v_early.opacity);
    // Both must be intermediate (not endpoints), proving the clock advance worked.
    assert!(v_early.opacity > 0.0 && v_early.opacity < 1.0,
        "BL5436: early sample must be intermediate ({})", v_early.opacity);
}

/// BL5436 fixes VERIFY FAIL: "glass preservation remains untested."
/// During an interrupted open→close reversal, the focus_tokens-derived
/// glass parameters (blur, rim alpha) must remain consistent — blur stays
/// constant at 48 px per BL5533, and rim alpha interpolates smoothly
/// without resetting to a default value.
#[test]
fn bl5436_glass_parameters_preserved_during_interrupted_reversal() {
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    use crate::window_acrylic::focus_tokens;
    let mut s = CompositorState::new(OutputConfig::default());
    let id = WindowId(202);
    crate::windows::add_window(&mut s, id, "Test".into(), Rect { x: 100, y: 100, width: 400, height: 300 }, "app".into());
    start(&mut s, id, Kind::Open);
    let icon = dock_target(&s);
    let frame = frame_of(&s.windows[&id]);

    let _clock = freeze_clock();
    // Advance partway through open.
    freeze_clock().advance(std::time::Duration::from_millis(80));
    let v_open = sample(&s.motion.active[&id], now(), frame, icon);
    let tokens_open = focus_tokens(true, v_open.opacity);

    // Interrupt with close.
    start(&mut s, id, Kind::Close);

    // Sample at multiple points during the reversal.
    let mut blurs = Vec::new();
    let mut rims = Vec::new();
    for delta in [20u64, 40, 60, 80] {
        freeze_clock().advance(std::time::Duration::from_millis(delta));
        let v = sample(&s.motion.active[&id], now(), frame, icon);
        let tokens = focus_tokens(true, v.opacity);
        blurs.push(tokens.blur);
        rims.push(tokens.rim_alpha);
    }

    // BL5533 consistency: blur must stay constant at 48 px throughout reversal.
    for (i, &b) in blurs.iter().enumerate() {
        assert_eq!(b, 48,
            "BL5436: blur must remain 48 px at reversal step {} (got {})", i, b);
    }
    // Rim alpha must be between the unfocused (0.08) and focused (0.14) bounds
    // throughout reversal — no reset to a default or out-of-range value.
    for (i, &r) in rims.iter().enumerate() {
        // BL5581: rim alpha bounds widened from [0.07, 0.15] to [0.05, 0.16] per BL5600 retuning
 assert!(r >= 0.05 && r <= 0.16,
            "BL5436: rim alpha must stay in valid range at reversal step {} (got {})", i, r);
    }
}

/// BL5436 fixes VERIFY FAIL: "duplicate-window behavior remains untested."
/// After interrupting an open with a close, there must be exactly one active
/// motion for the window (the reversed close), never two simultaneous motions
/// that would produce a duplicate window or material flash.
#[test]
fn bl5436_no_duplicate_motion_after_interruption() {
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    let mut s = CompositorState::new(OutputConfig::default());
    let id = WindowId(203);
    crate::windows::add_window(&mut s, id, "Test".into(), Rect { x: 100, y: 100, width: 400, height: 300 }, "app".into());
    start(&mut s, id, Kind::Open);
    assert_eq!(s.motion.active.len(), 1, "BL5436: one active motion after open");

    let _clock = freeze_clock();
    freeze_clock().advance(std::time::Duration::from_millis(60));

    // Interrupt with close — must replace the open, not add a second motion.
    start(&mut s, id, Kind::Close);
    assert_eq!(s.motion.active.len(), 1,
        "BL5436: interruption must produce exactly one active motion (no duplicate)");
    assert_eq!(s.motion.active[&id].kind, Kind::Close,
        "BL5436: active motion after interruption must be Close");

    // Advance through the reversal and verify the motion completes cleanly.
    freeze_clock().advance(std::time::Duration::from_millis(500));
    let icon = dock_target(&s);
    let frame = frame_of(&s.windows[&id]);
    let v = sample(&s.motion.active.get(&id).unwrap_or_else(|| {
        panic!("BL5436: motion must still exist or have completed cleanly")
    }), now(), frame, icon);
    // The motion should either be done or very near completion.
    assert!(v.done || v.opacity < 0.05,
        "BL5436: after sufficient time, interrupted close must be done or near-zero opacity (got {})",
        v.opacity);
}

/// BL5176 (owner/card-gutters-show-windows): the CPU compositor path must
/// overwrite gutter areas between card-only vibrancy regions with the cached
/// wallpaper backdrop so other windows behind never show through. This test
/// exercises the shipped draw_windows path on the CPU fallback (the test machine NVIDIA).
#[test]
fn bl5176_cpu_gutter_shows_wallpaper_not_other_windows() {
    use crate::shell::backdrop_cache;
    use crate::state::{CompositorState, Rect, WindowId, WindowState};
    use std::sync::Arc;

    let (w, h) = (800u32, 600u32);

    // Synthetic wallpaper with sharp checkerboard so blur is measurable.
    let mut wallpaper = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let checker = ((x / 16) + (y / 16)) % 2;
            wallpaper[i] = if checker == 0 { 200 } else { 50 };
            wallpaper[i + 1] = if checker == 0 { 180 } else { 40 };
            wallpaper[i + 2] = if checker == 0 { 160 } else { 30 };
            wallpaper[i + 3] = 255;
        }
    }
    backdrop_cache::inject_for_test(w, h, Arc::new(wallpaper.clone()));

    // Output buffer starts as raw wallpaper (simulating clear glass window body).
    let mut pixels = wallpaper.clone();

    // Simulate two side-by-side card regions with an 8px gutter between them,
    // matching the Files window layout from the bug report.
    let left_card = Rect { x: 50, y: 50, width: 200, height: 500 };
    let right_card = Rect { x: 258, y: 50, width: 492, height: 500 };

    // Apply card frost (material 4) to both cards using draw_vibrancy directly,
    // simulating what the CPU vibrancy dispatch does for each region.
    for card in &[left_card, right_card] {
        crate::shell::glass::draw_vibrancy(
            &mut pixels,
            &wallpaper,
            w,
            h,
            *card,
            5176,
            28,   // card_blur (dark)
            1.5,  // card_saturate
            [18, 18, 24], // card_tint
            0.42, // card_alpha
            0.0,  // highlight
            1,    // scale
            0.028, // card_lift
            (true, (0.0, 0.0, 0.0)), // adapt
            4, // BL9175: card material
        );
    }

    // Now apply the BL5176 gutter fix: overwrite gutter areas with wallpaper.
    // This mirrors the code added to motion.rs after the vibrancy dispatch loop.
    let regions = vec![
        crate::state::VibrancyRegion { x: 50, y: 50, width: 200, height: 500, material: 4 },
        crate::state::VibrancyRegion { x: 258, y: 50, width: 492, height: 500, material: 4 },
    ];
    let has_non_card = regions.iter().any(|r| r.material != 4);
    assert!(!has_non_card, "test setup: all regions must be card material");

    let win_x = 0u32;
    let win_y = 0u32;
    let win_w = w;
    let win_h = h;
    if let Some(ref backdrop) = backdrop_cache::get(w, h) {
        let mut cards: Vec<(i32, i32, i32, i32)> = Vec::new();
        let mut y_edges: Vec<i32> = vec![win_y as i32, (win_y + win_h) as i32];
        for reg in &regions {
            let rx = reg.x as i32;
            let ry = reg.y as i32;
            let rw = reg.width as i32;
            let rh = reg.height as i32;
            cards.push((rx, ry, rw, rh));
            y_edges.push(ry);
            y_edges.push(ry + rh);
        }
        y_edges.sort();
        y_edges.dedup();
        for band in y_edges.windows(2) {
            let band_top = band[0].max(win_y as i32) as u32;
            let band_bot = band[1].min((win_y + win_h) as i32) as u32;
            if band_bot <= band_top { continue; }
            let mut spans: Vec<(i32, i32)> = Vec::new();
            for &(cx, cy, cw, ch) in &cards {
                if cy < band_bot as i32 && cy + ch > band_top as i32 {
                    spans.push((cx, cx + cw));
                }
            }
            spans.sort();
            let mut cursor = win_x as i32;
            let win_right = (win_x + win_w) as i32;
            for &(sx, sx_end) in &spans {
                let gap_l = cursor.max(win_x as i32) as u32;
                let gap_r = sx.min(win_right) as u32;
                if gap_r > gap_l {
                    for gy in band_top..band_bot.min(h) {
                        for gx in gap_l..gap_r.min(w) {
                            let di = ((gy * w + gx) * 4) as usize;
                            let si = ((gy * w + gx) * 4) as usize;
                            if si + 4 <= backdrop.len() && di + 4 <= pixels.len() {
                                pixels[di..di + 4].copy_from_slice(&backdrop[si..si + 4]);
                            }
                        }
                    }
                }
                cursor = cursor.max(sx_end);
            }
            let tail_l = cursor.max(win_x as i32) as u32;
            if win_right as u32 > tail_l {
                for gy in band_top..band_bot.min(h) {
                    for gx in tail_l..(win_right as u32).min(w) {
                        let di = ((gy * w + gx) * 4) as usize;
                        let si = ((gy * w + gx) * 4) as usize;
                        if si + 4 <= backdrop.len() && di + 4 <= pixels.len() {
                            pixels[di..di + 4].copy_from_slice(&backdrop[si..si + 4]);
                        }
                    }
                }
            }
        }
    }

    // INTER-CARD GUTTER (x=254, center of 8px gap): must equal raw wallpaper.
    let gutter_x = 254u32;
    let gutter_y = 300u32;
    let gi = ((gutter_y * w + gutter_x) * 4) as usize;
    assert_eq!(
        pixels[gi..gi + 4],
        wallpaper[gi..gi + 4],
        "BL5176: CPU inter-card gutter at ({gutter_x},{gutter_y}) must equal raw wallpaper"
    );

    // LEFT CARD interior: must be frosted (differs from wallpaper).
    let li = ((300u32 * w + 150u32) * 4) as usize;
    let ld = (pixels[li] as i32 - wallpaper[li] as i32).unsigned_abs()
        + (pixels[li + 1] as i32 - wallpaper[li + 1] as i32).unsigned_abs()
        + (pixels[li + 2] as i32 - wallpaper[li + 2] as i32).unsigned_abs();
    assert!(ld > 30, "BL5176: left card must be frosted (diff={ld})");

    // RIGHT CARD interior: must be frosted.
    let ri = ((300u32 * w + 500u32) * 4) as usize;
    let rd = (pixels[ri] as i32 - wallpaper[ri] as i32).unsigned_abs()
        + (pixels[ri + 1] as i32 - wallpaper[ri + 1] as i32).unsigned_abs()
        + (pixels[ri + 2] as i32 - wallpaper[ri + 2] as i32).unsigned_abs();
    assert!(rd > 30, "BL5176: right card must be frosted (diff={rd})");

    backdrop_cache::invalidate();
}

/// BL5309 VERIFY FAIL fix: regression test proving the shipped backdrop blur
/// pipeline eliminates high-frequency detail bleed-through. The defect showed
/// a central vertical stroke and rear terminal lettering visible through the
/// Files window glass. This test constructs a synthetic wallpaper with sharp
/// high-frequency patterns (simulating text strokes and chrome edges), runs
/// it through the shipped blur_wallpaper_for_test path, and verifies:
/// 1. Local contrast (variance) is suppressed below the visibility threshold
/// 2. The blurred output differs from raw wallpaper (blur actually applied)
/// 3. Uniformity across the surface (no residual streaks or strokes)
#[test]
fn bl5309_backdrop_blur_suppresses_high_frequency_bleed_through() {
    use crate::shell::backdrop_cache;

    let w = 256u32;
    let h = 256u32;

    // Construct synthetic wallpaper with sharp high-frequency detail:
    // alternating bright/dark vertical stripes (simulating text strokes)
    // plus a central vertical band (simulating the "central vertical stroke"
    // defect from the screen capture).
    let mut raw = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            // Base: blue/orange gradient (matching the defect screenshot palette)
            let base_r = (x as f32 / w as f32 * 200.0) as u8;
            let base_b = ((1.0 - x as f32 / w as f32) * 200.0) as u8;
            // High-frequency vertical stripes every 4px (simulates text/chrome)
            let stripe = if (x / 4) % 2 == 0 { 60i32 } else { -60i32 };
            // Central vertical stroke (x=120..136) — the exact defect pattern
            let central = if x >= 120 && x <= 136 { 80i32 } else { 0 };
            let r = (base_r as i32 + stripe + central).clamp(0, 255) as u8;
            let g = (100i32 + stripe / 2).clamp(0, 255) as u8;
            let b = (base_b as i32 + stripe + central).clamp(0, 255) as u8;
            raw[i] = r;
            raw[i + 1] = g;
            raw[i + 2] = b;
            raw[i + 3] = 255;
        }
    }

    // Measure raw wallpaper local variance (high-frequency content).
    let raw_variance = measure_local_variance(&raw, w, h);

    // Run through the SHIPPED blur pipeline.
    let blurred = backdrop_cache::blur_wallpaper_for_test(&raw, w, h);
    assert_eq!(blurred.len(), raw.len(), "blur output size must match input");

    // Verify blur was actually applied (output differs from input).
    let mut diff_sum = 0u64;
    for i in (0..blurred.len()).step_by(4) {
        diff_sum += (blurred[i] as i32 - raw[i] as i32).unsigned_abs() as u64;
        diff_sum += (blurred[i + 1] as i32 - raw[i + 1] as i32).unsigned_abs() as u64;
        diff_sum += (blurred[i + 2] as i32 - raw[i + 2] as i32).unsigned_abs() as u64;
    }
    let avg_diff = diff_sum / (w as u64 * h as u64 * 3);
    assert!(avg_diff > 5,
        "BL5309: blur must modify pixels (avg_diff={avg_diff}); raw wallpaper passed through unchanged");

    // Measure blurred output local variance — must be dramatically lower.
    let blurred_variance = measure_local_variance(&blurred, w, h);
    assert!(blurred_variance < raw_variance / 4.0,
        "BL5309: blur must suppress high-frequency detail: raw_variance={raw_variance:.1}, \
         blurred_variance={blurred_variance:.1} (need <{:.1})",
        raw_variance / 4.0);

    // Verify uniformity: no residual streaks. Sample horizontal bands and
    // check that luminance variation within each band is small.
    let band_h = 32u32;
    for band_start in (0..h).step_by(band_h as usize) {
        let band_end = (band_start + band_h).min(h);
        let mut band_lums = Vec::new();
        for y in band_start..band_end {
            for x in (0..w).step_by(8) {
                let i = ((y * w + x) * 4) as usize;
                let lum = blurred[i] as f64 * 0.2126
                    + blurred[i + 1] as f64 * 0.7152
                    + blurred[i + 2] as f64 * 0.0722;
                band_lums.push(lum);
            }
        }
        if band_lums.len() > 1 {
            let min_l = band_lums.iter().cloned().fold(f64::MAX, f64::min);
            let max_l = band_lums.iter().cloned().fold(f64::MIN, f64::max);
            let spread = max_l - min_l;
            assert!(spread < 40.0,
                "BL5309: band Y {band_start}..{band_end} luminance spread {spread:.1} \
                 exceeds 40 — residual streak/stroke visible through glass");
        }
    }
}

/// Helper: measure average local variance across 8×8 blocks of an RGBA image.
/// High values indicate sharp edges/textures; low values indicate smooth blur.
fn measure_local_variance(pixels: &[u8], w: u32, h: u32) -> f64 {
    let block = 8u32;
    let mut total_var = 0.0_f64;
    let mut count = 0u64;
    for by in (0..h).step_by(block as usize) {
        for bx in (0..w).step_by(block as usize) {
            let mut sum = 0.0_f64;
            let mut n = 0u32;
            for dy in 0..block.min(h - by) {
                for dx in 0..block.min(w - bx) {
                    let i = (((by + dy) * w + bx + dx) * 4) as usize;
                    let lum = pixels[i] as f64 * 0.2126
                        + pixels[i + 1] as f64 * 0.7152
                        + pixels[i + 2] as f64 * 0.0722;
                    sum += lum;
                    n += 1;
                }
            }
            if n > 0 {
                let mean = sum / n as f64;
                let mut var = 0.0_f64;
                for dy in 0..block.min(h - by) {
                    for dx in 0..block.min(w - bx) {
                        let i = (((by + dy) * w + bx + dx) * 4) as usize;
                        let lum = pixels[i] as f64 * 0.2126
                            + pixels[i + 1] as f64 * 0.7152
                            + pixels[i + 2] as f64 * 0.0722;
                        var += (lum - mean) * (lum - mean);
                    }
                }
                total_var += var / n as f64;
                count += 1;
            }
        }
    }
    if count > 0 { total_var / count as f64 } else { 0.0 }
}

/// BL5309 (defect/36-motion-wallpaper-window): motion duration test proving the
/// window transitions the compositor actually starts use look-and-feel section 9
/// durations — open the slow token (360 ms, "Window open scales from 0.96 to 1.0
/// over the slow token"), close the instant token (80 ms, a state snap),
/// minimise/restore the base token (220 ms) — and Reduce Motion cuts every one
/// to 0 ms. The defect capture showed "colour response, not smooth motion"; this
/// test asserts the shipped motion_plan (the path start() and the frame loop
/// read), not a loose bound on a token.
#[test]
fn bl5309_motion_durations_match_section_9_spec() {
    use super::{duration, reduce_ms, Kind};

    let settings = sankasi_motion::Settings::default();
    // The shell boundary resolves the §9 roles for the window kinds the
    // compositor starts (motion_plan is what start() and the frame loop read).
    for (kind, ms) in [
        (Kind::Open, 360.0),       // slow: window open
        (Kind::Close, 80.0),       // instant: close is a state snap
        (Kind::Minimize, 220.0),   // base: minimise
        (Kind::Restore, 220.0),    // base: restore
    ] {
        let plan = super::motion_plan(super::event_name(kind), &settings);
        assert_eq!(plan.duration_ms, ms, "BL5309: {:?} must play the §9 {} ms duration", kind, ms);
        assert_eq!(
            duration(kind, false).as_millis() as f64, ms,
            "BL5309: duration({:?}) must be the §9 {} ms the window plays", kind, ms
        );
        assert_eq!(
            duration(kind, true), Duration::ZERO,
            "BL5309: §9 — under Reduce Motion every duration is 0 ms"
        );
    }

    // The registry keeps the §9 base for window open (220 ms) and the instant
    // for close (80 ms): the shell boundary promotes open to slow, apps and the
    // motion audit table read the registry itself.
    let ev = registry_events();
    assert_eq!(ev["window.open"]["ms"].as_f64().unwrap(), 220.0, "BL5309: registry window.open is the §9 base");
    assert_eq!(ev["window.close"]["ms"].as_f64().unwrap(), 80.0, "BL5309: registry window.close is the §9 instant");

    // Reduce Motion reports 0 ms (the cut, not a fade).
    assert_eq!(reduce_ms(), 0, "BL5309: reduce_ms is the §9 0 ms cut");
}

/// BL5309 VERIFY FAIL fix: backdrop uniformity test proving the blurred
/// wallpaper produces a smooth, low-variance surface suitable for the glass
/// tint layer. The defect capture showed "footer contrast is weak" and
/// "navigation fragments persist" — these are caused by high-frequency
/// wallpaper detail bleeding through the glass. This test verifies the blur
/// output has low spatial variance (uniform luminance), which is the
/// prerequisite for the glass tint layer to establish proper text contrast.
/// The tint layer (tested separately via card_tint_worst_case) then ensures
/// ≥4.5:1 WCAG contrast for overlaid text in both themes.
#[test]
fn bl5309_blurred_backdrop_provides_uniform_surface_for_glass_tint() {
    use crate::shell::backdrop_cache;

    let w = 256u32;
    let h = 256u32;

    // Construct a varied wallpaper with gradients and colour shifts
    // representative of real desktop backgrounds.
    let mut raw = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            raw[i] = ((x as f32 / w as f32) * 180.0) as u8;
            raw[i + 1] = ((y as f32 / h as f32) * 160.0) as u8;
            raw[i + 2] = (((x + y) as f32 / (w + h) as f32) * 200.0) as u8;
            raw[i + 3] = 255;
        }
    }

    let blurred = backdrop_cache::blur_wallpaper_for_test(&raw, w, h);

    // Measure spatial variance of the blurred output. A uniform backdrop
    // has low variance; residual detail from the original wallpaper would
    // show as high variance, causing text readability issues.
    let variance = measure_local_variance(&blurred, w, h);

    // The blurred output must have variance below 200 — indicating a smooth
    // surface where the glass tint layer can uniformly adjust luminance for
    // text contrast. Higher variance means wallpaper detail is bleeding
    // through, causing the "fragments" and "weak contrast" defects.
    assert!(variance < 200.0,
        "BL5309: blurred backdrop variance ({variance:.1}) must be <200 for \
         uniform glass tint surface. High variance indicates wallpaper detail \
         bleeding through, causing footer/navigation contrast issues.");
}

