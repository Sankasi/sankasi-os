//! BL622: actual Xwayland, xterm and xeyes mapping and native SSD pixels.
//! Requires the same X11 clients as the packaged desktop; never silently skips.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    shell::{capture_screenshot, SsdLook},
    ssd,
    state::{CompositorState, OutputConfig},
    wayland_socket::{xwayland_display_file, WaylandSocket},
    windows,
};
use std::{
    ffi::OsString,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Environment(Vec<(&'static str, Option<OsString>)>);
impl Environment {
    fn capture() -> Self {
        Self(
            [
                "XDG_RUNTIME_DIR",
                "XDG_CONFIG_HOME",
                "SANKASI_NO_XWAYLAND",
                "DISPLAY",
            ]
            .into_iter()
            .map(|name| (name, sankasi_env::var_os(name)))
            .collect(),
        )
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        for (name, value) in &self.0 {
            if let Some(value) = value {
                std::env::set_var(name, value);
            } else {
                std::env::remove_var(name);
            }
        }
    }
}
struct OwnedClient(Child);
impl Drop for OwnedClient {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn pump(socket: &mut WaylandSocket, state: &mut CompositorState) {
    socket.poll_clients(state).unwrap();
    let occluded = sankasi_compositor::occlusion::compute_occluded(state);
    // Xwayland waits for presentation before committing subsequent drawing.
    socket.send_frame_callbacks(
        Some(sankasi_compositor::backend::Presented::now(0)),
        &occluded,
    );
}
fn pixel(frame: &[u8], width: u32, x: i32, y: i32) -> [u8; 3] {
    assert!(x >= 0 && x < width as i32 && y >= 0);
    let i = (y as usize * width as usize + x as usize) * 4;
    frame[i..i + 3].try_into().unwrap()
}

#[test]
fn bl622_real_xterm_and_xeyes_map_and_receive_all_three_native_ssd_controls() {
    for program in ["/usr/bin/Xwayland", "/usr/bin/xterm", "/usr/bin/xeyes"] {
        assert!(
            Path::new(program).is_file(),
            "BL622 requires {program}; install xwayland, xterm and x11-apps"
        );
    }
    let runtime = tempfile::tempdir().unwrap();
    let _environment = Environment::capture();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("XDG_CONFIG_HOME", runtime.path().join("config"));
    std::env::remove_var("SANKASI_NO_XWAYLAND");
    std::env::remove_var("DISPLAY");
    let output = OutputConfig {
        physical_size: (1280, 800),
        scale: 1.0,
        ..Default::default()
    };
    let mut state = CompositorState::new(output.clone());
    state.display_modes.reduced_motion = true;
    state.cursor_position = (2.0, 2.0);
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let display = loop {
        pump(&mut socket, &mut state);
        if let Some(display) = std::fs::read_to_string(xwayland_display_file(runtime.path()))
            .ok()
            .and_then(|text| text.lines().next().map(str::to_string))
            .filter(|line| line.starts_with(':'))
        {
            break display;
        }
        assert!(
            Instant::now() < deadline,
            "the compiled compositor did not start a real Xwayland server"
        );
        std::thread::sleep(Duration::from_millis(10));
    };
    for (program, title, extra) in [
        (
            "/usr/bin/xterm",
            "BL622 real xterm",
            vec![
                "-fa",
                "monospace",
                "-fs",
                "12",
                "-geometry",
                "48x12+80+100",
                "-e",
                "/bin/sh",
                "-c",
                "printf 'BL622 native X11 client\\n'; exec sleep 30",
            ],
        ),
        (
            "/usr/bin/xeyes",
            "BL622 real xeyes",
            vec!["-geometry", "200x120+500+100"],
        ),
    ] {
        let log = runtime.path().join(format!(
            "{}.stderr",
            Path::new(program).file_name().unwrap().to_string_lossy()
        ));
        let foreground = if program.ends_with("/xeyes") {
            "#101318"
        } else {
            "#f4f6f9"
        };
        let mut command = Command::new(program);
        command
            .env("DISPLAY", &display)
            .args(["-title", title, "-bg", "#101318", "-fg", foreground])
            .args(extra)
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap());
        let mut client = OwnedClient(command.spawn().unwrap());
        let deadline = Instant::now() + Duration::from_secs(20);
        let id = loop {
            pump(&mut socket, &mut state);
            if let Some(id) = state.windows.iter().find_map(|(id, window)| {
                if !sankasi_compositor::xwayland::is_x11_window(*id) || window.title != title {
                    return None;
                }
                let pixels = &window.client_pixels.as_ref()?.pixels;
                let bright = pixels
                    .chunks_exact(4)
                    .filter(|p| p[3] > 0 && p[..3].iter().any(|&c| c > 120))
                    .count();
                let dark = pixels
                    .chunks_exact(4)
                    .filter(|p| p[3] > 0 && p[..3].iter().all(|&c| c < 80))
                    .count();
                (bright > 8 && dark > 8).then_some(*id)
            }) {
                break id;
            }
            assert!(
                client.0.try_wait().unwrap().is_none(),
                "{program} exited before mapping: {}",
                std::fs::read_to_string(&log).unwrap_or_default()
            );
            assert!(
                Instant::now() < deadline,
                "{program} did not map real client content on {display}: {}; windows: {:?}",
                std::fs::read_to_string(&log).unwrap_or_default(),
                state
                    .windows
                    .iter()
                    .map(|(id, w)| (
                        id,
                        &w.title,
                        &w.app_id,
                        w.chrome,
                        w.client_pixels.as_ref().map(|p| (
                            p.width,
                            p.height,
                            p.scale,
                            p.pixels
                                .chunks_exact(4)
                                .filter(|c| c[3] > 0 && c[..3].iter().any(|v| *v > 120))
                                .count(),
                            p.pixels
                                .chunks_exact(4)
                                .filter(|c| c[3] > 0 && c[..3].iter().all(|v| *v < 80))
                                .count()
                        ))
                    ))
                    .collect::<Vec<_>>()
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        windows::set_focus(&mut state, Some(id));
        let window = &state.windows[&id];
        assert!(
            window.chrome,
            "{program} must be registered with server-side decoration"
        );
        assert!(
            !ssd::unified(window),
            "X11 apps cannot opt into the native unified title row"
        );
        let titlebar = ssd::titlebar_rect(window);
        assert_eq!(titlebar.height, ssd::TITLEBAR_HEIGHT);
        assert_eq!(titlebar.y + titlebar.height as i32, window.geometry.y);
        let look = SsdLook::for_state(&state);
        let frame = capture_screenshot(&state).unwrap();
        for (i, button) in ssd::button_rects(window).iter().enumerate() {
            let got = pixel(
                &frame,
                output.physical_size.0,
                button.x + button.width as i32 / 2,
                button.y + button.height as i32 / 2,
            );
            let expected = if i == 1 && windows::fixed_size(window) {
                look.ctl_inactive[i]
            } else {
                look.ctl[i]
            };
            assert!(
                got.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
                "{program}: SSD button {i} is {got:?}, expected token {expected:?}"
            );
        }
        let evidence = std::env::temp_dir().join("sankasi-bl622-real-x11");
        std::fs::create_dir_all(&evidence).unwrap();
        let mut screenshot =
            tiny_skia::Pixmap::new(output.physical_size.0, output.physical_size.1).unwrap();
        screenshot.data_mut().copy_from_slice(&frame);
        screenshot
            .save_png(evidence.join(format!(
                "{}.png",
                Path::new(program).file_name().unwrap().to_string_lossy()
            )))
            .unwrap();
        client.0.kill().unwrap();
        client.0.wait().unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while state.windows.contains_key(&id) {
            pump(&mut socket, &mut state);
            assert!(
                Instant::now() < deadline,
                "{program}'s real X11 window was not removed after exit"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
fn bl622_packaging_gate_checks_the_actual_compositor_executable() {
    let check = Path::new(env!("CARGO_MANIFEST_DIR")).join("../image/check-xwayland-build.sh");
    let run = |binary: &Path| {
        Command::new("bash")
            .arg(&check)
            .arg(binary)
            .output()
            .unwrap()
    };
    let real = run(Path::new(env!("CARGO_BIN_EXE_sankasi-compositor")));
    assert!(
        real.status.success(),
        "the actual compiled compositor must contain the XWM path: {}",
        String::from_utf8_lossy(&real.stderr)
    );
    let without = run(Path::new("/bin/true"));
    assert!(
        !without.status.success(),
        "an executable without the XWM path must never be packaged"
    );
    assert!(String::from_utf8_lossy(&without.stderr).contains("lacks XWayland support"));
    let runtime = tempfile::tempdir().unwrap();
    assert!(!run(&runtime.path().join("missing-compositor"))
        .status
        .success());
}
