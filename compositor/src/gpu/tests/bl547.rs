use super::*;
use crate::{state::WindowId, window_opacity};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[test]
#[serial_test::serial(gpu)]
fn bl547_live_opacity_matches_cpu_and_keeps_original_after_resident_readback() {
    let mut s = no_launcher();
    add_window(&mut s, 7, (120, 80), (260, 160), false);
    let id = WindowId(7);
    let ws = s.windows.get_mut(&id).unwrap();
    ws.app_id = "opacity-test".into();
    ws.client_seq = crate::state::next_commit();
    for p in ws
        .client_pixels
        .as_mut()
        .unwrap()
        .pixels
        .chunks_exact_mut(4)
    {
        p.copy_from_slice(&[200, 100, 40, 255]);
    }
    let mut g = gpu(1280, 720).expect("BL547 requires measured headless EGL pixels");
    g.frame(&s, true, 0).unwrap();
    let i = (250 * 1280 + 400) * 4;
    assert_eq!(&g.read_offscreen().unwrap()[i..i + 3], &[200, 100, 40]);
    let start = Instant::now();
    g.release_idle(&mut s, start);
    assert_eq!(g.release_idle(&mut s, start + Duration::from_secs(30)), 1);
    assert!(s.windows[&id].client_released);
    for opacity in [0.5, 0.25, 0.0, 0.75, 1.0] {
        window_opacity::apply_rules(&mut s, &HashMap::from([("opacity-test".into(), opacity)]));
        // BL2028: a rule changed under a showing window fades (light.fade); the picture is taken once it has run
        window_opacity::settle_scene(&mut s);
        assert!(
            s.windows[&id].client_released,
            "live opacity keeps the raw resident texture without a readback"
        );
        assert_eq!(
            &crate::state::window_pixels(&s.windows[&id]).unwrap().pixels[..4],
            &[200, 100, 40, 255]
        );
        g.frame(&s, true, 0).unwrap();
        assert!(g.layered_frames > 0, "exercise the GPU client draw path");
        let got = g.read_offscreen().unwrap();
        let cpu = capture_screenshot(&s).unwrap();
        // Scanout/offscreen alpha is padding; the compositor masks alpha writes.
        // Source-over RGB proves the multiplier; snapshots assert source alpha.
        // The second point is inside the bottom-left corner shader's square,
        // so both the plain image and rounded shader must apply the multiplier.
        for (x, y) in [(400, 250), (252, 466)] {
            let j = (y * 1280 + x) * 4;
            for k in 0..3 {
                assert!(
                    got[j + k].abs_diff(cpu[j + k]) <= 2,
                    "opacity {opacity}, pixel ({x},{y}), channel {k}: GPU {}, CPU {}",
                    got[j + k],
                    cpu[j + k]
                );
            }
        }
        if opacity == 0.0 {
            assert_ne!(&got[i..i + 3], &[200, 100, 40]);
        }
        if opacity < 1.0 {
            assert_eq!(
                g.release_idle(&mut s, start + Duration::from_secs(60)),
                0,
                "the source remains resident, with no alpha-scaled replacement texture"
            );
        }
    }
}

#[test]
#[serial_test::serial(gpu)]
fn bl547_gpu_opacity_matches_cpu_and_redraws_without_a_buffer_commit() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback); the acrylic's version follows
    crate::window_acrylic::set_enabled_for_test(false);
    bl547_gpu_opacity_body();
}

