//! DG15 and DG16 on the compositor's real socket, headless, with real Wayland clients (sankasi_a11y_v1,
//! protocols/sankasi-a11y-v1.xml; the model is src/inspect.rs):
//! - every window is reachable from each of the window list, the focused window and the main window: an app with a
//!   main window and a dialog on it (xdg_toplevel.set_parent), and another app's window;
//! - each surface gives its accessibility tree, says it has none, or is reported undeclared;
//! - an inspection cuts each tree by depth and by breadth separately and says which bound cut;
//! - two inspections with nothing changed between are reported ambiguous, and a change makes the next one changed;
//! - only the desktop's own clients (through the shell broker) are offered inspection.
//!
//! The bands (top bar, dock) and the engine's own trees are compositor/tests/inspect-e2e.sh, with the real
//! compositor and engine processes.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig, WindowId};
use sankasi_compositor::wayland_socket::WaylandSocket;
use serde_json::{json, Value};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{
    delegate_noop, event_created_child, Connection, Dispatch, Proxy, QueueHandle,
};
use wayland_protocols::xdg::shell::client::{
    xdg_popup, xdg_positioner, xdg_surface, xdg_toplevel, xdg_wm_base,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1 as wlr_handle, zwlr_foreign_toplevel_manager_v1 as wlr_manager,
};

