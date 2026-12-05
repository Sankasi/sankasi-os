//! Real grim processes capturing an isolated two-output compositor.
use sankasi_compositor::{
    screencopy_protocol, shell,
    state::{
        ClientBufferPixels, CompositorState, OutputConfig, OutputId, OutputInfo, Rect, WindowId,
    },
    wayland_socket::WaylandSocket,
    windows,
};
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Environment {
    previous: Vec<(&'static str, Option<std::ffi::OsString>)>,
    allowed: bool,
    _dir: tempfile::TempDir,
}
impl Environment {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut previous = Vec::new();
        for (key, value) in [
            ("HOME", dir.path().as_os_str()),
            ("XDG_CONFIG_HOME", dir.path().as_os_str()),
            ("XDG_RUNTIME_DIR", dir.path().as_os_str()),
            ("SANKASI_NO_XWAYLAND", std::ffi::OsStr::new("1")),
            (
                "SANKASI_WAYLAND_SOCKET",
                std::ffi::OsStr::new("bl629-wayland"),
            ),
        ] {
            previous.push((key, sankasi_env::var_os(key)));
            std::env::set_var(key, value);
        }
        let allowed = screencopy_protocol::user_screencopy();
        screencopy_protocol::set_user_screencopy(true);
        Self {
            previous,
            allowed,
            _dir: dir,
        }
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        screencopy_protocol::set_user_screencopy(self.allowed);
        for (key, value) in &self.previous {
            if let Some(value) = value {
                std::env::set_var(key, value);
            } else {
                std::env::remove_var(key);
            }
        }
    }
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}
fn state(scale: f64) -> (CompositorState, WaylandSocket) {
    let config = OutputConfig {
        name: "left".into(),
        physical_size: ((640.0 * scale) as u32, (480.0 * scale) as u32),
        scale,
        ..Default::default()
    };
    let right = OutputConfig {
        name: "right".into(),
        physical_size: ((400.0 * scale) as u32, (300.0 * scale) as u32),
        scale,
        ..Default::default()
    };
    let mut s = CompositorState::new(config.clone());
    s.outputs.push(OutputInfo {
        id: OutputId(9),
        config: right.clone(),
        position: (640, -80),
        active: true,
        primary: false,
    });
    s.display_modes.reduced_motion = true;
    s.display_modes.reduced_transparency = true;
    s.cursor_position = (12.0, 12.0);
    for (index, origin) in [(0, (0, 0)), (1, (640, -80))] {
        let id = WindowId(index as u64 + 1);
        let geometry = Rect {
            x: origin.0 + 40,
            y: origin.1 + 60,
            width: 320,
            height: 200,
        };
        windows::add_window(&mut s, id, "grim pattern".into(), geometry, "bl629".into());
        let w = s.windows.get_mut(&id).unwrap();
        w.geometry = geometry;
        w.chrome = false;
        w.maximized = false;
        w.ssd_radius = 0;
        let mut pixels = Vec::new();
        for y in 0..200 {
            for x in 0..320 {
                pixels.extend_from_slice(&[
                    (30 + (x * 7) % 200) as u8,
                    (30 + (y * 5) % 200) as u8,
                    if index == 0 { 60 } else { 200 },
                    255,
                ]);
            }
        }
        w.client_pixels = Some(ClientBufferPixels {
            width: 320,
            height: 200,
            scale: 1,
            pixels,
        });
        s.window_output.insert(id, index);
    }
    s.motion.active.clear();
    let mut socket = WaylandSocket::bind_with_output(&config).unwrap();
    socket.add_output(&right, (640, -80));
    (s, socket)
}
fn grim(
    s: &mut CompositorState,
    socket: &mut WaylandSocket,
    scale: f64,
    output: usize,
    region: Option<(i32, i32, u32, u32)>,
    path: &Path,
) -> bool {
    grim_as(s, socket, scale, output, region, path, true)
}
// Positive raw-capture fixtures represent the explicitly enabled trusted
// diagnostic service. Ordinary apps use the portal, verified separately below.
fn grim_as(
    s: &mut CompositorState,
    socket: &mut WaylandSocket,
    scale: f64,
    output: usize,
    region: Option<(i32, i32, u32, u32)>,
    path: &Path,
    trusted: bool,
) -> bool {
    let mut command = Command::new("grim");
    command
        .env("WAYLAND_DISPLAY", socket.socket_path())
        .args(["-c", "-s", &scale.to_string()]);
    if let Some((x, y, w, h)) = region {
        command.args(["-g", &format!("{x},{y} {w}x{h}")]);
    } else {
        command.args(["-o", &format!("sankasi-output-{output}")]);
    }
    use std::os::{fd::AsRawFd, unix::process::CommandExt};
    let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
    socket.insert_client_as_for_tests(server, trusted, false).unwrap();
    let fd = client.as_raw_fd();
    command.env("WAYLAND_SOCKET", fd.to_string());
    // SAFETY: only clear CLOEXEC on this fixture's pre-opened Wayland socket.
    unsafe {
        command.pre_exec(move || {
            if libc::fcntl(fd, libc::F_SETFD, 0) == -1 { return Err(std::io::Error::last_os_error()); }
            Ok(())
        });
    }
    let mut child = Process(
        command
            .arg(path)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("real grim must be installed"),
    );
    drop(client);
    let start = Instant::now();
    loop {
        socket.poll_clients(s).unwrap();
        if let Some(status) = child.0.try_wait().unwrap() {
            use std::io::Read;
            let mut error = String::new();
            child
                .0
                .stderr
                .take()
                .unwrap()
                .read_to_string(&mut error)
                .unwrap();
            eprintln!("grim scale={scale} output={output} region={region:?}: {status} {error}");
            return status.success();
        }
        assert!(start.elapsed() < Duration::from_secs(10), "grim timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
}
#[test]
#[serial_test::serial(bl629)]
fn bl629_real_grim_full_region_and_window_crops_match_both_outputs_at_all_scales() {
    let _environment = Environment::new();
    let evidence = PathBuf::from(std::env::temp_dir()).join("bl629-real-grim-dev");
    std::fs::create_dir_all(&evidence).unwrap();
    for scale in [1.0, 1.25, 2.0] {
        let (mut s, mut socket) = state(scale);
        for output in 0..2 {
            let old = if output == 0 {
                None
            } else {
                s.enter_output_view(output)
            };
            let expected = shell::capture_screenshot(&s).unwrap();
            let size = s.output.physical_size;
            if let Some(old) = old {
                s.leave_output_view(old);
            }
            let path = evidence.join(format!("full-{scale}-{output}.png"));
            assert!(grim(&mut s, &mut socket, scale, output, None, &path));
            let full = image::open(&path).unwrap().to_rgba8();
            assert_eq!(full.dimensions(), size);
            assert!(
                full.as_raw() == &expected,
                "real grim full output {output} scale {scale}: {} differing channels",
                full.as_raw()
                    .iter()
                    .zip(&expected)
                    .filter(|(a, b)| a != b)
                    .count()
            );
            let origin = if output == 0 { (0, 0) } else { (640, -80) };
            for (kind, (x, y, w, h)) in [
                ("region", (80, 100, 160, 100)),
                ("window", (40, 60, 320, 200)),
            ] {
                let path = evidence.join(format!("{kind}-{scale}-{output}.png"));
                assert!(grim(
                    &mut s,
                    &mut socket,
                    scale,
                    output,
                    Some((origin.0 + x, origin.1 + y, w, h)),
                    &path
                ));
                let crop = image::open(&path).unwrap().to_rgba8();
                let expected = image::imageops::crop_imm(
                    &full,
                    (x as f64 * scale) as u32,
                    (y as f64 * scale) as u32,
                    (w as f64 * scale) as u32,
                    (h as f64 * scale) as u32,
                )
                .to_image();
                assert_eq!(crop.dimensions(), expected.dimensions());
                assert!(
                    crop.as_raw() == expected.as_raw(),
                    "{kind}: scale {scale}, output {output} logical crop differs in {} channels",
                    crop.as_raw()
                        .iter()
                        .zip(expected.as_raw())
                        .filter(|(a, b)| a != b)
                        .count()
                );
            }
        }
        if scale == 1.25 {
            let mut updated = s.outputs[1].config.clone();
            updated.scale = 2.0;
            updated.physical_size = (800, 600);
            s.outputs[1].config = updated.clone();
            assert!(socket.set_secondary_output(&updated));
            let view = s.enter_output_view(1).unwrap();
            let expected = shell::capture_screenshot(&s).unwrap();
            s.leave_output_view(view);
            let path = evidence.join("live-right-2.png");
            assert!(grim(&mut s, &mut socket, 2.0, 1, None, &path));
            let image = image::open(&path).unwrap().to_rgba8();
            assert_eq!(image.dimensions(), (800, 600));
            assert!(
                image.as_raw() == &expected,
                "live secondary scale/mode change must update capture dimensions and pixels"
            );
        }
        screencopy_protocol::set_user_screencopy(false);
        let denied = evidence.join(format!("denied-{scale}.png"));
        let _ = std::fs::remove_file(&denied);
        assert!(
            !grim(&mut s, &mut socket, scale, 0, None, &denied),
            "opt-out must still deny real grim"
        );
        assert!(!denied.exists(), "denied captures cannot create a PNG");
        screencopy_protocol::set_user_screencopy(true);
    }
}

#[test]
#[serial_test::serial(bl629)]
// This socket is registered as the untrusted parent BEFORE execing grim.
// BL1337 permits installed grim to open its own public connection; exec must
// never promote the identity already attached to an inherited untrusted fd.
fn bl473_real_untrusted_grim_is_denied_even_with_diagnostic_opt_in() {
    let _environment = Environment::new();
    let (mut state, mut socket) = state(1.0);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("forbidden.png");
    assert!(!grim_as(&mut state, &mut socket, 1.0, 0, None, &path, false));
    assert!(!path.exists(), "an app cannot obtain pixels from the diagnostic opt-in");
}

mod protocol {
    use wayland_client::protocol::{wl_buffer, wl_output, wl_registry, wl_shm, wl_shm_pool};
    use wayland_client::{Connection, Dispatch, QueueHandle};
    use wayland_protocols_wlr::screencopy::v1::client::{
        zwlr_screencopy_frame_v1 as frame, zwlr_screencopy_manager_v1 as manager,
    };
    #[derive(Default)]
    struct Client {
        wanted_output: usize,
        outputs_seen: usize,
        manager: Option<manager::ZwlrScreencopyManagerV1>,
        output: Option<wl_output::WlOutput>,
        shm: Option<wl_shm::WlShm>,
        size: Option<(u32, u32, u32)>,
        ready: bool,
        failed: bool,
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
                name,
                interface,
                version,
            } = e
            {
                match interface.as_str() {
                    "zwlr_screencopy_manager_v1" => {
                        s.manager = Some(r.bind(name, version.min(3), q, ()))
                    }
                    "wl_output" => {
                        if s.outputs_seen == s.wanted_output {
                            s.output = Some(r.bind(name, version.min(4), q, ()));
                        }
                        s.outputs_seen += 1;
                    }
                    "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                    _ => {}
                }
            }
        }
    }
    impl Dispatch<frame::ZwlrScreencopyFrameV1, ()> for Client {
        fn event(
            s: &mut Self,
            _: &frame::ZwlrScreencopyFrameV1,
            e: frame::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match e {
                frame::Event::Buffer {
                    width,
                    height,
                    stride,
                    ..
                } => s.size = Some((width, height, stride)),
                frame::Event::Ready { .. } => s.ready = true,
                frame::Event::Failed => s.failed = true,
                _ => {}
            }
        }
    }
    wayland_client::delegate_noop!(Client: ignore wl_output::WlOutput);
    wayland_client::delegate_noop!(Client: ignore wl_shm::WlShm);
    wayland_client::delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
    wayland_client::delegate_noop!(Client: ignore wl_buffer::WlBuffer);
    wayland_client::delegate_noop!(Client: ignore manager::ZwlrScreencopyManagerV1);

    pub fn capture(
        socket: std::os::unix::net::UnixStream,
        output: usize,
        region: Option<(i32, i32, i32, i32)>,
    ) -> Option<(u32, u32, Vec<u8>)> {
        use std::os::{fd::AsFd, unix::fs::FileExt};
        let conn = Connection::from_socket(socket).unwrap();
        let mut q = conn.new_event_queue();
        let handle = q.handle();
        conn.display().get_registry(&handle, ());
        let mut s = Client {
            wanted_output: output,
            ..Default::default()
        };
        q.roundtrip(&mut s).unwrap();
        let mgr = s.manager.clone().unwrap();
        let out = s.output.clone().unwrap();
        let frame = if let Some((x, y, w, h)) = region {
            mgr.capture_output_region(0, &out, x, y, w, h, &handle, ())
        } else {
            mgr.capture_output(0, &out, &handle, ())
        };
        q.roundtrip(&mut s).unwrap();
        if s.failed {
            return None;
        }
        let (w, h, stride) = s.size.unwrap();
        let len = (stride * h) as usize;
        let file = tempfile::tempfile().unwrap();
        file.set_len(len as u64).unwrap();
        let pool = s
            .shm
            .as_ref()
            .unwrap()
            .create_pool(file.as_fd(), len as i32, &handle, ());
        let buffer = pool.create_buffer(
            0,
            w as i32,
            h as i32,
            stride as i32,
            wl_shm::Format::Argb8888,
            &handle,
            (),
        );
        frame.copy(&buffer);
        while !s.ready && !s.failed {
            q.roundtrip(&mut s).unwrap();
        }
        assert!(s.ready && !s.failed);
        let mut rgba = vec![0; len];
        file.read_exact_at(&mut rgba, 0).unwrap();
        for pixel in rgba.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        Some((w, h, rgba))
    }

    pub fn mixed_copy(
        socket: std::os::unix::net::UnixStream,
        stage: std::sync::mpsc::Sender<()>,
        ack: std::sync::mpsc::Receiver<()>,
    ) -> (Vec<u8>, Vec<u8>) {
        use std::{
            io::Write,
            os::{fd::AsFd, unix::fs::FileExt},
        };
        let conn = Connection::from_socket(socket).unwrap();
        let mut q = conn.new_event_queue();
        let handle = q.handle();
        conn.display().get_registry(&handle, ());
        let mut s = Client::default();
        q.roundtrip(&mut s).unwrap();
        let mgr = s.manager.clone().expect("screencopy global");
        let output = s.output.clone().unwrap();
        let shm = s.shm.clone().unwrap();
        let accepted = mgr.capture_output(0, &output, &handle, ());
        q.roundtrip(&mut s).unwrap();
        stage.send(()).unwrap();
        ack.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        let denied = mgr.capture_output(0, &output, &handle, ());
        q.roundtrip(&mut s).unwrap();
        let (w, h, stride) = s.size.unwrap();
        let len = (stride * h) as usize;
        let mut allowed_file = tempfile::tempfile().unwrap();
        let mut denied_file = tempfile::tempfile().unwrap();
        allowed_file.write_all(&vec![0x55; len]).unwrap();
        denied_file.write_all(&vec![0xa5; len]).unwrap();
        let pool1 = shm.create_pool(allowed_file.as_fd(), len as i32, &handle, ());
        let pool2 = shm.create_pool(denied_file.as_fd(), len as i32, &handle, ());
        let b1 = pool1.create_buffer(
            0,
            w as i32,
            h as i32,
            stride as i32,
            wl_shm::Format::Argb8888,
            &handle,
            (),
        );
        let b2 = pool2.create_buffer(
            0,
            w as i32,
            h as i32,
            stride as i32,
            wl_shm::Format::Argb8888,
            &handle,
            (),
        );
        // Both requests are in one wire batch: denial must survive a simultaneous allowed capture.
        accepted.copy(&b1);
        denied.copy(&b2);
        conn.flush().unwrap();
        while !(s.ready && s.failed) {
            q.roundtrip(&mut s).unwrap();
        }
        let mut yes = vec![0; len];
        let mut no = vec![0; len];
        allowed_file.read_exact_at(&mut yes, 0).unwrap();
        denied_file.read_exact_at(&mut no, 0).unwrap();
        (yes, no)
    }
}
#[test]
#[serial_test::serial(bl629)]
fn bl629_denied_buffer_stays_untouched_when_allowed_and_denied_copies_share_a_batch() {
    let _environment = Environment::new();
    let (mut s, mut socket) = state(1.0);
    let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
    socket
        .insert_client_as_for_tests(server, true, false)
        .unwrap();
    let (stage_tx, stage_rx) = std::sync::mpsc::channel();
    let (ack_tx, ack_rx) = std::sync::mpsc::channel();
    let client = std::thread::spawn(move || protocol::mixed_copy(client, stage_tx, ack_rx));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !client.is_finished() {
        socket.poll_clients(&mut s).unwrap();
        if stage_rx.try_recv().is_ok() {
            screencopy_protocol::set_user_screencopy(false);
            ack_tx.send(()).unwrap();
        }
        assert!(Instant::now() < deadline, "mixed capture client timed out");
    }
    let (allowed, denied) = client.join().unwrap();
    assert!(
        allowed.iter().any(|b| *b != 0x55),
        "allowed frame must actually receive composed pixels"
    );
    assert!(
        denied.iter().all(|b| *b == 0xa5),
        "denied SHM must never receive screen pixels, including in a mixed batch"
    );
}

