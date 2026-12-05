//! Real mixed-alpha SHM content, desktop.json policy, and wire alpha commits.
use super::*;
const APP: &str = "bl547-premultiplied";
const BACK: [u8; 3] = [24, 48, 96];
const SOURCE: [[u8; 4]; 4] = [
    [0, 0, 0, 0],
    [50, 20, 10, 64],
    [100, 40, 20, 128],
    [200, 80, 40, 255],
];

fn check(s: &CompositorState, id: WindowId, policy: f64, wire: u32) -> (Vec<u8>, [[u8; 4]; 4]) {
    let ws = &s.windows[&id];
    let raw = ws.client_pixels.as_ref().unwrap();
    let factor = policy * wire as f64 / u32::MAX as f64;
    let k = s.output.buffer_scale();
    // Render the actual committed client onto transparent pixels. Reading this
    // output alpha catches incorrect RGB-only multipliers, unlike an opaque
    // scanout frame where destination alpha necessarily stays 255.
    let mut transparent = vec![0; (320 * 200 * k * k * 4) as usize];
    sankasi_compositor::shell::blit_rgba_scaled_backdrop_with_opacity(
        &mut transparent,
        320 * k,
        200 * k,
        (0, 0),
        (&raw.pixels, raw.width, raw.height, raw.scale),
        k,
        None,
        true,
        None,
        window_opacity::for_window(s, id),
    );
    let frame = capture_screenshot(s).unwrap();
    let mut rendered = [[0u8; 4]; 4];
    for (stripe, source) in SOURCE.iter().enumerate() {
        let x = 40 + 80 * stripe as u32;
        let j = ((80 * k * 320 * k + x * k) * 4) as usize;
        rendered[stripe].copy_from_slice(&transparent[j..j + 4]);
        for channel in 0..4 {
            let want = (source[channel] as f64 * factor).round() as u8;
            assert!(transparent[j+channel].abs_diff(want)<=1,
                "stripe {stripe}, policy={policy}, wire={wire}, channel {channel}: rendered RGBA {:?}, expected {want}",&transparent[j..j+4]);
        }
        let px = ((ws.geometry.x as f64 + x as f64) * s.output.scale).round() as u32;
        let py = ((ws.geometry.y as f64 + 80.) * s.output.scale).round() as u32;
        let i = ((py * s.output.physical_size.0 + px) * 4) as usize;
        let alpha = source[3] as f64 / 255. * factor;
        for channel in 0..3 {
            let want = (source[channel] as f64 * factor + BACK[channel] as f64 * (1. - alpha))
                .round() as u8;
            assert!(frame[i+channel].abs_diff(want)<=2,
                "source-over stripe {stripe}, policy={policy}, wire={wire}: actual {:?}, expected channel {channel}={want}",&frame[i..i+4]);
        }
        let raw_i = ((80 * 320 + x) * 4) as usize;
        assert_eq!(
            &raw.pixels[raw_i..raw_i + 4],
            source,
            "opacity must never rewrite committed source"
        );
    }
    (frame, rendered)
}

