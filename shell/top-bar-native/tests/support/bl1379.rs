//! Private daemon + real native bar + real Wayland input and committed SHM pixels.
use super::*;

struct Live {
    child: Process,
    daemon: Daemon,
    socket: WaylandSocket,
    state: CompositorState,
    _environment: Environment,
    root: tempfile::TempDir,
}
impl Live {
    fn new(dark: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        fs::create_dir(&runtime).unwrap();
        let environment = Environment(env_lock(), 
            [
                "XDG_RUNTIME_DIR",
                "HOME",
                "XDG_CONFIG_HOME",
                "SANKASI_NO_XWAYLAND",
            ]
            .into_iter()
            .map(|k| (k, sankasi_env::var_os(k)))
            .collect(),
        );
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        fs::write(root.path().join(".config/sankasi/desktop.json"),format!(r#"{{"theme_mode":"{}","reduce_motion":false,"theme":{{"reduce_motion":false}},"pinned_apps":[]}}"#,if dark {"dark"}else{"light"})).unwrap();
        let daemon = Daemon::start(&runtime.join("sankasi-notifications.sock"));
        daemon.set(0);
        let configs: Vec<_> = [1.0_f64, 1.25, 1.5, 2.0]
            .into_iter()
            .map(|scale| OutputConfig {
                physical_size: ((1280.0 * scale) as u32, (720.0 * scale) as u32),
                scale,
                ..Default::default()
            })
            .collect();
        let mut state = CompositorState::new(configs[0].clone());
        let mut socket = WaylandSocket::bind_with_output(&configs[0]).unwrap();
        socket.shell_filter_off_for_tests();
        for (i, config) in configs.iter().enumerate().skip(1) {
            state.outputs.push(OutputInfo {
                id: OutputId(i as u64 + 1),
                config: config.clone(),
                position: (1280 * i as i32, 0),
                active: true,
                primary: false,
            });
            socket.add_output(config, (1280 * i as i32, 0));
        }
        let child = Process(
            Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
                .env("WAYLAND_DISPLAY", socket.socket_path())
                .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
                .env(
                    "SANKASI_NOTIFICATIONS_SOCKET",
                    runtime.join("sankasi-notifications.sock"),
                )
                .env("RUST_LOG", "info")
                .stdout(Stdio::null())
                .stderr(fs::File::create(root.path().join("bar.log")).unwrap())
                .spawn()
                .unwrap(),
        );
        let mut live = Self {
            child,
            daemon,
            socket,
            state,
            _environment: environment,
            root,
        };
        live.wait(|s| (0..4).all(|i| frame(s, i).is_some() && layout(&runtime, i).is_some()));
        live
    }
    fn runtime(&self) -> std::path::PathBuf {
        self.root.path().join("runtime")
    }
    fn wait(&mut self, ready: impl FnMut(&CompositorState) -> bool) {
        wait(
            &mut self.socket,
            &mut self.state,
            &mut self.child,
            &self.root.path().join("bar.log"),
            ready,
        );
    }
    fn count(&mut self, n: u32) {
        wait_count(&mut self.socket, &mut self.state, n);
    }
    fn rect(&self, i: usize) -> (f64, f64) {
        layout(&self.runtime(), i).unwrap()
    }
    fn cap(&self, i: usize) -> (Vec<u8>, usize, f64) {
        let f = frame(&self.state, i).unwrap();
        let k = f.height as f64 / 28.0;
        let (x, w) = self.rect(i);
        let start = ((x + w - 12.0) * k).round() as u32;
        let end = ((x + w) * k).round() as u32;
        let mut bytes = Vec::new();
        for y in 0..(12.0 * k).round() as u32 {
            for x in start..end {
                let at = ((y * f.width + x) * 4) as usize;
                bytes.extend_from_slice(&f.pixels[at..at + 4]);
            }
        }
        (bytes, (end - start) as usize, k)
    }
    fn evidence(&self, dark: bool, stage: &str) {
        let Ok(dir) = std::env::var("BL1379_RENDER_DIR") else {
            return;
        };
        fs::create_dir_all(&dir).unwrap();
        let f = frame(&self.state, 3).unwrap();
        let (x, w) = self.rect(3);
        let k = f.height as f64 / 28.0;
        let left = ((x - 4.0) * k).round() as u32;
        let right = ((x + w + 4.0) * k).round() as u32;
        let mut image = tiny_skia::Pixmap::new(right - left, f.height).unwrap();
        for y in 0..f.height {
            let start = ((y * f.width + left) * 4) as usize;
            let dest = (y * (right - left) * 4) as usize;
            let len = ((right - left) * 4) as usize;
            image.data_mut()[dest..dest + len].copy_from_slice(&f.pixels[start..start + len]);
        }
        let mode = if dark { "dark" } else { "light" };
        image
            .save_png(Path::new(&dir).join(format!("{mode}-{stage}-2x.png")))
            .unwrap();
    }
    fn bar(&self, i: usize) -> sankasi_compositor::state::ShellSurfaceId {
        self.state
            .shell_surfaces
            .values()
            .find(|s| {
                s.kind == ShellKind::TopBar
                    && s.output_id
                        .as_ref()
                        .map(|o| o.0.as_str())
                        .unwrap_or("sankasi-output-0")
                        == format!("sankasi-output-{i}")
            })
            .unwrap()
            .id
    }
    fn click(&mut self, i: usize) {
        let bar = self.bar(i);
        let (x, w) = self.rect(i);
        for pressed in [true, false] {
            self.socket.send_pointer_to_layer(
                bar,
                (0, 0),
                x + w / 2.0,
                14.0,
                Some((0x110, pressed)),
            );
        }
    }
    fn escape(&mut self) {
        self.socket
            .send_keyboard_key(1, true, None, &mut self.state);
        self.socket
            .send_keyboard_key(1, false, None, &mut self.state);
    }
    fn popup(&self) -> Option<sankasi_compositor::state::ShellSurfaceId> {
        self.state
            .shell_surfaces
            .values()
            .find(|s| s.namespace == "sankasi-notifications" && s.client_pixels.is_some())
            .map(|s| s.id)
    }
    fn notice(&self, id: u32) {
        self.daemon.list.lock().unwrap().push(serde_json::json!({"id":id,"app_name":"BL1379 fixture","summary":"New unread","body":"A distinct notice","icon":"","urgency":"Normal","timestamp":2,"read":false}));
    }
    fn has_dot(s: &CompositorState, runtime: &Path, i: usize, danger: [u8; 3]) -> bool {
        let (x, w) = layout(runtime, i).unwrap();
        let f = frame(s, i).unwrap();
        let k = f.height as f64 / 28.0;
        for y in 0..(12.0 * k) as u32 {
            for px in ((x + w - 12.0) * k).round() as u32..((x + w) * k).round() as u32 {
                let at = ((y * f.width + px) * 4) as usize;
                if f.pixels[at..at + 4] == [danger[0], danger[1], danger[2], 255] {
                    return true;
                }
            }
        }
        false
    }
    fn clear(&mut self, danger: [u8; 3], id: u32) {
        let runtime = self.runtime();
        self.wait(|s| {
            s.shell_surfaces
                .values()
                .any(|s| s.namespace == "sankasi-notifications" && s.client_pixels.is_some())
                && (0..4).all(|i| !Self::has_dot(s, &runtime, i, danger))
        });
        let end = Instant::now() + Duration::from_secs(5);
        while !self.daemon.marked.lock().unwrap().contains(&id) {
            tick(&mut self.socket, &mut self.state);
            assert!(
                Instant::now() < end,
                "open must send real MarkRead({id}) to the daemon"
            );
        }
        self.count(0);
    }
}

fn measure(
    before: &[u8],
    after: &[u8],
    width: usize,
    scale: f64,
    danger: [u8; 3],
) -> (f64, f64, f64) {
    let mut area = 0.0;
    let mut points = Vec::new();
    let mut solid = 0;
    for (i, (base, paint)) in before
        .chunks_exact(4)
        .zip(after.chunks_exact(4))
        .enumerate()
    {
        let target = [danger[0], danger[1], danger[2], 255];
        let d: [f64; 4] = std::array::from_fn(|c| target[c] as f64 - base[c] as f64);
        let norm = d.iter().map(|v| v * v).sum::<f64>();
        let delta: [f64; 4] = std::array::from_fn(|c| paint[c] as f64 - base[c] as f64);
        let a = delta.iter().zip(d).map(|(v, d)| v * d).sum::<f64>() / norm.max(1.0);
        assert!(
            (-0.02..=1.02).contains(&a),
            "badge must composite the danger role"
        );
        for c in 0..4 {
            assert!(
                (delta[c] - a * d[c]).abs() < 2.1,
                "badge pixel does not use danger token"
            );
        }
        let a = a.clamp(0.0, 1.0);
        area += a;
        if a > 0.02 {
            points.push((i % width, i / width));
        }
        if paint == target {
            solid += 1;
        }
    }
    assert!(solid > 4, "real opaque danger ink must be present");
    let diameter = (4.0 * area / std::f64::consts::PI).sqrt() / scale;
    let w = (points.iter().map(|p| p.0).max().unwrap() - points.iter().map(|p| p.0).min().unwrap()
        + 1) as f64
        / scale;
    let h = (points.iter().map(|p| p.1).max().unwrap() - points.iter().map(|p| p.1).min().unwrap()
        + 1) as f64
        / scale;
    assert!(
        (diameter - 6.0).abs() < 0.15,
        "rendered dot diameter={diameter}, box={w}x{h}, scale={scale}"
    );
    // the antialiased box of a circle on a fractional grid may differ by one physical pixel (10 x 9 px at 1.5x): allow it, with float slack
    assert!((w - h).abs() <= 1.0 / scale + 1e-6, "badge must be round: box={w}x{h} scale={scale} diameter={diameter}");
    (diameter, w, h)
}

#[test]
fn bl1379_real_bell_measures_six_px_and_clears_on_open_and_fade_reversal() {
    let mut measurements = Vec::new();
    for dark in [true, false] {
        let mut live = Live::new(dark);
        let danger = if dark {
            sankasi_ui::theme::Theme::dark()
        } else {
            sankasi_ui::theme::Theme::light()
        }
        .danger;
        live.count(0);
        let zero: Vec<_> = (0..4).map(|i| live.cap(i).0).collect();
        live.evidence(dark, "idle");
        let runtime = live.runtime();
        for count in [1, 3, 120] {
            live.daemon.set(count);
            live.count(count);
            live.wait(|s| (0..4).all(|i| Live::has_dot(s, &runtime, i, danger)));
            for i in 0..4 {
                let (cap, width, k) = live.cap(i);
                assert_eq!(
                    k,
                    [1.0, 1.25, 1.5, 2.0][i],
                    "native buffer must match the configured output scale"
                );
                let (diameter, w, h) = measure(&zero[i], &cap, width, k, danger);
                measurements.push(serde_json::json!({"dark":dark,"output":i,"count":count,"buffer_scale":k,"diameter":diameter,"width":w,"height":h}));
            }
        }
        live.evidence(dark, "unread");
        live.click(0);
        live.clear(danger, 1119);
        live.evidence(dark, "opened");
        assert_eq!(
            live.daemon.marked.lock().unwrap().len(),
            120,
            "all unread notices, and no read notice, must be acknowledged"
        );
        let popup = live.popup().unwrap();
        // Deliver fresh unread state while open, then queue Escape and a bell
        // activation in one Wayland batch. The same popup must reverse its fade.
        live.notice(2000);
        live.count(1);
        live.wait(|s| (0..4).all(|i| Live::has_dot(s, &runtime, i, danger)));
        live.escape();
        live.click(0);
        live.clear(danger, 2000);
        assert_eq!(
            live.popup(),
            Some(popup),
            "exercise an animation reversal, not a new surface"
        );
        // A lagging daemon snapshot must not resurrect the acknowledged badge.
        let acknowledged = live.daemon.marked.lock().unwrap().clone();
        for n in live.daemon.list.lock().unwrap().iter_mut() {
            if acknowledged.contains(&(n["id"].as_u64().unwrap() as u32)) {
                n["read"] = false.into();
            }
        }
        let end = Instant::now() + Duration::from_millis(1200);
        while Instant::now() < end {
            tick(&mut live.socket, &mut live.state);
            assert!(
                (0..4).all(|i| !Live::has_dot(&live.state, &runtime, i, danger)),
                "stale daemon polls resurrected the badge"
            );
        }
        live.escape();
        live.wait(|s| {
            !s.shell_surfaces
                .values()
                .any(|s| s.namespace == "sankasi-notifications")
        });
        live.notice(3000);
        live.count(1);
        live.wait(|s| (0..4).all(|i| Live::has_dot(s, &runtime, i, danger)));
        live.click(3);
        live.clear(danger, 3000);
        let mut marked = live.daemon.marked.lock().unwrap().clone();
        marked.sort_unstable();
        assert_eq!(
            marked,
            (1000..1120).chain([2000, 3000]).collect::<Vec<_>>(),
            "each unread ID is acknowledged once; existing read notices are untouched"
        );
        if let Ok(dir) = std::env::var("BL1379_RENDER_DIR") {
            fs::create_dir_all(&dir).unwrap();
            fs::write(
                Path::new(&dir).join("measurements.json"),
                serde_json::to_vec_pretty(&measurements).unwrap(),
            )
            .unwrap();
        }
    }
}