#[test]
#[serial_test::serial(bl629)]
fn bl629_native_regions_use_physical_buffers_clip_edges_and_respect_cursor_opt_out() {
    let _environment = Environment::new();
    for scale in [1.0, 1.25, 2.0] {
        let (mut s, mut socket) = state(scale);
        for output in 0..2 {
            let original = s.cursor_position;
            s.cursor_position = (-1_000_000.0, -1_000_000.0);
            let view = if output == 0 {
                None
            } else {
                s.enter_output_view(output)
            };
            let full = shell::capture_screenshot(&s).unwrap();
            let (pw, ph) = s.output.physical_size;
            if let Some(view) = view {
                s.leave_output_view(view);
            }
            s.cursor_position = original;
            let (lw, lh) = if output == 0 { (640, 480) } else { (400, 300) };
            let cases = [
                (None, Some((0, 0, pw, ph))),
                (
                    Some((80, 100, 160, 100)),
                    Some((
                        (80.0 * scale) as u32,
                        (100.0 * scale) as u32,
                        (160.0 * scale) as u32,
                        (100.0 * scale) as u32,
                    )),
                ),
                (
                    Some((-4, -4, 8, 8)),
                    Some((0, 0, (4.0 * scale) as u32, (4.0 * scale) as u32)),
                ),
                (
                    Some((lw - 2, lh - 2, 10, 10)),
                    Some((
                        ((lw - 2) as f64 * scale).floor() as u32,
                        ((lh - 2) as f64 * scale).floor() as u32,
                        (2.0 * scale).ceil() as u32,
                        (2.0 * scale).ceil() as u32,
                    )),
                ),
                (Some((lw, 0, 1, 1)), None),
                (Some((0, 0, 0, 1)), None),
            ];
            for (region, expected) in cases {
                let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
                socket
                    .insert_client_as_for_tests(server, true, false)
                    .unwrap();
                let client = std::thread::spawn(move || protocol::capture(client, output, region));
                let deadline = Instant::now() + Duration::from_secs(10);
                while !client.is_finished() {
                    socket.poll_clients(&mut s).unwrap();
                    assert!(Instant::now() < deadline, "region client timed out");
                }
                let result = client.join().unwrap();
                assert_eq!(
                    s.cursor_position, original,
                    "capture must not move the user's pointer"
                );
                if let Some((x, y, w, h)) = expected {
                    let (actual_w, actual_h, pixels) = result.expect("valid region must capture");
                    assert_eq!(
                        (actual_w, actual_h),
                        (w, h),
                        "physical SHM dimensions at {scale}, {region:?}"
                    );
                    let reference = image::RgbaImage::from_raw(pw, ph, full.clone()).unwrap();
                    let crop = image::imageops::crop_imm(&reference, x, y, w, h).to_image();
                    assert!(pixels==*crop.as_raw(),"native region {region:?} at scale {scale} output {output} differs from composed crop");
                } else {
                    assert!(
                        result.is_none(),
                        "empty/outside region must fail instead of returning uninitialized pixels"
                    );
                }
            }
        }
    }
}