#[allow(
    non_upper_case_globals,
    non_camel_case_types,
    unused_imports,
    missing_docs,
    clippy::all
)]
mod proto {
    use wayland_client;
    use wayland_client::backend as wayland_backend;
    use wayland_client::protocol::*;
    pub mod __interfaces {
        use wayland_client::backend as wayland_backend;
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/sankasi-a11y-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/sankasi-a11y-v1.xml");
}
use proto::sankasi_a11y_manager_v1::SankasiA11yManagerV1 as Manager;
use proto::sankasi_inspector_v1::{self as ins, SankasiInspectorV1 as Inspector};
use proto::sankasi_surface_a11y_v1::SankasiSurfaceA11yV1 as SurfaceA11y;

#[derive(Default)]
struct C {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    a11y: Option<Manager>,
    inspector: Option<Inspector>,
    wlr: Option<wlr_manager::ZwlrForeignToplevelManagerV1>,
    /// (handle, title, parent handle) as the window list of zwlr_foreign_toplevel_v1 tells it
    tops: Vec<(
        wlr_handle::ZwlrForeignToplevelHandleV1,
        String,
        Option<wlr_handle::ZwlrForeignToplevelHandleV1>,
    )>,
    globals: Vec<String>,
    configured: u32,
    done: Option<u32>,
}
impl Dispatch<wl_registry::WlRegistry, ()> for C {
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
                "sankasi_a11y_manager_v1" => s.a11y = Some(r.bind(name, 1, qh, ())),
                "zwlr_foreign_toplevel_manager_v1" => s.wlr = Some(r.bind(name, 3, qh, ())),
                "sankasi_inspector_v1" => s.inspector = Some(r.bind(name, 1, qh, ())),
                _ => {}
            }
            s.globals.push(interface);
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for C {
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
impl Dispatch<xdg_surface::XdgSurface, ()> for C {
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
            s.configured += 1;
        }
    }
}
impl Dispatch<Inspector, ()> for C {
    fn event(
        s: &mut Self,
        _: &Inspector,
        e: ins::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let ins::Event::Done { size } = e;
        s.done = Some(size);
    }
}
impl Dispatch<wlr_manager::ZwlrForeignToplevelManagerV1, ()> for C {
    fn event(
        s: &mut Self,
        _: &wlr_manager::ZwlrForeignToplevelManagerV1,
        e: wlr_manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wlr_manager::Event::Toplevel { toplevel } = e {
            s.tops.push((toplevel, String::new(), None));
        }
    }
    event_created_child!(C, wlr_manager::ZwlrForeignToplevelManagerV1, [
        wlr_manager::EVT_TOPLEVEL_OPCODE => (wlr_handle::ZwlrForeignToplevelHandleV1, ()),
    ]);
}
impl Dispatch<wlr_handle::ZwlrForeignToplevelHandleV1, ()> for C {
    fn event(
        s: &mut Self,
        h: &wlr_handle::ZwlrForeignToplevelHandleV1,
        e: wlr_handle::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(t) = s.tops.iter_mut().find(|t| t.0.id() == h.id()) else {
            return;
        };
        match e {
            wlr_handle::Event::Title { title } => t.1 = title,
            wlr_handle::Event::Parent { parent } => t.2 = parent,
            _ => {}
        }
    }
}
delegate_noop!(C: ignore wl_compositor::WlCompositor);
delegate_noop!(C: ignore wl_surface::WlSurface);
delegate_noop!(C: ignore wl_shm::WlShm);
delegate_noop!(C: ignore wl_shm_pool::WlShmPool);
delegate_noop!(C: ignore wl_buffer::WlBuffer);
delegate_noop!(C: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(C: ignore xdg_popup::XdgPopup);
delegate_noop!(C: ignore xdg_positioner::XdgPositioner);
delegate_noop!(C: Manager);
delegate_noop!(C: SurfaceA11y);

fn memfd(bytes: &[u8]) -> std::fs::File {
    use std::io::Write;
    let mut f = tempfile::tempfile().unwrap();
    f.write_all(bytes).unwrap();
    f
}

/// A tree four levels deep under its root, three children wide at the top.
/// The socket is bound from XDG_RUNTIME_DIR: one test at a time sets it and binds.
static BIND: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn deep_wide_tree() -> Value {
    json!({"role": "window", "name": "Notes", "children": [
        {"role": "group", "name": "sidebar", "children": [
            {"role": "list", "children": [{"role": "listitem", "children": [{"role": "button", "name": "Open"}]}]}]},
        {"role": "textbox", "name": "Body"},
        {"role": "button", "name": "Save"}
    ]})
}

struct Win {
    surface: wl_surface::WlSurface,
    xs: xdg_surface::XdgSurface,
    top: xdg_toplevel::XdgToplevel,
}

/// A window with a buffer, its a11y declared as `decl` (Some(tree), Some(none reason) or neither).
fn window(
    c: &mut C,
    q: &mut wayland_client::EventQueue<C>,
    app_id: &str,
    title: &str,
    parent: Option<&xdg_toplevel::XdgToplevel>,
    decl: Option<Result<Value, &str>>,
) -> Win {
    let qh = q.handle();
    let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
    if let Some(d) = decl {
        let a = c.a11y.as_ref().unwrap().get_a11y(&surface, &qh, ());
        match d {
            Ok(tree) => {
                let s = tree.to_string();
                let f = memfd(s.as_bytes());
                a.set_tree(f.as_fd(), s.len() as u32);
            }
            Err(reason) => a.declare_none(reason.into()),
        }
    }
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
    let top = xs.get_toplevel(&qh, ());
    top.set_app_id(app_id.into());
    top.set_title(title.into());
    if let Some(p) = parent {
        top.set_parent(Some(p));
    }
    let before = c.configured;
    surface.commit();
    while c.configured == before {
        q.blocking_dispatch(c).unwrap();
    }
    commit_buffer(c, q, &surface);
    Win { surface, xs, top }
}

struct PopupWin {
    _surface: wl_surface::WlSurface,
    _popup: xdg_popup::XdgPopup,
}

/// A real xdg_popup at (10, 20) relative to its parent, 120 x 40, with its own accessibility tree.
fn popup(c: &mut C, q: &mut wayland_client::EventQueue<C>, parent: &Win) -> PopupWin {
    let qh = q.handle();
    let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
    let a = c.a11y.as_ref().unwrap().get_a11y(&surface, &qh, ());
    let tree = json!({"role": "menu", "name": "File menu"}).to_string();
    let f = memfd(tree.as_bytes());
    a.set_tree(f.as_fd(), tree.len() as u32);
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
    let pos = c.wm.as_ref().unwrap().create_positioner(&qh, ());
    pos.set_size(120, 40);
    pos.set_anchor_rect(10, 20, 1, 1);
    pos.set_anchor(xdg_positioner::Anchor::TopLeft);
    pos.set_gravity(xdg_positioner::Gravity::BottomRight);
    let popup = xs.get_popup(Some(&parent.xs), &pos, &qh, ());
    let before = c.configured;
    surface.commit();
    while c.configured == before {
        q.blocking_dispatch(c).unwrap();
    }
    // A mapped popup commits content too. Its separate inspection ID must not disturb top-level window creation or the
    // compositor's existing buffer routing.
    commit_buffer(c, q, &surface);
    PopupWin {
        _surface: surface,
        _popup: popup,
    }
}

fn commit_buffer(
    c: &mut C,
    q: &mut wayland_client::EventQueue<C>,
    surface: &wl_surface::WlSurface,
) {
    let qh = q.handle();
    let f = tempfile::tempfile().unwrap();
    f.set_len(64 * 48 * 4).unwrap();
    let pool = c
        .shm
        .as_ref()
        .unwrap()
        .create_pool(f.as_fd(), 64 * 48 * 4, &qh, ());
    let buf = pool.create_buffer(0, 64, 48, 256, wl_shm::Format::Argb8888, &qh, ());
    surface.attach(Some(&buf), 0, 0);
    surface.commit();
    q.roundtrip(c).unwrap();
}

fn connect(stream: UnixStream) -> (C, wayland_client::EventQueue<C>) {
    let conn = Connection::from_socket(stream).unwrap();
    let mut q = conn.new_event_queue();
    conn.display().get_registry(&q.handle(), ());
    let mut c = C::default();
    q.roundtrip(&mut c).unwrap();
    (c, q)
}

/// What the test thread asks the client threads to do.
enum Ask {
    Inspect(u32, u32),
    Retitle,
    Quit,
}

fn pump(sock: &mut WaylandSocket, state: &mut CompositorState) {
    sock.poll_clients(state).unwrap();
    sock.sync_window_list(state);
    sock.answer_inspections(state);
}

fn wait<T>(sock: &mut WaylandSocket, state: &mut CompositorState, rx: &mpsc::Receiver<T>) -> T {
    let t0 = Instant::now();
    loop {
        pump(sock, state);
        if let Ok(v) = rx.try_recv() {
            for _ in 0..5 {
                pump(sock, state);
                std::thread::sleep(Duration::from_millis(2));
            }
            return v;
        }
        assert!(t0.elapsed() < Duration::from_secs(15), "timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn reachable(r: &Value) {
    let wins = r["windows"].as_array().unwrap();
    let by_id = |id: &Value| wins.iter().find(|w| &w["id"] == id);
    // from the main window, down its children, every window whose main it is
    let main = &r["main_window"];
    let mut seen = vec![main.clone()];
    let mut i = 0;
    while i < seen.len() {
        let w = by_id(&seen[i]).expect("a child in the list");
        for k in w["children"].as_array().unwrap() {
            seen.push(k.clone());
        }
        i += 1;
    }
    for w in wins.iter().filter(|w| &w["main"] == main) {
        assert!(
            seen.contains(&w["id"]),
            "{} not reached from the main window",
            w["id"]
        );
    }
    // from the focused window, up its parents, to the main window
    let mut cur = by_id(&r["focused_window"]).expect("the focused window is in the list");
    while !cur["parent"].is_null() {
        cur = by_id(&cur["parent"]).expect("a parent in the list");
    }
    assert_eq!(
        &cur["id"], main,
        "the focused window's top ancestor is the main window"
    );
    // every window's main is in the list
    for w in wins {
        assert!(by_id(&w["main"]).is_some());
    }
}

#[test]
fn every_window_is_reachable_and_trees_are_bounded_and_identical_frames_are_ambiguous() {
    let dir = std::env::temp_dir().join(format!("sankasi-dg15-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (mut state, mut sock) = {
        let _g = BIND.lock().unwrap_or_else(|e| e.into_inner());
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
        (state, sock)
    };
    let path = sock.socket_path().to_path_buf();

    // the desktop's inspector, through the broker (trusted); from now on only such clients may inspect
    let (ours, theirs) = UnixStream::pair().unwrap();
    sock.insert_trusted(ours).unwrap();

    // the apps: Notes with a main window and a dialog on it, Mute's window that says nothing about its tree
    let (ready_tx, ready_rx) = mpsc::channel::<()>();
    let (app_go_tx, app_go_rx) = mpsc::channel::<Ask>();
    let p = path.clone();
    let apps = std::thread::spawn(move || {
        let (mut c, mut q) = connect(UnixStream::connect(p).unwrap());
        assert!(
            c.a11y.is_some(),
            "every client may give its tree: {:?}",
            c.globals
        );
        assert!(
            c.inspector.is_none(),
            "an app may not inspect once the desktop's clients come through the broker: {:?}",
            c.globals
        );
        let main = window(
            &mut c,
            &mut q,
            "org.sankasi.notes",
            "Notes",
            None,
            Some(Ok(deep_wide_tree())),
        );
        let dialog = window(
            &mut c,
            &mut q,
            "org.sankasi.notes",
            "Save changes?",
            Some(&main.top),
            Some(Err("a confirmation with nothing else to read")),
        );
        let _mute = window(&mut c, &mut q, "com.example.mute", "Mute", None, None);
        let _popup = popup(&mut c, &mut q, &main);
        ready_tx.send(()).unwrap();
        while let Ok(a) = app_go_rx.recv() {
            match a {
                Ask::Retitle => {
                    dialog.top.set_title("Save changes to Notes?".into());
                    commit_buffer(&mut c, &mut q, &dialog.surface);
                    ready_tx.send(()).unwrap();
                }
                _ => break,
            }
        }
        drop(main);
    });
    wait(&mut sock, &mut state, &ready_rx);
    assert_eq!(state.windows.len(), 3, "three windows open");
    let id_of = |st: &CompositorState, t: &str| {
        st.windows
            .values()
            .find(|w| w.title == t)
            .map(|w| w.id)
            .unwrap()
    };
    let (main, dialog) = (id_of(&state, "Notes"), id_of(&state, "Save changes?"));
    // the dialog has the keyboard
    sankasi_compositor::windows::set_focus(&mut state, Some(dialog));

    // the inspector
    let (rep_tx, rep_rx) = mpsc::channel::<Value>();
    let (ins_go_tx, ins_go_rx) = mpsc::channel::<Ask>();
    let inspector = std::thread::spawn(move || {
        let (mut c, mut q) = connect(theirs);
        let i = c
            .inspector
            .clone()
            .expect("the desktop's client is offered inspection");
        // DG15: the window list the app API's windows.list is built from (zwlr_foreign_toplevel_v1, v3): the dialog
        // names the main window as its parent, the others name none
        while !(c.tops.len() == 3 && c.tops.iter().any(|t| t.2.is_some())) {
            q.blocking_dispatch(&mut c).unwrap();
        }
        let named: Vec<Value> = c
            .tops
            .iter()
            .map(|(_, t, p)| {
                let parent = p
                    .as_ref()
                    .and_then(|p| c.tops.iter().find(|x| &x.0 == p))
                    .map(|x| x.1.clone());
                json!({"title": t, "parent": parent})
            })
            .collect();
        rep_tx.send(json!(named)).unwrap();
        while let Ok(Ask::Inspect(depth, breadth)) = ins_go_rx.recv() {
            let f = tempfile::tempfile().unwrap();
            c.done = None;
            i.inspect(f.as_fd(), depth, breadth);
            while c.done.is_none() {
                q.blocking_dispatch(&mut c).unwrap();
            }
            let n = c.done.unwrap() as usize;
            assert!(n > 0, "the report was written");
            let mut buf = vec![0u8; n];
            std::os::unix::fs::FileExt::read_exact_at(&f, &mut buf, 0).unwrap();
            rep_tx.send(serde_json::from_slice(&buf).unwrap()).unwrap();
        }
    });
    let listed = wait(&mut sock, &mut state, &rep_rx);
    let parent_of = |t: &str| {
        listed
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["title"] == t)
            .unwrap()["parent"]
            .clone()
    };
    assert_eq!(parent_of("Save changes?"), "Notes", "{listed}");
    assert_eq!(parent_of("Notes"), Value::Null);
    assert_eq!(parent_of("Mute"), Value::Null);
    let inspect = |sock: &mut WaylandSocket, st: &mut CompositorState, d: u32, b: u32| {
        ins_go_tx.send(Ask::Inspect(d, b)).unwrap();
        wait(sock, st, &rep_rx)
    };

    // DG15: the list, the focused window and the main window
    let r = inspect(&mut sock, &mut state, 8, 50);
    let wins = r["windows"].as_array().unwrap();
    assert_eq!(
        wins.len(),
        4,
        "every window, including the popup, is in the list: {r}"
    );
    let (ow, oh) = state.output.logical_size();
    assert_eq!(
        r["output"],
        json!({"name": state.output.name, "w": ow, "h": oh}),
        "the report names and sizes the output (the widget agent keys and fits its grid by it): {r}"
    );
    assert_eq!(r["focused_window"], json!(dialog.0));
    assert_eq!(r["main_window"], json!(main.0), "the dialog's main window");
    let w = |id: WindowId| {
        wins.iter()
            .find(|w| w["id"] == json!(id.0))
            .unwrap()
            .clone()
    };
    assert_eq!(w(dialog)["parent"], json!(main.0));
    assert_eq!(w(dialog)["main"], json!(main.0));
    let pop = wins
        .iter()
        .find(|w| w["kind"] == "popup")
        .expect("the xdg_popup is listed")
        .clone();
    let pop_id = WindowId(pop["id"].as_u64().unwrap());
    assert_eq!(pop["parent"], json!(main.0));
    assert_eq!(pop["main"], json!(main.0));
    assert_eq!(pop["app_id"], "org.sankasi.notes");
    let g = state.windows[&main].geometry;
    assert_eq!(
        pop["bounds"],
        json!({"x": g.x + 10, "y": g.y + 20, "w": 120, "h": 40})
    );
    assert_eq!(pop["a11y"]["tree"]["name"], "File menu");
    let mut main_children = w(main)["children"].as_array().unwrap().clone();
    main_children.sort_by_key(|id| id.as_u64().unwrap());
    let mut expected_children = vec![json!(dialog.0), json!(pop_id.0)];
    expected_children.sort_by_key(|id| id.as_u64().unwrap());
    assert_eq!(main_children, expected_children);
    assert_eq!(w(main)["main"], json!(main.0));
    assert_eq!(w(main)["app_id"], "org.sankasi.notes");
    reachable(&r);
    // DG16: a tree, a declared none, an undeclared surface
    assert_eq!(w(main)["a11y"]["tree"]["name"], "Notes");
    assert_eq!(w(main)["a11y"]["cut_depth"], false);
    assert_eq!(
        w(dialog)["a11y"]["none"],
        "a confirmation with nothing else to read"
    );
    let mute = wins.iter().find(|w| w["title"] == "Mute").unwrap();
    assert_eq!(
        mute["a11y"]["undeclared"], true,
        "a surface that said nothing is a gap, shown as one"
    );
    assert_eq!(r["frame"]["change"], "first");

    // DG16: depth and breadth bound separately
    let r = inspect(&mut sock, &mut state, 1, 50);
    // (the window list itself is never bounded: every window stays in it)
    assert_eq!(r["windows"].as_array().unwrap().len(), 4);
    let main_a = r["windows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == json!(main.0))
        .unwrap()["a11y"]
        .clone();
    assert_eq!(
        (main_a["cut_depth"].clone(), main_a["cut_breadth"].clone()),
        (json!(true), json!(false))
    );
    assert_eq!(main_a["tree"]["children"].as_array().unwrap().len(), 3);
    assert_eq!(
        main_a["tree"]["children"][0]["more_depth"], 3,
        "the sidebar had three levels under it"
    );
    assert_eq!(r["bounds"]["cut_depth"], true);
    assert_eq!(r["bounds"]["cut_breadth"], false);
    let r = inspect(&mut sock, &mut state, 8, 2);
    let main_a = r["windows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == json!(main.0))
        .unwrap()["a11y"]
        .clone();
    assert_eq!(
        (main_a["cut_depth"].clone(), main_a["cut_breadth"].clone()),
        (json!(false), json!(true))
    );
    assert_eq!(main_a["tree"]["children"].as_array().unwrap().len(), 2);
    assert_eq!(main_a["tree"]["more_children"], 1);
    assert_eq!(
        main_a["tree"]["children"][0]["children"][0]["children"][0]["children"][0]["name"], "Open",
        "breadth alone does not cut depth"
    );

    // DG16: two windows with one frame are named as ambiguous, never silently picked; the third is not in the group
    let g = state.windows[&main].geometry;
    state.windows.get_mut(&dialog).unwrap().geometry = g;
    let mute_id = id_of(&state, "Mute");
    state.windows.get_mut(&mute_id).unwrap().geometry =
        sankasi_compositor::state::Rect { x: g.x + 7, ..g };
    let r = inspect(&mut sock, &mut state, 8, 50);
    let (lo, hi) = (main.0.min(dialog.0), main.0.max(dialog.0));
    assert_eq!(r["ambiguous_windows"], json!([[lo, hi]]), "{r}");
    let row = |id: u64| {
        r["windows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["id"] == json!(id))
            .unwrap()
            .clone()
    };
    assert_eq!(row(main.0)["same_frame_as"], json!([dialog.0]));
    assert_eq!(row(dialog.0)["same_frame_as"], json!([main.0]));
    assert_eq!(row(mute_id.0)["same_frame_as"], json!([]));
    // a minimised window is not on the screen to be confused with
    state.windows.get_mut(&dialog).unwrap().minimized = true;
    let r = inspect(&mut sock, &mut state, 8, 50);
    assert_eq!(r["ambiguous_windows"], json!([]), "{r}");
    state.windows.get_mut(&dialog).unwrap().minimized = false;

    // two identical frames are ambiguous; a change makes the next report changed
    let a = inspect(&mut sock, &mut state, 8, 50);
    let b = inspect(&mut sock, &mut state, 8, 50);
    assert_eq!(b["frame"]["change"], "ambiguous", "{}", b["frame"]);
    assert_eq!(a["frame"]["key"], b["frame"]["key"]);
    assert!(b["frame"]["note"]
        .as_str()
        .unwrap()
        .contains("no visible effect"));
    app_go_tx.send(Ask::Retitle).unwrap();
    wait(&mut sock, &mut state, &ready_rx);
    let c = inspect(&mut sock, &mut state, 8, 50);
    assert_eq!(c["frame"]["change"], "changed");
    assert_ne!(c["frame"]["key"], b["frame"]["key"]);

    drop(ins_go_tx);
    inspector.join().unwrap();
    app_go_tx.send(Ask::Quit).unwrap();
    apps.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// B11: a window is labelled by what it shows, not only by its app. A window whose accessibility tree has an ID on
/// screen is covered in what leaves the screen (a screenshot, a recording, a remote session) while it shows it, though
/// its app's manifest says nothing; another window of the same app, and the same window once it shows something else,
/// are not.
#[test]
fn a_window_showing_an_id_is_covered_in_what_leaves_the_screen_while_it_shows_it() {
    use sankasi_compositor::data_label::{blank_for_leaving, effective};
    use sankasi_permissions::transfer::Label;
    let (out, mut state, mut sock, path) = {
        let _g = BIND.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("sankasi-b11-content-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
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
        (out, state, sock, path)
    };
    let _ = out;
    let tree = |text: &str| json!({"role": "group", "children": [{"role": "text", "name": text}]});
    let (ready_tx, ready_rx) = mpsc::channel::<()>();
    let (go_tx, go_rx) = mpsc::channel::<()>();
    let client = std::thread::spawn(move || {
        let (mut c, mut q) = connect(UnixStream::connect(path).unwrap());
        let shows = window(&mut c, &mut q, "org.example.clinic", "Patient", None, None);
        let calm = window(
            &mut c,
            &mut q,
            "org.example.clinic",
            "Agenda",
            None,
            Some(Ok(tree("Agenda for Monday"))),
        );
        let qh = q.handle();
        let a = c.a11y.as_ref().unwrap().get_a11y(&shows.surface, &qh, ());
        let set = |a: &SurfaceA11y, v: Value| {
            let s = v.to_string();
            let f = memfd(s.as_bytes());
            a.set_tree(f.as_fd(), s.len() as u32);
        };
        set(&a, tree("Social security number 078-05-1120"));
        q.roundtrip(&mut c).unwrap();
        ready_tx.send(()).unwrap();
        go_rx.recv().unwrap();
        // the window moves on to something else
        set(&a, tree("Next appointment on Friday"));
        q.roundtrip(&mut c).unwrap();
        ready_tx.send(()).unwrap();
        go_rx.recv().ok();
        drop((shows, calm));
    });
    let frame_of = |state: &CompositorState| {
        let mut f = vec![0x10u8; 1280 * 800 * 4];
        blank_for_leaving(state, &mut f);
        f
    };
    let at = |f: &[u8], w: &sankasi_compositor::state::WindowState| {
        let (x, y) = (
            w.geometry.x + w.geometry.width as i32 / 2,
            w.geometry.y + w.geometry.height as i32 / 2,
        );
        f[((y as usize * 1280 + x as usize) * 4)..][..3].to_vec()
    };
    let id_of = |state: &CompositorState, title: &str| {
        state
            .windows
            .values()
            .find(|w| w.title == title)
            .map(|w| w.id)
            .expect(title)
    };
    wait(&mut sock, &mut state, &ready_rx);
    sock.sync_content_labels(&mut state);
    let (shows, calm) = (id_of(&state, "Patient"), id_of(&state, "Agenda"));
    // side by side, so each has pixels of its own
    state.windows.get_mut(&shows).unwrap().geometry = sankasi_compositor::state::Rect {
        x: 0,
        y: 0,
        width: 200,
        height: 200,
    };
    assert_eq!(
        effective(&state, shows),
        Label::Classified,
        "an ID on its screen"
    );
    assert_eq!(
        effective(&state, calm),
        Label::Public,
        "the same app, another window"
    );
    let f = frame_of(&state);
    assert_ne!(
        at(&f, &state.windows[&shows]),
        vec![0x10; 3],
        "covered in what leaves"
    );
    assert_eq!(
        at(&f, &state.windows[&calm]),
        vec![0x10; 3],
        "the other is not"
    );
    go_tx.send(()).unwrap();
    wait(&mut sock, &mut state, &ready_rx);
    sock.sync_content_labels(&mut state);
    assert_eq!(
        effective(&state, shows),
        Label::Public,
        "it shows something else now"
    );
    assert_eq!(at(&frame_of(&state), &state.windows[&shows]), vec![0x10; 3]);
    drop(go_tx);
    client.join().unwrap();
}
