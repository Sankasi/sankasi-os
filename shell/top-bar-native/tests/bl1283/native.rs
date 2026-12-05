//! Real bar process -> Wayland SHM -> CPU/EGL border preservation.
use super::*;
use sankasi_compositor::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};

fn pixel(p: &ClientBufferPixels, x: u32, y: u32) -> [u8; 4] {
    p.pixels[((y * p.width + x) * 4) as usize..((y * p.width + x) * 4 + 4) as usize]
        .try_into()
        .unwrap()
}
fn frames(live: &Live, gpu: &mut GpuCompositor) -> [Vec<u8>; 2] {
    let cpu = capture_screenshot(&live.state).unwrap();
    gpu.frame(&live.state, true, 0).unwrap();
    [cpu, gpu.read_offscreen().unwrap()]
}
#[test]
fn bl1283_real_status_popover_borders_survive_cpu_and_egl_composition() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    for dark in [true, false] {
        for scale in [1, 2] {
            let mut live = Live::scaled(dark, scale as f64, true);
            live.wait(|l| {
                l.state
                    .shell_surfaces
                    .values()
                    .any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            });
            let bar = live
                .state
                .shell_surfaces
                .values()
                .find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
                .unwrap()
                .id;
            let (w, h) = (W * scale, H * scale);
            let ctx = GlContext::new(None).expect("BL1283 requires real headless EGL");
            let target = OffscreenTarget::new(&ctx.gl, w, h).unwrap();
            let mut gpu = GpuCompositor::new(ctx, Target::Offscreen(target), (w, h), true).unwrap();
            let theme = if dark {
                sankasi_ui::theme::Theme::dark()
            } else {
                sankasi_ui::theme::Theme::light()
            };
            // the inset 1 px edge_definition ring (depth-text-glass.md section 3): the text colour at the material alpha
            let a = sankasi_ui::theme::tokens()["material"]["popover"]["edge_definition"]
                [if dark { "dark" } else { "light" }]
            .as_f64()
            .unwrap();
            let body_a = (sankasi_ui::theme::tokens()["material"]["popover"]["tint_alpha"]
                [if dark { "dark" } else { "light" }]
            .as_f64()
            .unwrap()
                * 255.0)
                .round() as u8;
            for (trigger, namespace) in [
                ("network", "sankasi-wifi-menu"),
                ("Volume", "sankasi-volume-menu"),
                ("Power", "sankasi-battery-menu"),
            ] {
                live.click(bar, trigger);
                live.wait(|l| {
                    l.surface(namespace)
                        .and_then(|id| l.state.shell_surfaces[&id].client_pixels.as_ref())
                        .is_some_and(|p| pixel(p, 8 * scale, 8 * scale)[3] == body_a)
                });
                let id = live.surface(namespace).unwrap();
                let rect = live.state.shell_surfaces[&id].geometry;
                let original = live.state.shell_surfaces[&id]
                    .client_pixels
                    .clone()
                    .unwrap();
                assert_eq!(
                    original.width,
                    rect.width * scale,
                    "actual SHM pixels match the menu geometry at this output scale"
                );
                let middle = original.height / 2;
                let body = pixel(&original, 8 * scale, middle);
                let edge = pixel(&original, scale, middle);
                let border = theme.fg;
                for c in 0..4 {
                    let ink = if c == 3 { 255.0 } else { border[c] as f64 };
                    let want = (ink * a + body[c] as f64 * (1.0 - a)).round() as u8;
                    assert!(edge[c].abs_diff(want)<=2,"actual process SHM border token channel {c}: {namespace} {edge:?} expected {want}");
                }
                let actual = frames(&live, &mut gpu);
                // Counterfactual: remove only the outer one logical pixel in
                // all four straight edge regions. All other client pixels stay real.
                let mut without = original.clone();
                for y in 12 * scale..original.height - 12 * scale {
                    let fill = pixel(&original, 8 * scale, y);
                    for d in scale..2 * scale {
                        for x in [d, original.width - 1 - d] {
                            let at = ((y * original.width + x) * 4) as usize;
                            without.pixels[at..at + 4].copy_from_slice(&fill);
                        }
                    }
                }
                for x in 12 * scale..original.width - 12 * scale {
                    for d in scale..2 * scale {
                        for (y, source_y) in [
                            (d, 8 * scale),
                            (original.height - 1 - d, original.height - 8 * scale),
                        ] {
                            let fill = pixel(&original, x, source_y);
                            let at = ((y * original.width + x) * 4) as usize;
                            without.pixels[at..at + 4].copy_from_slice(&fill);
                        }
                    }
                }
                sankasi_compositor::layer_shell::set_layer_buffer(&mut live.state, id, without);
                let removed = frames(&live, &mut gpu);
                for renderer in 0..2 {
                    let mut count = 0;
                    let mut max_delta = 0u8;
                    let mut side_counts = [0usize; 4];
                    for side in 0..4 {
                        let along = if side < 2 {
                            original.height
                        } else {
                            original.width
                        };
                        for n in 16 * scale..along - 16 * scale {
                            for d in scale..2 * scale {
                                let (x, y) = match side {
                                    0 => (d, n),
                                    1 => (original.width - 1 - d, n),
                                    2 => (n, d),
                                    _ => (n, original.height - 1 - d),
                                };
                                let px = rect.x as u32 * scale + x;
                                let py = rect.y as u32 * scale + y;
                                let at = ((py * w + px) * 4) as usize;
                                let delta = (0..3)
                                    .map(|c| {
                                        actual[renderer][at + c].abs_diff(removed[renderer][at + c])
                                    })
                                    .max()
                                    .unwrap();
                                max_delta = max_delta.max(delta);
                                side_counts[side] += usize::from(delta > 0);
                            }
                        }
                        let candidates = (along - 32 * scale) * scale;
                        assert!(side_counts[side]*10>=candidates as usize*9,
                            "real border must survive on each side: {namespace} side={side} dark={dark} scale={scale} renderer={renderer} counts={side_counts:?}");
                        count += side_counts[side];
                    }
                    println!("BL1283 composed menu={namespace} dark={dark} scale={scale} renderer={renderer} changed={count} max_delta={max_delta}");
                    if let Some(dir) = std::env::var_os("SANKASI_BL1283_EVIDENCE") {
                        std::fs::create_dir_all(&dir).unwrap();
                        let mut crop = Vec::new();
                        for y in rect.y as u32 * scale..(rect.y as u32 + rect.height) * scale {
                            let at = ((y * w + rect.x as u32 * scale) * 4) as usize;
                            crop.extend_from_slice(
                                &actual[renderer]
                                    [at..at + rect.width as usize * scale as usize * 4],
                            );
                        }
                        let path = std::path::PathBuf::from(dir).join(format!(
                            "composed-{namespace}-{}-{scale}x-{renderer}.png",
                            if dark { "dark" } else { "light" }
                        ));
                        let file = std::fs::File::create(path).unwrap();
                        let mut e =
                            png::Encoder::new(file, rect.width * scale, rect.height * scale);
                        e.set_color(png::ColorType::Rgba);
                        e.set_depth(png::BitDepth::Eight);
                        e.write_header().unwrap().write_image_data(&crop).unwrap();
                    }
                }
                sankasi_compositor::layer_shell::set_layer_buffer(&mut live.state, id, original);
                let restored = frames(&live, &mut gpu);
                for renderer in 0..2 {
                    assert!(restored[renderer]==actual[renderer],"restoring the actual client border must repaint identically through a warm cache");
                }
                live.click(bar, trigger);
                live.wait(|l| l.surface(namespace).is_none());
            }
        }
    }
}
