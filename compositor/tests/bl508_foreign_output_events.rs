//! Actual foreign-toplevel output enter/leave events across two Wayland globals.
#![cfg(feature = "wayland")]
use sankasi_compositor::{state::{CompositorState, OutputConfig, OutputId, OutputInfo, Rect, WindowId}, wayland_socket::WaylandSocket};
use std::{collections::{BTreeSet, HashMap}, os::unix::net::UnixStream, sync::mpsc, time::{Duration, Instant}};
use wayland_client::{protocol::{wl_output, wl_registry}, Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{zwlr_foreign_toplevel_handle_v1 as handle, zwlr_foreign_toplevel_manager_v1 as manager};
#[derive(Default)]
struct Observer { names: HashMap<u32, String>, pending: BTreeSet<u32>, shown: BTreeSet<u32>, leaves: usize }
impl Dispatch<wl_registry::WlRegistry, ()> for Observer {
    fn event(_: &mut Self, registry: &wl_registry::WlRegistry, event: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, version } = event {
            match interface.as_str() {
                "wl_output" => { registry.bind::<wl_output::WlOutput, _, _>(name, version.min(4), qh, ()); }
                "zwlr_foreign_toplevel_manager_v1" => { registry.bind::<manager::ZwlrForeignToplevelManagerV1, _, _>(name, 3, qh, ()); }
                _ => {}
            }
        }
    }
}
impl Dispatch<wl_output::WlOutput, ()> for Observer {
    fn event(s: &mut Self, output: &wl_output::WlOutput, event: wl_output::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_output::Event::Name { name } = event { s.names.insert(output.id().protocol_id(), name); }
    }
}
impl Dispatch<manager::ZwlrForeignToplevelManagerV1, ()> for Observer {
    fn event(_: &mut Self, _: &manager::ZwlrForeignToplevelManagerV1, _: manager::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    event_created_child!(Observer, manager::ZwlrForeignToplevelManagerV1, [manager::EVT_TOPLEVEL_OPCODE => (handle::ZwlrForeignToplevelHandleV1, ())]);
}
impl Dispatch<handle::ZwlrForeignToplevelHandleV1, ()> for Observer {
    fn event(s: &mut Self, _: &handle::ZwlrForeignToplevelHandleV1, event: handle::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            handle::Event::OutputEnter { output } => { s.pending.insert(output.id().protocol_id()); }
            handle::Event::OutputLeave { output } => { assert!(s.pending.remove(&output.id().protocol_id())); s.leaves += 1; }
            handle::Event::Done => s.shown = s.pending.clone(),
            _ => {}
        }
    }
}
#[test]
fn bl508_foreign_toplevel_reports_move_and_spanning_output_membership() {
    let runtime = tempfile::tempdir().unwrap(); std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let first = OutputConfig { name: "left".into(), physical_size: (1280, 720), scale: 1.0, refresh_hz: 60, ..Default::default() };
    let second = OutputConfig { name: "right".into(), ..first.clone() };
    let mut state = CompositorState::new(first.clone());
    state.outputs.push(OutputInfo { id: OutputId(2), config: second.clone(), position: (1280, 0), active: true, primary: false });
    let id = WindowId(508);
    sankasi_compositor::windows::add_window(&mut state, id, "BL508".into(), Rect { x: 100, y: 100, width: 200, height: 200 }, "bl508".into());
    let mut socket = WaylandSocket::bind_with_output(&first).unwrap(); socket.add_output(&second, (1280, 0));
    let (server, client) = UnixStream::pair().unwrap(); socket.insert_trusted(server).unwrap();
    let (ask, requests) = mpsc::channel(); let (reply, snapshots) = mpsc::channel();
    let observer = std::thread::spawn(move || {
        let conn = Connection::from_socket(client).unwrap(); let mut queue = conn.new_event_queue();
        conn.display().get_registry(&queue.handle(), ()); let mut state = Observer::default();
        queue.roundtrip(&mut state).unwrap();
        while requests.recv().unwrap_or(false) {
            queue.roundtrip(&mut state).unwrap();
            reply.send((state.shown.iter().map(|id| state.names[id].clone()).collect::<BTreeSet<_>>(), state.leaves)).unwrap();
        }
    });
    let mut observe = |expected: &[&str], state: &mut CompositorState| {
        let expected: BTreeSet<_> = expected.iter().map(|s| s.to_string()).collect();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            ask.send(true).unwrap();
            let snapshot = loop {
                socket.poll_clients(state).unwrap(); socket.sync_window_list(state);
                if let Ok(snapshot) = snapshots.try_recv() { break snapshot; }
                assert!(Instant::now() < deadline, "observer did not receive protocol events");
                std::thread::sleep(Duration::from_millis(2));
            };
            if snapshot.0 == expected { break snapshot.1; }
            assert!(Instant::now() < deadline, "wrong output membership: {:?}, expected {:?}", snapshot.0, expected);
        }
    };
    observe(&["sankasi-output-0"], &mut state);
    state.windows.get_mut(&id).unwrap().geometry.x = 1400;
    assert!(observe(&["sankasi-output-1"], &mut state) >= 1);
    state.windows.get_mut(&id).unwrap().geometry.x = 1200;
    observe(&["sankasi-output-0", "sankasi-output-1"], &mut state);
    ask.send(false).unwrap(); observer.join().unwrap();
}
