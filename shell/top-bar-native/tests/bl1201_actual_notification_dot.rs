//! Actual daemon protocol -> production poll -> main/secondary bar pixels.
use sankasi_compositor::{
    state::{ClientBufferPixels, CompositorState, OutputConfig, OutputId, OutputInfo, ShellKind},
    wayland_socket::WaylandSocket,
};
use std::{
    fs,
    io::{Read, Write},
    os::unix::net::UnixListener,
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
/// The tests of this binary set process-wide variables (HOME, XDG_RUNTIME_DIR, ...) and each binds its own socket under
/// them, so two at once see each other's directory ("belongs to a running compositor"): the environment is held by one
/// test at a time, for as long as its `Environment` lives (the lock is taken before the old values are read).
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}
struct Environment(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>, Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (k, v) in &self.1 {
            if let Some(v) = v {
                std::env::set_var(k, v);
            } else {
                std::env::remove_var(k);
            }
        }
    }
}
struct Daemon {
    list: Arc<Mutex<Vec<serde_json::Value>>>,
    marked: Arc<Mutex<Vec<u32>>>,
    running: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Daemon {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        self.thread.take().unwrap().join().unwrap();
    }
}
impl Daemon {
    fn start(path: &Path) -> Self {
        let listener = UnixListener::bind(path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let list = Arc::new(Mutex::new(Vec::<serde_json::Value>::new()));
        let marked = Arc::new(Mutex::new(Vec::new()));
        let running = Arc::new(AtomicBool::new(true));
        let (items, seen, active) = (list.clone(), marked.clone(), running.clone());
        let thread = std::thread::spawn(move || {
            while active.load(Ordering::SeqCst) {
                let mut stream = match listener.accept() {
                    Ok((s, _)) => s,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(e) => panic!("notification mock accept: {e}"),
                };
                stream
                    .set_read_timeout(Some(Duration::from_millis(300)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_millis(300)))
                    .unwrap();
                let mut bytes = Vec::new();
                let mut chunk = [0u8; 128];
                let req = loop {
                    let n = stream.read(&mut chunk).unwrap();
                    assert!(n > 0);
                    bytes.extend_from_slice(&chunk[..n]);
                    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                        break v;
                    }
                };
                let response = if req == "GetNotifications" {
                    serde_json::json!({"Notifications":items.lock().unwrap().clone()})
                } else if req == "GetDnd" {
                    serde_json::json!({"DndState":false})
                } else if req == "GetSuppressed" {
                    // BL3120: what Do Not Disturb holds back
                    serde_json::json!({"Suppressed":0})
                } else if req == "GetFocus" {
                    serde_json::json!({"Focus":{"active":null,"manual":false,"profiles":[]}})
                } else if let Some(id) = req.get("MarkRead").and_then(|n| n.as_u64()) {
                    seen.lock().unwrap().push(id as u32);
                    for n in items.lock().unwrap().iter_mut().filter(|n| n["id"] == id) {
                        n["read"] = true.into();
                    }
                    serde_json::json!("Ok")
                } else {
                    panic!("unexpected notification request {req}")
                };
                stream
                    .write_all(&serde_json::to_vec(&response).unwrap())
                    .unwrap();
            }
        });
        Self {
            list,
            marked,
            running,
            thread: Some(thread),
        }
    }
    fn set(&self, unread: u32) {
        // Retain a read notification so list length is not the unread count.
        let list=(0..=unread).map(|i|serde_json::json!({"id":1000+i,"app_name":"BL1201 fixture","summary":"Notice","body":"Unread fixture","icon":"","urgency":"Normal","timestamp":1,"read":i==unread})).collect();
        *self.list.lock().unwrap() = list;
    }
}
fn tick(socket: &mut WaylandSocket, state: &mut CompositorState) {
    socket.poll_clients(state).unwrap();
    socket.send_configures(state);
    socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
    std::thread::sleep(Duration::from_millis(10));
}
#[track_caller]
fn wait(
    socket: &mut WaylandSocket,
    state: &mut CompositorState,
    child: &mut Process,
    log: &Path,
    mut ready: impl FnMut(&CompositorState) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        tick(socket, state);
        if ready(state) {
            return;
        }
        assert!(
            Instant::now() < deadline && child.0.try_wait().unwrap().is_none(),
            "native badge did not update at {}: {}",
            std::panic::Location::caller(),
            fs::read_to_string(log).unwrap()
        );
    }
}
fn wait_count(socket: &mut WaylandSocket, state: &mut CompositorState, count: u32) {
    let deadline = Instant::now() + Duration::from_secs(5);
    let name = if count == 0 { "Notifications".into() } else { format!("Notifications ({count})") };
    loop {
        tick(socket, state);
        let trees = socket.inspect_surfaces();
        let named = trees.bands.values().any(|a| {
            let value = match a {
                sankasi_compositor::inspect::A11y::Given(bytes) => {
                    serde_json::from_slice::<serde_json::Value>(bytes).ok()
                }
                sankasi_compositor::inspect::A11y::Tree(v) => Some(v.clone()),
                _ => None,
            };
            fn contains(v: &serde_json::Value, name: &str) -> bool {
                v["name"].as_str() == Some(name)
                    || v["children"]
                        .as_array()
                        .is_some_and(|children| children.iter().any(|n| contains(n, name)))
            }
            value.is_some_and(|v| contains(&v, &name))
        });
        if named {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the bar's actual accessible name must report {name} before checking its pixels"
        );
    }
}
fn layout(runtime: &Path, i: usize) -> Option<(f64, f64)> {
    let j: serde_json::Value = serde_json::from_slice(
        &fs::read(runtime.join(format!("sankasi/top-bar-layout-sankasi-output-{i}.json"))).ok()?,
    )
    .ok()?;
    let e = j
        .as_array()?
        .iter()
        .find(|e| e["kind"] == "notifications")?;
    Some((e["x"].as_f64()?, e["w"].as_f64()?))
}
fn frame(state: &CompositorState, i: usize) -> Option<&ClientBufferPixels> {
    state
        .shell_surfaces
        .values()
        .find(|s| {
            s.kind == ShellKind::TopBar
                && s.output_id
                    .as_ref()
                    .map(|o| o.0.as_str())
                    .unwrap_or("sankasi-output-0")
                    == format!("sankasi-output-{i}")
        })?
        .client_pixels
        .as_ref()
}
fn crop(frame: &ClientBufferPixels, x: f64, w: f64, scale: u32) -> Vec<u8> {
    let mut result = Vec::new();
    for y in 0..12 * scale {
        for px in
            ((x + w - 14.0) * scale as f64).round() as u32..((x + w) * scale as f64).round() as u32
        {
            let offset = ((y * frame.width + px) * 4) as usize;
            result.extend_from_slice(&frame.pixels[offset..offset + 4]);
        }
    }
    result
}
fn danger_pixels(frame: &ClientBufferPixels, x: f64, w: f64, scale: u32) -> Vec<(u32, u32)> {
    let colour = sankasi_ui::theme::Theme::dark().danger;
    let left = ((x + w - 14.0) * scale as f64).round() as u32;
    let right = ((x + w) * scale as f64).round() as u32;
    (0..12 * scale)
        .flat_map(|y| (left..right).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let offset = ((y * frame.width + x) * 4) as usize;
            frame.pixels[offset..offset + 4] == [colour[0], colour[1], colour[2], 255]
        })
        .collect()
}
#[test]
fn bl1201_live_unread_counts_show_one_dot_on_both_bars_and_clear_on_open() {
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("runtime");
    fs::create_dir(&runtime).unwrap();
    let _env = Environment(env_lock(), 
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
    let daemon = Daemon::start(&runtime.join("sankasi-notifications.sock"));
    daemon.set(0);
    let first = OutputConfig {
        physical_size: (1280, 720),
        ..Default::default()
    };
    let second = OutputConfig {
        physical_size: (1920, 1080),
        scale: 2.0,
        ..Default::default()
    };
    let mut state = CompositorState::new(first.clone());
    state.outputs.push(OutputInfo {
        id: OutputId(2),
        config: second.clone(),
        position: (1280, 0),
        active: true,
        primary: false,
    });
    let mut socket = WaylandSocket::bind_with_output(&first).unwrap();
    socket.shell_filter_off_for_tests();
    socket.add_output(&second, (1280, 0));
    let log = root.path().join("bar.log");
    let mut child = Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env(
                "SANKASI_NOTIFICATIONS_SOCKET",
                runtime.join("sankasi-notifications.sock"),
            )
            .stdout(Stdio::null())
            .stderr(fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    wait(&mut socket, &mut state, &mut child, &log, |s| {
        (0..2).all(|i| frame(s, i).is_some() && layout(&runtime, i).is_some())
    });
    let rects = [layout(&runtime, 0).unwrap(), layout(&runtime, 1).unwrap()];
    let zero: Vec<_> = (0..2)
        .map(|i| {
            let (x, w) = rects[i];
            assert!(danger_pixels(frame(&state, i).unwrap(), x, w, (i + 1) as u32).is_empty());
            crop(frame(&state, i).unwrap(), x, w, (i + 1) as u32)
        })
        .collect();
    daemon.set(1);
    wait(&mut socket, &mut state, &mut child, &log, |s| {
        (0..2).all(|i| {
            let (x, w) = rects[i];
            !danger_pixels(frame(s, i).unwrap(), x, w, (i + 1) as u32).is_empty()
        })
    });
    let one: Vec<_> = (0..2)
        .map(|i| {
            let (x, w) = rects[i];
            crop(frame(&state, i).unwrap(), x, w, (i + 1) as u32)
        })
        .collect();
    for count in [3, 120] {
        daemon.set(count);
        // The actual Wayland accessibility tree proves this count reached the
        // bar; equal dot pixels alone could accidentally accept a stale poll.
        wait_count(&mut socket, &mut state, count);
        for i in 0..2 {
            let (x, w) = rects[i];
            assert_eq!(
                crop(frame(&state, i).unwrap(), x, w, (i + 1) as u32),
                one[i],
                "unread {count} must remain a dot on output {i}"
            );
        }
    }
    let bar = state
        .shell_surfaces
        .values()
        .find(|s| {
            s.kind == ShellKind::TopBar
                && s.output_id
                    .as_ref()
                    .map(|o| o.0.as_str())
                    .unwrap_or("sankasi-output-0")
                    == "sankasi-output-0"
        })
        .unwrap()
        .id;
    let (x, w) = rects[0];
    socket.send_pointer_to_layer(bar, (0, 0), x + w / 2.0, 14.0, Some((0x110, true)));
    tick(&mut socket, &mut state);
    socket.send_pointer_to_layer(bar, (0, 0), x + w / 2.0, 14.0, Some((0x110, false)));
    wait(&mut socket, &mut state, &mut child, &log, |s| {
        s.shell_surfaces
            .values()
            .any(|s| s.namespace == "sankasi-notifications" && s.client_pixels.is_some())
            && (0..2).all(|i| {
                let (x, w) = rects[i];
                danger_pixels(frame(s, i).unwrap(), x, w, (i + 1) as u32).is_empty()
            })
            && daemon.marked.lock().unwrap().len() == 120
    });
    assert!(daemon
        .list
        .lock()
        .unwrap()
        .iter()
        .all(|n| n["read"] == true));
    // The daemon acknowledges MarkRead: the next polls must not resurrect it.
    let until = Instant::now() + Duration::from_millis(1100);
    while Instant::now() < until {
        tick(&mut socket, &mut state);
        for i in 0..2 {
            let (x, w) = rects[i];
            assert!(danger_pixels(frame(&state, i).unwrap(), x, w, (i + 1) as u32).is_empty());
        }
    }
    // Dismiss the centre and leave the button before comparing idle pixels:
    // an open menu intentionally selects its trigger on every output.
    socket.send_keyboard_key(1, true, None, &mut state);
    socket.send_keyboard_key(1, false, None, &mut state);
    socket.send_pointer_motion(500.0, 200.0, None, &state);
    let diag_until = Instant::now() + Duration::from_secs(8);
    while !(!state.shell_surfaces.values().any(|s| s.namespace == "sankasi-notifications")
        && { let (x, w) = rects[1]; crop(frame(&state, 1).unwrap(), x, w, 2) == zero[1] })
    {
        tick(&mut socket, &mut state);
        if Instant::now() > diag_until {
            let (x, w) = rects[1];
            let now = crop(frame(&state, 1).unwrap(), x, w, 2);
            let diff: Vec<usize> = now.iter().zip(&zero[1]).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
            panic!("secondary bell never returned to idle: popup open={}, {} of {} bytes differ, first {:?}, now[..8]={:?} idle[..8]={:?}\nBAR LOG TAIL:\n{}",
                state.shell_surfaces.values().any(|s| s.namespace == "sankasi-notifications"),
                diff.len(), now.len(), &diff[..diff.len().min(6)],
                &now[diff.first().copied().unwrap_or(0)..][..4.min(now.len())], &zero[1][diff.first().copied().unwrap_or(0)..][..4.min(now.len())],
                { let l = fs::read_to_string(&log).unwrap_or_default(); let v: Vec<&str> = l.lines().filter(|x| x.contains("BL1623") || x.contains("popup")).collect(); v[v.len().saturating_sub(40)..].join("\n") });
        }
    }
    // After dismissal, the secondary bar must return to its exact idle cap.
    let (x, w) = rects[1];
    assert_eq!(crop(frame(&state, 1).unwrap(), x, w, 2), zero[1]);
}

#[path = "support/bl1379.rs"]
mod bl1379;
