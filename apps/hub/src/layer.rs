// BL5177: a full-screen wlr-layer-shell overlay with keyboard focus and an ARGB buffer.

use std::os::fd::{AsFd, AsRawFd, FromRawFd};
use std::sync::{Arc, Mutex};

use sankasi_toolkit::vibrancy;
use sankasi_toolkit::window::{keycode_to_char, Modifiers, WindowEvent};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool,
    wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, QueueHandle, WEnum};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as lshell, zwlr_layer_surface_v1 as lsurf,
};

#[derive(Default)]
struct Shared {
    size: (u32, u32),
    configured: bool,
    closed: bool,
    events: Vec<WindowEvent>,
    modifiers: Modifiers,
}

struct LState {
    shared: Arc<Mutex<Shared>>,
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    seat: Option<wl_seat::WlSeat>,
    layers: Option<lshell::ZwlrLayerShellV1>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    /// BL5177: the vibrancy manager global, if the compositor offers it.
    vibrancy_manager: Option<vibrancy::proto::sankasi_vibrancy_manager_v1::SankasiVibrancyManagerV1>,
}

pub struct LayerWindow {
    conn: Connection,
    queue: EventQueue<LState>,
    state: LState,
    shared: Arc<Mutex<Shared>>,
    surface: wl_surface::WlSurface,
    _layer: lsurf::ZwlrLayerSurfaceV1,
    buffer: Option<(memmap2::MmapMut, wl_buffer::WlBuffer, u32, u32)>,
    /// BL5177: the vibrancy object for this surface, created lazily on first set_vibrancy call.
    vibrancy: Option<vibrancy::proto::sankasi_vibrancy_v1::SankasiVibrancyV1>,
    /// BL5177: cached regions to avoid redundant protocol traffic.
    vibrancy_regions: Vec<vibrancy::Region>,
}

impl LayerWindow {
    /// Construct the overlay using the toolkit window configuration shape.
    /// Layer-shell intentionally ignores the requested xdg size/title: the
    /// compositor owns the full-screen surface and the app draws its card.
    pub fn new_with_config(_config: sankasi_toolkit::window::WindowConfig) -> Result<Self, Box<dyn std::error::Error>> {
        Self::new("sankasi-launcher")
    }

    pub fn scale_f(&self) -> f32 { 1.0 }

    pub fn wait_events_or_fds(&mut self, _fds: &[std::os::fd::RawFd], timeout_ms: i32) -> Vec<WindowEvent> {
        self.wait_events(timeout_ms)
    }

    /// Connect and map an Overlay layer surface with namespace `namespace`; waits (up to 5 s)
    /// for the first configure.
    pub fn new(namespace: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let conn = Connection::connect_to_env()?;
        let mut queue = conn.new_event_queue::<LState>();
        let qh = queue.handle();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let mut state = LState {
            shared: shared.clone(),
            compositor: None,
            shm: None,
            seat: None,
            layers: None,
            keyboard: None,
            pointer: None,
            vibrancy_manager: None,
        };
        conn.display().get_registry(&qh, ());
        queue.roundtrip(&mut state)?;
        queue.roundtrip(&mut state)?; // seat capabilities arrive after the binds

        let compositor = state.compositor.clone().ok_or("no wl_compositor")?;
        let layers = state.layers.clone().ok_or("no zwlr_layer_shell_v1")?;
        let surface = compositor.create_surface(&qh, ());
        let layer = layers.get_layer_surface(
            &surface,
            None,
            lshell::Layer::Top,
            namespace.into(),
            &qh,
            (),
        );
        use lsurf::Anchor as A;
        layer.set_anchor(A::Top | A::Bottom | A::Left | A::Right);
        layer.set_size(0, 0);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(lsurf::KeyboardInteractivity::Exclusive);
        surface.commit();

        let t0 = std::time::Instant::now();
        while !shared.lock().unwrap().configured {
            if t0.elapsed() > std::time::Duration::from_secs(5) {
                return Err("the compositor never configured the layer surface".into());
            }
            queue.blocking_dispatch(&mut state)?;
        }
        Ok(Self {
            conn,
            queue,
            state,
            shared,
            surface,
            _layer: layer,
            buffer: None,
            vibrancy: None,
            vibrancy_regions: Vec::new(),
        })
    }

    pub fn size(&self) -> (u32, u32) {
        self.shared.lock().unwrap().size
    }

    pub fn is_closed(&self) -> bool {
        self.shared.lock().unwrap().closed
    }

