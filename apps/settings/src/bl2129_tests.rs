//! BL2129: the Display pane against a real compositor. A compositor runs on its own thread (its Wayland socket, its output manager
//! and the same application of a client's configuration as the live loop makes: `apply_preview`), Settings' own display code
//! talks to it over that socket, and what the compositor's output is and what Settings reads and saved are compared at each step:
//! scale 1 to 2 applies and Settings agrees on the size; with no answer the countdown reverts the output and the saved
//! configuration; with Keep it stays and is saved as confirmed.
use sankasi_compositor::config::platform_files::PendingDisplayChange;
use sankasi_compositor::output_management;
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// What the compositor's primary output is right now.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Output {
    physical: (u32, u32),
    logical: (u32, u32),
    scale: f64,
}

struct Compositor {
    output: Arc<Mutex<Output>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    clients: mpsc::Sender<std::os::unix::net::UnixStream>,
    name: String,
}

impl Compositor {
    fn start() -> Self {
        // the headless socket needs no environment; clients are handed over as socket pairs (see `connect`)
        let name = "HEADLESS-1".to_string();
        let cfg = OutputConfig { name: name.clone(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal, ..Default::default() };
        let snapshot = |s: &CompositorState| Output { physical: s.output.physical_size, logical: s.output.logical_size(), scale: s.output.scale };
        let output = Arc::new(Mutex::new(Output { physical: (1920, 1080), logical: (1920, 1080), scale: 1.0 }));
        let stop = Arc::new(AtomicBool::new(false));
        let (clients, new_clients) = mpsc::channel::<std::os::unix::net::UnixStream>();
        let (out, halt) = (output.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            let mut state = CompositorState::new(cfg.clone());
            let mut sock = WaylandSocket::bind_headless();
            sock.shell_filter_off_for_tests();
            let mut pending_display: Option<PendingDisplayChange> = None;
            while !halt.load(Ordering::SeqCst) {
                while let Ok(stream) = new_clients.try_recv() {
                    stream.set_nonblocking(true).unwrap();
                    sock.insert_trusted_with(stream, false).unwrap();
                }
                sock.poll_clients(&mut state).unwrap();
                let mut epoch = sock.sync_output_management(&state);
                // the live loop's own handling of a client's configuration (main.rs, BL416)
                for apply in output_management::take_pending_applies() {
                    if !apply.heads.is_empty() && apply.serial != epoch {
                        if let Some(reply) = &apply.reply { reply.cancelled(); }
                        continue;
                    }
                    if apply.validate_positions(&state).is_err() {
                        if let Some(reply) = &apply.reply { reply.failed(); }
                        continue;
                    }
                    let named = apply.named_changes();
                    if output_management::apply_preview(&mut state, &named, &mut pending_display) {
                        sock.set_output(&state.output);
                    }
                    epoch = sock.sync_output_management(&state);
                    apply.succeeded();
                }
                *out.lock().unwrap() = snapshot(&state);
                std::thread::sleep(Duration::from_millis(2));
            }
        });
        Compositor { output, stop, thread: Some(thread), clients, name }
    }
    /// Settings' display code on this thread connects to this compositor, not to whatever the environment names.
    fn connect(&self) {
        let clients = self.clients.clone();
        crate::wlr_outputs::set_test_connector(Some(Box::new(move || {
            let (client, server) = std::os::unix::net::UnixStream::pair()?;
            clients.send(server).map_err(|_| std::io::Error::other("the compositor has stopped"))?;
            Ok(client)
        })));
    }
    fn output(&self) -> Output {
        *self.output.lock().unwrap()
    }
    #[track_caller]
    fn wait_for(&self, what: &str, f: impl Fn(Output) -> bool) -> Output {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let o = self.output();
            if f(o) {
                return o;
            }
            assert!(Instant::now() < end, "the compositor never reached {what}: {o:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Compositor {
    fn drop(&mut self) {
        crate::wlr_outputs::set_test_connector(None);
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn saved() -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(crate::desktop_config::config_path_for_layout()).unwrap_or_else(|_| "{}".into())).unwrap()
}

#[test]
fn bl2129_display_scale_applies_through_the_compositor_reverts_on_timeout_and_stays_on_keep() {
    let comp = Compositor::start();
    comp.connect();
    let scale = |s: f64| crate::display_layout::ModeEdit::Scale(s);
    let name = comp.name.clone();
    assert_eq!(comp.output().scale, 1.0);
    // the Settings view of the output at the start, through the real protocol
    let before = crate::display_layout::current_settings(&name).expect("Settings reads the output");
    assert_eq!((before.width, before.height, before.scale), (1920, 1080, 1.0));

    // 1 -> 2: applies; the compositor's output and what Settings reads agree, and the choice is saved while it is previewed
    crate::display_layout::begin(crate::display_layout::Edit::Output(name.clone(), scale(2.0))).expect("the change applies");
    let after = comp.wait_for("scale 2", |o| o.scale == 2.0);
    assert_eq!((after.physical, after.logical), ((1920, 1080), (960, 540)), "at scale 2 the 1920 x 1080 output is 960 x 540 logical");
    let settings = crate::display_layout::current_settings(&name).unwrap();
    assert_eq!((settings.width, settings.height, settings.scale), (after.physical.0 as i32, after.physical.1 as i32, after.scale), "Settings reads the compositor's own mode and scale");
    assert_eq!((settings.width as f64 / settings.scale, settings.height as f64 / settings.scale), (after.logical.0 as f64, after.logical.1 as f64), "and the logical size follows from them");
    assert!(crate::display_layout::pending(), "the Keep changes countdown is running");
    assert!((1..=15).contains(&crate::display_layout::remaining()), "with up to 15 seconds left: {}", crate::display_layout::remaining());
    assert_eq!(saved()["display_scale"], serde_json::json!(2.0), "the preview is already written to the configuration");

    // nobody answers: after the 15 seconds the output and the saved configuration go back
    assert!(!crate::display_layout::tick(Instant::now() + Duration::from_secs(5)), "five seconds in, nothing reverts");
    assert!(crate::display_layout::tick(Instant::now() + Duration::from_secs(16)), "after 15 seconds the countdown reverts");
    let back = comp.wait_for("scale 1 again", |o| o.scale == 1.0);
    assert_eq!((back.physical, back.logical), ((1920, 1080), (1920, 1080)), "the output returned to the previous mode");
    assert!(!crate::display_layout::pending());
    assert!(saved().get("display_scale").is_none_or(|v| v == &serde_json::json!(1.0)), "the saved scale is back to the previous one: {}", saved());
    let settings = crate::display_layout::current_settings(&name).unwrap();
    assert_eq!((settings.width, settings.height, settings.scale), (1920, 1080, 1.0), "and Settings reads the same");

    // 1 -> 2 again, and Keep: it stays, and is saved as confirmed
    crate::display_layout::begin(crate::display_layout::Edit::Output(name.clone(), scale(2.0))).expect("the change applies again");
    comp.wait_for("scale 2 again", |o| o.scale == 2.0);
    crate::display_layout::keep().expect("Keep succeeds");
    assert!(!crate::display_layout::pending(), "Keep ends the countdown");
    assert!(!crate::display_layout::tick(Instant::now() + Duration::from_secs(60)), "nothing reverts a kept change");
    std::thread::sleep(Duration::from_millis(100));
    let kept = comp.output();
    assert_eq!((kept.physical, kept.logical, kept.scale), ((1920, 1080), (960, 540), 2.0), "the kept change is still on the compositor's output");
    let config = saved();
    assert_eq!(config["display_scale"], serde_json::json!(2.0), "and saved: {config}");
    assert!(config.get("display_confirmed_at").is_some_and(|v| v.is_u64()), "marked confirmed: {config}");
    let settings = crate::display_layout::current_settings(&name).unwrap();
    assert_eq!((settings.width, settings.height, settings.scale), (1920, 1080, 2.0), "Settings reads the kept scale");
}