/// BL4415 (window acrylic on, the shipped default; docs/design/window-acrylic/spec.md): a window at full opacity whose pixels are translucent
/// shows the window acrylic under them (the backdrop is what is behind it, here the back window's flat colour, so the blur leaves it as it is):
/// the material `window_acrylic::shade` of that colour, or under Reduce transparency the opaque fallback `window_acrylic::solid`. A window
/// faded by an opacity rule shows what is behind it, as before.
#[test]
#[serial_test::serial(gpu)]
fn bl4415_gpu_opacity_over_the_window_acrylic_matches_cpu() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl547_gpu_opacity_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl547_gpu_opacity_body() {
    let mut state = state(640, 480);
    state.display_modes.reduced_transparency = true;
    state.display_modes.reduced_motion = true;
    add_window(&mut state, 101, (40, 40), (128, 96), false);
    add_window(&mut state, 102, (40, 40), (128, 96), true);
    let (back, front) = (crate::state::WindowId(101), crate::state::WindowId(102));
    for id in [back, front] {
        let window = state.windows.get_mut(&id).unwrap();
        window.chrome = false;
        window.ssd_radius = 0;
        window.focus_t = None;
        window.maximized = false;
    }
    state.windows.get_mut(&front).unwrap().app_id = "org.example.opacity".into();
    state
        .windows
        .get_mut(&back)
        .unwrap()
        .client_pixels
        .as_mut()
        .unwrap()
        .pixels = [20, 60, 100, 255].repeat(256 * 192);
    let Some(mut compositor) = gpu(640, 480) else {
        assert_ne!(
            std::env::var("SANKASI_REQUIRE_GPU_TESTS").ok().as_deref(),
            Some("1"),
            "BL547 requires a real EGL render"
        );
        return;
    };
    for reduced_transparency in [true, false] {
        state.display_modes.reduced_transparency = reduced_transparency;
        // Corner coverage is isolated from the existing shadow/backdrop blur
        // approximation. The frosted shader is exercised on a frameless client;
        // the rounded shader and all corner pixels are checked above with solid
        // materials, including zero and fractional opacity.
        let radii: &[u32] = if reduced_transparency { &[0, 14] } else { &[0] };
        for &radius in radii {
            state.windows.get_mut(&front).unwrap().ssd_radius = radius;
            for source in [[200, 80, 40, 255], [100, 40, 20, 128]] {
                let window = state.windows.get_mut(&front).unwrap();
                window.client_prev = window.client_seq;
                window.client_seq = crate::state::next_commit();
                window.client_pixels.as_mut().unwrap().pixels = source.repeat(256 * 192);
                let sequence = window.client_seq;
                for (policy, surface) in [
                    (1.0, 1.0),
                    (0.5, 1.0),
                    (0.5, 0.5),
                    (0.0, 1.0),
                    (1.0, 0.75),
                    (1.0, 1.0),
                ] {
                    crate::window_opacity::apply_rules(
                        &mut state,
                        &std::collections::HashMap::from([("org.example.opacity".into(), policy)]),
                    );
                    crate::window_opacity::set_surface_alpha(
                        &mut state,
                        front,
                        (surface * u32::MAX as f64).round() / u32::MAX as f64,
                    );
                    assert_eq!(
                        state.windows[&front].client_seq, sequence,
                        "opacity changes retain the texture's buffer sequence"
                    );
                    // A modifier commit dirties the scene, just as production marks
                    // the backend dirty. `false` explicitly means pointer-only.
                    compositor.frame(&state, true, 0).unwrap();
                    assert!(
                        compositor
                            .last_damage
                            .as_ref()
                            .is_none_or(|damage| !damage.is_empty()),
                        "a rule or modifier change must damage the scene"
                    );
                    let rendered = compositor.read_offscreen().unwrap();
                    let cpu = capture_screenshot(&state).unwrap();
                    let i = ((160 * 640 + 160) * 4) as usize;
                    let effective = policy * surface;
                    // BL4415: what lies under the front window's translucent pixels: the back window, or the acrylic made from it
                    let behind: [f64; 3] = if crate::window_acrylic::enabled() && effective >= 1.0 && source[3] < 255 {
                        let t = crate::window_acrylic::active_tokens(crate::shell::SsdLook::for_state(&state).dark);
                        let m = if crate::window_acrylic::solid_fallback(&state.display_modes) {
                            crate::window_acrylic::solid(&t)
                        } else {
                            let cloud = crate::window_acrylic::cloud_field(640, 480);
                            crate::window_acrylic::shade([20, 60, 100], crate::window_acrylic::cloud_at(&cloud, 160.0, 160.0, 640, 480), crate::window_acrylic::grain(160, 160), &t, 0.0)
                        };
                        m.map(|v| v as f64)
                    } else {
                        [20.0, 60.0, 100.0]
                    };
                    let expected: [u8; 3] = std::array::from_fn(|c| {
                        (source[c] as f64 * effective
                            + behind[c] * (1.0 - source[3] as f64 / 255.0 * effective))
                            .round() as u8
                    });
                    for c in 0..3 {
                        assert!(rendered[i + c].abs_diff(expected[c]) <= 2,
                        "radius {radius}, source {source:?}, policy {policy}, surface {surface}: GPU {:?} expected {expected:?}", &rendered[i..i + 4]);
                    }
                    assert_eq!(rendered[i + 3], 255, "composited frame alpha stays opaque");
                    for y in (82..270u32).step_by(7) {
                        for x in (82..334u32).step_by(7) {
                            let index = ((y * 640 + x) * 4) as usize;
                            let error = (0..3)
                                .map(|c| rendered[index + c].abs_diff(cpu[index + c]))
                                .max()
                                .unwrap();
                            assert!(error <= 6,
                            "opacity bands/corners differ at {x},{y}: GPU {:?}, CPU {:?}, radius {radius}, policy {policy}, surface {surface}",
                            &rendered[index..index + 4], &cpu[index..index + 4]);
                        }
                    }
                }
            }
        }
    }
}