    /// BL5177: whether the compositor offers vibrancy for layer surfaces.
    pub fn vibrancy_supported(&self) -> bool {
        self.state.vibrancy_manager.is_some()
    }

    /// BL5177: declare the frosted (vibrancy) regions of this layer surface, in logical pixels
    /// (x, y, width, height, material). Material 4 is card (docs/design/card-glass.md §1.1).
    /// An empty list clears previously declared regions. Returns whether the compositor was told.
    pub fn set_vibrancy(&mut self, regions: &[vibrancy::Region]) -> bool {
        if self.vibrancy_regions == regions {
            return false;
        }
        let Some(mgr) = self.state.vibrancy_manager.clone() else {
            return false;
        };
        let qh = self.queue.handle();
        let obj = self
            .vibrancy
            .get_or_insert_with(|| mgr.get_vibrancy(&self.surface, &qh, ()))
            .clone();
        obj.begin();
        for &(x, y, w, h, m) in regions {
            obj.add(x, y, w as i32, h as i32, m);
        }
        obj.commit();
        self.vibrancy_regions = regions.to_vec();
        let _ = self.conn.flush();
        true
    }

    /// Block until an event arrives or `timeout_ms` passes; returns the pending events.
    pub fn wait_events(&mut self, timeout_ms: i32) -> Vec<WindowEvent> {
        let _ = self.conn.flush();
        let pending = self.queue.dispatch_pending(&mut self.state).unwrap_or(0);
        let have = !self.shared.lock().unwrap().events.is_empty();
        if pending == 0 && !have {
            if let Some(guard) = self.queue.prepare_read() {
                let mut pfd = libc::pollfd {
                    fd: guard.connection_fd().as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                // SAFETY: one pollfd we own.
                let n = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
                if n > 0 && pfd.revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0 {
                    let _ = guard.read();
                } else {
                    drop(guard);
                }
            }
            let _ = self.queue.dispatch_pending(&mut self.state);
            let _ = self.conn.flush();
        }
        std::mem::take(&mut self.shared.lock().unwrap().events)
    }

    /// Show `argb` (premultiplied ARGB8888, `size()` pixels, row-major) and commit.
    pub fn present(&mut self, argb: &[u32]) {
        let (w, h) = self.size();
        if w == 0 || h == 0 || argb.len() < (w * h) as usize {
            return;
        }
        let bytes = (w * h * 4) as usize;
        let realloc = !matches!(&self.buffer, Some((_, _, bw, bh)) if *bw == w && *bh == h);
        if realloc {
            let Some(shm) = self.state.shm.clone() else { return };
            let Ok(file) = memfd(bytes) else { return };
            let Ok(mmap) = (unsafe { memmap2::MmapMut::map_mut(&file) }) else { return };
            let qh = self.queue.handle();
            let pool = shm.create_pool(file.as_fd(), bytes as i32, &qh, ());
            let buf = pool.create_buffer(
                0,
                w as i32,
                h as i32,
                (w * 4) as i32,
                wl_shm::Format::Argb8888,
                &qh,
                (),
            );
            pool.destroy();
            if let Some((_, old, _, _)) = self.buffer.take() {
                old.destroy();
            }
            self.buffer = Some((mmap, buf, w, h));
        }
        if let Some((mmap, buf, _, _)) = self.buffer.as_mut() {
            // SAFETY: u32 pixels viewed as bytes, length checked above.
            let src = unsafe { std::slice::from_raw_parts(argb.as_ptr() as *const u8, bytes) };
            mmap[..bytes].copy_from_slice(src);
            self.surface.attach(Some(buf), 0, 0);
            self.surface.damage_buffer(0, 0, w as i32, h as i32);
            self.surface.commit();
        }
    }
}

fn memfd(size: usize) -> std::io::Result<std::fs::File> {
    // SAFETY: memfd_create with a NUL-terminated name.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_memfd_create,
            c"sankasi-hub-shm".as_ptr(),
            libc::MFD_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: a fresh descriptor we own.
    let f = unsafe { std::fs::File::from_raw_fd(fd as i32) };
    f.set_len(size as u64)?;
    Ok(f)
}

impl Dispatch<wl_registry::WlRegistry, ()> for LState {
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
                "wl_seat" => s.seat = Some(r.bind(name, 5, qh, ())),
                "zwlr_layer_shell_v1" => s.layers = Some(r.bind(name, 4, qh, ())),
                // BL5177: bind the vibrancy manager so LayerWindow can declare frosted card regions.
                "sankasi_vibrancy_manager_v1" => {
                    let m = r.bind::<
                        vibrancy::proto::sankasi_vibrancy_manager_v1::SankasiVibrancyManagerV1,
                        _,
                        _,
                    >(name, 1, qh, ());
                    s.vibrancy_manager = Some(m);
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<lsurf::ZwlrLayerSurfaceV1, ()> for LState {
    fn event(
        s: &mut Self,
        l: &lsurf::ZwlrLayerSurfaceV1,
        e: lsurf::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut g = s.shared.lock().unwrap();
        match e {
            lsurf::Event::Configure {
                serial,
                width,
                height,
            } => {
                l.ack_configure(serial);
                let resized = g.size != (width, height);
                g.size = (width, height);
                g.configured = true;
                if resized {
                    g.events.push(WindowEvent::Resized { width, height });
                }
                g.events.push(WindowEvent::RedrawNeeded);
            }
            lsurf::Event::Closed => {
                g.closed = true;
                g.events.push(WindowEvent::Closed);
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for LState {
    fn event(
        s: &mut Self,
        seat: &wl_seat::WlSeat,
        e: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(c),
        } = e
        {
            if c.contains(wl_seat::Capability::Keyboard) && s.keyboard.is_none() {
                s.keyboard = Some(seat.get_keyboard(qh, ()));
            }
            if c.contains(wl_seat::Capability::Pointer) && s.pointer.is_none() {
                s.pointer = Some(seat.get_pointer(qh, ()));
            }
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for LState {
    fn event(
        s: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        e: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut g = s.shared.lock().unwrap();
        match e {
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                ..
            } => {
                let a = mods_depressed | mods_latched | mods_locked;
                g.modifiers = Modifiers {
                    shift: a & 0x1 != 0,
                    ctrl: a & 0x4 != 0,
                    alt: a & 0x8 != 0,
                    logo: a & 0x40 != 0,
                };
            }
            wl_keyboard::Event::Key { key, state, .. } => {
                let pressed = matches!(state, WEnum::Value(wl_keyboard::KeyState::Pressed));
                let m = g.modifiers;
                g.events.push(WindowEvent::Key {
                    keycode: key,
                    pressed,
                    modifiers: m,
                });
                if pressed && !m.ctrl && !m.alt && !m.logo {
                    if let Some(ch) = keycode_to_char(key, m.shift) {
                        g.events.push(WindowEvent::TextInput {
                            text: ch.to_string(),
                        });
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for LState {
    fn event(
        s: &mut Self,
        _: &wl_pointer::WlPointer,
        e: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut g = s.shared.lock().unwrap();
        match e {
            wl_pointer::Event::Leave { .. } => g.events.push(WindowEvent::PointerLeave),
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => g.events.push(WindowEvent::PointerMotion {
                x: surface_x,
                y: surface_y,
            }),
            wl_pointer::Event::Enter {
                surface_x,
                surface_y,
                ..
            } => g.events.push(WindowEvent::PointerMotion {
                x: surface_x,
                y: surface_y,
            }),
            wl_pointer::Event::Button { button, state, .. } => {
                g.events.push(WindowEvent::PointerButton {
                    button,
                    pressed: matches!(state, WEnum::Value(wl_pointer::ButtonState::Pressed)),
                })
            }
            _ => {}
        }
    }
}

// BL5177: noop dispatchers for the vibrancy protocol objects — they carry no events.
impl Dispatch<vibrancy::proto::sankasi_vibrancy_manager_v1::SankasiVibrancyManagerV1, ()>
    for LState
{
    fn event(
        _: &mut Self,
        _: &vibrancy::proto::sankasi_vibrancy_manager_v1::SankasiVibrancyManagerV1,
        _: vibrancy::proto::sankasi_vibrancy_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<vibrancy::proto::sankasi_vibrancy_v1::SankasiVibrancyV1, ()> for LState {
    fn event(
        _: &mut Self,
        _: &vibrancy::proto::sankasi_vibrancy_v1::SankasiVibrancyV1,
        _: vibrancy::proto::sankasi_vibrancy_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(LState: ignore wl_compositor::WlCompositor);
delegate_noop!(LState: ignore wl_shm::WlShm);
delegate_noop!(LState: ignore wl_shm_pool::WlShmPool);
delegate_noop!(LState: ignore wl_buffer::WlBuffer);
delegate_noop!(LState: ignore wl_surface::WlSurface);
delegate_noop!(LState: ignore lshell::ZwlrLayerShellV1);
