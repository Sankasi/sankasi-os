//! S8: an app the runtime starts in the mandatory sandbox still opens its window. The Wayland engine (`sankasi-ui
//! wl`, as the deb builds it) runs a first-party app under `sankasi-sandbox` with only what ciy/sandbox.py grants an
//! engine app (its folder, its data, the compositor's socket); the compositor on its real socket, headless, gets the
//! window and its pixels. Its home, /run and /tmp are hidden from it, Landlock and seccomp are on.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn cargo_bin(dir: &str, args: &[&str], target: &str, bin: &str) -> PathBuf {
    let st = Command::new(env!("CARGO"))
        .args(["build", "-j", "8", "--quiet"])
        .args(args)
        .args(["--bin", bin, "--target-dir", target])
        .current_dir(repo().join(dir))
        .env_remove("CARGO_TARGET_DIR")
        .status()
        .expect("run cargo");
    assert!(st.success(), "cargo build {bin}");
    repo().join(dir).join(target).join("debug").join(bin)
}

#[test]
fn a_sandboxed_engine_app_opens_its_window() {
    if !std::fs::read_to_string("/sys/kernel/security/lsm").is_ok_and(|l| l.contains("landlock")) {
        eprintln!("no Landlock here: not tested");
        return;
    }
    let engine = cargo_bin(
        "engine",
        &["--features", "wayland"],
        "target/wl",
        "sankasi-ui",
    );
    let sandbox = cargo_bin("platform/sandbox", &[], "target", "sankasi-sandbox");
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("s8-window");
    let _ = std::fs::remove_dir_all(&tmp);
    let rt = tmp.join("rt");
    std::fs::create_dir_all(&rt).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    let socket = sock.socket_path().to_path_buf();
    let app = repo().join("apps/calculator");
    let log = tmp.join("app.log");
    let mut child = Command::new(&sandbox)
        .args(["run", "--app-id", "org.sankasi.calculator", "--app-dir"])
        .arg(&app)
        .arg("--data")
        .arg(tmp.join("data"))
        .arg("--keep-rw")
        .arg(&socket)
        .arg("--")
        .arg(&engine)
        .args(["wl", "--role", "window", "--app"])
        .arg(&app)
        .env("XDG_RUNTIME_DIR", &rt)
        .env("WAYLAND_DISPLAY", socket.file_name().unwrap())
        .env("SANKASI_SANDBOX", "enforce")
        .env("SANKASI_SANDBOX_NO_SCOPE", "1")
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&log).unwrap())
        .spawn()
        .unwrap();
    let t0 = Instant::now();
    let mut shown = false;
    while t0.elapsed() < Duration::from_secs(60) {
        sock.poll_clients(&mut state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        if state.windows.values().any(|w| {
            w.client_pixels
                .as_ref()
                .is_some_and(|p| p.pixels.iter().any(|&b| b != 0))
        }) {
            shown = true;
            break;
        }
        if let Ok(Some(st)) = child.try_wait() {
            panic!(
                "the app ended ({st}): {}",
                std::fs::read_to_string(&log).unwrap_or_default()
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let _ = child.wait();
    let err = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(err.contains("org.sankasi.calculator enforced:"), "{err}");
    assert!(shown, "the window and its pixels arrived: {err}");
}
