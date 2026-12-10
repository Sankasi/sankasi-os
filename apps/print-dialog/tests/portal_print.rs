//! BL2499: the print dialog through the xdg-desktop-portal backend. A test client calls the backend's Print interface on a private session
//! bus the way xdg-desktop-portal does: PreparePrint starts the real `sankasi-print-dialog --portal` as a window on a real compositor
//! socket; the keys of a scripted choice go to that window; the settings and the page setup come back; Print then takes the document
//! and the fake IPP server (the build hosts have no cupsd) receives the job with the choice as its attributes.
use sankasi_compositor::{
    backend::Presented,
    state::{CompositorState, OutputConfig, WindowId},
    wayland_socket::WaylandSocket,
};
use sankasi_portal::{serve, Config, BACKEND_NAME, OBJECT_PATH};
use sankasi_print::fake::{printer, serve as serve_cups, FakeCups};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsFd;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

struct Bus {
    child: Child,
    address: String,
    _dir: tempfile::TempDir,
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start_bus() -> Option<Bus> {
    if !Path::new("/usr/bin/dbus-daemon").exists() {
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    let conf = dir.path().join("bus.conf");
    std::fs::write(
        &conf,
        format!(
            "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN\" \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n<busconfig><type>session</type><listen>unix:path={}/bus</listen><auth>EXTERNAL</auth><policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
            dir.path().display()
        ),
    )
    .unwrap();
    let mut child = Command::new("/usr/bin/dbus-daemon").args(["--nofork", "--print-address=1", "--config-file"]).arg(&conf).stdout(Stdio::piped()).spawn().ok()?;
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).ok()?;
    Some(Bus { child, address: line.trim().to_string(), _dir: dir })
}

async fn connect(addr: &str) -> zbus::Connection {
    zbus::connection::Builder::address(addr).unwrap().build().await.unwrap()
}

struct Desk {
    socket: WaylandSocket,
    state: CompositorState,
}

impl Desk {
    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(Presented::now(0)), &[]);
        std::thread::sleep(Duration::from_millis(3));
    }
    fn for_ms(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.pump();
        }
    }
    /// The dialog's window, once it has mapped.
    fn dialog(&self) -> Option<WindowId> {
        self.state.windows.values().find(|w| w.app_id == "sankasi-print-dialog" && w.client_pixels.is_some()).map(|w| w.id)
    }
    fn key(&mut self, id: WindowId, code: u32) {
        self.socket.send_keyboard_key(code, true, Some(id), &mut self.state);
        self.socket.send_keyboard_key(code, false, Some(id), &mut self.state);
        self.for_ms(120);
    }
}

type Results = HashMap<String, OwnedValue>;

fn s(map: &Results, k: &str) -> String {
    String::try_from(map[k].try_clone().unwrap()).unwrap()
}

const DOWN: u32 = 108;
const TAB: u32 = 15;
const ENTER: u32 = 28;
const ESC: u32 = 1;

