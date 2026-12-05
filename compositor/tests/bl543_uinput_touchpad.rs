//! Real virtual touchpad -> kernel evdev -> libinput -> production conversion ->
//! compositor input routing. The fixture owns/destroys only its uinput device.
#![cfg(all(feature = "wayland", target_os = "linux"))]
use sankasi_compositor::{
    input::{touchpad::collect_gesture, CollectedEvent, InputSeat, SwipePhase},
    state::{CompositorState, OutputConfig, PendingPointerEvent, ScrollEvent, ScrollSource},
    windows,
};
use std::{
    fs::{File, OpenOptions},
    io::Write,
    os::fd::{AsRawFd, OwnedFd},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const fn ioctl(dir: u32, nr: u32, size: usize) -> libc::c_ulong {
    ((dir << 30) | ((size as u32) << 16) | (b'U' as u32) << 8 | nr) as libc::c_ulong
}
#[repr(C)]
struct Id {
    bus: u16,
    vendor: u16,
    product: u16,
    version: u16,
}
#[repr(C)]
struct Setup {
    id: Id,
    name: [u8; 80],
    effects: u32,
}
#[repr(C)]
struct AbsInfo {
    value: i32,
    min: i32,
    max: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}
#[repr(C)]
struct AbsSetup {
    code: u16,
    pad: u16,
    info: AbsInfo,
}
#[repr(C)]
struct Event {
    time: libc::timeval,
    kind: u16,
    code: u16,
    value: i32,
}
// Keep headless test devices off every other builder's default seat.
struct PrivateSeatRule {
    path: PathBuf,
    seat: String,
}
impl PrivateSeatRule {
    fn new(name: &str, nonce: u128) -> Self {
        std::fs::create_dir_all("/run/udev/rules.d").unwrap();
        let seat = format!("sankasi-bl543-{}-{nonce}", std::process::id());
        let path = PathBuf::from(format!("/run/udev/rules.d/99-{seat}.rules"));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        let rule = Self { path, seat };
        writeln!(
            file,
            r#"SUBSYSTEM=="input", ATTRS{{name}}=="{name}", ENV{{ID_SEAT}}="{}""#,
            rule.seat
        )
        .unwrap();
        file.sync_all().unwrap();
        assert!(std::process::Command::new("udevadm")
            .args(["control", "--reload-rules"])
            .status()
            .unwrap()
            .success());
        rule
    }
}
impl Drop for PrivateSeatRule {
    fn drop(&mut self) {
        if std::fs::remove_file(&self.path).is_ok() {
            let _ = std::process::Command::new("udevadm")
                .args(["control", "--reload-rules"])
                .status();
        }
    }
}
struct Touchpad {
    fd: File,
    node: PathBuf,
    fingers: usize,
    private_seat: PrivateSeatRule,
}
impl Touchpad {
    fn new() -> Self {
        let fd = OpenOptions::new().write(true).open("/dev/uinput").expect(
            "uinput is required; run this fixture with device permissions or passwordless sudo",
        );
        let bit = |nr, value: i32| {
            assert!(
                unsafe { libc::ioctl(fd.as_raw_fd(), ioctl(1, nr, 4), value) } >= 0,
                "uinput bit {nr}/{value}: {}",
                std::io::Error::last_os_error()
            );
        };
        for event in [0, 1, 3] {
            bit(100, event);
        }
        for key in [0x110, 0x14a, 0x145, 0x14d, 0x14e, 0x14f, 0x148] {
            bit(101, key);
        }
        for prop in [0, 2] {
            bit(110, prop);
        }
        for (code, max, res) in [
            (0, 4000, 40),
            (1, 2500, 40),
            (47, 4, 0),
            (53, 4000, 40),
            (54, 2500, 40),
            (57, 65535, 0),
        ] {
            bit(103, code);
            let abs = AbsSetup {
                code: code as u16,
                pad: 0,
                info: AbsInfo {
                    value: 0,
                    min: 0,
                    max,
                    fuzz: 0,
                    flat: 0,
                    resolution: res,
                },
            };
            assert!(
                unsafe {
                    libc::ioctl(
                        fd.as_raw_fd(),
                        ioctl(1, 4, std::mem::size_of::<AbsSetup>()),
                        &abs,
                    )
                } >= 0,
                "set absolute axis: {}",
                std::io::Error::last_os_error()
            );
        }
        let mut setup = Setup {
            id: Id {
                bus: 0x18,
                vendor: 0x06cb,
                product: 0x1234,
                version: 1,
            },
            name: [0; 80],
            effects: 0,
        };
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let name = format!("Sankasi BL543 private {}-{nonce}", std::process::id());
        let private_seat = PrivateSeatRule::new(&name, nonce);
        setup.name[..name.len()].copy_from_slice(name.as_bytes());
        assert!(
            unsafe {
                libc::ioctl(
                    fd.as_raw_fd(),
                    ioctl(1, 3, std::mem::size_of::<Setup>()),
                    &setup,
                )
            } >= 0,
            "device setup: {}",
            std::io::Error::last_os_error()
        );
        assert!(
            unsafe { libc::ioctl(fd.as_raw_fd(), ioctl(0, 1, 0)) } >= 0,
            "device create: {}",
            std::io::Error::last_os_error()
        );
        let mut fixture = Self {
            fd,
            node: PathBuf::new(),
            fingers: 0,
            private_seat,
        };
        let mut name = [0u8; 128];
        assert!(
            unsafe {
                libc::ioctl(
                    fixture.fd.as_raw_fd(),
                    ioctl(2, 44, name.len()),
                    name.as_mut_ptr(),
                )
            } >= 0
        );
        let sysname =
            std::str::from_utf8(&name[..name.iter().position(|b| *b == 0).unwrap()]).unwrap();
        let sys = PathBuf::from("/sys/class/input").join(sysname);
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Ok(entries) = std::fs::read_dir(&sys) {
                if let Some(event) = entries
                    .flatten()
                    .find(|e| e.file_name().to_string_lossy().starts_with("event"))
                {
                    let node = PathBuf::from("/dev/input").join(event.file_name());
                    if node.exists() {
                        fixture.node = node;
                        break;
                    }
                }
            }
            assert!(
                Instant::now() < deadline,
                "virtual touchpad evdev node did not appear"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let status = std::process::Command::new("udevadm")
            .args(["settle", "--timeout=5"])
            .status()
            .expect("udevadm is required for libinput device classification");
        assert!(status.success());
        let properties = std::process::Command::new("udevadm")
            .args(["info", "--query=property", "--name"]).arg(&fixture.node).output().unwrap();
        assert!(properties.status.success());
        let expected = format!("ID_SEAT={}", fixture.private_seat.seat);
        assert!(String::from_utf8_lossy(&properties.stdout).lines().any(|line| line == expected),
            "the headless pad must belong to its own seat before replay");
        fixture
    }
    fn emit(&mut self, kind: u16, code: u16, value: i32) {
        let event = Event {
            time: libc::timeval {
                tv_sec: 0,
                tv_usec: 0,
            },
            kind,
            code,
            value,
        };
        let bytes = unsafe {
            std::slice::from_raw_parts(
                (&event as *const Event).cast::<u8>(),
                std::mem::size_of::<Event>(),
            )
        };
        self.fd.write_all(bytes).unwrap();
    }
    fn down(&mut self, points: &[(i32, i32)]) {
        self.fingers = points.len();
        for (slot, _) in points.iter().enumerate() {
            self.emit(3, 47, slot as i32);
            self.emit(3, 57, 100 + slot as i32);
        }
        self.emit(1, 0x14a, 1);
        for (count, code) in [(1, 0x145), (2, 0x14d), (3, 0x14e), (4, 0x14f)] {
            self.emit(1, code, (count == points.len()) as i32);
        }
        self.motion(points);
    }
    fn motion(&mut self, points: &[(i32, i32)]) {
        for (slot, (x, y)) in points.iter().enumerate() {
            self.emit(3, 47, slot as i32);
            self.emit(3, 53, *x);
            self.emit(3, 54, *y);
        }
        self.emit(3, 0, points[0].0);
        self.emit(3, 1, points[0].1);
        self.emit(0, 0, 0);
    }
    fn up(&mut self) {
        for slot in 0..self.fingers {
            self.emit(3, 47, slot as i32);
            self.emit(3, 57, -1);
        }
        self.emit(1, 0x14a, 0);
        for code in [0x145, 0x14d, 0x14e, 0x14f] {
            self.emit(1, code, 0);
        }
        self.emit(0, 0, 0);
        self.fingers = 0;
    }
}
impl Drop for Touchpad {
    fn drop(&mut self) {
        unsafe {
            libc::ioctl(self.fd.as_raw_fd(), ioctl(0, 2, 0));
        }
    }
}
struct Devices;
impl input::LibinputInterface for Devices {
    fn open_restricted(&mut self, path: &Path, flags: i32) -> Result<OwnedFd, i32> {
        rustix::fs::open(
            path,
            rustix::fs::OFlags::from_bits_truncate(flags as u32),
            rustix::fs::Mode::empty(),
        )
        .map_err(|e| e.raw_os_error())
    }
    fn close_restricted(&mut self, fd: OwnedFd) {
        drop(fd);
    }
}
fn pump(li: &mut input::Libinput, seat: &mut InputSeat, state: &mut CompositorState) {
    use input::event::pointer::{Axis, PointerScrollEvent};
    std::thread::sleep(Duration::from_millis(12));
    li.dispatch().unwrap();
    let mut events = Vec::new();
    for event in li {
        match event {
            input::Event::Gesture(g) => {
                if let Some(e) = collect_gesture(g) {
                    events.push(e);
                }
            }
            input::Event::Pointer(input::event::PointerEvent::ScrollFinger(e)) => {
                let value = |a| e.has_axis(a).then(|| e.scroll_value(a));
                events.push(CollectedEvent::Scroll(ScrollEvent {
                    source: ScrollSource::Finger,
                    v: value(Axis::Vertical),
                    h: value(Axis::Horizontal),
                    v120: None,
                    h120: None,
                }));
            }
            _ => {}
        }
    }
    seat.device_events(events, state);
}
#[test]
fn bl543_real_uinput_touchpad_swipes_pinches_and_scrolls_through_libinput() {
    if unsafe { libc::geteuid() } != 0 {
        let output = std::process::Command::new("sudo")
            .arg("-n")
            .arg(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bl543_real_uinput_touchpad_swipes_pinches_and_scrolls_through_libinput",
                "--nocapture",
                "--test-threads=1",
            ])
            .output()
            .expect("root-only uinput fixture requires sudo or device access");
        eprintln!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.status.success(), "real uinput child fixture failed");
        return;
    }
    let mut pad = Touchpad::new();
    let mut li = input::Libinput::new_from_path(Devices);
    let device = li
        .path_add_device(pad.node.to_str().unwrap())
        .expect("libinput must recognize the real virtual touchpad");
    assert!(device.has_capability(input::DeviceCapability::Gesture));
    let mut state = CompositorState::new(OutputConfig {
        physical_size: (1920, 1080),
        ..Default::default()
    });
    while state.pane.workspaces().len() < 2 {
        windows::add_workspace(&mut state);
    }
    let mut seat = InputSeat::new_test(1920, 1080);
    pump(&mut li, &mut seat, &mut state);
    pad.down(&[(1100, 1000), (1900, 1200), (2700, 1000)]);
    for _ in 0..5 {
        pump(&mut li, &mut seat, &mut state);
    }
    for step in 1..=45 {
        pad.motion(&[
            (1100 - step * 25, 1000),
            (1900 - step * 25, 1200),
            (2700 - step * 25, 1000),
        ]);
        pump(&mut li, &mut seat, &mut state);
    }
    pad.up();
    for _ in 0..12 {
        pump(&mut li, &mut seat, &mut state);
    }
    assert_eq!(
        state.pane.active_workspace(),
        1,
        "real three-finger swipe must switch workspace"
    );
    pad.down(&[(1400, 1200), (2600, 1200)]);
    for _ in 0..5 {
        pump(&mut li, &mut seat, &mut state);
    }
    for step in 1..=40 {
        pad.motion(&[(1400 - step * 15, 1200), (2600 + step * 15, 1200)]);
        pump(&mut li, &mut seat, &mut state);
    }
    pad.up();
    for _ in 0..12 {
        pump(&mut li, &mut seat, &mut state);
    }
    let pinches = &state.pending_pinch_events;
    assert!(pinches
        .iter()
        .any(|e| e.phase == SwipePhase::Begin && e.fingers == 2));
    assert!(
        pinches
            .iter()
            .any(|e| e.phase == SwipePhase::Update && e.scale > 1.2),
        "actual pinch must retain zoom scale: {pinches:?}"
    );
    assert!(pinches
        .iter()
        .any(|e| e.phase == SwipePhase::End && !e.cancelled));
    let pinch_count = pinches.len();
    pad.down(&[(1500, 1000), (2500, 1000)]);
    for _ in 0..5 {
        pump(&mut li, &mut seat, &mut state);
    }
    for step in 1..=40 {
        pad.motion(&[(1500, 1000 + step * 12), (2500, 1000 + step * 12)]);
        pump(&mut li, &mut seat, &mut state);
    }
    pad.up();
    for _ in 0..12 {
        pump(&mut li, &mut seat, &mut state);
    }
    assert!(state.pending_pointer_events.iter().any(|e|matches!(e,PendingPointerEvent::Axis(s,_,_,_) if s.source==ScrollSource::Finger && s.v.is_some_and(|v|v.abs()>0.0))),"real two-finger scroll must reach the window input queue");
    eprintln!(
        "BL543: actual uinput/libinput workspace={}, {} pinch packets and {} pointer packets",
        state.pane.active_workspace(),
        pinch_count,
        state.pending_pointer_events.len()
    );
}

