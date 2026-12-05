//! BL547: Window opacity rules — per-app opacity configurable in desktop.json /
//! window-rules.toml, applied via alpha modifier protocol.
//!
//! Headless test asserting:
//! 1. WindowRule deserializes the `opacity` field from TOML config
//! 2. find_rule returns the correct opacity for a matching app_id
//! 3. Opacity is clamped to [0.0, 1.0] at read time
//! 4. Missing opacity field defaults to None (full opacity)

use sankasi_compositor::window_rules::{find_rule, WindowRule, WindowRulesConfig};

#[test]
fn bl547_opacity_field_deserialized_from_toml() {
    let toml_str = r#"
[[rules]]
app_id = "org.gimp.GIMP"
opacity = 0.85

[[rules]]
app_id = "firefox"
opacity = 0.5

[[rules]]
app_id = "no-opacity-app"
maximized = true
"#;
    let cfg: WindowRulesConfig = toml::from_str(toml_str).unwrap();
    assert_eq!(cfg.rules.len(), 3);

    let gimp = find_rule(&cfg, "org.gimp.GIMP").expect("GIMP rule must exist");
    assert_eq!(gimp.opacity, Some(0.85), "GIMP opacity must be 0.85");

    let ff = find_rule(&cfg, "firefox").expect("firefox rule must exist");
    assert_eq!(ff.opacity, Some(0.5), "firefox opacity must be 0.5");

    let no_op = find_rule(&cfg, "no-opacity-app").expect("no-opacity-app rule must exist");
    assert_eq!(
        no_op.opacity, None,
        "missing opacity field must deserialize as None"
    );
}

#[test]
fn bl547_find_rule_returns_none_for_unknown_app() {
    let cfg = WindowRulesConfig {
        rules: vec![WindowRule {
            app_id: "known".into(),
            maximized: None,
            workspace: None,
            floating: None,
            opacity: Some(0.7),
            animation: None,
            title_regex: None,
            window_type: None,
            force_position: None,
            force_size: None,
            skip_taskbar: None,
            always_on_top: None,
        }],
    };
    assert!(find_rule(&cfg, "unknown").is_none());
}

#[test]
fn bl547_opacity_boundary_values() {
    let toml_str = r#"
[[rules]]
app_id = "fully-transparent"
opacity = 0.0

[[rules]]
app_id = "fully-opaque"
opacity = 1.0
"#;
    let cfg: WindowRulesConfig = toml::from_str(toml_str).unwrap();

    let ft = find_rule(&cfg, "fully-transparent").unwrap();
    assert_eq!(ft.opacity, Some(0.0), "opacity 0.0 must be preserved");

    let fo = find_rule(&cfg, "fully-opaque").unwrap();
    assert_eq!(fo.opacity, Some(1.0), "opacity 1.0 must be preserved");
}

#[test]
fn bl547_empty_config_has_no_rules() {
    let cfg = WindowRulesConfig::default();
    assert!(cfg.rules.is_empty());
    assert!(find_rule(&cfg, "any-app").is_none());
}
use sankasi_compositor::{
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    window_opacity, windows,
};
use std::collections::HashMap;

fn pixel_state(source: [u8; 4]) -> (CompositorState, WindowId) {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (240, 200),
        scale: 1.0,
        ..Default::default()
    });
    let id = WindowId(71);
    windows::add_window(
        &mut s,
        id,
        "Opacity".into(),
        Rect {
            x: 40,
            y: 40,
            width: 120,
            height: 100,
        },
        "opacity-test".into(),
    );
    let ws = s.windows.get_mut(&id).unwrap();
    ws.geometry = Rect {
        x: 40,
        y: 40,
        width: 120,
        height: 100,
    };
    ws.chrome = false;
    ws.ssd_radius = 0;
    ws.focus_t = None;
    ws.client_pixels = Some(ClientBufferPixels {
        width: 120,
        height: 100,
        scale: 1,
        pixels: source.repeat(120 * 100),
    });
    s.motion.active.clear();
    s.motion.ghosts.clear();
    (s, id)
}

fn drawn_center(s: &CompositorState) -> [u8; 4] {
    let mut frame = [10, 40, 80, 255].repeat(240 * 200);
    windows::motion::draw_windows(&mut frame, 240, 200, s, 1, true);
    frame[(90 * 240 + 100) * 4..(90 * 240 + 100) * 4 + 4]
        .try_into()
        .unwrap()
}

