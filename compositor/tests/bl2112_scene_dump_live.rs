//! BL2112: `sk-scene-dump --live` reads the live scene from the compositor's inspect socket. A headless compositor state with two windows and a
//! popover open is served on the socket; the tool prints one JSON object per mapped surface with the handle generations and materials of
//! the scene; after the popover closes the output changes; and without a running compositor the tool exits non-zero naming the socket.
use sankasi_compositor::inspect_socket::InspectSocket;
use sankasi_compositor::scene_dump::dump;
use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId};

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL2112".into(), physical_size: (1280, 720), scale: 1.0, ..Default::default() });
    s.display_modes.reduced_motion = true;
    sankasi_compositor::windows::add_window(&mut s, WindowId(1), "Files".into(), Rect { x: 100, y: 120, width: 400, height: 300 }, "org.sankasi.files".into());
    sankasi_compositor::windows::add_window(&mut s, WindowId(2), "Notes".into(), Rect { x: 560, y: 160, width: 320, height: 240 }, "org.sankasi.notes".into());
    s.motion.active.clear();
    let pop = Rect { x: 900, y: 40, width: 280, height: 300 };
    sankasi_compositor::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(11), ShellKind::Launcher, pop, 50, 0, None, "sankasi-volume-menu".into());
    sankasi_compositor::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(11), ClientBufferPixels { width: pop.width, height: pop.height, scale: 1, pixels: [14u8, 18, 22, 184].repeat((pop.width * pop.height) as usize) });
    s
}

/// Runs `sk-scene-dump --live <socket>` once while the socket serves `s`; returns the tool's output.
fn run_live(sock: &InspectSocket, dir: &std::path::Path, s: &CompositorState) -> std::process::Output {
    let body = serde_json::json!({ "scene": dump(s) }).to_string();
    let path = dir.join("compositor.sock");
    let tool = std::thread::spawn(move || std::process::Command::new(env!("CARGO_BIN_EXE_sk-scene-dump")).arg("--live").arg(&path).output().unwrap());
    for _ in 0..500 {
        if sock.has_pending() { sock.poll(&body); break; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    tool.join().unwrap()
}

#[test]
fn bl2112_sk_scene_dump_live_prints_the_live_scene_and_follows_the_popover_and_fails_without_a_compositor() {
    let dir = std::env::temp_dir().join(format!("bl2112-{}", std::process::id()));
    let sock = InspectSocket::bind_in(&dir).expect("socket");
    let mut s = state();

    // two windows and a popover: one object per mapped surface, the generations and materials the scene holds
    let out = run_live(&sock, &dir, &s);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let printed: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(printed, dump(&s), "the tool prints exactly the live scene");
    let surfaces = printed["surfaces"].as_array().unwrap();
    assert_eq!(surfaces.len(), 3, "two windows and one popover");
    assert_eq!(surfaces.iter().filter(|x| x["kind"] == "window").count(), 2);
    for w in [1u64, 2] {
        let row = surfaces.iter().find(|x| x["kind"] == "window" && x["id"] == w).expect("window row");
        let expect = s.surface_handles.current(w).map(|h| h.generation).unwrap_or(0);
        assert_eq!(row["generation"], expect, "window {w}: its handle generation");
        assert_eq!(row["material"], "chrome");
    }
    let pop = surfaces.iter().find(|x| x["kind"] == "layer").unwrap();
    assert_eq!(pop["id"], 11);
    assert_eq!(pop["material"], "popover");

    // the popover closes: the next dump has lost its row
    s.shell_surfaces.get_mut(&ShellSurfaceId(11)).unwrap().visible = false;
    let out2 = run_live(&sock, &dir, &s);
    assert!(out2.status.success());
    let after: serde_json::Value = serde_json::from_slice(&out2.stdout).unwrap();
    assert_ne!(after, printed, "the output changed after closing the popover");
    assert_eq!(after["surfaces"].as_array().unwrap().len(), 2);
    assert!(after["surfaces"].as_array().unwrap().iter().all(|x| x["kind"] == "window"));

    // no compositor: a named error and a non-zero exit
    drop(sock);
    let _ = std::fs::remove_dir_all(&dir);
    let gone = std::process::Command::new(env!("CARGO_BIN_EXE_sk-scene-dump")).arg("--live").arg(dir.join("compositor.sock")).output().unwrap();
    assert!(!gone.status.success(), "exits non-zero without a compositor");
    let err = String::from_utf8_lossy(&gone.stderr);
    assert!(err.contains("sk-scene-dump") && err.contains("compositor.sock"), "the error names the tool and the socket: {err}");
}
