//! CG9: presentation timing on the compositor's real socket, headless, with real Wayland clients. The compositor
//! offers wp_presentation on CLOCK_MONOTONIC; a commit's feedback is answered when the frame showing it is
//! presented, with that frame's time, refresh, vblank counter and kind (vsync, hardware clock and completion on a
//! display); a commit replaced before it was shown is discarded; every window gets its frame callback at once with
//! the same presentation time, so they draw their next frames for the same vblank; and while nothing new is shown
//! callbacks come at most once a refresh.
#![cfg(feature = "wayland")]
use sankasi_compositor::backend::Presented;
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_output, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, QueueHandle, WEnum};
use wayland_protocols::wp::presentation_time::client::{wp_presentation, wp_presentation_feedback};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Debug, Clone, PartialEq)]
enum Fb {
    Presented {
        time: Duration,
        refresh_ns: u32,
        seq: u64,
        flags: u32,
    },
    Discarded,
}

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    presentation: Option<wp_presentation::WpPresentation>,
    clock: Option<u32>,
    configured: bool,
    /// time (ms) of each frame callback
    frames: Vec<u32>,
    /// feedback by the user data given to it
    feedback: Vec<(u32, Fb)>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(
        s: &mut Self,
        r: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = e
        {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, qh, ())),
                "wp_presentation" => s.presentation = Some(r.bind(name, 1, qh, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<wp_presentation::WpPresentation, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wp_presentation::WpPresentation,
        e: wp_presentation::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_presentation::Event::ClockId { clk_id } = e {
            s.clock = Some(clk_id);
        }
    }
}
impl Dispatch<wp_presentation_feedback::WpPresentationFeedback, u32> for Client {
    fn event(
        s: &mut Self,
        _: &wp_presentation_feedback::WpPresentationFeedback,
        e: wp_presentation_feedback::Event,
        tag: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            wp_presentation_feedback::Event::Presented {
                tv_sec_hi,
                tv_sec_lo,
                tv_nsec,
                refresh,
                seq_hi,
                seq_lo,
                flags,
            } => s.feedback.push((
                *tag,
                Fb::Presented {
                    time: Duration::new(((tv_sec_hi as u64) << 32) | tv_sec_lo as u64, tv_nsec),
                    refresh_ns: refresh,
                    seq: ((seq_hi as u64) << 32) | seq_lo as u64,
                    flags: match flags {
                        WEnum::Value(k) => k.bits(),
                        WEnum::Unknown(b) => b,
                    },
                },
            )),
            wp_presentation_feedback::Event::Discarded => s.feedback.push((*tag, Fb::Discarded)),
            _ => {}
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
    fn event(
        _: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        e: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            wm.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
    fn event(
        s: &mut Self,
        xs: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            xs.ack_configure(serial);
            s.configured = true;
        }
    }
}
impl Dispatch<wl_callback::WlCallback, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wl_callback::WlCallback,
        e: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { callback_data } = e {
            s.frames.push(callback_data);
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_output::WlOutput);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);

struct Win {
    _conn: Connection,
    q: EventQueue<Client>,
    qh: QueueHandle<Client>,
    c: Client,
    surface: wl_surface::WlSurface,
    buf: wl_buffer::WlBuffer,
    _top: xdg_toplevel::XdgToplevel,
}

