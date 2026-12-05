//! CG3: clients hand over their buffers as dmabufs (linux-dmabuf), shared memory staying the fallback. A real Wayland
//! client on the compositor's socket, headless: a linear ARGB8888 buffer reaches the window with its pixels, an
//! XRGB8888 one is opaque whatever its fourth byte, and a layout the compositor cannot read (tiled) is refused with
//! `failed`, not a broken window. The buffers are memfds: the compositor reads a linear dmabuf through a mapping, as
//! it does a GPU buffer's.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{wl_buffer, wl_compositor, wl_registry, wl_surface};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1 as params, zwp_linux_dmabuf_v1 as dmabuf,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

const XRGB8888: u32 = 0x3432_5258;
const ARGB8888: u32 = 0x3432_5241;
const LINEAR: u64 = 0;
/// I915_FORMAT_MOD_X_TILED: a tiled layout a mapping cannot read row by row
const X_TILED: u64 = 0x0100_0000_0000_0001;

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    dmabuf: Option<dmabuf::ZwpLinuxDmabufV1>,
    formats: Vec<(u32, u64)>,
    configured: bool,
    created: Option<bool>,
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
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, qh, ())),
                "zwp_linux_dmabuf_v1" => s.dmabuf = Some(r.bind(name, 3, qh, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<dmabuf::ZwpLinuxDmabufV1, ()> for Client {
    fn event(
        s: &mut Self,
        _: &dmabuf::ZwpLinuxDmabufV1,
        e: dmabuf::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let dmabuf::Event::Modifier {
            format,
            modifier_hi,
            modifier_lo,
        } = e
        {
            s.formats
                .push((format, ((modifier_hi as u64) << 32) | modifier_lo as u64));
        }
    }
}
impl Dispatch<params::ZwpLinuxBufferParamsV1, ()> for Client {
    fn event(
        s: &mut Self,
        _: &params::ZwpLinuxBufferParamsV1,
        e: params::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            params::Event::Created { .. } => s.created = Some(true),
            params::Event::Failed => s.created = Some(false),
            _ => {}
        }
    }
    wayland_client::event_created_child!(Client, params::ZwpLinuxBufferParamsV1, [
        params::EVT_CREATED_OPCODE => (wl_buffer::WlBuffer, ()),
    ]);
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
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);

/// A memfd of `w` x `h` little-endian 32-bit pixels: B = x, G = y, R = 200, the fourth byte `a`.
fn pixels_fd(w: u32, h: u32, a: u8) -> OwnedFd {
    let fd = unsafe { libc::memfd_create(c"cg3".as_ptr(), libc::MFD_CLOEXEC) };
    assert!(fd >= 0);
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            data.extend_from_slice(&[x as u8, y as u8, 200, a]);
        }
    }
    let f = std::fs::File::from(fd.try_clone().unwrap());
    use std::io::Write;
    (&f).write_all(&data).unwrap();
    fd
}

/// A client that maps a window `app_id` with a `w` x `h` dmabuf of `format` and `modifier`; sends whether the buffer
/// was created and the dmabuf formats the compositor offered.
fn client(
    path: std::path::PathBuf,
    app_id: &'static str,
    format: u32,
    modifier: u64,
    a: u8,
    tx: mpsc::Sender<(bool, Vec<(u32, u64)>)>,
) {
    let (w, h) = (64u32, 48u32);
    let conn =
        Connection::from_socket(std::os::unix::net::UnixStream::connect(path).unwrap()).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    q.roundtrip(&mut c).unwrap();
    q.roundtrip(&mut c).unwrap();
    let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
    let top = xs.get_toplevel(&qh, ());
    top.set_app_id(app_id.into());
    surface.commit();
    while !c.configured {
        q.blocking_dispatch(&mut c).unwrap();
    }
    let fd = pixels_fd(w, h, a);
    let p = c
        .dmabuf
        .as_ref()
        .expect("the compositor offers linux-dmabuf")
        .create_params(&qh, ());
    p.add(
        fd.as_fd(),
        0,
        0,
        w * 4,
        (modifier >> 32) as u32,
        modifier as u32,
    );
    p.create(w as i32, h as i32, format, params::Flags::empty());
    while c.created.is_none() {
        q.blocking_dispatch(&mut c).unwrap();
    }
    let ok = c.created.unwrap();
    if ok {
        // the buffer came with `created`; a second, immediate one to attach (same fd and layout)
        let p2 = c.dmabuf.as_ref().unwrap().create_params(&qh, ());
        p2.add(
            fd.as_fd(),
            0,
            0,
            w * 4,
            (modifier >> 32) as u32,
            modifier as u32,
        );
        let buf = p2.create_immed(w as i32, h as i32, format, params::Flags::empty(), &qh, ());
        surface.attach(Some(&buf), 0, 0);
        surface.damage_buffer(0, 0, w as i32, h as i32);
        surface.commit();
        q.roundtrip(&mut c).unwrap();
    }
    tx.send((ok, c.formats.clone())).unwrap();
    std::thread::sleep(Duration::from_millis(500));
}

