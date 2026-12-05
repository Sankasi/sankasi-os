//! Real foreign-toplevel transport, with reads deliberately split before Done.
use super::*;
use std::{
    collections::HashMap,
    os::unix::net::UnixStream,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use wayland_protocols_wlr::foreign_toplevel::v1::server::{
    zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1 as ServerHandle,
    zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1 as ServerManager,
};
use wayland_server::{Client, DataInit, Display, DisplayHandle, GlobalDispatch, New};
struct Server(Arc<Mutex<Vec<ServerHandle>>>);
impl GlobalDispatch<ServerManager, ()> for Server {
    fn bind(
        state: &mut Self,
        dh: &DisplayHandle,
        client: &Client,
        new: New<ServerManager>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let manager = init.init(new, ());
        for _ in 0..2 {
            let handle = client
                .create_resource::<ServerHandle, (), Self>(dh, 3, ())
                .unwrap();
            manager.toplevel(&handle);
            state.0.lock().unwrap().push(handle);
        }
    }
}
macro_rules! ignore_requests {
    ($resource:ty) => {
        impl wayland_server::Dispatch<$resource, ()> for Server {
            fn request(
                _: &mut Self,
                _: &Client,
                _: &$resource,
                _: <$resource as wayland_server::Resource>::Request,
                _: &(),
                _: &DisplayHandle,
                _: &mut DataInit<'_, Self>,
            ) {
            }
        }
    };
}
ignore_requests!(ServerManager);
ignore_requests!(ServerHandle);
#[derive(Default)]
struct Bar {
    windows: Vec<WindowInfo>,
    pending: HashMap<u64, PendingToplevel>,
    last: Option<u64>,
    app_id: String,
    title: String,
}
impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for Bar {
    wayland_client::event_created_child!(Bar, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ()),
    ]);
    fn event(
        state: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
            state.windows.push(WindowInfo {
                id: toplevel.id().protocol_id() as u64,
                app_id: String::new(),
                title: String::new(),
                active: false,
                minimized: false,
                icon: String::new(),
                handle: Some(toplevel),
                output_count: 0,
                output_ids: Vec::new(),
                demands_attention: false,
            });
        }
    }
}
impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for Bar {
    fn event(
        state: &mut Self,
        proxy: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if apply_event(
            &mut state.windows,
            &mut state.pending,
            &mut state.last,
            proxy.id().protocol_id() as u64,
            event,
        ) {
            (state.app_id, state.title) = focused_identity(&state.windows, state.last);
        }
    }
}
impl
    Dispatch<
        wayland_client::protocol::wl_registry::WlRegistry,
        wayland_client::globals::GlobalListContents,
    > for Bar
{
    fn event(
        _: &mut Self,
        _: &wayland_client::protocol::wl_registry::WlRegistry,
        _: wayland_client::protocol::wl_registry::Event,
        _: &wayland_client::globals::GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
struct Running(Arc<AtomicBool>, Option<std::thread::JoinHandle<()>>);
impl Drop for Running {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
        self.1.take().unwrap().join().unwrap();
    }
}
fn flags(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_ne_bytes()).collect()
}
fn assert_identity(bar: &Bar, app: &str, title: &str) {
    assert_eq!(bar.app_id, app);
    assert_eq!(
        crate::state::build_centre_title(&bar.title),
        if title.is_empty() {
            "Sankasi OS".into()
        } else {
            format!("{title} — Sankasi OS")
        }
    );
    let icons = crate::state::app_icons_for_output(&bar.windows, &[], &bar.app_id, None);
    let active: Vec<_> = icons
        .iter()
        .filter_map(|icon| match icon {
            crate::bar::Element::AppIcon {
                app_id,
                active: true,
                ..
            } => Some(app_id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(active, if app.is_empty() { vec![] } else { vec![app] });
}
#[test]
fn bl582_wire_batches_publish_title_icon_and_activation_together() {
    let (client, server) = UnixStream::pair().unwrap();
    let mut display = Display::<Server>::new().unwrap();
    let mut dh = display.handle();
    dh.create_global::<Server, ServerManager, ()>(3, ());
    let _client = dh.insert_client(server, Arc::new(())).unwrap();
    let handles = Arc::new(Mutex::new(Vec::new()));
    let shared = handles.clone();
    let running = Arc::new(AtomicBool::new(true));
    let run = running.clone();
    let thread = std::thread::spawn(move || {
        let mut state = Server(shared);
        while run.load(Ordering::SeqCst) {
            display.dispatch_clients(&mut state).unwrap();
            display.flush_clients().unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    let _running = Running(running, Some(thread));
    let conn = Connection::from_socket(client).unwrap();
    let (globals, mut queue) = wayland_client::globals::registry_queue_init::<Bar>(&conn).unwrap();
    let _manager: ZwlrForeignToplevelManagerV1 = globals.bind(&queue.handle(), 3..=3, ()).unwrap();
    let mut bar = Bar::default();
    queue.roundtrip(&mut bar).unwrap();
    let handles = handles.lock().unwrap().clone();
    let (terminal, files) = (&handles[0], &handles[1]);
    terminal.title("Terminal".into());
    terminal.app_id("sankasi-terminal".into());
    terminal.state(flags(&[2]));
    terminal.done();
    files.title("Files".into());
    files.app_id("sankasi-files".into());
    files.state(flags(&[0]));
    files.done();
    queue.roundtrip(&mut bar).unwrap();
    assert_identity(&bar, "sankasi-terminal", "Terminal");

    // New activation arrives before its title and before old deactivation.
    // A redraw between these reads must still use the committed Terminal pair.
    files.state(flags(&[0, 2]));
    queue.roundtrip(&mut bar).unwrap();
    assert_identity(&bar, "sankasi-terminal", "Terminal");
    files.title("Files".into());
    files.done();
    queue.roundtrip(&mut bar).unwrap();
    assert_identity(&bar, "sankasi-files", "Files");
    assert_eq!(bar.windows.iter().filter(|w| w.active).count(), 1);

    // Late Title/Done from the formerly activated handle cannot steal focus.
    terminal.title("Background shell".into());
    terminal.done();
    queue.roundtrip(&mut bar).unwrap();
    assert_identity(&bar, "sankasi-files", "Files");
    terminal.state(flags(&[]));
    terminal.done();
    queue.roundtrip(&mut bar).unwrap();
    assert_identity(&bar, "sankasi-files", "Files");

    // AppId, title, icon and activation must switch in one publication, too.
    bar.windows[0].icon = "old-app-icon".into();
    terminal.app_id("bl582-unknown-terminal".into());
    terminal.title("Terminal".into());
    terminal.state(flags(&[2]));
    queue.roundtrip(&mut bar).unwrap();
    assert_identity(&bar, "sankasi-files", "Files");
    assert_eq!(bar.windows[0].icon, "old-app-icon");
    terminal.done();
    queue.roundtrip(&mut bar).unwrap();
    assert_identity(&bar, "bl582-unknown-terminal", "Terminal");
    assert!(
        bar.windows[0].icon.is_empty(),
        "unknown identity must clear the previous app's icon"
    );

    terminal.state(flags(&[1]));
    terminal.done();
    queue.roundtrip(&mut bar).unwrap();
    assert_identity(&bar, "", "");
    // Closing a handle with pending changes discards the uncommitted batch.
    files.title("Never publish".into());
    files.closed();
    queue.roundtrip(&mut bar).unwrap();
    assert_identity(&bar, "", "");
    assert!(bar.pending.is_empty());
    assert_eq!(bar.windows.len(), 1);
}
