//! BL1363: the real Settings client must map tall at 1080p, with a 900px width.
#[path = "../../../apps/settings/src/window_policy.rs"]
mod settings_policy;
use super::server;
use crate::state::{CompositorState, OutputConfig};
use std::{
    os::{fd::AsRawFd, unix::net::UnixStream},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

// The work area of a 1080p output: under the top bar (`TOP_BAR_HEIGHT`, 28 px: look-and-feel 1) and above a 24 px margin, with a 24 px margin
// at the top as well. This test first held the 32 px bar of that time (y 56, height 1000, client 972); the numbers follow the constants.
const MARGIN: u32 = 24;
const TOP_Y: u32 = 28 + MARGIN; // crate::windows::TOP_BAR_HEIGHT + MARGIN
const FRAME_H: u32 = 1080 - TOP_Y - MARGIN; // the window with its title row: 1004
const CLIENT_H: u32 = FRAME_H - 28; // without the separate 28 px title bar (crate::ssd::TITLEBAR_HEIGHT): 976

#[test]
fn bl1363_settings_uses_1080p_work_area_with_24px_frame_margins() {
    const CHILD: &str = "SANKASI_BL1363_CHILD";
    if let Some(receipt) = std::env::var_os(CHILD) {
        // A remembered short window must not control the initial configure.
        let mut window = settings_policy::open(480).unwrap();
        assert_eq!(
            window.size(),
            (900, CLIENT_H),
            "initial client size excludes the separate 28px titlebar"
        );
        assert!(window.set_unified_titlebar(72));
        let until = Instant::now() + sankasi_test_timing::scaled(Duration::from_millis(500));
        while Instant::now() < until {
            let (w, h) = window.size();
            window.present(&vec![0x15181d; (w * h) as usize]);
            window.wait_events_or_fds(&[], 10);
        }
        assert_eq!(
            window.size(),
            (900, FRAME_H),
            "unified title row is inside the client surface"
        );
        assert!(!window.is_maximized());
        std::fs::write(receipt, format!("900x{FRAME_H}")).unwrap();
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
    // Previously remembered geometry must not restore the regression at map time.
    state
        .ts2_app_geometry
        .insert("sankasi-settings".into(), (Some((100, 200)), 900, 480));
    server.drain_pending_buffers(&mut state);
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
        .args(["--exact", "wayland_socket::bl1363_tests::bl1363_settings_uses_1080p_work_area_with_24px_frame_margins", "--test-threads=1"])
        .env(CHILD, &receipt).env("WAYLAND_SOCKET", fd.to_string()).stdout(Stdio::inherit()).spawn().unwrap());
    drop(client);
    let deadline = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(10));
    let mut observed = false;
    loop {
        server.dispatch_clients().unwrap();
        server.drain_pending_buffers(&mut state);
        // Apply the actual titlebar protocol messages just as the compositor loop does.
        let surfaces = server.state.window_surfaces.clone();
        server.state.titlebar_mgmt.apply(&mut state, &surfaces);
        server.send_configures(&mut state);
        if let Some(window) = state
            .windows
            .values()
            .find(|w| w.app_id == "sankasi-settings" && w.unified_title.is_some())
        {
            observed = true;
            assert_eq!(
                (
                    window.geometry.x,
                    window.geometry.y,
                    window.geometry.width,
                    window.geometry.height
                ),
                (510, TOP_Y as i32, 900, FRAME_H)
            );
            assert_eq!(1080 - window.geometry.y - window.geometry.height as i32, MARGIN as i32);
            assert_eq!(crate::windows::TOP_BAR_HEIGHT + MARGIN, TOP_Y);
            assert_eq!(crate::ssd::TITLEBAR_HEIGHT, 28);
            assert!(!window.maximized && !window.tiled);
            assert!(!crate::windows::can_maximize(window));
        }
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(
                status.success(),
                "Settings child must complete its configure assertions"
            );
            assert!(observed, "the actual unified Settings window must map");
            assert_eq!(std::fs::read_to_string(&receipt).unwrap(), format!("900x{FRAME_H}"));
            break;
        }
        assert!(Instant::now() < deadline, "Settings child timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn bl1363_startup_policy_respects_logical_work_area_and_leaves_resizing_alone() {
    use crate::{
        state::Rect,
        window_rules::{constrain, initial_settings_geometry},
    };
    for (area, expected) in [
        (
            Rect {
                x: 0,
                y: 32,
                width: 1920,
                height: 1048,
            },
            (510, 84, 972),
        ),
        (
            Rect {
                x: 1920,
                y: 48,
                width: 1920,
                height: 1032,
            },
            (2430, 100, 956),
        ),
        (
            Rect {
                x: 0,
                y: 32,
                width: 1366,
                height: 736,
            },
            (233, 84, 660),
        ),
    ] {
        let r = initial_settings_geometry("sankasi-settings", area, 28).unwrap();
        assert_eq!((r.x, r.y, r.height), expected);
        assert_eq!(r.width, 900);
        assert_eq!(area.y + area.height as i32 - r.y - r.height as i32, 24);
        let resized = Rect { height: 700, ..r };
        assert_eq!(constrain("sankasi-settings", resized), resized);
        assert!(initial_settings_geometry("sankasi-settings-helper", area, 28).is_none());
    }
}
