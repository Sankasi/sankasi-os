//! Launch the actual Store against an isolated headless compositor. Opening an
//! archive must render its maximized surface without starting an installation;
//! Enter then reaches the real PackageKit command/progress path (fixture CLI).
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::unix::fs::PermissionsExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn bl489_real_window_previews_before_enter_starts_packagekit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("package/DEBIAN");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("control"), "Package: bl489-wayland-preview\nVersion: 1.2.3-4\nArchitecture: all\nMaintainer: Test <test@example.invalid>\nInstalled-Size: 8\nDescription: Real window preview fixture\n").unwrap();
    let deb = dir.path().join("local package.deb");
    let out = Command::new("dpkg-deb")
        .args(["--root-owner-group", "--build"])
        .arg(root.parent().unwrap())
        .arg(&deb)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let pkcon = dir.path().join("pkcon");
    std::fs::write(&pkcon, "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 1.0; exit 0; fi\nprintf '%s\\n' \"$@\" > \"$0.args\"\nprintf 'Percentage:\\t42\\nStatus:\\tInstalling\\n'\n").unwrap();
    std::fs::set_permissions(&pkcon, std::fs::Permissions::from_mode(0o755)).unwrap();
    let runtime = dir.path().join("runtime");
    std::fs::create_dir_all(&runtime).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    std::env::set_var("SANKASI_WAYLAND_SOCKET", "wayland-bl489");
    let output = OutputConfig {
        name: "BL489-HEADLESS".into(),
        physical_size: (1024, 768),
        scale: 1.0,
        ..Default::default()
    };
    let mut state = CompositorState::new(output.clone());
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    socket.shell_filter_off_for_tests();
    let stderr = dir.path().join("store.log");
    let mut child = Running(
        Command::new(env!("CARGO_BIN_EXE_sankasi-store"))
            .arg(&deb)
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("HOME", dir.path())
            .env("XDG_CONFIG_HOME", dir.path().join("config"))
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    dir.path().display(),
                    std::env::var("PATH").unwrap()
                ),
            )
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&stderr).unwrap())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(15);
    let id = loop {
        socket.poll_clients(&mut state).unwrap();
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "Store exited: {}",
            std::fs::read_to_string(&stderr).unwrap()
        );
        if let Some((id, _)) = state
            .windows
            .iter()
            .find(|(_, w)| w.app_id == "sankasi-store" && w.client_pixels.is_some())
        {
            break *id;
        }
        assert!(
            Instant::now() < deadline,
            "Store did not map: {}",
            std::fs::read_to_string(&stderr).unwrap()
        );
        std::thread::sleep(Duration::from_millis(10));
    };
    // Keep pumping until metadata rows appear, then inspect the actual committed
    // SHM pixels. A requested-size buffer copied into a maximized surface leaves
    // the lower rows zero-filled; checking only the first text would miss that.
    loop {
        socket.poll_clients(&mut state).unwrap();
        let pixels = state.windows[&id].client_pixels.as_ref().unwrap();
        let bg = &pixels.pixels[..3];
        let row_ink = pixels.pixels
            [(100 * pixels.width * 4) as usize..(120 * pixels.width * 4) as usize]
            .chunks_exact(4)
            .filter(|p| &p[..3] != bg)
            .count();
        if row_ink > 30 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Metadata did not render at the configured window size"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let pixels = state.windows[&id].client_pixels.as_ref().unwrap();
    assert!(
        pixels.width > 640 && pixels.height > 380,
        "exercise the maximized configure, not the requested dialog size"
    );
    assert_eq!(
        &pixels.pixels[..3],
        &pixels.pixels[((pixels.height - 1) * pixels.width * 4) as usize..][..3],
        "the preview must paint the entire configured surface"
    );
    assert!(
        !pkcon.with_extension("args").exists(),
        "opening a package must never install it"
    );
    // The landed viewer orders its controls Close, then Install. Reach Install
    // through keyboard focus before activating it, as a person would.
    for key in [15, 15, 28] {
        socket.send_keyboard_key(key, true, Some(id), &mut state);
        socket.send_keyboard_key(key, false, Some(id), &mut state);
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        socket.poll_clients(&mut state).unwrap();
        if let Ok(args) = std::fs::read_to_string(pkcon.with_extension("args")) {
            assert_eq!(
                args,
                format!("--plain\ninstall-local\n-y\n{}\n", deb.display())
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Enter did not start the PackageKit transaction: {}",
            std::fs::read_to_string(&stderr).unwrap()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
