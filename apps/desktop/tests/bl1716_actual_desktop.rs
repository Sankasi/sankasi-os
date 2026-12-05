//! BL1716: the desktop sheaf on the live desktop, end to end through the real client process and the real compositor.
//!
//! A temp desktop folder holds a sub-folder `Projects` of 5 files. The compositor (headless) runs the real
//! `sankasi-desktop` binary; the test drives it with pointer and key events only:
//!   right-click the folder tile -> Present As -> Sheaf   (the context-menu path)
//!   click the tablet -> the arc unfurls with the real motion (pixels change frame by frame, then rest)
//!   click card 3 -> the open request for that file reaches the open path (logged by the test seam)
//!   Escape -> the arc gathers
//!   restart the client -> the folder is still a sheaf, gathered (persistence)
//! and a pixel check of the unfurled arc at scale 1: a card is painted at every card centre.
use sankasi_compositor::{
    backend::Presented,
    state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use serde_json::Value;
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// The tests set process-wide environment variables and each binds a compositor: one at a time.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, old) in &self.0 {
            if let Some(value) = old { std::env::set_var(key, value); } else { std::env::remove_var(key); }
        }
    }
}

struct Live {
    child: Option<Process>,
    socket: WaylandSocket,
    state: CompositorState,
    root: tempfile::TempDir,
    _env: Environment,
}

impl Live {
    fn new() -> Self {
        Self::with_outputs(1)
    }

    fn with_outputs(outputs: usize) -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir(&runtime).unwrap();
        let keys = ["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "XDG_DATA_HOME", "XDG_DESKTOP_DIR", "SANKASI_NO_XWAYLAND"];
        let env = Environment(keys.into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        let desktop = root.path().join("Desktop");
        std::env::set_var("XDG_DESKTOP_DIR", &desktop);
        let projects = desktop.join("Projects");
        std::fs::create_dir_all(&projects).unwrap();
        std::fs::write(desktop.join("note.txt"), "a note").unwrap();
        for i in 1..=5 {
            std::fs::write(projects.join(format!("f{i}.txt")), format!("file {i}")).unwrap();
        }
        let output = OutputConfig { name: "BL1716".into(), physical_size: (1280, 720), scale: 1.0, ..Default::default() };
        let state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        for k in 1..outputs {
            let second = OutputConfig { name: format!("SECOND-{k}"), physical_size: (1280, 720), scale: 1.0, ..Default::default() };
            socket.add_output(&second, (1280 * k as i32, 0));
        }
        let mut live = Live { child: None, socket, state, root, _env: env };
        live.spawn();
        live
    }

    fn spawn(&mut self) {
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-desktop"))
            .env("WAYLAND_DISPLAY", self.socket.socket_path())
            .env("RUST_LOG", "info")
            .env("SANKASI_DESKTOP_OPEN_LOG", self.root.path().join("open.log"))
            .env("SANKASI_DESKTOP_LAYOUT_DUMP", self.root.path().join("layout.json"))
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(self.root.path().join("desktop.log")).unwrap())
            .spawn()
            .unwrap();
        self.child = Some(Process(child));
    }