#[test]
#[serial_test::serial]
fn bl547_wire_alpha_and_json_policy_preserve_mixed_premultiplied_pixel_alpha() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", dir.path().join("config"));
    std::env::set_var("XDG_RUNTIME_DIR", dir.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    std::env::set_var("SANKASI_WINDOW_ALPHA_MODIFIER", "1");
    let path = dir.path().join("config/sankasi/desktop.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut results = Vec::new();
    for scale in [1., 1.25, 2.] {
        let out = OutputConfig {
            physical_size: ((640. * scale) as u32, (480. * scale) as u32),
            scale,
            ..Default::default()
        };
        let mut s = CompositorState::new(out.clone());
        s.display_modes.reduced_motion = true;
        s.display_modes.reduced_transparency = true;
        s.cursor_position = (630., 470.);
        windows::add_window(
            &mut s,
            WindowId(9999),
            "Under".into(),
            Rect {
                x: 0,
                y: 0,
                width: 640,
                height: 480,
            },
            "under".into(),
        );
        let under = s.windows.get_mut(&WindowId(9999)).unwrap();
        under.geometry = Rect {
            x: 0,
            y: 0,
            width: 640,
            height: 480,
        };
        under.chrome = false;
        under.ssd_radius = 0;
        under.client_pixels = Some(ClientBufferPixels {
            width: 640,
            height: 480,
            scale: 1,
            pixels: [BACK[0], BACK[1], BACK[2], 255].repeat(640 * 480),
        });
        let mut socket = WaylandSocket::bind_with_output(&out).unwrap();
        let mut pixels = Vec::new();
        for _ in 0..200 {
            for source in SOURCE {
                for _ in 0..80 {
                    pixels.extend_from_slice(&[source[2], source[1], source[0], source[3]]);
                }
            }
        }
        let client =
            Actor::spawn_pixels(socket.socket_path(), wl_shm::Format::Argb8888, APP, pixels);
        client.wait(&mut socket, &mut s);
        let id = s.windows.values().find(|w| w.app_id == APP).unwrap().id;
        let ws = s.windows.get_mut(&id).unwrap();
        ws.geometry = Rect {
            x: 80,
            y: 100,
            width: 320,
            height: 200,
        };
        ws.chrome = false;
        ws.ssd_radius = 0;
        ws.map_anim_start = None;
        let seq = ws.client_seq;
        s.motion.active.clear();
        s.motion.ghosts.clear();
        s.retained.entering.clear();
        let mut committed = u32::MAX;
        for policy in [0., 0.25, 0.75, 1.] {
            std::fs::write(
                &path,
                format!("{{\"window_opacity_per_app\":{{\"{APP}\":{policy}}}}}"),
            )
            .unwrap();
            let config = load_desktop_settings();
            window_opacity::apply_rules(&mut s, &config.window_opacity_per_app);
            for wire in [u32::MAX / 2, 0, u32::MAX / 3, u32::MAX] {
                let before = check(&s, id, policy, committed);
                client.command(Op::Set(wire, false), &mut socket, &mut s);
                let pending = check(&s, id, policy, committed);
                assert!(
                    before == pending,
                    "an uncommitted multiplier cannot alter pixels"
                );
                client.command(Op::Commit, &mut socket, &mut s);
                let (frame, rendered) = check(&s, id, policy, wire);
                committed = wire;
                assert_eq!(
                    s.windows[&id].client_seq, seq,
                    "wire-only updates retain the buffer"
                );
                results.push(serde_json::json!({"scale":scale,"policy":policy,"wire":wire,"rendered_rgba":rendered,"expected_alpha":SOURCE.map(|p|(p[3] as f64*policy*wire as f64/u32::MAX as f64).round() as u8)}));
                if scale == 2. && policy == 0.75 && wire == u32::MAX / 2 {
                    if let Ok(dir) = std::env::var("BL547_PREMULTIPLIED_DIR") {
                        std::fs::create_dir_all(&dir).unwrap();
                        image::save_buffer(
                            std::path::Path::new(&dir).join("mixed-alpha-2x.png"),
                            &frame,
                            1280,
                            960,
                            image::ColorType::Rgba8,
                        )
                        .unwrap();
                    }
                }
            }
        }
        client.command(Op::Set(u32::MAX / 2, true), &mut socket, &mut s);
        check(&s, id, 1., u32::MAX / 2);
        client.command(Op::Destroy(false), &mut socket, &mut s);
        check(&s, id, 1., u32::MAX / 2);
        client.command(Op::Commit, &mut socket, &mut s);
        check(&s, id, 1., u32::MAX);
        client.command(Op::Stop, &mut socket, &mut s);
    }
    if let Ok(dir) = std::env::var("BL547_PREMULTIPLIED_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join("measurements.json"),
            serde_json::to_vec_pretty(&results).unwrap(),
        )
        .unwrap();
    }
}
