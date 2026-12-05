//! BL1338: scan real SSD raster output, including a real XWayland/xterm client.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    backend::Presented,
    shell::{self, SsdLook},
    state::{CompositorState, OutputConfig, Rect, WindowId},
    wayland_socket::{xwayland_display_file, WaylandSocket},
    windows, xdg_shell,
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

static ENVIRONMENT: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn state(scale: u32) -> CompositorState {
    let mut state = CompositorState::new(OutputConfig {
        physical_size: (800 * scale, 500 * scale),
        scale: scale as f64,
        ..Default::default()
    });
    state.display_modes.reduced_motion = true;
    state.display_modes.reduced_transparency = true;
    state.cursor_position = (2.0, 2.0);
    state
}
fn raster(state: &CompositorState, id: WindowId, scale: u32) -> Vec<u8> {
    // Full output canvas: deliberately not allocated from titlebar_rect/height.
    let (w, h) = state.output.physical_size;
    let mut image = vec![0; (w * h * 4) as usize];
    shell::draw_ssd_at(
        &mut image,
        w,
        h,
        &state.windows[&id],
        scale,
        (0, 0),
        &SsdLook::for_state(state),
    );
    image
}
fn pixel(image: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * width + x) * 4) as usize;
    image[i..i + 4].try_into().unwrap()
}
fn assert_pixels(state: &mut CompositorState, id: WindowId, scale: u32, label: &str) {
    for dark in [true, false] {
        state.windows_dark = dark;
        let theme = sankasi_ui::theme::Theme::named_in(
            "crystal",
            &sankasi_ui::theme::platform_default_theme(dark),
        );
        let tint = theme.token("title_bar").unwrap();
        let divider = theme.token("divider").unwrap();
        assert_ne!(
            tint, divider,
            "test must distinguish the background and divider"
        );
        for active in [true, false] {
            windows::set_focus(state, active.then_some(id));
            for window in state.windows.values_mut() {
                window.focus_t = None;
                window.focus_from = None;
            }
            state.motion.active.clear();
            let image = raster(state, id, scale);
            let (width, height) = state.output.physical_size;
            let geometry = state.windows[&id].geometry;
            let x = (geometry.x as u32 + geometry.width / 2) * scale;
            let rows: Vec<_> = (0..height)
                .filter(|&y| pixel(&image, width, x, y)[3] > 0)
                .collect();
            assert!(
                !rows.is_empty(),
                "{label}: title bar must actually be painted"
            );
            let first = rows[0];
            let last = *rows.last().unwrap();
            assert_eq!(
                rows.len(),
                (28 * scale) as usize,
                "{label}: measured painted height, active={active} dark={dark} scale={scale}"
            );
            assert_eq!(last - first + 1, 28 * scale, "no holes in the painted band");
            assert_eq!(
                last + 1,
                geometry.y as u32 * scale,
                "title bar sits immediately above client content"
            );
            for y in first + 2 * scale..last + 1 - scale {
                assert_eq!(
                    &pixel(&image, width, x, y)[..3],
                    tint,
                    "{label}: background must use title_bar token at row {y}"
                );
            }
            let divider_rows: Vec<_> = rows
                .iter()
                .copied()
                .filter(|&y| pixel(&image, width, x, y)[..3] == divider)
                .collect();
            if active {
                assert_eq!(
                    divider_rows,
                    ((last + 1 - scale)..=last).collect::<Vec<_>>(),
                    "{label}: exactly one logical pixel of divider at bottom"
                );
            } else {
                assert!(
                    divider_rows.is_empty(),
                    "{label}: inactive title bar has no divider"
                );
            }
            let old_title = state.windows[&id].title.clone();
            let old_app = state.windows[&id].app_id.clone();
            state.windows.get_mut(&id).unwrap().title =
                "FORBIDDEN APP NAME — conspicuous title sentinel".into();
            state.windows.get_mut(&id).unwrap().app_id = "forbidden.app.name.sentinel".into();
            assert_eq!(
                raster(state, id, scale),
                image,
                "{label}: WN1 forbids app/window title ink in the title bar"
            );
            let window = state.windows.get_mut(&id).unwrap();
            window.title = old_title;
            window.app_id = old_app;
            let dir = std::env::temp_dir().join("sankasi-bl1338-titlebars");
            std::fs::create_dir_all(&dir).unwrap();
            let frame = shell::capture_screenshot(state).unwrap();
            for y in first + 2 * scale..=last {
                assert_eq!(pixel(&frame, width, x, y), pixel(&image, width, x, y),
                    "{label}: the composed desktop must retain the measured title-bar pixels at row {y}");
            }

            let mut png = tiny_skia::Pixmap::new(width, height).unwrap();
            png.data_mut().copy_from_slice(&frame);
            png.save_png(dir.join(format!(
                "{label}-{}-{}-{scale}x.png",
                if dark { "dark" } else { "light" },
                if active { "active" } else { "inactive" }
            )))
            .unwrap();
        }
    }
}
#[test]
fn bl1338_native_normal_and_maximized_titlebars_are_measured_in_real_pixels() {
    let _lock = ENVIRONMENT.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let _env = Environment(
        ["HOME", "XDG_CONFIG_HOME"]
            .into_iter()
            .map(|key| (key, sankasi_env::var_os(key)))
            .collect(),
    );
    std::env::set_var("HOME", root.path());
    std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
    for scale in [1, 2] {
        let mut state = state(scale);
        let id = WindowId(1338);
        windows::add_window(
            &mut state,
            id,
            "Normal application".into(),
            Rect {
                x: 80,
                y: 120,
                width: 500,
                height: 260,
            },
            "bl1338.native".into(),
        );
        assert_pixels(&mut state, id, scale, "native-normal");
        let serial = xdg_shell::request_maximize(&mut state, id).unwrap();
        xdg_shell::ack_configure(&mut state, id, serial).unwrap();
        assert!(state.windows[&id].maximized);
        assert_pixels(&mut state, id, scale, "native-maximized");
    }
}

struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, old) in &self.0 {
            if let Some(old) = old {
                std::env::set_var(key, old);
            } else {
                std::env::remove_var(key);
            }
        }
    }
}
struct Client(Child);
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn pump(socket: &mut WaylandSocket, state: &mut CompositorState) {
    socket.poll_clients(state).unwrap();
    socket.send_configures(state);
    socket.send_frame_callbacks(Some(Presented::now(0)), &[]);
}
#[test]
fn bl1338_real_xwayland_normal_and_maximized_titlebars_are_measured_in_real_pixels() {
    let _lock = ENVIRONMENT.lock().unwrap_or_else(|e| e.into_inner());
    for path in ["/usr/bin/Xwayland", "/usr/bin/xterm"] {
        assert!(
            std::path::Path::new(path).is_file(),
            "BL1338 requires {path}; do not silently skip X11 coverage"
        );
    }
    let root = tempfile::tempdir().unwrap();
    let _env = Environment(
        [
            "HOME",
            "XDG_RUNTIME_DIR",
            "XDG_CONFIG_HOME",
            "SANKASI_NO_XWAYLAND",
            "DISPLAY",
        ]
        .into_iter()
        .map(|key| (key, sankasi_env::var_os(key)))
        .collect(),
    );
    std::env::set_var("HOME", root.path());
    std::env::set_var("XDG_RUNTIME_DIR", root.path());
    std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
    std::env::remove_var("SANKASI_NO_XWAYLAND");
    std::env::remove_var("DISPLAY");
    let mut state = state(1);
    let mut socket = WaylandSocket::bind_with_output(&state.output).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let display = loop {
        pump(&mut socket, &mut state);
        if let Ok(text) = std::fs::read_to_string(xwayland_display_file(root.path())) {
            if let Some(display) = text.lines().next().filter(|s| s.starts_with(':')) {
                break display.to_string();
            }
        }
        assert!(Instant::now() < deadline, "real XWayland must start");
        std::thread::sleep(Duration::from_millis(5));
    };
    let log = root.path().join("xterm.log");
    let mut client = Client(
        Command::new("/usr/bin/xterm")
            .env("DISPLAY", display)
            .args([
                "-title",
                "BL1338 real X11",
                "-geometry",
                "48x12+80+120",
                "-e",
                "/bin/sh",
                "-c",
                "printf 'BL1338 real XWayland client\n'; exec /bin/sleep 60",
            ])
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    let id = loop {
        pump(&mut socket, &mut state);
        if let Some(id) = state.windows.iter().find_map(|(id, w)| {
            (sankasi_compositor::xwayland::is_x11_window(*id)
                && w.title == "BL1338 real X11"
                && w.client_pixels.is_some())
            .then_some(*id)
        }) {
            break id;
        }
        assert!(
            client.0.try_wait().unwrap().is_none() && Instant::now() < deadline,
            "xterm must map real client pixels: {}",
            std::fs::read_to_string(&log).unwrap()
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(
        state.windows[&id].chrome,
        "X11 registration must supply SSD"
    );
    assert_pixels(&mut state, id, 1, "xwayland-normal");
    windows::set_focus(&mut state, Some(id));
    state.pending_maximize_toggle.push(id);
    socket.apply_maximize_toggles(&mut state);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !state.windows[&id].maximized {
        pump(&mut socket, &mut state);
        assert!(Instant::now() < deadline);
    }
    assert_eq!(
        state.windows[&id].geometry,
        windows::maximized_rect(&state, true),
        "XWayland maximize must resize the real frame, not only set its flag"
    );
    let want = windows::maximized_rect(&state, true);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        pump(&mut socket, &mut state);
        let window = &state.windows[&id];
        if window
            .client_pixels
            .as_ref()
            .is_some_and(|pixels| pixels.width == want.width && pixels.height == want.height)
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the real X11 client must receive and paint the maximized size"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(state.windows[&id].geometry, want);
    assert_pixels(&mut state, id, 1, "xwayland-maximized");
}