    fn kill(&mut self) {
        self.child = None; // drop kills and waits
        if let Some(f) = self.layout_file() {
            let _ = std::fs::remove_file(f);
        }
        // the compositor drops the layer surface when the client is gone
        let end = Instant::now() + Duration::from_secs(10);
        while self.desktop_surface().is_some() && Instant::now() < end {
            self.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(Presented::now(0)), &[]);
        if let Some(c) = self.child.as_mut() {
            assert!(c.0.try_wait().unwrap().is_none(), "desktop exited: {}", self.log());
        }
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.root.path().join("desktop.log")).unwrap_or_default()
    }

    fn wait(&mut self, what: &str, mut ok: impl FnMut(&mut Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            self.pump();
            if ok(self) {
                return;
            }
            assert!(Instant::now() < end, "not observed: {what}\n{}", self.log());
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    fn settle(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.pump();
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    fn desktop_surface(&self) -> Option<ShellSurfaceId> {
        self.state.shell_surfaces.values().find(|s| s.kind == ShellKind::DesktopSurface && s.client_pixels.is_some()).map(|s| s.id)
    }

    /// The layout dump of the (only) output's icon layer: `layout-<output>.json` (one file per output).
    fn layout_file(&self) -> Option<PathBuf> {
        std::fs::read_dir(self.root.path()).ok()?.filter_map(|e| e.ok()).map(|e| e.path()).find(|p| {
            let n = p.file_name().unwrap().to_string_lossy().to_string();
            n.starts_with("layout-") && n.ends_with(".json")
        })
    }

    fn layout(&self) -> Option<Value> {
        serde_json::from_str(&std::fs::read_to_string(self.layout_file()?).ok()?).ok()
    }

    fn tile(&self, name: &str) -> Option<Value> {
        self.layout()?["tiles"].as_array()?.iter().find(|t| t["name"] == name).cloned()
    }

    fn pixels(&self, id: ShellSurfaceId) -> (u32, u32, Vec<u8>) {
        let p = self.state.shell_surfaces[&id].client_pixels.as_ref().unwrap();
        (p.width, p.height, p.pixels.clone())
    }

    fn pointer(&mut self, id: ShellSurfaceId, x: f64, y: f64, button: Option<(u32, bool)>) {
        let g = self.state.shell_surfaces[&id].geometry;
        self.socket.send_pointer_to_layer(id, (g.x, g.y), g.x as f64 + x, g.y as f64 + y, button);
        self.pump();
    }

    fn click(&mut self, id: ShellSurfaceId, x: f64, y: f64, button: u32) {
        self.pointer(id, x, y, None);
        self.settle(30);
        self.pointer(id, x, y, Some((button, true)));
        self.pointer(id, x, y, Some((button, false)));
        self.settle(60);
    }

    fn press(&mut self, code: u32) {
        self.socket.send_keyboard_key(code, true, None, &mut self.state);
        self.socket.send_keyboard_key(code, false, None, &mut self.state);
    }

    fn open_log(&self) -> Vec<String> {
        std::fs::read_to_string(self.root.path().join("open.log")).unwrap_or_default().lines().map(String::from).collect()
    }
}

fn centre(v: &Value) -> (f64, f64) {
    (v["x"].as_f64().unwrap() + v["w"].as_f64().unwrap() / 2.0, v["y"].as_f64().unwrap() + v["h"].as_f64().unwrap() / 2.0)
}

fn save_png(live: &Live, id: ShellSurfaceId, name: &str) {
    let (w, h, px) = live.pixels(id);
    let dir = std::env::temp_dir().join("bl1716");
    std::fs::create_dir_all(&dir).unwrap();
    // the client commits premultiplied ARGB8888 (bytes B, G, R, A): write it as straight RGBA
    let mut rgba = Vec::with_capacity(px.len());
    for p in px.chunks_exact(4) {
        let a = p[3] as u32;
        let un = |c: u8| if a == 0 { 0 } else { ((c as u32 * 255 + a / 2) / a).min(255) as u8 };
        rgba.extend_from_slice(&[un(p[2]), un(p[1]), un(p[0]), p[3]]);
    }
    tiny_skia_free_png(&dir.join(format!("{name}.png")), w, h, &rgba);
}

fn tiny_skia_free_png(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) {
    let mut enc = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
}

#[test]
fn bl1716_desktop_sheaf_end_to_end_on_the_live_desktop() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new();
    live.wait("the desktop surface commits pixels", |l| l.desktop_surface().is_some() && l.tile("Projects").is_some());
    let id = live.desktop_surface().unwrap();
    live.settle(150);

    // 1. a plain folder tile: not a sheaf yet
    let tile = live.tile("Projects").unwrap();
    assert_eq!(tile["sheaf"], false);
    let (tx, ty) = centre(&tile);

    // 2. the context-menu path: right-click the tile, Present As, Sheaf
    live.click(id, tx, ty, 0x111);
    live.wait("the context menu", |l| l.layout().map_or(false, |v| v["menu"].is_object()));
    let rows = live.layout().unwrap()["menu"]["rows"].as_array().unwrap().clone();
    let labels: Vec<_> = rows.iter().map(|r| r["label"].as_str().unwrap().to_string()).collect();
    assert_eq!(labels, vec!["Sort By", "Present As", "Content", "Options", "Open \"Projects\""]);
    assert_eq!(rows[2]["enabled"], false, "Content is disabled while Present As is Folder");
    let (rx, ry) = centre(&rows[1]);
    live.click(id, rx, ry, 0x110);
    live.wait("the Present As choices", |l| l.layout().map_or(false, |v| !v["menu"]["rows"][1]["choices"].as_array().map_or(true, |c| c.is_empty())));
    let choices = live.layout().unwrap()["menu"]["rows"][1]["choices"].as_array().unwrap().clone();
    assert_eq!(choices.iter().map(|c| c["label"].as_str().unwrap()).collect::<Vec<_>>(), vec!["Folder", "Sheaf"]);
    let (cx, cy) = centre(&choices[1]);
    live.click(id, cx, cy, 0x110);
    live.wait("the folder becomes a gathered sheaf", |l| l.tile("Projects").map_or(false, |t| t["sheaf"] == true && t["state"] == "Gathered"));
    live.settle(200);
    let gathered = live.pixels(id).2;
    save_png(&live, id, "1-gathered-tablet");

    // 3. click the tablet: the arc unfurls with the real motion
    let tile = live.tile("Projects").unwrap();
    let (tx, ty) = centre(&tile);
    live.click(id, tx, ty, 0x110);
    let mut frames = vec![];
    let mut in_flight: Vec<Vec<(f64, f64)>> = vec![];
    live.wait("unfurling", |l| l.tile("Projects").map_or(false, |t| t["state"] == "Unfurling" || t["state"] == "Unfurled"));
    let start = Instant::now();
    while Instant::now() - start < Duration::from_millis(600) {
        live.pump();
        let p = live.pixels(id).2;
        if frames.last() != Some(&p) {
            frames.push(p);
        }
        // the card positions of every dump made while the sheaf is unfurling (the cards are in flight)
        if let (Some(t), Some(l)) = (live.tile("Projects"), live.layout()) {
            if t["state"] == "Unfurling" {
                let pos: Vec<(f64, f64)> = l["cards"].as_array().unwrap().iter().map(|c| (c["x"].as_f64().unwrap(), c["y"].as_f64().unwrap())).collect();
                if !pos.is_empty() && in_flight.last() != Some(&pos) {
                    in_flight.push(pos);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    live.wait("unfurled", |l| l.tile("Projects").map_or(false, |t| t["state"] == "Unfurled"));
    live.settle(150);
    // a debug build paints a full-screen frame slowly, so the counts are small; what matters is that cards were drawn in flight,
    // at positions that are not their final ones (the real motion), and that the pixels changed with them
    assert!(frames.len() >= 2, "the unfurl changes the pixels: {} distinct frames", frames.len());
    let final_pos: Vec<(f64, f64)> = live.layout().unwrap()["cards"].as_array().unwrap().iter().map(|c| (c["x"].as_f64().unwrap(), c["y"].as_f64().unwrap())).collect();
    assert!(
        in_flight.iter().any(|pos| pos.iter().zip(&final_pos).any(|(a, b)| (a.0 - b.0).abs() > 2.0 || (a.1 - b.1).abs() > 2.0)),
        "a frame with cards still travelling: {} in-flight dumps",
        in_flight.len()
    );
    let unfurled = live.pixels(id).2;
    assert_ne!(unfurled, gathered, "the arc is on screen");
    save_png(&live, id, "2-unfurled-arc");

    // 4. the arc's cards are the folder's real files, painted: every card centre has ink
    let layout = live.layout().unwrap();
    let cards = layout["cards"].as_array().unwrap().clone();
    assert_eq!(cards.len(), 5, "one card per file");
    let names: Vec<_> = cards.iter().map(|c| c["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(names, vec!["f1.txt", "f2.txt", "f3.txt", "f4.txt", "f5.txt"], "real names, in order");
    let (w, _, px) = live.pixels(id);
    for c in &cards {
        let (x, y) = (c["x"].as_f64().unwrap() as u32, c["y"].as_f64().unwrap() as u32);
        let a = px[((y * w + x) * 4 + 3) as usize];
        assert!(a > 200, "card {} is painted at its centre ({x}, {y}): alpha {a}", c["index"]);
    }

    // 5. click card 3: the open request for that file
    // the exact centre of card 3, where neighbouring cards overlap it: the click hits card 3, not a neighbour
    let card = cards.iter().find(|c| c["index"] == 3).unwrap();
    live.click(id, card["x"].as_f64().unwrap(), card["y"].as_f64().unwrap(), 0x110);
    live.wait("the open request", |l| !l.open_log().is_empty());
    let want = live.root.path().join("Desktop/Projects/f4.txt");
    assert_eq!(live.open_log(), vec![format!("open {}", want.display())], "clicking card 3 opens f4.txt");
    assert_eq!(live.tile("Projects").unwrap()["state"], "Unfurled", "opening an item leaves the arc open");

    // 6. Escape gathers
    live.press(1);
    live.wait("gathered by Escape", |l| l.tile("Projects").map_or(false, |t| t["state"] == "Gathered"));
    live.settle(150);
    assert!(live.layout().unwrap()["cards"].as_array().unwrap().is_empty());

    // 7. the gathered set persists across a restart; it comes back gathered
    live.kill();
    live.spawn();
    live.wait("the restarted desktop", |l| l.desktop_surface().is_some() && l.tile("Projects").is_some());
    let t = live.tile("Projects").unwrap();
    assert_eq!((t["sheaf"].clone(), t["state"].clone()), (Value::Bool(true), Value::String("Gathered".into())), "a sheaf after a restart, gathered");
    // each output's icon layer has its own layout file: desktop-layout-<output>.json
    let files: Vec<_> = std::fs::read_dir(live.root.path().join(".config/sankasi")).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("desktop-layout-") && n.ends_with(".json")).collect();
    assert_eq!(files.len(), 1, "one layout file for the one output: {files:?}");
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(live.root.path().join(".config/sankasi").join(&files[0])).unwrap()).unwrap();
    // BL1726: the gathered set lives in the desktop's context of the Files view config, not in the layout file
    assert!(saved["sheaves"]["Projects"].is_null() || saved["sheaves"].as_object().map_or(true, |o| o.is_empty()), "the layout file keeps only positions: {saved}");
    let view: Value = serde_json::from_str(&std::fs::read_to_string(live.root.path().join(".config/sankasi/files/view-config.json")).unwrap()).unwrap();
    let ctxs: Vec<&Value> = view.as_object().unwrap().iter().filter(|(k, _)| k.starts_with("desktop:")).map(|(_, v)| v).collect();
    assert!(ctxs.iter().any(|c| c["sheaf"]["presentation"]["Projects"].is_string()), "the gathered set is in the desktop context of the view config: {view}");
    let _ = PathBuf::new();
}


/// Grid presentation on the live desktop: Present As Sheaf, Content > Grid, click the tablet, a panel of cards opens beside it,
/// a click on a card opens that file, Escape gathers it.
#[test]
fn bl1716_grid_content_panel_on_the_live_desktop() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new();
    live.wait("the desktop", |l| l.desktop_surface().is_some() && l.tile("Projects").is_some());
    let id = live.desktop_surface().unwrap();
    live.settle(150);
    let choose = |live: &mut Live, row: usize, choice: usize| {
        let (tx, ty) = centre(&live.tile("Projects").unwrap());
        live.click(id, tx, ty, 0x111);
        live.wait("menu", |l| l.layout().map_or(false, |v| v["menu"].is_object()));
        let rows = live.layout().unwrap()["menu"]["rows"].as_array().unwrap().clone();
        let (rx, ry) = centre(&rows[row]);
        live.click(id, rx, ry, 0x110);
        live.wait("choices", |l| l.layout().map_or(false, |v| v["menu"]["rows"][row]["choices"].as_array().map_or(false, |c| !c.is_empty())));
        let ch = live.layout().unwrap()["menu"]["rows"][row]["choices"].as_array().unwrap().clone();
        let (cx, cy) = centre(&ch[choice]);
        live.click(id, cx, cy, 0x110);
        live.wait("menu closed", |l| l.layout().map_or(false, |v| v["menu"].is_null()));
    };
    choose(&mut live, 1, 1); // Present As > Sheaf
    live.wait("a sheaf", |l| l.tile("Projects").map_or(false, |t| t["sheaf"] == true));
    choose(&mut live, 2, 1); // Content > Grid
    let (tx, ty) = centre(&live.tile("Projects").unwrap());
    live.click(id, tx, ty, 0x110);
    live.wait("the panel", |l| l.layout().map_or(false, |v| v["panel"].is_object()));
    live.settle(200);
    let layout = live.layout().unwrap();
    assert_eq!(layout["panel"]["form"], "Grid");
    assert!(layout["cards"].as_array().unwrap().is_empty(), "a panel, not an arc");
    let items = layout["panel"]["items"].as_array().unwrap().clone();
    assert_eq!(items.len(), 5);
    let (w, _, px) = live.pixels(id);
    for it in &items {
        let (x, y) = (centre(it).0 as u32, centre(it).1 as u32);
        assert!(px[((y * w + x) * 4 + 3) as usize] > 200, "item {} is painted", it["index"]);
    }
    save_png(&live, id, "3-grid-panel");
    let (ix, iy) = centre(&items[2]);
    live.click(id, ix, iy, 0x110);
    live.wait("the open request", |l| !l.open_log().is_empty());
    let want = live.root.path().join("Desktop/Projects/f3.txt");
    assert_eq!(live.open_log(), vec![format!("open {}", want.display())]);
    live.press(1);
    live.wait("gathered", |l| l.tile("Projects").map_or(false, |t| t["state"] == "Gathered"));
}


/// Layout dumps of every output's icon layer, in output order (`layout-<output>.json`).
fn layout_files(live: &Live) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(live.root.path()).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| {
        let n = p.file_name().unwrap().to_string_lossy().to_string();
        n.starts_with("layout-") && n.ends_with(".json")
    }).collect();
    v.sort();
    v
}

fn layout_at(path: &PathBuf) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn tile_in(v: &Value, name: &str) -> Option<Value> {
    v["tiles"].as_array()?.iter().find(|t| t["name"] == name).cloned()
}

/// The desktop surfaces, one per output, in output-name order (the same order as the layout files).
fn desktop_surfaces(live: &Live) -> Vec<ShellSurfaceId> {
    let mut v: Vec<_> = live.state.shell_surfaces.values().filter(|s| s.kind == ShellKind::DesktopSurface && s.client_pixels.is_some()).map(|s| (format!("{:?}", s.output_id), s.id)).collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v.into_iter().map(|(_, id)| id).collect()
}

/// Press on a tile, drag past the slop in steps and on to `to`, without letting go (the client starts its real drag).
fn begin_icon_drag(live: &mut Live, id: ShellSurfaceId, from: (f64, f64), to: (f64, f64)) {
    live.pointer(id, from.0, from.1, None);
    live.settle(30);
    live.pointer(id, from.0, from.1, Some((0x110, true)));
    for k in 1..=4 {
        live.pointer(id, from.0 + 4.0 * k as f64, from.1, None);
        live.settle(40);
    }
    live.settle(300); // the client reacts by starting the drag
    let _ = to;
}

#[test]
fn bl1716_icon_drag_dropped_back_on_the_desktop_is_a_move_and_snaps() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new();
    live.wait("the desktop", |l| l.desktop_surface().is_some() && l.tile("note.txt").is_some());
    let id = live.desktop_surface().unwrap();
    live.settle(150);
    let tile = live.tile("note.txt").unwrap();
    let before = (tile["x"].as_f64().unwrap(), tile["y"].as_f64().unwrap());
    let from = centre(&tile);
    begin_icon_drag(&mut live, id, from, (600.0, 300.0));
    // move across the desktop (the data device now reports the pointer) and let go on the desktop
    for k in 1..=8 {
        let (x, y) = (from.0 + 60.0 * k as f64, from.1 + 30.0 * k as f64);
        let g = live.state.shell_surfaces[&id].geometry;
        live.socket.send_pointer_to_layer(id, (g.x, g.y), g.x as f64 + x, g.y as f64 + y, None);
        live.settle(60);
    }
    let (rx, ry) = (from.0 + 480.0, from.1 + 240.0);
    let g = live.state.shell_surfaces[&id].geometry;
    live.socket.send_pointer_to_layer(id, (g.x, g.y), g.x as f64 + rx, g.y as f64 + ry, Some((0x110, false)));
    // frames are slow in a debug build: wait for the drop itself (a tile on a cell origin, away from where it started)
    live.wait("the tile snapped to a new cell", |l| {
        l.tile("note.txt").map_or(false, |t| {
            let (x, y) = (t["x"].as_f64().unwrap(), t["y"].as_f64().unwrap());
            (x, y) != before && (x - 16.0) % 96.0 == 0.0 && (y - 52.0) % 96.0 == 0.0
        })
    });
    live.settle(200);
    let after = live.tile("note.txt").unwrap();
    // snapped to the grid: the tile sits at a cell origin (x = 12 + 96c + 4, y = 48 + 96r + 4)
    let (ax, ay) = (after["x"].as_f64().unwrap(), after["y"].as_f64().unwrap());
    assert_eq!(((ax - 16.0) % 96.0, (ay - 52.0) % 96.0), (0.0, 0.0), "snapped to a cell: ({ax}, {ay})\n{}", live.log());
    assert!(ax > before.0 + 300.0 && ay > before.1 + 100.0, "it moved with the drop: ({before:?}) -> ({ax}, {ay})");
    assert_eq!(live.open_log(), Vec::<String>::new(), "a move opens nothing");
    // and it is remembered
    let files: Vec<_> = std::fs::read_dir(live.root.path().join(".config/sankasi")).unwrap().filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().starts_with("desktop-layout-")).collect();
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(files[0].path()).unwrap()).unwrap();
    assert!(saved["positions"]["note.txt"].is_array());
    assert!(live.root.path().join("Desktop/note.txt").exists(), "the file itself did not move");
}

