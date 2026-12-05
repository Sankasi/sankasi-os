//! BL572: the dock's real move_window request must carry placement and repair
//! focus across two outputs, including a workspace hidden on its destination.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    output_workspaces,
    shell::capture_screenshot,
    state::{
        ClientBufferPixels, CompositorState, OutputConfig, OutputId, OutputInfo, Rect, WindowId,
    },
    wayland_socket::WaylandSocket,
    windows,
};
use std::{
    collections::{BTreeSet, HashMap},
    os::unix::net::UnixStream,
    sync::mpsc,
    time::{Duration, Instant},
};
use wayland_client::{
    event_created_child,
    protocol::{wl_output, wl_registry},
    Connection, Dispatch, Proxy, QueueHandle,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1 as handle, zwlr_foreign_toplevel_manager_v1 as manager,
};

mod proto {
    #![allow(
        non_upper_case_globals,
        non_camel_case_types,
        unused_imports,
        missing_docs,
        clippy::all
    )]
    use wayland_client;
    use wayland_client::protocol::*;
    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/sankasi-workspace-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/sankasi-workspace-v1.xml");
}
use proto::sankasi_workspace_manager_v1::{self as workspace, SankasiWorkspaceManagerV1};

#[derive(Default)]
struct Dock {
    workspace: Option<SankasiWorkspaceManagerV1>,
    handles: HashMap<String, handle::ZwlrForeignToplevelHandleV1>,
    outputs: HashMap<u32, String>,
    membership: HashMap<u32, BTreeSet<u32>>,
    strip: Vec<u32>,
    activated: HashMap<u32, bool>,
}
#[derive(Clone, Debug)]
struct Seen {
    strip: Vec<u32>,
    outputs: BTreeSet<String>,
    all_outputs: HashMap<String, BTreeSet<String>>,
    activated: bool,
}
impl Dispatch<wl_registry::WlRegistry, ()> for Dock {
    fn event(
        s: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "sankasi_workspace_manager_v1" => {
                    s.workspace = Some(registry.bind(name, version.min(2), qh, ()))
                }
                "zwlr_foreign_toplevel_manager_v1" => {
                    registry.bind::<manager::ZwlrForeignToplevelManagerV1, _, _>(name, 3, qh, ());
                }
                "wl_output" => {
                    registry.bind::<wl_output::WlOutput, _, _>(name, version.min(4), qh, ());
                }
                _ => {}
            }
        }
    }
}
impl Dispatch<wl_output::WlOutput, ()> for Dock {
    fn event(
        s: &mut Self,
        output: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            s.outputs.insert(output.id().protocol_id(), name);
        }
    }
}
impl Dispatch<SankasiWorkspaceManagerV1, ()> for Dock {
    fn event(
        s: &mut Self,
        _: &SankasiWorkspaceManagerV1,
        event: workspace::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let workspace::Event::State { windows, .. } = event;
        s.strip = windows
            .chunks_exact(4)
            .map(|bytes| u32::from_ne_bytes(bytes.try_into().unwrap()))
            .collect();
    }
}
impl Dispatch<manager::ZwlrForeignToplevelManagerV1, ()> for Dock {
    fn event(
        _: &mut Self,
        _: &manager::ZwlrForeignToplevelManagerV1,
        _: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
    event_created_child!(Dock, manager::ZwlrForeignToplevelManagerV1, [manager::EVT_TOPLEVEL_OPCODE => (handle::ZwlrForeignToplevelHandleV1, ())]);
}
impl Dispatch<handle::ZwlrForeignToplevelHandleV1, ()> for Dock {
    fn event(
        s: &mut Self,
        h: &handle::ZwlrForeignToplevelHandleV1,
        event: handle::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            handle::Event::Title { title } => {
                s.handles.insert(title, h.clone());
            }
            handle::Event::State { state } => {
                let active = state.chunks_exact(4).any(|bytes| {
                    u32::from_ne_bytes(bytes.try_into().unwrap()) == handle::State::Activated as u32
                });
                s.activated.insert(h.id().protocol_id(), active);
            }
            handle::Event::OutputEnter { output } => {
                s.membership
                    .entry(h.id().protocol_id())
                    .or_default()
                    .insert(output.id().protocol_id());
            }
            handle::Event::OutputLeave { output } => {
                s.membership
                    .entry(h.id().protocol_id())
                    .or_default()
                    .remove(&output.id().protocol_id());
            }
            _ => {}
        }
    }
}
enum Command {
    Look,
    Move(u32),
    BadHandle,
}

