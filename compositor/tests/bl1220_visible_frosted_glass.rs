//! BL1220: real layer-shell/xdg clients through the live CPU and Mesa GPU
//! composers. Broad wallpaper bands must transmit, fine stripes must blur,
//! and committed Inter glyphs must remain sharp above the material.
#![cfg(feature = "wayland")]

use ab_glyph::{point, Font, FontArc, ScaleFont};
use sankasi_compositor::{
    gpu::{GlContext, GpuCompositor, OffscreenTarget, Target},
    shell,
    state::{CompositorState, OutputConfig, Rect},
    wayland_socket::WaylandSocket,
    windows,
};
use std::{
    collections::HashMap,
    os::fd::AsFd,
    time::{Duration, Instant},
};
use wayland_client::{
    delegate_noop,
    protocol::{wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface},
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as layer, zwlr_layer_surface_v1 as layer_surface,
};

const W: u32 = 960;
const H: u32 = 640;

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer: Option<layer::ZwlrLayerShellV1>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured: HashMap<u32, (u32, u32)>,
}
impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(
        s: &mut Self,
        r: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = e
        {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, q, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                "zwlr_layer_shell_v1" => s.layer = Some(r.bind(name, 4, q, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, q, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<layer_surface::ZwlrLayerSurfaceV1, u32> for Client {
    fn event(
        s: &mut Self,
        p: &layer_surface::ZwlrLayerSurfaceV1,
        e: layer_surface::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let layer_surface::Event::Configure {
            serial,
            width,
            height,
        } = e
        {
            p.ack_configure(serial);
            s.configured.insert(*id, (width, height));
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, u32> for Client {
    fn event(
        s: &mut Self,
        p: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            p.ack_configure(serial);
            s.configured.insert(*id, (120, 80));
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
    fn event(
        _: &mut Self,
        p: &xdg_wm_base::XdgWmBase,
        e: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            p.pong(serial);
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore layer::ZwlrLayerShellV1);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);

fn pump(
    conn: &Connection,
    q: &mut wayland_client::EventQueue<Client>,
    c: &mut Client,
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    done: impl Fn(&Client, &CompositorState) -> bool,
) {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        conn.flush().unwrap();
        sock.poll_clients(state).unwrap();
        if let Some(guard) = q.prepare_read() {
            let _ = guard.read();
        }
        q.dispatch_pending(c).unwrap();
        if done(c, state) {
            return;
        }
        assert!(
            Instant::now() < end,
            "Wayland client did not reach the requested mapped state"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn attach(
    c: &Client,
    q: &QueueHandle<Client>,
    surface: &wl_surface::WlSurface,
    w: u32,
    h: u32,
    rgba: &[u8],
) -> (wl_buffer::WlBuffer, std::fs::File) {
    let mut bgra = rgba.to_vec();
    for p in bgra.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    let mut file = tempfile::tempfile().unwrap();
    std::io::Write::write_all(&mut file, &bgra).unwrap();
    let pool = c
        .shm
        .as_ref()
        .unwrap()
        .create_pool(file.as_fd(), bgra.len() as i32, q, ());
    let buffer = pool.create_buffer(
        0,
        w as i32,
        h as i32,
        (w * 4) as i32,
        wl_shm::Format::Argb8888,
        q,
        (),
    );
    surface.attach(Some(&buffer), 0, 0);
    surface.damage_buffer(0, 0, w as i32, h as i32);
    surface.commit();
    pool.destroy();
    (buffer, file)
}

fn wallpaper() -> Vec<u8> {
    let mut px = Vec::new();
    for _ in 0..H {
        for x in 0..W {
            let base = if x < W / 2 { 64i32 } else { 224 };
            let stripe = if (x / 4) % 2 == 0 { -24 } else { 24 };
            let v = (base + stripe) as u8;
            px.extend_from_slice(&[v, v, v, 255]);
        }
    }
    px
}
fn colour(value: &str) -> [u8; 3] {
    let h = value.trim_start_matches('#');
    std::array::from_fn(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap())
}
fn labelled_glass(
    w: u32,
    h: u32,
    tint: [u8; 3],
    alpha: f32,
    fg: [u8; 3],
) -> (Vec<u8>, Vec<(u32, u32)>) {
    let a = (255.0 * alpha).round() as u8;
    let mut px = [
        (tint[0] as u32 * a as u32 / 255) as u8,
        (tint[1] as u32 * a as u32 / 255) as u8,
        (tint[2] as u32 * a as u32 / 255) as u8,
        a,
    ]
    .repeat((w * h) as usize);
    let font = FontArc::try_from_slice(include_bytes!(
        "../../crates/sankasi-toolkit/fonts/Inter-SemiBold.ttf"
    ))
    .unwrap();
    let scaled = font.as_scaled(18.0);
    let mut pen = 20.0;
    let mut solid = Vec::new();
    for ch in "Frost".chars() {
        let id = scaled.glyph_id(ch);
        let glyph = id.with_scale_and_position(18.0, point(pen, 22.0));
        pen += scaled.h_advance(id);
        if let Some(outline) = font.outline_glyph(glyph) {
            let b = outline.px_bounds();
            outline.draw(|x, y, cov| {
                // Overlapping font contours can accumulate coverage above one.
                // The SHM fixture must contain valid premultiplied colours.
                let cov = cov.clamp(0.0, 1.0);
                let (x, y) = (b.min.x as i32 + x as i32, b.min.y as i32 + y as i32);
                if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
                    return;
                }
                let i = ((y as u32 * w + x as u32) * 4) as usize;
                for c in 0..3 {
                    px[i + c] = (fg[c] as f32 * cov + px[i + c] as f32 * (1.0 - cov)).round() as u8;
                }
                px[i + 3] = (255.0 * cov + px[i + 3] as f32 * (1.0 - cov)).round() as u8;
                if cov >= 0.999 {
                    solid.push((x as u32, y as u32));
                }
            });
        }
    }
    assert!(
        solid.len() >= 20,
        "fixture must contain opaque Inter glyph interiors"
    );
    for &(x, y) in &solid {
        let i = ((y * w + x) * 4) as usize;
        assert_eq!(
            &px[i..i + 3],
            &fg,
            "fixture glyph must retain foreground colour at ({x},{y})"
        );
    }
    (px, solid)
}
fn mean(px: &[u8], r: Rect) -> f32 {
    let mut sum = 0u64;
    for y in r.y as u32..r.y as u32 + r.height {
        for x in r.x as u32..r.x as u32 + r.width {
            sum += px[((y * W + x) * 4) as usize] as u64;
        }
    }
    sum as f32 / (r.width * r.height) as f32
}
fn transmission(px: &[u8], left: Rect, right: Rect, name: &str) {
    let delta = mean(px, right) - mean(px, left);
    eprintln!("{name}: wallpaper transmission delta={delta:.2}");
    assert!(
        delta >= 8.0,
        "{name}: broad wallpaper variation must remain visible, delta={delta:.2}"
    );
}
fn fine_detail_blurred(px: &[u8], x: u32, y: u32, name: &str) {
    let step = (x..x + 48)
        .map(|x| px[((y * W + x) * 4) as usize].abs_diff(px[((y * W + x + 1) * 4) as usize]))
        .max()
        .unwrap();
    assert!(
        // the glass materials carry a static grain of about 3 levels peak (depth-text-glass.md 4.2): neighbouring pixels differ by it
        step <= 6,
        "{name}: fine wallpaper stripes must be blurred, max step={step}"
    );
}
fn text_contrast(frame: &[u8], foreground: [u8; 3], at: (u32, u32), name: &str) {
    let luminance = |rgb: &[u8]| -> f32 {
        let linear = |v: u8| {
            let c = v as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2])
    };
    let i = ((at.1 * W + at.0) * 4) as usize;
    let (a, b) = (luminance(&foreground), luminance(&frame[i..i + 3]));
    let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
    assert!(
        ratio >= 4.5, // the WCAG AA value (depth-text-glass.md 4.3); 7:1 before the lower tints
        "{name}: foreground contrast must remain at least 4.5:1, got {ratio:.2}"
    );
}

fn opaque_text(px: &[u8], origin: (u32, u32), solid: &[(u32, u32)], fg: [u8; 3], name: &str) {
    for &(x, y) in solid {
        let i = (((origin.1 + y) * W + origin.0 + x) * 4) as usize;
        assert_eq!(
            &px[i..i + 3],
            &fg,
            "{name}: opaque foreground glyph at ({x},{y}) must stay sharp"
        );
    }
}

#[test]
#[serial_test::serial(gpu)]
fn bl1220_real_clients_keep_visible_frost_and_sharp_text_on_cpu_and_gpu() {
    let runtime = tempfile::tempdir().unwrap();
    let previous_runtime = std::env::var_os("XDG_RUNTIME_DIR");
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    for dark in [true, false] {
        let out = OutputConfig {
            name: "BL1220".into(),
            physical_size: (W, H),
            scale: 1.0,
            refresh_hz: 60,
            transform: sankasi_compositor::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(out.clone());
        let tokens = sankasi_ui::theme::tokens();
        let base = &tokens["theme"][if dark {
            "obsidian-black"
        } else {
            "sankasi-silver"
        }]["base"];
        state.windows_dark = dark;
        state.active_theme.variant = if dark { "dark" } else { "light" }.into();
        state.active_theme.colours.surface = base["window"].as_str().unwrap().into();
        state.active_theme.colours.on_surface = base["text_primary"].as_str().unwrap().into();
        state.display_modes.reduced_motion = true;
        state.cursor_position = (-100.0, -100.0);
        let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
        sock.shell_filter_off_for_tests();
        let stream = std::os::unix::net::UnixStream::connect(sock.socket_path()).unwrap();
        stream.set_nonblocking(true).unwrap();
        let conn = Connection::from_socket(stream).unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = Client::default();
        pump(&conn, &mut q, &mut c, &mut sock, &mut state, |c, _| {
            c.compositor.is_some() && c.shm.is_some() && c.layer.is_some() && c.wm.is_some()
        });
        let mut layers = Vec::new();
        let mut buffers = Vec::new();
        let fg = colour(base["text_primary"].as_str().unwrap());
        let mode = if dark { "dark" } else { "light" };
        let (bar, bar_text) = labelled_glass(
            W,
            28,
            colour(base["titlebar"].as_str().unwrap()),
            tokens["material"]["bar"]["tint_alpha"][mode]
                .as_f64()
                .unwrap() as f32,
            fg,
        );
        let (popover, popover_text) = labelled_glass(
            320,
            160,
            colour(base["menu"].as_str().unwrap()),
            tokens["material"]["popover"]["tint_alpha"][mode]
                .as_f64()
                .unwrap() as f32,
            fg,
        );
        for (id, ns, level, size, offset, pixels) in [
            (
                0u32,
                "sankasi-wallpaper",
                layer::Layer::Background,
                (W, H),
                (0, 0),
                wallpaper(),
            ),
            (
                1,
                "sankasi-top-bar",
                layer::Layer::Top,
                (W, 28),
                (0, 0),
                bar,
            ),
            (
                2,
                "sankasi-volume",
                layer::Layer::Overlay,
                (320, 160),
                (320, 64),
                popover,
            ),
        ] {
            let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
            let role = c.layer.as_ref().unwrap().get_layer_surface(
                &surface,
                None,
                level,
                ns.into(),
                &qh,
                id,
            );
            let mut anchors = layer_surface::Anchor::Top | layer_surface::Anchor::Left;
            if id < 2 {
                anchors |= layer_surface::Anchor::Right;
            }
            if id == 0 {
                anchors |= layer_surface::Anchor::Bottom;
            }
            role.set_anchor(anchors);
            role.set_size(size.0, size.1);
            role.set_margin(offset.1, 0, 0, offset.0);
            role.set_exclusive_zone(-1);
            surface.commit();
            pump(&conn, &mut q, &mut c, &mut sock, &mut state, |c, _| {
                c.configured.contains_key(&id)
            });
            assert_eq!(c.configured[&id], size);
            buffers.push(attach(&c, &qh, &surface, size.0, size.1, &pixels));
            layers.push((surface, role));
        }
        pump(&conn, &mut q, &mut c, &mut sock, &mut state, |_, s| {
            s.shell_surfaces
                .values()
                .filter(|s| s.client_pixels.is_some())
                .count()
                == 3
        });
        let gl = GlContext::new(None).expect("BL1220 requires Mesa surfaceless EGL on the build host");
        let target = OffscreenTarget::new(&gl.gl, W, H).unwrap();
        let mut gpu = GpuCompositor::new(gl, Target::Offscreen(target), (W, H), true).unwrap();
        gpu.frame(&state, true, 0).unwrap();
        assert!(
            gpu.layered_frames > 0,
            "GPU evidence must use layered GL composition"
        );
        let cpu = shell::capture_screenshot(&state).unwrap();
        let rendered_gpu = gpu.read_offscreen().unwrap();
        let evidence = std::path::Path::new("/tmp/pc1-cx2-bl1220");
        std::fs::create_dir_all(evidence).unwrap();
        for (name, frame) in [("cpu", &cpu), ("gpu", &rendered_gpu)] {
            image::save_buffer(
                evidence.join(format!("{mode}-{name}.png")),
                frame,
                W,
                H,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
        for (backend, frame) in [("CPU", &cpu), ("GPU", &rendered_gpu)] {
            transmission(
                frame,
                Rect {
                    x: 240,
                    y: 10,
                    width: 48,
                    height: 8,
                },
                Rect {
                    x: 704,
                    y: 10,
                    width: 48,
                    height: 8,
                },
                &format!("{backend} {mode} bar"),
            );
            transmission(
                frame,
                Rect {
                    x: 352,
                    y: 150,
                    width: 40,
                    height: 16,
                },
                Rect {
                    x: 568,
                    y: 150,
                    width: 40,
                    height: 16,
                },
                &format!("{backend} {mode} popover"),
            );
            fine_detail_blurred(frame, 192, 14, &format!("{backend} bar"));
            fine_detail_blurred(frame, 352, 170, &format!("{backend} popover"));
            opaque_text(frame, (0, 0), &bar_text, fg, &format!("{backend} bar"));
            for at in [(240, 14), (720, 14), (360, 164), (600, 164)] {
                text_contrast(frame, fg, at, &format!("{backend} {mode} chrome"));
            }
            opaque_text(
                frame,
                (320, 64),
                &popover_text,
                fg,
                &format!("{backend} popover"),
            );
        }
        // Two real xdg clients, minimized via their protocol requests, populate
        // the switcher without covering the wallpaper being measured.
        let mut windows = Vec::new();
        for id in 3..5u32 {
            let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
            let xdg = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, id);
            let top = xdg.get_toplevel(&qh, ());
            top.set_app_id(format!("bl1220-{id}"));
            top.set_title("Frosted text".into());
            surface.commit();
            pump(&conn, &mut q, &mut c, &mut sock, &mut state, |c, _| {
                c.configured.contains_key(&id)
            });
            buffers.push(attach(
                &c,
                &qh,
                &surface,
                120,
                80,
                &[32, 64, 96, 255].repeat(120 * 80),
            ));
            windows.push((surface, xdg, top));
        }
        pump(&conn, &mut q, &mut c, &mut sock, &mut state, |_, s| {
            s.windows.len() == 2 && s.windows.values().all(|w| w.client_pixels.is_some())
        });
        for (_, _, top) in &windows {
            top.set_minimized();
        }
        layers[2].1.destroy();
        pump(&conn, &mut q, &mut c, &mut sock, &mut state, |_, s| {
            s.windows.values().all(|w| w.minimized) && s.shell_surfaces.len() == 2
        });
        state.motion.active.clear();
        windows::switcher_step(&mut state, false, false);
        let sw = state.switcher.as_ref().unwrap();
        let (panel, cards, _) = shell::switcher::layout(sw.order.len(), sw.index, W, H);
        let cpu = shell::capture_screenshot(&state).unwrap();
        gpu.frame(&state, true, 0).unwrap();
        let rendered_gpu = gpu.read_offscreen().unwrap();
        for (name, frame) in [("cpu", &cpu), ("gpu", &rendered_gpu)] {
            image::save_buffer(
                evidence.join(format!("{mode}-switcher-{name}.png")),
                frame,
                W,
                H,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
        for (backend, frame) in [("CPU", &cpu), ("GPU", &rendered_gpu)] {
            let y = panel.y + panel.height as i32 - 6;
            transmission(
                frame,
                Rect {
                    x: panel.x + 32,
                    y,
                    width: 40,
                    height: 1,
                },
                Rect {
                    x: panel.x + panel.width as i32 - 72,
                    y,
                    width: 40,
                    height: 1,
                },
                &format!("{backend} {mode} switcher"),
            );
            fine_detail_blurred(
                frame,
                (panel.x + 32) as u32,
                y as u32,
                &format!("{backend} switcher"),
            );
            let card = cards[0];
            let mut edge = 0;
            for y in card.y + card.height as i32 - 46..card.y + card.height as i32 - 8 {
                for x in card.x + 55..card.x + card.width as i32 - 20 {
                    let i = ((y as u32 * W + x as u32) * 4) as usize;
                    edge = edge.max(frame[i].abs_diff(frame[i + 4]));
                }
            }
            assert!(
                edge > 40,
                "{backend}: switcher title glyph edges must stay sharp, edge={edge}"
            );
        }
        drop((gpu, windows, layers, buffers, conn, sock));
    }
    if let Some(value) = previous_runtime {
        std::env::set_var("XDG_RUNTIME_DIR", value);
    } else {
        std::env::remove_var("XDG_RUNTIME_DIR");
    }
}