/// A toolkit window that takes file drops, on its own thread: the target of a drag-out.
struct Target {
    dropped: std::sync::Arc<std::sync::Mutex<Vec<Vec<String>>>>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Target {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
fn spawn_target() -> Target {
    use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
    let dropped = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (d, s) = (dropped.clone(), stop.clone());
    let thread = std::thread::spawn(move || {
        let mut w = Window::new(WindowConfig { title: "drop target".into(), width: 300, height: 200, app_id: "bl1716.target".into() }).expect("a window");
        let present = |w: &mut Window| {
            let (pw, ph) = w.physical_size();
            w.present(&vec![0x00203040u32; (pw * ph) as usize]);
        };
        present(&mut w);
        while !s.load(std::sync::atomic::Ordering::SeqCst) && !w.is_closed() {
            for ev in w.wait_events_or_fds(&[], 20) {
                match ev {
                    WindowEvent::RedrawNeeded | WindowEvent::Resized { .. } => present(&mut w),
                    WindowEvent::FileDrop { .. } => {
                        if w.dropped_mime().as_deref() == Some("text/uri-list") {
                            if let Some(p) = w.read_drop_paths() {
                                d.lock().unwrap().push(p);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    });
    Target { dropped, stop, thread: Some(thread) }
}

#[test]
fn bl1716_icon_drag_dropped_on_another_window_is_a_drag_out_with_the_files_payload() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new();
    std::env::set_var("WAYLAND_DISPLAY", live.socket.socket_path().file_name().unwrap());
    live.wait("the desktop", |l| l.desktop_surface().is_some() && l.tile("note.txt").is_some());
    let id = live.desktop_surface().unwrap();
    let target = spawn_target();
    live.wait("the target window", |l| l.state.windows.values().any(|w| w.app_id == "bl1716.target"));
    live.settle(600);
    let tid = live.state.windows.values().find(|w| w.app_id == "bl1716.target").map(|w| w.id);
    let tg = live.state.windows[&tid.unwrap()].geometry.clone();
    let (tx, ty) = (tg.x as f64 + tg.width as f64 / 2.0, tg.y as f64 + tg.height as f64 / 2.0);
    let tile = live.tile("note.txt").unwrap();
    let before = (tile["x"].as_f64().unwrap(), tile["y"].as_f64().unwrap());
    let from = centre(&tile);
    begin_icon_drag(&mut live, id, from, (tx, ty));
    // over the other window in steps, then let go there
    for k in 1..=6 {
        live.socket.send_pointer_motion(tx - 12.0 + 4.0 * k as f64, ty, tid, &live.state);
        live.settle(120);
    }
    live.socket.send_pointer_button(0x110, false, tx, ty, tid, &mut live.state);
    live.settle(1500);
    let want = live.root.path().join("Desktop/note.txt").display().to_string();
    assert_eq!(*target.dropped.lock().unwrap(), vec![vec![want]], "the other window received the file: the Files payload, decoded");
    let after = live.tile("note.txt").unwrap();
    assert_eq!((after["x"].as_f64().unwrap(), after["y"].as_f64().unwrap()), before, "a drag-out does not move the tile");
    assert!(live.root.path().join("Desktop/note.txt").exists());
}

#[test]
fn bl1716_two_outputs_have_two_icon_layers_with_their_own_layout_files() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::with_outputs(2);
    live.wait("two desktop surfaces", |l| desktop_surfaces(l).len() == 2 && layout_files(l).len() == 2);
    let surfaces = desktop_surfaces(&live);
    let info: Vec<_> = surfaces.iter().map(|i| { let s = &live.state.shell_surfaces[i]; (s.geometry.clone(), s.output_id.clone()) }).collect();
    assert_ne!(surfaces[0], surfaces[1], "one per output: {info:?}");
    let files = layout_files(&live);
    live.settle(200);
    // output 0: Projects becomes a sheaf; output 1: the sort key changes
    let menu_choice = |live: &mut Live, sid: ShellSurfaceId, file: &PathBuf, on_tile: Option<&str>, row: usize, choice: usize| {
        let (x, y) = match on_tile {
            Some(name) => centre(&tile_in(&layout_at(file).unwrap(), name).unwrap()),
            None => (900.0, 500.0),
        };
        live.click(sid, x, y, 0x111);
        live.wait("menu", |_| layout_at(file).map_or(false, |v| v["menu"].is_object()));
        let rows = layout_at(file).unwrap()["menu"]["rows"].as_array().unwrap().clone();
        let (rx, ry) = centre(&rows[row]);
        live.click(sid, rx, ry, 0x110);
        live.wait("choices", |_| layout_at(file).map_or(false, |v| v["menu"]["rows"][row]["choices"].as_array().map_or(false, |c| !c.is_empty())));
        let ch = layout_at(file).unwrap()["menu"]["rows"][row]["choices"].as_array().unwrap().clone();
        let (cx, cy) = centre(&ch[choice]);
        live.click(sid, cx, cy, 0x110);
        live.wait("menu closed", |_| layout_at(file).map_or(false, |v| v["menu"].is_null()));
    };
    menu_choice(&mut live, surfaces[0], &files[0], Some("Projects"), 1, 1); // Present As > Sheaf
    menu_choice(&mut live, surfaces[1], &files[1], None, 0, 4); // Sort By > Kind
    live.settle(300);
    let cfg = live.root.path().join(".config/sankasi");
    let saved: Vec<(String, Value)> = std::fs::read_dir(&cfg).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("desktop-layout-") && n.ends_with(".json")).map(|n| {
        let v = serde_json::from_str(&std::fs::read_to_string(cfg.join(&n)).unwrap()).unwrap();
        (n, v)
    }).collect();
    assert_eq!(saved.len(), 2, "one layout file per output: {:?}", saved.iter().map(|s| &s.0).collect::<Vec<_>>());
    // BL1726: the gathered set and the sort key are in each output's desktop context of the Files view config
    let view: Value = serde_json::from_str(&std::fs::read_to_string(cfg.join("files/view-config.json")).unwrap()).unwrap();
    let ctxs: Vec<(&String, &Value)> = view.as_object().unwrap().iter().filter(|(k, _)| k.starts_with("desktop:")).collect();
    let with_sheaf: Vec<_> = ctxs.iter().filter(|(_, v)| v["sheaf"]["presentation"]["Projects"].is_string()).collect();
    let with_kind: Vec<_> = ctxs.iter().filter(|(_, v)| v["sheaf"]["sort_key"] == "Kind").collect();
    assert_eq!(with_sheaf.len(), 1, "the sheaf is in one output's context only: {view}");
    assert_eq!(with_kind.len(), 1, "the sort key is in one output's context only: {view}");
    assert_ne!(with_sheaf[0].0, with_kind[0].0, "each output saved its own change to its own context");
    assert!(layout_at(&files[0]).unwrap()["tiles"].as_array().unwrap().iter().any(|t| t["name"] == "Projects" && t["sheaf"] == true));
    assert!(layout_at(&files[1]).unwrap()["tiles"].as_array().unwrap().iter().any(|t| t["name"] == "Projects" && t["sheaf"] == false), "output 1's Projects is still a plain folder");
}


/// Every file under `dir` with its size, sorted: a snapshot of the tree a cancelled drag must leave alone.
fn tree(dir: &std::path::Path) -> Vec<(String, u64)> {
    fn walk(base: &std::path::Path, dir: &std::path::Path, out: &mut Vec<(String, u64)>) {
        for e in std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()) {
            let p = e.path();
            let rel = p.strip_prefix(base).unwrap().display().to_string();
            if p.is_dir() {
                out.push((format!("{rel}/"), 0));
                walk(base, &p, out);
            } else {
                out.push((rel, e.metadata().unwrap().len()));
            }
        }
    }
    let mut v = vec![];
    walk(dir, dir, &mut v);
    v.sort();
    v
}

fn count(log: &str, needle: &str) -> usize {
    log.lines().filter(|l| l.contains(needle)).count()
}

/// BL1801: a drag cancelled outside every surface, from a card of the unfurled arc, by release over no surface and by Escape.
/// The source gets `cancelled` once, no drop is delivered to anyone, the folder is untouched and the card stays where it was.
#[test]
fn bl1801_a_drag_cancelled_outside_every_surface_changes_nothing() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new();
    std::env::set_var("WAYLAND_DISPLAY", live.socket.socket_path().file_name().unwrap());
    live.wait("the desktop", |l| l.desktop_surface().is_some() && l.tile("Projects").is_some());
    let id = live.desktop_surface().unwrap();
    let target = spawn_target();
    live.wait("a window that could take a drop", |l| l.state.windows.values().any(|w| w.app_id == "bl1716.target"));
    live.settle(500);
    // Projects -> sheaf -> unfurled
    let choose = |live: &mut Live, row: usize, choice: usize| {
        let (tx, ty) = centre(&live.tile("Projects").unwrap());
        live.click(id, tx, ty, 0x111);
        live.wait("menu", |l| l.layout().map_or(false, |v| v["menu"].is_object()));
        let rows = live.layout().unwrap()["menu"]["rows"].as_array().unwrap().clone();
        let (rx, ry) = centre(&rows[row]);
        live.click(id, rx, ry, 0x110);
        live.wait("choices", |l| l.layout().map_or(false, |v| v["menu"]["rows"][row]["choices"].as_array().map_or(false, |c| !c.is_empty())));
        let ch = live.layout().unwrap()["menu"]["rows"][row]["choices"].as_array().unwrap().clone();
        let (cx, cy) = centre(&ch[choice]);
        live.click(id, cx, cy, 0x110);
        live.wait("menu closed", |l| l.layout().map_or(false, |v| v["menu"].is_null()));
    };
    choose(&mut live, 1, 1);
    live.wait("a sheaf", |l| l.tile("Projects").map_or(false, |t| t["sheaf"] == true));
    let (tx, ty) = centre(&live.tile("Projects").unwrap());
    live.click(id, tx, ty, 0x110);
    live.wait("unfurled", |l| l.tile("Projects").map_or(false, |t| t["state"] == "Unfurled"));
    live.settle(300);
    let cards_of = |l: &Live| -> Vec<(f64, f64)> { l.layout().unwrap()["cards"].as_array().unwrap().iter().map(|c| (c["x"].as_f64().unwrap(), c["y"].as_f64().unwrap())).collect() };
    let start_cards = cards_of(&live);
    assert_eq!(start_cards.len(), 5);
    let desktop = live.root.path().join("Desktop");
    let tree_before = tree(&desktop);
    let card1 = live.layout().unwrap()["cards"][1].clone();
    let from = (card1["x"].as_f64().unwrap(), card1["y"].as_f64().unwrap());

    for (round, how) in ["released over no surface", "Escape pressed mid drag"].into_iter().enumerate() {
        let started = count(&live.log(), "dnd: start");
        begin_icon_drag(&mut live, id, from, (0.0, 0.0));
        live.wait("the drag began", |l| count(&l.log(), "dnd: start") == started + 1);
        // over the target window first (it must not see a drop either), then away
        let tid = live.state.windows.values().find(|w| w.app_id == "bl1716.target").map(|w| w.id);
        let tg = live.state.windows[&tid.unwrap()].geometry.clone();
        live.socket.send_pointer_motion(tg.x as f64 + 20.0, tg.y as f64 + 20.0, tid, &live.state);
        live.settle(150);
        let g = live.state.shell_surfaces[&id].geometry;
        let (far_x, far_y) = (g.x as f64 + 5000.0, g.y as f64 + 5000.0);
        live.socket.send_pointer_to_layer(id, (g.x, g.y), far_x, far_y, None);
        live.settle(150);
        let released = Instant::now();
        if round == 0 {
            live.socket.send_pointer_to_layer(id, (g.x, g.y), far_x, far_y, Some((0x110, false)));
        } else {
            live.press(1);
        }
        live.wait("the source was told the drag was cancelled", |l| count(&l.log(), "dnd: source cancelled") == round + 1);
        // the card is where it was
        let mut back = false;
        let end = Instant::now() + Duration::from_millis(2000);
        while Instant::now() < end {
            live.pump();
            if live.layout().map_or(false, |v| v["cards"].as_array().map_or(false, |c| c.len() == 5)) && cards_of(&live) == start_cards {
                back = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let elapsed = released.elapsed();
        eprintln!("BL1801 {how}: card back at its start rect {} ms after the release (debug build)", elapsed.as_millis());
        assert!(back, "{how}: the card is at its start rect");
        live.settle(300);
        let log = live.log();
        assert_eq!(count(&log, "dnd: source cancelled"), round + 1, "{how}: cancelled is delivered once");
        assert_eq!(count(&log, "dnd: drop"), 0, "{how}: no drop reached the desktop");
        assert_eq!(count(&log, "dnd: source finished"), 0, "{how}: not finished");
        assert!(target.dropped.lock().unwrap().is_empty(), "{how}: the other window saw no drop");
        assert_eq!(tree(&desktop), tree_before, "{how}: the file tree is unchanged (no copy, no move)");
        assert!(live.open_log().is_empty(), "{how}: nothing was opened");
        assert_eq!(cards_of(&live), start_cards, "{how}: the card did not move");
        let _ = round;
    }

    // a plain icon dragged the same way and released over no surface returns to its cell (the preview follows the drag and is
    // dropped with it); a debug build draws a frame slowly, so the bound here is loose and the model test pins the instant return
    // gather the arc first (an open sheaf owns the pointer: a click away would only gather it)
    live.press(1);
    live.wait("gathered", |l| l.tile("Projects").map_or(false, |t| t["state"] == "Gathered"));
    live.settle(200);
    let tile = live.tile("note.txt").unwrap();
    let rect = (tile["x"].as_f64().unwrap(), tile["y"].as_f64().unwrap());
    let started = count(&live.log(), "dnd: start");
    begin_icon_drag(&mut live, id, centre(&tile), (0.0, 0.0));
    live.wait("the icon drag began", |l| count(&l.log(), "dnd: start") == started + 1);
    let g = live.state.shell_surfaces[&id].geometry;
    live.socket.send_pointer_to_layer(id, (g.x, g.y), g.x as f64 + 5000.0, g.y as f64 + 5000.0, None);
    live.settle(150);
    let released = Instant::now();
    live.socket.send_pointer_to_layer(id, (g.x, g.y), g.x as f64 + 5000.0, g.y as f64 + 5000.0, Some((0x110, false)));
    live.wait("cancelled", |l| count(&l.log(), "dnd: source cancelled") == 3);
    live.wait("the icon is back in its cell", |l| l.tile("note.txt").map_or(false, |t| (t["x"].as_f64().unwrap(), t["y"].as_f64().unwrap()) == rect));
    eprintln!("BL1801 icon: back in its cell {} ms after the release (debug build)", released.elapsed().as_millis());
    assert_eq!(tree(&desktop), tree_before, "the file tree is unchanged after the icon drag too");
}


/// BL1778: make "Projects" a sheaf through the context menu (Present As > Sheaf) and wait for its gathered tablet.
fn make_projects_a_sheaf(live: &mut Live, id: ShellSurfaceId) {
    let tile = live.tile("Projects").unwrap();
    let (tx, ty) = centre(&tile);
    live.click(id, tx, ty, 0x111);
    live.wait("the context menu", |l| l.layout().map_or(false, |v| v["menu"].is_object()));
    let rows = live.layout().unwrap()["menu"]["rows"].as_array().unwrap().clone();
    let (rx, ry) = centre(&rows[1]);
    live.click(id, rx, ry, 0x110);
    live.wait("the Present As choices", |l| l.layout().map_or(false, |v| !v["menu"]["rows"][1]["choices"].as_array().map_or(true, |c| c.is_empty())));
    let choices = live.layout().unwrap()["menu"]["rows"][1]["choices"].as_array().unwrap().clone();
    let (cx, cy) = centre(&choices[1]);
    live.click(id, cx, cy, 0x110);
    live.wait("the folder becomes a gathered sheaf", |l| l.tile("Projects").map_or(false, |t| t["sheaf"] == true && t["state"] == "Gathered"));
    live.settle(200);
}

/// BL1778: the unfurl of a 12-card arc is played by the compositor: the client commits its desktop surface exactly twice (the
/// start, with the base and the declared cards, and the end, with the resting arc), and the arc is on screen after it.
#[test]
fn bl1778_unfurl_of_twelve_cards_costs_the_client_two_commits() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new();
    for i in 6..=12 {
        std::fs::write(live.root.path().join("Desktop/Projects").join(format!("f{i}.txt")), format!("file {i}")).unwrap();
    }
    live.wait("the desktop surface commits pixels", |l| l.desktop_surface().is_some() && l.tile("Projects").is_some());
    let id = live.desktop_surface().unwrap();
    live.settle(150);
    make_projects_a_sheaf(&mut live, id);
    assert!(live.socket.sheaf_transition_commits().is_empty(), "no transition yet");

    let tile = live.tile("Projects").unwrap();
    let (tx, ty) = centre(&tile);
    live.click(id, tx, ty, 0x110);
    live.wait("unfurled", |l| l.tile("Projects").map_or(false, |t| t["state"] == "Unfurled"));
    live.settle(600);
    let cards = live.layout().unwrap()["cards"].as_array().unwrap().len();
    assert_eq!(cards, 12, "twelve cards");
    assert_eq!(live.socket.sheaf_transition_commits(), vec![2], "client commits during the unfurl: the start and the end only\n{}", live.log());

    // the arc is on screen: a card is painted at every card centre (the compositor composed them, the client's end commit kept them)
    let (w, _, px) = live.pixels(id);
    for c in live.layout().unwrap()["cards"].as_array().unwrap() {
        let (x, y) = (c["x"].as_f64().unwrap() as u32, c["y"].as_f64().unwrap() as u32);
        assert!(px[((y * w + x) * 4 + 3) as usize] > 200, "card {} is painted at its centre ({x}, {y})", c["index"]);
    }
}

/// BL1778: without the protocol the client falls back to painting every animation frame: the unfurl still works and no
/// transition object is ever made.
#[test]
fn bl1778_without_the_protocol_the_client_paints_every_frame_and_still_unfurls() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("SANKASI_DESKTOP_NO_TRANSITION", "1");
    let mut live = Live::new();
    std::env::remove_var("SANKASI_DESKTOP_NO_TRANSITION");
    live.wait("the desktop surface commits pixels", |l| l.desktop_surface().is_some() && l.tile("Projects").is_some());
    let id = live.desktop_surface().unwrap();
    live.settle(150);
    make_projects_a_sheaf(&mut live, id);
    let tile = live.tile("Projects").unwrap();
    let (tx, ty) = centre(&tile);
    live.click(id, tx, ty, 0x110);
    live.wait("unfurled", |l| l.tile("Projects").map_or(false, |t| t["state"] == "Unfurled"));
    live.settle(300);
    assert_eq!(live.layout().unwrap()["cards"].as_array().unwrap().len(), 5);
    assert!(live.socket.sheaf_transition_commits().is_empty(), "no transition was declared");
}
