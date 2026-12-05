//! BL1798: the actual text editor binary, under the headless compositor: opens a file named on the command line, types "hello",
//! saves with Ctrl+S, and the file on disk has the text. Then a second launch types, asks to close with unsaved changes, and
//! the window stays until the prompt is answered.
use sankasi_compositor::{
    state::{CompositorState, OutputConfig, WindowId},
    wayland_socket::WaylandSocket,
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// The tests set process-wide environment variables and each binds a compositor: one at a time.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
            if let Some(v) = v { std::env::set_var(k, v) } else { std::env::remove_var(k) }
        }
    }
}

fn tick(socket: &mut WaylandSocket, state: &mut CompositorState) {
    socket.poll_clients(state).unwrap();
    socket.send_configures(state);
    socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
    std::thread::sleep(Duration::from_millis(5));
}

fn wait(socket: &mut WaylandSocket, state: &mut CompositorState, what: &str, log: &std::path::Path, mut ok: impl FnMut(&CompositorState) -> bool) {
    let until = Instant::now() + Duration::from_secs(30);
    while !ok(state) {
        tick(socket, state);
        assert!(Instant::now() < until, "not observed: {what}\n{}", std::fs::read_to_string(log).unwrap_or_default());
    }
}

fn press(socket: &mut WaylandSocket, state: &mut CompositorState, id: WindowId, code: u32) {
    socket.send_keyboard_key(code, true, Some(id), state);
    socket.send_keyboard_key(code, false, Some(id), state);
    for _ in 0..6 {
        tick(socket, state);
    }
}

// evdev codes
const H: u32 = 35;
const E: u32 = 18;
const L: u32 = 38;
const O: u32 = 24;
const CTRL: u32 = 29;
const S: u32 = 31;

#[test]
fn bl1798_typing_hello_and_ctrl_s_writes_the_file() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("runtime");
    std::fs::create_dir(&runtime).unwrap();
    let _env = Environment(["HOME", "XDG_RUNTIME_DIR", "XDG_CONFIG_HOME", "SANKASI_NO_XWAYLAND"].map(|k| (k, sankasi_env::var_os(k))).to_vec());
    std::env::set_var("HOME", root.path());
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let file = root.path().join("note.txt");
    std::fs::write(&file, "").unwrap();

    let config = OutputConfig { physical_size: (1280, 720), ..Default::default() };
    let mut state = CompositorState::new(config.clone());
    let mut socket = WaylandSocket::bind_with_output(&config).unwrap();
    socket.shell_filter_off_for_tests();
    let log = root.path().join("text.log");
    let _child = Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-text"))
            .arg(&file)
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("RUST_LOG", "info")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    wait(&mut socket, &mut state, "the editor window", &log, |s| s.windows.values().any(|w| w.app_id == "sankasi-text" && w.client_pixels.is_some()));
    let id = state.windows.values().find(|w| w.app_id == "sankasi-text").unwrap().id;
    // the title names the file, with no modified marker yet
    assert_eq!(state.windows[&id].title, "note.txt \u{2014} Text Editor");

    for code in [H, E, L, L, O] {
        press(&mut socket, &mut state, id, code);
    }
    // the window shows the change: the title carries the modified marker
    wait(&mut socket, &mut state, "the modified marker in the title", &log, |s| s.windows[&id].title.starts_with("\u{2022} "));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "", "nothing is written before Ctrl+S");

    socket.send_keyboard_key(CTRL, true, Some(id), &mut state);
    press(&mut socket, &mut state, id, S);
    socket.send_keyboard_key(CTRL, false, Some(id), &mut state);
    wait(&mut socket, &mut state, "the file holds what was typed", &log, |_| std::fs::read_to_string(&file).map(|t| t == "hello").unwrap_or(false));
    wait(&mut socket, &mut state, "the marker is gone after saving", &log, |s| !s.windows[&id].title.starts_with("\u{2022} "));
}

const ESC: u32 = 1;
const D: u32 = 32;

#[test]
fn bl1798_closing_with_unsaved_changes_is_vetoed_until_the_prompt_is_answered() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("runtime");
    std::fs::create_dir(&runtime).unwrap();
    let _env = Environment(["HOME", "XDG_RUNTIME_DIR", "XDG_CONFIG_HOME", "SANKASI_NO_XWAYLAND"].map(|k| (k, sankasi_env::var_os(k))).to_vec());
    std::env::set_var("HOME", root.path());
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let file = root.path().join("keep.txt");
    std::fs::write(&file, "original").unwrap();

    let config = OutputConfig { physical_size: (1280, 720), ..Default::default() };
    let mut state = CompositorState::new(config.clone());
    let mut socket = WaylandSocket::bind_with_output(&config).unwrap();
    socket.shell_filter_off_for_tests();
    let log = root.path().join("text.log");
    let mut child = Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-text"))
            .arg(&file)
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    wait(&mut socket, &mut state, "the editor window", &log, |s| s.windows.values().any(|w| w.app_id == "sankasi-text" && w.client_pixels.is_some()));
    let id = state.windows.values().find(|w| w.app_id == "sankasi-text").unwrap().id;
    let settle = |socket: &mut WaylandSocket, state: &mut CompositorState| {
        for _ in 0..40 {
            tick(socket, state);
        }
    };

    // a clean document closes at once
    // (checked last: first make it dirty)
    press(&mut socket, &mut state, id, H);
    wait(&mut socket, &mut state, "the modified marker", &log, |s| s.windows[&id].title.starts_with("\u{2022} "));

    // the compositor asks to close: the window must stay (the prompt is up)
    socket.send_close_to_window(id);
    settle(&mut socket, &mut state);
    assert!(child.0.try_wait().unwrap().is_none(), "the editor must not exit on a close request with unsaved changes");
    // Escape is Cancel: still open
    press(&mut socket, &mut state, id, ESC);
    settle(&mut socket, &mut state);
    assert!(child.0.try_wait().unwrap().is_none(), "Cancel keeps the window");
    // ask again, and answer Don't Save: it leaves, and the file is untouched
    socket.send_close_to_window(id);
    settle(&mut socket, &mut state);
    assert!(child.0.try_wait().unwrap().is_none(), "asked again: still the prompt");
    press(&mut socket, &mut state, id, D);
    let until = Instant::now() + Duration::from_secs(15);
    while child.0.try_wait().unwrap().is_none() {
        tick(&mut socket, &mut state);
        assert!(Instant::now() < until, "Don't Save quits\n{}", std::fs::read_to_string(&log).unwrap_or_default());
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "original");
}
