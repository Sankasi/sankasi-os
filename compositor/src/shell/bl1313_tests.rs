//! BL1313: full composed pixels at the first instant, never a timing-token proxy.
use super::*;

const POPUP: ShellSurfaceId = ShellSurfaceId(1313);
const RGB: [u8; 3] = [31, 197, 83];
const RECT: Rect = Rect {
    x: 400,
    y: 160,
    width: 240,
    height: 160,
};

fn preference(s: &mut CompositorState, theme: bool, on: bool) {
    if theme {
        s.active_theme.motion.reduce_motion = on;
    } else {
        s.display_modes.reduced_motion = on;
    }
}
fn frame(s: &CompositorState) -> Vec<u8> {
    crate::shell::capture_screenshot(s).unwrap()
}
fn same(actual: &[u8], expected: &[u8], context: &str) {
    assert_eq!(actual.len(), expected.len(), "{context}: frame byte length");
    let changed = actual.iter().zip(expected).filter(|(a, b)| a != b).count();
    assert_eq!(
        changed, 0,
        "{context}: changed channels in full composed frame"
    );
}
fn add(s: &mut CompositorState, effect: Effect) {
    layer(
        s,
        POPUP.0,
        ShellKind::ControlCentre,
        30,
        RECT,
        Some(Decl {
            enter: effect,
            exit: effect,
            enter_ms: 1000,
            exit_ms: 1000,
        }),
        RGB,
    );
    // Keep wall-clock render time from consuming a broken animation. The frame
    // is requested before the transition starts, so a fade cannot accidentally
    // finish while the test rasterizes its oracle.
    if let Some(p) = s.retained.entering.get_mut(&POPUP) {
        p.start = Instant::now() + Duration::from_secs(60);
    }
}
fn bounds(f: &[u8], w: u32) -> (u32, u32, u32, u32, usize) {
    let (mut x0, mut y0, mut x1, mut y1, mut count) = (u32::MAX, u32::MAX, 0, 0, 0);
    for (i, p) in f.chunks_exact(4).enumerate() {
        if p[..3] == RGB {
            let (x, y) = (i as u32 % w, i as u32 / w);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
            count += 1;
        }
    }
    (x0, y0, x1 + 1, y1 + 1, count)
}

#[test]
fn bl1313_all_retained_effects_render_first_frame_at_final_position_and_leave_no_ghost() {
    let _home = crate::home_guard();
    let mut results = Vec::new();
    for theme in [false, true] {
        for live in [false, true] {
            for scale in [1_u32, 2] {
                for effect in [
                    Effect::None,
                    Effect::Default,
                    Effect::Fade,
                    Effect::Rise,
                    Effect::Drop,
                    Effect::Scale,
                    Effect::QuickSettings,
                ] {
                    let mut s = state();
                    s.output.physical_size = (960 * scale, 540 * scale);
                    s.output.scale = scale as f64;
                    s.display_modes.reduced_transparency = true;
                    // Isolate ambient accessibility settings from the matrix.
                    s.active_theme.motion.reduce_motion = false;
                    s.display_modes.reduced_motion = false;
                    let empty = frame(&s);
                    if !live {
                        preference(&mut s, theme, true);
                    }
                    add(&mut s, effect);
                    if live {
                        // Warm a real partial/hidden frame before changing the preference.
                        if effect != Effect::None {
                            assert!(
                                frame(&s) != {
                                    let mut final_s = state();
                                    final_s.output = s.output.clone();
                                    final_s.display_modes.reduced_transparency = true;
                                    final_s.active_theme.motion.reduce_motion = false;
                                    final_s.retained.off = true;
                                    add(&mut final_s, effect);
                                    frame(&final_s)
                                },
                                "normal motion must differ from its final picture"
                            );
                        }
                        preference(&mut s, theme, true);
                    }
                    // Independent final image: normal client compositing with retained
                    // motion disabled, not the animation's sample/end-point helper.
                    let first = frame(&s);
                    let plays = std::mem::take(&mut s.retained.entering);
                    let final_frame = frame(&s);
                    same(&first,&final_frame,&format!("{effect:?}, theme={theme}, live={live}, scale={scale}: first frame must equal final composite"));
                    s.retained.entering = plays;
                    let actual = bounds(&first, 960 * scale);
                    let want = (
                        400 * scale,
                        160 * scale,
                        640 * scale,
                        320 * scale,
                        (240 * 160 * scale * scale) as usize,
                    );
                    assert_eq!(
                        actual, want,
                        "measure actual full-opacity popover bounds and area"
                    );
                    if !live {
                        for p in s.retained.entering.values() {
                            assert_eq!(p.ms, 0, "client 1000 ms cannot override accessibility");
                        }
                    }
                    // Submit a new client buffer while opening: it too must appear
                    // immediately, so a retained snapshot cannot obscure live content.
                    let mut cb = buffer(RECT, RGB);
                    cb.pixels[0..4].copy_from_slice(&[12, 34, 56, 255]);
                    crate::layer_shell::set_layer_buffer(&mut s, POPUP, cb);
                    let changed = frame(&s);
                    assert_eq!(
                        px(&changed, 960 * scale, 400 * scale, 160 * scale),
                        [12, 34, 56]
                    );
                    // Remove before tick, which is how a fast open/close can arrive.
                    crate::layer_shell::remove_layer_surface(&mut s, POPUP);
                    for p in &mut s.retained.exiting {
                        assert_eq!(p.ms, 0);
                        p.start = Instant::now() + Duration::from_secs(60);
                    }
                    same(
                        &frame(&s),
                        &empty,
                        &format!("{effect:?}: instant close cannot leave a ghost"),
                    );
                    assert!(!tick(&mut s), "no animation may keep requesting frames");
                    preference(&mut s, theme, false);
                    same(
                        &frame(&s),
                        &empty,
                        "disabling preference cannot replay a dismissed popup",
                    );
                    results.push(serde_json::json!({"theme_preference":theme,"live_toggle":live,"scale":scale,"effect":format!("{effect:?}"),"bounds":[actual.0,actual.1,actual.2,actual.3],"opaque_pixels":actual.4}));
                    if effect == Effect::Scale && theme && live && scale == 2 {
                        if let Ok(dir) = std::env::var("BL1313_RENDER_DIR") {
                            std::fs::create_dir_all(&dir).unwrap();
                            for (name, pixels) in [
                                ("first", &first),
                                ("final", &final_frame),
                                ("dismissed", &empty),
                            ] {
                                image::save_buffer(
                                    std::path::Path::new(&dir)
                                        .join(format!("popover-{name}-2x.png")),
                                    pixels,
                                    1920,
                                    1080,
                                    image::ColorType::Rgba8,
                                )
                                .unwrap();
                            }
                        }
                    }
                }
            }
        }
    }
    if let Ok(dir) = std::env::var("BL1313_RENDER_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join("measurements.json"),
            serde_json::to_vec_pretty(&results).unwrap(),
        )
        .unwrap();
    }
}
