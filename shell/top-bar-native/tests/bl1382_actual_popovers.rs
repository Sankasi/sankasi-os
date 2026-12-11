//! BL1361: actual bar process, Wayland clicks, committed popup pixels and measured insets.
use sankasi_compositor::{
    inspect::A11y,
    shell::capture_screenshot,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
const W: u32 = 1280;
const H: u32 = 720;
const BACK: ShellSurfaceId = ShellSurfaceId(1361000);
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
/// The tests of this binary set process-wide variables (HOME, XDG_RUNTIME_DIR, ...) and each binds its own socket under
/// them, so two at once see each other's directory ("belongs to a running compositor"): the environment is held by one
/// test at a time, for as long as its `Environment` lives (the lock is taken before the old values are read).
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}
struct Environment(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>, Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, old) in &self.1 {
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
    root: tempfile::TempDir,
    _env: Environment,
}
impl Live {
    fn new(dark: bool, secondary: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(env_lock(), 
            ["XDG_RUNTIME_DIR", "XDG_CONFIG_HOME", "SANKASI_NO_XWAYLAND"]
                .into_iter()
                .map(|key| (key, sankasi_env::var_os(key)))
                .collect(),
        );
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(
            root.path().join(".config/sankasi/desktop.json"),
            serde_json::json!({
                "theme_mode": if dark { "dark" } else { "light" }, "reduce_motion":true, "theme": {"reduce_motion": true}, "pinned_apps": []
            })
            .to_string(),
        )
        .unwrap();
        let cfg = OutputConfig {
            name: "BL1361-1".into(),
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
        if secondary {
            let cfg = OutputConfig {
                name: "BL1382-small".into(),
                physical_size: (300, H),
                ..Default::default()
            };
            state.outputs.push(sankasi_compositor::state::OutputInfo {
                id: sankasi_compositor::state::OutputId(2),
                config: cfg.clone(),
                position: (W as i32, 0),
                active: true,
                primary: false,
            });
            socket.add_output(&cfg, (W as i32, 0));
        }
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            // The native theme loader reads the child's home configuration.
            .env("HOME", root.path())
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
        Self {
            child: Process(child),
            socket,
            state,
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
    fn wait(&mut self, mut ready: impl FnMut(&mut Self) -> bool) {
        let until = Instant::now() + Duration::from_secs(25);
        loop {
            self.pump();
            if ready(self) {
                return;
            }
            assert!(
                Instant::now() < until,
                "native surface/tree never arrived: {}",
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
        let r = self.state.shell_surfaces[&bar].geometry;
        self.socket
            .send_pointer_to_layer(bar, (r.x, r.y), r.x as f64 + x, r.y as f64 + y, None);
        for pressed in [true, false] {
            self.socket.send_pointer_to_layer(
                bar,
                (r.x, r.y),
                r.x as f64 + x,
                r.y as f64 + y,
                Some((0x110, pressed)),
            );
        }
    }
}

fn settle(live: &mut Live) {
    let until = Instant::now() + Duration::from_millis(450);
    while Instant::now() < until {
        live.pump();
        std::thread::sleep(Duration::from_millis(5));
    }
}
#[test]
fn bl1382_actual_popovers_measure_trigger_gap_gutters_and_e2_shadow_on_both_themes() {
    use sankasi_compositor::windows::motion::{draw_shadow, ShadowStyle};
    let out = std::env::temp_dir().join(format!("sankasi-bl1382-live-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let mut records = Vec::new();
    for dark in [true, false] {
        let mut live = Live::new(dark, false);
        live.wait(|l| {
            l.state
                .shell_surfaces
                .values()
                .any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
        });
        settle(&mut live);
        let bar = live
            .state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            .unwrap()
            .id;
        let baseline = capture_screenshot(&live.state).unwrap();
        let theme = if dark {
            sankasi_ui::theme::Theme::dark()
        } else {
            sankasi_ui::theme::Theme::light()
        };
        for (trigger, namespace) in [
            ("network", "sankasi-wifi-menu"),
            ("Volume", "sankasi-volume-menu"),
            ("Power", "sankasi-battery-menu"),
            ("User", "sankasi-user-menu"),
            ("Notifications", "sankasi-notifications"),
            ("Clock ", "sankasi-calendar"),
        ] {
            eprintln!("BL1382 opening {namespace} dark={dark}");
            live.click(bar, trigger);
            live.wait(|l| l.surface(namespace).is_some());
            settle(&mut live);
            let id = live.surface(namespace).unwrap();
            let panel = &live.state.shell_surfaces[&id];
            let r = panel.geometry;
            let b = live.state.shell_surfaces[&bar].geometry;
            assert_eq!(
                r.y - (b.y + b.height as i32),
                8,
                "{namespace}: actual gap below trigger row"
            );
            assert!(
                r.x >= 8 && r.x + r.width as i32 <= W as i32 - 8,
                "{namespace}: actual screen gutters {r:?}"
            );
            let cb = panel.client_pixels.as_ref().unwrap();
            // A mode flag alone cannot prove the running native bar changed theme.
            // Sample the empty 8px gutter, away from corner rings and content.
            let i = ((cb.height / 2 * cb.width + 8) * 4) as usize;
            // depth-text-glass-rev1 section 2.1 (BL2350): material.popover tint alpha 0.68 dark, 0.74 light (was 0.72 dark)
            let opacity = if dark { 0.68_f32 } else { 0.74_f32 };
            let tint = theme.token("popover").unwrap();
            let expected = [
                (tint[0] as f32 * opacity).round() as u8,
                (tint[1] as f32 * opacity).round() as u8,
                (tint[2] as f32 * opacity).round() as u8,
                (255.0 * opacity).round() as u8,
            ];
            assert!((0..4).all(|c|cb.pixels[i+c].abs_diff(expected[c])<=1),
                "{namespace}: committed fill must actually use requested mode dark={dark}: {:?} vs {expected:?}",&cb.pixels[i..i+4]);
            assert_eq!(
                &cb.pixels[0..4],
                &[0, 0, 0, 0],
                "transparent rounded corner"
            );
            let frame = capture_screenshot(&live.state).unwrap();
            let mut expected = baseline.clone();
            let mut wrong = baseline.clone();
            let tint = theme.token("shadow").unwrap();
            draw_shadow(
                &mut expected,
                W,
                H,
                r.into(),
                ShadowStyle {
                    radius: 10.0,
                    // BL2226, BL2610 (design/tokens.json elevation.levels.2): e2 is contact 1/2 and ambient 6/14, alpha 0.36 and 0.26 in the
                    // dark look, 0.22 and 0.18 in the light one (the test had the dark alphas for both)
                    layers: if dark { &[(1.0, 2.0, 0.36), (6.0, 14.0, 0.26)] } else { &[(1.0, 2.0, 0.22), (6.0, 14.0, 0.18)] },
                },
                tint,
                1,
                1.0,
            );
            draw_shadow(
                &mut wrong,
                W,
                H,
                r.into(),
                ShadowStyle {
                    radius: 10.0,
                    // e3 (elevation.levels.3): 0.24 and 0.28 dark, 0.16 and 0.22 light
                    layers: if dark { &[(1.0, 2.0, 0.24), (14.0, 28.0, 0.28)] } else { &[(1.0, 2.0, 0.16), (14.0, 28.0, 0.22)] },
                },
                tint,
                1,
                1.0,
            );
            // BL1687 (later): notifications float on e3 like the launcher; the other popovers stay on e2
            if namespace == "sankasi-notifications" {
                std::mem::swap(&mut expected, &mut wrong);
            }
            let (mut error, mut alternative, mut count, mut darkening, mut max) =
                (0u64, 0u64, 0u64, 0u64, 0u8);
            for y in r.y as u32 + r.height + 4..(r.y as u32 + r.height + 80).min(H) {
                for x in (r.x - 24).max(0) as u32..(r.x + r.width as i32 + 24).min(W as i32) as u32
                {
                    let i = ((y * W + x) * 4) as usize;
                    for c in 0..3 {
                        let e = frame[i + c].abs_diff(expected[i + c]);
                        error += e as u64;
                        max = max.max(e);
                        alternative += frame[i + c].abs_diff(wrong[i + c]) as u64;
                        assert!(frame[i + c] <= baseline[i + c], "shadows cannot glow");
                        darkening += (baseline[i + c] - frame[i + c]) as u64;
                        count += 1;
                    }
                }
            }
            assert!(max<=1 && error*4<alternative,"{namespace}: real tail must match its independent elevation (e2; notifications e3), max={max} error={error} other={alternative}");
            assert!(
                darkening as f64 / count as f64 > 0.15,
                "e2 elevation must actually render"
            );
            records.push(serde_json::json!({"dark":dark,"namespace":namespace,"x":r.x,"y":r.y,"width":r.width,"height":r.height,"gap":r.y-b.y-b.height as i32,"max_e2_error":max,"e2_error":error,"e3_error":alternative,"mean_shadow_darkening":darkening as f64/count as f64}));
            if namespace == "sankasi-volume-menu" {
                image_save(
                    &out.join(format!(
                        "actual-{}-volume.png",
                        if dark { "dark" } else { "light" }
                    )),
                    &frame,
                    W,
                    H,
                );
            }
        }
    }
    std::fs::write(
        out.join("live-measurements.json"),
        serde_json::to_vec_pretty(&records).unwrap(),
    )
    .unwrap();
    eprintln!("BL1382 live evidence {}", out.display());
}
#[test]
fn bl1382_secondary_output_clamps_oversized_popup_and_retains_origin_after_refresh() {
    let out = std::env::temp_dir().join(format!("sankasi-bl1382-live-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let mut records = Vec::new();
    // The secondary is narrower than the normal 320px calendar. It must keep
    // its own width after asynchronous content refresh restores primary context.
    let mut live = Live::new(true, true);
    let mut bar = None;
    live.wait(|l| {
        bar = l
            .state
            .shell_surfaces
            .values()
            .find(|s| {
                s.kind == ShellKind::TopBar
                    && s.client_pixels.as_ref().is_some_and(|cb| cb.width == 300)
            })
            .map(|s| s.id);
        bar.is_some()
    });
    let bar = bar.unwrap();
    settle(&mut live);
    let mut point = None;
    live.wait(|l| {
        let path = l
            .root
            .path()
            .join("runtime/sankasi/top-bar-layout-sankasi-output-1.json");
        let Some(rows) = std::fs::read(path)
            .ok()
            .and_then(|v| serde_json::from_slice::<serde_json::Value>(&v).ok())
        else {
            return false;
        };
        // Startup discovers default pins before its normal config refresh.
        // Wait for the fixture's empty pin preference to reach the real layout.
        if rows
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["kind"] == "appicon")
        {
            return false;
        }
        point = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["kind"] == "datetime")
            .map(|v| v["x"].as_f64().unwrap() + v["w"].as_f64().unwrap() / 2.0);
        point.is_some()
    });
    let b = live.state.shell_surfaces[&bar].geometry;
    let x = point.unwrap();
    for pressed in [true, false] {
        live.socket.send_pointer_to_layer(
            bar,
            (b.x, b.y),
            b.x as f64 + x,
            b.y as f64 + 14.0,
            Some((0x110, pressed)),
        );
    }
    eprintln!("BL1382 clicked real secondary clock x={x}");
    live.wait(|l| l.surface("sankasi-calendar").is_some());
    let until = Instant::now() + Duration::from_millis(1300);
    while Instant::now() < until {
        live.pump();
        std::thread::sleep(Duration::from_millis(5));
    }
    let id = live.surface("sankasi-calendar").unwrap();
    let r = live.state.shell_surfaces[&id].geometry;
    let b = live.state.shell_surfaces[&bar].geometry;
    let cb = live.state.shell_surfaces[&id]
        .client_pixels
        .as_ref()
        .unwrap();
    assert_eq!(
        cb.width, 284,
        "real committed SHM width matches the clamped viewport"
    );
    image_save(
        &out.join("secondary-calendar.png"),
        &cb.pixels,
        cb.width,
        cb.height,
    );
    let x = r.x - b.x;
    assert_eq!(
        r.width, 284,
        "actual width leaves 8px gutters on 300px output"
    );
    assert_eq!(x, 8, "output-local left clamp");
    assert_eq!(r.y - b.y - b.height as i32, 4);
    records.push(serde_json::json!({"secondary_width":300,"popup_width":r.width,"local_x":x,"gap":r.y-b.y-b.height as i32}));
    std::fs::write(
        out.join("secondary-measurements.json"),
        serde_json::to_vec_pretty(&records).unwrap(),
    )
    .unwrap();
    eprintln!("BL1382 live evidence {}", out.display());
}
fn image_save(path: &std::path::Path, pixels: &[u8], w: u32, h: u32) {
    let mut pm = tiny_skia::Pixmap::new(w, h).unwrap();
    pm.data_mut().copy_from_slice(pixels);
    pm.save_png(path).unwrap();
}
