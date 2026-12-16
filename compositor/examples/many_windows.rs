//! DK5 test client: one Wayland connection that opens many real xdg_toplevel windows, for the dock's overflow run on
//! the real compositor (compositor/tests/dock-100-windows-e2e.sh). The windows are the engine test's set
//! (engine/tests/dock_dk4.rs `hundred`): 5 Files windows, then three windows each of org.example.app00.., every tenth
//! window minimised. Each has a small shm buffer. It prints `mapped N (M minimised)` once every window is mapped and
//! stays connected (answering pings) until killed.
//!
//!   WAYLAND_DISPLAY=wayland-0 cargo run --example many_windows -- 100
#[cfg(feature = "wayland")]
pub mod imp {
    use std::os::fd::AsFd;
    use wayland_client::protocol::{
        wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
    };
    use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
    use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

    #[derive(Default)]
    struct App {
        compositor: Option<wl_compositor::WlCompositor>,
        shm: Option<wl_shm::WlShm>,
        wm: Option<xdg_wm_base::XdgWmBase>,
        configured: Vec<bool>,
    }
    impl Dispatch<wl_registry::WlRegistry, ()> for App {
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
                    _ => {}
                }
            }
        }
    }
    impl Dispatch<xdg_wm_base::XdgWmBase, ()> for App {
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
    impl Dispatch<xdg_surface::XdgSurface, usize> for App {
        fn event(
            s: &mut Self,
            xs: &xdg_surface::XdgSurface,
            e: xdg_surface::Event,
            i: &usize,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_surface::Event::Configure { serial } = e {
                xs.ack_configure(serial);
                s.configured[*i] = true;
            }
        }
    }
    delegate_noop!(App: ignore wl_compositor::WlCompositor);
    delegate_noop!(App: ignore wl_surface::WlSurface);
    delegate_noop!(App: ignore wl_shm::WlShm);
    delegate_noop!(App: ignore wl_shm_pool::WlShmPool);
    delegate_noop!(App: ignore wl_buffer::WlBuffer);
    delegate_noop!(App: ignore xdg_toplevel::XdgToplevel);

    /// (app id, title, minimised) of window `n` of the set, as engine/tests/dock_dk4.rs `hundred` makes them.
    pub fn set(count: usize) -> Vec<(String, String, bool)> {
        let mut w = vec![];
        for i in 0..5.min(count) {
            w.push(("org.sankasi.files".to_string(), format!("Folder {i}"), false));
        }
        'outer: for app in 0.. {
            for k in 0..3 {
                if w.len() >= count {
                    break 'outer;
                }
                let minimised = w.len() % 10 == 0;
                w.push((
                    format!("org.example.app{app:02}"),
                    format!("App {app:02} window {k}"),
                    minimised,
                ));
            }
        }
        w
    }

    pub fn run(count: usize) {
        let conn = Connection::connect_to_env().expect("WAYLAND_DISPLAY");
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut a = App::default();
        q.roundtrip(&mut a).unwrap();
        let (w, h) = (160i32, 100i32);
        let f = tempfile::tempfile().unwrap();
        f.set_len((w * h * 4) as u64).unwrap();
        {
            // an opaque mid grey, so the windows show in a frame dump
            use std::io::Write;
            let mut g = &f;
            g.write_all(&[0x80, 0x80, 0x80, 0xff].repeat((w * h) as usize))
                .unwrap();
        }
        let pool = a
            .shm
            .as_ref()
            .unwrap()
            .create_pool(f.as_fd(), w * h * 4, &qh, ());
        let wins = set(count);
        a.configured = vec![false; wins.len()];
        let mut made = vec![];
        for (i, (id, title, _)) in wins.iter().enumerate() {
            let surface = a.compositor.as_ref().unwrap().create_surface(&qh, ());
            let xs = a.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, i);
            let top = xs.get_toplevel(&qh, ());
            top.set_app_id(id.clone());
            top.set_title(title.clone());
            surface.commit();
            made.push((surface, xs, top));
        }
        while a.configured.iter().any(|c| !c) {
            q.blocking_dispatch(&mut a).unwrap();
        }
        let mut bufs = vec![];
        for (surface, _, _) in &made {
            let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
            surface.attach(Some(&buf), 0, 0);
            surface.commit();
            bufs.push(buf);
        }
        q.roundtrip(&mut a).unwrap();
        let mut minimised = 0;
        for ((_, _, top), (_, _, m)) in made.iter().zip(&wins) {
            if *m {
                top.set_minimized();
                minimised += 1;
            }
        }
        q.roundtrip(&mut a).unwrap();
        println!("mapped {} ({minimised} minimised)", made.len());
        loop {
            if q.blocking_dispatch(&mut a).is_err() {
                return;
            }
        }
    }
}

fn main() {
    let n = std::env::args()
        .nth(1)
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    #[cfg(feature = "wayland")]
    imp::run(n);
    #[cfg(not(feature = "wayland"))]
    eprintln!("many_windows needs the wayland feature ({n} windows asked)");
}
