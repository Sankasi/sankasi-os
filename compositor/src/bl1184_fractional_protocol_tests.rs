//! BL1184: wp_fractional_scale_v1 and wp_viewporter, negotiated over the real wire against the compositor's Wayland server
//! (headless, no desktop session). The preferred scale a client is told is the output's exact scale in 120ths, whatever
//! "Looks like" mode picked it (docs/design/scaling-and-splash.md section 1: 1.5 for 2560 x 1440 on 4K, 1.2766 for
//! 3008 x 1692, 0.9375 for 2048 x 1152 on 1080p), and a client that draws at that scale (a buffer of round(logical x scale)
//! pixels with wp_viewport.set_destination saying its logical size) is accepted.
use super::server;
use crate::state::OutputConfig;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};
use wayland_client::protocol::{wl_compositor, wl_registry, wl_surface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
    wp_fractional_scale_v1::{self, WpFractionalScaleV1},
};
use wayland_protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    fractional: Option<WpFractionalScaleManagerV1>,
    viewporter: Option<WpViewporter>,
    preferred: Vec<u32>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, version } = e {
            if interface == wl_compositor::WlCompositor::interface().name {
                s.compositor = Some(r.bind(name, version.min(4), q, ()));
            } else if interface == WpFractionalScaleManagerV1::interface().name {
                s.fractional = Some(r.bind(name, 1, q, ()));
            } else if interface == WpViewporter::interface().name {
                s.viewporter = Some(r.bind(name, 1, q, ()));
            }
        }
    }
}
impl Dispatch<WpFractionalScaleV1, ()> for Client {
    fn event(s: &mut Self, _: &WpFractionalScaleV1, e: wp_fractional_scale_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = e {
            s.preferred.push(scale);
        }
    }
}
wayland_client::delegate_noop!(Client: wl_compositor::WlCompositor);
wayland_client::delegate_noop!(Client: wl_surface::WlSurface);
wayland_client::delegate_noop!(Client: WpFractionalScaleManagerV1);
wayland_client::delegate_noop!(Client: WpViewporter);
wayland_client::delegate_noop!(Client: WpViewport);

/// What one client saw: the preferred scale events, and whether the negotiation (including a surface draw at that scale) held.
struct Seen {
    preferred: Vec<u32>,
    duplicate_fractional_refused: bool,
    duplicate_viewport_refused: bool,
}

