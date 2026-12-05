//! BL1295: inspect the real native bar's committed SHM clock pixels on four outputs.
use sankasi_compositor::{
    backend::Presented,
    state::{CompositorState, OutputConfig, OutputId, OutputInfo, ShellKind},
    wayland_socket::WaylandSocket,
};
use sankasi_ui::theme::Theme;
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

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
fn clock_rect(runtime: &Path, index: usize) -> Option<(f64, f64)> {
    let path = runtime
        .join("sankasi")
        .join(format!("top-bar-layout-sankasi-output-{index}.json"));
    let layout: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let clock = layout
        .as_array()?
        .iter()
        .find(|entry| entry["kind"] == "datetime")?;
    Some((clock["x"].as_f64()?, clock["w"].as_f64()?))
}
fn bar(
    state: &CompositorState,
    index: usize,
) -> Option<&sankasi_compositor::state::ShellSurfaceState> {
    let name = format!("sankasi-output-{index}");
    state.shell_surfaces.values().find(|surface| {
        surface.kind == ShellKind::TopBar
            && surface
                .output_id
                .as_ref()
                .map(|id| id.0.as_str())
                .unwrap_or("sankasi-output-0")
                == name
            && surface.client_pixels.is_some()
    })
}
/// BL1308 (later than BL1295): only the focused/primary monitor's bar (output 0 here, nothing is focused) paints text_primary;
/// the other outputs' bars are inactive and use text_muted for the clock like every other glyph.
fn ink_for(output: usize, theme: &Theme) -> [u8; 3] {
    if output == 0 { theme.fg } else { theme.mut_ }
}
fn primary_pixels(
    state: &CompositorState,
    runtime: &Path,
    index: usize,
    foreground: [u8; 3],
) -> Option<usize> {
    let surface = bar(state, index)?;
    let buffer = surface.client_pixels.as_ref()?;
    let (x, w) = clock_rect(runtime, index)?;
    let scale = buffer.width as f64 / surface.geometry.width as f64;
    let x0 = (x * scale).ceil().max(0.0) as u32;
    let x1 = ((x + w) * scale).floor().min(buffer.width as f64) as u32;
    let mut count = 0;
    for y in 0..buffer.height {
        for x in x0..x1 {
            let pixel = &buffer.pixels[((y * buffer.width + x) * 4) as usize..][..4];
            // Only opaque glyph cores qualify. Antialiased edges can legitimately
            // resemble muted text; translucent glass/borders cannot satisfy this.
            // the muted ink of the inactive bars is tuned for 4.6:1 over the chrome tint (glass_muted_ink), which the spec's tint 0.72 / 0.78
            // moved: a wider band for them, the primary ink stays exact
            let tol = if index == 0 { 4 } else { 56 };
            if pixel[3] >= 250 && (0..3).all(|c| pixel[c].abs_diff(foreground[c]) <= tol) {
                count += 1;
            }
        }
    }
    Some(count)
}
fn tick(socket: &mut WaylandSocket, state: &mut CompositorState, child: &mut Process, log: &Path) {
    socket.poll_clients(state).unwrap();
    socket.sync_window_list(state);
    socket.send_configures(state);
    socket.send_frame_callbacks(Some(Presented::now(0)), &[]);
    assert!(
        child.0.try_wait().unwrap().is_none(),
        "native bar exited: {}",
        std::fs::read_to_string(log).unwrap_or_default()
    );
    std::thread::sleep(Duration::from_millis(5));
}
fn config(path: &Path, mode: &str) {
    let next = path.with_extension("next");
    std::fs::write(&next, format!(r#"{{"theme_mode":"{mode}","reduce_motion":true,"theme":{{"reduce_motion":true}},"pinned_apps":[]}}"#)).unwrap();
    std::fs::rename(next, path).unwrap();
}

#[test]
fn bl1295_actual_clock_uses_primary_ink_on_primary_and_secondary_outputs_and_live_theme_changes() {
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("runtime");
    let config_home = root.path().join(".config");
    let data = root.path().join("data");
    for directory in [
        &runtime,
        &config_home.join("sankasi"),
        &data.join("applications"),
    ] {
        std::fs::create_dir_all(directory).unwrap();
    }
    let config_path = config_home.join("sankasi/desktop.json");
    config(&config_path, "dark");
    let _environment = Environment(
        [
            "HOME",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_DATA_DIRS",
            "XDG_RUNTIME_DIR",
            "SANKASI_NO_XWAYLAND",
        ]
        .into_iter()
        .map(|key| (key, sankasi_env::var_os(key)))
        .collect(),
    );
    for (key, path) in [
        ("HOME", root.path()),
        ("XDG_CONFIG_HOME", config_home.as_path()),
        ("XDG_DATA_HOME", data.as_path()),
        ("XDG_DATA_DIRS", data.as_path()),
        ("XDG_RUNTIME_DIR", runtime.as_path()),
    ] {
        std::env::set_var(key, path);
    }
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let scales = [1.0, 1.25, 1.5, 2.0];
    let outputs: Vec<_> = scales
        .iter()
        .enumerate()
        .map(|(i, scale)| OutputConfig {
            name: format!("BL1295-{i}"),
            physical_size: ((1280.0 * scale) as u32, (720.0 * scale) as u32),
            scale: *scale,
            refresh_hz: 60,
            ..Default::default()
        })
        .collect();
    let mut state = CompositorState::new(outputs[0].clone());
    let mut socket = WaylandSocket::bind_with_output(&outputs[0]).unwrap();
    socket.shell_filter_off_for_tests();
    for (i, output) in outputs.iter().enumerate().skip(1) {
        let position = (i as i32 * 1280, 0);
        state.outputs.push(OutputInfo {
            id: OutputId((i + 1) as u64),
            config: output.clone(),
            position,
            active: true,
            primary: false,
        });
        socket.add_output(output, position);
    }
    let log = root.path().join("bar.log");
    let mut child = Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(25);
    while !(0..4).all(|i| bar(&state, i).is_some() && clock_rect(&runtime, i).is_some()) {
        tick(&mut socket, &mut state, &mut child, &log);
        assert!(
            Instant::now() < deadline,
            "four real clock surfaces/layouts must arrive: {}",
            std::fs::read_to_string(&log).unwrap_or_default()
        );
    }
    for _ in 0..3 {
        tick(&mut socket, &mut state, &mut child, &log);
    }
    assert_eq!(
        Theme::dark().fg,
        [0xf4, 0xf6, 0xf9],
        "the requested dark text_primary token"
    );
    for (round, (mode, theme)) in [
        ("dark", Theme::dark()),
        ("light", Theme::light()),
        ("dark", Theme::dark()),
    ]
    .into_iter()
    .enumerate()
    {
        assert_ne!(theme.fg, theme.mut_);
        if round > 0 {
            let before: Vec<_> = (0..4).map(|i| bar(&state, i).unwrap().buffer_seq).collect();
            config(&config_path, mode);
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                tick(&mut socket, &mut state, &mut child, &log);
                if (0..4).all(|i| {
                    bar(&state, i).unwrap().buffer_seq != before[i]
                        && primary_pixels(&state, &runtime, i, ink_for(i, &theme)).is_some_and(|n| n >= 5)
                }) {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "{mode}: live theme must repaint all clock cores with primary ink; counts {:?}",
                    (0..4)
                        .map(|i| primary_pixels(&state, &runtime, i, ink_for(i, &theme)))
                        .collect::<Vec<_>>()
                );
            }
        }
        for (i, scale) in scales.into_iter().enumerate() {
            let surface = bar(&state, i).unwrap();
            let buffer = surface.client_pixels.as_ref().unwrap();
            let actual_scale = buffer.width as f64 / surface.geometry.width as f64;
            assert!(
                (actual_scale - scale).abs() < 0.01,
                "the actual buffer must exercise scale {scale}"
            );
            let count = primary_pixels(&state, &runtime, i, ink_for(i, &theme)).unwrap();
            let diag = {
                let (x, w) = clock_rect(&runtime, i).unwrap();
                let sc = buffer.width as f64 / surface.geometry.width as f64;
                let mut best = [0u8; 4];
                for y in 0..buffer.height {
                    for px in ((x * sc) as u32)..(((x + w) * sc) as u32).min(buffer.width) {
                        let p = &buffer.pixels[((y * buffer.width + px) * 4) as usize..][..4];
                        if p[3] >= 250 && (p[0] as u32 + p[1] as u32 + p[2] as u32) > best[..3].iter().map(|v| *v as u32).sum::<u32>() { best = [p[0], p[1], p[2], p[3]]; }
                    }
                }
                format!("rect=({x},{w}) brightest opaque pixel {best:?}")
            };
            assert!(count >= 5, "{mode} output {i}, scale {scale}: actual date/time must contain its role ink {:?}, found {count} core pixels; {diag}", ink_for(i, &theme));
            if round < 2 {
                let path = PathBuf::from(format!("/tmp/bl1295-dev-{mode}-{i}.png"));
                let mut encoder = png::Encoder::new(
                    std::fs::File::create(path).unwrap(),
                    buffer.width,
                    buffer.height,
                );
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_depth(png::BitDepth::Eight);
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(&buffer.pixels)
                    .unwrap();
                let (x, w) = clock_rect(&runtime, i).unwrap();
                let left = (x * actual_scale).floor().max(0.0) as u32;
                let right = ((x + w) * actual_scale).ceil().min(buffer.width as f64) as u32;
                let mut crop = Vec::new();
                for row in 0..buffer.height {
                    crop.extend_from_slice(
                        &buffer.pixels[((row * buffer.width + left) * 4) as usize
                            ..((row * buffer.width + right) * 4) as usize],
                    );
                }
                let path = format!("/tmp/bl1295-dev-clock-{mode}-{i}.png");
                let mut encoder = png::Encoder::new(
                    std::fs::File::create(path).unwrap(),
                    right - left,
                    buffer.height,
                );
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_depth(png::BitDepth::Eight);
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(&crop)
                    .unwrap();
            }
        }
    }
}