struct ClientChild(std::process::Child);
impl Drop for ClientChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn pump_client(
    li: &mut input::Libinput,
    seat: &mut InputSeat,
    state: &mut CompositorState,
    socket: &mut sankasi_compositor::wayland_socket::WaylandSocket,
) {
    pump(li, seat, state);
    socket.poll_clients(state).unwrap();
    socket.deliver_pointer_events(state);
    socket.send_frame_callbacks(None, &[]);
}
fn blue_pixels(state: &CompositorState, id: sankasi_compositor::state::WindowId) -> usize {
    let frame = sankasi_compositor::shell::capture_screenshot(state).unwrap();
    let g = state.windows[&id].geometry;
    (g.y.max(0)..g.y + g.height as i32)
        .flat_map(|y| (g.x.max(0)..g.x + g.width as i32).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let i = (y as usize * 1920 + x as usize) * 4;
            let p = &frame[i..i + 4];
            p[2] > 150 && p[2] as u16 > 2 * p[0] as u16
        })
        .count()
}

#[test]
fn bl543_real_uinput_pinch_zooms_rendered_gtk_client_and_scroll_reaches_it() {
    if unsafe { libc::geteuid() } != 0 {
        let output = std::process::Command::new("sudo")
            .arg("-n")
            .arg(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bl543_real_uinput_pinch_zooms_rendered_gtk_client_and_scroll_reaches_it",
                "--nocapture",
                "--test-threads=1",
            ])
            .output()
            .expect("real uinput fixture requires sudo or device permissions");
        eprintln!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            output.status.success(),
            "real GTK uinput child fixture failed"
        );
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", dir.path());
    std::env::set_var("XDG_CONFIG_HOME", dir.path().join("config"));
    std::env::set_var("XDG_CACHE_HOME", dir.path().join("cache"));
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    std::env::set_var(
        "SANKASI_WAYLAND_SOCKET",
        format!("wayland-bl543-{}", std::process::id()),
    );
    let out = OutputConfig {
        physical_size: (1920, 1080),
        ..Default::default()
    };
    let mut state = CompositorState::new(out.clone());
    state.display_modes.reduced_motion = true;
    let mut socket =
        sankasi_compositor::wayland_socket::WaylandSocket::bind_with_output(&out).unwrap();
    let zoom_file = dir.path().join("drawn-zoom");
    let scroll_file = dir.path().join("scroll");
    let errors = dir.path().join("gtk-errors");
    let script = dir.path().join("zoom.c");
    let executable = dir.path().join("gtk-zoom");
    std::fs::write(&script, include_str!("../../tools/pc3/bl543-gesture-probe.c")).unwrap();
    let flags = std::process::Command::new("pkg-config")
        .args(["--cflags", "--libs", "gtk+-3.0"])
        .output()
        .unwrap();
    assert!(
        flags.status.success(),
        "GTK3 development libraries are required"
    );
    let flags = String::from_utf8(flags.stdout).unwrap();
    assert!(
        std::process::Command::new("cc")
            .arg(&script)
            .arg("-o")
            .arg(&executable)
            .args(flags.split_whitespace())
            .status()
            .unwrap()
            .success(),
        "compile real GTK client"
    );
    let _child = ClientChild(
        std::process::Command::new(&executable)
            .env("GDK_BACKEND", "wayland")
            .env("GDK_GL", "disable")
            .env("NO_AT_BRIDGE", "1")
            .env("GSETTINGS_BACKEND", "memory")
            .env("WAYLAND_DISPLAY", socket.socket_path().file_name().unwrap())
            .env("BL543_ZOOM_OUTPUT", &zoom_file)
            .env("BL543_SCROLL_OUTPUT", &scroll_file)
            .stdout(std::process::Stdio::null())
            .stderr(File::create(&errors).unwrap())
            .spawn()
            .expect("GTK3 is required for the real zoom client"),
    );
    let mut pad = Touchpad::new();
    let mut li = input::Libinput::new_from_path(Devices);
    li.path_add_device(pad.node.to_str().unwrap())
        .expect("libinput recognizes fixture");
    let mut seat = InputSeat::new_test(1920, 1080);
    let deadline = Instant::now() + Duration::from_secs(10);
    let id = loop {
        pump_client(&mut li, &mut seat, &mut state, &mut socket);
        if let Some((&id, _)) = state
            .windows
            .iter()
            .find(|(_, w)| w.title == "BL543 real pinch zoom" && w.client_pixels.is_some())
        {
            if zoom_file.exists() {
                break id;
            }
        }
        assert!(
            Instant::now() < deadline,
            "GTK client did not map: {}",
            std::fs::read_to_string(&errors).unwrap_or_default()
        );
    };
    let g = state.windows[&id].geometry;
    seat.device_events(
        vec![CollectedEvent::PointerMotionAbsolute {
            x: (g.x + g.width as i32 / 2) as f64,
            y: (g.y + g.height as i32 / 2) as f64,
        }],
        &mut state,
    );
    for _ in 0..10 {
        pump_client(&mut li, &mut seat, &mut state, &mut socket);
    }
    let before = blue_pixels(&state, id);
    assert!(
        before > 1000,
        "real GTK drawing must be visible before zoom: {before}"
    );
    pad.down(&[(1400, 1200), (2600, 1200)]);
    for _ in 0..5 {
        pump_client(&mut li, &mut seat, &mut state, &mut socket);
    }
    for step in 1..=40 {
        pad.motion(&[(1400 - step * 15, 1200), (2600 + step * 15, 1200)]);
        pump_client(&mut li, &mut seat, &mut state, &mut socket);
    }
    pad.up();
    for _ in 0..20 {
        pump_client(&mut li, &mut seat, &mut state, &mut socket);
    }
    let scale = std::fs::read_to_string(&zoom_file)
        .unwrap()
        .parse::<f64>()
        .unwrap();
    assert!(
        scale > 1.2,
        "actual GTK GestureZoom handler must receive pinch scale; scale={scale}; {}",
        std::fs::read_to_string(&errors).unwrap()
    );
    let after = blue_pixels(&state, id);
    assert!(
        after > before * 2,
        "GTK must repaint the enlarged square in the final composed frame: {before} -> {after}"
    );
    pad.down(&[(1500, 1000), (2500, 1000)]);
    for _ in 0..5 {
        pump_client(&mut li, &mut seat, &mut state, &mut socket);
    }
    for step in 1..=40 {
        pad.motion(&[(1500, 1000 + step * 12), (2500, 1000 + step * 12)]);
        pump_client(&mut li, &mut seat, &mut state, &mut socket);
    }
    pad.up();
    for _ in 0..20 {
        pump_client(&mut li, &mut seat, &mut state, &mut socket);
    }
    let scroll = std::fs::read_to_string(&scroll_file)
        .expect("real GTK client must receive smooth scrolling")
        .parse::<f64>()
        .unwrap();
    assert!(scroll.abs() > 0.0);
    eprintln!("BL543: actual GTK zoom={scale:.3}, displayed blue pixels {before}->{after}, smooth scroll={scroll:.3}");
}