impl Win {
    fn open(path: &std::path::Path, app_id: &str) -> Win {
        let conn = Connection::from_socket(std::os::unix::net::UnixStream::connect(path).unwrap())
            .unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = Client::default();
        q.roundtrip(&mut c).unwrap();
        q.roundtrip(&mut c).unwrap(); // the clock id comes after the bind
        let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
        let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
        let top = xs.get_toplevel(&qh, ());
        top.set_app_id(app_id.into());
        surface.commit();
        while !c.configured {
            q.blocking_dispatch(&mut c).unwrap();
        }
        let (w, h) = (64, 48);
        let f = tempfile::tempfile().unwrap();
        f.set_len((w * h * 4) as u64).unwrap();
        let pool = c
            .shm
            .as_ref()
            .unwrap()
            .create_pool(f.as_fd(), w * h * 4, &qh, ());
        let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
        Win {
            _conn: conn,
            q,
            qh,
            c,
            surface,
            buf,
            _top: top,
        }
    }
    /// A new frame: attach, damage, ask for a frame callback and (with a tag) presentation feedback, commit.
    fn commit(&mut self, feedback: Option<u32>) {
        if let Some(tag) = feedback {
            self.c
                .presentation
                .as_ref()
                .expect("the compositor offers wp_presentation")
                .feedback(&self.surface, &self.qh, tag);
        }
        self.surface.frame(&self.qh, ());
        self.surface.attach(Some(&self.buf), 0, 0);
        self.surface.damage_buffer(0, 0, 64, 48);
        self.surface.commit();
        self._conn.flush().unwrap();
    }
    fn until(&mut self, done: impl Fn(&Client) -> bool) {
        let t0 = Instant::now();
        while !done(&self.c) {
            assert!(t0.elapsed() < Duration::from_secs(10), "timed out");
            self.q.roundtrip(&mut self.c).unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn desk(tag: &str) -> (WaylandSocket, CompositorState, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("sankasi-cg9-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let _g = ENV.lock().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let state = CompositorState::new(out.clone());
    let sock = WaylandSocket::bind_with_output(&out).unwrap();
    let path = sock.socket_path().to_path_buf();
    (sock, state, path)
}

/// The compositor side: serve clients; `frames` says, per pass, what reached the screen (None: nothing new).
fn serve(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    stop: &mpsc::Receiver<()>,
    mut frames: impl FnMut() -> Option<Presented>,
) {
    let t0 = Instant::now();
    while matches!(stop.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)) && t0.elapsed() < Duration::from_secs(20) {
        sock.poll_clients(state).unwrap();
        sock.send_frame_callbacks(frames(), &[]);
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// What a display reports for a frame: its vblank time, refresh and counter, from the page flip.
fn vblank(seq: u64) -> Presented {
    Presented {
        time: Duration::new(1000 + seq, 500_000),
        refresh: Duration::from_nanos(16_666_666),
        seq,
        hw: true,
    }
}

const VSYNC_HW: u32 = 0x1 | 0x2 | 0x4; // vsync | hw_clock | hw_completion

#[test]
fn feedback_reports_the_frame_that_showed_the_commit() {
    let (mut sock, mut state, path) = desk("feedback");
    let (stop_tx, stop_rx) = mpsc::channel();
    let t = std::thread::spawn(move || {
        let mut w = Win::open(&path, "com.example.timing");
        assert_eq!(w.c.clock, Some(libc_clock_monotonic()), "CLOCK_MONOTONIC");
        // a commit replaced before any frame showed it is discarded; the one shown is presented
        w.commit(Some(1));
        w.commit(Some(2));
        w.until(|c| c.feedback.len() >= 2);
        let fb = w.c.feedback.clone();
        stop_tx.send(()).unwrap();
        fb
    });
    // the first passes show nothing (the commits arrive); then one frame at vblank 7
    let mut n = 0;
    serve(&mut sock, &mut state, &stop_rx, || {
        n += 1;
        (n % 40 == 0).then(|| vblank(7))
    });
    let fb = t.join().unwrap();
    assert_eq!(fb[0], (1, Fb::Discarded), "{fb:?}");
    assert_eq!(
        fb[1],
        (
            2,
            Fb::Presented {
                time: Duration::new(1007, 500_000),
                refresh_ns: 16_666_666,
                seq: 7,
                flags: VSYNC_HW
            }
        )
    );
}

#[test]
fn every_window_gets_its_callback_with_the_same_presentation_time() {
    let (mut sock, mut state, path) = desk("step");
    let (stop_tx, stop_rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    let (go_tx, go_rx) = mpsc::channel::<()>();
    let go_rx = std::sync::Arc::new(std::sync::Mutex::new(go_rx));
    let mut ts = vec![];
    for i in 0..2 {
        let (path, ready_tx, go) = (path.clone(), ready_tx.clone(), go_rx.clone());
        ts.push(std::thread::spawn(move || {
            let mut w = Win::open(&path, &format!("com.example.step{i}"));
            w.commit(None);
            w.until(|c| !c.frames.is_empty()); // the frame that mapped it
            ready_tx.send(()).unwrap();
            go.lock().unwrap().recv().unwrap();
            let before = w.c.frames.len();
            w.commit(None);
            w.until(|c| c.frames.len() > before);
            *w.c.frames.last().unwrap()
        }));
    }
    let stop_tx2 = stop_tx.clone();
    let waiter = std::thread::spawn(move || {
        ready_rx.recv().unwrap();
        ready_rx.recv().unwrap();
        // both have asked for their next callback before the frame
        std::thread::sleep(Duration::from_millis(100));
        go_tx.send(()).unwrap();
        go_tx.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        stop_tx2.send(()).unwrap();
    });
    let shown = std::cell::Cell::new(0u64);
    serve(&mut sock, &mut state, &stop_rx, || {
        shown.set(shown.get() + 1);
        Some(vblank(shown.get()))
    });
    waiter.join().unwrap();
    let times: Vec<u32> = ts.into_iter().map(|t| t.join().unwrap()).collect();
    assert_eq!(times[0], times[1], "the same frame time for both windows");
    // the callback time is the presentation time (ms on CLOCK_MONOTONIC), not the compositor's own counter
    assert!(times[0] >= 1_000_000, "{times:?}");
    drop(stop_tx);
}

#[test]
fn while_nothing_is_shown_callbacks_come_at_most_once_a_refresh() {
    let (mut sock, mut state, path) = desk("idle");
    let (stop_tx, stop_rx) = mpsc::channel();
    let t = std::thread::spawn(move || {
        let mut w = Win::open(&path, "com.example.idle");
        // a client that draws on every callback, for 300 ms
        let t0 = Instant::now();
        let mut got = 0;
        while t0.elapsed() < Duration::from_millis(300) {
            let before = w.c.frames.len();
            w.surface.frame(&w.qh, ());
            w.surface.commit();
            w.until(|c| c.frames.len() > before);
            got += 1;
        }
        stop_tx.send(()).unwrap();
        got
    });
    // the compositor passes every millisecond but shows nothing new
    serve(&mut sock, &mut state, &stop_rx, || None);
    let got = t.join().unwrap();
    assert!(
        (10..=21).contains(&got),
        "{got} callbacks in 300 ms at 60 Hz"
    );
}

fn libc_clock_monotonic() -> u32 {
    1 // CLOCK_MONOTONIC on Linux
}