#[test]
fn the_dialog_opens_as_a_window_returns_the_choice_and_print_sends_the_job_to_cups() {
    let Some(bus) = start_bus() else {
        eprintln!("SKIPPED (no /usr/bin/dbus-daemon on this host)");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let runtime = dir.path().join("run");
    std::fs::create_dir(&runtime).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    std::env::set_var("HOME", dir.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let output = OutputConfig { name: "BL2499".into(), physical_size: (1280, 720), scale: 1.0, ..Default::default() };
    let state = CompositorState::new(output.clone());
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    socket.shell_filter_off_for_tests();
    std::env::set_var("WAYLAND_DISPLAY", socket.socket_path());
    let mut desk = Desk { socket, state };

    // CUPS: a stopped printer, a US-letter one and an A4 landscape one
    let cups = Arc::new(Mutex::new(FakeCups {
        printers: vec![printer("Jammed", "Hall", 5, "na_letter_8.5x11in", 3), printer("Office_Laser", "Second floor", 3, "na_letter_8.5x11in", 3), printer("Studio_Photo", "Studio", 4, "iso_a4_210x297mm", 4)],
        ..Default::default()
    }));
    let cups_ep = serve_cups(cups.clone());

    let rt = tokio::runtime::Runtime::new().unwrap();
    let client = rt.block_on(async {
        let server = connect(&bus.address).await;
        serve(
            &server,
            Config {
                print_dialog: Some(env!("CARGO_BIN_EXE_sankasi-print-dialog").into()),
                cups: Some(cups_ep.clone()),
                desktop_json: dir.path().join("desktop.json"),
                poll: Duration::from_millis(200),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        // keep the server connection alive for the whole test
        std::mem::forget(server);
        connect(&bus.address).await
    });

    let prepare = |client: zbus::Connection, n: u32| {
        rt.spawn(async move {
            let handle = ObjectPath::try_from(format!("/org/freedesktop/portal/desktop/request/test/prepare{n}")).unwrap();
            let settings: HashMap<&str, Value> = HashMap::new();
            let setup: HashMap<&str, Value> = HashMap::new();
            let options: HashMap<&str, Value> = HashMap::new();
            let reply = client.call_method(Some(BACKEND_NAME), OBJECT_PATH, Some("org.freedesktop.impl.portal.Print"), "PreparePrint", &(handle, "org.example.Editor", "", "Quarterly report", settings, setup, options)).await.unwrap();
            reply.body().deserialize::<(u32, Results)>().unwrap()
        })
    };

    // ---- PreparePrint: the window maps, the scripted choice goes to it
    let call = prepare(client.clone(), 1);
    let end = Instant::now() + Duration::from_secs(30);
    let id = loop {
        desk.pump();
        if let Some(id) = desk.dialog() {
            break id;
        }
        assert!(Instant::now() < end, "the print dialog window never mapped");
    };
    let _w = &desk.state.windows[&id];
    // print-dialog.md section 1: 560 px wide, 480 to 640 high; a parentless dialog opens centred at its own size, not maximised (BL2499)
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        desk.pump();
        let w = &desk.state.windows[&id];
        let (pw, ph) = w.client_pixels.as_ref().map(|p| (p.width, p.height)).unwrap();
        if pw == 560 && (480..=640).contains(&ph) { break; }
        assert!(Instant::now() < end, "the dialog is 560 px wide, 480 to 640 high: {pw}x{ph}");
    }
    let w = &desk.state.windows[&id];
    assert!(!w.maximized, "the dialog is not maximised");
    assert_eq!(w.geometry.width, 560, "{:?}", w.geometry);
    assert!(w.geometry.x > 0 && w.geometry.y > 0, "centred: {:?}", w.geometry);
    desk.for_ms(300);
    // Office_Laser is chosen first (Jammed is stopped); Down picks Studio_Photo (A4, landscape); Tab, Tab, Tab reaches the copies plus, Enter makes 2;
    // thirteen more Tabs reach Print (paper, portrait, landscape, all, range, the four margins, the preview's two arrows, Cancel, Print: BL2996 and BL2997 added six stops), Enter prints
    desk.key(id, DOWN);
    for _ in 0..3 {
        desk.key(id, TAB);
    }
    desk.key(id, ENTER);
    for _ in 0..13 {
        desk.key(id, TAB);
    }
    desk.key(id, ENTER);
    let end = Instant::now() + Duration::from_secs(20);
    while !call.is_finished() {
        desk.pump();
        assert!(Instant::now() < end, "PreparePrint never answered");
    }
    let (code, results) = rt.block_on(call).unwrap();
    assert_eq!(code, 0, "the person pressed Print");
    let settings: Results = results["settings"].try_clone().unwrap().try_into().unwrap();
    assert_eq!((s(&settings, "printer").as_str(), s(&settings, "n-copies").as_str(), s(&settings, "paper-format").as_str(), s(&settings, "orientation").as_str()), ("Studio_Photo", "2", "iso_a4", "landscape"));
    assert_eq!(s(&settings, "print-pages"), "all");
    let setup: Results = results["page-setup"].try_clone().unwrap().try_into().unwrap();
    assert_eq!((s(&setup, "Name").as_str(), s(&setup, "DisplayName").as_str(), s(&setup, "Orientation").as_str()), ("iso_a4_210x297mm", "A4", "landscape"));
    let token = u32::try_from(results["token"].try_clone().unwrap()).unwrap();
    // the window goes with the answer
    desk.for_ms(500);
    assert!(desk.dialog().is_none(), "the dialog window closed");

    // ---- Print: the document goes to CUPS with the choice
    let doc = dir.path().join("report.pdf");
    std::fs::File::create(&doc).unwrap().write_all(b"%PDF-1.4\nthe quarterly report\n%%EOF\n").unwrap();
    let file = std::fs::File::open(&doc).unwrap();
    let print = {
        let client = client.clone();
        rt.spawn(async move {
            let handle = ObjectPath::try_from("/org/freedesktop/portal/desktop/request/test/print1").unwrap();
            let mut options: HashMap<&str, Value> = HashMap::new();
            options.insert("token", Value::U32(token));
            let fd = zbus::zvariant::Fd::from(file.as_fd());
            let reply = client.call_method(Some(BACKEND_NAME), OBJECT_PATH, Some("org.freedesktop.impl.portal.Print"), "Print", &(handle, "org.example.Editor", "", "Quarterly report", fd, options)).await.unwrap();
            let r = reply.body().deserialize::<(u32, Results)>().unwrap();
            drop(file);
            r
        })
    };
    let end = Instant::now() + Duration::from_secs(20);
    while !print.is_finished() {
        desk.pump();
        assert!(Instant::now() < end, "Print never answered");
    }
    let (code, _) = rt.block_on(print).unwrap();
    assert_eq!(code, 0);
    let jobs = cups.lock().unwrap().jobs.clone();
    assert_eq!(jobs.len(), 1, "one job reached CUPS");
    let j = &jobs[0];
    assert_eq!((j.printer.as_str(), j.name.as_str(), j.format.as_str()), ("Studio_Photo", "Quarterly report", "application/pdf"));
    assert_eq!(j.data, b"%PDF-1.4\nthe quarterly report\n%%EOF\n");
    assert_eq!((j.copies, j.media.as_deref(), j.orientation), (Some(2), Some("iso_a4_210x297mm"), Some(4)));
    assert!(j.page_ranges.is_empty());

    // ---- Cancel: Escape in the dialog is a cancelled request, and no job is sent
    let call = prepare(client.clone(), 2);
    let end = Instant::now() + Duration::from_secs(30);
    let id = loop {
        desk.pump();
        if let Some(id) = desk.dialog() {
            break id;
        }
        assert!(Instant::now() < end, "the second dialog window never mapped");
    };
    desk.for_ms(300);
    desk.key(id, ESC);
    let end = Instant::now() + Duration::from_secs(20);
    while !call.is_finished() {
        desk.pump();
        assert!(Instant::now() < end, "the cancelled PreparePrint never answered");
    }
    let (code, results) = rt.block_on(call).unwrap();
    assert_eq!(code, 1, "Escape is Cancel");
    assert!(results.is_empty());
    assert_eq!(cups.lock().unwrap().jobs.len(), 1, "no second job");
}
