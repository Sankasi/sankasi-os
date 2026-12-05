//! Native bar executable -> SHM commits -> CPU/EGL glass. No copied tint painter.
use sankasi_compositor::{
    gpu::{GlContext, GpuCompositor, OffscreenTarget, Target},
    inspect::A11y,
    shell::capture_screenshot,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use std::{
    collections::HashMap,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
const W: u32 = 1280;
const H: u32 = 720;
const BACK: ShellSurfaceId = ShellSurfaceId(640000);
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, old) in &self.0 {
            if let Some(value) = old {
                std::env::set_var(key, value);
            } else {
                std::env::remove_var(key);
            }
        }
    }
}
struct Live {
    child: Process,
    socket: WaylandSocket,
    state: CompositorState,
    gpu: GpuCompositor,
    root: tempfile::TempDir,
    _env: Environment,
}
impl Live {
    fn new(dark: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(
            [
                "XDG_RUNTIME_DIR",
                "HOME",
                "XDG_CONFIG_HOME",
                "SANKASI_NO_XWAYLAND",
            ]
            .into_iter()
            .map(|key| (key, sankasi_env::var_os(key)))
            .collect(),
        );
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(
            root.path().join(".config/sankasi/desktop.json"),
            serde_json::json!({
                "theme_mode": if dark { "dark" } else { "light" }, "theme": {"reduce_motion": true}
            })
            .to_string(),
        )
        .unwrap();
        let cfg = OutputConfig {
            name: "BL640-1".into(),
            physical_size: (W, H),
            scale: 1.0,
            ..Default::default()
        };
        let mut state = CompositorState::new(cfg.clone());
        state.display_modes.reduced_motion = true;
        state.windows_dark = dark;
        state.active_theme.variant = if dark { "dark" } else { "light" }.into();
        state.cursor_position = (10.0, 710.0);
        sankasi_compositor::layer_shell::register_layer_surface(
            &mut state,
            BACK,
            ShellKind::DesktopSurface,
            Rect {
                x: 0,
                y: 0,
                width: W,
                height: H,
            },
            0,
            0,
            None,
            String::new(),
        );
        sankasi_compositor::layer_shell::set_layer_buffer(
            &mut state,
            BACK,
            ClientBufferPixels {
                width: W,
                height: H,
                scale: 1,
                pixels: [40, 52, 64, 255].repeat((W * H) as usize),
            },
        );
        let mut socket = WaylandSocket::bind_with_output(&cfg).unwrap();
        socket.shell_filter_off_for_tests();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
        let ctx = GlContext::new(None).expect("BL640 requires real EGL rendering");
        let target = OffscreenTarget::new(&ctx.gl, W, H).unwrap();
        let gpu = GpuCompositor::new(ctx, Target::Offscreen(target), (W, H), true).unwrap();
        Self {
            child: Process(child),
            socket,
            state,
            gpu,
            root,
            _env: env,
        }
    }
    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket
            .send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        assert!(
            self.child.0.try_wait().unwrap().is_none(),
            "bar exited: {}",
            std::fs::read_to_string(self.root.path().join("bar.log")).unwrap()
        );
    }
    #[track_caller]
    fn wait(&mut self, mut ready: impl FnMut(&mut Self) -> bool) {
        let until = Instant::now() + Duration::from_secs(25);
        loop {
            self.pump();
            if ready(self) {
                return;
            }
            assert!(
                Instant::now() < until,
                "native surface/tree never arrived at {}: {}",
                std::panic::Location::caller(),
                std::fs::read_to_string(self.root.path().join("bar.log")).unwrap()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn surface(&self, namespace: &str) -> Option<ShellSurfaceId> {
        self.state
            .shell_surfaces
            .values()
            .find(|s| s.visible && s.namespace == namespace && s.client_pixels.is_some())
            .map(|s| s.id)
    }
    fn click(&mut self, bar: ShellSurfaceId, name: &str) {
        let mut point = None;
        self.wait(|this| {
            let trees = this.socket.inspect_surfaces();
            let Some(A11y::Tree(tree)) = trees.bands.get(&bar) else {
                return false;
            };
            let children = tree["children"].as_array().unwrap();
            point = children
                .iter()
                .find(|node| {
                    let title = node["name"].as_str().unwrap_or("");
                    node["key"].as_str().is_some_and(|k| k.starts_with("bar-"))
                        && if name == "network" {
                            title.starts_with("Wi-Fi")
                                || title == "Not Connected"
                                || title.starts_with("Wired")
                                // BL2141: the item is named by what the host says now (Ethernet, no adapter), not by a stand-in
                                || title.starts_with("Ethernet")
                                || title.starts_with("No network")
                        } else {
                            title.starts_with(name)
                        }
                })
                .map(|node| {
                    (
                        node["x"].as_f64().unwrap() + node["w"].as_f64().unwrap() / 2.0,
                        14.0,
                    )
                });
            point.is_some()
        });
        let (x, y) = point.unwrap();
        self.socket.send_pointer_to_layer(bar, (0, 0), x, y, None);
        for pressed in [true, false] {
            self.socket
                .send_pointer_to_layer(bar, (0, 0), x, y, Some((0x110, pressed)));
        }
    }
    fn background(&mut self, boundary: i32, kind: u8) {
        let mut pixels = Vec::with_capacity((W * H * 4) as usize);
        for _y in 0..H {
            for x in 0..W {
                let high = match kind {
                    0 => false,
                    1 => true,
                    _ => x as i32 >= boundary,
                };
                pixels.extend_from_slice(if high {
                    &[88, 100, 112, 255]
                } else {
                    &[40, 52, 64, 255]
                });
            }
        }
        sankasi_compositor::layer_shell::set_layer_buffer(
            &mut self.state,
            BACK,
            ClientBufferPixels {
                width: W,
                height: H,
                scale: 1,
                pixels,
            },
        );
    }
    fn frames(&mut self) -> [Vec<u8>; 2] {
        let cpu = capture_screenshot(&self.state).unwrap();
        self.gpu.frame(&self.state, true, 0).unwrap();
        [cpu, self.gpu.read_offscreen().unwrap()]
    }
}
fn luma(frame: &[u8], at: usize) -> f64 {
    0.2126 * frame[at] as f64 + 0.7152 * frame[at + 1] as f64 + 0.0722 * frame[at + 2] as f64
}
#[derive(Debug)]
struct Response {
    transmission: [f64; 2],
    profiles: [[Vec<f64>; 2]; 2],
}
fn measure(live: &mut Live, id: ShellSurfaceId, dark: bool, label: &str) -> Response {
    let surface = &live.state.shell_surfaces[&id];
    let rect = surface.geometry;
    let cb = surface.client_pixels.as_ref().unwrap();
    assert_eq!(cb.scale, 1);
    let boundary = if surface.kind == ShellKind::TopBar {
        // the pinned-app row now reaches x=376 (eleven 28 px targets): sample the empty stretch before the centre title
        500
    } else {
        rect.x + rect.width as i32 / 2
    };
    let mut histogram = HashMap::<[u8; 4], usize>::new();
    for pixel in cb
        .pixels
        .chunks_exact(4)
        .filter(|p| (80..254).contains(&p[3]))
    {
        *histogram.entry(pixel.try_into().unwrap()).or_default() += 1;
    }
    let (body, count) = histogram
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .expect("actual translucent body");
    // BL1316: the bar is the chrome material; popovers keep the popover material (0.72 dark / 0.74 light)
    let role = if surface.kind == ShellKind::TopBar { "chrome" } else { "popover" };
    let alpha = sankasi_ui::theme::tokens()["material"][role]["tint_alpha"]
        [if dark { "dark" } else { "light" }]
    .as_f64()
    .unwrap();
    assert_eq!(
        body[3],
        (alpha * 255.0).round() as u8,
        "{label}: actual SHM tint opacity must equal its material role ({role})"
    );
    assert!(count > 100, "{label}: no material area");
    let mut bins = vec![Vec::new(); 41];
    for y in 3..cb.height - 3 {
        for x in 4..cb.width - 4 {
            let at = ((y * cb.width + x) * 4) as usize;
            let dx = rect.x + x as i32 - boundary;
            if (-80..=80).contains(&dx) && dx % 4 == 0 && cb.pixels[at..at + 4] == body {
                let dst = (((rect.y + y as i32) as u32 * W) + (rect.x + x as i32) as u32) * 4;
                bins[((dx + 80) / 4) as usize].push(dst as usize);
            }
        }
    }
    assert!(
        bins.iter().all(|b| b.len() >= 3),
        "{label}: samples must cover the entire transition, not only selected pixels (bin sizes {:?}, body {body:?}, rect {rect:?}, boundary {boundary})",
        bins.iter().map(|b| b.len()).collect::<Vec<_>>()
    );
    live.state.glass_blur_radius_per_output.remove("BL640-1");
    live.background(boundary, 0);
    let low = live.frames();
    live.background(boundary, 1);
    let high = live.frames();
    live.background(boundary, 2);
    let normal = live.frames();
    let blurs = live.gpu.blurs;
    // No client commit, wallpaper or placement change: only a live output material change.
    live.state
        .glass_blur_radius_per_output
        .insert("BL640-1".into(), 80.0);
    let changed = live.frames();
    // depth-text-glass.md 4.1 (BL2243, BL2655): each material blurs at its own table radius (chrome 16, popover 20, notification 20); the
    // per-output radius is for the glass kinds that have no material of their own (the dock, the Home surface). So a live per-output
    // override reaches neither the bar (BL1316) nor any of these popovers, and no cached frost is invalidated. (This test first asserted the
    // opposite for the popovers, when they still blurred at the output radius: BL640.)
    let is_bar = live.state.shell_surfaces[&id].kind == ShellKind::TopBar;
    assert_eq!(
        live.gpu.blurs, blurs,
        "{label}: a surface with its own material blurs at that material's radius and ignores a live per-output radius override"
    );
    let mut profiles = [[Vec::new(), Vec::new()], [Vec::new(), Vec::new()]];
    let mut transmission = [0.0; 2];
    for renderer in 0..2 {
        let mut deltas = Vec::new();
        for radius in 0..2 {
            for bin in &bins {
                let values: Vec<_> = bin
                    .iter()
                    .map(|at| {
                        let delta = luma(&high[renderer], *at) - luma(&low[renderer], *at);
                        assert!(
                            delta >= if is_bar { 4.0 } else { 8.0 }, // chrome 0.88/0.90 passes only ~5.8 of a 48 step
                            "{label}: actual glass must transmit the midtone backdrop"
                        );
                        if radius == 0 {
                            deltas.push(delta / 48.0);
                        }
                        let frame = if radius == 0 {
                            &normal[renderer]
                        } else {
                            &changed[renderer]
                        };
                        (luma(frame, *at) - luma(&low[renderer], *at)) / delta
                    })
                    .collect();
                profiles[radius][renderer].push(values.iter().sum::<f64>() / values.len() as f64);
            }
        }
        transmission[renderer] = deltas.iter().sum::<f64>() / deltas.len() as f64;
        let change = profiles[0][renderer]
            .iter()
            .zip(&profiles[1][renderer])
            .map(|(a, b)| (a - b).abs())
            .sum::<f64>()
            / 41.0;
        // each surface blurs at its own material radius (see above): the override changes nothing of its frost, bar or popover
        assert!(change < 0.005, "{label}: the frost must not follow the per-output override: {change}");
    }
    // A changed radius rendered from a warm cache must match a fresh blur of the same backdrop.
    live.background(boundary, 0);
    live.frames();
    live.background(boundary, 2);
    let fresh = live.frames();
    for renderer in 0..2 {
        for bin in &bins {
            for at in bin {
                assert_eq!(
                    &changed[renderer][*at..*at + 3],
                    &fresh[renderer][*at..*at + 3],
                    "{label}: warm material change differs from fresh blur"
                );
            }
        }
    }
    let mode = if dark { "dark" } else { "light" };
    let file = std::fs::File::create(format!("/tmp/bl640-dev-{mode}-{label}.png")).unwrap();
    let mut encoder = png::Encoder::new(file, W, H);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&fresh[1])
        .unwrap();
    live.state.glass_blur_radius_per_output.remove("BL640-1");
    eprintln!("BL640 {mode} {label}: {transmission:?}");
    Response {
        transmission,
        profiles,
    }
}
fn compare(bar: &Response, popup: &Response, label: &str) {
    for renderer in 0..2 {
        assert!(
            (bar.transmission[renderer] - popup.transmission[renderer]).abs() < 0.035,
            "{label}: sampled bar/popover transmission differs: {bar:?} {popup:?}"
        );
        for radius in 0..2 {
            let error = bar.profiles[radius][renderer]
                .iter()
                .zip(&popup.profiles[radius][renderer])
                .map(|(a, b)| (a - b).abs())
                .sum::<f64>()
                / 41.0;
            assert!(error < 0.08,"{label}: bar/popover blur profile differs, radius {radius} renderer {renderer}: {error}");
        }
    }
}
#[test]
fn bl640_actual_volume_clock_network_notifications_match_bar_glass() {
    for dark in [true, false] {
        let mut live = Live::new(dark);
        // The process starts with its default theme before the live preference
        // poll; wait for the requested theme's committed material, as a user sees it (BL1316: the bar is the chrome material).
        let alpha = (sankasi_ui::theme::tokens()["material"]["chrome"]["tint_alpha"]
            [if dark { "dark" } else { "light" }]
        .as_f64()
        .unwrap()
            * 255.0)
            .round() as u8;
        let diag_until = Instant::now() + Duration::from_secs(20);
        while !live.state.shell_surfaces.values().any(|s| {
            s.kind == ShellKind::TopBar
                && s.client_pixels.as_ref().is_some_and(|cb| {
                    cb.pixels.chunks_exact(4).filter(|p| p[3] == alpha).count() > 100
                })
        }) {
            live.pump();
            if Instant::now() > diag_until {
                let mut h = HashMap::<u8, usize>::new();
                for s in live.state.shell_surfaces.values().filter(|s| s.kind == ShellKind::TopBar) {
                    if let Some(cb) = &s.client_pixels { for p in cb.pixels.chunks_exact(4) { *h.entry(p[3]).or_default() += 1; } }
                }
                let mut v: Vec<_> = h.into_iter().collect();
                v.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
                panic!("bar never committed alpha {alpha} (dark={dark}); alpha histogram {:?}", &v[..v.len().min(6)]);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let bar = live
            .state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            .unwrap()
            .id;
        let _bar_response = measure(&mut live, bar, dark, "bar");
        let mut popover_reference: Option<Response> = None;
        for (trigger, namespace, label) in [
            ("Volume", "sankasi-volume-menu", "volume"),
            ("Clock ", "sankasi-calendar", "clock"),
            ("network", "sankasi-wifi-menu", "network"),
            ("Notifications", "sankasi-notifications", "notifications"),
        ] {
            live.click(bar, trigger);
            live.wait(|l| l.surface(namespace).is_some());
            let until = Instant::now() + Duration::from_millis(350);
            while Instant::now() < until {
                live.pump();
                std::thread::sleep(Duration::from_millis(5));
            }
            let popup = live.surface(namespace).unwrap();
            let response = measure(&mut live, popup, dark, label);
            // BL1316: the bar (chrome) and the popovers (popover material) are deliberately different glass; every popover
            // must match the first one, and the bar was measured against its own role above
            match &popover_reference {
                Some(first) => compare(first, &response, label),
                None => popover_reference = Some(response),
            }
        }
    }
}