fn sample(s: &mut CompositorState, output: usize, x: u32, y: u32) -> [u8; 4] {
    let view = s.enter_output_view(output).unwrap();
    let scale = s.output.scale;
    let frame = capture_screenshot(s).unwrap();
    let i = (((y as f64 * scale).round() as u32 * s.output.physical_size.0
        + (x as f64 * scale).round() as u32)
        * 4) as usize;
    let pixel = frame[i..i + 4].try_into().unwrap();
    s.leave_output_view(view);
    pixel
}

#[test]
fn bl572_dock_moves_between_outputs_and_never_keeps_focus_on_a_hidden_destination() {
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let left = OutputConfig {
        name: "BL572-left".into(),
        physical_size: (640, 480),
        scale: 1.0,
        ..Default::default()
    };
    let right = OutputConfig {
        name: "BL572-right".into(),
        physical_size: (800, 600),
        scale: 1.25,
        ..left.clone()
    };
    let mut s = CompositorState::new(left.clone());
    s.outputs.push(OutputInfo {
        id: OutputId(9),
        config: right.clone(),
        position: (640, 100),
        active: true,
        primary: false,
    });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (5.0, 5.0);
    s.pane.set_workspace_output(0, Some(s.outputs[0].id.0));
    s.pane.set_workspace_output(1, Some(9));
    for (id, color, x, title) in [
        (1, [20, 60, 220, 255], 80, "moving"),
        (2, [180, 30, 20, 255], 320, "staying"),
        (3, [20, 180, 60, 255], 720, "right workspace"),
    ] {
        let id = WindowId(id);
        let rect = Rect {
            x,
            y: 80,
            width: 160,
            height: 120,
        };
        windows::add_window(&mut s, id, title.into(), rect, "bl572-wire".into());
        let w = s.windows.get_mut(&id).unwrap();
        w.geometry = rect;
        w.chrome = false;
        w.ssd_radius = 0;
        w.focus_t = None;
        // Exact 1.25x viewport buffers exercise the native fractional copy
        // path on the right, and ordinary resampling on the 1x left output.
        w.client_dest = Some((160, 120));
        w.client_pixels = Some(ClientBufferPixels {
            width: 200,
            height: 150,
            scale: 1,
            pixels: color.repeat(200 * 150),
        });
        windows::set_window_workspace(&mut s, id, Some(if id == WindowId(3) { 3 } else { 0 }));
        if id == WindowId(3) {
            s.windows.get_mut(&id).unwrap().geometry.y = 180;
            s.window_output.insert(id, 1);
        }
    }
    s.motion.active.clear();
    s.retained.entering.clear();
    // Output 1 shows workspace 3: the bound target workspace 1 is hidden.
    assert!(output_workspaces::switch(&mut s, 1, 3));
    windows::set_focus(&mut s, Some(WindowId(2)));
    windows::set_focus(&mut s, Some(WindowId(1)));
    assert_eq!(sample(&mut s, 0, 120, 120), [20, 60, 220, 255]);

    assert_eq!(sample(&mut s, 1, 120, 120), [20, 180, 60, 255]);
    let mut socket = WaylandSocket::bind_with_output(&left).unwrap();
    socket.add_output(&right, (640, 100));
    let (server, client) = UnixStream::pair().unwrap();
    socket.insert_trusted(server).unwrap();
    let (tx, commands) = mpsc::channel();
    let (reply, rx) = mpsc::channel();
    let dock = std::thread::spawn(move || {
        let conn = Connection::from_socket(client).unwrap();
        let mut queue = conn.new_event_queue();
        conn.display().get_registry(&queue.handle(), ());
        let mut d = Dock::default();
        queue.roundtrip(&mut d).unwrap();
        while let Ok(command) = commands.recv() {
            match command {
                Command::Look => {}
                Command::Move(index) => d
                    .workspace
                    .as_ref()
                    .unwrap()
                    .move_window(d.handles["moving"].id().protocol_id(), index),
                Command::BadHandle => d.workspace.as_ref().unwrap().move_window(1, 0),
            }
            queue.roundtrip(&mut d).unwrap();
            let outputs = d
                .handles
                .get("moving")
                .and_then(|h| d.membership.get(&h.id().protocol_id()))
                .into_iter()
                .flatten()
                .filter_map(|id| d.outputs.get(id).cloned())
                .collect();
            let activated = d
                .handles
                .get("moving")
                .and_then(|h| d.activated.get(&h.id().protocol_id()))
                .copied()
                .unwrap_or(false);
            reply
                .send(Seen {
                    strip: d.strip.clone(),
                    all_outputs: d
                        .handles
                        .iter()
                        .map(|(title, h)| {
                            let outputs = d
                                .membership
                                .get(&h.id().protocol_id())
                                .into_iter()
                                .flatten()
                                .filter_map(|id| d.outputs.get(id).cloned())
                                .collect();
                            (title.clone(), outputs)
                        })
                        .collect(),
                    outputs,
                    activated,
                })
                .unwrap();
        }
    });
    let round = |command, socket: &mut WaylandSocket, s: &mut CompositorState| {
        tx.send(command).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            socket.poll_clients(s).unwrap();
            socket.apply_toplevel_requests(s);
            socket.sync_window_list(s);
            if let Ok(seen) = rx.try_recv() {
                break seen;
            }
            assert!(Instant::now() < deadline, "dock roundtrip timed out");
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let observe =
        |counts: &[u32], name: &str, socket: &mut WaylandSocket, s: &mut CompositorState| {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let seen = round(Command::Look, socket, s);
                if seen.strip == counts && seen.outputs == BTreeSet::from([name.to_string()]) {
                    break seen;
                }
                assert!(Instant::now() < deadline, "wrong dock state: {seen:?}");
            }
        };
    observe(&[2, 0, 0, 1], "sankasi-output-0", &mut socket, &mut s);
    round(Command::Move(1), &mut socket, &mut s);
    let moved = observe(&[1, 1, 0, 1], "sankasi-output-1", &mut socket, &mut s);
    assert!(
        !moved.activated,
        "the dock must stop advertising a hidden client as activated"
    );
    assert_eq!(windows::window_workspace(&s, WindowId(1)), 1);
    assert_eq!(s.windows[&WindowId(1)].geometry.x, 720);
    assert!(!windows::is_window_visible(&s, WindowId(1)));
    assert_eq!(
        s.focused_window,
        Some(WindowId(2)),
        "moving to a hidden workspace must focus a visible client"
    );
    assert_ne!(sample(&mut s, 0, 120, 120), [20, 60, 220, 255]);
    assert_eq!(
        sample(&mut s, 1, 120, 120),
        [20, 180, 60, 255],
        "hidden client must neither paint nor occlude the shown workspace"
    );
    let view = s.enter_output_view(1).unwrap();
    let exact = sankasi_compositor::shell::fractional_exact::exact_windows(&s);
    assert!(
        exact.contains(&WindowId(3)),
        "the shown client takes the native fractional copy path"
    );
    assert!(
        !exact.contains(&WindowId(1)),
        "hidden clients cannot be pasted after fractional composition"
    );
    s.leave_output_view(view);
    assert_eq!(
        windows::window_at_point(&s, 760, 220),
        Some(WindowId(3)),
        "hidden client must not intercept pointer input"
    );
    s.windows.get_mut(&WindowId(1)).unwrap().chrome = true;
    assert_eq!(
        windows::resize_grab_at(&s, 719, 220),
        None,
        "a hidden client's frame must not intercept an edge resize"
    );
    s.windows.get_mut(&WindowId(1)).unwrap().chrome = false;
    assert_eq!(sample(&mut s, 0, 360, 120), [180, 30, 20, 255]);
    let geometry = s.windows[&WindowId(1)].geometry;
    round(Command::Move(999), &mut socket, &mut s);
    round(Command::BadHandle, &mut socket, &mut s);
    observe(&[1, 1, 0, 1], "sankasi-output-1", &mut socket, &mut s);
    assert_eq!(s.windows[&WindowId(1)].geometry, geometry);
    assert_eq!(s.focused_window, Some(WindowId(2)));

    // Showing that workspace reveals the migrated client on the right output;
    // sending it back over the protocol preserves the left output's workspace.
    assert!(output_workspaces::switch(&mut s, 1, 1));
    assert_eq!(sample(&mut s, 1, 120, 120), [20, 60, 220, 255]);
    round(Command::Move(0), &mut socket, &mut s);
    let returned = observe(&[2, 0, 0, 1], "sankasi-output-0", &mut socket, &mut s);
    assert!(
        returned.activated,
        "the visible moved client retains its wire activation state"
    );
    assert_eq!(
        s.focused_window,
        Some(WindowId(1)),
        "a visible destination retains focus"
    );
    assert_eq!(sample(&mut s, 0, 120, 120), [20, 60, 220, 255]);
    assert_ne!(sample(&mut s, 1, 120, 120), [20, 60, 220, 255]);
    assert_eq!(output_workspaces::active(&s, 0), 0);
    assert_eq!(output_workspaces::active(&s, 1), 1);
    // Rebind the complete desktop while a second member is minimized. Every
    // foreign handle must enter/leave the correct wl_output, even when its
    // client surface is intentionally absent from the composed frame.
    s.windows.get_mut(&WindowId(2)).unwrap().minimized = true;
    let positions: Vec<_> = [WindowId(1), WindowId(2)]
        .into_iter()
        .map(|id| (id, s.windows[&id].geometry))
        .collect();
    for target in [1, 1, 0] {
        assert!(output_workspaces::assign(&mut s, 0, target));
        let name = format!("sankasi-output-{target}");
        let seen = observe(&[2, 0, 0, 1], &name, &mut socket, &mut s);
        let expected = BTreeSet::from([name]);
        assert_eq!(seen.all_outputs["moving"], expected);
        assert_eq!(
            seen.all_outputs["staying"], expected,
            "minimized members must receive the same output membership update"
        );
        assert!(seen.activated);
        assert_eq!(s.focused_window, Some(WindowId(1)));
        assert_eq!(output_workspaces::active(&s, target), 0);
        assert_ne!(output_workspaces::active(&s, 1 - target), 0);
        for &(id, original) in &positions {
            let offset = if target == 1 { (640, 100) } else { (0, 0) };
            assert_eq!(
                s.windows[&id].geometry,
                Rect {
                    x: original.x + offset.0,
                    y: original.y + offset.1,
                    ..original
                },
                "repeat assignment must not accumulate coordinate offsets"
            );
            assert_eq!(s.window_output[&id], target);
            assert_eq!(windows::window_workspace(&s, id), 0);
        }
        assert!(s.windows[&WindowId(2)].minimized);
        assert_eq!(sample(&mut s, target, 120, 120), [20, 60, 220, 255]);
        assert_ne!(sample(&mut s, 1 - target, 120, 120), [20, 60, 220, 255]);
        assert_ne!(
            sample(&mut s, target, 360, 120),
            [180, 30, 20, 255],
            "a moved minimized client must not reappear during reassignment"
        );
    }
    s.windows.get_mut(&WindowId(2)).unwrap().minimized = false;
    assert_eq!(
        sample(&mut s, 0, 360, 120),
        [180, 30, 20, 255],
        "restoring a minimized member uses its returned workspace geometry"
    );
    drop(tx);
    dock.join().unwrap();
}