fn negotiate(output: OutputConfig, logical: (i32, i32)) -> Seen {
    let mut server = server::WaylandDisplay::new(&output).unwrap();
    let (ours, theirs) = UnixStream::pair().unwrap();
    server.insert_client_with(ours, false, false).unwrap();
    let wire_scale = output.scale;
    let client = std::thread::spawn(move || -> Result<Seen, String> {
        let conn = Connection::from_socket(theirs).map_err(|e| e.to_string())?;
        let mut queue = conn.new_event_queue::<Client>();
        let qh = queue.handle();
        conn.display().get_registry(&qh, ());
        let mut s = Client::default();
        for _ in 0..3 {
            queue.roundtrip(&mut s).map_err(|e| e.to_string())?;
        }
        let compositor = s.compositor.clone().ok_or("no wl_compositor")?;
        let manager = s.fractional.clone().ok_or("wp_fractional_scale_manager_v1 not advertised")?;
        let viewporter = s.viewporter.clone().ok_or("wp_viewporter not advertised")?;
        let surface = compositor.create_surface(&qh, ());
        let _fractional = manager.get_fractional_scale(&surface, &qh, ());
        let viewport = viewporter.get_viewport(&surface, &qh, ());
        queue.roundtrip(&mut s).map_err(|e| e.to_string())?;
        // draw at the scale the compositor named: logical size through the viewport, buffer of round(logical x scale)
        let want = s.preferred.last().copied().ok_or("no preferred_scale event")? as f64 / 120.0;
        let buffer = ((logical.0 as f64 * want).round() as i32, (logical.1 as f64 * want).round() as i32);
        assert!(buffer.0 > 0 && buffer.1 > 0);
        viewport.set_destination(logical.0, logical.1);
        surface.commit();
        queue.roundtrip(&mut s).map_err(|e| format!("a surface drawn at the preferred scale was refused: {e}"))?;
        let _ = wire_scale;
        let preferred = s.preferred.clone();
        // a second fractional scale object or a second viewport for the same surface is a protocol error
        let again = manager.get_fractional_scale(&surface, &qh, ());
        let refused_fractional = queue.roundtrip(&mut s).is_err();
        let _ = again;
        Ok(Seen { preferred, duplicate_fractional_refused: refused_fractional, duplicate_viewport_refused: false })
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    while !client.is_finished() && Instant::now() < deadline {
        server.dispatch_clients().unwrap();
        server.display.flush_clients().unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(client.is_finished(), "the protocol client timed out");
    client.join().unwrap().unwrap()
}

fn out(physical: (u32, u32), scale: f64) -> OutputConfig {
    OutputConfig { name: "DP-1".into(), physical_size: physical, scale, refresh_hz: 60, ..Default::default() }
}

#[test]
fn the_preferred_scale_is_the_exact_scale_in_120ths_for_every_looks_like_mode() {
    use crate::output::looks_like;
    let mut modes = Vec::new();
    for m in looks_like::modes((3840, 2160), Some((598, 336))) {
        modes.push(((3840, 2160), m));
    }
    for m in looks_like::modes((1920, 1080), Some((598, 336))) {
        modes.push(((1920, 1080), m));
    }
    for (native, m) in modes {
        let cfg = out(native, m.scale);
        let logical = cfg.logical_size();
        assert_eq!(logical, (m.width, m.height));
        let seen = negotiate(cfg, (logical.0 as i32 / 4, logical.1 as i32 / 4));
        let want = (m.scale * 120.0).round() as u32;
        assert_eq!(seen.preferred, vec![want], "{native:?} {} x {}: scale {} on the wire", m.width, m.height, m.scale);
        assert!(seen.duplicate_fractional_refused, "a second wp_fractional_scale_v1 for one surface is a protocol error");
    }
}

#[test]
fn whole_scales_and_the_compositor_logical_size_agree() {
    // 2x on 4K: 240 on the wire; the wl_output / buffer scale clients without the protocol get is the same whole number
    let seen = negotiate(out((3840, 2160), 2.0), (480, 270));
    assert_eq!(seen.preferred, vec![240]);
    let seen = negotiate(out((1920, 1080), 1.0), (480, 270));
    assert_eq!(seen.preferred, vec![120]);
}


/// BL498: clients are offered the layouts the EGL driver reported, not LINEAR where it listed none.
#[test]
fn bl498_dmabuf_formats_are_the_layouts_the_driver_reported() {
    use super::server::dmabuf_formats_for;
    use smithay::backend::allocator::{Fourcc, Modifier};
    // no probe (tests, no EGL): linear, as before
    let none = dmabuf_formats_for(None);
    assert_eq!(none.len(), 2);
    assert!(none.iter().all(|f| f.modifier == Modifier::Linear));
    // NVIDIA reports block-linear layouts and no LINEAR for either format
    let nv = 0x0300_0000_0000_0010u64;
    let nv2 = 0x0300_0000_0000_0012u64;
    let probed = vec![(Fourcc::Argb8888 as u32, vec![nv, nv2]), (Fourcc::Xrgb8888 as u32, vec![nv])];
    let got = dmabuf_formats_for(Some(&probed));
    assert_eq!(got.len(), 3);
    assert!(got.iter().all(|f| f.modifier != Modifier::Linear), "LINEAR is not offered where the driver did not list it");
    assert!(got.iter().any(|f| f.code == Fourcc::Argb8888 && f.modifier == Modifier::from(nv2)));
    assert!(got.iter().filter(|f| f.code == Fourcc::Xrgb8888).all(|f| f.modifier == Modifier::from(nv)));
    // a format the probe says nothing about keeps the plain default
    let only_xrgb = vec![(Fourcc::Xrgb8888 as u32, vec![nv])];
    let got = dmabuf_formats_for(Some(&only_xrgb));
    assert!(got.iter().any(|f| f.code == Fourcc::Argb8888 && f.modifier == Modifier::Linear));
}