#[test]
#[serial_test::serial(bl629)]
fn bl673_real_grim_captures_the_open_switcher_and_preserves_consent_at_all_scales() {
    let _environment = Environment::new();
    let evidence = PathBuf::from(std::env::temp_dir()).join("bl673-real-grim-dev");
    std::fs::create_dir_all(&evidence).unwrap();
    for scale in [1.0, 1.25, 2.0] {
        let (mut s, mut socket) = state(scale);
        let before = shell::capture_screenshot(&s).unwrap();
        windows::set_focus(&mut s, Some(WindowId(1)));
        windows::switcher_step(&mut s, false, false);
        let switcher = s.switcher.clone().expect("switcher must actually be open");
        let focus = s.focused_window;
        let expected = shell::capture_screenshot(&s).unwrap();
        assert!(
            before.iter().zip(&expected).filter(|(a, b)| a != b).count() > 500,
            "expected frame must contain the visible switcher overlay"
        );
        let path = evidence.join(format!("switcher-{scale}.png"));
        assert!(grim(&mut s, &mut socket, scale, 0, None, &path));
        let full = image::open(&path).unwrap().to_rgba8();
        assert_eq!(full.dimensions(), s.output.physical_size);
        assert_eq!(
            full.as_raw(),
            &expected,
            "real grim must include the complete switcher overlay at scale {scale}"
        );
        assert_eq!(
            s.switcher,
            Some(switcher.clone()),
            "capture cannot dismiss or advance the switcher"
        );
        assert_eq!(s.focused_window, focus);
        screencopy_protocol::set_user_screencopy(false);
        let denied = evidence.join(format!("denied-switcher-{scale}.png"));
        assert!(
            !grim(&mut s, &mut socket, scale, 0, None, &denied),
            "an open switcher must not bypass capture consent"
        );
        assert!(!denied.exists(), "denied grim must not save pixels");
        assert_eq!(s.switcher, Some(switcher));
        screencopy_protocol::set_user_screencopy(true);
    }
}