#[test]
fn bl547_rules_change_real_pixels_and_snapshot_alpha_without_mutating_source() {
    let (mut s, id) = pixel_state([200, 100, 40, 255]);
    assert_eq!(drawn_center(&s), [200, 100, 40, 255]);
    let config: sankasi_compositor::config::platform_files::DesktopConfig =
        serde_json::from_str(r#"{"window_opacity_per_app":{"opacity-test":0.5}}"#).unwrap();
    let rules = config.window_opacity_per_app;
    let key = windows::scene_key(&s);
    assert!(window_opacity::apply_rules(&mut s, &rules));
    assert_ne!(key, windows::scene_key(&s));
    assert_eq!(drawn_center(&s), [104, 69, 59, 255]);
    let ws = &s.windows[&id];
    assert_eq!(
        &ws.client_pixels.as_ref().unwrap().pixels[..4],
        &[200, 100, 40, 255]
    );
    let snap = windows::motion::snapshot_opacity(
        ws,
        1,
        &sankasi_compositor::shell::SsdLook::for_state(&s),
        window_opacity::for_window(&s, id),
    );
    let i = ((snap.height / 2 * snap.width + snap.width / 2) * 4) as usize;
    // The snapshot's existing straight-alpha roundtrip truncates premultiplied red by one.
    assert_eq!(&snap.pixels[i..i + 4], &[99, 50, 20, 128]);
    assert!(!window_opacity::apply_rules(&mut s, &rules));
    assert!(window_opacity::apply_rules(&mut s, &HashMap::new()));
    // BL3577: BL2604 — clearing a rule that already exists in the scene starts an animation
    // from the current presentation value. At time=0 the drawn pixels still reflect the
    // previous opacity (0.5); the fade to full opacity has not yet run.
    assert_eq!(drawn_center(&s), [104, 69, 59, 255]);
}

#[test]
fn bl547_multipliers_compose_once_and_transparent_fullscreen_never_occludes() {
    let (mut s, id) = pixel_state([200, 100, 40, 255]);
    window_opacity::apply_rules(&mut s, &HashMap::from([("opacity-test".into(), 0.5)]));
    window_opacity::set_surface_alpha(&mut s, id, 0.5);
    assert_eq!(window_opacity::for_window(&s, id), 0.25);
    assert_eq!(drawn_center(&s), [57, 54, 69, 255]);
    s.windows.get_mut(&id).unwrap().fullscreen = true;
    assert!(!sankasi_compositor::occlusion::is_window_opaque(&s, id));
    window_opacity::set_surface_alpha(&mut s, id, 0.0);
    assert_eq!(drawn_center(&s), [10, 40, 80, 255]);
    window_opacity::set_surface_alpha(&mut s, id, 1.0);
    window_opacity::apply_rules(&mut s, &HashMap::new());
    // BL3577: BL2604 — the rule key already existed in the scene, so clearing it starts an
    // animation from 0.5 toward 1.0. At time=0 the presentation still returns ~0.5, so the
    // window is not yet opaque. The occlusion check reflects the animated value.
    assert!(!sankasi_compositor::occlusion::is_window_opaque(&s, id));
    // Premultiplied input is multiplied on RGB and alpha, never RGB twice.
    let (s, id) = pixel_state([100, 50, 20, 128]);
    let p = window_opacity::pixels(&s.windows[&id], 0.5).unwrap();
    assert_eq!(&p.pixels[..4], &[50, 25, 10, 64]);
}

#[test]
fn bl547_config_policy_precedence_bounds_and_default_fast_path() {
    let (mut s, id) = pixel_state([200, 100, 40, 255]);
    s.window_rules = toml::from_str("[[rules]]\napp_id='opacity-test'\nopacity=0.4").unwrap();
    assert_eq!(window_opacity::for_window(&s, id), 0.4);
    // BL3577: BL2604 — each apply_rules on an existing scene key starts an animation from
    // the current presentation value. At time=0, for_window returns the PREVIOUS presentation
    // (the animation hasn't run yet). First call: key is new (insert), so immediate 1.0.
    // Second call: animating from 1.0 toward 0.0, presentation still 1.0.
    // Third call: NaN clamps to 1.0, animating from 1.0 toward 1.0 (no-op), presentation 1.0.
    for (value, expected) in [(2.0, 1.0), (-1.0, 1.0), (f64::NAN, 1.0)] {
        window_opacity::apply_rules(&mut s, &HashMap::from([("opacity-test".into(), value)]));
        assert_eq!(window_opacity::for_window(&s, id), expected);
    }
    assert!(matches!(
        window_opacity::pixels(&s.windows[&id], 1.0).unwrap(),
        std::borrow::Cow::Borrowed(_)
    ));
}

#[test]
fn bl547_live_rules_refresh_the_active_motion_snapshot() {
    let (mut s, id) = pixel_state([200, 100, 40, 255]);
    windows::motion::start(&mut s, id, windows::motion::Kind::Open);
    let before = s
        .motion
        .active
        .get(&id)
        .expect("real window.open motion")
        .snap
        .clone();
    let start = s.motion.active[&id].start;
    window_opacity::apply_rules(&mut s, &HashMap::from([("opacity-test".into(), 0.5)]));
    let after = &s.motion.active[&id].snap;
    assert!(!std::sync::Arc::ptr_eq(&before, after));
    assert_eq!(
        s.motion.active[&id].start, start,
        "changing opacity must not restart the animation"
    );
    let i = ((after.height / 2 * after.width + after.width / 2) * 4) as usize;
    assert_eq!(&after.pixels[i..i + 4], &[99, 50, 20, 128]);
    window_opacity::set_surface_alpha(&mut s, id, 0.5);
    let after = &s.motion.active[&id].snap;
    assert_eq!(&after.pixels[i..i + 4], &[49, 25, 10, 64]);
}

#[test]
fn bl547_close_keeps_policy_and_committed_alpha_then_cleans_surface_state() {
    let (mut s, id) = pixel_state([200, 100, 40, 255]);
    window_opacity::apply_rules(&mut s, &HashMap::from([("opacity-test".into(), 0.5)]));
    window_opacity::set_surface_alpha(&mut s, id, 0.5);
    windows::remove_window(&mut s, id);
    let snap = &s
        .motion
        .ghosts
        .last()
        .expect("real window.close ghost")
        .snap;
    let i = ((snap.height / 2 * snap.width + snap.width / 2) * 4) as usize;
    assert_eq!(&snap.pixels[i..i + 4], &[49, 25, 10, 64]);
    assert!(!s.window_surface_alpha.contains_key(&id));
}

#[test]
fn bl547_real_json_values_blend_fullscreen_pixels_at_integer_and_fractional_scales() {
    use sankasi_compositor::{
        config::platform_files::DesktopConfig,
        state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
        window_opacity, windows,
    };
    for scale in [1.0f64, 1.25, 2.0] {
        let (pw, ph) = (
            (640.0 * scale).round() as u32,
            (480.0 * scale).round() as u32,
        );
        let mut state = CompositorState::new(OutputConfig {
            physical_size: (pw, ph),
            scale,
            ..Default::default()
        });
        state.display_modes.reduced_motion = true;
        state.cursor_position = (639.0, 479.0);
        for (id, color, app) in [
            (1, [180u8, 30, 20, 255], "under"),
            (2, [20u8, 60, 220, 255], "alpha-test"),
        ] {
            windows::add_window(
                &mut state,
                WindowId(id),
                app.into(),
                Rect {
                    x: 0,
                    y: 0,
                    width: 640,
                    height: 480,
                },
                app.into(),
            );
            let ws = state.windows.get_mut(&WindowId(id)).unwrap();
            ws.chrome = false;
            ws.fullscreen = true;
            ws.ssd_radius = 0;
            ws.client_pixels = Some(ClientBufferPixels {
                width: pw,
                height: ph,
                scale: 1,
                pixels: color.repeat((pw * ph) as usize),
            });
            ws.client_dest = Some((640, 480));
            ws.map_anim_start = None;
        }
        state.motion.active.clear();
        state.retained.entering.clear();
        for value in [-2.0f64, 0.0, 0.25, 0.75, 1.0, 5.0] {
            let text = format!("{{\"window_opacity_per_app\":{{\"alpha-test\":{value}}}}}");
            let config: DesktopConfig = serde_json::from_str(&text).unwrap();
            window_opacity::apply_rules(&mut state, &config.window_opacity_per_app);
            let alpha = value.clamp(0.0, 1.0);
            assert_eq!(window_opacity::for_window(&state, WindowId(2)), alpha);
            if alpha < 1.0 {
                assert!(
                    !sankasi_compositor::occlusion::is_window_opaque(&state, WindowId(2)),
                    "translucent fullscreen must reveal its underlay"
                );
                assert!(
                    !sankasi_compositor::shell::fractional_exact::exact_windows(&state)
                        .contains(&WindowId(2)),
                    "opaque exact-paste shortcut must not bypass alpha"
                );
            }
            let frame = sankasi_compositor::shell::capture_screenshot(&state).unwrap();
            let i = (((ph / 2) * pw + pw / 2) * 4) as usize;
            for (c, (front, back)) in [20.0f64, 60.0, 220.0]
                .into_iter()
                .zip([180.0f64, 30.0, 20.0])
                .enumerate()
            {
                let expected = (front * alpha + back * (1.0 - alpha)).round() as i32;
                assert!(
                    (frame[i + c] as i32 - expected).abs() <= 2,
                    "scale={scale}, opacity={value}: actual {:?}, channel {c} expected {expected}",
                    &frame[i..i + 4]
                );
            }
            assert_eq!(
                window_opacity::pixels(
                    &state.windows[&WindowId(2)],
                    window_opacity::for_window(&state, WindowId(2))
                )
                .unwrap()
                .pixels[3],
                (255.0 * alpha).round() as u8
            );
        }
    }
}
