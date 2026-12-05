//! A mandatory headless compositor and the actual bar binary: real pointer
//! enter, delayed tooltip buffer, NetworkManager refresh and pointer leave.
use sankasi_compositor::{
    state::{CompositorState, OutputConfig, ShellKind},
    wayland_socket::WaylandSocket,
};
use sankasi_top_bar_native::{dbus, network_tooltip};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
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
        for (k, v) in &self.0 {
            if let Some(v) = v {
                std::env::set_var(k, v);
            } else {
                std::env::remove_var(k);
            }
        }
    }
}
fn tick(socket: &mut WaylandSocket, state: &mut CompositorState) {
    socket.poll_clients(state).unwrap();
    socket.send_configures(state);
    socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
    std::thread::sleep(Duration::from_millis(10));
}
fn tooltip(state: &CompositorState) -> Option<&sankasi_compositor::state::ShellSurfaceState> {
    state
        .shell_surfaces
        .values()
        .find(|s| s.namespace == network_tooltip::NAMESPACE && s.client_pixels.is_some())
}
#[test]
fn bl1182_real_hover_commits_wifi_and_ethernet_details_below_the_bar() {
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("runtime");
    fs::create_dir(&runtime).unwrap();
    let _env = Environment(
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
    std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    fs::write(bin.join("profiles"), "Café\\: loft:802-11-wireless:wlan0\n").unwrap();
    fs::write(
        bin.join("nmcli"),
        r#"#!/bin/sh
root=$(dirname "$0")
[ "${LC_ALL-}" = C ] || exit 43
case "$*" in
 '-t -f STATE general') echo connected ;;
 '-t -f NAME,TYPE,DEVICE connection show --active') cat "$root/profiles" ;;
 '-t -f WIFI general') echo enabled ;;
 '-t -f TYPE dev') printf 'ethernet\nwifi\n' ;;
 *) exit 44 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(bin.join("nmcli"), fs::Permissions::from_mode(0o700)).unwrap();
    let output = OutputConfig {
        physical_size: (1280, 720),
        ..Default::default()
    };
    let mut state = CompositorState::new(output.clone());
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    socket.shell_filter_off_for_tests();
    let log = root.path().join("bar.log");
    let mut child = Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("SANKASI_TOPBAR_DEBUG", "1")
            .env(
                "PATH",
                format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
            )
            .stdout(Stdio::null())
            .stderr(fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    let debug = root.path().join(".local/state/sankasi/topbar-debug.log");
    let deadline = Instant::now() + Duration::from_secs(25);
    let (bar, x) = loop {
        tick(&mut socket, &mut state);
        let layout = fs::read_to_string(runtime.join("sankasi/top-bar-layout.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
        let entry = layout
            .as_ref()
            .and_then(|j| j.as_array())
            .and_then(|a| a.iter().find(|v| v["kind"] == "wifi"));
        let bar = state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some());
        if let (Some(e), Some(bar)) = (entry, bar) {
            if fs::read_to_string(&debug)
                .unwrap_or_default()
                .contains("Wi-Fi: Café: loft (connected)")
            {
                break (
                    bar.id,
                    e["x"].as_f64().unwrap() + e["w"].as_f64().unwrap() / 2.0,
                );
            }
        }
        assert!(
            Instant::now() < deadline && child.0.try_wait().unwrap().is_none(),
            "bar/network facts must arrive: {}",
            fs::read_to_string(&log).unwrap()
        );
    };
    assert!(tooltip(&state).is_none());
    socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, None);
    let entered = Instant::now();
    // A real hover delay, not an always-on connection label.
    while entered.elapsed() < Duration::from_millis(300) {
        tick(&mut socket, &mut state);
        assert!(tooltip(&state).is_none());
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    while tooltip(&state).is_none() {
        tick(&mut socket, &mut state);
        assert!(
            Instant::now() < deadline,
            "stationary hover must commit a tooltip: {}",
            fs::read_to_string(&log).unwrap()
        );
    }
    let tip = tooltip(&state).unwrap();
    assert!(
        tip.geometry.y >= 32
            && tip.geometry.x >= 8
            && tip.geometry.x + tip.geometry.width as i32 <= 1272
    );
    assert_eq!(tip.exclusive_zone_px, 0);
    assert!(
        tip.pass_through && !tip.modal_backdrop,
        "a tooltip must never capture clicks or install a modal backdrop"
    );
    let actual = tip.client_pixels.as_ref().unwrap();
    let (shown, w, expected) = network_tooltip::render(
        "Wi-Fi: Café: loft (connected)",
        1280,
        1.0,
        &sankasi_ui::theme::Theme::dark(),
    );
    assert_eq!(shown, "Wi-Fi: Café: loft (connected)");
    assert_eq!((actual.width, actual.height), (w, network_tooltip::HEIGHT));
    // The compositor holds the actual SHM buffer as RGBA, including shaped text.
    assert_eq!(
        actual.pixels,
        expected.data(),
        "actual hovered tooltip must contain the complete connection glyphs"
    );
    let first_pixels = actual.pixels.clone();
    fs::write(bin.join("profiles"), "Cable:802-3-ethernet:eth0\n").unwrap();
    let speed = dbus::wired_info(std::path::Path::new("/sys/class/net")).and_then(|(_, s)| s);
    let expected_label = dbus::ethernet_tooltip(speed, true, true);
    let (_, _, expected) = network_tooltip::render(
        &expected_label,
        1280,
        1.0,
        &sankasi_ui::theme::Theme::dark(),
    );
    let deadline = Instant::now() + Duration::from_secs(9);
    loop {
        tick(&mut socket, &mut state);
        if tooltip(&state)
            .is_some_and(|t| t.client_pixels.as_ref().unwrap().pixels == expected.data())
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "stationary tooltip must update to Ethernet: {}",
            fs::read_to_string(&debug).unwrap_or_default()
        );
    }
    assert_ne!(
        tooltip(&state)
            .unwrap()
            .client_pixels
            .as_ref()
            .unwrap()
            .pixels,
        first_pixels
    );
    // Moving below the tooltip must deliver leave to the bar, not retain it.
    socket.send_pointer_motion(500.0, 200.0, None, &state);
    let deadline = Instant::now() + Duration::from_secs(2);
    while tooltip(&state).is_some() {
        tick(&mut socket, &mut state);
        assert!(
            Instant::now() < deadline,
            "pointer leave must destroy the tooltip"
        );
    }
    assert_eq!(
        state
            .shell_surfaces
            .values()
            .filter(|s| s.kind == ShellKind::TopBar)
            .count(),
        1
    );
    assert_eq!(
        state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar)
            .unwrap()
            .client_pixels
            .as_ref()
            .unwrap()
            .height,
        28,
        "the tooltip must not resize the bar"
    );
}
