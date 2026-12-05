//! Actual Settings startup hints and all compositor resize/maximize entry points.
#[path = "../../../apps/settings/src/window_policy.rs"]
mod settings_policy;
use super::server;
use crate::{
    state::{CompositorState, OutputConfig, Rect, SnapRequest, WindowId},
    windows,
};
use std::{
    os::{fd::AsRawFd, unix::net::UnixStream},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[test]
fn bl1226_settings_advertises_fixed_width_and_rejects_maximize() {
    const CHILD: &str = "SANKASI_BL1226_CHILD";
    if let Some(receipt) = std::env::var_os(CHILD) {
        let mut window = settings_policy::open(740).unwrap();
        assert_eq!(window.size().0, settings_policy::WIDTH);
        let (w, h) = window.size();
        window.present(&vec![0x15181d; (w * h) as usize]);
        assert!(
            window.request_maximized(true),
            "exercise the real xdg request too"
        );
        let until = Instant::now() + sankasi_test_timing::scaled(Duration::from_millis(350));
        while Instant::now() < until {
            window.wait_events_or_fds(&[], 10);
        }
        assert_eq!(window.size().0, 900);
        assert!(!window.is_maximized());
        std::fs::write(receipt, "mapped, maximization rejected").unwrap();
        return;
    }
    let _home = crate::home_guard();
    let root = tempfile::tempdir().unwrap();
    let receipt = root.path().join("receipt");
    let cfg = OutputConfig {
        physical_size: (1920, 1080),
        ..Default::default()
    };
    let mut server = server::WaylandDisplay::new(&cfg).unwrap();
    let mut state = CompositorState::new(cfg);
    let (client, sock) = UnixStream::pair().unwrap();
    let fd = client.as_raw_fd();
    assert_eq!(unsafe { libc::fcntl(fd, libc::F_SETFD, 0) }, 0);
    server.insert_client(sock).unwrap();
    struct Child(std::process::Child);
    impl Drop for Child {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut child = Child(Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "wayland_socket::bl1226_tests::bl1226_settings_advertises_fixed_width_and_rejects_maximize", "--test-threads=1"])
        .env(CHILD, &receipt).env("WAYLAND_SOCKET", fd.to_string())
        .stdout(Stdio::inherit()).spawn().unwrap());
    drop(client);
    let deadline = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(8));
    let mut observed = false;
    loop {
        server.dispatch_clients().unwrap();
        server.drain_pending_buffers(&mut state);
        for (id, w) in &state.windows {
            if w.app_id != "sankasi-settings" {
                continue;
            }
            observed = true;
            assert_eq!(w.geometry.width, settings_policy::WIDTH);
            assert!(!w.maximized && !w.tiled);
            assert!(
                !windows::can_maximize(w),
                "the SSD maximize control uses this predicate"
            );
            let top = &server.state.toplevel_surfaces[id];
            smithay::wayland::compositor::with_states(top.wl_surface(), |s| {
                let mut cache = s
                    .cached_state
                    .get::<smithay::wayland::shell::xdg::SurfaceCachedState>();
                let hints = cache.current();
                assert_eq!((hints.min_size.w, hints.min_size.h), (900, 480));
                assert_eq!((hints.max_size.w, hints.max_size.h), (900, 0));
            });
        }
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(status.success());
            assert!(observed, "the actual toolkit Settings window must map");
            assert_eq!(
                std::fs::read_to_string(&receipt).unwrap(),
                "mapped, maximization rejected"
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "private Settings client timed out"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    // Exercise the same server-side entry points used by buttons, shortcuts and edge snaps.
    state.ts2_app_geometry.remove("sankasi-settings");
    let id = WindowId(4000);
    windows::add_window(
        &mut state,
        id,
        "Settings".into(),
        Rect {
            x: 100,
            y: 100,
            width: 1600,
            height: 650,
        },
        "sankasi-settings".into(),
    );
    let original = state.windows[&id].geometry;
    assert_eq!(original.width, 900);
    assert!(
        !windows::fixed_size(&state.windows[&id]),
        "height is still resizable"
    );
    assert!(crate::xdg_shell::request_maximize(&mut state, id).is_err());
    server.toggle_maximize(&mut state, id);
    for request in [SnapRequest::Maximize, SnapRequest::Left, SnapRequest::Right] {
        server.snap(&mut state, id, request);
        assert_eq!(state.windows[&id].geometry, original);
        assert!(!state.windows[&id].maximized && !state.windows[&id].tiled);
    }
    assert!(windows::snap_to_tile(&mut state, id, sankasi_pane::TileZone::LeftHalf).is_err());
    windows::begin_resize(&mut state, id, windows::ResizeEdge::BottomRight).unwrap();
    windows::update_resize(&mut state, id, original.x + 1500, original.y + 850).unwrap();
    assert_eq!(
        (
            state.windows[&id].geometry.width,
            state.windows[&id].geometry.height
        ),
        (900, 850)
    );
    windows::update_resize(&mut state, id, original.x + 200, original.y + 100).unwrap();
    assert_eq!(
        (
            state.windows[&id].geometry.width,
            state.windows[&id].geometry.height
        ),
        (900, 480)
    );
    windows::end_resize(&mut state, id).unwrap();
    state.windows.get_mut(&id).unwrap().geometry = original;
    let mut seat = crate::input::InputSeat::new_test(1920, 1080);
    seat.begin_window_resize(&state, id, windows::EDGE_RIGHT | windows::EDGE_BOTTOM);
    seat.simulate_pointer_motion(500.0, 200.0, &mut state);
    assert_eq!(
        (
            state.windows[&id].geometry.width,
            state.windows[&id].geometry.height
        ),
        (900, 850)
    );
    seat.simulate_pointer_motion(-400.0, -700.0, &mut state);
    assert_eq!(
        (
            state.windows[&id].geometry.width,
            state.windows[&id].geometry.height
        ),
        (900, 480)
    );
    assert_eq!(
        state.windows[&id].geometry.x, original.x,
        "resizing never drifts the fixed-width window"
    );
    state.windows.get_mut(&id).unwrap().geometry = original;
    seat.begin_window_resize(&state, id, windows::EDGE_LEFT | windows::EDGE_TOP);
    seat.simulate_pointer_motion(500.0, 900.0, &mut state);
    assert_eq!(state.windows[&id].geometry.width, 900);
    assert_eq!(state.windows[&id].geometry.height, 480);
    assert_eq!(state.windows[&id].geometry.x, original.x);
    assert_eq!(
        state.windows[&id].geometry.y + 480,
        original.y + original.height as i32,
        "the top resize preserves the opposite edge at minimum height"
    );
    server.snap(&mut state, id, SnapRequest::Restore);
    assert!(
        state.windows[&id].minimized,
        "Super+Down still minimizes a normal Settings window"
    );
    let ordinary = WindowId(4001);
    windows::add_window(
        &mut state,
        ordinary,
        "Other".into(),
        original,
        "other.settings".into(),
    );
    assert!(windows::can_maximize(&state.windows[&ordinary]));
    assert!(crate::xdg_shell::request_maximize(&mut state, ordinary).is_ok());
    let taller = crate::window_rules::constrain(
        "sankasi-settings",
        Rect {
            width: 1800,
            height: 900,
            ..original
        },
    );
    assert_eq!((taller.width, taller.height), (900, 900));
    assert_eq!(
        crate::window_rules::constrain(
            "sankasi-settings",
            Rect {
                height: 1,
                ..original
            }
        )
        .height,
        480
    );
    let other = Rect {
        width: 1800,
        height: 900,
        ..original
    };
    assert_eq!(
        crate::window_rules::constrain("sankasi-settings-helper", other),
        other
    );
}
