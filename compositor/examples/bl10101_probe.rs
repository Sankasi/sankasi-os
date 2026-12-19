//! BL10101 verification probe (not shipped): maps two real xdg_toplevel windows on the live compositor,
//! neither negotiating xdg-decoration, like gcr-prompter does: one with the keyring prompter's app id
//! (the compositor must NOT draw its own traffic-light bar over it) and one with an ordinary app id
//! (the bar must stay). Each window gets a dark buffer with a lighter "header" strip so the screenshot
//! shows whether a server-side frame wraps the client's own bar.
//!
//!   WAYLAND_DISPLAY=wayland-0 cargo run -p sankasi-compositor --example bl10101_probe

use std::io::Write;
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

fn main() {
    let conn = Connection::connect_to_env().expect("WAYLAND_DISPLAY");
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut a = App::default();
    q.roundtrip(&mut a).unwrap();
    let (w, h) = (420i32, 260i32);
    // two distinct buffers so a screenshot tells the windows apart:
    // the keyring one gets a rust header, the ordinary one a blue header
    let mut pools = vec![];
    for (hr, hg, hb) in [(0x7c, 0x2d, 0x12u8), (0x1d, 0x4e, 0xd8)] {
        let f = tempfile::tempfile().unwrap();
        f.set_len((w * h * 4) as u64).unwrap();
        {
            let mut g = &f;
            for y in 0..h {
                for _x in 0..w {
                    let (r, gg, b) = if y < 36 { (hr, hg, hb) } else { (0x24, 0x24, 0x24) };
                    g.write_all(&[r, gg, b, 0xff]).unwrap();
                }
            }
        }
        let pool = a.shm.as_ref().unwrap().create_pool(f.as_fd(), w * h * 4, &qh, ());
        pools.push((f, pool));
    }
    let which = std::env::args().nth(1).unwrap_or_else(|| "both".into());
    let all = vec![
        ("org.gnome.keyring.Prompter", "Unlock your keyring"),
        ("org.example.plain", "Ordinary window"),
    ];
    let wins: Vec<_> = all.into_iter().filter(|(id, _)| match which.as_str() {
        "keyring" => id.contains("keyring"),
        "plain" => !id.contains("keyring"),
        _ => true,
    }).collect();
    a.configured = vec![false; wins.len()];
    let mut made = vec![];
    for (i, (id, title)) in wins.iter().enumerate() {
        let surface = a.compositor.as_ref().unwrap().create_surface(&qh, ());
        let xs = a.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, i);
        let top = xs.get_toplevel(&qh, ());
        top.set_app_id(id.to_string());
        top.set_title(title.to_string());
        surface.commit();
        made.push((surface, xs, top));
    }
    while a.configured.iter().any(|c| !c) {
        q.blocking_dispatch(&mut a).unwrap();
    }
    let mut bufs = vec![];
    for ((surface, _, _), (_, pool)) in made.iter().zip(&pools) {
        let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
        surface.attach(Some(&buf), 0, 0);
        surface.commit();
        bufs.push(buf);
    }
    q.roundtrip(&mut a).unwrap();
    println!("mapped {} probe windows", wins.len());
    loop {
        if q.blocking_dispatch(&mut a).is_err() {
            return;
        }
    }
}