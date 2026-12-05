//! Recovery must survive a synchronous spawn failure without an event token.
use super::server::WaylandDisplay;
use crate::{
    shell, ssd,
    state::{CompositorState, OutputConfig},
    windows, xwayland,
};
use std::{
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Client(Child);
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn failed_xwayland_spawn_retries_and_maps_a_real_decorated_xterm() {
    // PATH and DISPLAY belong to this one probe process, never parallel tests.
    if std::env::var_os("BL664_CX8_PROBE").is_none() {
        let result = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "wayland_socket::bl664_cx8::failed_xwayland_spawn_retries_and_maps_a_real_decorated_xterm", "--nocapture"])
            .env("BL664_CX8_PROBE", "1").output().unwrap();
        assert!(
            result.status.success(),
            "isolated XWayland probe failed:\n{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(
            String::from_utf8_lossy(&result.stdout).contains("1 passed"),
            "the isolated probe must actually run"
        );
        return;
    }
    for binary in ["/usr/bin/Xwayland", "/usr/bin/xterm"] {
        assert!(
            Path::new(binary).is_file(),
            "BL664 requires the real {binary}; never simulate or skip this probe"
        );
    }
    let root = tempfile::tempdir().unwrap();
    let _env_fence = crate::test_env::EnvFence::new();
    std::env::set_var("XDG_RUNTIME_DIR", root.path());
    std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
    std::env::set_var(
        "DBUS_SESSION_BUS_ADDRESS",
        format!("unix:path={}/no-bus", root.path().display()),
    );
    let original_path = std::env::var_os("PATH").unwrap();
    let empty_path = root.path().join("no-executables");
    std::fs::create_dir(&empty_path).unwrap();
    std::env::set_var("PATH", &empty_path);
    let output = OutputConfig {
        physical_size: (1280, 800),
        scale: 1.0,
        ..Default::default()
    };
    let mut display = WaylandDisplay::new(&output).unwrap();
    let mut state = CompositorState::new(output.clone());
    state.display_modes.reduced_motion = true;
    state.cursor_position = (-100.0, -100.0);
    assert!(
        display.start_xwayland().is_err(),
        "the missing executable must cause a real spawn failure"
    );
    assert!(
        display.state.xwayland_restart,
        "a failed spawn must remain eligible for recovery without an event token"
    );
    let retry_at = display
        .xwl_retry_at
        .expect("failed starts have a bounded retry deadline");
    assert!(retry_at > Instant::now());
    for _ in 0..3 {
        display.dispatch_clients().unwrap();
        assert_eq!(
            display.xwl_retry_at,
            Some(retry_at),
            "dispatch must respect the backoff instead of retrying every frame"
        );
        assert!(display.state.xwm.is_none());
    }
    // A process can spawn successfully and then fail before XWM is ready.
    // Use an actually executed failing child, and count its starts, to prove
    // this asynchronous path respects the same deadline.
    use std::os::unix::fs::PermissionsExt;
    let attempts = root.path().join("attempts");
    let failed_server = empty_path.join("Xwayland");
    std::fs::write(
        &failed_server,
        "#!/bin/sh\nprintf x >> \"$XDG_RUNTIME_DIR/attempts\"\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&failed_server, std::fs::Permissions::from_mode(0o755)).unwrap();
    display.xwl_retry_at = Some(Instant::now() - Duration::from_secs(1));
    display.dispatch_clients().unwrap();
    let async_retry = display
        .xwl_retry_at
        .expect("a spawned server keeps its startup backoff");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !display.state.xwayland_restart {
        display.dispatch_clients().unwrap();
        assert!(
            Instant::now() < deadline,
            "the failing child must report a startup error"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(std::fs::read(&attempts).unwrap(), b"x");
    for _ in 0..3 {
        display.dispatch_clients().unwrap();
        assert_eq!(display.xwl_retry_at, Some(async_retry));
        assert_eq!(
            std::fs::read(&attempts).unwrap(),
            b"x",
            "no rapid respawn after asynchronous startup failure"
        );
    }
    std::fs::remove_file(super::xwayland_display_file(root.path())).unwrap();
    std::env::set_var("PATH", original_path);
    // Expire the backoff deterministically rather than sleeping for it.
    display.xwl_retry_at = Some(Instant::now() - Duration::from_secs(1));
    let deadline = Instant::now() + Duration::from_secs(15);
    while display.state.xwm.is_none() {
        display.dispatch_clients().unwrap();
        assert!(
            Instant::now() < deadline,
            "restoring Xwayland must recover the real XWM"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!display.state.xwayland_restart);
    assert!(display.xwl_retry_at.is_none());
    let number = display.state.xwayland_display.unwrap();
    assert_eq!(
        std::fs::read_to_string(super::xwayland_display_file(root.path())).unwrap(),
        format!(":{number}\n"),
        "clients outside the compositor must discover the recovered DISPLAY"
    );
    let mut client = Client(
        Command::new("/usr/bin/xterm")
            .env("DISPLAY", format!(":{number}"))
            .args([
                "-title",
                "BL664 cx8 retry",
                "-geometry",
                "48x12+80+100",
                "-e",
                "/bin/sleep",
                "30",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(15);
    let id = loop {
        display.dispatch_clients().unwrap();
        display.drain_pending_buffers(&mut state);
        if let Some(id) = state.windows.iter().find_map(|(id, window)| {
            (xwayland::is_x11_window(*id)
                && window.title == "BL664 cx8 retry"
                && window.client_pixels.is_some())
            .then_some(*id)
        }) {
            break id;
        }
        assert!(
            client.0.try_wait().unwrap().is_none(),
            "real xterm exited before mapping"
        );
        assert!(
            Instant::now() < deadline,
            "the recovered XWayland must map a real xterm buffer"
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    windows::set_focus(&mut state, Some(id));
    state.motion.active.clear();
    state.retained.entering.clear();
    let window = &state.windows[&id];
    assert!(window.chrome && window.client_seq > 0);
    assert!(window.app_id.to_lowercase().contains("xterm"));
    let look = shell::SsdLook::for_state(&state);
    let frame = shell::capture_screenshot(&state).unwrap();
    for (i, button) in ssd::button_rects(window).iter().enumerate() {
        let x = button.x + button.width as i32 / 2;
        let y = button.y + button.height as i32 / 2;
        let offset = (y as usize * output.physical_size.0 as usize + x as usize) * 4;
        let got = &frame[offset..offset + 3];
        assert!(
            got.iter().zip(look.ctl[i]).all(|(a, b)| a.abs_diff(b) <= 2),
            "the recovered X11 client must have SSD control {i}: {got:?}"
        );
    }
}

/// BL4326: the kiosk session (greeter or live installer) starts no Xwayland, and a crashing Xwayland is restarted with a growing delay, not once a second forever.
#[test]
fn bl4326_the_kiosk_starts_no_xwayland_and_a_crash_loop_backs_off() {
    assert!(super::xwayland_wanted(false, false), "the desktop session starts Xwayland");
    assert!(!super::xwayland_wanted(false, true), "the kiosk session has no X11 client");
    assert!(!super::xwayland_wanted(true, false), "SANKASI_NO_XWAYLAND still switches it off");
    let secs: Vec<u64> = (0..9).map(|n| super::xwayland_backoff(n).as_secs()).collect();
    assert_eq!(secs, vec![1, 2, 4, 8, 16, 32, 60, 60, 60], "1 s first (the existing retry), doubling, a minute at most");
    assert_eq!(super::xwayland_backoff(u32::MAX).as_secs(), 60);
}