struct Desk {
    sock: WaylandSocket,
    state: CompositorState,
    dir: std::path::PathBuf,
}

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl Desk {
    fn new(tag: &str) -> Desk {
        let dir = std::env::temp_dir().join(format!("sankasi-cg3-{tag}-{}", std::process::id()));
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
        Desk { sock, state, dir }
    }
    /// Serve the clients until `rx` has the client's answer and `done` holds, or 10 s pass.
    fn serve<T>(
        &mut self,
        rx: &mpsc::Receiver<T>,
        done: impl Fn(&CompositorState) -> bool,
    ) -> Option<T> {
        let t0 = Instant::now();
        let mut got = None;
        while t0.elapsed() < Duration::from_secs(10) {
            self.sock.poll_clients(&mut self.state).unwrap();
            self.sock
                .send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
            if got.is_none() {
                got = rx.try_recv().ok();
            }
            if got.is_some() && done(&self.state) {
                return got;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        got
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The window's pixels as the CPU draws them: its copy, or read from its dmabuf (zero copy).
fn window_pixels(s: &CompositorState, app_id: &str) -> Option<(u32, u32, Vec<u8>)> {
    let w = s.windows.values().find(|w| w.app_id == app_id)?;
    let cb = sankasi_compositor::state::window_pixels(w)?;
    Some((cb.width, cb.height, cb.pixels.clone()))
}

/// The zero-copy switch is process-wide: tests run one at a time, each setting it as it needs.
static GPU_SWITCH: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn copy_mode() -> std::sync::MutexGuard<'static, ()> {
    let g = GPU_SWITCH.lock().unwrap_or_else(|e| e.into_inner());
    sankasi_compositor::gpu::set_zero_copy(false);
    g
}

#[test]
fn a_linear_dmabuf_reaches_the_window_with_its_pixels() {
    let _mode = copy_mode();
    let mut d = Desk::new("argb");
    let path = d.sock.socket_path().to_path_buf();
    let (tx, rx) = mpsc::channel();
    let t = std::thread::spawn(move || client(path, "com.example.cg3", ARGB8888, LINEAR, 180, tx));
    let (ok, formats) = d
        .serve(&rx, |s| {
            window_pixels(s, "com.example.cg3").is_some_and(|p| p.0 == 64)
        })
        .expect("the client got an answer");
    t.join().unwrap();
    assert!(ok, "a linear ARGB8888 dmabuf is accepted");
    assert!(
        formats.contains(&(ARGB8888, LINEAR)) && formats.contains(&(XRGB8888, LINEAR)),
        "{formats:?}"
    );
    let (w, h, px) = window_pixels(&d.state, "com.example.cg3").expect("the window has the buffer");
    assert_eq!((w, h), (64, 48));
    let at = |x: u32, y: u32| {
        let i = ((y * w + x) * 4) as usize;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    };
    assert_eq!(
        at(10, 20),
        [200, 20, 10, 180],
        "RGBA from B, G, R, A in memory"
    );
    assert_eq!(at(63, 47), [200, 47, 63, 180]);
}

#[test]
fn an_xrgb_dmabuf_is_opaque() {
    let _mode = copy_mode();
    let mut d = Desk::new("xrgb");
    let path = d.sock.socket_path().to_path_buf();
    let (tx, rx) = mpsc::channel();
    let t = std::thread::spawn(move || client(path, "com.example.cg3x", XRGB8888, LINEAR, 7, tx));
    let (ok, _) = d
        .serve(&rx, |s| {
            window_pixels(s, "com.example.cg3x").is_some_and(|p| p.0 == 64)
        })
        .expect("the client got an answer");
    t.join().unwrap();
    assert!(ok);
    let (_, _, px) = window_pixels(&d.state, "com.example.cg3x").unwrap();
    assert!(
        px.as_chunks::<4>().0.iter().all(|p| p[3] == 255),
        "XRGB's fourth byte is not alpha"
    );
}

#[test]
fn a_tiled_dmabuf_is_refused_not_drawn_wrong() {
    let _mode = copy_mode();
    let mut d = Desk::new("tiled");
    let path = d.sock.socket_path().to_path_buf();
    let (tx, rx) = mpsc::channel();
    let t =
        std::thread::spawn(move || client(path, "com.example.cg3t", ARGB8888, X_TILED, 255, tx));
    let (ok, _) = d.serve(&rx, |_| true).expect("the client got an answer");
    t.join().unwrap();
    assert!(
        !ok,
        "a layout the compositor cannot read is refused with `failed`"
    );
}

/// CG3 zero copy: while the GPU composes, a window's dmabuf is kept as it is (no copy on commit); the CPU still reads
/// its pixels from it when it draws (window motion, the switcher, a fallback).
#[test]
fn while_the_gpu_composes_a_dmabuf_is_not_copied() {
    let _g = GPU_SWITCH.lock().unwrap_or_else(|e| e.into_inner());
    sankasi_compositor::gpu::set_zero_copy(true);
    let mut d = Desk::new("zero");
    let path = d.sock.socket_path().to_path_buf();
    let (tx, rx) = mpsc::channel();
    let t = std::thread::spawn(move || client(path, "com.example.cg3z", ARGB8888, LINEAR, 180, tx));
    let got = d.serve(&rx, |s| {
        s.windows
            .values()
            .any(|w| w.app_id == "com.example.cg3z" && w.client_dmabuf.is_some())
    });
    sankasi_compositor::gpu::set_zero_copy(false);
    t.join().unwrap();
    assert!(got.is_some_and(|g| g.0));
    let w = d
        .state
        .windows
        .values()
        .find(|w| w.app_id == "com.example.cg3z")
        .unwrap();
    let cb = w.client_pixels.as_ref().unwrap();
    assert_eq!((cb.width, cb.height), (64, 48));
    assert!(cb.pixels.is_empty(), "no copy was made on commit");
    let (_, _, px) = window_pixels(&d.state, "com.example.cg3z").expect("read from the dmabuf");
    let i = ((20 * 64 + 10) * 4) as usize;
    assert_eq!(px[i..i + 4], [200, 20, 10, 180]);
}
